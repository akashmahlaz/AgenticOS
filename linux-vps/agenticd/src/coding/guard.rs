//! Loop guard: notices when the agent keeps hitting the same failure.
//!
//! A rolling window of the last 16 tool outcomes. Each failure is reduced to
//! a signature (tool, target, and the error text with numbers, paths' line
//! numbers and hex ids removed). When the same signature fails a second time
//! the tool result says so plainly, so the model changes approach instead of
//! spending more turns on a dead end. From the swift-coding-agent's
//! thrashing guard. The note is part of the visible tool output, never a
//! hidden instruction.

use std::collections::VecDeque;
use std::sync::Mutex;

use super::files::fnv1a;

#[derive(Default)]
pub struct LoopGuard {
    window: Mutex<VecDeque<(u64, bool)>>,
}

fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(4000));
    let mut last_digit = false;
    for c in text.chars().take(4000) {
        if c.is_ascii_digit() {
            if !last_digit {
                out.push('#');
            }
            last_digit = true;
        } else {
            last_digit = false;
            out.push(c.to_ascii_lowercase());
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl LoopGuard {
    fn sig(tool: &str, target: &str, error: &str) -> u64 {
        let tail: String = {
            // The last lines carry the error; the start is often a progress log.
            let lines: Vec<&str> = error.lines().collect();
            let from = lines.len().saturating_sub(30);
            lines[from..].join("\n")
        };
        fnv1a(format!("{tool}\u{0}{}\u{0}{}", normalize(target), normalize(&tail)).as_bytes())
    }

    /// Records a failure and returns a note when it repeats an earlier one.
    pub fn failure(&self, tool: &str, target: &str, error: &str) -> Option<String> {
        let s = Self::sig(tool, target, error);
        let mut w = self.window.lock().unwrap();
        let repeats = w.iter().filter(|(x, failed)| *x == s && *failed).count();
        w.push_back((s, true));
        if w.len() > 16 {
            w.pop_front();
        }
        (repeats >= 1).then(|| {
            format!(
                "\n[loop guard] This is attempt {} with the same failure. The last approach did not change the result; a different approach is likely needed.",
                repeats + 1
            )
        })
    }

    pub fn success(&self, tool: &str, target: &str) {
        let s = Self::sig(tool, target, "");
        let mut w = self.window.lock().unwrap();
        w.push_back((s, false));
        if w.len() > 16 {
            w.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_identical_failure_warns() {
        let g = LoopGuard::default();
        assert!(g.failure("bash", "cargo test", "error at line 12").is_none());
        assert!(g.failure("bash", "cargo test", "error at line 14").is_some());
        assert!(g.failure("bash", "cargo build", "other").is_none());
    }
}
