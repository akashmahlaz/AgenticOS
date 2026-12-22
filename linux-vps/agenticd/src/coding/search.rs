//! Fast code search: a parallel, .gitignore-aware walk (the `ignore` crate
//! that ripgrep uses), regex matching per file, and results ranked by BM25
//! with q-log Robertson–Spärck Jones IDF (q = 0.05) so rare identifiers
//! outrank common words. The ranker comes from the swift-coding-agent.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ignore::{WalkBuilder, WalkState};

pub const MAX_FILE_BYTES: u64 = 2_000_000;

/// Splits code text into lowercase terms: identifiers whole, plus their
/// camelCase and snake_case parts.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if word.len() < 2 {
            continue;
        }
        let lower = word.to_lowercase();
        let parts = split_ident(word);
        if parts.len() > 1 {
            for p in parts {
                if p.len() >= 2 {
                    out.push(p.to_lowercase());
                }
            }
        }
        out.push(lower);
    }
    out
}

pub fn split_ident(word: &str) -> Vec<String> {
    let mut parts = Vec::new();
    for chunk in word.split('_').filter(|c| !c.is_empty()) {
        let chars: Vec<char> = chunk.chars().collect();
        let mut cur = String::new();
        for i in 0..chars.len() {
            let c = chars[i];
            let boundary = i > 0
                && c.is_uppercase()
                && (chars[i - 1].is_lowercase()
                    || chars[i - 1].is_ascii_digit()
                    || (i + 1 < chars.len() && chars[i + 1].is_lowercase() && chars[i - 1].is_uppercase()));
            if boundary && !cur.is_empty() {
                parts.push(std::mem::take(&mut cur));
            }
            cur.push(c);
        }
        if !cur.is_empty() {
            parts.push(cur);
        }
    }
    parts
}

/// q-logarithm: ln_q(x) = (x^(1-q) - 1) / (1 - q). Grows a little faster than
/// ln for large x, which lifts very rare terms.
fn ln_q(x: f64, q: f64) -> f64 {
    (x.powf(1.0 - q) - 1.0) / (1.0 - q)
}

/// BM25 over a small set of documents (k1 = 1.2, b = 0.75), IDF as q-log of
/// the RSJ odds (N - df + 0.5) / (df + 0.5), floored at a small positive value.
pub struct Bm25 {
    docs: Vec<HashMap<String, f64>>,
    lens: Vec<f64>,
    df: HashMap<String, f64>,
    avg: f64,
}

impl Bm25 {
    pub fn new(docs: &[Vec<String>]) -> Self {
        let mut df: HashMap<String, f64> = HashMap::new();
        let mut tfs = Vec::with_capacity(docs.len());
        let mut lens = Vec::with_capacity(docs.len());
        for d in docs {
            let mut tf: HashMap<String, f64> = HashMap::new();
            for t in d {
                *tf.entry(t.clone()).or_default() += 1.0;
            }
            for t in tf.keys() {
                *df.entry(t.clone()).or_default() += 1.0;
            }
            lens.push(d.len() as f64);
            tfs.push(tf);
        }
        let avg = if lens.is_empty() { 1.0 } else { (lens.iter().sum::<f64>() / lens.len() as f64).max(1.0) };
        Self { docs: tfs, lens, df, avg }
    }

    pub fn idf(&self, term: &str) -> f64 {
        let n = self.docs.len() as f64;
        let df = self.df.get(term).copied().unwrap_or(0.0);
        ln_q((n - df + 0.5) / (df + 0.5) + 1.0, 0.05).max(0.01)
    }

    pub fn score(&self, i: usize, query: &[String]) -> f64 {
        let (k1, b) = (1.2, 0.75);
        let mut s = 0.0;
        for q in query {
            let Some(tf) = self.docs[i].get(q) else { continue };
            let norm = tf * (k1 + 1.0) / (tf + k1 * (1.0 - b + b * self.lens[i] / self.avg));
            s += self.idf(q) * norm;
        }
        s
    }
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct FileHits {
    pub path: String,
    pub hits: Vec<Hit>,
    pub score: f64,
}

pub struct SearchOpts {
    pub regex: bool,
    pub case_sensitive: bool,
    pub glob: Option<String>,
    pub max_files: usize,
    pub max_hits_per_file: usize,
}

fn walker(root: &Path, glob: Option<&str>) -> anyhow::Result<WalkBuilder> {
    let mut b = WalkBuilder::new(root);
    b.hidden(true).git_ignore(true).git_exclude(true).parents(true).max_filesize(Some(MAX_FILE_BYTES));
    if let Some(g) = glob {
        let mut ob = ignore::overrides::OverrideBuilder::new(root);
        for part in g.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            ob.add(part)?;
        }
        b.overrides(ob.build()?);
    }
    Ok(b)
}

/// Lists files under `root` the way git sees them (ignored files skipped).
pub fn list_files(root: &Path, glob: Option<&str>, limit: usize) -> anyhow::Result<Vec<PathBuf>> {
    let found = Mutex::new(Vec::new());
    walker(root, glob)?.build_parallel().run(|| {
        Box::new(|entry| {
            let Ok(e) = entry else { return WalkState::Continue };
            if e.file_type().is_some_and(|t| t.is_file()) {
                let mut f = found.lock().unwrap();
                f.push(e.into_path());
                if f.len() >= limit {
                    return WalkState::Quit;
                }
            }
            WalkState::Continue
        })
    });
    let mut v = found.into_inner().unwrap();
    v.sort();
    Ok(v)
}

pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

/// Searches every file under `root` for `pattern` in parallel and ranks the
/// files: BM25 of the query terms over the matching lines and the path, plus
/// a small bonus for the number of hits.
pub fn grep(root: &Path, pattern: &str, opts: &SearchOpts) -> anyhow::Result<(Vec<FileHits>, usize)> {
    let src = if opts.regex { pattern.to_string() } else { regex::escape(pattern) };
    let re = regex::RegexBuilder::new(&src).case_insensitive(!opts.case_sensitive).build()?;
    let found: Mutex<Vec<FileHits>> = Mutex::new(Vec::new());
    walker(root, opts.glob.as_deref())?.build_parallel().run(|| {
        let re = re.clone();
        let found = &found;
        Box::new(move |entry| {
            let Ok(e) = entry else { return WalkState::Continue };
            if !e.file_type().is_some_and(|t| t.is_file()) {
                return WalkState::Continue;
            }
            let Ok(bytes) = std::fs::read(e.path()) else { return WalkState::Continue };
            if bytes.iter().take(8000).any(|b| *b == 0) {
                return WalkState::Continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let mut hits = Vec::new();
            for (i, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    let t = line.trim_end();
                    let t = if t.len() > 300 { format!("{}…", &t[..t.floor_char_boundary(300)]) } else { t.to_string() };
                    hits.push(Hit { line: i + 1, text: t });
                }
            }
            if !hits.is_empty() {
                found.lock().unwrap().push(FileHits { path: rel(root, e.path()), hits, score: 0.0 });
            }
            WalkState::Continue
        })
    });
    let mut files = found.into_inner().unwrap();
    let total: usize = files.iter().map(|f| f.hits.len()).sum();
    let query = tokenize(pattern);
    let docs: Vec<Vec<String>> = files
        .iter()
        .map(|f| {
            let mut d = tokenize(&f.path);
            for h in &f.hits {
                d.extend(tokenize(&h.text));
            }
            d
        })
        .collect();
    let bm = Bm25::new(&docs);
    for (i, f) in files.iter_mut().enumerate() {
        f.score = bm.score(i, &query) + (f.hits.len() as f64).ln_1p() * 0.25;
        f.hits.truncate(opts.max_hits_per_file);
    }
    files.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    files.truncate(opts.max_files);
    Ok((files, total))
}

/// Finds files whose path best matches `query`: every query character must
/// appear in order (a subsequence); contiguous runs, matches at path-part
/// starts and matches in the file name score higher.
pub fn find_files(root: &Path, query: &str, limit: usize) -> anyhow::Result<Vec<(String, i64)>> {
    let all = list_files(root, None, 200_000)?;
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let mut scored: Vec<(String, i64)> = all
        .iter()
        .filter_map(|p| {
            let r = rel(root, p);
            fuzzy(&r, &q).map(|s| (r, s))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.len().cmp(&b.0.len())));
    scored.truncate(limit);
    Ok(scored)
}

fn fuzzy(path: &str, q: &[char]) -> Option<i64> {
    if q.is_empty() {
        return Some(0);
    }
    let lower: Vec<char> = path.to_lowercase().chars().collect();
    let name_start = path.rfind('/').map(|i| path[..=i].chars().count()).unwrap_or(0);
    let mut score = 0i64;
    let mut qi = 0;
    let mut prev: Option<usize> = None;
    for (i, c) in lower.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += 1;
            if prev == Some(i.wrapping_sub(1)) {
                score += 5;
            }
            if i == 0 || matches!(lower[i - 1], '/' | '_' | '-' | '.') {
                score += 8;
            }
            if i >= name_start {
                score += 3;
            }
            prev = Some(i);
            qi += 1;
        }
    }
    if qi == q.len() { Some(score * 10 - lower.len() as i64 / 8) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_idents() {
        assert_eq!(split_ident("parseHTTPRequest_body"), vec!["parse", "HTTP", "Request", "body"]);
        assert!(tokenize("fooBar baz").contains(&"foo".to_string()));
    }

    #[test]
    fn rare_terms_rank_higher() {
        let docs = vec![
            tokenize("fn main config config"),
            tokenize("fn parse_manifest config"),
            tokenize("fn main"),
        ];
        let bm = Bm25::new(&docs);
        let q = tokenize("manifest");
        assert!(bm.score(1, &q) > bm.score(0, &q));
    }

    #[test]
    fn grep_and_find() {
        let dir = std::env::temp_dir().join(format!("aos-search-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/auth.rs"), "fn sign_in() {}\nfn sign_out() {}\n").unwrap();
        std::fs::write(dir.join("src/web.rs"), "// calls sign_in\n").unwrap();
        let opts = SearchOpts { regex: false, case_sensitive: false, glob: None, max_files: 10, max_hits_per_file: 5 };
        let (files, total) = grep(&dir, "sign_in", &opts).unwrap();
        assert_eq!(total, 2);
        assert_eq!(files.len(), 2);
        let found = find_files(&dir, "auth", 5).unwrap();
        assert_eq!(found[0].0, "src/auth.rs");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
