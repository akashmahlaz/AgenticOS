import { Activity, FilePen, FileText, Terminal, Wrench } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Card } from "@/components/ui/card"
import { Spinner } from "@/components/ui/spinner"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import type { ToolRun } from "@/lib/timeline"
import { fmtDuration } from "@/lib/timeline"

const ICONS: Record<string, typeof Terminal> = {
  bash: Terminal,
  read_file: FileText,
  write_file: FilePen,
  system_state: Activity,
}

function summary(run: ToolRun): string {
  const i = run.input
  if (typeof i.command === "string") return i.command
  if (typeof i.path === "string") return i.path
  return Object.keys(i).length ? JSON.stringify(i) : run.name
}

export function ToolCard({ run }: { run: ToolRun }) {
  const Icon = ICONS[run.name] ?? Wrench
  const f = run.finished
  const exit = f?.meta?.exit_code
  const ms = f?.meta?.duration_ms as number | undefined
  return (
    <Card className="gap-0 overflow-hidden py-0 shadow-none">
      <div className="flex items-center gap-3 px-4 py-3">
        <Icon className="size-4 shrink-0 text-muted-foreground" />
        <span className="text-xs font-medium tracking-wide text-muted-foreground uppercase">{run.name}</span>
        <code className="min-w-0 flex-1 truncate font-mono text-[13px]" title={summary(run)}>
          {summary(run)}
        </code>
        {!f ? (
          <Badge variant="outline" className="gap-1.5">
            <Spinner className="size-3" /> running
          </Badge>
        ) : f.is_error ? (
          <Badge variant="destructive">{exit != null ? `exit ${exit}` : "failed"}</Badge>
        ) : (
          <Badge variant="secondary">{exit != null ? `exit ${exit}` : "ok"}</Badge>
        )}
        {ms != null && <span className="text-xs text-muted-foreground tabular-nums">{fmtDuration(ms)}</span>}
      </div>
      <Tabs defaultValue={f?.is_error ? "output" : run.procs.length ? "procs" : "output"} className="gap-0 border-t">
        <TabsList className="mx-3 my-2 h-8">
          <TabsTrigger value="output" className="text-xs">Output</TabsTrigger>
          <TabsTrigger value="procs" className="text-xs" disabled={run.name !== "bash"}>
            Kernel processes{run.procs.length ? ` · ${run.procs.length}` : ""}
          </TabsTrigger>
          <TabsTrigger value="input" className="text-xs">Input</TabsTrigger>
        </TabsList>
        <TabsContent value="output">
          <pre className="max-h-80 overflow-auto bg-muted/50 px-4 py-3 font-mono text-xs leading-relaxed break-words whitespace-pre-wrap">
            {f ? f.output || "(no output)" : "Waiting for output…"}
          </pre>
        </TabsContent>
        <TabsContent value="procs">
          <ProcTable run={run} />
        </TabsContent>
        <TabsContent value="input">
          <pre className="max-h-80 overflow-auto bg-muted/50 px-4 py-3 font-mono text-xs leading-relaxed break-words whitespace-pre-wrap">
            {JSON.stringify(run.input, null, 2)}
          </pre>
        </TabsContent>
      </Tabs>
    </Card>
  )
}

function ProcTable({ run }: { run: ToolRun }) {
  if (!run.procs.length) {
    return <p className="px-4 py-3 text-xs text-muted-foreground">No processes reported by the kernel for this call.</p>
  }
  return (
    <div className="max-h-80 overflow-auto bg-muted/50">
      <table className="w-full font-mono text-xs">
        <thead className="sticky top-0 bg-muted text-left text-muted-foreground">
          <tr>
            <th className="px-4 py-1.5 font-normal">pid</th>
            <th className="px-2 py-1.5 font-normal">command</th>
            <th className="px-2 py-1.5 text-right font-normal">exit</th>
            <th className="px-4 py-1.5 text-right font-normal">time</th>
          </tr>
        </thead>
        <tbody>
          {run.procs.map((p) => (
            <tr key={`${p.pid}-${p.started_ms}`} className="border-t border-border/60 align-top">
              <td className="px-4 py-1.5 text-muted-foreground tabular-nums">{p.pid}</td>
              <td className="px-2 py-1.5 break-all" title={`${p.exe}\ncwd ${p.cwd}\nppid ${p.ppid} uid ${p.uid}`}>
                {p.argv.length ? p.argv.join(" ") : p.exe || "(exited before it could be read)"}
              </td>
              <td className={`px-2 py-1.5 text-right tabular-nums ${p.exit_code ? "text-destructive" : ""}`}>
                {p.exit_code == null ? "…" : p.signal ? `sig ${p.signal}` : p.exit_code}
              </td>
              <td className="px-4 py-1.5 text-right text-muted-foreground tabular-nums">
                {p.runtime_ms == null ? "" : fmtDuration(p.runtime_ms)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
