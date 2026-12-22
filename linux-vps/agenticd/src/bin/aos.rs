//! `aos`: the coding agent in your terminal. Runs the same engine as the
//! server, in the folder you are in, with no daemon needed.
//!
//!   aos "fix the failing test"        run a task here and stream it
//!   aos provider set ID --kind openai --base-url URL --model M --key-env VAR
//!   aos map "auth session"            print the repo map for a query
//!   aos search "verify_password"      ranked code search
//!   aos undo [--all]                  undo the last task's last step (or all of it)

use agenticd::agent::{self, Engine};
use agenticd::coding::{checkpoint, repomap, search};
use agenticd::events::now_ms;
use agenticd::providers::{Kind, Provider, valid_id};
use agenticd::store::{Store, TaskMeta, TaskStatus};
use agenticd::{proctrace, sysstate};
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "aos", version, about = "aos coding agent: runs in the current folder")]
struct Cli {
    /// What to do, in plain words. Starts a task in the current folder.
    prompt: Vec<String>,
    /// Provider id (see `aos provider list`). Default: the only one, or AOS_PROVIDER.
    #[arg(long, short, env = "AOS_PROVIDER")]
    provider: Option<String>,
    /// Model. Default: the provider's default model.
    #[arg(long, short, env = "AOS_MODEL")]
    model: Option<String>,
    #[arg(long, default_value_t = 200)]
    max_steps: u32,
    /// Show every process each command started (from the kernel, needs root).
    #[arg(long, short)]
    verbose: bool,
    /// Where aos keeps providers, tasks and logs.
    #[arg(long, env = "AOS_HOME")]
    home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Manage model providers.
    Provider {
        #[command(subcommand)]
        cmd: ProviderCmd,
    },
    /// Print the repo map for a query.
    Map {
        query: Vec<String>,
        #[arg(long, default_value_t = 2048)]
        tokens: usize,
        #[arg(long)]
        file: Vec<String>,
    },
    /// Ranked code search in the current folder.
    Search {
        query: Vec<String>,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        glob: Option<String>,
    },
    /// Undo the last task's last step here, or the whole task with --all.
    Undo {
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum ProviderCmd {
    List,
    Set {
        id: String,
        #[arg(long, value_parser = ["openai", "anthropic"])]
        kind: String,
        #[arg(long)]
        base_url: String,
        #[arg(long)]
        model: Option<String>,
        /// Read the key from this environment variable.
        #[arg(long)]
        key_env: Option<String>,
        /// Read the key from stdin.
        #[arg(long)]
        key_stdin: bool,
        /// Extra header, NAME=VALUE (repeatable).
        #[arg(long)]
        header: Vec<String>,
        /// JSON merged into every request body.
        #[arg(long)]
        extra_body: Option<String>,
        #[arg(long)]
        context_window: Option<u64>,
        #[arg(long)]
        prompt_cache: Option<bool>,
    },
    Rm {
        id: String,
    },
}

fn home(cli: &Cli) -> PathBuf {
    if let Some(h) = &cli.home {
        return h.clone();
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("aos")
}

struct Paint {
    on: bool,
}

impl Paint {
    fn w(&self, code: &str, s: &str) -> String {
        if self.on { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() }
    }
    fn dim(&self, s: &str) -> String {
        self.w("2", s)
    }
    fn cyan(&self, s: &str) -> String {
        self.w("36", s)
    }
    fn green(&self, s: &str) -> String {
        self.w("32", s)
    }
    fn red(&self, s: &str) -> String {
        self.w("31", s)
    }
    fn bold(&self, s: &str) -> String {
        self.w("1", s)
    }
}

fn one_line(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

fn title(name: &str, input: &Value) -> String {
    let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    match name {
        "bash" => format!("$ {}", one_line(&s("command"), 110)),
        "read_file" => format!("Read {}", s("path")),
        "write_file" => format!("Write {}", s("path")),
        "apply_patch" => {
            let files: Vec<String> = s("patch")
                .lines()
                .filter_map(|l| {
                    ["*** Update File: ", "*** Add File: ", "*** Delete File: "]
                        .iter()
                        .find_map(|m| l.trim().strip_prefix(m).map(|p| p.trim().to_string()))
                })
                .collect();
            format!("Edit {}", files.join(", "))
        }
        "search" => format!("Search \"{}\"", one_line(&s("query"), 80)),
        "find_files" => format!("Find files \"{}\"", s("query")),
        "repo_map" => format!("Map the repo for \"{}\"", one_line(&s("query"), 80)),
        "search_history" => format!("Search history \"{}\"", one_line(&s("query"), 80)),
        other => other.to_string(),
    }
}

fn print_event(p: &Paint, e: &agenticd::events::Event, verbose: bool) {
    let d = &e.data;
    match e.kind.as_str() {
        "workspace.ready" => println!("{}", p.dim(&format!("in {}", d["path"].as_str().unwrap_or("")))),
        "model.response" => {
            let th = d["thinking"].as_str().unwrap_or("");
            if !th.is_empty() {
                for l in th.lines() {
                    println!("{}", p.dim(&format!("  │ {l}")));
                }
            }
            let t = d["text"].as_str().unwrap_or("");
            if !t.is_empty() {
                println!("{t}");
            }
            let u = &d["usage"];
            let cached = u["cache_read_input_tokens"].as_u64().or_else(|| u["prompt_tokens_details"]["cached_tokens"].as_u64());
            let input = u["input_tokens"].as_u64().or_else(|| u["prompt_tokens"].as_u64());
            if let Some(i) = input {
                let mut s = format!("  step {} · {i} in", d["step"]);
                if let Some(c) = cached.filter(|c| *c > 0) {
                    s.push_str(&format!(" ({c} cached)"));
                }
                if let Some(o) = u["output_tokens"].as_u64().or_else(|| u["completion_tokens"].as_u64()) {
                    s.push_str(&format!(" · {o} out"));
                }
                println!("{}", p.dim(&s));
            }
        }
        "tool.started" => {
            let mark = if d["parallel"] == true { "◆" } else { "●" };
            println!("{} {}", p.cyan(mark), title(d["name"].as_str().unwrap_or(""), &d["input"]));
        }
        "tool.finished" => {
            let ms = d["meta"]["duration_ms"].as_u64().unwrap_or(0);
            let out = d["output"].as_str().unwrap_or("");
            let first = out.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            if d["is_error"] == true {
                println!("  {} {}", p.red("✗"), p.dim(&format!("{ms} ms · {}", one_line(first, 140))));
                if out.contains("<diagnostics") {
                    println!("  {}", p.dim("compiler errors came back with their code lines"));
                }
                if out.contains("[loop guard]") {
                    println!("  {}", p.red("loop guard: same failure again"));
                }
            } else {
                let mut summary = one_line(first, 140);
                if let Some(ch) = d["meta"]["changes"].as_array() {
                    summary = ch
                        .iter()
                        .map(|c| format!("{} +{} -{}", c["path"].as_str().unwrap_or(""), c["added"], c["removed"]))
                        .collect::<Vec<_>>()
                        .join(", ");
                }
                println!("  {} {}", p.green("✓"), p.dim(&format!("{ms} ms · {summary}")));
            }
        }
        "context.checkpoint" => println!(
            "{}",
            p.bold(&format!(
                "◇ context checkpoint: {} older messages summarized, full log kept",
                d["stats"]["compacted_messages"]
            ))
        ),
        "proc.exec" if verbose => println!("{}", p.dim(&format!("    exec {}", one_line(&d["cmdline"].to_string(), 120)))),
        "task.error" => println!("{} {}", p.red("error:"), d["message"].as_str().unwrap_or("")),
        _ => {}
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let p = Paint { on: std::io::IsTerminal::is_terminal(&std::io::stdout()) && std::env::var_os("NO_COLOR").is_none() };
    let cwd = std::env::current_dir()?;
    match &cli.cmd {
        Some(Cmd::Map { query, tokens, file }) => {
            let q = query.join(" ");
            let t = std::time::Instant::now();
            let m = repomap::build(&cwd, &repomap::MapRequest { query: &q, focus_files: file, max_tokens: *tokens })?;
            print!("{}", m.text);
            eprintln!("{}", p.dim(&format!("{} files, {} definitions, {} ms", m.files_indexed, m.definitions, t.elapsed().as_millis())));
            return Ok(());
        }
        Some(Cmd::Search { query, regex, glob }) => {
            let q = query.join(" ");
            let opts = search::SearchOpts { regex: *regex, case_sensitive: false, glob: glob.clone(), max_files: 20, max_hits_per_file: 6 };
            let (files, total) = search::grep(&cwd, &q, &opts)?;
            for f in &files {
                println!("{}", p.cyan(&f.path));
                for h in &f.hits {
                    println!("{:>6}: {}", h.line, h.text);
                }
            }
            eprintln!("{}", p.dim(&format!("{total} matches")));
            return Ok(());
        }
        _ => {}
    }

    let store = Store::open(home(&cli)).context("open aos home")?;
    match &cli.cmd {
        Some(Cmd::Provider { cmd }) => return provider_cmd(&store, cmd).await,
        Some(Cmd::Undo { all }) => return undo(&store, &cwd, *all, &p).await,
        _ => {}
    }

    let prompt = cli.prompt.join(" ");
    if prompt.trim().is_empty() {
        bail!("say what to do, for example: aos \"make the tests pass\"");
    }
    let provider = {
        let ps = store.providers.read().await;
        match &cli.provider {
            Some(id) => ps.get(id).cloned().with_context(|| format!("no provider \"{id}\"; add one with `aos provider set`"))?,
            None if ps.len() == 1 => ps.values().next().cloned().unwrap(),
            None if ps.is_empty() => bail!("no provider yet; add one with `aos provider set ID --kind openai --base-url URL --model M --key-env VAR`"),
            None => bail!("several providers; pick one with --provider ({})", ps.keys().cloned().collect::<Vec<_>>().join(", ")),
        }
    };
    let model = cli
        .model
        .clone()
        .or(provider.default_model.clone())
        .context("no model given and the provider has no default model")?;

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(15 * 60))
        .user_agent(concat!("aos/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let (tracer, mut traced, _note) = proctrace::Tracer::start();
    let sys = sysstate::start();
    let eng = Arc::new(Engine { store: store.clone(), http, tracer, sys });

    let id = uuid::Uuid::now_v7().to_string();
    let meta = TaskMeta {
        id: id.clone(),
        prompt,
        repo: cwd.display().to_string(),
        provider: provider.id.clone(),
        model: model.clone(),
        system: None,
        max_steps: cli.max_steps,
        status: TaskStatus::Queued,
        created_ms: now_ms(),
        finished_ms: None,
        workdir: None,
        result: None,
    };
    store.save_task(&meta).await?;
    let h = store.open_handle(&id).await?;
    let mut rx = store.events_tx.subscribe();
    println!("{}", p.dim(&format!("aos · {} · {model}", provider.id)));

    let fwd = store.clone();
    tokio::spawn(async move {
        while let Some(t) = traced.recv().await {
            if let Some(h) = fwd.handle(&t.owner.task_id).await {
                let kind = match t.event {
                    proctrace::ProcEvent::Exec { .. } => "proc.exec",
                    proctrace::ProcEvent::Exit { .. } => "proc.exit",
                };
                let mut data = serde_json::to_value(&t.event).unwrap_or_default();
                if let Some(m) = data.as_object_mut() {
                    m.insert("call_id".into(), serde_json::json!(t.owner.call_id));
                }
                fwd.emit(&h, &t.owner.task_id, kind, data).await;
            }
        }
    });

    let cancel = h.cancel_tx.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            let _ = cancel.send_replace(true);
        }
    });
    let run = tokio::spawn(agent::run_task(eng, id.clone(), h));
    loop {
        match rx.recv().await {
            Ok(e) if e.task_id == id => {
                print_event(&p, &e, cli.verbose);
                if e.kind == "task.finished" {
                    let status = e.data["status"].as_str().unwrap_or("");
                    let mark = if status == "done" { p.green("done") } else { p.red(status) };
                    println!("{} {}", p.bold("■"), mark);
                    break;
                }
            }
            Ok(_) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
            Err(_) => break,
        }
    }
    let _ = run.await;
    Ok(())
}

async fn provider_cmd(store: &Arc<Store>, cmd: &ProviderCmd) -> Result<()> {
    match cmd {
        ProviderCmd::List => {
            for (id, pr) in store.providers.read().await.iter() {
                let v = pr.view();
                println!(
                    "{id}\t{:?}\t{}\tmodel={}\tkey={}",
                    v.kind,
                    v.base_url,
                    v.default_model.as_deref().unwrap_or("-"),
                    if v.has_key { "set" } else { "none" }
                );
            }
        }
        ProviderCmd::Set { id, kind, base_url, model, key_env, key_stdin, header, extra_body, context_window, prompt_cache } => {
            if !valid_id(id) {
                bail!("id must be 1-40 chars of a-z, 0-9, - or _");
            }
            let api_key = if *key_stdin {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s)?;
                Some(s.trim().to_string())
            } else if let Some(var) = key_env {
                Some(std::env::var(var).with_context(|| format!("${var} is not set"))?)
            } else {
                store.providers.read().await.get(id).and_then(|p| p.api_key.clone())
            };
            let mut headers = BTreeMap::new();
            for hd in header {
                let (k, v) = hd.split_once('=').context("--header must be NAME=VALUE")?;
                headers.insert(k.trim().to_string(), v.trim().to_string());
            }
            let extra = match extra_body {
                Some(s) => Some(serde_json::from_str::<Value>(s).context("--extra-body must be JSON")?),
                None => None,
            };
            let pr = Provider {
                id: id.clone(),
                kind: if kind == "anthropic" { Kind::Anthropic } else { Kind::Openai },
                base_url: base_url.trim_end_matches('/').to_string(),
                api_key: api_key.filter(|k| !k.is_empty()),
                default_model: model.clone(),
                headers,
                extra_body: extra,
                system: None,
                context_window: *context_window,
                prompt_cache: *prompt_cache,
            };
            store.providers.write().await.insert(id.clone(), pr);
            store.save_providers().await?;
            println!("saved provider {id}");
        }
        ProviderCmd::Rm { id } => {
            store.providers.write().await.remove(id);
            store.save_providers().await?;
            println!("removed {id}");
        }
    }
    Ok(())
}

async fn undo(store: &Arc<Store>, cwd: &std::path::Path, all: bool, p: &Paint) -> Result<()> {
    let here = cwd.display().to_string();
    let task = store
        .tasks
        .read()
        .await
        .values()
        .filter(|t| t.workdir.as_deref() == Some(here.as_str()))
        .max_by_key(|t| t.created_ms)
        .cloned()
        .context("no aos task has run in this folder")?;
    let out = std::process::Command::new("git")
        .args(["for-each-ref", "--format=%(refname) %(objectname)", &format!("refs/aos/{}/", task.id)])
        .current_dir(cwd)
        .output()?;
    let mut refs: Vec<(u32, String)> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let (r, c) = l.split_once(' ')?;
            Some((r.rsplit('/').next()?.parse().ok()?, c.to_string()))
        })
        .filter(|(s, _)| *s != u32::MAX)
        .collect();
    refs.sort();
    let pick = if all { refs.first() } else { refs.last() }.context("that task saved no undo points")?;
    checkpoint::restore(cwd, &task.id, &pick.1)?;
    let _ = std::process::Command::new("git").args(["update-ref", "-d", &format!("refs/aos/{}/{}", task.id, pick.0)]).current_dir(cwd).status();
    println!("{} files are back to before step {} of \"{}\"", p.green("✓"), pick.0, one_line(&task.prompt, 60));
    Ok(())
}
