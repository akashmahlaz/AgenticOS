import { useEffect, useState } from "react"
import { ExternalLink, GitPullRequest } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select"
import { Separator } from "@/components/ui/separator"
import { api, type GitHubState, type Provider } from "@/lib/api"

/** GitHub's manifest flow: POST the manifest to GitHub in a form; GitHub creates the app and sends the browser back. */
function submitManifest(action: string, manifest: string) {
  const form = document.createElement("form")
  form.method = "post"
  form.action = action
  const input = document.createElement("input")
  input.type = "hidden"
  input.name = "manifest"
  input.value = manifest
  form.appendChild(input)
  document.body.appendChild(form)
  form.submit()
}

export function ConnectorsDialog({
  open,
  onOpenChange,
  providers,
  notice,
}: {
  open: boolean
  onOpenChange: (o: boolean) => void
  providers: Provider[]
  notice?: string
}) {
  const [gh, setGh] = useState<GitHubState | null>(null)
  const [org, setOrg] = useState("")
  const [provider, setProvider] = useState("")
  const [model, setModel] = useState("")
  const [msg, setMsg] = useState("")
  const [busy, setBusy] = useState(false)

  const load = () =>
    api
      .github()
      .then((g) => {
        setGh(g)
        setProvider(g.provider ?? "")
        setModel(g.model ?? "")
      })
      .catch((e) => setMsg(e.message))
  useEffect(() => {
    if (open) {
      setMsg(notice ?? "")
      load()
    }
  }, [open, notice])

  const connect = async () => {
    setBusy(true)
    setMsg("")
    try {
      const m = await api.githubManifest(org.trim() || undefined)
      submitManifest(m.action, m.manifest)
    } catch (e) {
      setMsg((e as Error).message)
      setBusy(false)
    }
  }
  const save = async () => {
    try {
      setGh(await api.githubSettings(provider || null, model.trim() || null))
      setMsg("Saved.")
    } catch (e) {
      setMsg((e as Error).message)
    }
  }
  const disconnect = async () => {
    await api.githubDisconnect().catch((e) => setMsg(e.message))
    setMsg("Disconnected here. You can delete the app on GitHub under Settings › Developer settings.")
    load()
  }

  const installed = (gh?.installations.length ?? 0) > 0
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Connectors</DialogTitle>
          <DialogDescription>Apps aos works in. Keys stay on this server.</DialogDescription>
        </DialogHeader>
        <Card>
          <CardHeader>
            <div className="flex items-center justify-between gap-2">
              <CardTitle className="flex items-center gap-2 text-base">
                <GitPullRequest className="size-4" /> GitHub
              </CardTitle>
              {gh && (
                <Badge variant={installed ? "default" : "secondary"}>
                  {installed ? "Connected" : gh.connected ? "App created" : "Not connected"}
                </Badge>
              )}
            </div>
            <CardDescription>
              Mention <span className="font-mono">@aos</span> on an issue or pull request. aos works on a branch, opens a pull
              request, and fixes its own pull requests when a check fails.
            </CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4">
            {gh && !gh.connected && (
              <>
                <div className="grid gap-1.5">
                  <Label className="text-xs text-muted-foreground">Organization (leave empty for your own account)</Label>
                  <Input value={org} onChange={(e) => setOrg(e.target.value)} placeholder="my-org" />
                </div>
                <Button onClick={connect} disabled={busy}>
                  <GitPullRequest /> Connect GitHub
                </Button>
              </>
            )}
            {gh?.connected && (
              <>
                <div className="grid gap-1 text-sm">
                  <div className="flex items-center justify-between">
                    <span className="text-muted-foreground">App</span>
                    <a className="inline-flex items-center gap-1 underline-offset-4 hover:underline" href={gh.app?.html_url} target="_blank" rel="noreferrer">
                      {gh.app?.slug} <ExternalLink className="size-3" />
                    </a>
                  </div>
                  {gh.installations.map((i) => (
                    <div key={i.id} className="flex items-center justify-between">
                      <span className="text-muted-foreground">Installed on</span>
                      <span>
                        {i.account} · {i.repository_selection === "all" ? "all repositories" : "selected repositories"}
                      </span>
                    </div>
                  ))}
                </div>
                <Button variant={installed ? "outline" : "default"} asChild>
                  <a href={gh.install_url ?? "#"}>{installed ? "Choose repositories" : "Install on repositories"}</a>
                </Button>
                <Separator />
                <div className="grid grid-cols-2 gap-3">
                  <div className="grid gap-1.5">
                    <Label className="text-xs text-muted-foreground">Provider</Label>
                    <NativeSelect value={provider} onChange={(e) => setProvider(e.target.value)}>
                      <NativeSelectOption value="">First provider</NativeSelectOption>
                      {providers.map((p) => (
                        <NativeSelectOption key={p.id} value={p.id}>
                          {p.id}
                        </NativeSelectOption>
                      ))}
                    </NativeSelect>
                  </div>
                  <div className="grid gap-1.5">
                    <Label className="text-xs text-muted-foreground">Model</Label>
                    <Input value={model} onChange={(e) => setModel(e.target.value)} placeholder="provider default" />
                  </div>
                </div>
                <div className="flex justify-between gap-2">
                  <Button variant="ghost" size="sm" onClick={disconnect}>
                    Disconnect
                  </Button>
                  <Button size="sm" onClick={save}>
                    Save
                  </Button>
                </div>
              </>
            )}
            {msg && <p className="text-xs text-muted-foreground">{msg}</p>}
          </CardContent>
        </Card>
      </DialogContent>
    </Dialog>
  )
}
