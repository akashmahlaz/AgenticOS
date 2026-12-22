//! The tools a model can use. They run as the daemon's user (root under systemd),
//! in the task's working directory. Descriptions are kept to one plain line each:
//! they are the only text AgenticOS itself sends to the model.

use crate::providers::ToolSpec;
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
            description: "Run a shell command with bash in the task's working directory. Returns exit code and output.",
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
            description: "Read a text file. Relative paths start at the task's working directory.",
            schema: json!({
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "write_file",
            description: "Create or replace a text file with the given content. Parent folders are created.",
            schema: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"}
                },
                "required": ["path", "content"]
            }),
        },
    ]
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

pub async fn run(
    name: &str,
    input: &Value,
    cwd: &Path,
    task_id: &str,
    mut cancel: watch::Receiver<bool>,
) -> ToolOutcome {
    match name {
        "bash" => {
            let Some(cmd) = input.get("command").and_then(Value::as_str) else {
                return err("missing \"command\"");
            };
            let timeout = input
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_TIMEOUT_SECS)
                .clamp(1, 24 * 3600);
            run_bash(cmd, cwd, task_id, Duration::from_secs(timeout), &mut cancel).await
        }
        "read_file" => {
            let Some(p) = input.get("path").and_then(Value::as_str) else {
                return err("missing \"path\"");
            };
            match tokio::fs::read(resolve(cwd, p)).await {
                Ok(bytes) => ToolOutcome {
                    output: cap(&String::from_utf8_lossy(&bytes)),
                    is_error: false,
                    meta: json!({"bytes": bytes.len()}),
                },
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
            if let Some(parent) = path.parent()
                && let Err(e) = tokio::fs::create_dir_all(parent).await
            {
                return err(format!("mkdir failed: {e}"));
            }
            match tokio::fs::write(&path, content).await {
                Ok(()) => ToolOutcome {
                    output: format!("wrote {} bytes to {}", content.len(), path.display()),
                    is_error: false,
                    meta: json!({"bytes": content.len()}),
                },
                Err(e) => err(format!("write failed: {e}")),
            }
        }
        other => err(format!("unknown tool \"{other}\"")),
    }
}

async fn run_bash(
    cmd: &str,
    cwd: &Path,
    task_id: &str,
    timeout: Duration,
    cancel: &mut watch::Receiver<bool>,
) -> ToolOutcome {
    let started = Instant::now();
    let mut command = Command::new("bash");
    command
        .arg("-lc")
        .arg(cmd)
        .current_dir(cwd)
        .env("AGENTICOS_TASK_ID", task_id)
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

    let stopped = tokio::select! {
        out = child.wait_with_output() => Ok(out),
        _ = tokio::time::sleep(timeout) => Err("timed out"),
        _ = cancel.wait_for(|c| *c) => Err("cancelled"),
    };
    let duration_ms = started.elapsed().as_millis() as u64;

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
