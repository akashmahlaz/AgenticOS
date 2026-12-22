//! Repo map: which definitions in this repository matter most for the task.
//!
//! 1. tree-sitter tags (the grammars' own `tags.scm` queries) give every
//!    definition and reference in Rust, Python, JavaScript, TypeScript, TSX
//!    and Go files, parsed in parallel and cached by file size and mtime.
//! 2. Files become nodes of a graph. A reference in file A to a name defined
//!    in file B adds an edge A -> B (weight √count, times 10 for names in the
//!    query, times 0.1 for private or very common names), as in Aider.
//! 3. Git temporal coupling adds edges between files that change together:
//!    weight 1.4 · ln(1 + commits shared), from the last 1,000 first-parent
//!    commits, ignoring bulk commits that touch more than 25 files. This and
//!    the seeded teleport below come from the swift-coding-agent.
//! 4. Personalized PageRank (α = 0.85, L1 tolerance 1e-6) with the teleport
//!    vector seeded by the files the task names (3×) and by BM25 of the query
//!    over each file's path and symbol names.
//! 5. A file's rank flows to the definitions it references; the best ones
//!    are printed as signature lines until the token budget is used.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use tree_sitter_tags::{TagsConfiguration, TagsContext};

use super::search::{Bm25, list_files, rel, tokenize};

#[derive(Debug, Clone)]
pub struct Def {
    pub name: String,
    pub kind: String,
    pub line: usize,
    pub signature: String,
}

#[derive(Debug, Clone, Default)]
pub struct FileTags {
    pub defs: Vec<Def>,
    /// Referenced name -> times.
    pub refs: HashMap<String, usize>,
}

type Configs = HashMap<&'static str, Arc<TagsConfiguration>>;

fn configs() -> &'static Configs {
    static L: OnceLock<Configs> = OnceLock::new();
    L.get_or_init(|| {
        let mut m: Configs = HashMap::new();
        let mut add = |exts: &[&'static str], lang: tree_sitter::Language, tags: &str, locals: &str| {
            match TagsConfiguration::new(lang, tags, locals) {
                Ok(config) => {
                    let config = Arc::new(config);
                    for e in exts {
                        m.insert(*e, config.clone());
                    }
                }
                Err(e) => eprintln!("aos repomap: tags query failed for {exts:?}: {e}"),
            }
        };
        add(&["rs"], tree_sitter_rust::LANGUAGE.into(), tree_sitter_rust::TAGS_QUERY, "");
        add(&["py", "pyi"], tree_sitter_python::LANGUAGE.into(), tree_sitter_python::TAGS_QUERY, "");
        add(
            &["js", "jsx", "mjs", "cjs"],
            tree_sitter_javascript::LANGUAGE.into(),
            tree_sitter_javascript::TAGS_QUERY,
            tree_sitter_javascript::LOCALS_QUERY,
        );
        add(&["go"], tree_sitter_go::LANGUAGE.into(), tree_sitter_go::TAGS_QUERY, "");
        // TypeScript's own tags query covers only TS-specific nodes (signatures,
        // interfaces, modules); functions, classes and calls come from the
        // JavaScript query, whose node types the TS grammar shares.
        let ts_tags = format!("{}\n{}", tree_sitter_javascript::TAGS_QUERY, tree_sitter_typescript::TAGS_QUERY);
        add(&["ts", "mts", "cts"], tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), &ts_tags, "");
        add(&["tsx"], tree_sitter_typescript::LANGUAGE_TSX.into(), &ts_tags, "");
        m
    })
}

fn ext(path: &Path) -> Option<&str> {
    path.extension().and_then(|e| e.to_str())
}

pub fn supported(path: &Path) -> bool {
    ext(path).is_some_and(|e| configs().contains_key(e))
}

/// Tags for one file's source.
pub fn tags_for(ctx: &mut TagsContext, config: &TagsConfiguration, source: &[u8]) -> FileTags {
    let mut out = FileTags::default();
    let Ok((iter, _)) = ctx.generate_tags(config, source, None) else { return out };
    for tag in iter.flatten() {
        let Ok(name) = std::str::from_utf8(&source[tag.name_range.clone()]) else { continue };
        if name.is_empty() {
            continue;
        }
        if tag.is_definition {
            let line_bytes = &source[tag.line_range.clone()];
            let sig = String::from_utf8_lossy(line_bytes).trim().to_string();
            let sig = if sig.len() > 160 { format!("{}…", &sig[..sig.floor_char_boundary(160)]) } else { sig };
            out.defs.push(Def {
                name: name.to_string(),
                kind: config.syntax_type_name(tag.syntax_type_id).to_string(),
                line: tag.span.start.row + 1,
                signature: sig,
            });
        } else {
            *out.refs.entry(name.to_string()).or_default() += 1;
        }
    }
    out
}

/// Minified or generated sources (any line over 1,000 characters in the first
/// 64 KB) would flood the map with noise, so they are skipped.
fn looks_generated(src: &[u8]) -> bool {
    src[..src.len().min(65_536)].split(|b| *b == b'\n').any(|l| l.len() > 1000)
}

struct Cached {
    size: u64,
    mtime: Option<SystemTime>,
    tags: Arc<FileTags>,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Cached>> {
    static C: OnceLock<Mutex<HashMap<PathBuf, Cached>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Tags for every supported file, parsed on all cores, reusing cached
/// results for files whose size and mtime are unchanged.
pub fn index(root: &Path) -> anyhow::Result<Vec<(String, Arc<FileTags>)>> {
    let files: Vec<PathBuf> = list_files(root, None, 50_000)?.into_iter().filter(|p| supported(p)).collect();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(16);
    let chunk = files.len().div_ceil(threads).max(1);
    let results: Mutex<Vec<(String, Arc<FileTags>)>> = Mutex::new(Vec::with_capacity(files.len()));
    std::thread::scope(|s| {
        for part in files.chunks(chunk) {
            let results = &results;
            s.spawn(move || {
                let mut ctx = TagsContext::new();
                let mut local = Vec::with_capacity(part.len());
                for p in part {
                    let Ok(meta) = std::fs::metadata(p) else { continue };
                    let (size, mtime) = (meta.len(), meta.modified().ok());
                    let hit = cache()
                        .lock()
                        .unwrap()
                        .get(p)
                        .filter(|c| c.size == size && c.mtime == mtime)
                        .map(|c| c.tags.clone());
                    let tags = match hit {
                        Some(t) => t,
                        None => {
                            let Some(config) = ext(p).and_then(|e| configs().get(e)) else { continue };
                            let Ok(src) = std::fs::read(p) else { continue };
                            let t = if looks_generated(&src) { Arc::new(FileTags::default()) } else { Arc::new(tags_for(&mut ctx, config, &src)) };
                            cache().lock().unwrap().insert(p.clone(), Cached { size, mtime, tags: t.clone() });
                            t
                        }
                    };
                    local.push((rel(root, p), tags));
                }
                results.lock().unwrap().extend(local);
            });
        }
    });
    let mut v = results.into_inner().unwrap();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

/// Files that change together: pair -> number of commits that touched both.
type Pairs = HashMap<(String, String), u32>;
type PairCache = Mutex<HashMap<(PathBuf, String), Arc<Pairs>>>;

pub fn co_change(root: &Path) -> Pairs {
    static C: OnceLock<PairCache> = OnceLock::new();
    let head = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let Some(head) = head else { return HashMap::new() };
    let key = (root.to_path_buf(), head);
    let c = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = c.lock().unwrap().get(&key) {
        return (**hit).clone();
    }
    // Paths in git log are relative to the repository top level.
    let top = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(root)
        .output()
        .ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or_else(|| root.to_path_buf());
    let prefix = root.strip_prefix(&top).map(|p| p.to_path_buf()).unwrap_or_default();
    let out = std::process::Command::new("git")
        .args(["log", "--first-parent", "-n", "1000", "--name-only", "--format=%x00"])
        .current_dir(root)
        .output();
    let mut pairs: HashMap<(String, String), u32> = HashMap::new();
    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout);
        for commit in text.split('\0') {
            let files: Vec<String> = commit
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .filter_map(|l| Path::new(l).strip_prefix(&prefix).ok().map(|p| p.display().to_string()))
                .collect();
            if files.len() < 2 || files.len() > 25 {
                continue;
            }
            for i in 0..files.len() {
                for j in (i + 1)..files.len() {
                    let (a, b) = if files[i] < files[j] { (&files[i], &files[j]) } else { (&files[j], &files[i]) };
                    *pairs.entry((a.clone(), b.clone())).or_default() += 1;
                }
            }
        }
    }
    c.lock().unwrap().insert(key, Arc::new(pairs.clone()));
    pairs
}

/// Personalized PageRank by power iteration. `edges[i]` lists (j, w): i -> j.
/// Dangling mass and the (1 - α) share return to `teleport`.
pub fn pagerank(n: usize, edges: &[Vec<(usize, f64)>], teleport: &[f64], alpha: f64) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    let tsum: f64 = teleport.iter().sum();
    let v0: Vec<f64> = if tsum > 0.0 { teleport.iter().map(|t| t / tsum).collect() } else { vec![1.0 / n as f64; n] };
    let out_w: Vec<f64> = edges.iter().map(|e| e.iter().map(|(_, w)| w).sum()).collect();
    let mut r = v0.clone();
    for _ in 0..50 {
        let mut next = vec![0.0; n];
        let mut dangling = 0.0;
        for i in 0..n {
            if out_w[i] <= 0.0 {
                dangling += r[i];
                continue;
            }
            for (j, w) in &edges[i] {
                next[*j] += alpha * r[i] * w / out_w[i];
            }
        }
        let back = 1.0 - alpha + alpha * dangling;
        for i in 0..n {
            next[i] += back * v0[i];
        }
        let delta: f64 = next.iter().zip(&r).map(|(a, b)| (a - b).abs()).sum();
        r = next;
        if delta < 1e-6 {
            break;
        }
    }
    r
}

pub struct MapRequest<'a> {
    pub query: &'a str,
    pub focus_files: &'a [String],
    pub max_tokens: usize,
}

pub struct RepoMap {
    pub text: String,
    pub files_indexed: usize,
    pub definitions: usize,
    pub files_shown: usize,
}

pub fn build(root: &Path, req: &MapRequest) -> anyhow::Result<RepoMap> {
    let files = index(root)?;
    let n = files.len();
    let idx: HashMap<&str, usize> = files.iter().enumerate().map(|(i, (p, _))| (p.as_str(), i)).collect();

    // name -> files defining it
    let mut definers: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, (_, t)) in files.iter().enumerate() {
        for d in &t.defs {
            let v = definers.entry(d.name.as_str()).or_default();
            if v.last() != Some(&i) {
                v.push(i);
            }
        }
    }
    let query_terms: HashSet<String> = tokenize(req.query).into_iter().collect();
    let focus: HashSet<usize> = req.focus_files.iter().filter_map(|f| idx.get(f.trim_start_matches("./")).copied()).collect();

    // How many files reference each name: names used everywhere (len, map,
    // new, iter) say little about how two files relate.
    let mut ref_files: HashMap<&str, usize> = HashMap::new();
    for (_, t) in &files {
        for name in t.refs.keys() {
            *ref_files.entry(name.as_str()).or_default() += 1;
        }
    }
    let specificity = |name: &str| -> f64 {
        let r = ref_files.get(name).copied().unwrap_or(1) as f64;
        ((n as f64 + 1.0) / r).ln().max(0.05)
    };
    let in_query = |name: &str| -> bool {
        query_terms.contains(&name.to_lowercase()) || super::search::split_ident(name).iter().any(|p| query_terms.contains(&p.to_lowercase()))
    };
    // Reference edges, remembering which name carried each edge for step 5.
    let mut edges: Vec<HashMap<usize, f64>> = vec![HashMap::new(); n];
    let mut ident_edges: Vec<Vec<(usize, String, f64)>> = vec![Vec::new(); n];
    for (a, (_, t)) in files.iter().enumerate() {
        for (name, count) in &t.refs {
            let Some(defs) = definers.get(name.as_str()) else { continue };
            let mut mult = specificity(name);
            if in_query(name) {
                mult *= 10.0;
            }
            if name.starts_with('_') || defs.len() > 5 || name.len() < 3 {
                mult *= 0.1;
            }
            let w = mult * (*count as f64).sqrt();
            for &b in defs {
                if b == a {
                    continue;
                }
                *edges[a].entry(b).or_default() += w;
                ident_edges[a].push((b, name.clone(), w));
            }
        }
    }
    // Co-change edges, both directions.
    for ((x, y), support) in co_change(root) {
        let (Some(&i), Some(&j)) = (idx.get(x.as_str()), idx.get(y.as_str())) else { continue };
        let w = 1.4 * (1.0 + support as f64).ln();
        *edges[i].entry(j).or_default() += w;
        *edges[j].entry(i).or_default() += w;
    }
    let edge_list: Vec<Vec<(usize, f64)>> = edges.iter().map(|m| m.iter().map(|(k, v)| (*k, *v)).collect()).collect();

    // Teleport: BM25 of the query over each file's path and symbol names, plus 3× for named files.
    let mut teleport = vec![0.0; n];
    let q: Vec<String> = query_terms.iter().cloned().collect();
    if !q.is_empty() {
        let docs: Vec<Vec<String>> = files
            .iter()
            .map(|(p, t)| {
                let mut d = tokenize(p);
                for def in &t.defs {
                    d.extend(tokenize(&def.name));
                }
                d
            })
            .collect();
        let bm = Bm25::new(&docs);
        let scores: Vec<f64> = (0..n).map(|i| bm.score(i, &q)).collect();
        let max = scores.iter().cloned().fold(0.0, f64::max);
        if max > 0.0 {
            for i in 0..n {
                teleport[i] += scores[i] / max;
            }
        }
    }
    let focus_weight = 3.0 * teleport.iter().cloned().fold(1.0, f64::max);
    for &f in &focus {
        teleport[f] += focus_weight;
    }
    let rank = pagerank(n, &edge_list, &teleport, 0.85);

    // Step 5: rank of (file, name) definitions.
    let mut def_rank: HashMap<(usize, &str), f64> = HashMap::new();
    for a in 0..n {
        let out: f64 = ident_edges[a].iter().map(|(_, _, w)| w).sum();
        if out <= 0.0 {
            continue;
        }
        for (b, name, w) in &ident_edges[a] {
            *def_rank.entry((*b, name.as_str())).or_default() += rank[a] * w / out;
        }
    }
    // Every definition gets a floor from its own file's rank so files with
    // no incoming references (entry points, new files) can still appear.
    let mut scored: Vec<(f64, usize, &Def)> = Vec::new();
    for (i, (_, t)) in files.iter().enumerate() {
        for d in &t.defs {
            let r = def_rank.get(&(i, d.name.as_str())).copied().unwrap_or(0.0) + rank[i] * 0.2;
            let boost = if in_query(&d.name) { 4.0 } else { 1.0 };
            let generic = if d.name.len() < 4 || ref_files.get(d.name.as_str()).copied().unwrap_or(0) * 4 > n.max(8) { 0.2 } else { 1.0 };
            scored.push((r * boost * generic, i, d));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));

    // Fit to the budget (~4 characters per token), grouped by file in rank order.
    let budget = req.max_tokens.max(256) * 4;
    let mut chosen: HashMap<usize, Vec<&Def>> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    let mut used = 0usize;
    for (_, i, d) in &scored {
        let line = d.signature.len() + 10;
        let header = if chosen.contains_key(i) { 0 } else { files[*i].0.len() + 2 };
        if used + line + header > budget {
            continue;
        }
        used += line + header;
        let e = chosen.entry(*i).or_insert_with(|| {
            order.push(*i);
            Vec::new()
        });
        e.push(d);
    }
    for &f in &focus {
        if !chosen.contains_key(&f) && used + files[f].0.len() + 2 <= budget {
            used += files[f].0.len() + 2;
            chosen.insert(f, Vec::new());
            order.push(f);
        }
    }
    let mut text = String::new();
    for i in &order {
        text.push_str(&files[*i].0);
        text.push_str(":\n");
        let mut defs = chosen[i].clone();
        defs.sort_by_key(|d| d.line);
        defs.dedup_by_key(|d| d.line);
        for d in defs {
            text.push_str(&format!("{:>6}│ {}\n", d.line, d.signature));
        }
    }
    let definitions = files.iter().map(|(_, t)| t.defs.len()).sum();
    Ok(RepoMap { text, files_indexed: n, definitions, files_shown: order.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagerank_sums_to_one_and_follows_edges() {
        let edges = vec![vec![(1, 1.0)], vec![(2, 1.0)], vec![]];
        let r = pagerank(3, &edges, &[1.0, 0.0, 0.0], 0.85);
        assert!((r.iter().sum::<f64>() - 1.0).abs() < 1e-6);
        assert!(r[1] > 0.0 && r[2] > 0.0);
    }

    #[test]
    fn ranks_referenced_definitions() {
        let dir = std::env::temp_dir().join(format!("aos-map-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/auth.rs"), "pub fn verify_password(p: &str) -> bool { true }\npub struct Session;\n").unwrap();
        std::fs::write(dir.join("src/web.rs"), "fn login() { if verify_password(\"x\") { } }\n").unwrap();
        std::fs::write(dir.join("src/app.ts"), "export function startServer(port: number) { return port }\nexport interface Config { port: number }\n").unwrap();
        std::fs::write(dir.join("src/run.py"), "def main():\n    pass\n").unwrap();
        let map = build(&dir, &MapRequest { query: "password login", focus_files: &[], max_tokens: 1024 }).unwrap();
        assert_eq!(map.files_indexed, 4);
        assert!(map.text.contains("verify_password"), "{}", map.text);
        assert!(map.text.contains("startServer"), "{}", map.text);
        let first_file = map.text.lines().next().unwrap();
        assert_eq!(first_file, "src/auth.rs:", "{}", map.text);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
