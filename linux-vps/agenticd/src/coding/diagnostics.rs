//! Compiler and test errors, made cheap for the model.
//!
//! After a command fails, its output is scanned for diagnostics from rustc,
//! gcc/clang, Go, TypeScript, ESLint-style and Python tracebacks. Cascades are
//! collapsed (the same file, line and message once; at most three root causes
//! per file), and each one comes back with a ±6-line hash-anchored window of
//! the code, so the model sees the failing lines without another read. From
//! the swift-coding-agent's diagnostic windows.

use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use super::files::line_tag;

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub file: String,
    pub line: usize,
    pub severity: String,
    pub message: String,
}

struct Patterns {
    rust_head: Regex,
    rust_at: Regex,
    colon: Regex,
    tsc: Regex,
    py: Regex,
}

fn pats() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        rust_head: Regex::new(r"^(error|warning)(?:\[[A-Z]\d+\])?: (.+)$").expect("static regex"),
        rust_at: Regex::new(r"^\s*--> ([^:\s][^:]*):(\d+):(\d+)").expect("static regex"),
        // gcc, clang, go, eslint --format unix, swiftc, generic `file:line:col: error: msg`
        colon: Regex::new(r"^([^\s:][^:]*\.[A-Za-z0-9]+):(\d+)(?::\d+)?:\s*(?:(error|warning|fatal error)[:\s]\s*)?(.+)$")
            .expect("static regex"),
        tsc: Regex::new(r"^([^\s(][^(]*\.[A-Za-z]+)\((\d+),\d+\): (error|warning) (?:TS\d+: )?(.+)$").expect("static regex"),
        py: Regex::new(r#"^\s*File "([^"]+)", line (\d+)"#).expect("static regex"),
    })
}

/// Pulls diagnostics out of command output, keeping only files that exist
/// under `root` (so library and toolchain frames are skipped).
pub fn parse(output: &str, root: &Path) -> Vec<Diagnostic> {
    let p = pats();
    let mut out = Vec::new();
    let mut pending: Option<(String, String)> = None;
    let mut py_last: Option<(String, usize)> = None;
    let exists = |f: &str| {
        let path = Path::new(f);
        let abs = if path.is_absolute() { path.to_path_buf() } else { root.join(path) };
        abs.starts_with(root) && abs.is_file()
    };
    for line in output.lines() {
        if let Some(c) = p.rust_head.captures(line) {
            pending = Some((c[1].to_string(), c[2].to_string()));
            continue;
        }
        if let Some(c) = p.rust_at.captures(line) {
            if let Some((sev, msg)) = pending.take()
                && exists(&c[1])
            {
                out.push(Diagnostic { file: c[1].to_string(), line: c[2].parse().unwrap_or(1), severity: sev, message: msg });
            }
            continue;
        }
        if let Some(c) = p.tsc.captures(line) {
            if exists(&c[1]) {
                out.push(Diagnostic { file: c[1].to_string(), line: c[2].parse().unwrap_or(1), severity: c[3].to_string(), message: c[4].to_string() });
            }
            continue;
        }
        if let Some(c) = p.py.captures(line) {
            if exists(&c[1]) {
                py_last = Some((c[1].to_string(), c[2].parse().unwrap_or(1)));
            }
            continue;
        }
        if let Some(c) = p.colon.captures(line)
            && exists(&c[1])
        {
            let sev = c.get(3).map(|m| m.as_str().replace("fatal ", "")).unwrap_or_else(|| "error".into());
            out.push(Diagnostic { file: c[1].to_string(), line: c[2].parse().unwrap_or(1), severity: sev, message: c[4].trim().to_string() });
            continue;
        }
        // The exception line closes a Python traceback: attach it to the deepest in-repo frame.
        if let Some((file, l)) = py_last.as_ref()
            && !line.starts_with(' ')
            && line.contains(':')
            && (line.contains("Error") || line.contains("Exception"))
        {
            out.push(Diagnostic { file: file.clone(), line: *l, severity: "error".into(), message: line.trim().to_string() });
            py_last = None;
        }
    }
    dedupe(out)
}

/// Errors before warnings; one entry per (file, line, message); at most three per file.
pub fn dedupe(mut d: Vec<Diagnostic>) -> Vec<Diagnostic> {
    d.sort_by_key(|x| if x.severity == "error" { 0 } else { 1 });
    let mut seen = HashSet::new();
    let mut per_file: std::collections::HashMap<String, usize> = Default::default();
    d.retain(|x| {
        let key = (x.file.clone(), x.line, x.message.clone());
        if !seen.insert(key) {
            return false;
        }
        let n = per_file.entry(x.file.clone()).or_default();
        *n += 1;
        *n <= 3
    });
    d.truncate(12);
    d
}

/// Renders the diagnostics with code windows for the tool result.
pub fn annotate(diags: &[Diagnostic], root: &Path, radius: usize) -> String {
    if diags.is_empty() {
        return String::new();
    }
    let mut s = format!("\n<diagnostics count=\"{}\">\n", diags.len());
    for d in diags {
        s.push_str(&format!("{}:{}: {}: {}\n", d.file, d.line, d.severity, d.message));
        let abs = if Path::new(&d.file).is_absolute() { Path::new(&d.file).to_path_buf() } else { root.join(&d.file) };
        if let Ok(text) = std::fs::read_to_string(abs) {
            let lines: Vec<&str> = text.lines().collect();
            let lo = d.line.saturating_sub(radius).max(1);
            let hi = (d.line + radius).min(lines.len());
            for n in lo..=hi {
                let l = lines[n - 1];
                let mark = if n == d.line { ">>>" } else { "   " };
                s.push_str(&format!("{mark}{n}:{}|{l}\n", line_tag(l)));
            }
        }
    }
    s.push_str("</diagnostics>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_and_colon_formats_dedupe() {
        let dir = std::env::temp_dir().join(format!("aos-diag-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {\n    let x: i32 = \"a\";\n}\n").unwrap();
        std::fs::write(dir.join("a.c"), "int main(){return x;}\n").unwrap();
        let out = "error[E0308]: mismatched types\n --> src/main.rs:2:18\n  |\nerror[E0308]: mismatched types\n --> src/main.rs:2:18\na.c:1:19: error: use of undeclared identifier 'x'\n/usr/include/stdio.h:3:1: error: not ours\n";
        let d = parse(out, &dir);
        assert_eq!(d.len(), 2, "{d:?}");
        let a = annotate(&d, &dir, 1);
        assert!(a.contains(">>>2:"), "{a}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
