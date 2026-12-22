//! `agenticctl`: command line for the AgenticOS Linux engine.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "agenticctl", version, about = "Control the AgenticOS Linux engine")]
struct Cli {
    /// Daemon address.
    #[arg(long, env = "AGENTICD_URL", default_value = "http://127.0.0.1:7700")]
    url: String,
    /// Access token. Defaults to the one in the state directory.
    #[arg(long, env = "AGENTICD_TOKEN")]
    token: Option<String>,
    /// State directory, used to find the token.
    #[arg(long, env = "AGENTICD_STATE", default_value = "/var/lib/agenticos")]
    state: String,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Manage model providers.
    #[command(subcommand)]
    Provider(ProviderCmd),
    /// Run and watch tasks.
    #[command(subcommand)]
    Task(TaskCmd),
    /// Manage dashboard sign-in users.
    #[command(subcommand)]
    User(UserCmd),
    /// Print the web panel token.
    Token,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Openai,
    Anthropic,
}

#[derive(Subcommand)]
enum ProviderCmd {
    /// List providers (keys are never shown).
    List,
    /// Add or update a provider. Any OpenAI- or Anthropic-compatible endpoint works.
    Set {
        id: String,
        #[arg(long, value_enum)]
        kind: KindArg,
        #[arg(long)]
        base_url: String,
        /// Read the key from this environment variable (keeps it out of shell history).
        #[arg(long)]
        key_env: Option<String>,
        /// Read the key from stdin.
        #[arg(long)]
        key_stdin: bool,
        #[arg(long)]
        model: Option<String>,
        /// Extra header, repeatable: --header "Name: value".
        #[arg(long = "header")]
        headers: Vec<String>,
        /// JSON object merged into every request body.
        #[arg(long)]
        extra_body: Option<String>,
        /// Optional system prompt. None by default.
        #[arg(long)]
        system: Option<String>,
    },
    /// Remove a provider.
    Rm { id: String },
}

#[derive(Subcommand)]
enum UserCmd {
    /// List users who can sign in to the dashboard.
    List,
    /// Add a user or change their password. Asks for it, or reads it from stdin.
    Set {
        name: String,
        /// Read the password from stdin instead of asking (for scripts).
        #[arg(long)]
        password_stdin: bool,
    },
    /// Remove a user.
    Rm { name: String },
}

#[derive(Subcommand)]
enum TaskCmd {
    /// Start a task and follow it live.
    Run {
        /// What to do.
        prompt: String,
        /// Git URL to clone, or an absolute path to work in place.
        #[arg(long, default_value = "")]
        repo: String,
        #[arg(long)]
        provider: String,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        system: Option<String>,
        #[arg(long)]
        max_steps: Option<u32>,
        /// Start it and return without following.
        #[arg(long)]
        detach: bool,
    },
    /// List tasks, newest first.
    List,
    /// Show a task's steps.
    Logs {
        id: String,
        #[arg(long, short)]
        follow: bool,
    },
    /// Stop a running task.
    Cancel { id: String },
}

struct Client {
    http: reqwest::Client,
    url: String,
    token: String,
}

impl Client {
    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut req = self
            .http
            .request(method, format!("{}{}", self.url.trim_end_matches('/'), path))
            .bearer_auth(&self.token);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send().await.context("could not reach agenticd")?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
                .unwrap_or(text);
            bail!("{status}: {msg}");
        }
        if text.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let token_path = format!("{}/admin.token", cli.state);
    let token = match cli.token.clone() {
        Some(t) => t,
        None => std::fs::read_to_string(&token_path)
            .with_context(|| format!("read {token_path} (run as root, or set AGENTICD_TOKEN)"))?
            .trim()
            .to_string(),
    };
    if let Cmd::Token = cli.cmd {
        println!("{token}");
        return Ok(());
    }
    let c = Client { http: reqwest::Client::new(), url: cli.url.clone(), token };

    match cli.cmd {
        Cmd::Token => unreachable!(),
        Cmd::Provider(ProviderCmd::List) => {
            let list = c.call(reqwest::Method::GET, "/api/providers", None).await?;
            for p in list.as_array().into_iter().flatten() {
                println!(
                    "{:<16} {:<10} {:<45} key:{:<4} model:{}",
                    s(p, "id"),
                    s(p, "kind"),
                    s(p, "base_url"),
                    if p["has_key"].as_bool() == Some(true) { "yes" } else { "no" },
                    p["default_model"].as_str().unwrap_or("-"),
                );
            }
        }
        Cmd::Provider(ProviderCmd::Set { id, kind, base_url, key_env, key_stdin, model, headers, extra_body, system }) => {
            let mut body = Map::new();
            body.insert("kind".into(), json!(match kind { KindArg::Openai => "openai", KindArg::Anthropic => "anthropic" }));
            body.insert("base_url".into(), json!(base_url));
            let key = if let Some(var) = key_env {
                Some(std::env::var(&var).with_context(|| format!("env var {var} is not set"))?)
            } else if key_stdin {
                let mut k = String::new();
                std::io::stdin().read_line(&mut k)?;
                Some(k.trim().to_string())
            } else {
                None
            };
            if let Some(k) = key {
                body.insert("api_key".into(), json!(k));
            }
            if let Some(m) = model {
                body.insert("default_model".into(), json!(m));
            }
            if !headers.is_empty() {
                let mut map = BTreeMap::new();
                for h in headers {
                    let (k, v) = h.split_once(':').context("--header must look like \"Name: value\"")?;
                    map.insert(k.trim().to_string(), v.trim().to_string());
                }
                body.insert("headers".into(), json!(map));
            }
            if let Some(eb) = extra_body {
                let v: Value = serde_json::from_str(&eb).context("--extra-body is not valid JSON")?;
                body.insert("extra_body".into(), v);
            }
            if let Some(sp) = system {
                body.insert("system".into(), json!(sp));
            }
            let v = c.call(reqwest::Method::PUT, &format!("/api/providers/{id}"), Some(Value::Object(body))).await?;
            println!("saved provider {} ({}, key: {})", s(&v, "id"), s(&v, "kind"), if v["has_key"].as_bool() == Some(true) { "set" } else { "none" });
        }
        Cmd::Provider(ProviderCmd::Rm { id }) => {
            c.call(reqwest::Method::DELETE, &format!("/api/providers/{id}"), None).await?;
            println!("removed {id}");
        }
        Cmd::Task(TaskCmd::Run { prompt, repo, provider, model, system, max_steps, detach }) => {
            let body = json!({"prompt": prompt, "repo": repo, "provider": provider, "model": model, "system": system, "max_steps": max_steps});
            let t = c.call(reqwest::Method::POST, "/api/tasks", Some(body)).await?;
            let id = s(&t, "id").to_string();
            println!("task {id} started ({} / {})", s(&t, "provider"), s(&t, "model"));
            if !detach {
                follow(&c, &id, true).await?;
            }
        }
        Cmd::User(UserCmd::List) => {
            let v = c.call(reqwest::Method::GET, "/api/users", None).await?;
            for u in v["users"].as_array().into_iter().flatten() {
                println!("{}", u.as_str().unwrap_or(""));
            }
        }
        Cmd::User(UserCmd::Set { name, password_stdin }) => {
            let password = if password_stdin {
                let mut p = String::new();
                std::io::stdin().read_line(&mut p)?;
                p.trim_end_matches(['\n', '\r']).to_string()
            } else {
                let p1 = ask_hidden("New password: ")?;
                let p2 = ask_hidden("Repeat it: ")?;
                if p1 != p2 {
                    bail!("the two passwords don't match");
                }
                p1
            };
            c.call(reqwest::Method::PUT, &format!("/api/users/{name}"), Some(json!({"password": password}))).await?;
            println!("{name} can now sign in to the dashboard");
        }
        Cmd::User(UserCmd::Rm { name }) => {
            c.call(reqwest::Method::DELETE, &format!("/api/users/{name}"), None).await?;
            println!("removed {name}");
        }
        Cmd::Task(TaskCmd::List) => {
            let list = c.call(reqwest::Method::GET, "/api/tasks", None).await?;
            for t in list.as_array().into_iter().flatten() {
                let prompt: String = s(t, "prompt").chars().take(60).collect();
                println!("{}  {:<11} {:<12} {}", s(t, "id"), s(t, "status"), s(t, "provider"), prompt.replace('\n', " "));
            }
        }
        Cmd::Task(TaskCmd::Logs { id, follow: f }) => follow(&c, &id, f).await?,
        Cmd::Task(TaskCmd::Cancel { id }) => {
            c.call(reqwest::Method::POST, &format!("/api/tasks/{id}/cancel"), None).await?;
            println!("cancel sent");
        }
    }
    Ok(())
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

async fn follow(c: &Client, id: &str, live: bool) -> Result<()> {
    let mut after = 0u64;
    loop {
        let evs = c.call(reqwest::Method::GET, &format!("/api/tasks/{id}/events?after={after}"), None).await?;
        let mut finished = false;
        for ev in evs.as_array().into_iter().flatten() {
            after = ev["seq"].as_u64().unwrap_or(after);
            print_event(ev);
            if ev["kind"] == "task.finished" {
                finished = true;
            }
        }
        if finished || !live {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
}

fn short(v: &str, n: usize) -> String {
    let one: String = v.chars().take(n).collect();
    if v.chars().count() > n { format!("{one}…") } else { one }
}

fn print_event(ev: &Value) {
    let d = &ev["data"];
    let seq = ev["seq"].as_u64().unwrap_or(0);
    match ev["kind"].as_str().unwrap_or("") {
        "task.started" => println!("#{seq} start  {} via {} / {}", short(s(d, "prompt"), 80), s(d, "provider"), s(d, "model")),
        "workspace.ready" => println!("#{seq} folder {}", s(d, "path")),
        "model.request" => println!("#{seq} model  step {} …", d["step"]),
        "model.response" => {
            let text = s(d, "text");
            if !text.is_empty() {
                println!("#{seq} says   {}", short(text, 400));
            }
        }
        "tool.started" => {
            let input = &d["input"];
            let what = input.get("command").and_then(Value::as_str).or_else(|| input.get("path").and_then(Value::as_str)).unwrap_or("");
            println!("#{seq} tool   {} {}", s(d, "name"), short(what, 200));
        }
        "tool.finished" => {
            let mark = if d["is_error"].as_bool() == Some(true) { "✗" } else { "✓" };
            println!("#{seq} {mark}      {}", short(&s(d, "output").replace('\n', " ⏎ "), 200));
        }
        "proc.exec" => {
            let argv: Vec<&str> = d["argv"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            println!("#{seq}   proc {} {}", d["pid"], short(&argv.join(" "), 160));
        }
        "proc.exit" => {
            if d["exit_code"].as_i64().unwrap_or(0) != 0 || d["signal"].as_i64().unwrap_or(0) != 0 {
                println!("#{seq}   exit {} code {} signal {}", d["pid"], d["exit_code"], d["signal"]);
            }
        }
        "task.error" => println!("#{seq} error  {}", s(d, "message")),
        "task.finished" => println!("#{seq} done   {}: {}", d["status"].as_str().unwrap_or(""), short(s(d, "result"), 600)),
        other => println!("#{seq} {other}"),
    }
}

/// Read a line from the terminal without echoing it.
fn ask_hidden(prompt: &str) -> Result<String> {
    use std::io::Write;
    eprint!("{prompt}");
    std::io::stderr().flush()?;
    let fd = libc::STDIN_FILENO;
    let mut old: libc::termios = unsafe { std::mem::zeroed() };
    let tty = unsafe { libc::tcgetattr(fd, &mut old) } == 0;
    if tty {
        let mut quiet = old;
        quiet.c_lflag &= !libc::ECHO;
        unsafe { libc::tcsetattr(fd, libc::TCSANOW, &quiet) };
    }
    let mut line = String::new();
    let res = std::io::stdin().read_line(&mut line);
    if tty {
        unsafe { libc::tcsetattr(fd, libc::TCSANOW, &old) };
        eprintln!();
    }
    res?;
    Ok(line.trim_end_matches(['\n', '\r']).to_string())
}
