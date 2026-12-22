//! The tools a model can use. They run as the daemon's user (root under systemd),
//! in the task's working directory. Descriptions are kept to one plain line each:
//! they are the only text AgenticOS itself sends to the model.

use crate::coding::{diagnostics, files, guard::LoopGuard, patch, repomap, search};
use crate::coding::files::Ledger;
use crate::proctrace::{Owner, Tracer};
use crate::providers::ToolSpec;
use crate::sysstate;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::watch;

const OUTPUT_CAP: usize = 60_000;
const DEFAULT_TIMEOUT_SECS: u64 = 600;

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "bash",
            description: "Run a bash command in the working directory. Returns the exit code and output; when it fails, compiler and test errors come back with the failing code lines.",
            schema: json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string"},
                    "timeout_secs": {"type": "integer"}
                },
                "required": ["command"]
            }),
        },
        ToolSpec {
            name: "read_file",
            description: "Read a text file. Lines come as LINE:HASH|text under a [path#VERSION] header. Use offset and limit (1-based lines) for parts of large files.",
            schema: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "offset": {"type": "integer"},
                    "limit": {"type": "integer"}
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "apply_patch",
            description: "Edit files. Patch format: '*** Begin Patch', then per file '*** Update File: PATH' with hunks ('@@ optional context line', then ' kept', '-removed', '+added' lines), or '*** Add File: PATH' with '+' lines, or '*** Delete File: PATH'; '*** Move to: PATH' after an Update renames; end with '*** End Patch'. All files change or none do.",
            schema: json!({
                "type": "object",
                "properties": {"patch": {"type": "string"}},
                "required": ["patch"]
            }),
        },
        ToolSpec {
            name: "write_file",
            description: "Create or replace a whole file. Refused when the file changed since you last read it.",
            schema: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"}
                },
                "required": ["path", "content"]
            }),
        },
        ToolSpec {
            name: "search",
            description: "Search file contents for text, or a regex with regex=true, skipping .gitignore'd files. Files are ranked by relevance. glob limits the files, for example \"*.rs,!target/**\".",
            schema: json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "path": {"type": "string"},
                    "regex": {"type": "boolean"},
                    "case_sensitive": {"type": "boolean"},
                    "glob": {"type": "string"},
                    "max_files": {"type": "integer"}
                },
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "find_files",
            description: "Find files by fuzzy path match, best matches first.",
            schema: json!({
                "type": "object",
                "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}},
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "repo_map",
            description: "Map of the repository's most relevant definitions for a query, ranked by how the code references itself and which files change together, with line numbers.",
            schema: json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "files": {"type": "array", "items": {"type": "string"}},
                    "max_tokens": {"type": "integer"}
                }
            }),
        },
        ToolSpec {
            name: "search_history",
            description: "Search this task's full history (earlier tool outputs, commands, file reads and replies, including parts no longer in view) and return the best matches word for word.",
            schema: json!({
                "type": "object",
                "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}},
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "system_state",
            description: "Live state of this Linux server: CPU, memory, swap, disk, network, load, kernel and the busiest processes.",
            schema: json!({"type": "object", "properties": {}}),
        },
    ]
}

/// Tools that only read, so several in one step can run at the same time.
pub fn read_only(name: &str) -> bool {
    matches!(name, "read_file" | "search" | "find_files" | "repo_map" | "search_history" | "system_state")
}

pub struct ToolOutcome {
    pub output: String,
    pub is_error: bool,
    pub meta: Value,
}

fn err(msg: impl Into<String>) -> ToolOutcome {
    ToolOutcome { output: msg.into(), is_error: true, meta: json!({}) }
}

fn resolve(cwd: &Path, p: &str) -> PathBuf {
    let path = Path::new(p);
    if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) }
}

/// Keep the head and tail of long output so the model sees both ends.
pub fn cap(s: &str) -> String {
    let n = s.chars().count();
    if n <= OUTPUT_CAP {
        return s.to_string();
    }
    let half = OUTPUT_CAP / 2;
    let head: String = s.chars().take(half).collect();
    let tail: String = s.chars().skip(n - half).collect();
    format!("{head}\n…[{} characters cut]…\n{tail}", n - OUTPUT_CAP)
}

pub fn cap_chars(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

pub fn cap_line(s: &str, n: usize) -> String {
    cap_chars(&s.replace('\n', " "), n)
}

/// What a tool call runs with.
pub struct Ctx<'a> {
    pub cwd: &'a Path,
    pub task_id: &'a str,
    pub call_id: &'a str,
    pub cancel: watch::Receiver<bool>,
    pub tracer: &'a Tracer,
    pub sys: &'a sysstate::Shared,
    pub ledger: &'a Ledger,
    pub guard: &'a LoopGuard,
}

pub async fn run(name: &str, input: &Value, ctx: Ctx<'_>) -> ToolOutcome {
    let Ctx { cwd, task_id, call_id, mut cancel, tracer, sys, ledger, guard } = ctx;
    match name {
        "system_state" => {
            let snap = sys.read().await.clone();
            ToolOutcome {
                output: serde_json::to_string_pretty(&snap).unwrap_or_default(),
                is_error: false,
                meta: json!({}),
            }
        }
        "bash" => {
            let Some(cmd) = input.get("command").and_then(Value::as_str) else {
                return err("missing \"command\"");
            };
            let timeout = input
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_TIMEOUT_SECS)
                .clamp(1, 24 * 3600);
            let owner = Owner { task_id: task_id.to_string(), call_id: call_id.to_string() };
            let mut o = run_bash(cmd, cwd, Duration::from_secs(timeout), &mut cancel, tracer, owner).await;
            if o.is_error {
                let diags = diagnostics::parse(&o.output, cwd);
                if !diags.is_empty() {
                    o.output.push_str(&diagnostics::annotate(&diags, cwd, 6));
                    if let Some(m) = o.meta.as_object_mut() {
                        m.insert("diagnostics".into(), json!(diags.len()));
                    }
                }
                if let Some(note) = guard.failure("bash", cmd, &o.output) {
                    o.output.push_str(&note);
                    if let Some(m) = o.meta.as_object_mut() {
                        m.insert("loop_guard".into(), json!(true));
                    }
                }
            } else {
                guard.success("bash", cmd);
            }
            // Files may have changed under any later edit; the ledger re-checks on use.
            o
        }
        "read_file" => {
            let Some(p) = input.get("path").and_then(Value::as_str) else {
                return err("missing \"path\"");
            };
            let abs = resolve(cwd, p);
            let offset = input.get("offset").and_then(Value::as_u64).unwrap_or(1) as usize;
            let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(2000).clamp(1, 20_000) as usize;
            let shown = shown_path(cwd, &abs);
            let abs2 = abs.clone();
            match tokio::task::spawn_blocking(move || files::read_numbered(&abs2, &shown, offset, limit)).await {
                Ok(Ok(r)) => {
                    if let Ok(b) = std::fs::read(&abs) {
                        ledger.record(&abs, &b);
                    }
                    ToolOutcome {
                        output: cap(&r.text),
                        is_error: false,
                        meta: json!({"lines": r.total_lines, "version": r.tag}),
                    }
                }
                Ok(Err(e)) => err(format!("read failed: {e}")),
                Err(e) => err(format!("read failed: {e}")),
            }
        }
        "write_file" => {
            let (Some(p), Some(content)) = (
                input.get("path").and_then(Value::as_str),
                input.get("content").and_then(Value::as_str),
            ) else {
                return err("missing \"path\" or \"content\"");
            };
            let path = resolve(cwd, p);
            if let files::Freshness::Stale { seen, now } = ledger.check(&path) {
                return err(format!(
                    "{} changed since you read it (version {seen}, now {now}); read it again before writing",
                    shown_path(cwd, &path)
                ));
            }
            let content = files::strip_echoed_prefixes(content);
            let before = std::fs::read_to_string(&path).unwrap_or_default();
            if let Some(parent) = path.parent()
                && let Err(e) = tokio::fs::create_dir_all(parent).await
            {
                return err(format!("mkdir failed: {e}"));
            }
            match tokio::fs::write(&path, &content).await {
                Ok(()) => {
                    ledger.record(&path, content.as_bytes());
                    let name = shown_path(cwd, &path);
                    let diff = similar::TextDiff::from_lines(before.as_str(), content.as_str())
                        .unified_diff()
                        .context_radius(3)
                        .header(&format!("a/{name}"), &format!("b/{name}"))
                        .to_string();
                    ToolOutcome {
                        output: format!("wrote {} bytes to {name}", content.len()),
                        is_error: false,
                        meta: json!({"bytes": content.len(), "changes": [{"path": name, "kind": if before.is_empty() {"add"} else {"update"}, "diff": diff}]}),
                    }
                }
                Err(e) => err(format!("write failed: {e}")),
            }
        }
        "apply_patch" => {
            let Some(text) = input.get("patch").and_then(Value::as_str) else {
                return err("missing \"patch\"");
            };
            apply_patch(cwd, text, ledger, guard)
        }
        "search" => {
            let Some(q) = input.get("query").and_then(Value::as_str) else {
                return err("missing \"query\"");
            };
            let root = input.get("path").and_then(Value::as_str).map(|p| resolve(cwd, p)).unwrap_or_else(|| cwd.to_path_buf());
            let opts = search::SearchOpts {
                regex: input.get("regex").and_then(Value::as_bool).unwrap_or(false),
                case_sensitive: input.get("case_sensitive").and_then(Value::as_bool).unwrap_or(false),
                glob: input.get("glob").and_then(Value::as_str).map(str::to_string),
                max_files: input.get("max_files").and_then(Value::as_u64).unwrap_or(20).clamp(1, 200) as usize,
                max_hits_per_file: 8,
            };
            let q = q.to_string();
            let base = cwd.to_path_buf();
            match tokio::task::spawn_blocking(move || search::grep(&root, &q, &opts).map(|r| (r, root))).await {
                Ok(Ok(((files, total), root))) => {
                    let mut out = format!("{total} matching lines in {} files (best first)\n", files.len());
                    for f in &files {
                        let shown = shown_path(&base, &root.join(&f.path));
                        out.push_str(&format!("{shown}\n"));
                        for h in &f.hits {
                            out.push_str(&format!("{:>6}: {}\n", h.line, h.text));
                        }
                    }
                    ToolOutcome { output: cap(&out), is_error: false, meta: json!({"files": files.len(), "matches": total}) }
                }
                Ok(Err(e)) => err(format!("search failed: {e}")),
                Err(e) => err(format!("search failed: {e}")),
            }
        }
        "find_files" => {
            let Some(q) = input.get("query").and_then(Value::as_str) else {
                return err("missing \"query\"");
            };
            let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(30).clamp(1, 500) as usize;
            let (q, root) = (q.to_string(), cwd.to_path_buf());
            match tokio::task::spawn_blocking(move || search::find_files(&root, &q, limit)).await {
                Ok(Ok(found)) => ToolOutcome {
                    output: if found.is_empty() { "no files match".into() } else { found.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join("\n") },
                    is_error: false,
                    meta: json!({"files": found.len()}),
                },
                Ok(Err(e)) => err(format!("find failed: {e}")),
                Err(e) => err(format!("find failed: {e}")),
            }
        }
        "repo_map" => {
            let query = input.get("query").and_then(Value::as_str).unwrap_or("").to_string();
            let files_in: Vec<String> = input
                .get("files")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let max_tokens = input.get("max_tokens").and_then(Value::as_u64).unwrap_or(2048).clamp(256, 16_000) as usize;
            let root = cwd.to_path_buf();
            let started = Instant::now();
            match tokio::task::spawn_blocking(move || {
                repomap::build(&root, &repomap::MapRequest { query: &query, focus_files: &files_in, max_tokens })
            })
            .await
            {
                Ok(Ok(m)) => ToolOutcome {
                    output: if m.text.is_empty() {
                        format!("no supported source files found ({} indexed)", m.files_indexed)
                    } else {
                        format!("{} files, {} definitions indexed; top {} files:\n{}", m.files_indexed, m.definitions, m.files_shown, m.text)
                    },
                    is_error: false,
                    meta: json!({"files_indexed": m.files_indexed, "definitions": m.definitions, "build_ms": started.elapsed().as_millis() as u64}),
                },
                Ok(Err(e)) => err(format!("repo map failed: {e}")),
                Err(e) => err(format!("repo map failed: {e}")),
            }
        }
        other => err(format!("unknown tool \"{other}\"")),
    }
}

fn shown_path(cwd: &Path, abs: &Path) -> String {
    abs.strip_prefix(cwd).map(|r| r.display().to_string()).unwrap_or_else(|_| abs.display().to_string())
}

fn apply_patch(cwd: &Path, text: &str, ledger: &Ledger, guard: &LoopGuard) -> ToolOutcome {
    let text = files::strip_echoed_prefixes(text);
    let args = match patch::parse_patch(&text) {
        Ok(a) => a,
        Err(e) => {
            let mut o = err(format!("{e}"));
            if let Some(n) = guard.failure("apply_patch", "", &o.output) {
                o.output.push_str(&n);
            }
            return o;
        }
    };
    for h in &args.hunks {
        let (src, _) = h.paths();
        let abs = patch::resolve(cwd, src);
        if let files::Freshness::Stale { seen, now } = ledger.check(&abs) {
            return err(format!(
                "{} changed since you read it (version {seen}, now {now}); read it again and rebuild the patch",
                shown_path(cwd, &abs)
            ));
        }
    }
    let target = args.hunks.iter().map(|h| h.path().display().to_string()).collect::<Vec<_>>().join(",");
    let changes = match patch::plan(cwd, &args).and_then(|c| patch::write(cwd, &args, &c).map(|_| c)) {
        Ok(c) => c,
        Err(e) => {
            let mut o = err(format!("patch not applied, no file changed: {e}"));
            if let Some(n) = guard.failure("apply_patch", &target, &o.output) {
                o.output.push_str(&n);
            }
            return o;
        }
    };
    guard.success("apply_patch", &target);
    let mut out = String::from("patch applied:\n");
    let mut meta = Vec::new();
    for c in &changes {
        let path = c.moved_to.as_deref().unwrap_or(&c.path);
        let abs = patch::resolve(cwd, Path::new(path));
        match c.kind {
            patch::ChangeKind::Delete => ledger.forget(&abs),
            _ => ledger.record(&abs, c.after.as_bytes()),
        }
        if c.moved_to.is_some() {
            ledger.forget(&patch::resolve(cwd, Path::new(&c.path)));
        }
        let what = match (c.kind, &c.moved_to) {
            (patch::ChangeKind::Update, Some(to)) => format!("moved {} -> {to}", c.path),
            (k, _) => format!("{} {}", k.as_str(), c.path),
        };
        out.push_str(&format!("{what} (+{} -{})\n", c.added, c.removed));
        meta.push(json!({"path": path, "from": c.path, "kind": c.kind.as_str(), "added": c.added, "removed": c.removed, "diff": c.unified_diff}));
    }
    ToolOutcome { output: out, is_error: false, meta: json!({"changes": meta}) }
}

async fn run_bash(
    cmd: &str,
    cwd: &Path,
    timeout: Duration,
    cancel: &mut watch::Receiver<bool>,
    tracer: &Tracer,
    owner: Owner,
) -> ToolOutcome {
    let task_id = owner.task_id.clone();
    let started = Instant::now();
    let mut command = Command::new("bash");
    command
        .arg("-lc")
        .arg(cmd)
        .current_dir(cwd)
        .env("AGENTICOS_TASK_ID", &task_id)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    let child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return err(format!("could not start bash: {e}")),
    };
    let pgid = child.id();
    if let Some(p) = pgid {
        tracer.register(p as i32, owner);
    }

    let stopped = tokio::select! {
        out = child.wait_with_output() => Ok(out),
        _ = tokio::time::sleep(timeout) => Err("timed out"),
        _ = cancel.wait_for(|c| *c) => Err("cancelled"),
    };
    let duration_ms = started.elapsed().as_millis() as u64;
    // Let the kernel's last exit events for this group arrive before the call is closed.
    tokio::time::sleep(Duration::from_millis(80)).await;
    if let Some(p) = pgid {
        tracer.unregister(p as i32);
    }

    match stopped {
        Ok(Ok(out)) => {
            let code = out.status.code();
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            if !out.stderr.is_empty() {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str("[stderr]\n");
                text.push_str(&String::from_utf8_lossy(&out.stderr));
            }
            let output = format!("exit code: {}\n{}", code.map_or("signal".into(), |c| c.to_string()), cap(&text));
            ToolOutcome {
                output,
                is_error: code != Some(0),
                meta: json!({"exit_code": code, "duration_ms": duration_ms}),
            }
        }
        Ok(Err(e)) => err(format!("bash failed: {e}")),
        Err(why) => {
            // Kill the whole process group, so children of the command stop too.
            if let Some(pid) = pgid {
                let _ = Command::new("kill").args(["-KILL", "--"]).arg(format!("-{pid}")).status().await;
            }
            ToolOutcome {
                output: format!("command {why} after {duration_ms} ms"),
                is_error: true,
                meta: json!({"exit_code": null, "duration_ms": duration_ms, "stopped": why}),
            }
        }
    }
}
