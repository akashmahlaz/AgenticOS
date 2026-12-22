//! Undo points. Before a step that can change files, the whole working tree
//! (tracked and untracked files, minus what .gitignore skips) is saved as a
//! git commit under `refs/aos/<task>/<step>`, using a private index so the
//! repository's own index, branch and stash are never touched. Restoring
//! puts the files back exactly and removes files created after the point.

use std::path::Path;
use std::process::Command;

fn git(cwd: &Path, args: &[&str], index: Option<&Path>) -> Option<String> {
    let mut c = Command::new("git");
    c.args(args).current_dir(cwd).env("GIT_TERMINAL_PROMPT", "0");
    if let Some(i) = index {
        c.env("GIT_INDEX_FILE", i);
    }
    let out = c.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn is_repo(cwd: &Path) -> bool {
    git(cwd, &["rev-parse", "--is-inside-work-tree"], None).as_deref() == Some("true")
}

/// Saves the working tree; returns the snapshot commit.
pub fn snapshot(cwd: &Path, task_id: &str, step: u32) -> Option<String> {
    if !is_repo(cwd) {
        return None;
    }
    let git_dir = git(cwd, &["rev-parse", "--absolute-git-dir"], None)?;
    let index = Path::new(&git_dir).join(format!("aos-index-{task_id}"));
    let _ = std::fs::remove_file(&index);
    git(cwd, &["add", "-A", "--", ":/"], Some(&index))?;
    let tree = git(cwd, &["write-tree"], Some(&index))?;
    let _ = std::fs::remove_file(&index);
    let msg = format!("aos checkpoint {task_id} step {step}");
    let mut args = vec!["commit-tree", tree.as_str(), "-m", msg.as_str()];
    let head = git(cwd, &["rev-parse", "--verify", "-q", "HEAD"], None);
    if let Some(h) = head.as_deref() {
        args.extend(["-p", h]);
    }
    let commit = git_with_identity(cwd, &args)?;
    let r = format!("refs/aos/{task_id}/{step}");
    git(cwd, &["update-ref", &r, &commit], None)?;
    Some(commit)
}

fn git_with_identity(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_AUTHOR_NAME", "aos")
        .env("GIT_AUTHOR_EMAIL", "aos@localhost")
        .env("GIT_COMMITTER_NAME", "aos")
        .env("GIT_COMMITTER_EMAIL", "aos@localhost")
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Puts the working tree back to `commit`. Files added after it are deleted.
pub fn restore(cwd: &Path, task_id: &str, commit: &str) -> anyhow::Result<()> {
    let now = snapshot(cwd, task_id, u32::MAX).ok_or_else(|| anyhow::anyhow!("not a git repository"))?;
    let added = git(cwd, &["diff", "--name-only", "--diff-filter=A", "--no-renames", commit, &now], None).unwrap_or_default();
    let top = git(cwd, &["rev-parse", "--show-toplevel"], None).ok_or_else(|| anyhow::anyhow!("no top level"))?;
    for f in added.lines().filter(|l| !l.is_empty()) {
        let _ = std::fs::remove_file(Path::new(&top).join(f));
    }
    git(cwd, &["restore", "--source", commit, "--worktree", "--", ":/"], None)
        .ok_or_else(|| anyhow::anyhow!("git restore failed"))?;
    let _ = git(cwd, &["update-ref", "-d", &format!("refs/aos/{task_id}/{}", u32::MAX)], None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_and_restore() {
        let dir = std::env::temp_dir().join(format!("aos-ckpt-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |a: &[&str]| assert!(Command::new("git").args(a).current_dir(&dir).output().unwrap().status.success());
        run(&["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        std::fs::write(dir.join("untracked.txt"), "u\n").unwrap();
        let c = snapshot(&dir, "t1", 1).unwrap();
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::remove_file(dir.join("untracked.txt")).unwrap();
        std::fs::write(dir.join("new.txt"), "n\n").unwrap();
        restore(&dir, "t1", &c).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
        assert!(dir.join("untracked.txt").exists());
        assert!(!dir.join("new.txt").exists());
        // The repository's own index is untouched.
        let status = Command::new("git").args(["diff", "--cached", "--name-only"]).current_dir(&dir).output().unwrap();
        assert!(status.stdout.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
