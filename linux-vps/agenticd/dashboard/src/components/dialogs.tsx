import { useEffect, useState } from "react"
import { Trash2 } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select"
import { Separator } from "@/components/ui/separator"
import { Textarea } from "@/components/ui/textarea"
import { api, type Kind, type Provider, type Task } from "@/lib/api"

const PRESETS: Record<string, { kind: Kind; url: string; id?: string; extra?: string }> = {
  custom: { kind: "openai", url: "" },
  "custom-anthropic": { kind: "anthropic", url: "" },
  openai: { kind: "openai", url: "https://api.openai.com/v1", id: "openai" },
  anthropic: {
    kind: "anthropic",
    url: "https://api.anthropic.com/v1",
    id: "anthropic",
    extra: '{"thinking": {"type": "adaptive", "display": "summarized"}}',
  },
  ollama: { kind: "openai", url: "http://127.0.0.1:11434/v1", id: "ollama" },
}

function Field({ label, children, hint }: { label: string; children: React.ReactNode; hint?: string }) {
  return (
    <div className="grid gap-1.5">
      <Label className="text-xs text-muted-foreground">{label}</Label>
      {children}
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
    </div>
  )
}

function parseObject(v: string, what: string): Record<string, unknown> | undefined {
  if (!v.trim()) return undefined
  const o = JSON.parse(v)
  if (typeof o !== "object" || o === null || Array.isArray(o)) throw new Error(`${what} must be a JSON object`)
  return o
}

export function ProvidersDialog({ open, onOpenChange, onSaved }: { open: boolean; onOpenChange: (o: boolean) => void; onSaved: () => void }) {
  const [list, setList] = useState<Provider[]>([])
  const [preset, setPreset] = useState("custom")
  const [f, setF] = useState({ id: "", kind: "openai" as Kind, url: "", key: "", model: "", headers: "", extra: "", system: "" })
  const [msg, setMsg] = useState("")
  const load = () => api.providers().then(setList).catch((e) => setMsg(e.message))
  useEffect(() => {
    if (open) load()
  }, [open])

  const pick = (p: string) => {
    setPreset(p)
    const v = PRESETS[p]
    setF((x) => ({ ...x, kind: v.kind, url: v.url, id: v.id ?? x.id, extra: v.extra ?? "" }))
  }
  const edit = (p: Provider) => {
    setF({ id: p.id, kind: p.kind, url: p.base_url, key: "", model: p.default_model ?? "", headers: "", extra: p.extra_body ? JSON.stringify(p.extra_body) : "", system: p.system ?? "" })
    setMsg(p.header_names.length ? `Saved headers: ${p.header_names.join(", ")}. Leave the headers box empty to keep them.` : "")
  }
  const save = async () => {
    try {
      await api.saveProvider(f.id.trim(), {
        kind: f.kind,
        base_url: f.url.trim(),
        api_key: f.key || undefined,
        default_model: f.model.trim() || undefined,
        headers: parseObject(f.headers, "Extra headers"),
        extra_body: parseObject(f.extra, "Extra body fields"),
        system: f.system || undefined,
      })
      setF((x) => ({ ...x, key: "" }))
      setMsg(`Saved ${f.id}. It's ready for the next task.`)
      load()
      onSaved()
    } catch (e) {
      setMsg((e as Error).message)
    }
  }
  const set = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>) =>
    setF((x) => ({ ...x, [k]: e.target.value }))

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Providers</DialogTitle>
          <DialogDescription>
            Any OpenAI- or Anthropic-format endpoint, including your own. Keys stay on this server and are never shown again.
          </DialogDescription>
        </DialogHeader>
        {list.length > 0 && (
          <div className="grid gap-2">
            {list.map((p) => (
              <div key={p.id} className="flex items-center gap-3 rounded-lg border px-3 py-2">
                <button className="min-w-0 flex-1 text-left" onClick={() => edit(p)}>
                  <div className="text-sm font-medium">{p.id}</div>
                  <div className="truncate text-xs text-muted-foreground">
                    {p.kind} · {p.base_url}
                    {p.default_model ? ` · ${p.default_model}` : ""}
                  </div>
                </button>
                <Badge variant="outline">{p.has_key ? "key saved" : "no key"}</Badge>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={`Remove ${p.id}`}
                  onClick={async () => {
                    if (confirm(`Remove ${p.id}?`)) {
                      await api.deleteProvider(p.id)
                      load()
                      onSaved()
                    }
                  }}
                >
                  <Trash2 />
                </Button>
              </div>
            ))}
            <Separator className="my-1" />
          </div>
        )}
        <div className="grid gap-3">
          <Field label="Start from">
            <NativeSelect value={preset} onChange={(e) => pick(e.target.value)} className="w-full">
              <NativeSelectOption value="custom">Custom, OpenAI format</NativeSelectOption>
              <NativeSelectOption value="custom-anthropic">Custom, Anthropic format</NativeSelectOption>
              <NativeSelectOption value="openai">OpenAI</NativeSelectOption>
              <NativeSelectOption value="anthropic">Anthropic</NativeSelectOption>
              <NativeSelectOption value="ollama">Ollama on this server</NativeSelectOption>
            </NativeSelect>
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Name">
              <Input value={f.id} onChange={set("id")} placeholder="deepseek" />
            </Field>
            <Field label="Format">
              <NativeSelect value={f.kind} onChange={set("kind")} className="w-full">
                <NativeSelectOption value="openai">OpenAI Chat Completions</NativeSelectOption>
                <NativeSelectOption value="anthropic">Anthropic Messages</NativeSelectOption>
              </NativeSelect>
            </Field>
          </div>
          <Field label="Base URL">
            <Input value={f.url} onChange={set("url")} placeholder="https://api.example.com/v1" />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="API key" hint="Blank keeps the saved one">
              <Input type="password" autoComplete="off" value={f.key} onChange={set("key")} />
            </Field>
            <Field label="Default model">
              <Input value={f.model} onChange={set("model")} />
            </Field>
          </div>
          <Field label="Extra headers, JSON (optional)">
            <Input value={f.headers} onChange={set("headers")} placeholder='{"X-Org": "123"}' className="font-mono text-xs" />
          </Field>
          <Field label="Extra body fields, JSON (optional)" hint="Merged into every request: token limits, effort, reasoning switches">
            <Input value={f.extra} onChange={set("extra")} placeholder='{"max_completion_tokens": 32000}' className="font-mono text-xs" />
          </Field>
          <Field label="System prompt (optional)" hint="Nothing is sent when this is empty">
            <Textarea value={f.system} onChange={set("system")} rows={2} />
          </Field>
        </div>
        <DialogFooter className="items-center sm:justify-between">
          <p className="text-xs text-muted-foreground">{msg}</p>
          <Button onClick={save} disabled={!f.id.trim() || !f.url.trim()}>
            Save provider
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function NewTaskDialog({
  open,
  onOpenChange,
  providers,
  onStarted,
  onNeedProvider,
}: {
  open: boolean
  onOpenChange: (o: boolean) => void
  providers: Provider[]
  onStarted: (t: Task) => void
  onNeedProvider: () => void
}) {
  const [prompt, setPrompt] = useState("")
  const [repo, setRepo] = useState("")
  const [provider, setProvider] = useState("")
  const [model, setModel] = useState("")
  const [msg, setMsg] = useState("")
  useEffect(() => {
    if (open && !provider && providers[0]) setProvider(providers[0].id)
  }, [open, providers, provider])
  const start = async () => {
    try {
      const t = await api.createTask({ prompt, repo: repo.trim(), provider, model: model.trim() || undefined })
      setPrompt("")
      setMsg("")
      onStarted(t)
    } catch (e) {
      setMsg((e as Error).message)
    }
  }
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>New task</DialogTitle>
          <DialogDescription>The model works on the repository as root until it stops calling tools.</DialogDescription>
        </DialogHeader>
        {providers.length === 0 ? (
          <div className="flex items-center justify-between rounded-lg border px-3 py-3 text-sm">
            Add a provider first.
            <Button size="sm" onClick={onNeedProvider}>
              Add provider
            </Button>
          </div>
        ) : (
          <div className="grid gap-3">
            <Field label="What to do">
              <Textarea value={prompt} onChange={(e) => setPrompt(e.target.value)} rows={4} placeholder="Fix the failing invoice test and push a branch" />
            </Field>
            <Field label="Repository" hint="A git URL to clone, or a folder on this server. Blank gives an empty folder.">
              <Input value={repo} onChange={(e) => setRepo(e.target.value)} placeholder="https://github.com/owner/repo" />
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Provider">
                <NativeSelect value={provider} onChange={(e) => setProvider(e.target.value)} className="w-full">
                  {providers.map((p) => (
                    <NativeSelectOption key={p.id} value={p.id}>
                      {p.id}
                    </NativeSelectOption>
                  ))}
                </NativeSelect>
              </Field>
              <Field label="Model">
                <Input
                  value={model}
                  onChange={(e) => setModel(e.target.value)}
                  placeholder={providers.find((p) => p.id === provider)?.default_model ?? "model id"}
                />
              </Field>
            </div>
          </div>
        )}
        <DialogFooter className="items-center sm:justify-between">
          <p className="text-xs text-destructive">{msg}</p>
          <Button onClick={start} disabled={!prompt.trim() || !provider}>
            Start task
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
