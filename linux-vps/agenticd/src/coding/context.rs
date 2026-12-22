//! Context that is never lost.
//!
//! The engine keeps every event on disk, and the dashboard always shows all
//! of it. This module only decides what the model is sent on each step, as a
//! view over the full conversation (the conversation itself is never cut):
//!
//! Tier 1, observation masking (SWE-agent / JetBrains research, as done in
//! the swift-coding-agent): the newest 10 tool results stay word for word.
//! Older ones are masked in batches of 8, so the sent prefix stays the same
//! for 8 steps in a row and the provider's prompt cache keeps hitting. A
//! masked `read_file` that a later read of the same file supersedes becomes a
//! one-line pointer; any other masked result over 1,200 characters keeps its
//! first 500 and last 350.
//!
//! Tier 2, checkpoint: when the view still passes 80% of the model's context
//! window, the middle of the conversation is replaced by a checkpoint built
//! without an extra model call: the requests, the decisions the model wrote,
//! the files it changed and read, the commands it ran and the latest errors.
//! The first message (the task) and the newest messages stay word for word,
//! and the cut always falls on an assistant turn, so a tool call is never
//! separated from its result. The checkpoint is part of the visible request
//! and tells the model that `search_history` brings back any detail.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Value, json};

use crate::providers::Kind;

pub const KEEP_VERBATIM: usize = 10;
pub const MASK_QUANTUM: usize = 8;
pub const TAIL_MESSAGES: usize = 14;

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct ViewStats {
    pub est_tokens: usize,
    pub window_tokens: usize,
    pub masked: usize,
    pub superseded: usize,
    pub compacted_messages: usize,
}

struct ResultRef {
    msg: usize,
    /// Block index inside an Anthropic user message.
    block: Option<usize>,
    tool: String,
    path: Option<String>,
}

fn call_index(kind: Kind, messages: &[Value]) -> HashMap<String, (String, Value)> {
    let mut m = HashMap::new();
    for msg in messages {
        if msg["role"] != "assistant" {
            continue;
        }
        match kind {
            Kind::Openai => {
                for c in msg["tool_calls"].as_array().into_iter().flatten() {
                    let id = c["id"].as_str().unwrap_or_default().to_string();
                    let name = c["function"]["name"].as_str().unwrap_or_default().to_string();
                    let args = c["function"]["arguments"]
                        .as_str()
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or(Value::Null);
                    m.insert(id, (name, args));
                }
            }
            Kind::Anthropic => {
                for b in msg["content"].as_array().into_iter().flatten() {
                    if b["type"] == "tool_use" {
                        m.insert(
                            b["id"].as_str().unwrap_or_default().to_string(),
                            (b["name"].as_str().unwrap_or_default().to_string(), b["input"].clone()),
                        );
                    }
                }
            }
        }
    }
    m
}

fn results(kind: Kind, messages: &[Value], calls: &HashMap<String, (String, Value)>) -> Vec<ResultRef> {
    let mut out = Vec::new();
    for (i, msg) in messages.iter().enumerate() {
        match kind {
            Kind::Openai if msg["role"] == "tool" => {
                let id = msg["tool_call_id"].as_str().unwrap_or_default();
                let (tool, args) = calls.get(id).cloned().unwrap_or_default();
                out.push(ResultRef { msg: i, block: None, tool, path: args["path"].as_str().map(str::to_string) });
            }
            Kind::Anthropic if msg["role"] == "user" => {
                for (j, b) in msg["content"].as_array().into_iter().flatten().enumerate() {
                    if b["type"] == "tool_result" {
                        let id = b["tool_use_id"].as_str().unwrap_or_default();
                        let (tool, args) = calls.get(id).cloned().unwrap_or_default();
                        out.push(ResultRef { msg: i, block: Some(j), tool, path: args["path"].as_str().map(str::to_string) });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn result_text(messages: &[Value], r: &ResultRef) -> String {
    let v = match r.block {
        None => &messages[r.msg]["content"],
        Some(j) => &messages[r.msg]["content"][j]["content"],
    };
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn set_result_text(messages: &mut [Value], r: &ResultRef, text: String) {
    match r.block {
        None => messages[r.msg]["content"] = Value::String(text),
        Some(j) => messages[r.msg]["content"][j]["content"] = Value::String(text),
    }
}

fn head_tail(s: &str, head: usize, tail: usize) -> (String, String, usize) {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let h: String = chars[..head.min(n)].iter().collect();
    let t: String = chars[n.saturating_sub(tail)..].iter().collect();
    (h, t, n.saturating_sub(head + tail))
}

pub fn estimate_tokens(messages: &[Value]) -> usize {
    // About 3.5 characters per token for code-heavy text.
    let chars: usize = messages.iter().map(|m| m.to_string().len()).sum();
    chars * 2 / 7
}

/// Builds what the model is sent this step.
pub fn view(kind: Kind, messages: &[Value], window_tokens: usize) -> (Vec<Value>, ViewStats) {
    let mut out = messages.to_vec();
    let mut stats = ViewStats { window_tokens, ..Default::default() };
    let calls = call_index(kind, messages);
    let refs = results(kind, messages, &calls);

    // Tier 1.
    let maskable = refs.len().saturating_sub(KEEP_VERBATIM) / MASK_QUANTUM * MASK_QUANTUM;
    let mut last_read: HashMap<&str, usize> = HashMap::new();
    for (k, r) in refs.iter().enumerate() {
        if r.tool == "read_file"
            && let Some(p) = r.path.as_deref()
        {
            last_read.insert(p, k);
        }
    }
    for (k, r) in refs.iter().enumerate().take(maskable) {
        let text = result_text(messages, r);
        if r.tool == "read_file"
            && let Some(p) = r.path.as_deref()
            && last_read.get(p).is_some_and(|&latest| latest > k)
        {
            set_result_text(&mut out, r, format!("[earlier read of {p}; a newer read of this file comes later]"));
            stats.superseded += 1;
        } else if text.chars().count() > 1200 {
            let (h, t, cut) = head_tail(&text, 500, 350);
            set_result_text(&mut out, r, format!("{h}\n…[{cut} characters of this older {} output masked; search_history brings them back]…\n{t}", r.tool));
            stats.masked += 1;
        }
    }

    // Tier 2.
    stats.est_tokens = estimate_tokens(&out);
    let ceiling = window_tokens * 8 / 10;
    if stats.est_tokens > ceiling && out.len() > TAIL_MESSAGES + 6 {
        let first_user = out.iter().position(|m| m["role"] == "user").unwrap_or(0);
        let raw = out.len().saturating_sub(TAIL_MESSAGES);
        let mut cut = (raw / 4 * 4).max(first_user + 2);
        while cut > first_user + 1 && out[cut]["role"] != "assistant" {
            cut -= 1;
        }
        if cut > first_user + 1 && out[cut]["role"] == "assistant" {
            let middle: Vec<Value> = messages[first_user + 1..cut].to_vec();
            let note = checkpoint(kind, &middle, &calls);
            stats.compacted_messages = middle.len();
            let mut first = out[first_user].clone();
            match &mut first["content"] {
                Value::String(s) => {
                    s.push_str("\n\n");
                    s.push_str(&note);
                }
                Value::Array(a) => a.push(json!({"type": "text", "text": note})),
                _ => first["content"] = Value::String(note),
            }
            let mut v = out[..first_user].to_vec();
            v.push(first);
            v.extend_from_slice(&out[cut..]);
            out = v;
            stats.est_tokens = estimate_tokens(&out);
        }
    }
    (out, stats)
}

fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

fn push_unique(v: &mut Vec<String>, s: String) {
    if !s.is_empty() && !v.contains(&s) {
        v.push(s);
    }
}

fn checkpoint(kind: Kind, middle: &[Value], calls: &HashMap<String, (String, Value)>) -> String {
    let mut requests = Vec::new();
    let mut decisions = Vec::new();
    let mut changed = Vec::new();
    let mut read = Vec::new();
    let mut commands = Vec::new();
    let mut errors = Vec::new();
    let mut tool_uses: Vec<(String, Value)> = Vec::new();
    for m in middle {
        let role = m["role"].as_str().unwrap_or_default();
        let texts: Vec<String> = match &m["content"] {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str().map(str::to_string)).collect(),
            _ => vec![],
        };
        match role {
            "user" => {
                for t in texts {
                    push_unique(&mut requests, clip(&t, 200));
                }
                if kind == Kind::Anthropic {
                    for b in m["content"].as_array().into_iter().flatten() {
                        if b["type"] == "tool_result" && b["is_error"] == true {
                            let t = b["content"].as_str().unwrap_or_default();
                            push_unique(&mut errors, clip(t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(t), 160));
                        }
                    }
                }
            }
            "assistant" => {
                for t in texts {
                    let first = t.split(['.', '\n']).find(|x| !x.trim().is_empty()).unwrap_or("").to_string();
                    push_unique(&mut decisions, clip(&first, 160));
                }
                match kind {
                    Kind::Openai => {
                        for c in m["tool_calls"].as_array().into_iter().flatten() {
                            let id = c["id"].as_str().unwrap_or_default();
                            if let Some(x) = calls.get(id) {
                                tool_uses.push(x.clone());
                            }
                        }
                    }
                    Kind::Anthropic => {
                        for b in m["content"].as_array().into_iter().flatten() {
                            if b["type"] == "tool_use" {
                                tool_uses.push((b["name"].as_str().unwrap_or_default().to_string(), b["input"].clone()));
                            }
                        }
                    }
                }
            }
            "tool" => {
                let t = m["content"].as_str().unwrap_or_default();
                if t.starts_with("ERROR:") || t.starts_with("exit code: ") && !t.starts_with("exit code: 0") {
                    push_unique(&mut errors, clip(t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(t), 160));
                }
            }
            _ => {}
        }
    }
    for (name, input) in tool_uses {
        match name.as_str() {
            "bash" => push_unique(&mut commands, clip(input["command"].as_str().unwrap_or_default(), 120)),
            "read_file" => push_unique(&mut read, input["path"].as_str().unwrap_or_default().to_string()),
            "write_file" => push_unique(&mut changed, input["path"].as_str().unwrap_or_default().to_string()),
            "apply_patch" => {
                for l in input["patch"].as_str().unwrap_or_default().lines() {
                    for marker in ["*** Update File: ", "*** Add File: ", "*** Delete File: ", "*** Move to: "] {
                        if let Some(p) = l.trim().strip_prefix(marker) {
                            push_unique(&mut changed, p.trim().to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let keep_last = |v: Vec<String>, n: usize| -> Vec<String> {
        let from = v.len().saturating_sub(n);
        v[from..].to_vec()
    };
    let mut s = format!(
        "[aos context checkpoint: {} earlier messages are summarized here to fit the context window. Nothing was deleted: search_history returns any earlier output, command or file content word for word.]",
        middle.len()
    );
    let mut section = |title: &str, items: Vec<String>| {
        if !items.is_empty() {
            s.push_str(&format!("\n{title}:"));
            for i in items {
                s.push_str(&format!("\n- {i}"));
            }
        }
    };
    section("Later requests", keep_last(requests, 8));
    section("Decisions and findings", keep_last(decisions, 16));
    section("Files changed", keep_last(changed, 40));
    section("Files read", keep_last(read, 30));
    section("Commands run", keep_last(commands, 16));
    section("Latest errors", keep_last(errors, 6));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn openai_convo(n: usize, big: usize) -> Vec<Value> {
        let mut m = vec![json!({"role": "user", "content": "fix the bug"})];
        for i in 0..n {
            let path = if i % 2 == 0 { "src/a.rs" } else { "src/b.rs" };
            m.push(json!({"role": "assistant", "content": format!("Step {i}. Reading."), "tool_calls": [{
                "id": format!("c{i}"), "type": "function",
                "function": {"name": "read_file", "arguments": json!({"path": path}).to_string()}}]}));
            m.push(json!({"role": "tool", "tool_call_id": format!("c{i}"), "content": "x".repeat(big)}));
        }
        m
    }

    #[test]
    fn tier1_masks_in_batches_and_keeps_recent() {
        let m = openai_convo(19, 2000);
        let (v, s) = view(Kind::Openai, &m, 1_000_000);
        // 19 results, 10 kept, 9 maskable -> quantized to 8.
        assert_eq!(s.superseded + s.masked, 8);
        assert_eq!(v.len(), m.len());
        assert_eq!(v.last().unwrap()["content"].as_str().unwrap().len(), 2000);
        assert!(v[2]["content"].as_str().unwrap().starts_with("[earlier read of src/a.rs"));
    }

    #[test]
    fn tier2_checkpoint_keeps_first_and_tail() {
        let m = openai_convo(40, 4000);
        let (v, s) = view(Kind::Openai, &m, 20_000);
        assert!(s.compacted_messages > 0, "{s:?}");
        let first = v[0]["content"].as_str().unwrap();
        assert!(first.starts_with("fix the bug"));
        assert!(first.contains("aos context checkpoint"));
        assert!(first.contains("src/a.rs"));
        assert_eq!(v[1]["role"], "assistant");
        // Every tool message still follows its assistant call.
        for (i, msg) in v.iter().enumerate() {
            if msg["role"] == "tool" {
                assert!(v[i - 1]["role"] == "assistant" || v[i - 1]["role"] == "tool");
            }
        }
    }

    #[test]
    fn anthropic_blocks_mask() {
        let mut m = vec![json!({"role": "user", "content": "go"})];
        for i in 0..20 {
            m.push(json!({"role": "assistant", "content": [{"type": "tool_use", "id": format!("t{i}"), "name": "bash", "input": {"command": "ls"}}]}));
            m.push(json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("t{i}"), "content": "y".repeat(3000), "is_error": false}]}));
        }
        let (v, s) = view(Kind::Anthropic, &m, 1_000_000);
        assert_eq!(s.masked, 8);
        assert!(v[2]["content"][0]["content"].as_str().unwrap().contains("masked"));
    }
}
