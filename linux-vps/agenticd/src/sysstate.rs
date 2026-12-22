//! Live system state read straight from /proc and /sys, sampled every 2 seconds.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    pub ts_ms: u64,
    pub hostname: String,
    pub kernel: String,
    pub uptime_s: u64,
    pub cpus: usize,
    pub cpu_percent: f64,
    pub load: [f64; 3],
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub disk_root_total: u64,
    pub disk_root_free: u64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub processes: usize,
    pub top: Vec<Proc>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Proc {
    pub pid: i32,
    pub name: String,
    pub cpu_percent: f64,
    pub rss_kb: u64,
}

pub type Shared = Arc<RwLock<Snapshot>>;

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn cpu_times() -> (u64, u64) {
    // First line of /proc/stat: cpu user nice system idle iowait irq softirq steal ...
    let s = read("/proc/stat");
    let v: Vec<u64> = s
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse().ok())
        .collect();
    let total: u64 = v.iter().take(8).sum();
    let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
    (total, idle)
}

fn net_bytes() -> (u64, u64) {
    let mut rx = 0;
    let mut tx = 0;
    for line in read("/proc/net/dev").lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else { continue };
        if name.trim() == "lo" {
            continue;
        }
        let f: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        rx += f.first().copied().unwrap_or(0);
        tx += f.get(8).copied().unwrap_or(0);
    }
    (rx, tx)
}

fn meminfo() -> HashMap<String, u64> {
    read("/proc/meminfo")
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.to_string(), v.split_whitespace().next()?.parse().ok()?))
        })
        .collect()
}

/// pid -> (name, utime+stime ticks, rss pages)
fn proc_table() -> HashMap<i32, (String, u64, u64)> {
    let mut out = HashMap::new();
    let Ok(dir) = std::fs::read_dir("/proc") else { return out };
    for e in dir.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else { continue };
        let stat = read(&format!("/proc/{pid}/stat"));
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { continue };
        let name = stat[open + 1..close].to_string();
        let f: Vec<&str> = stat[close + 2..].split_whitespace().collect();
        // After ')' : state(0) ppid(1) ... utime(11) stime(12) ... rss(21)
        let ticks = f.get(11).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0)
            + f.get(12).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        let rss = f.get(21).and_then(|x| x.parse().ok()).unwrap_or(0);
        out.insert(pid, (name, ticks, rss));
    }
    out
}

fn statvfs_root() -> (u64, u64) {
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c"/".as_ptr(), &mut s) == 0 {
            let bs = s.f_frsize as u64;
            return (s.f_blocks as u64 * bs, s.f_bavail as u64 * bs);
        }
    }
    (0, 0)
}

pub fn start() -> Shared {
    let shared: Shared = Arc::new(RwLock::new(Snapshot::default()));
    let out = shared.clone();
    tokio::spawn(async move {
        let interval = Duration::from_secs(2);
        let ticks_per_s = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let page_kb = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) / 1024) as u64;
        let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let mut prev_cpu = cpu_times();
        let mut prev_net = net_bytes();
        let mut prev_procs = proc_table();
        loop {
            tokio::time::sleep(interval).await;
            let secs = interval.as_secs_f64();
            let cpu = cpu_times();
            let dt = cpu.0.saturating_sub(prev_cpu.0).max(1) as f64;
            let di = cpu.1.saturating_sub(prev_cpu.1) as f64;
            let net = net_bytes();
            let procs = proc_table();
            let mut top: Vec<Proc> = procs
                .iter()
                .map(|(pid, (name, t, rss))| {
                    let before = prev_procs.get(pid).map(|p| p.1).unwrap_or(*t);
                    Proc {
                        pid: *pid,
                        name: name.clone(),
                        cpu_percent: (t.saturating_sub(before) as f64 / ticks_per_s / secs) * 100.0,
                        rss_kb: rss * page_kb,
                    }
                })
                .collect();
            top.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent).then(b.rss_kb.cmp(&a.rss_kb)));
            top.truncate(8);

            let m = meminfo();
            let load: Vec<f64> = read("/proc/loadavg").split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect();
            let (dt_total, df) = statvfs_root();
            let snap = Snapshot {
                ts_ms: crate::events::now_ms(),
                hostname: read("/proc/sys/kernel/hostname").trim().to_string(),
                kernel: read("/proc/sys/kernel/osrelease").trim().to_string(),
                uptime_s: read("/proc/uptime").split('.').next().and_then(|x| x.parse().ok()).unwrap_or(0),
                cpus,
                cpu_percent: ((dt - di) / dt * 100.0).clamp(0.0, 100.0),
                load: [load.first().copied().unwrap_or(0.0), load.get(1).copied().unwrap_or(0.0), load.get(2).copied().unwrap_or(0.0)],
                mem_total_kb: m.get("MemTotal").copied().unwrap_or(0),
                mem_available_kb: m.get("MemAvailable").copied().unwrap_or(0),
                swap_total_kb: m.get("SwapTotal").copied().unwrap_or(0),
                swap_free_kb: m.get("SwapFree").copied().unwrap_or(0),
                disk_root_total: dt_total,
                disk_root_free: df,
                net_rx_bps: net.0.saturating_sub(prev_net.0) as f64 / secs,
                net_tx_bps: net.1.saturating_sub(prev_net.1) as f64 / secs,
                processes: procs.len(),
                top,
            };
            *out.write().await = snap;
            prev_cpu = cpu;
            prev_net = net;
            prev_procs = procs;
        }
    });
    shared
}
