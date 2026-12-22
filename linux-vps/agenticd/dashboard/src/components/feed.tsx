import { useEffect, useMemo, useRef, useState } from "react"
import { Brain, ChevronRight, Code2, Square } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card } from "@/components/ui/card"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog"
import { Spinner } from "@/components/ui/spinner"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { ToolCard } from "@/components/tool-card"
import { api, EVENT_KINDS, type EngineEvent, type Task } from "@/lib/api"
import { buildTimeline, fmtDuration, tokens, type Step } from "@/lib/timeline"

export function Feed({ task, onChanged }: { task: Task; onChanged: () => void }) {
  const [events, setEvents] = useState<EngineEvent[]>([])
  const [now, setNow] = useState(Date.now())
  const bottom = useRef<HTMLDivElement>(null)

  useEffect(() => {
    setEvents([])
    const src = new EventSource(`/api/tasks/${task.id}/stream`)
    const seen = new Set<number>()
    const onEvent = (m: MessageEvent) => {
      const ev = JSON.parse(m.data) as EngineEvent
      if (seen.has(ev.seq)) return
      seen.add(ev.seq)
      setEvents((prev) => [...prev, ev])
      if (ev.kind === "task.finished") {
        src.close()
        onChanged()
      }
    }
    EVENT_KINDS.forEach((k) => src.addEventListener(k, onEvent as EventListener))
    return () => src.close()
  }, [task.id, onChanged])

  const t = useMemo(() => buildTimeline(events), [events])
  const running = !t.finished && (task.status === "running" || task.status === "queued")

  useEffect(() => {
    if (!running) return
    const i = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(i)
  }, [running])

  useEffect(() => {
    const el = bottom.current
    if (!el) return
    const parent = el.closest("[data-feed-scroll]")
    if (!parent) return
    if (parent.scrollHeight - parent.scrollTop - parent.clientHeight < 200) el.scrollIntoView({ block: "end" })
  }, [events.length])

  const total = t.steps.reduce(
    (acc, s) => {
      const k = tokens(s.usage)
      return { input: acc.input + k.input, output: acc.output + k.output }
    },
    { input: 0, output: 0 },
  )
  const end = t.finished?.ts_ms ?? (running ? now : task.finished_ms ?? now)
  const elapsed = end - (t.started_ms ?? task.created_ms)
  const last = t.steps[t.steps.length - 1]
  const waitingOnModel = running && last && !last.answered_ms
  const runningTool = running && last?.tools.some((r) => !r.finished)

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-5 px-6 pt-4 pb-32">
      <header className="sticky top-0 z-10 -mx-6 flex items-center gap-3 border-b bg-background/95 px-6 py-3 backdrop-blur">
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-medium">{task.provider} / {task.model}</div>
          <div className="truncate text-xs text-muted-foreground tabular-nums">
            {t.steps.length} steps · {fmtDuration(Math.max(0, elapsed))}
            {total.input + total.output > 0 && ` · ${total.input.toLocaleString()} in / ${total.output.toLocaleString()} out tokens`}
            {t.workdir && ` · ${t.workdir}`}
          </div>
        </div>
        <StatusBadge status={t.finished?.status ?? task.status} />
        {running && (
          <Button size="sm" variant="outline" onClick={() => api.cancelTask(task.id).catch(() => {})}>
            <Square /> Stop
          </Button>
        )}
      </header>

      <div className="ml-auto max-w-[85%] rounded-2xl rounded-br-md bg-primary px-4 py-3 text-sm whitespace-pre-wrap text-primary-foreground">
        {t.prompt ?? task.prompt}
      </div>
      <div className="flex flex-wrap gap-2 text-xs text-muted-foreground">
        <Badge variant="outline">{t.systemPrompt ? "Custom system prompt" : "No system prompt"}</Badge>
        {t.workdir && <Badge variant="outline" className="font-mono">{t.workdir}</Badge>}
      </div>

      {t.steps.map((s) => (
        <StepView key={s.step} s={s} />
      ))}

      {waitingOnModel && (
        <div className="flex items-center gap-2 text-sm text-muted-foreground">
          <Spinner /> Waiting for the model
        </div>
      )}
      {runningTool && (
        <div className="flex items-center gap-2 text-sm text-muted-foreground">
          <Spinner /> Running tools
        </div>
      )}

      {t.error && (
        <Card className="border-destructive/30 bg-destructive/5 px-4 py-3 text-sm shadow-none">
          <div className="text-xs font-medium text-destructive">Error</div>
          <div className="font-mono text-xs whitespace-pre-wrap">{t.error}</div>
        </Card>
      )}
      {t.finished && (
        <Card
          className={`px-4 py-3 text-sm shadow-none ${t.finished.status === "done" ? "border-emerald-200 bg-emerald-50" : "border-destructive/30 bg-destructive/5"}`}
        >
          <div className="text-xs font-medium">{t.finished.status === "done" ? "Finished" : `Ended: ${t.finished.status}`}</div>
          {t.finished.result && t.finished.result !== last?.text && <div className="whitespace-pre-wrap">{t.finished.result}</div>}
        </Card>
      )}
      <div ref={bottom} />
    </div>
  )
}

function StepView({ s }: { s: Step }) {
  const k = tokens(s.usage)
  const took = s.answered_ms ? s.answered_ms - s.asked_ms : undefined
  return (
    <section className="flex flex-col gap-3">
      <div className="flex items-center gap-2 text-xs text-muted-foreground">
        <span className="font-medium text-foreground">Step {s.step}</span>
        {took != null && <span className="tabular-nums">model {fmtDuration(took)}</span>}
        {k.input + k.output > 0 && (
          <span className="tabular-nums">· {k.input.toLocaleString()} in / {k.output.toLocaleString()} out</span>
        )}
        <div className="h-px flex-1 bg-border" />
        {s.answered_ms && <RawDialog s={s} />}
      </div>
      {s.thinking && (
        <Collapsible className="group rounded-lg border-l-2 pl-3">
          <CollapsibleTrigger className="flex items-center gap-1.5 text-xs text-muted-foreground hover:text-foreground">
            <ChevronRight className="size-3.5 transition-transform group-data-[state=open]:rotate-90" />
            <Brain className="size-3.5" /> Thinking
          </CollapsibleTrigger>
          <CollapsibleContent>
            <p className="mt-2 text-sm whitespace-pre-wrap text-muted-foreground italic">{s.thinking}</p>
          </CollapsibleContent>
        </Collapsible>
      )}
      {s.text && <p className="text-sm leading-relaxed whitespace-pre-wrap">{s.text}</p>}
      {s.tools.map((r) => (
        <ToolCard key={r.id} run={r} />
      ))}
    </section>
  )
}

function RawDialog({ s }: { s: Step }) {
  return (
    <Dialog>
      <DialogTrigger asChild>
        <Button size="xs" variant="ghost" className="text-muted-foreground">
          <Code2 /> Raw
        </Button>
      </DialogTrigger>
      <DialogContent className="sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>Step {s.step}: exactly what was sent and received</DialogTitle>
          <DialogDescription>
            The request shows only the messages that are new since the step before. Keys and header values are never
            stored, so they are not shown.
          </DialogDescription>
        </DialogHeader>
        <Tabs defaultValue="request">
          <TabsList>
            <TabsTrigger value="request">Request</TabsTrigger>
            <TabsTrigger value="response">Response</TabsTrigger>
          </TabsList>
          {(["request", "response"] as const).map((k) => (
            <TabsContent key={k} value={k}>
              <pre className="max-h-[60vh] overflow-auto rounded-md bg-muted/60 p-3 font-mono text-xs leading-relaxed break-words whitespace-pre-wrap">
                {JSON.stringify(s[k], null, 2)}
              </pre>
            </TabsContent>
          ))}
        </Tabs>
      </DialogContent>
    </Dialog>
  )
}

export function StatusBadge({ status }: { status: string }) {
  if (status === "running" || status === "queued")
    return (
      <Badge variant="outline" className="gap-1.5 border-blue-200 text-blue-700">
        <span className="size-1.5 animate-pulse rounded-full bg-blue-600" /> {status}
      </Badge>
    )
  if (status === "done") return <Badge variant="outline" className="border-emerald-200 text-emerald-700">done</Badge>
  if (status === "cancelled") return <Badge variant="outline">cancelled</Badge>
  return <Badge variant="destructive">{status}</Badge>
}
