//! Kernel process trace (Level 2: netlink process connector).
//!
//! The kernel reports every fork, exec and exit on the system through the
//! `NETLINK_CONNECTOR` socket (`CN_IDX_PROC`). agenticd listens as root and keeps
//! the ones that belong to a tool call: each `bash` call runs in its own process
//! group, so an exec whose process group is a registered tool call is that call's.
//!
//! Layouts follow `linux/netlink.h`, `linux/connector.h` and `linux/cn_proc.h`.
//! A process that exits within microseconds can be gone before its command line is
//! read; it is still recorded, with what could be read. (eBPF can close that gap.)

use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const CN_IDX_PROC: u32 = 0x1;
const CN_VAL_PROC: u32 = 0x1;
const PROC_CN_MCAST_LISTEN: u32 = 1;
const NLMSG_DONE: u16 = 0x3;
const PROC_EVENT_EXEC: u32 = 0x0000_0002;
const PROC_EVENT_EXIT: u32 = 0x8000_0000;

const NLMSG_HDRLEN: usize = 16;
const CN_MSG_LEN: usize = 20;

/// Who a traced process belongs to.
#[derive(Clone, Debug)]
pub struct Owner {
    pub task_id: String,
    pub call_id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProcEvent {
    Exec {
        pid: i32,
        ppid: i32,
        argv: Vec<String>,
        exe: String,
        cwd: String,
        uid: u32,
    },
    Exit {
        pid: i32,
        exit_code: i32,
        signal: i32,
        runtime_ms: u64,
    },
}

pub struct Traced {
    pub owner: Owner,
    pub event: ProcEvent,
}

#[derive(Default)]
struct State {
    /// Process group id -> owner.
    groups: HashMap<i32, Owner>,
    /// pid -> (owner, when its exec was seen), for matching exits.
    live: HashMap<i32, (Owner, Instant)>,
    /// Exec events whose group was not registered yet (registration can race the kernel).
    pending: VecDeque<(Instant, i32, ProcEvent)>,
}

#[derive(Clone)]
pub struct Tracer {
    state: Arc<Mutex<State>>,
    tx: mpsc::UnboundedSender<Traced>,
    pub available: bool,
}

impl Tracer {
    /// Start listening. Without root or the connector, returns a tracer that records nothing.
    pub fn start() -> (Self, mpsc::UnboundedReceiver<Traced>, Option<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let state = Arc::new(Mutex::new(State::default()));
        match open_socket() {
            Ok(fd) => {
                let t = Tracer { state: state.clone(), tx: tx.clone(), available: true };
                let worker = t.clone();
                std::thread::Builder::new()
                    .name("proctrace".into())
                    .spawn(move || worker.run(fd))
                    .expect("spawn proctrace thread");
                (t, rx, None)
            }
            Err(e) => (Tracer { state, tx, available: false }, rx, Some(e)),
        }
    }

    /// Mark a process group as one tool call's.
    pub fn register(&self, pgid: i32, owner: Owner) {
        let mut st = self.state.lock().unwrap();
        st.groups.insert(pgid, owner.clone());
        // Deliver any exec that arrived before registration.
        let mut keep = VecDeque::new();
        while let Some((at, g, ev)) = st.pending.pop_front() {
            if g == pgid {
                if let ProcEvent::Exec { pid, .. } = &ev {
                    st.live.insert(*pid, (owner.clone(), at));
                }
                let _ = self.tx.send(Traced { owner: owner.clone(), event: ev });
            } else {
                keep.push_back((at, g, ev));
            }
        }
        st.pending = keep;
    }

    pub fn unregister(&self, pgid: i32) {
        self.state.lock().unwrap().groups.remove(&pgid);
    }

    fn run(&self, fd: i32) {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = unsafe { libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), 0) };
            if n <= 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOBUFS) {
                    continue; // the kernel dropped events under load; keep going
                }
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            let mut off = 0usize;
            let n = n as usize;
            while off + NLMSG_HDRLEN <= n {
                let len = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
                let typ = u16::from_ne_bytes(buf[off + 4..off + 6].try_into().unwrap());
                if len < NLMSG_HDRLEN || off + len > n {
                    break;
                }
                if typ == NLMSG_DONE {
                    let data = &buf[off + NLMSG_HDRLEN..off + len];
                    if data.len() >= CN_MSG_LEN {
                        self.handle(&data[CN_MSG_LEN..]);
                    }
                }
                off += (len + 3) & !3;
            }
        }
    }

    /// Parse one `struct proc_event`.
    fn handle(&self, ev: &[u8]) {
        if ev.len() < 16 {
            return;
        }
        let u32_at = |o: usize| ev.get(o..o + 4).map(|b| u32::from_ne_bytes(b.try_into().unwrap()));
        let what = u32_at(0).unwrap_or(0);
        // event_data starts at offset 16 (what, cpu, then 8-byte-aligned timestamp_ns).
        match what {
            PROC_EVENT_EXEC => {
                let (Some(pid), Some(tgid)) = (u32_at(16), u32_at(20)) else { return };
                if pid != tgid {
                    return; // a thread, not a new program
                }
                let pid = pid as i32;
                let Some(info) = read_proc(pid) else { return };
                let event = ProcEvent::Exec {
                    pid,
                    ppid: info.ppid,
                    argv: info.argv,
                    exe: info.exe,
                    cwd: info.cwd,
                    uid: info.uid,
                };
                let mut st = self.state.lock().unwrap();
                if let Some(owner) = st.groups.get(&info.pgid).cloned() {
                    st.live.insert(pid, (owner.clone(), Instant::now()));
                    let _ = self.tx.send(Traced { owner, event });
                } else {
                    let now = Instant::now();
                    st.pending.push_back((now, info.pgid, event));
                    while st.pending.front().is_some_and(|(t, _, _)| now.duration_since(*t) > Duration::from_secs(3)) {
                        st.pending.pop_front();
                    }
                    if st.pending.len() > 512 {
                        st.pending.pop_front();
                    }
                }
            }
            PROC_EVENT_EXIT => {
                let (Some(pid), Some(tgid), Some(code)) = (u32_at(16), u32_at(20), u32_at(24)) else { return };
                if pid != tgid {
                    return;
                }
                let mut st = self.state.lock().unwrap();
                if let Some((owner, started)) = st.live.remove(&(pid as i32)) {
                    // exit_code is a wait status: high byte is the exit code, low 7 bits the signal.
                    let event = ProcEvent::Exit {
                        pid: pid as i32,
                        exit_code: ((code >> 8) & 0xff) as i32,
                        signal: (code & 0x7f) as i32,
                        runtime_ms: started.elapsed().as_millis() as u64,
                    };
                    let _ = self.tx.send(Traced { owner, event });
                }
            }
            _ => {}
        }
    }
}

struct ProcInfo {
    ppid: i32,
    pgid: i32,
    uid: u32,
    argv: Vec<String>,
    exe: String,
    cwd: String,
}

fn read_proc(pid: i32) -> Option<ProcInfo> {
    let base = format!("/proc/{pid}");
    let stat = std::fs::read_to_string(format!("{base}/stat")).ok()?;
    // Fields after the last ')' : state ppid pgrp ...
    let rest = &stat[stat.rfind(')')? + 2..];
    let mut f = rest.split_whitespace();
    let _state = f.next()?;
    let ppid = f.next()?.parse().ok()?;
    let pgid = f.next()?.parse().ok()?;
    let argv = std::fs::read(format!("{base}/cmdline"))
        .map(|b| {
            b.split(|c| *c == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect()
        })
        .unwrap_or_default();
    let link = |p: &str| {
        std::fs::read_link(format!("{base}/{p}"))
            .map(|l| l.display().to_string())
            .unwrap_or_default()
    };
    let uid = std::fs::read_to_string(format!("{base}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        })
        .unwrap_or(0);
    Some(ProcInfo { ppid, pgid, uid, argv, exe: link("exe"), cwd: link("cwd") })
}

fn open_socket() -> Result<i32, String> {
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, libc::NETLINK_CONNECTOR);
        if fd < 0 {
            return Err(format!("netlink socket: {}", std::io::Error::last_os_error()));
        }
        let size: libc::c_int = 8 * 1024 * 1024;
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVBUFFORCE,
            (&size as *const libc::c_int).cast(),
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        addr.nl_groups = CN_IDX_PROC;
        addr.nl_pid = 0; // let the kernel pick
        if libc::bind(fd, (&addr as *const libc::sockaddr_nl).cast(), std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t) < 0 {
            let e = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(format!("netlink bind: {e}"));
        }
        // nlmsghdr + cn_msg + enum proc_cn_mcast_op
        let mut msg = Vec::with_capacity(NLMSG_HDRLEN + CN_MSG_LEN + 4);
        let total = (NLMSG_HDRLEN + CN_MSG_LEN + 4) as u32;
        msg.extend_from_slice(&total.to_ne_bytes());
        msg.extend_from_slice(&NLMSG_DONE.to_ne_bytes());
        msg.extend_from_slice(&0u16.to_ne_bytes()); // flags
        msg.extend_from_slice(&0u32.to_ne_bytes()); // seq
        msg.extend_from_slice(&(libc::getpid() as u32).to_ne_bytes()); // pid
        msg.extend_from_slice(&CN_IDX_PROC.to_ne_bytes());
        msg.extend_from_slice(&CN_VAL_PROC.to_ne_bytes());
        msg.extend_from_slice(&0u32.to_ne_bytes()); // seq
        msg.extend_from_slice(&0u32.to_ne_bytes()); // ack
        msg.extend_from_slice(&4u16.to_ne_bytes()); // len
        msg.extend_from_slice(&0u16.to_ne_bytes()); // flags
        msg.extend_from_slice(&PROC_CN_MCAST_LISTEN.to_ne_bytes());
        if libc::send(fd, msg.as_ptr().cast(), msg.len(), 0) < 0 {
            let e = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(format!("netlink listen: {e}"));
        }
        Ok(fd)
    }
}
