// Turns the engine's ordered event log into the timeline the dashboard draws.

import type { EngineEvent } from "@/lib/api"

export interface ProcRow {
  pid: number
  ppid: number
  argv: string[]
  exe: string
  cwd: string
  uid: number
  started_ms: number
  exit_code?: number
  signal?: number
  runtime_ms?: number
}

export interface ToolRun {
  id: string
  name: string
  input: Record<string, any>
  started_ms: number
  finished?: { is_error: boolean; output: string; meta: Record<string, any>; ts_ms: number }
  procs: ProcRow[]
}

export interface Step {
  step: number
  asked_ms: number
  answered_ms?: number
  thinking?: string
  text?: string
  stop?: string
  usage?: Record<string, any> | null
  request?: unknown
  response?: unknown
  tools: ToolRun[]
}

export interface Timeline {
  prompt?: string
  provider?: string
  model?: string
  systemPrompt?: string | null
  workdir?: string
  started_ms?: number
  steps: Step[]
  error?: string
  finished?: { status: string; result: string; ts_ms: number }
}

export function buildTimeline(events: EngineEvent[]): Timeline {
  const t: Timeline = { steps: [] }
  const tools = new Map<string, ToolRun>()
  const procs = new Map<number, ProcRow>()
  for (const ev of events) {
    const d = ev.data
    const step = t.steps[t.steps.length - 1]
    switch (ev.kind) {
      case "task.started":
        t.prompt = d.prompt
        t.provider = d.provider
        t.model = d.model
        t.systemPrompt = d.system_prompt
        t.started_ms = ev.ts_ms
        break
      case "workspace.ready":
        t.workdir = d.path
        break
      case "model.request":
        t.steps.push({ step: d.step, asked_ms: ev.ts_ms, tools: [] })
        break
      case "model.response":
        if (step) {
          Object.assign(step, {
            answered_ms: ev.ts_ms,
            thinking: d.thinking || undefined,
            text: d.text || undefined,
            stop: d.stop,
            usage: d.usage,
            request: d.request,
            response: d.response,
          })
        }
        break
      case "tool.started": {
        const run: ToolRun = { id: d.id, name: d.name, input: d.input ?? {}, started_ms: ev.ts_ms, procs: [] }
        tools.set(d.id, run)
        step?.tools.push(run)
        break
      }
      case "tool.finished": {
        const run = tools.get(d.id)
        if (run) run.finished = { is_error: d.is_error, output: d.output, meta: d.meta ?? {}, ts_ms: ev.ts_ms }
        break
      }
      case "proc.exec": {
        const row: ProcRow = { pid: d.pid, ppid: d.ppid, argv: d.argv ?? [], exe: d.exe, cwd: d.cwd, uid: d.uid, started_ms: ev.ts_ms }
        procs.set(d.pid, row)
        tools.get(d.call_id)?.procs.push(row)
        break
      }
      case "proc.exit": {
        const row = procs.get(d.pid)
        if (row) Object.assign(row, { exit_code: d.exit_code, signal: d.signal, runtime_ms: d.runtime_ms })
        break
      }
      case "task.error":
        t.error = d.message
        break
      case "task.finished":
        t.finished = { status: d.status, result: d.result, ts_ms: ev.ts_ms }
        break
    }
  }
  return t
}

/** Input and output tokens, whichever field names the provider uses. */
export function tokens(usage: Record<string, any> | null | undefined): { input: number; output: number } {
  if (!usage) return { input: 0, output: 0 }
  const input = usage.input_tokens ?? usage.prompt_tokens ?? 0
  const output = usage.output_tokens ?? usage.completion_tokens ?? 0
  return { input: Number(input) || 0, output: Number(output) || 0 }
}

export function fmtDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`
  const s = ms / 1000
  if (s < 60) return `${s.toFixed(1)} s`
  const m = Math.floor(s / 60)
  return `${m}m ${Math.round(s % 60)}s`
}

export function fmtBytes(n: number): string {
  const u = ["B", "KB", "MB", "GB", "TB"]
  let i = 0
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024
    i++
  }
  return `${n.toFixed(n < 10 && i > 0 ? 1 : 0)} ${u[i]}`
}

export function ago(ms: number): string {
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000))
  if (s < 60) return `${s}s ago`
  if (s < 3600) return `${Math.round(s / 60)}m ago`
  if (s < 86400) return `${Math.round(s / 3600)}h ago`
  return new Date(ms).toLocaleDateString()
}
