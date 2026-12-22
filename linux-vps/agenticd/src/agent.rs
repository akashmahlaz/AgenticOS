//! The task loop: prepare the working directory, then let the model work until it
//! stops asking for tools. Every step is recorded as an event.

use crate::events::now_ms;
use crate::providers::{Conversation, ToolResult};
use crate::store::{Store, TaskHandle, TaskStatus};
use crate::proctrace::Tracer;
use crate::sysstate;
use crate::tools;
use anyhow::{Context, Result, bail};
use serde_json::json;
use std::path::PathBuf;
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
                    "request": turn.request,
                    "response": turn.response,
                }),
            )
            .await;
        if !turn.text.is_empty() {
            last_text = turn.text.clone();
        }
        if turn.calls.is_empty() {
            if turn.stop == "refusal" {
                return Ok((TaskStatus::Failed, format!("model refused: {last_text}")));
            }
            return Ok((TaskStatus::Done, last_text));
        }

        let mut results = Vec::with_capacity(turn.calls.len());
        for call in &turn.calls {
            store
                .emit(
                    h,
                    task_id,
                    "tool.started",
                    json!({"id": call.id, "name": call.name, "input": call.input}),
                )
                .await;
            let outcome = if let Some(e) = &call.input_error {
                tools::ToolOutcome {
                    output: format!("arguments were not valid JSON: {e}"),
                    is_error: true,
                    meta: json!({}),
                }
            } else {
                let started = std::time::Instant::now();
                let mut o = tools::run(
                    &call.name,
                    &call.input,
                    tools::Ctx {
                        cwd: &workdir,
                        task_id,
                        call_id: &call.id,
                        cancel: h.cancel_tx.subscribe(),
                        tracer: &eng.tracer,
                        sys: &eng.sys,
                    },
                )
                .await;
                if let Some(m) = o.meta.as_object_mut() {
                    m.entry("duration_ms").or_insert(json!(started.elapsed().as_millis() as u64));
                }
                o
            };
            store
                .emit(
                    h,
                    task_id,
                    "tool.finished",
                    json!({
                        "id": call.id,
                        "name": call.name,
                        "is_error": outcome.is_error,
                        "output": outcome.output,
                        "meta": outcome.meta,
                    }),
                )
                .await;
            results.push(ToolResult { id: call.id.clone(), output: outcome.output, is_error: outcome.is_error });
        }
        convo.push_results(results);
    }
    Ok((TaskStatus::Failed, format!("stopped after {} steps", meta.max_steps)))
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
