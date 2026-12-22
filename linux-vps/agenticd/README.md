# agenticd — AgenticOS Linux engine (v0.1)

A root-level Rust daemon, run by systemd, that takes a task, lets a model work on a
repository, and records every step in order. This is Level 1 from
[`../LEVELS.md`](../LEVELS.md): root userland plus systemd. D-Bus, eBPF and a custom
kernel come later, on top of this.

## What it does

- **Tasks:** you give a prompt and a repository (git URL, or a folder on the server).
  The model works with three tools: `bash`, `read_file` and `write_file`, as root, in
  the task's folder, until it stops asking for tools.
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

## Install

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

The panel is one small HTML file built into the binary (no build step, no
framework). The left side lists tasks. The right side shows the open task as a feed,
in the order things happened:

1. Your prompt, and whether a system prompt was used (none by default).
2. For each model step: its **thinking** (folded, when the provider returns it), what
   it said, then a card for each tool call with the command, ✓ or ✗, how long it took,
   and the output.
3. A live "Thinking" or "Running …" line while it works, and a Finished card at the end.

**New task** and **Providers** open as small windows. Steps arrive live over
Server-Sent Events, so a page opened midway replays the history first, then follows.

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
| POST | `/api/tasks/{id}/cancel` | Stop a running task (kills its whole process group) |

This API is what the Android app, a full dashboard and Silicon can build on later.

## Test

```bash
cargo build
./tests/e2e.sh
```

`tests/e2e.sh` runs the daemon against `tests/mock_provider.py`, a scripted stand-in
for both formats, and checks that tasks finish, that no system prompt is ever sent,
and that keys never come back through the API.

## Files

```
src/main.rs           daemon entry (listen address, state folder)
src/web.rs            HTTP API, auth, live stream, panel
src/agent.rs          task loop
src/providers.rs      OpenAI and Anthropic formats
src/tools.rs          bash, read_file, write_file
src/store.rs          state folder, task records, ordered event log
src/bin/agenticctl.rs CLI
web/index.html        built-in web panel
packaging/agenticd.service
scripts/install.sh, scripts/uninstall.sh
```
