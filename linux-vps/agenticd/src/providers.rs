//! Provider-agnostic model layer.
//!
//! Two wire formats cover nearly every model host:
//! - `openai`: the Chat Completions format (`POST {base_url}/chat/completions`),
//!   spoken by OpenAI and by most other hosts and local servers that offer an
//!   OpenAI-compatible endpoint.
//! - `anthropic`: the Messages format (`POST {base_url}/messages`).
//!
//! A provider is only data (kind, base URL, key, headers, extra body fields), so
//! a new or custom provider never needs a code change.

use crate::coding::context::{self, ViewStats};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

pub const ANTHROPIC_VERSION: &str = "2026-10-21";
const ANTHROPIC_DEFAULT_MAX_TOKENS: u64 = 16_000;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Openai,
    Anthropic,
}

/// A configured provider, as stored on disk (keys included).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub kind: Kind,
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    /// Extra HTTP headers. They are sent last, so they can override defaults.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Extra JSON fields merged into every request body (for example
    /// `{"max_completion_tokens": 32000}` or `{"output_config": {"effort": "high"}}`).
    #[serde(default)]
    pub extra_body: Option<Value>,
    /// Optional system prompt. Empty by default: AgenticOS adds no hidden prompt.
    #[serde(default)]
    pub system: Option<String>,
    /// The model's context window in tokens. The context manager keeps each
    /// request under 80% of it. Default: 200,000 for Anthropic, 128,000 otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    /// Ask the provider to cache the conversation prefix (Anthropic's
    /// top-level `cache_control`). Default: on for api.anthropic.com, off for
    /// other Anthropic-format hosts. OpenAI-format hosts cache by themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache: Option<bool>,
}

impl Provider {
    pub fn window(&self) -> usize {
        self.context_window.map(|w| w as usize).unwrap_or(match self.kind {
            Kind::Anthropic => 200_000,
            Kind::Openai => 128_000,
        })
    }

    pub fn cache_on(&self) -> bool {
        self.prompt_cache.unwrap_or_else(|| self.kind == Kind::Anthropic && self.base_url.contains("api.anthropic.com"))
    }
}

/// What the API shows about a provider. Never contains the key or header values.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderView {
    pub id: String,
    pub kind: Kind,
    pub base_url: String,
    pub has_key: bool,
    pub default_model: Option<String>,
    pub header_names: Vec<String>,
    pub extra_body: Option<Value>,
    pub system: Option<String>,
    pub context_window: usize,
    pub prompt_cache: bool,
}

impl Provider {
    pub fn view(&self) -> ProviderView {
        ProviderView {
            id: self.id.clone(),
            kind: self.kind,
            base_url: self.base_url.clone(),
            has_key: self.api_key.as_deref().is_some_and(|k| !k.is_empty()),
            default_model: self.default_model.clone(),
            header_names: self.headers.keys().cloned().collect(),
            extra_body: self.extra_body.clone(),
            system: self.system.clone(),
            context_window: self.window(),
            prompt_cache: self.cache_on(),
        }
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A tool the model may call.
#[derive(Clone, Debug)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// Set when the model sent arguments that are not valid JSON.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ToolResult {
    pub id: String,
    pub output: String,
    pub is_error: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Turn {
    /// Reasoning text the provider chose to return (may be empty). Shown, never edited.
    pub thinking: String,
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub stop: String,
    /// Token usage exactly as the provider reported it.
    pub usage: Value,
    /// The request body as sent, with `messages` cut to the ones new since the
    /// last request (the full history is the concatenation of every step's).
    pub request: Value,
    /// The provider's reply, unchanged.
    pub response: Value,
    /// What the context manager did to this request.
    pub context: ViewStats,
}

/// One model conversation, kept in the provider's own wire format and only
/// ever appended to.
pub struct Conversation {
    provider: Provider,
    model: String,
    system: Option<String>,
    messages: Vec<Value>,
    sent_upto: usize,
}

impl Conversation {
    pub fn new(provider: Provider, model: String, system: Option<String>, prompt: &str) -> Self {
        let system = system
            .or_else(|| provider.system.clone())
            .filter(|s| !s.trim().is_empty());
        let mut messages = Vec::new();
        if provider.kind == Kind::Openai
            && let Some(s) = &system
        {
            messages.push(json!({"role": "system", "content": s}));
        }
        messages.push(json!({"role": "user", "content": prompt}));
        Self { provider, model, system, messages, sent_upto: 0 }
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn message_count(&self) -> usize {
        self.messages.len()
    }

    /// Send the conversation, append the model's reply, and return what it said.
    pub async fn step(&mut self, http: &reqwest::Client, tools: &[ToolSpec]) -> Result<Turn> {
        match self.provider.kind {
            Kind::Openai => self.step_openai(http, tools).await,
            Kind::Anthropic => self.step_anthropic(http, tools).await,
        }
    }

    pub fn push_results(&mut self, results: Vec<ToolResult>) {
        match self.provider.kind {
            Kind::Openai => {
                for r in results {
                    // Chat Completions has no error flag on tool messages.
                    let content = if r.is_error { format!("ERROR: {}", r.output) } else { r.output };
                    self.messages.push(json!({
                        "role": "tool",
                        "tool_call_id": r.id,
                        "content": content,
                    }));
                }
            }
            Kind::Anthropic => {
                // All results go back in one user message.
                let blocks: Vec<Value> = results
                    .into_iter()
                    .map(|r| {
                        json!({
                            "type": "tool_result",
                            "tool_use_id": r.id,
                            "content": r.output,
                            "is_error": r.is_error,
                        })
                    })
                    .collect();
                self.messages.push(json!({"role": "user", "content": blocks}));
            }
        }
    }

    async fn step_openai(&mut self, http: &reqwest::Client, tools: &[ToolSpec]) -> Result<Turn> {
        let mut body = Map::new();
        body.insert("model".into(), json!(self.model));
        let (sent, stats) = context::view(Kind::Openai, &self.messages, self.provider.window());
        body.insert("messages".into(), Value::Array(sent));
        if !tools.is_empty() {
            let t: Vec<Value> = tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.schema,
                        }
                    })
                })
                .collect();
            body.insert("tools".into(), Value::Array(t));
        }
        merge_extra(&mut body, &self.provider.extra_body);

        let url = format!("{}/chat/completions", self.provider.base_url.trim_end_matches('/'));
        let mut headers = Vec::new();
        if let Some(k) = self.provider.api_key.as_deref().filter(|k| !k.is_empty()) {
            headers.push(("authorization".to_string(), format!("Bearer {k}")));
        }
        let request = self.request_view(&body, &stats);
        let resp = self.post(http, &url, headers, Value::Object(body)).await?;
        let usage = resp.get("usage").cloned().unwrap_or(Value::Null);

        let choice = resp
            .pointer("/choices/0")
            .ok_or_else(|| anyhow!("response has no choices: {}", clip(&resp.to_string(), 800)))?;
        let message = choice
            .get("message")
            .cloned()
            .ok_or_else(|| anyhow!("choice has no message"))?;
        let stop = choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let text = message.get("content").and_then(Value::as_str).unwrap_or("").to_string();
        // DeepSeek, vLLM and others return `reasoning_content`; some hosts use `reasoning`.
        let thinking = ["reasoning_content", "reasoning"]
            .iter()
            .find_map(|k| message.get(*k).and_then(Value::as_str))
            .unwrap_or("")
            .to_string();

        let mut calls = Vec::new();
        if let Some(tc) = message.get("tool_calls").and_then(Value::as_array) {
            for c in tc {
                let id = c.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let name = c.pointer("/function/name").and_then(Value::as_str).unwrap_or("").to_string();
                let raw = c.pointer("/function/arguments").and_then(Value::as_str).unwrap_or("{}");
                let (input, input_error) = match serde_json::from_str::<Value>(raw) {
                    Ok(v) => (v, None),
                    Err(e) => (Value::String(raw.to_string()), Some(e.to_string())),
                };
                calls.push(ToolCall { id, name, input, input_error });
            }
        }
        // Append the assistant message exactly as returned (reasoning included,
        // which hosts such as DeepSeek require back on tool-call turns).
        self.messages.push(message);
        self.sent_upto = self.messages.len();
        Ok(Turn { thinking, text, calls, stop, usage, request, response: resp, context: stats })
    }

    async fn step_anthropic(&mut self, http: &reqwest::Client, tools: &[ToolSpec]) -> Result<Turn> {
        let mut body = Map::new();
        body.insert("model".into(), json!(self.model));
        body.insert("max_tokens".into(), json!(ANTHROPIC_DEFAULT_MAX_TOKENS));
        if let Some(s) = &self.system {
            body.insert("system".into(), json!(s));
        }
        let (sent, stats) = context::view(Kind::Anthropic, &self.messages, self.provider.window());
        body.insert("messages".into(), Value::Array(sent));
        if self.provider.cache_on() {
            // Automatic prompt caching: the breakpoint moves forward with the conversation.
            body.insert("cache_control".into(), json!({"type": "ephemeral"}));
        }
        if !tools.is_empty() {
            let t: Vec<Value> = tools
                .iter()
                .map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.schema}))
                .collect();
            body.insert("tools".into(), Value::Array(t));
        }
        merge_extra(&mut body, &self.provider.extra_body);

        let url = format!("{}/messages", self.provider.base_url.trim_end_matches('/'));
        let mut headers = vec![("anthropic-version".to_string(), ANTHROPIC_VERSION.to_string())];
        if let Some(k) = self.provider.api_key.as_deref().filter(|k| !k.is_empty()) {
            headers.push(("x-api-key".to_string(), k.to_string()));
        }
        let request = self.request_view(&body, &stats);
        let resp = self.post(http, &url, headers, Value::Object(body)).await?;
        let usage = resp.get("usage").cloned().unwrap_or(Value::Null);

        let content = resp
            .get("content")
            .cloned()
            .ok_or_else(|| anyhow!("response has no content: {}", clip(&resp.to_string(), 800)))?;
        let stop = resp.get("stop_reason").and_then(Value::as_str).unwrap_or("").to_string();

        let mut text = String::new();
        let mut thinking = String::new();
        let mut calls = Vec::new();
        for block in content.as_array().into_iter().flatten() {
            match block.get("type").and_then(Value::as_str) {
                Some("thinking") => {
                    let t = block.get("thinking").and_then(Value::as_str).unwrap_or("");
                    if !t.is_empty() {
                        if !thinking.is_empty() {
                            thinking.push('\n');
                        }
                        thinking.push_str(t);
                    }
                }
                Some("text") => {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(block.get("text").and_then(Value::as_str).unwrap_or(""));
                }
                Some("tool_use") => calls.push(ToolCall {
                    id: block.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                    name: block.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    input: block.get("input").cloned().unwrap_or(json!({})),
                    input_error: None,
                }),
                _ => {}
            }
        }
        // Run tools only when the model stopped to use them.
        if stop != "tool_use" {
            calls.clear();
        }
        // Append the content blocks unchanged (thinking blocks included).
        self.messages.push(json!({"role": "assistant", "content": content}));
        self.sent_upto = self.messages.len();
        Ok(Turn { thinking, text, calls, stop, usage, request, response: resp, context: stats })
    }

    /// The request body to record: same fields, only the messages not shown before.
    /// When the context manager rewrote older messages, the record also keeps
    /// the first message exactly as sent (it carries any checkpoint) and the
    /// counts, so nothing the model was sent is hidden.
    fn request_view(&mut self, body: &Map<String, Value>, stats: &ViewStats) -> Value {
        let mut v = body.clone();
        let sent_first = body.get("messages").and_then(|m| {
            m.as_array()?.iter().find(|x| x["role"] == "user").cloned()
        });
        let new: Vec<Value> = self.messages[self.sent_upto..].to_vec();
        v.insert("messages".into(), Value::Array(new));
        v.insert("_earlier_messages".into(), json!(self.sent_upto));
        if stats.masked + stats.superseded + stats.compacted_messages > 0 {
            v.insert("_context".into(), json!(stats));
            if stats.compacted_messages > 0
                && let Some(f) = sent_first
            {
                v.insert("_first_message_as_sent".into(), f);
            }
        }
        self.sent_upto = self.messages.len();
        Value::Object(v)
    }

    async fn post(
        &self,
        http: &reqwest::Client,
        url: &str,
        auth_headers: Vec<(String, String)>,
        body: Value,
    ) -> Result<Value> {
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let mut req = http.post(url).json(&body);
            for (k, v) in &auth_headers {
                req = req.header(k.as_str(), v.as_str());
            }
            for (k, v) in &self.provider.headers {
                req = req.header(k.as_str(), v.as_str());
            }
            let resp = req.send().await.with_context(|| format!("request to {url} failed"))?;
            let status = resp.status();
            if status.is_success() {
                return resp.json::<Value>().await.context("response was not JSON");
            }
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            let text = resp.text().await.unwrap_or_default();
            let retryable = status.as_u16() == 429 || status.is_server_error();
            if retryable && attempt < 4 {
                let wait = retry_after.unwrap_or(2u64.pow(attempt)).min(60);
                tokio::time::sleep(Duration::from_secs(wait)).await;
                continue;
            }
            bail!("{} returned {}: {}", url, status, clip(&text, 2000));
        }
    }
}

fn merge_extra(body: &mut Map<String, Value>, extra: &Option<Value>) {
    if let Some(Value::Object(m)) = extra {
        for (k, v) in m {
            body.insert(k.clone(), v.clone());
        }
    }
}

pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    format!("{head}…")
}
