//! Hash-anchored file reads ("hashline").
//!
//! `read_file` shows every line as `LINE:HHH|text`, where `HHH` is the first
//! three hex digits of the line's FNV-1a hash, and heads the output with a
//! `[path#TAG]` version tag (four hex digits of the whole file's hash). The
//! ledger remembers what the agent last saw of each file, so an edit to a
//! file that changed since (a formatter, git, the user) is refused instead of
//! silently overwriting the newer contents. The idea comes from the
//! swift-coding-agent's hashline store.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn line_tag(line: &str) -> String {
    format!("{:03x}", fnv1a(line.as_bytes()) & 0xfff)
}

pub fn file_tag(contents: &[u8]) -> String {
    format!("{:04x}", fnv1a(contents) & 0xffff)
}

/// What the agent last saw of each file, keyed by absolute path.
#[derive(Default)]
pub struct Ledger {
    seen: Mutex<HashMap<PathBuf, String>>,
}

pub enum Freshness {
    /// Never read in this task.
    Unseen,
    Fresh,
    /// Changed since the agent last saw it.
    Stale { seen: String, now: String },
}

impl Ledger {
    pub fn record(&self, path: &Path, contents: &[u8]) {
        self.seen.lock().unwrap().insert(path.to_path_buf(), file_tag(contents));
    }

    pub fn forget(&self, path: &Path) {
        self.seen.lock().unwrap().remove(path);
    }

    pub fn check(&self, path: &Path) -> Freshness {
        let Some(seen) = self.seen.lock().unwrap().get(path).cloned() else {
            return Freshness::Unseen;
        };
        let now = std::fs::read(path).map(|b| file_tag(&b)).unwrap_or_else(|_| "gone".into());
        if now == seen { Freshness::Fresh } else { Freshness::Stale { seen, now } }
    }
}

pub struct ReadOut {
    pub text: String,
    pub total_lines: usize,
    pub tag: String,
}

/// Reads `[offset, offset+limit)` (1-based lines) with hash-anchored numbering.
pub fn read_numbered(abs: &Path, shown_as: &str, offset: usize, limit: usize) -> std::io::Result<ReadOut> {
    let bytes = std::fs::read(abs)?;
    let tag = file_tag(&bytes);
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Ok(ReadOut {
            text: format!("[{shown_as}#{tag}] binary file, {} bytes; not shown", bytes.len()),
            total_lines: 0,
            tag,
        });
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let start = offset.max(1);
    let end = (start + limit.max(1) - 1).min(total);
    let mut out = String::with_capacity(bytes.len().min(200_000) + 64);
    if total == 0 {
        out.push_str(&format!("[{shown_as}#{tag}] empty file"));
    } else if start > total {
        out.push_str(&format!("[{shown_as}#{tag}] {total} lines; offset {start} is past the end"));
    } else {
        out.push_str(&format!("[{shown_as}#{tag}] lines {start}-{end} of {total}\n"));
        for (i, line) in lines[start - 1..end].iter().enumerate() {
            let n = start + i;
            let shown = if line.len() > 2000 { &line[..floor_char(line, 2000)] } else { line };
            out.push_str(&format!("{n}:{}|{shown}\n", line_tag(line)));
        }
        if end < total {
            out.push_str(&format!("… {} more lines; read again with offset {}\n", total - end, end + 1));
        }
    }
    Ok(ReadOut { text: out, total_lines: total, tag })
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Removes `12:a9f|` prefixes that a model copied from `read_file` output
/// into an edit, so they never end up in the file.
pub fn strip_echoed_prefixes(text: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    // Optional patch marker (+, - or space), then `digits:hhh|`.
    let re = RE.get_or_init(|| regex::Regex::new(r"^([+\- ]?)\d{1,7}:[0-9a-f]{3}\|").expect("static regex"));
    text.split('\n').map(|l| re.replace(l, "$1").into_owned()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_and_stale() {
        let dir = std::env::temp_dir().join(format!("aos-files-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, "alpha\nbeta\ngamma\n").unwrap();
        let r = read_numbered(&f, "a.txt", 2, 1).unwrap();
        assert!(r.text.starts_with(&format!("[a.txt#{}] lines 2-2 of 3", r.tag)));
        assert!(r.text.contains(&format!("2:{}|beta", line_tag("beta"))));
        let l = Ledger::default();
        l.record(&f, &std::fs::read(&f).unwrap());
        assert!(matches!(l.check(&f), Freshness::Fresh));
        std::fs::write(&f, "changed\n").unwrap();
        assert!(matches!(l.check(&f), Freshness::Stale { .. }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn strips_echoed_numbers() {
        assert_eq!(strip_echoed_prefixes("+12:abc|let x = 1;\n 3:0f0|y\nplain"), "+let x = 1;\n y\nplain");
    }
}
