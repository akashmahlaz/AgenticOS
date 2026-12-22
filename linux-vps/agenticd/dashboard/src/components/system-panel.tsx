import { useEffect, useState } from "react"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Progress } from "@/components/ui/progress"
import { api, type SystemInfo } from "@/lib/api"
import { fmtBytes } from "@/lib/timeline"

export function SystemPanel() {
  const [info, setInfo] = useState<SystemInfo | null>(null)
  useEffect(() => {
    let live = true
    const load = () => api.system().then((i) => live && setInfo(i)).catch(() => {})
    load()
    const id = setInterval(load, 2000)
    return () => {
      live = false
      clearInterval(id)
    }
  }, [])
  if (!info) return null
  const s = info.snapshot
  if (!s.ts_ms) return <p className="p-4 text-xs text-muted-foreground">Reading the system…</p>
  const memUsed = s.mem_total_kb - s.mem_available_kb
  const diskUsed = s.disk_root_total - s.disk_root_free
  const pct = (a: number, b: number) => (b ? (a / b) * 100 : 0)
  const up = `${Math.floor(s.uptime_s / 86400)}d ${Math.floor((s.uptime_s % 86400) / 3600)}h`
  return (
    <div className="flex flex-col gap-4 p-4">
      <Card className="gap-3 py-4 shadow-none">
        <CardHeader className="px-4">
          <CardTitle className="text-sm">{s.hostname || "This server"}</CardTitle>
          <CardDescription className="font-mono text-xs">
            Linux {s.kernel} · {s.cpus} CPUs · up {up}
          </CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-3 px-4">
          <Meter label="CPU" value={s.cpu_percent} detail={`${s.cpu_percent.toFixed(0)}% · load ${s.load.map((l) => l.toFixed(2)).join(" ")}`} />
          <Meter label="Memory" value={pct(memUsed, s.mem_total_kb)} detail={`${fmtBytes(memUsed * 1024)} of ${fmtBytes(s.mem_total_kb * 1024)}`} />
          <Meter label="Disk /" value={pct(diskUsed, s.disk_root_total)} detail={`${fmtBytes(diskUsed)} of ${fmtBytes(s.disk_root_total)}`} />
          <div className="flex justify-between text-xs text-muted-foreground tabular-nums">
            <span>Network</span>
            <span>↓ {fmtBytes(s.net_rx_bps)}/s · ↑ {fmtBytes(s.net_tx_bps)}/s</span>
          </div>
          <div className="flex justify-between text-xs text-muted-foreground tabular-nums">
            <span>Processes</span>
            <span>{s.processes}</span>
          </div>
        </CardContent>
      </Card>

      <Card className="gap-2 py-4 shadow-none">
        <CardHeader className="px-4">
          <CardTitle className="text-sm">Busiest processes</CardTitle>
        </CardHeader>
        <CardContent className="px-4">
          <table className="w-full font-mono text-xs tabular-nums">
            <tbody>
              {s.top.map((p) => (
                <tr key={p.pid} className="border-t border-border/60 first:border-0">
                  <td className="py-1 pr-2 text-muted-foreground">{p.pid}</td>
                  <td className="max-w-0 truncate py-1 pr-2">{p.name}</td>
                  <td className="py-1 pr-2 text-right">{p.cpu_percent.toFixed(1)}%</td>
                  <td className="py-1 text-right text-muted-foreground">{fmtBytes(p.rss_kb * 1024)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </CardContent>
      </Card>

      <p className="px-1 text-xs text-muted-foreground">
        {info.proctrace.available
          ? "Kernel process trace is on: every program a task starts is recorded from the kernel."
          : `Kernel process trace is off: ${info.proctrace.note ?? "not available"}.`}
      </p>
    </div>
  )
}

function Meter({ label, value, detail }: { label: string; value: number; detail: string }) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex justify-between text-xs">
        <span className="text-muted-foreground">{label}</span>
        <span className="tabular-nums">{detail}</span>
      </div>
      <Progress value={Math.min(100, Math.max(0, value))} className="h-1.5" />
    </div>
  )
}
