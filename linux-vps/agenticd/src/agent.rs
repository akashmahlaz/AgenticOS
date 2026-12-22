//! The task loop: prepare the working directory, then let the model work until it
//! stops asking for tools. Every step is recorded as an event.

use crate::events::now_ms;
use crate::coding::{checkpoint, files::Ledger, guard::LoopGuard, search};
use crate::providers::{Conversation, ToolCall, ToolResult};
use crate::store::{Store, TaskHandle, TaskStatus};
use crate::proctrace::Tracer;
use crate::sysstate;
use crate::tools;
use anyhow::{Context, Result, bail};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::process::Command;

pub struct Engine {
    pub store: Arc<Store>,
    pub http: reqwest::Client,
    pub tracer: Tracer,
    pub sys: sysstate::Shared,
}

pub async fn run_task(eng: Arc<Engine>, task_id: String, h: Arc<TaskHandle>) {
    let store = eng.store.clone();
    let outcome = run_inner(&eng, &task_id, &h).await;
    let (status, result) = match outcome {
        Ok((status, text)) => (status, text),
        Err(e) => {
            let msg = format!("{e:#}");
            store.emit(&h, &task_id, "task.error", json!({"message": msg})).await;
            (TaskStatus::Failed, msg)
        }
    };
    store
        .emit(
            &h,
            &task_id,
            "task.finished",
            json!({"status": status, "result": result}),
        )
        .await;
    let _ = store
        .update_task(&task_id, |m| {
            m.status = status;
            m.finished_ms = Some(now_ms());
            m.result = Some(result);
        })
        .await;
    store.drop_handle(&task_id).await;
}

async fn run_inner(eng: &Engine, task_id: &str, h: &Arc<TaskHandle>) -> Result<(TaskStatus, String)> {
    let store = &eng.store;
    let http = &eng.http;
    let meta = store
        .update_task(task_id, |m| m.status = TaskStatus::Running)
        .await?;
    let provider = store
        .providers
        .read()
        .await
        .get(&meta.provider)
        .cloned()
        .with_context(|| format!("provider \"{}\" not found", meta.provider))?;

    store
        .emit(
            h,
            task_id,
            "task.started",
            json!({
                "prompt": meta.prompt,
                "repo": meta.repo,
                "provider": meta.provider,
                "provider_kind": provider.kind,
                "model": meta.model,
                "system_prompt": meta.system.clone().or(provider.system.clone()),
            }),
        )
        .await;

    let workdir = prepare_workdir(store, task_id, &meta.repo).await?;
    store
        .update_task(task_id, |m| m.workdir = Some(workdir.display().to_string()))
        .await?;
    store
        .emit(h, task_id, "workspace.ready", json!({"path": workdir.display().to_string()}))
        .await;

    let specs = tools::specs();
    let mut convo = Conversation::new(provider, meta.model.clone(), meta.system.clone(), &meta.prompt);
    let mut cancel = h.cancel_tx.subscribe();
    let mut last_text = String::new();
    let ledger = Ledger::default();
    let guard = LoopGuard::default();
    let mut compacted_seen = 0usize;

    for step in 1..=meta.max_steps {
        if *cancel.borrow() {
            return Ok((TaskStatus::Cancelled, "cancelled".into()));
        }
        store
            .emit(
                h,
                task_id,
                "model.request",
                json!({"step": step, "model": convo.model(), "messages": convo.message_count()}),
            )
            .await;

        let turn = tokio::select! {
            t = convo.step(http, &specs) => t?,
            _ = cancel.wait_for(|c| *c) => return Ok((TaskStatus::Cancelled, "cancelled".into())),
        };
        store
            .emit(
                h,
                task_id,
                "model.response",
                json!({
                    "step": step,
                    "thinking": turn.thinking,
                    "text": turn.text,
                    "tool_calls": turn.calls,
                    "stop": turn.stop,
                    "usage": turn.usage,
                    "context": turn.context,
                    "request": turn.request,
                    "response": turn.response,
                }),
            )
            .await;
        if turn.context.compacted_messages > 0 && turn.context.compacted_messages != compacted_seen {
            compacted_seen = turn.context.compacted_messages;
            store.emit(h, task_id, "context.checkpoint", json!({"step": step, "stats": turn.context})).await;
        }
        if !turn.text.is_empty() {
            last_text = turn.text.clone();
        }
        if turn.calls.is_empty() {
            if turn.stop == "refusal" {
                return Ok((TaskStatus::Failed, format!("model refused: {last_text}")));
            }
            return Ok((TaskStatus::Done, last_text));
        }

        // An undo point before any step that can change files.
        if turn.calls.iter().any(|c| !tools::read_only(&c.name)) {
            let (dir, id) = (workdir.clone(), task_id.to_string());
            let step_no = step;
            if let Ok(Some(commit)) =
                tokio::task::spawn_blocking(move || checkpoint::snapshot(&dir, &id, step_no)).await
            {
                store.emit(h, task_id, "checkpoint.saved", json!({"step": step, "commit": commit})).await;
            }
        }

        let parallel = turn.calls.len() > 1 && turn.calls.iter().all(|c| tools::read_only(&c.name));
        let mut results = Vec::with_capacity(turn.calls.len());
        for call in &turn.calls {
            store
                .emit(
                    h,
                    task_id,
                    "tool.started",
                    json!({"id": call.id, "name": call.name, "input": call.input, "parallel": parallel}),
                )
                .await;
            if !parallel {
                let o = run_call(eng, task_id, h, &workdir, call, &ledger, &guard).await;
                finish_call(store, h, task_id, call, &o).await;
                results.push(ToolResult { id: call.id.clone(), output: o.output, is_error: o.is_error });
            }
        }
        if parallel {
            let outs = futures::future::join_all(
                turn.calls.iter().map(|c| run_call(eng, task_id, h, &workdir, c, &ledger, &guard)),
            )
            .await;
            for (call, o) in turn.calls.iter().zip(outs) {
                finish_call(store, h, task_id, call, &o).await;
                results.push(ToolResult { id: call.id.clone(), output: o.output, is_error: o.is_error });
            }
        }
        convo.push_results(results);
    }
    Ok((TaskStatus::Failed, format!("stopped after {} steps", meta.max_steps)))
}

async fn run_call(
    eng: &Engine,
    task_id: &str,
    h: &Arc<TaskHandle>,
    workdir: &Path,
    call: &ToolCall,
    ledger: &Ledger,
    guard: &LoopGuard,
) -> tools::ToolOutcome {
    if let Some(e) = &call.input_error {
        return tools::ToolOutcome { output: format!("arguments were not valid JSON: {e}"), is_error: true, meta: json!({}) };
    }
    let started = std::time::Instant::now();
    let mut o = if call.name == "search_history" {
        search_history(&eng.store, task_id, &call.input).await
    } else {
        tools::run(
            &call.name,
            &call.input,
            tools::Ctx {
                cwd: workdir,
                task_id,
                call_id: &call.id,
                cancel: h.cancel_tx.subscribe(),
                tracer: &eng.tracer,
                sys: &eng.sys,
                ledger,
                guard,
            },
        )
        .await
    };
    if let Some(m) = o.meta.as_object_mut() {
        m.entry("duration_ms").or_insert(json!(started.elapsed().as_millis() as u64));
    }
    o
}

async fn finish_call(store: &Store, h: &Arc<TaskHandle>, task_id: &str, call: &ToolCall, o: &tools::ToolOutcome) {
    store
        .emit(
            h,
            task_id,
            "tool.finished",
            json!({
                "id": call.id,
                "name": call.name,
                "is_error": o.is_error,
                "output": o.output,
                "meta": o.meta,
            }),
        )
        .await;
}

/// BM25 over every tool output and reply this task produced, cut into
/// 40-line passages, so anything masked or checkpointed out of the model's
/// view can be read again word for word.
async fn search_history(store: &Store, task_id: &str, input: &serde_json::Value) -> tools::ToolOutcome {
    let Some(q) = input.get("query").and_then(|v| v.as_str()) else {
        return tools::ToolOutcome { output: "missing \"query\"".into(), is_error: true, meta: json!({}) };
    };
    let limit = input.get("limit").and_then(|v| v.as_u64()).unwrap_or(5).clamp(1, 20) as usize;
    let events = store.read_events(task_id, 0).await;
    let mut started: std::collections::HashMap<String, (String, String)> = Default::default();
    let mut passages: Vec<(String, String)> = Vec::new();
    for e in &events {
        match e.kind.as_str() {
            "tool.started" => {
                let id = e.data["id"].as_str().unwrap_or_default().to_string();
                let name = e.data["name"].as_str().unwrap_or_default().to_string();
                let input = tools::cap_line(&e.data["input"].to_string(), 160);
                started.insert(id, (name, input));
            }
            "tool.finished" => {
                let id = e.data["id"].as_str().unwrap_or_default();
                let (name, input) = started.get(id).cloned().unwrap_or_default();
                if name == "search_history" {
                    continue;
                }
                let out = e.data["output"].as_str().unwrap_or_default();
                let lines: Vec<&str> = out.lines().collect();
                for (k, chunk) in lines.chunks(40).enumerate() {
                    passages.push((format!("#{} {name} {input} (lines {}-{})", e.seq, k * 40 + 1, k * 40 + chunk.len()), chunk.join("\n")));
                }
            }
            "model.response" => {
                for key in ["text", "thinking"] {
                    let t = e.data[key].as_str().unwrap_or_default();
                    if !t.is_empty() {
                        passages.push((format!("#{} model {key}, step {}", e.seq, e.data["step"]), t.to_string()));
                    }
                }
            }
            _ => {}
        }
    }
    let docs: Vec<Vec<String>> = passages.iter().map(|(h, b)| search::tokenize(&format!("{h} {b}"))).collect();
    let bm = search::Bm25::new(&docs);
    let terms = search::tokenize(q);
    let mut ranked: Vec<(f64, usize)> = (0..passages.len()).map(|i| (bm.score(i, &terms), i)).filter(|(s, _)| *s > 0.0).collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.truncate(limit);
    if ranked.is_empty() {
        return tools::ToolOutcome { output: format!("nothing in this task's history matches \"{q}\""), is_error: false, meta: json!({"passages": passages.len()}) };
    }
    let mut out = String::new();
    for (_, i) in &ranked {
        let (head, body) = &passages[*i];
        out.push_str(&format!("[{head}]\n{}\n\n", tools::cap_chars(body, 6000)));
    }
    tools::ToolOutcome { output: out, is_error: false, meta: json!({"passages": passages.len(), "returned": ranked.len()}) }
}

/// A local path is used in place. A git URL is cloned into `work/<id>/repo`.
/// An empty repo gives the task an empty folder.
async fn prepare_workdir(store: &Store, task_id: &str, repo: &str) -> Result<PathBuf> {
    let repo = repo.trim();
    if repo.starts_with('/') {
        let p = PathBuf::from(repo);
        if !p.is_dir() {
            bail!("{} is not a folder", p.display());
        }
        return Ok(p);
    }
    let base = store.work_dir(task_id);
    tokio::fs::create_dir_all(&base).await?;
    if repo.is_empty() {
        return Ok(base);
    }
    let dest = base.join("repo");
    let out = Command::new("git")
        .arg("clone")
        .arg("--")
        .arg(repo)
        .arg(&dest)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .await
        .context("could not run git")?;
    if !out.status.success() {
        bail!("git clone failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(dest)
}
