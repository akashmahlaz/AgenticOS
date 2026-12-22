//! HTTP API and the built-in web panel.

use crate::agent;
use crate::events::{Event, now_ms};
use crate::providers::{Kind, Provider, ProviderView, valid_id};
use crate::store::{Store, TaskMeta, TaskStatus};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event as SseEvent, KeepAlive, Sse},
    },
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use include_dir::{Dir, include_dir};
use tokio_stream::{Stream, StreamExt, wrappers::BroadcastStream};

static DASHBOARD: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web/dist");
const COOKIE: &str = "agenticd_token";

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Store>,
    pub eng: Arc<agent::Engine>,
    /// Why the kernel process trace is off, when it is.
    pub trace_note: Option<String>,
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/providers", get(list_providers))
        .route("/api/providers/{id}", put(put_provider).delete(delete_provider))
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", get(get_task))
        .route("/api/tasks/{id}/events", get(task_events))
        .route("/api/tasks/{id}/stream", get(task_stream))
        .route("/api/tasks/{id}/cancel", post(cancel_task))
        .route("/api/system", get(system))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));

    Router::new()
        .route("/", get(|| async { asset("index.html") }))
        .route("/assets/{*path}", get(|Path(p): Path<String>| async move { asset(&format!("assets/{p}")) }))
        .route("/api/health", get(|| async { Json(json!({"ok": true, "version": crate::VERSION})) }))
        .route("/api/login", post(login))
        .merge(api)
        .with_state(state)
}

type ApiError = (StatusCode, Json<Value>);

fn bad(code: StatusCode, msg: impl Into<String>) -> ApiError {
    (code, Json(json!({"error": msg.into()})))
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn token_from(headers: &HeaderMap) -> Option<String> {
    if let Some(v) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        && let Some(t) = v.strip_prefix("Bearer ")
    {
        return Some(t.trim().to_string());
    }
    let cookies = headers.get(header::COOKIE).and_then(|v| v.to_str().ok())?;
    cookies
        .split(';')
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
}

async fn auth(State(st): State<AppState>, request: Request, next: Next) -> Response {
    match token_from(request.headers()) {
        Some(t) if same(&t, &st.store.token) => next.run(request).await,
        _ => bad(StatusCode::UNAUTHORIZED, "missing or wrong token").into_response(),
    }
}

#[derive(Deserialize)]
struct LoginBody {
    token: String,
}

async fn login(State(st): State<AppState>, Json(b): Json<LoginBody>) -> Response {
    if !same(b.token.trim(), &st.store.token) {
        return bad(StatusCode::UNAUTHORIZED, "wrong token").into_response();
    }
    let cookie = format!("{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/", st.store.token);
    ([(header::SET_COOKIE, cookie)], Json(json!({"ok": true}))).into_response()
}

// ---------- providers ----------

async fn list_providers(State(st): State<AppState>) -> Json<Vec<ProviderView>> {
    Json(st.store.providers.read().await.values().map(Provider::view).collect())
}

#[derive(Deserialize)]
struct ProviderInput {
    kind: Kind,
    base_url: String,
    /// Leave out (or send "") to keep the stored key.
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    clear_key: bool,
    #[serde(default)]
    default_model: Option<String>,
    /// Replaces all extra headers when given.
    #[serde(default)]
    headers: Option<BTreeMap<String, String>>,
    #[serde(default)]
    extra_body: Option<Value>,
    #[serde(default)]
    system: Option<String>,
}

async fn put_provider(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<ProviderInput>,
) -> Result<Json<ProviderView>, ApiError> {
    if !valid_id(&id) {
        return Err(bad(StatusCode::BAD_REQUEST, "id must be 1-40 chars of a-z, 0-9, - or _"));
    }
    if !(input.base_url.starts_with("http://") || input.base_url.starts_with("https://")) {
        return Err(bad(StatusCode::BAD_REQUEST, "base_url must start with http:// or https://"));
    }
    if let Some(eb) = &input.extra_body
        && !eb.is_object()
        && !eb.is_null()
    {
        return Err(bad(StatusCode::BAD_REQUEST, "extra_body must be a JSON object"));
    }
    let view = {
        let mut map = st.store.providers.write().await;
        let old = map.get(&id).cloned();
        let api_key = if input.clear_key {
            None
        } else {
            match input.api_key.filter(|k| !k.trim().is_empty()) {
                Some(k) => Some(k.trim().to_string()),
                None => old.as_ref().and_then(|o| o.api_key.clone()),
            }
        };
        let p = Provider {
            id: id.clone(),
            kind: input.kind,
            base_url: input.base_url.trim().trim_end_matches('/').to_string(),
            api_key,
            default_model: input.default_model.filter(|m| !m.trim().is_empty()),
            headers: input
                .headers
                .unwrap_or_else(|| old.map(|o| o.headers).unwrap_or_default()),
            extra_body: input.extra_body.filter(|v| !v.is_null()),
            system: input.system.filter(|s| !s.trim().is_empty()),
        };
        let v = p.view();
        map.insert(id, p);
        v
    };
    st.store
        .save_providers()
        .await
        .map_err(|e| bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(view))
}

async fn delete_provider(State(st): State<AppState>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    if st.store.providers.write().await.remove(&id).is_none() {
        return Err(bad(StatusCode::NOT_FOUND, "no such provider"));
    }
    st.store
        .save_providers()
        .await
        .map_err(|e| bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- tasks ----------

#[derive(Deserialize)]
struct TaskInput {
    prompt: String,
    #[serde(default)]
    repo: String,
    provider: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    system: Option<String>,
    #[serde(default)]
    max_steps: Option<u32>,
}

async fn create_task(State(st): State<AppState>, Json(input): Json<TaskInput>) -> Result<Json<TaskMeta>, ApiError> {
    if input.prompt.trim().is_empty() {
        return Err(bad(StatusCode::BAD_REQUEST, "prompt is empty"));
    }
    let provider = st
        .store
        .providers
        .read()
        .await
        .get(&input.provider)
        .cloned()
        .ok_or_else(|| bad(StatusCode::BAD_REQUEST, format!("provider \"{}\" not found", input.provider)))?;
    let model = input
        .model
        .filter(|m| !m.trim().is_empty())
        .or(provider.default_model.clone())
        .ok_or_else(|| bad(StatusCode::BAD_REQUEST, "no model given and the provider has no default model"))?;

    let id = uuid::Uuid::now_v7().to_string();
    let meta = TaskMeta {
        id: id.clone(),
        prompt: input.prompt,
        repo: input.repo,
        provider: provider.id,
        model,
        system: input.system.filter(|s| !s.trim().is_empty()),
        max_steps: input.max_steps.unwrap_or(200).clamp(1, 10_000),
        status: TaskStatus::Queued,
        created_ms: now_ms(),
        finished_ms: None,
        workdir: None,
        result: None,
    };
    st.store
        .save_task(&meta)
        .await
        .map_err(|e| bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let h = st
        .store
        .open_handle(&id)
        .await
        .map_err(|e| bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    tokio::spawn(agent::run_task(st.eng.clone(), id, h));
    Ok(Json(meta))
}

async fn list_tasks(State(st): State<AppState>) -> Json<Vec<TaskMeta>> {
    // v7 ids sort by time, so newest first is a reverse walk.
    Json(st.store.tasks.read().await.values().rev().cloned().collect())
}

async fn get_task(State(st): State<AppState>, Path(id): Path<String>) -> Result<Json<TaskMeta>, ApiError> {
    st.store
        .tasks
        .read()
        .await
        .get(&id)
        .cloned()
        .map(Json)
        .ok_or_else(|| bad(StatusCode::NOT_FOUND, "no such task"))
}

#[derive(Deserialize)]
struct After {
    #[serde(default)]
    after: u64,
}

async fn task_events(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<After>,
) -> Result<Json<Vec<Event>>, ApiError> {
    if !st.store.tasks.read().await.contains_key(&id) {
        return Err(bad(StatusCode::NOT_FOUND, "no such task"));
    }
    Ok(Json(st.store.read_events(&id, q.after).await))
}

/// Live, ordered event stream: the stored history first, then new events.
async fn task_stream(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>, ApiError> {
    if !st.store.tasks.read().await.contains_key(&id) {
        return Err(bad(StatusCode::NOT_FOUND, "no such task"));
    }
    // Subscribe before reading history so nothing falls in between.
    let rx = st.store.events_tx.subscribe();
    let history = st.store.read_events(&id, 0).await;
    let last = history.last().map_or(0, |e| e.seq);
    let live_id = id.clone();
    let live = BroadcastStream::new(rx).filter_map(move |r| match r {
        Ok(ev) if ev.task_id == live_id && ev.seq > last => Some(ev),
        _ => None,
    });
    let stream = tokio_stream::iter(history).chain(live).map(|ev| {
        Ok(SseEvent::default()
            .id(ev.seq.to_string())
            .event(ev.kind.clone())
            .data(serde_json::to_string(&ev).unwrap_or_default()))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}

async fn cancel_task(State(st): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    match st.store.handle(&id).await {
        Some(h) => {
            h.cancel_tx.send_replace(true);
            Ok(Json(json!({"ok": true})))
        }
        None => Err(bad(StatusCode::CONFLICT, "task is not running")),
    }
}

/// Serve a file of the built dashboard (compiled into the binary).
fn asset(path: &str) -> Response {
    let Some(file) = DASHBOARD.get_file(path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let mime = match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "json" => "application/json",
        _ => "application/octet-stream",
    };
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)], file.contents()).into_response()
}

async fn system(State(st): State<AppState>) -> Json<Value> {
    let snap = st.eng.sys.read().await.clone();
    Json(json!({
        "snapshot": snap,
        "proctrace": {"available": st.eng.tracer.available, "note": st.trace_note},
    }))
}
