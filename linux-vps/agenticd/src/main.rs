//! `agenticd`: the AgenticOS Linux engine daemon.

use agenticd::{agent::Engine, proctrace, store::Store, sysstate, web};
use serde_json::json;
use std::sync::Arc;
use anyhow::{Context, Result};
use clap::Parser;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "agenticd", version, about = "AgenticOS Linux engine daemon")]
struct Args {
    /// Address for the API and web panel. Keep it on localhost and reach it over SSH.
    #[arg(long, env = "AGENTICD_LISTEN", default_value = "127.0.0.1:7700")]
    listen: String,
    /// State directory: providers, keys, tasks and event logs.
    #[arg(long, env = "AGENTICD_STATE", default_value = "/var/lib/agenticos")]
    state: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let store = Store::open(&args.state).with_context(|| format!("open state dir {}", args.state))?;
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(15 * 60))
        .user_agent(concat!("agenticd/", env!("CARGO_PKG_VERSION")))
        .build()?;

    let (tracer, mut traced, trace_note) = proctrace::Tracer::start();
    if let Some(n) = &trace_note {
        eprintln!("kernel process trace is off: {n}");
    }
    let sys = sysstate::start();
    let eng = Arc::new(Engine { store: store.clone(), http, tracer, sys });

    // Forward the kernel's process events into each task's ordered log.
    let fwd = store.clone();
    tokio::spawn(async move {
        while let Some(t) = traced.recv().await {
            if let Some(h) = fwd.handle(&t.owner.task_id).await {
                let kind = match t.event {
                    proctrace::ProcEvent::Exec { .. } => "proc.exec",
                    proctrace::ProcEvent::Exit { .. } => "proc.exit",
                };
                let mut data = serde_json::to_value(&t.event).unwrap_or(json!({}));
                if let Some(m) = data.as_object_mut() {
                    m.insert("call_id".into(), json!(t.owner.call_id));
                }
                fwd.emit(&h, &t.owner.task_id, kind, data).await;
            }
        }
    });

    let auth = Arc::new(agenticd::auth::Auth::open(std::path::Path::new(&args.state))?);
    let gh = agenticd::github::GitHub::open(std::path::Path::new(&args.state), eng.http.clone())?;
    let app = web::router(web::AppState { store: store.clone(), auth, eng, trace_note, gh });
    let listener = tokio::net::TcpListener::bind(&args.listen)
        .await
        .with_context(|| format!("bind {}", args.listen))?;
    eprintln!(
        "agenticd {} listening on http://{} (state: {}, token: {}/admin.token)",
        agenticd::VERSION,
        args.listen,
        args.state,
        args.state
    );
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await?;
    Ok(())
}
