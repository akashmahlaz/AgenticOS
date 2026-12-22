//! The aos GitHub agent.
//!
//! Connecting: the dashboard asks for a GitHub App manifest and submits it to
//! GitHub (the manifest flow). GitHub creates the app in your account and
//! sends the browser back with a one-time code, which the engine exchanges for
//! the app's id, private key and webhook secret, then sends you on to install
//! the app on the repositories you pick. Nothing is typed by hand.
//!
//! Working: a comment that mentions `@aos` on an issue or a pull request, by
//! someone with write access, starts a task. The engine clones the repository
//! with a one-hour installation token, lets the agent work, then commits,
//! pushes a branch and opens a pull request (or pushes to the pull request it
//! was asked on) and answers in the thread. When a check fails on a branch aos
//! opened, it reads the failure and pushes a fix, up to three times per PR.
//!
//! Docs: GitHub Apps manifest flow, JWT for apps (RS256, iat - 60 s, exp
//! <= 10 min, iss = client id), installation access tokens, webhook
//! validation (X-Hub-Signature-256, HMAC-SHA256, constant-time compare).

use crate::agent::{self, Engine};
use crate::events::now_ms;
use crate::store::{Store, TaskMeta, TaskStatus, write_private};
use anyhow::{Context, Result, anyhow, bail};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::process::Command;
use tokio::sync::Mutex;

pub const MAX_CI_FIXES: u32 = 3;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AppCreds {
    pub id: u64,
    pub slug: String,
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    pub webhook_secret: String,
    pub pem: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub owner: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installation {
    pub id: u64,
    pub account: String,
    #[serde(default)]
    pub repository_selection: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct State {
    #[serde(default)]
    pub app: Option<AppCreds>,
    #[serde(default)]
    pub installations: Vec<Installation>,
    /// Provider and model for GitHub tasks. Empty: the only provider, or the first.
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    /// PR key ("owner/repo#n") -> CI fixes tried.
    #[serde(default)]
    pub ci_fixes: BTreeMap<String, u32>,
    #[serde(default)]
    pending: Option<(String, u64)>,
}

/// Where GitHub lives. Tests point these at a stand-in.
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub api: String,
    pub web: String,
    pub git: String,
}

impl Endpoints {
    pub fn from_env() -> Self {
        let get = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string()).trim_end_matches('/').to_string();
        Self {
            api: get("AOS_GITHUB_API", "https://api.github.com"),
            web: get("AOS_GITHUB_WEB", "https://github.com"),
            git: get("AOS_GITHUB_GIT", "https://github.com"),
        }
    }
}

pub struct GitHub {
    path: PathBuf,
    pub state: Mutex<State>,
    pub ep: Endpoints,
    http: reqwest::Client,
    repo_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

#[derive(Serialize)]
struct Claims {
    iat: u64,
    exp: u64,
    iss: String,
}

fn secs() -> u64 {
    now_ms() / 1000
}

impl GitHub {
    pub fn open(state_dir: &Path, http: reqwest::Client) -> Result<Arc<Self>> {
        let path = state_dir.join("github.json");
        let state = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).context("parse github.json")?,
            Err(_) => State::default(),
        };
        Ok(Arc::new(Self { path, state: Mutex::new(state), ep: Endpoints::from_env(), http, repo_locks: Mutex::new(HashMap::new()) }))
    }

    async fn save(&self, s: &State) -> Result<()> {
        write_private(&self.path, &serde_json::to_vec_pretty(s)?)
    }

    /// What the dashboard may see: never the key, secrets or pending state.
    pub async fn view(&self, public_url: &str) -> Value {
        let s = self.state.lock().await;
        json!({
            "connected": s.app.is_some(),
            "app": s.app.as_ref().map(|a| json!({"id": a.id, "slug": a.slug, "html_url": a.html_url, "owner": a.owner})),
            "install_url": s.app.as_ref().map(|a| format!("{}/apps/{}/installations/new", self.ep.web, a.slug)),
            "installations": s.installations,
            "provider": s.provider,
            "model": s.model,
            "webhook_url": format!("{public_url}/api/github/webhook"),
        })
    }

    /// The manifest and the form action for the dashboard to submit.
    pub async fn manifest(&self, public_url: &str, org: Option<&str>) -> Result<Value> {
        let state_token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        {
            let mut s = self.state.lock().await;
            s.pending = Some((state_token.clone(), secs()));
            self.save(&s).await?;
        }
        let manifest = json!({
            "name": format!("aos-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]),
            "url": public_url,
            "description": "aos coding agent: mention @aos on an issue or pull request",
            "hook_attributes": {"url": format!("{public_url}/api/github/webhook"), "active": true},
            "redirect_url": format!("{public_url}/api/github/callback"),
            "setup_url": format!("{public_url}/api/github/setup"),
            "setup_on_update": true,
            "public": false,
            "default_permissions": {
                "contents": "write",
                "pull_requests": "write",
                "issues": "write",
                "checks": "read",
                "actions": "read",
                "metadata": "read"
            },
            "default_events": ["issue_comment", "pull_request_review_comment", "check_run"]
        });
        let action = match org.filter(|o| !o.trim().is_empty()) {
            Some(o) => format!("{}/organizations/{}/settings/apps/new?state={state_token}", self.ep.web, o.trim()),
            None => format!("{}/settings/apps/new?state={state_token}", self.ep.web),
        };
        Ok(json!({"action": action, "manifest": manifest.to_string()}))
    }

    /// Exchanges the manifest code (valid one hour) and returns where to install.
    pub async fn callback(&self, code: &str, state_token: &str) -> Result<String> {
        {
            let mut s = self.state.lock().await;
            let ok = s.pending.as_ref().is_some_and(|(t, at)| crate::web::same(t, state_token) && secs().saturating_sub(*at) < 3600);
            if !ok {
                bail!("this GitHub connect link is not the one aos started, or it is more than an hour old");
            }
            s.pending = None;
            self.save(&s).await?;
        }
        if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            bail!("bad code");
        }
        let resp: Value = self
            .http
            .post(format!("{}/app-manifests/{code}/conversions", self.ep.api))
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let app = AppCreds {
            id: resp["id"].as_u64().context("no app id")?,
            slug: resp["slug"].as_str().context("no slug")?.to_string(),
            client_id: resp["client_id"].as_str().unwrap_or_default().to_string(),
            client_secret: resp["client_secret"].as_str().unwrap_or_default().to_string(),
            webhook_secret: resp["webhook_secret"].as_str().context("no webhook secret")?.to_string(),
            pem: resp["pem"].as_str().context("no private key")?.to_string(),
            html_url: resp["html_url"].as_str().unwrap_or_default().to_string(),
            owner: resp["owner"]["login"].as_str().unwrap_or_default().to_string(),
        };
        let install = format!("{}/apps/{}/installations/new", self.ep.web, app.slug);
        let mut s = self.state.lock().await;
        s.app = Some(app);
        s.installations.clear();
        self.save(&s).await?;
        Ok(install)
    }

    fn jwt(app: &AppCreds) -> Result<String> {
        let now = secs();
        let iss = if app.client_id.is_empty() { app.id.to_string() } else { app.client_id.clone() };
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(app.pem.as_bytes())?;
        Ok(jsonwebtoken::encode(
            &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256),
            &Claims { iat: now - 60, exp: now + 540, iss },
            &key,
        )?)
    }

    async fn app(&self) -> Result<AppCreds> {
        self.state.lock().await.app.clone().ok_or_else(|| anyhow!("GitHub is not connected"))
    }

    async fn app_get(&self, path: &str) -> Result<Value> {
        let jwt = Self::jwt(&self.app().await?)?;
        Ok(self
            .http
            .get(format!("{}{path}", self.ep.api))
            .bearer_auth(jwt)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?)
    }

    /// Records an installation after GitHub sends the browser to the setup URL.
    /// The id is checked against the app, so a made-up id is refused.
    pub async fn setup(&self, installation_id: u64) -> Result<()> {
        let inst = self.app_get(&format!("/app/installations/{installation_id}")).await?;
        let i = Installation {
            id: installation_id,
            account: inst["account"]["login"].as_str().unwrap_or_default().to_string(),
            repository_selection: inst["repository_selection"].as_str().unwrap_or_default().to_string(),
        };
        let mut s = self.state.lock().await;
        s.installations.retain(|x| x.id != i.id);
        s.installations.push(i);
        self.save(&s).await
    }

    pub async fn set_model(&self, provider: Option<String>, model: Option<String>) -> Result<()> {
        let mut s = self.state.lock().await;
        s.provider = provider.filter(|p| !p.is_empty());
        s.model = model.filter(|m| !m.is_empty());
        self.save(&s).await
    }

    pub async fn disconnect(&self) -> Result<()> {
        let mut s = self.state.lock().await;
        *s = State { provider: s.provider.clone(), model: s.model.clone(), ..Default::default() };
        self.save(&s).await
    }

    pub async fn token(&self, installation_id: u64) -> Result<String> {
        let jwt = Self::jwt(&self.app().await?)?;
        let r: Value = self
            .http
            .post(format!("{}/app/installations/{installation_id}/access_tokens", self.ep.api))
            .bearer_auth(jwt)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        r["token"].as_str().map(str::to_string).context("no token in reply")
    }

    async fn api(&self, token: &str, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut rq = self
            .http
            .request(method, format!("{}{path}", self.ep.api))
            .bearer_auth(token)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28");
        if let Some(b) = body {
            rq = rq.json(&b);
        }
        let resp = rq.send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            bail!("GitHub {path}: {status}: {}", crate::providers::clip(&text, 400));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    /// Checks `X-Hub-Signature-256` over the raw body, in constant time.
    pub async fn verify(&self, body: &[u8], signature: Option<&str>) -> bool {
        let Some(secret) = self.state.lock().await.app.as_ref().map(|a| a.webhook_secret.clone()) else { return false };
        let Some(hexsig) = signature.and_then(|s| s.strip_prefix("sha256=")) else { return false };
        let Ok(sig) = hex::decode(hexsig) else { return false };
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
        mac.update(body);
        mac.verify_slice(&sig).is_ok()
    }

    async fn pick_provider(&self, store: &Store) -> Result<(String, String)> {
        let (p, m) = {
            let s = self.state.lock().await;
            (s.provider.clone(), s.model.clone())
        };
        let ps = store.providers.read().await;
        let prov = match p {
            Some(id) => ps.get(&id).cloned().with_context(|| format!("provider {id} not found"))?,
            None => ps.values().next().cloned().context("add a provider in the dashboard first")?,
        };
        let model = m.or(prov.default_model.clone()).context("the provider has no default model")?;
        Ok((prov.id, model))
    }

    async fn repo_lock(&self, repo: &str) -> Arc<Mutex<()>> {
        self.repo_locks.lock().await.entry(repo.to_string()).or_insert_with(|| Arc::new(Mutex::new(()))).clone()
    }

    fn git_url(&self, repo: &str, token: Option<&str>) -> String {
        match (token, self.ep.git.strip_prefix("https://")) {
            (Some(t), Some(host)) => format!("https://x-access-token:{t}@{host}/{repo}.git"),
            _ => format!("{}/{repo}.git", self.ep.git),
        }
    }
}

/// Runs one webhook delivery. Called after the signature check.
pub async fn handle(gh: Arc<GitHub>, eng: Arc<Engine>, event: String, payload: Value) {
    let r = match event.as_str() {
        "issue_comment" | "pull_request_review_comment" => on_comment(&gh, &eng, &event, &payload).await,
        "check_run" => on_check_run(&gh, &eng, &payload).await,
        "installation" => on_installation(&gh, &payload).await,
        _ => Ok(()),
    };
    if let Err(e) = r {
        eprintln!("aos github: {event}: {e:#}");
    }
}

async fn on_installation(gh: &GitHub, p: &Value) -> Result<()> {
    let id = p["installation"]["id"].as_u64().unwrap_or(0);
    let mut s = gh.state.lock().await;
    match p["action"].as_str() {
        Some("deleted") => s.installations.retain(|i| i.id != id),
        Some("created") if !s.installations.iter().any(|i| i.id == id) => s.installations.push(Installation {
            id,
            account: p["installation"]["account"]["login"].as_str().unwrap_or_default().to_string(),
            repository_selection: p["installation"]["repository_selection"].as_str().unwrap_or_default().to_string(),
        }),
        _ => {}
    }
    gh.save(&s).await
}

fn mentions_aos(body: &str) -> bool {
    let lower = body.to_lowercase();
    lower.match_indices("@aos").any(|(i, _)| {
        let after = lower[i + 4..].chars().next();
        !after.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
    })
}

async fn on_comment(gh: &GitHub, eng: &Arc<Engine>, event: &str, p: &Value) -> Result<()> {
    if p["action"] != "created" {
        return Ok(());
    }
    let body = p["comment"]["body"].as_str().unwrap_or_default();
    if !mentions_aos(body) || p["sender"]["type"] == "Bot" || p["comment"]["user"]["type"] == "Bot" {
        return Ok(());
    }
    // Only people who can push may start work.
    let assoc = p["comment"]["author_association"].as_str().unwrap_or_default();
    if !matches!(assoc, "OWNER" | "MEMBER" | "COLLABORATOR") {
        return Ok(());
    }
    let inst = p["installation"]["id"].as_u64().context("delivery has no installation")?;
    let repo = p["repository"]["full_name"].as_str().context("no repository")?.to_string();
    let token = gh.token(inst).await?;
    let comment_id = p["comment"]["id"].as_u64().unwrap_or(0);
    let reaction_path = if event == "issue_comment" {
        format!("/repos/{repo}/issues/comments/{comment_id}/reactions")
    } else {
        format!("/repos/{repo}/pulls/comments/{comment_id}/reactions")
    };
    let _ = gh.api(&token, reqwest::Method::POST, &reaction_path, Some(json!({"content": "eyes"}))).await;

    let (number, title, issue_body, is_pr) = if event == "issue_comment" {
        let i = &p["issue"];
        (i["number"].as_u64().unwrap_or(0), i["title"].as_str().unwrap_or("").to_string(), i["body"].as_str().unwrap_or("").to_string(), i.get("pull_request").is_some())
    } else {
        let pr = &p["pull_request"];
        (pr["number"].as_u64().unwrap_or(0), pr["title"].as_str().unwrap_or("").to_string(), pr["body"].as_str().unwrap_or("").to_string(), true)
    };
    let user = p["comment"]["user"]["login"].as_str().unwrap_or("someone");
    let mut prompt = format!(
        "GitHub {} #{number} in {repo}: {title}\n\n{}\n\nComment from @{user}:\n{body}",
        if is_pr { "pull request" } else { "issue" },
        issue_body.trim()
    );
    if event == "pull_request_review_comment" {
        let path = p["comment"]["path"].as_str().unwrap_or("");
        let line = p["comment"]["line"].as_u64().map(|l| format!(" line {l}")).unwrap_or_default();
        prompt.push_str(&format!("\n\nThe comment is on {path}{line}:\n{}", p["comment"]["diff_hunk"].as_str().unwrap_or("")));
    }

    let (branch, base, existing_pr) = if is_pr {
        let pr = gh.api(&token, reqwest::Method::GET, &format!("/repos/{repo}/pulls/{number}"), None).await?;
        if pr["head"]["repo"]["full_name"].as_str() != Some(repo.as_str()) {
            gh.api(&token, reqwest::Method::POST, &format!("/repos/{repo}/issues/{number}/comments"), Some(json!({"body": "aos can't push to a pull request from a fork."}))).await?;
            return Ok(());
        }
        (pr["head"]["ref"].as_str().unwrap_or_default().to_string(), pr["base"]["ref"].as_str().unwrap_or_default().to_string(), Some(number))
    } else {
        let short = &uuid::Uuid::now_v7().simple().to_string()[20..26];
        (format!("aos/issue-{number}-{short}"), p["repository"]["default_branch"].as_str().unwrap_or("main").to_string(), None)
    };
    prompt.push_str(&format!(
        "\n\nYou are in a clone of {repo} on branch {branch}. When you finish, aos commits your changes, pushes {branch} and {}.",
        if existing_pr.is_some() { "updates this pull request" } else { "opens a pull request" }
    ));

    run_job(gh, eng, Job { repo, inst, branch, base, number, title, prompt, existing_pr, ci_fix: false }).await
}

async fn on_check_run(gh: &GitHub, eng: &Arc<Engine>, p: &Value) -> Result<()> {
    let cr = &p["check_run"];
    if p["action"] != "completed" || !matches!(cr["conclusion"].as_str(), Some("failure" | "timed_out")) {
        return Ok(());
    }
    let repo = p["repository"]["full_name"].as_str().context("no repository")?.to_string();
    let inst = p["installation"]["id"].as_u64().context("delivery has no installation")?;
    for pr in cr["pull_requests"].as_array().into_iter().flatten() {
        let branch = pr["head"]["ref"].as_str().unwrap_or_default().to_string();
        if !branch.starts_with("aos/") {
            continue;
        }
        let number = pr["number"].as_u64().unwrap_or(0);
        let key = format!("{repo}#{number}");
        {
            let mut s = gh.state.lock().await;
            let n = s.ci_fixes.entry(key.clone()).or_default();
            if *n >= MAX_CI_FIXES {
                continue;
            }
            *n += 1;
            let st = s.clone();
            gh.save(&st).await?;
        }
        let token = gh.token(inst).await?;
        let name = cr["name"].as_str().unwrap_or("a check");
        let mut detail = format!(
            "{}\n{}\n{}",
            cr["output"]["title"].as_str().unwrap_or(""),
            cr["output"]["summary"].as_str().unwrap_or(""),
            cr["output"]["text"].as_str().unwrap_or("")
        );
        // GitHub Actions check runs share their id with the job, whose log is the useful part.
        if (cr["app"]["slug"] == "github-actions" || cr["details_url"].as_str().is_some_and(|u| u.contains("/actions/runs/")))
            && let Ok(log) = job_log(gh, &token, &repo, cr["id"].as_u64().unwrap_or(0)).await
        {
            detail.push_str("\n\nLast lines of the job log:\n");
            detail.push_str(&log);
        }
        let prompt = format!(
            "The check \"{name}\" failed on pull request #{number} in {repo} (branch {branch}, commit {}).\n\n{}\n\nFind the cause and fix it. You are in a clone on branch {branch}; aos commits and pushes your fix.",
            cr["head_sha"].as_str().unwrap_or(""),
            detail.trim()
        );
        let base = pr["base"]["ref"].as_str().unwrap_or("main").to_string();
        run_job(gh, eng, Job { repo: repo.clone(), inst, branch, base, number, title: String::new(), prompt, existing_pr: Some(number), ci_fix: true }).await?;
    }
    Ok(())
}

async fn job_log(gh: &GitHub, token: &str, repo: &str, job_id: u64) -> Result<String> {
    let resp = gh
        .http
        .get(format!("{}/repos/{repo}/actions/jobs/{job_id}/logs", gh.ep.api))
        .bearer_auth(token)
        .header("accept", "application/vnd.github+json")
        .header("x-github-api-version", "2022-11-28")
        .send()
        .await?
        .error_for_status()?;
    let text = resp.text().await?;
    let lines: Vec<&str> = text.lines().collect();
    Ok(lines[lines.len().saturating_sub(200)..].join("\n"))
}

struct Job {
    repo: String,
    inst: u64,
    branch: String,
    base: String,
    number: u64,
    title: String,
    prompt: String,
    existing_pr: Option<u64>,
    ci_fix: bool,
}

async fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .await
        .context("could not run git")?;
    if !out.status.success() {
        // Never echo a URL that may hold a token.
        let err = String::from_utf8_lossy(&out.stderr).replace('\r', "");
        let safe: String = err.lines().filter(|l| !l.contains("x-access-token")).collect::<Vec<_>>().join("\n");
        bail!("git {} failed: {}", args.first().unwrap_or(&""), safe.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

async fn run_job(gh: &GitHub, eng: &Arc<Engine>, job: Job) -> Result<()> {
    let lock = gh.repo_lock(&job.repo).await;
    let _guard = lock.lock().await;
    let token = gh.token(job.inst).await?;
    let comment = |body: String| {
        let (token, repo, number) = (token.clone(), job.repo.clone(), job.number);
        async move { gh.api(&token, reqwest::Method::POST, &format!("/repos/{repo}/issues/{number}/comments"), Some(json!({"body": body}))).await }
    };
    let (provider, model) = match gh.pick_provider(&eng.store).await {
        Ok(x) => x,
        Err(e) => {
            comment(format!("aos couldn't start: {e}.")).await?;
            return Ok(());
        }
    };

    let id = uuid::Uuid::now_v7().to_string();
    let dir = eng.store.work_dir(&id).join("repo");
    tokio::fs::create_dir_all(dir.parent().unwrap()).await?;
    let base_dir = dir.parent().unwrap().to_path_buf();
    let url = gh.git_url(&job.repo, Some(&token));
    let existing = job.existing_pr.is_some();
    git(&base_dir, &["clone", "--quiet", "--", &url, "repo"]).await?;
    // Drop the token from the clone's config straight away.
    git(&dir, &["remote", "set-url", "origin", &gh.git_url(&job.repo, None)]).await?;
    if existing {
        git(&dir, &["checkout", "--quiet", &job.branch]).await?;
    } else {
        git(&dir, &["checkout", "--quiet", "-b", &job.branch, &format!("origin/{}", job.base)]).await?;
    }

    let meta = TaskMeta {
        id: id.clone(),
        prompt: job.prompt.clone(),
        repo: dir.display().to_string(),
        provider,
        model,
        system: None,
        max_steps: 200,
        status: TaskStatus::Queued,
        created_ms: now_ms(),
        finished_ms: None,
        workdir: None,
        result: None,
    };
    eng.store.save_task(&meta).await?;
    let h = eng.store.open_handle(&id).await?;
    agent::run_task(eng.clone(), id.clone(), h).await;
    let done = eng.store.tasks.read().await.get(&id).cloned().context("task vanished")?;
    let result = done.result.clone().unwrap_or_default();
    if done.status != TaskStatus::Done {
        comment(format!("aos stopped ({:?}): {}", done.status, crate::providers::clip(&result, 1500))).await?;
        return Ok(());
    }

    let changed = !git(&dir, &["status", "--porcelain"]).await?.is_empty();
    let local_commits = git(&dir, &["rev-list", "--count", &format!("origin/{}..HEAD", if existing { job.branch.as_str() } else { job.base.as_str() })])
        .await
        .unwrap_or_default();
    if !changed && local_commits.trim() == "0" {
        comment(format!("{}\n\n_aos made no code changes._", result.trim())).await?;
        return Ok(());
    }
    let app = gh.app().await?;
    let bot = format!("{}[bot]", app.slug);
    let email = format!("{}+{}[bot]@users.noreply.github.com", app.id, app.slug);
    if changed {
        git(&dir, &["add", "-A"]).await?;
        let msg = if job.ci_fix {
            "aos: fix failing check".to_string()
        } else if existing {
            format!("aos: {}", crate::tools::cap_line(&job.title, 60))
        } else {
            format!("aos: {}\n\nFor #{}", crate::tools::cap_line(&job.title, 60), job.number)
        };
        let out = Command::new("git")
            .args(["commit", "--quiet", "-m", &msg])
            .current_dir(&dir)
            .env("GIT_AUTHOR_NAME", &bot)
            .env("GIT_AUTHOR_EMAIL", &email)
            .env("GIT_COMMITTER_NAME", &bot)
            .env("GIT_COMMITTER_EMAIL", &email)
            .output()
            .await?;
        if !out.status.success() {
            bail!("git commit failed: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
    let token = gh.token(job.inst).await?;
    git(&dir, &["push", "--quiet", &gh.git_url(&job.repo, Some(&token)), &format!("HEAD:refs/heads/{}", job.branch)]).await?;

    if existing {
        let sha = git(&dir, &["rev-parse", "--short", "HEAD"]).await?;
        comment(format!("{}\n\n_Pushed {sha} to `{}`._", result.trim(), job.branch)).await?;
    } else {
        let pr = gh
            .api(
                &token,
                reqwest::Method::POST,
                &format!("/repos/{}/pulls", job.repo),
                Some(json!({
                    "title": job.title,
                    "head": job.branch,
                    "base": job.base,
                    "body": format!("{}\n\nFor #{}. Opened by aos.", result.trim(), job.number),
                })),
            )
            .await?;
        let url = pr["html_url"].as_str().unwrap_or_default();
        comment(format!("Opened {url}\n\n{}", crate::providers::clip(result.trim(), 1500))).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mention() {
        assert!(mentions_aos("@aos please fix"));
        assert!(mentions_aos("hey @AOS."));
        assert!(!mentions_aos("@aosbot hi"));
        assert!(!mentions_aos("chaos"));
    }
}
