# aos engine (agenticd) — AgenticOS Linux engine (v0.4)

A root-level Rust daemon, run by systemd, that takes a task, lets a model work on a
repository, and records every step in order. Levels from [`../LEVELS.md`](../LEVELS.md):

| Level | What agenticd uses | Status |
|---|---|---|
| L1 root userland | runs as root under systemd; tools run as root | done |
| L1 `/proc` + `/sys` | live CPU, memory, disk, network, load, busiest processes | done |
| L2 netlink | kernel process connector: every program a task starts, with its exit code | done |
| L2 D-Bus | systemd control (units, journal) | next |
| L3 eBPF | file opens and network connections per task, args captured in the kernel | after D-Bus |
| L4/L5 | kernel module, custom kernel | later, on a test VM |

## aos: the coding agent

One engine, several ways in. The `aos` CLI runs the same engine in whatever folder
you are in, with no daemon; the server (`agenticd`) runs it for the web panel.

```bash
aos provider set ds --kind openai --base-url https://api.deepseek.com --model deepseek-chat --key-env DEEPSEEK_API_KEY
aos "make the failing test pass"     # streams thinking, every tool call and its result
aos map "auth session"               # the repo map the agent sees
aos search "verify_password"         # ranked code search
aos undo                             # put back the files the last step changed (--all: the whole task)
```

What the agent has, and where each idea comes from:

| Part | What it does | From |
|---|---|---|
| `apply_patch` | Edits as `*** Begin Patch` hunks; every file changes or none does; diffs recorded per file | OpenAI Codex (Apache-2.0, ported in `src/coding/patch/`) |
| Hash-anchored reads | `read_file` shows `LINE:HASH|text` and a `[path#VERSION]` tag; an edit to a file that changed since it was read is refused | swift-coding-agent hashline |
| Code search | Parallel .gitignore-aware walk (the `ignore` crate from ripgrep), regex per file, files ranked by BM25 with q-log RSJ IDF | swift-coding-agent ranker |
| Repo map | tree-sitter tags (Rust, Python, JS, TS, TSX, Go) → reference graph + git co-change edges → personalized PageRank seeded by the query → best signatures within a token budget | Aider + swift-coding-agent |
| Compiler errors | rustc, gcc/clang, Go, tsc, Python tracebacks: deduped root causes with a ±6-line code window, no extra read needed | swift-coding-agent |
| Loop guard | The same failure twice in a row says so in the tool output | swift-coding-agent |
| Parallel tools | Several read-only calls in one step run at the same time | Codex, Cognition SWE-grep |
| Undo points | Before any step that can change files, the whole tree is saved under `refs/aos/<task>/<step>` with a private index | Codex, swift-coding-agent checkpoints |
| Context never lost | Every event stays on disk. The model's view masks older tool output in batches of 8 (keeps prompt-cache hits), and past 80% of the window a checkpoint replaces the middle; `search_history` returns any earlier output word for word | SWE-agent masking, opencode, swift-coding-agent |
| Prompt cache | Anthropic: top-level `cache_control` (automatic caching). OpenAI-format hosts cache stable prefixes by themselves | Anthropic docs |

Nothing here is a hidden prompt: tool descriptions are one line each and visible in
every recorded request, and a context checkpoint is recorded as `_first_message_as_sent`.

## GitHub agent

Connect once from the dashboard: **Connectors (plug button) → Connect GitHub**. The
dashboard posts a GitHub App manifest to GitHub; GitHub creates a private app in
your account (or the organization you name), sends you back with a one-time code
that the engine exchanges for the app's id, private key and webhook secret (kept in
`github.json`, mode 0600, never shown), and then you pick the repositories to install
it on. The dashboard must be open on your https domain, because GitHub calls
`https://YOUR_DOMAIN/api/github/webhook`.

Then, on any of those repositories:

- **`@aos …` in an issue comment** (by an owner, member or collaborator): aos reacts
  with 👀, clones the repository with a one-hour installation token, works on a new
  branch `aos/issue-N-…`, commits as `<app>[bot]`, pushes, opens a pull request
  ("For #N") and replies with the link.
- **`@aos …` on a pull request** (conversation or review comment): aos works on that
  pull request's branch and pushes to it. Pull requests from forks are refused.
- **A failed check on a branch aos opened:** aos reads the check's output and, for
  GitHub Actions, the last 200 lines of the job log, then pushes a fix. At most 3
  fixes per pull request.

Safety: deliveries are accepted only with a valid `X-Hub-Signature-256` (HMAC-SHA256,
constant-time check); the callback only with the one-time `state` it issued (valid
one hour); the setup step only for installations of this app. The token never
reaches the agent's tools or the clone's config. Work on one repository runs one task
at a time. Pick the provider and model for GitHub work in the same dialog.

## What it does

- **Tasks:** you give a prompt and a repository (git URL, or a folder on the server).
  The model works with `bash`, `read_file`, `apply_patch`, `write_file`, `search`,
  `find_files`, `repo_map`, `search_history` and `system_state`, as root, in the
  task's folder, until it stops asking for tools.
- **Kernel process trace:** agenticd listens to the kernel's process connector
  (`NETLINK_CONNECTOR`, `CN_IDX_PROC`). Each `bash` call runs in its own process group,
  so every program it starts (pid, command line, working folder, exit code, run time)
  is recorded under that call, including things the command never printed.
- **Full transparency:** for each model step the log keeps the thinking the provider
  returned, token usage, the request body as sent (only the messages new since the
  step before; keys and header values are never stored) and the raw reply.
- **Every step in order:** each task has an append-only log
  (`/var/lib/agenticos/tasks/<id>.events.jsonl`): task started, folder ready, each
  model request and reply, each tool call and its output, finish. The web panel and
  `agenticctl` show it live.
- **Zero system prompt:** AgenticOS adds no hidden instructions. The model gets your
  prompt and the tool list, nothing else. A system prompt is sent only if you write
  one on a provider or a task, and the log says whether one was used.
- **Any provider, nothing locked in:** a provider is just data: format, base URL,
  key, default model, extra headers and extra body fields. Two formats cover almost
  every host:
  - `openai` — Chat Completions (`{base_url}/chat/completions`): OpenAI, OpenRouter,
    Groq, DeepSeek, Mistral, Together, Ollama, vLLM, LM Studio and any other
    OpenAI-compatible endpoint.
  - `anthropic` — Messages (`{base_url}/messages`): Anthropic and Anthropic-compatible
    endpoints.
  Add, change or remove providers from the web panel or the CLI. No code change, no
  restart.
- **Keys stay inside AgenticOS:** keys live in `/var/lib/agenticos/providers.json`
  (mode 0600, folder 0700). The API never returns them, only whether one is set.

## Make the server

Any cloud VM works. A good start:

- **OS:** Ubuntu 26.04 LTS (stable kernel). Keep beta kernels on a second test VM.
- **Size:** 2 vCPU, 4 GB RAM, 40 GB disk (enough to build Rust and the repos you work on).
- **Network:** only SSH (port 22) open. The panel stays on `127.0.0.1` and you reach it
  through SSH.

## Deploy from GitHub (recommended)

The workflow `.github/workflows/deploy-linux-engine.yml` installs or updates the engine
on your VM over SSH, sets your dashboard sign-in, and serves the dashboard on your
domain through a Cloudflare Tunnel. No keys or passwords go in chat or in the repo.

Add these in **GitHub → AgenticOS → Settings → Secrets and variables → Actions → New
repository secret**:

| Secret | What to put in it | Needed |
|---|---|---|
| `VM_HOST` | The VM's IP address or hostname | yes |
| `VM_USER` | The SSH user, for example `root` or `ubuntu` (needs passwordless sudo if not root) | yes |
| `VM_SSH_KEY` | The private SSH key that logs in to the VM (the whole file, including the BEGIN and END lines) | yes |
| `VM_SSH_PORT` | Only if SSH is not on port 22 | no |
| `VM_SSH_KNOWN_HOSTS` | Output of `ssh-keyscan YOUR_VM_IP`, so the VM's identity is pinned | recommended |
| `DASHBOARD_USER` | Your dashboard username | for web sign-in |
| `DASHBOARD_PASSWORD` | Your dashboard password, at least 10 characters | for web sign-in |
| `CLOUDFLARE_API_TOKEN` | A Cloudflare API token with **Account → Cloudflare Tunnel → Edit** and **Zone → DNS → Edit** | for your domain |
| `CLOUDFLARE_ACCOUNT_ID` | Shown on your domain's Overview page in Cloudflare | for your domain |
| `CLOUDFLARE_ZONE_ID` | Shown on the same Overview page | for your domain |
| `AGENTICOS_DOMAIN` | The hostname to use, for example `os.yourdomain.com` | for your domain |

Then open **Actions → Deploy Linux engine → Run workflow**. After that, every push to
`main` that changes the engine deploys it again. When it finishes, open
`https://AGENTICOS_DOMAIN`, sign in with your username and password, and add
providers from the dashboard.

The tunnel connects out from the VM to Cloudflare, so no inbound port has to be open,
and Cloudflare serves it over HTTPS. A deploy restarts the engine, so a running task
is marked interrupted.

## Sign-in

- **Username and password:** set on the server with `sudo agenticctl user set NAME`
  (it asks for the password), or by the deploy workflow. Only an Argon2id hash is
  stored, in `/var/lib/agenticos/users.json` (mode 0600). A browser session lasts 7
  days and changing a password signs that user out everywhere.
- **Failed attempts:** 5 wrong tries from one visitor, or for one username, lock
  sign-in for 15 minutes. Behind the tunnel the visitor's real address is used.
- **Admin token:** `sudo agenticctl token` still works for the CLI, scripts and as a
  fallback on the sign-in page.

## Install by hand

On the server, as root:

```bash
apt update && apt install -y git build-essential curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
. "$HOME/.cargo/env"

git clone https://github.com/akashmahlaz/AgenticOS
cd AgenticOS/linux-vps/agenticd
./scripts/install.sh
```

`install.sh` builds the release binaries, installs `agenticd` and `agenticctl` to
`/usr/local/bin`, installs `agenticd.service`, and starts it. It restarts by itself
after a crash and on boot.

For private repos, sign git in once on the server (for example `gh auth login`, or a
deploy key), since tasks clone with the server's git.

## Open the web panel

From your own computer:

```bash
ssh -L 7700:127.0.0.1:7700 root@YOUR_SERVER
```

Then open <http://localhost:7700> and paste the token from `sudo agenticctl token`.

The dashboard is built with React and shadcn/ui and compiled into the binary, so the
server needs nothing extra. It has three columns:

- **Tasks** on the left, with status and age.
- **The timeline** in the middle, in the order things happened: your prompt, whether a
  system prompt was used (none by default), then each step with the model's thinking
  (folded), what it said, token counts and time, and a card per tool call. A tool card
  has tabs for the output, the **kernel processes** it started (pid, command, exit code,
  time) and the exact input. **Raw** on each step shows the request and the reply.
- **The server** on the right: CPU, memory, disk, network, load, busiest processes and
  whether the kernel trace is on.

Steps arrive live over Server-Sent Events, so a page opened midway replays the history
first, then follows.

### Showing the model's thinking

The engine shows whatever reasoning the provider sends back, and passes it back to
the model unchanged:

- **Anthropic format:** thinking blocks. Recent Claude models leave the text empty
  unless you ask for a summary, so the Anthropic preset fills Extra body fields with
  `{"thinking": {"type": "adaptive", "display": "summarized"}}`. You can remove it.
- **OpenAI format:** `reasoning_content` (DeepSeek, vLLM and others) or `reasoning`.
  Hosts that need a setting to turn reasoning on take it in Extra body fields.

## Add a provider

**From the panel:** Providers → pick a starting point (OpenAI, Anthropic, Ollama, or a
custom OpenAI- or Anthropic-format endpoint) → give it a name → paste the key and a
default model → Save. It's ready for the next task at once.

**From the CLI:** see below. Either way, a provider is only these fields:

| Field | What it's for |
|---|---|
| name | How you pick it, for example `deepseek` |
| format | `openai` or `anthropic` |
| base URL | The endpoint without `/chat/completions` or `/messages` |
| key | Optional (local models need none) |
| default model | Used when a task names no model |
| extra headers | Anything the host needs, for example an org id |
| extra body fields | Merged into every request: token limits, effort, reasoning switches |
| system prompt | Optional. Empty means nothing is sent |

## CLI

```bash
# Add providers (the key is read from an env var or stdin, never typed on the command line)
export OPENAI_API_KEY=...
agenticctl provider set openai --kind openai --base-url https://api.openai.com/v1 \
  --key-env OPENAI_API_KEY --model YOUR_MODEL

export ANTHROPIC_API_KEY=...
agenticctl provider set anthropic --kind anthropic --base-url https://api.anthropic.com/v1 \
  --key-env ANTHROPIC_API_KEY --model claude-opus-5-6

# A local model through Ollama, no key
agenticctl provider set ollama --kind openai --base-url http://127.0.0.1:11434/v1 --model YOUR_MODEL

# Any custom endpoint, with extra headers or body fields
agenticctl provider set my-host --kind openai --base-url https://example.com/v1 \
  --key-env MY_KEY --header "X-Org: 123" --extra-body '{"max_completion_tokens": 32000}'

agenticctl provider list
agenticctl provider rm my-host

# Dashboard sign-in users (asks for the password without showing it)
agenticctl user set akash
agenticctl user list
agenticctl user rm akash

# Run a task and follow it live
agenticctl task run "Fix the failing invoice test" --repo https://github.com/OWNER/REPO --provider anthropic
agenticctl task list
agenticctl task logs <id> --follow
agenticctl task cancel <id>
```

`extra_body` is merged into every request, so any provider setting (token limits,
effort, reasoning options) can be set without code changes. Anthropic requests send
`anthropic-version: 2026-10-21` and `max_tokens: 16000` by default; both can be
overridden with a header or `extra_body`.

## HTTP API

All routes except `/`, `/api/health` and `/api/login` need `Authorization: Bearer <token>`
(or the panel's cookie).

| Method | Path | What |
|---|---|---|
| GET | `/api/providers` | List providers (no keys) |
| PUT | `/api/providers/{id}` | Add or update a provider |
| DELETE | `/api/providers/{id}` | Remove a provider |
| POST | `/api/tasks` | Start a task: `{prompt, repo, provider, model?, system?, max_steps?}` |
| GET | `/api/tasks` | List tasks, newest first |
| GET | `/api/tasks/{id}` | One task |
| GET | `/api/tasks/{id}/events?after=N` | Steps after `N`, as JSON |
| GET | `/api/tasks/{id}/stream` | Live steps (Server-Sent Events, history first) |
| GET | `/api/system` | Live server state and whether the kernel trace is on |
| POST | `/api/login` | `{username, password}` or `{token}`; sets a session cookie (no auth needed) |
| POST | `/api/logout` | Ends the session |
| GET/PUT/DELETE | `/api/users`, `/api/users/{name}` | List users, set a password (`{password}`), remove a user |
| POST | `/api/tasks/{id}/cancel` | Stop a running task (kills its whole process group) |

This API is what the Android app, a full dashboard and Silicon can build on later.

## Change the dashboard

The built files in `web/dist` are committed, so a server build needs no Node. To change
the dashboard:

```bash
cd dashboard
npm install
npm run dev     # live reload, proxies /api to 127.0.0.1:7700
npm run build   # writes ../web/dist, then rebuild agenticd
```

Components are the official shadcn/ui ones (`dashboard/src/components/ui`).

## Test

```bash
cargo build
./tests/e2e.sh
./tests/coding_e2e.sh
./tests/github_e2e.sh
cargo test          # unit tests, including Codex's own apply_patch parser tests
```

`tests/coding_e2e.sh` runs the `aos` CLI against the mock in a fresh git repo:
three read-only tools in parallel, the repo map, a hash-anchored read, a patch,
an undo point, a Python error with its code window, a history search, and
`aos undo --all` putting the folder back exactly.

`tests/github_e2e.sh` runs the daemon against stand-ins for GitHub (JWT signatures
checked with openssl), a bare git repository and the model: connect, install, a
signed `@aos` comment that becomes a pushed branch and a pull request, refused
unsigned deliveries and wrong `state`, and a failed check that gets a fix pushed.

`tests/e2e.sh` runs the daemon against `tests/mock_provider.py`, a scripted stand-in
for both formats, and checks that tasks finish, that no system prompt is ever sent,
that thinking, usage and the raw request and reply are recorded, that the kernel
reported each command's processes, that keys never come back through the API, and
(when `dashboard/node_modules` exists) that the dashboard renders the timeline.

## Files

```
src/main.rs           daemon entry (listen address, state folder)
src/web.rs            HTTP API, auth, live stream, panel
src/agent.rs          task loop
src/providers.rs      OpenAI and Anthropic formats
src/tools.rs          the tools the model can call
src/coding/patch/     apply_patch, ported from Codex (NOTICE, LICENSE-APACHE)
src/coding/files.rs   hash-anchored reads and the stale-edit ledger
src/coding/search.rs  parallel search, BM25 ranking, fuzzy file find
src/coding/repomap.rs tree-sitter tags, PageRank, git co-change
src/coding/diagnostics.rs  compiler and test error windows
src/coding/guard.rs   loop guard
src/coding/context.rs what the model is sent: masking and checkpoints
src/coding/checkpoint.rs  undo points
src/bin/aos.rs        the aos CLI
src/github.rs         GitHub App: manifest connect, tokens, webhooks, PR and CI-fix jobs
src/proctrace.rs      kernel process connector (netlink)
src/sysstate.rs       /proc and /sys sampler
src/store.rs          state folder, task records, ordered event log
src/bin/agenticctl.rs CLI
dashboard/            React + shadcn/ui source
web/dist/             built dashboard, embedded in the binary
packaging/agenticd.service
scripts/install.sh, scripts/uninstall.sh
scripts/vm-bootstrap.sh   used by the deploy workflow on the VM
scripts/vm-tunnel.sh      installs cloudflared as a service with the tunnel token
scripts/cloudflare-tunnel.sh  creates or updates the tunnel, route and DNS record
src/auth.rs           users, sessions, failed-attempt limit
```
