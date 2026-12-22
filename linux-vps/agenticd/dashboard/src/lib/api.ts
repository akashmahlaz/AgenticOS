// Typed client for the agenticd HTTP API (see linux-vps/agenticd/README.md).

export type Kind = "openai" | "anthropic"

export interface Provider {
  id: string
  kind: Kind
  base_url: string
  has_key: boolean
  default_model: string | null
  header_names: string[]
  extra_body: Record<string, unknown> | null
  system: string | null
}

export type TaskStatus = "queued" | "running" | "done" | "failed" | "cancelled" | "interrupted"

export interface Task {
  id: string
  prompt: string
  repo: string
  provider: string
  model: string
  system: string | null
  max_steps: number
  status: TaskStatus
  created_ms: number
  finished_ms: number | null
  workdir: string | null
  result: string | null
}

export interface EngineEvent {
  task_id: string
  seq: number
  ts_ms: number
  kind: string
  data: Record<string, any>
}

export interface SystemInfo {
  snapshot: {
    ts_ms: number
    hostname: string
    kernel: string
    uptime_s: number
    cpus: number
    cpu_percent: number
    load: [number, number, number]
    mem_total_kb: number
    mem_available_kb: number
    swap_total_kb: number
    swap_free_kb: number
    disk_root_total: number
    disk_root_free: number
    net_rx_bps: number
    net_tx_bps: number
    processes: number
    top: { pid: number; name: string; cpu_percent: number; rss_kb: number }[]
  }
  proctrace: { available: boolean; note: string | null }
}

export type GitHubState = {
  connected: boolean
  app: { id: number; slug: string; html_url: string; owner: string } | null
  install_url: string | null
  installations: { id: number; account: string; repository_selection: string }[]
  provider: string | null
  model: string | null
  webhook_url: string
}

export class Unauthorized extends Error {}

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const r = await fetch(path, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (r.status === 401) throw new Unauthorized("Sign in again")
  const text = await r.text()
  const data = text ? JSON.parse(text) : null
  if (!r.ok) throw new Error((data && data.error) || r.statusText)
  return data as T
}

export const api = {
  health: () => call<{ ok: boolean; version: string; password_login: boolean }>("GET", "/api/health"),
  login: (username: string, password: string) => call<{ ok: boolean }>("POST", "/api/login", { username, password }),
  loginToken: (token: string) => call<{ ok: boolean }>("POST", "/api/login", { token }),
  logout: () => call<{ ok: boolean }>("POST", "/api/logout"),
  me: () => call<{ username: string | null }>("GET", "/api/me"),
  providers: () => call<Provider[]>("GET", "/api/providers"),
  github: () => call<GitHubState>("GET", "/api/github"),
  githubManifest: (org?: string) => call<{ action: string; manifest: string }>("POST", "/api/github/manifest", { org }),
  githubSettings: (provider: string | null, model: string | null) =>
    call<GitHubState>("PUT", "/api/github/settings", { provider, model }),
  githubDisconnect: () => call<null>("DELETE", "/api/github"),
  saveProvider: (id: string, body: Record<string, unknown>) =>
    call<Provider>("PUT", `/api/providers/${encodeURIComponent(id)}`, body),
  deleteProvider: (id: string) => call<null>("DELETE", `/api/providers/${encodeURIComponent(id)}`),
  tasks: () => call<Task[]>("GET", "/api/tasks"),
  createTask: (body: Record<string, unknown>) => call<Task>("POST", "/api/tasks", body),
  cancelTask: (id: string) => call<{ ok: boolean }>("POST", `/api/tasks/${id}/cancel`),
  system: () => call<SystemInfo>("GET", "/api/system"),
}

export const EVENT_KINDS = [
  "task.started",
  "workspace.ready",
  "model.request",
  "model.response",
  "tool.started",
  "tool.finished",
  "proc.exec",
  "proc.exit",
  "task.error",
  "task.finished",
] as const
