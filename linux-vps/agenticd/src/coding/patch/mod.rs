//! The `apply_patch` edit format, ported from OpenAI Codex
//! (`codex-rs/apply-patch`, Apache-2.0, see `NOTICE` in this folder).
//!
//! `parser.rs`, `streaming_parser.rs`, `seek_sequence.rs` and `text_file.rs`
//! are Codex's files with only their module paths changed (and two tests that
//! needed Codex-internal path helpers removed). `compute_replacements` below is
//! Codex's function made synchronous; `apply` is ours and writes through
//! `std::fs` instead of Codex's sandboxed executor file system.
//!
//! Format, as the model writes it:
//!
//! ```text
//! *** Begin Patch
//! *** Update File: src/lib.rs
//! @@ fn parse
//! -    let x = 1;
//! +    let x = 2;
//! *** Add File: notes.md
//! +hello
//! *** Delete File: old.rs
//! *** End Patch
//! ```

mod parser;
mod seek_sequence;
mod streaming_parser;
mod text_file;

pub use parser::{ApplyPatchArgs, Hunk, ParseError, UpdateFileChunk, parse_patch};

use std::path::{Path, PathBuf};

use text_file::{Replacement, SourceFile};

/// What one file looked like before and after a patch.
#[derive(Debug, Clone)]
pub struct FileChange {
    /// Path the file had before the patch, relative to the workspace when it is inside it.
    pub path: String,
    /// Set when the hunk moved the file.
    pub moved_to: Option<String>,
    pub kind: ChangeKind,
    /// Contents before (empty for an added file).
    pub before: String,
    /// Contents after (empty for a deleted file).
    pub after: String,
    pub unified_diff: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Add,
    Delete,
    Update,
}

impl ChangeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeKind::Add => "add",
            ChangeKind::Delete => "delete",
            ChangeKind::Update => "update",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{0}")]
    Compute(String),
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
}

fn io(context: String) -> impl FnOnce(std::io::Error) -> ApplyError {
    move |source| ApplyError::Io { context, source }
}

pub fn resolve(cwd: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) }
}

fn display(cwd: &Path, p: &Path) -> String {
    let abs = resolve(cwd, p);
    abs.strip_prefix(cwd).map(|r| r.display().to_string()).unwrap_or_else(|_| abs.display().to_string())
}

/// Works out every file's new contents first and writes nothing unless all
/// hunks apply, so a patch with one bad hunk leaves the workspace untouched.
pub fn plan(cwd: &Path, args: &ApplyPatchArgs) -> Result<Vec<FileChange>, ApplyError> {
    let mut out = Vec::new();
    for hunk in &args.hunks {
        match hunk {
            Hunk::AddFile { path, contents } => {
                let before = std::fs::read_to_string(resolve(cwd, path)).unwrap_or_default();
                out.push(change(cwd, path, None, ChangeKind::Add, before, contents.clone()));
            }
            Hunk::DeleteFile { path } => {
                let abs = resolve(cwd, path);
                let before = std::fs::read_to_string(&abs)
                    .map_err(io(format!("Failed to read file to delete {}", abs.display())))?;
                out.push(change(cwd, path, None, ChangeKind::Delete, before, String::new()));
            }
            Hunk::UpdateFile { path, move_path, chunks } => {
                let abs = resolve(cwd, path);
                let before = std::fs::read_to_string(&abs)
                    .map_err(io(format!("Failed to read file to update {}", abs.display())))?;
                let mut source = SourceFile::parse(&before);
                let lines = source.line_texts();
                let replacements = compute_replacements(&lines, &display(cwd, path), chunks)?;
                source.apply_replacements(&replacements);
                let after = source.into_contents();
                out.push(change(cwd, path, move_path.as_deref(), ChangeKind::Update, before, after));
            }
        }
    }
    Ok(out)
}

/// Writes the planned changes.
pub fn write(cwd: &Path, args: &ApplyPatchArgs, changes: &[FileChange]) -> Result<(), ApplyError> {
    for (hunk, ch) in args.hunks.iter().zip(changes) {
        match hunk {
            Hunk::AddFile { path, .. } => {
                let abs = resolve(cwd, path);
                if let Some(parent) = abs.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(io(format!("Failed to create parent directories for {}", abs.display())))?;
                }
                std::fs::write(&abs, &ch.after).map_err(io(format!("Failed to write file {}", abs.display())))?;
            }
            Hunk::DeleteFile { path } => {
                let abs = resolve(cwd, path);
                std::fs::remove_file(&abs).map_err(io(format!("Failed to delete file {}", abs.display())))?;
            }
            Hunk::UpdateFile { path, move_path, .. } => {
                let src = resolve(cwd, path);
                let dst = move_path.as_ref().map(|m| resolve(cwd, m)).unwrap_or_else(|| src.clone());
                if let Some(parent) = dst.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(io(format!("Failed to create parent directories for {}", dst.display())))?;
                }
                std::fs::write(&dst, &ch.after).map_err(io(format!("Failed to write file {}", dst.display())))?;
                if dst != src {
                    std::fs::remove_file(&src).map_err(io(format!("Failed to remove original {}", src.display())))?;
                }
            }
        }
    }
    Ok(())
}

fn change(cwd: &Path, path: &Path, moved: Option<&Path>, kind: ChangeKind, before: String, after: String) -> FileChange {
    let name = display(cwd, path);
    let to = moved.map(|m| display(cwd, m));
    let diff = similar::TextDiff::from_lines(before.as_str(), after.as_str());
    let (mut added, mut removed) = (0, 0);
    for op in diff.iter_all_changes() {
        match op.tag() {
            similar::ChangeTag::Insert => added += 1,
            similar::ChangeTag::Delete => removed += 1,
            similar::ChangeTag::Equal => {}
        }
    }
    let unified_diff = diff
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{name}"), &format!("b/{}", to.as_deref().unwrap_or(&name)))
        .to_string();
    FileChange { path: name, moved_to: to, kind, before, after, unified_diff, added, removed }
}

/// Codex's `compute_replacements` (apply-patch/src/file_update.rs), unchanged
/// apart from its error type.
fn compute_replacements(
    original_lines: &[String],
    path: &str,
    chunks: &[UpdateFileChunk],
) -> Result<Vec<Replacement>, ApplyError> {
    let mut replacements: Vec<Replacement> = Vec::new();
    let mut line_index: usize = 0;

    for chunk in chunks {
        if let Some(ctx_line) = &chunk.change_context {
            if let Some(idx) =
                seek_sequence::seek_sequence(original_lines, std::slice::from_ref(ctx_line), line_index, false)
            {
                line_index = idx + 1;
            } else {
                return Err(ApplyError::Compute(format!("Failed to find context '{ctx_line}' in {path}")));
            }
        }

        if chunk.old_lines.is_empty() {
            replacements.push((original_lines.len(), 0, chunk.new_lines.clone()));
            continue;
        }

        let mut pattern: &[String] = &chunk.old_lines;
        let mut found = seek_sequence::seek_sequence(original_lines, pattern, line_index, chunk.is_end_of_file);
        let mut new_slice: &[String] = &chunk.new_lines;

        if found.is_none() && pattern.last().is_some_and(String::is_empty) {
            pattern = &pattern[..pattern.len() - 1];
            if new_slice.last().is_some_and(String::is_empty) {
                new_slice = &new_slice[..new_slice.len() - 1];
            }
            found = seek_sequence::seek_sequence(original_lines, pattern, line_index, chunk.is_end_of_file);
        }

        if let Some(start_idx) = found {
            let mut old_start = 0;
            let mut new_start = 0;
            for &(old_context, new_context) in &chunk.context_line_indices {
                if old_context >= pattern.len() || new_context >= new_slice.len() {
                    break;
                }
                if old_start != old_context || new_start != new_context {
                    replacements.push((
                        start_idx + old_start,
                        old_context - old_start,
                        new_slice[new_start..new_context].to_vec(),
                    ));
                }
                old_start = old_context + 1;
                new_start = new_context + 1;
            }
            if old_start != pattern.len() || new_start != new_slice.len() {
                replacements.push((start_idx + old_start, pattern.len() - old_start, new_slice[new_start..].to_vec()));
            }
            line_index = start_idx + pattern.len();
        } else {
            return Err(ApplyError::Compute(format!(
                "Failed to find expected lines in {}:\n{}",
                path,
                chunk.old_lines.join("\n"),
            )));
        }
    }

    replacements.sort_by_key(|(index, _, _)| *index);
    Ok(replacements)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_add_delete_move() {
        let dir = std::env::temp_dir().join(format!("aos-patch-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "fn main() {\n    let x = 1;\n    println!(\"{x}\");\n}\n").unwrap();
        std::fs::write(dir.join("gone.txt"), "bye\n").unwrap();
        std::fs::write(dir.join("old.txt"), "one\ntwo\n").unwrap();
        let patch = "*** Begin Patch\n*** Update File: a.rs\n@@ fn main() {\n-    let x = 1;\n+    let x = 2;\n*** Add File: new/b.md\n+hello\n*** Delete File: gone.txt\n*** Update File: old.txt\n*** Move to: moved.txt\n@@\n one\n-two\n+three\n*** End Patch";
        let args = parse_patch(patch).unwrap();
        let changes = plan(&dir, &args).unwrap();
        write(&dir, &args, &changes).unwrap();
        assert!(std::fs::read_to_string(dir.join("a.rs")).unwrap().contains("let x = 2;"));
        assert_eq!(std::fs::read_to_string(dir.join("new/b.md")).unwrap(), "hello\n");
        assert!(!dir.join("gone.txt").exists());
        assert_eq!(std::fs::read_to_string(dir.join("moved.txt")).unwrap(), "one\nthree\n");
        assert!(!dir.join("old.txt").exists());
        assert_eq!((changes[0].added, changes[0].removed), (1, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_hunk_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("aos-patch-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        let patch = "*** Begin Patch\n*** Add File: b.txt\n+b\n*** Update File: a.txt\n@@\n-nope\n+y\n*** End Patch";
        let args = parse_patch(patch).unwrap();
        assert!(plan(&dir, &args).is_err());
        assert!(!dir.join("b.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
