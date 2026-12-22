//! `agenticd`: the AgenticOS Linux engine daemon.

use agenticd::{store::Store, web};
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

    let app = web::router(web::AppState { store: store.clone(), http });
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
    axum::serve(listener, app).await?;
    Ok(())
}
