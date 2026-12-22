import { useCallback, useEffect, useState } from "react"
import { Cpu, Plus, Settings2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { Input } from "@/components/ui/input"
import { ScrollArea } from "@/components/ui/scroll-area"
import { NewTaskDialog, ProvidersDialog } from "@/components/dialogs"
import { Feed, StatusBadge } from "@/components/feed"
import { SystemPanel } from "@/components/system-panel"
import { api, Unauthorized, type Provider, type Task } from "@/lib/api"
import { ago } from "@/lib/timeline"

export default function App() {
  const [state, setState] = useState<"loading" | "login" | "ready">("loading")
  const [version, setVersion] = useState("")
  const [tasks, setTasks] = useState<Task[]>([])
  const [providers, setProviders] = useState<Provider[]>([])
  const [current, setCurrent] = useState<string | null>(null)
  const [newOpen, setNewOpen] = useState(false)
  const [provOpen, setProvOpen] = useState(false)

  const refresh = useCallback(async () => {
    try {
      const [t, p] = await Promise.all([api.tasks(), api.providers()])
      setTasks(t)
      setProviders(p)
      setState("ready")
    } catch (e) {
      if (e instanceof Unauthorized) setState("login")
    }
  }, [])

  useEffect(() => {
    api.health().then((h) => setVersion(h.version)).catch(() => {})
    refresh()
    const id = setInterval(refresh, 4000)
    return () => clearInterval(id)
  }, [refresh])

  if (state === "loading") return null
  if (state === "login") return <Login onDone={refresh} />

  const task = tasks.find((t) => t.id === current)
  return (
    <div className="grid h-screen grid-cols-[280px_1fr] xl:grid-cols-[280px_1fr_320px]">
      <aside className="flex min-h-0 flex-col border-r bg-muted/30">
        <div className="flex items-center justify-between px-4 py-4">
          <div className="flex items-center gap-2">
            <Cpu className="size-4" />
            <span className="text-sm font-semibold tracking-tight">AgenticOS</span>
          </div>
          <span className="text-xs text-muted-foreground">{version && `v${version}`}</span>
        </div>
        <div className="flex gap-2 px-3 pb-3">
          <Button className="flex-1" size="sm" onClick={() => setNewOpen(true)}>
            <Plus /> New task
          </Button>
          <Button size="sm" variant="outline" onClick={() => setProvOpen(true)}>
            <Settings2 /> Providers
          </Button>
        </div>
        <ScrollArea className="min-h-0 flex-1">
          <div className="flex flex-col gap-1 px-2 pb-4">
            {tasks.length === 0 && <p className="px-2 py-3 text-xs text-muted-foreground">No tasks yet.</p>}
            {tasks.map((t) => (
              <button
                key={t.id}
                onClick={() => setCurrent(t.id)}
                className={`flex flex-col gap-1 rounded-lg px-3 py-2 text-left transition-colors hover:bg-accent ${t.id === current ? "bg-accent" : ""}`}
              >
                <span className="line-clamp-2 text-sm">{t.prompt}</span>
                <span className="flex items-center gap-2 text-xs text-muted-foreground">
                  <StatusBadge status={t.status} /> {ago(t.created_ms)}
                </span>
              </button>
            ))}
          </div>
        </ScrollArea>
      </aside>

      <main className="min-h-0 overflow-y-auto" data-feed-scroll>
        {task ? (
          <Feed key={task.id} task={task} onChanged={refresh} />
        ) : (
          <Empty className="h-full">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Cpu />
              </EmptyMedia>
              <EmptyTitle>Every step, in order</EmptyTitle>
              <EmptyDescription>
                Start a task or pick one. You'll see the model's thinking, each tool call, every process the kernel saw it
                start, and the exact request and reply.
              </EmptyDescription>
            </EmptyHeader>
            <Button onClick={() => (providers.length ? setNewOpen(true) : setProvOpen(true))}>
              {providers.length ? "New task" : "Add a provider"}
            </Button>
          </Empty>
        )}
      </main>

      <aside className="hidden min-h-0 overflow-y-auto border-l bg-muted/30 xl:block">
        <SystemPanel />
      </aside>

      <NewTaskDialog
        open={newOpen}
        onOpenChange={setNewOpen}
        providers={providers}
        onNeedProvider={() => {
          setNewOpen(false)
          setProvOpen(true)
        }}
        onStarted={(t) => {
          setNewOpen(false)
          setTasks((x) => [t, ...x])
          setCurrent(t.id)
        }}
      />
      <ProvidersDialog open={provOpen} onOpenChange={setProvOpen} onSaved={refresh} />
    </div>
  )
}

function Login({ onDone }: { onDone: () => void }) {
  const [token, setToken] = useState("")
  const [msg, setMsg] = useState("")
  return (
    <div className="flex h-screen items-center justify-center bg-muted/30 p-6">
      <Card className="w-full max-w-sm shadow-none">
        <CardHeader>
          <CardTitle>AgenticOS</CardTitle>
          <CardDescription>
            Paste the token from <code className="font-mono">sudo agenticctl token</code>.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form
            className="grid gap-3"
            onSubmit={async (e) => {
              e.preventDefault()
              try {
                await api.login(token.trim())
                onDone()
              } catch {
                setMsg("That token didn't match.")
              }
            }}
          >
            <Input type="password" autoComplete="off" value={token} onChange={(e) => setToken(e.target.value)} placeholder="Token" />
            {msg && <p className="text-xs text-destructive">{msg}</p>}
            <Button type="submit" disabled={!token.trim()}>
              Open dashboard
            </Button>
          </form>
        </CardContent>
      </Card>
    </div>
  )
}
