//! Integration tests against real temporary repositories.

use super::*;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

// The working directory is process-wide, so tests that change it take this lock.
static CWD: Mutex<()> = Mutex::new(());

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = env::temp_dir().join(format!("gct-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn git_in(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .expect("git must be installed to run these tests");
    assert!(status.success(), "git {args:?} failed in {}", dir.display());
}

/// A repository on `main` with a test identity and no commits.
fn repo(name: &str) -> Scratch {
    let dir = scratch(name);
    git_in(&dir.0, &["init", "-q", "-b", "main"]);
    git_in(&dir.0, &["config", "user.name", "Test"]);
    git_in(&dir.0, &["config", "user.email", "test@example.com"]);
    dir
}

/// Writes `file` under `dir`, stages everything from the repository root, and commits it.
fn commit_file(root: &Path, file: &str, content: &str, message: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    git_in(root, &["add", "."]);
    git_in(root, &["commit", "-q", "-m", message]);
}

/// Runs `body` with the working directory set to `dir`, then restores it.
fn within<T>(dir: &Path, body: impl FnOnce() -> T) -> T {
    let _guard = CWD.lock().unwrap_or_else(|poison| poison.into_inner());
    let previous = env::current_dir().unwrap();
    env::set_current_dir(dir).unwrap();
    let result = body();
    env::set_current_dir(previous).unwrap();
    result
}

#[test]
fn fresh_repository_lists_untracked_files_and_no_diff() {
    let dir = repo("fresh");
    fs::write(dir.0.join("new.txt"), "x").unwrap();
    let lines = within(&dir.0, || pending_changes().unwrap());
    assert!(
        lines.iter().any(|l| l == "new file (untracked): new.txt"),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("diff --git")),
        "{lines:?}"
    );
}

#[test]
fn diff_is_limited_to_the_current_directory() {
    let dir = repo("subdir");
    commit_file(&dir.0, "top.txt", "a\n", "one");
    commit_file(&dir.0, "sub/inner.txt", "b\n", "two");
    fs::write(dir.0.join("top.txt"), "a2\n").unwrap();
    fs::write(dir.0.join("sub/inner.txt"), "b2\n").unwrap();
    let lines = within(&dir.0.join("sub"), || pending_changes().unwrap());
    assert!(
        lines
            .iter()
            .any(|l| l == "diff --git a/sub/inner.txt b/sub/inner.txt"),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.contains("top.txt")), "{lines:?}");
}

#[test]
fn undo_refusals_and_the_soft_reset() {
    let dir = repo("undo");
    let root = &dir.0;
    commit_file(root, "a.txt", "1\n", "first");
    within(root, || {
        let reason = undo_blocker()
            .unwrap()
            .expect("a first commit cannot be undone");
        assert!(reason.contains("first commit"), "{reason}");
    });

    commit_file(root, "a.txt", "2\n", "second");
    within(root, || assert!(undo_blocker().unwrap().is_none()));

    // Once the commit is on a remote, undo must refuse.
    let remote = scratch("undo-remote");
    git_in(&remote.0, &["init", "-q", "--bare", "-b", "main"]);
    git_in(
        root,
        &["remote", "add", "origin", remote.0.to_str().unwrap()],
    );
    git_in(root, &["push", "-q", "origin", "main"]);
    within(root, || {
        let reason = undo_blocker()
            .unwrap()
            .expect("a pushed commit must be refused");
        assert!(reason.contains("remote"), "{reason}");
        assert!(
            undo_last_commit().is_err(),
            "the guard lives in undo_last_commit too"
        );
    });

    commit_file(root, "a.txt", "3\n", "third");
    let message = within(root, || undo_last_commit().unwrap());
    assert_eq!(message, "third");
    let staged = within(root, || run(&["diff", "--cached", "--name-only"]).unwrap());
    assert_eq!(staged, "a.txt", "undone changes stay staged");
    let head = within(root, || run(&["log", "-1", "--format=%s"]).unwrap());
    assert_eq!(head, "second");
}

#[test]
fn local_branches_lists_every_branch() {
    let dir = repo("branches");
    commit_file(&dir.0, "a.txt", "1\n", "first");
    git_in(&dir.0, &["branch", "feature"]);
    let mut branches = within(&dir.0, || local_branches().unwrap());
    branches.sort();
    assert_eq!(branches, ["feature", "main"]);
}

#[test]
fn commit_records_the_chosen_date_and_stage_all_takes_new_files() {
    let dir = repo("date");
    fs::write(
        dir.0.join("first.txt"),
        "1
",
    )
    .unwrap();
    within(&dir.0, || {
        stage_all().unwrap();
        commit("feat: dated", "2026-01-02 10:00:00", false, None).unwrap();
    });
    let author_date = within(&dir.0, || {
        run(&["log", "-1", "--format=%ad", "--date=iso-strict"]).unwrap()
    });
    assert!(
        author_date.starts_with("2026-01-02T10:00:00"),
        "{author_date}"
    );
    let subject = within(&dir.0, || run(&["log", "-1", "--format=%s"]).unwrap());
    assert_eq!(subject, "feat: dated");
}

#[test]
fn push_sends_the_branch_to_the_remote_with_an_explicit_refspec() {
    let dir = repo("push");
    commit_file(
        &dir.0, "a.txt", "1
", "first",
    );
    let remote = scratch("push-remote");
    git_in(&remote.0, &["init", "-q", "--bare", "-b", "main"]);
    git_in(
        &dir.0,
        &["remote", "add", "origin", remote.0.to_str().unwrap()],
    );
    within(&dir.0, || push("main", false, None).unwrap());
    let remote_head = run_in(&remote.0, &["rev-parse", "main"]);
    let local_head = run_in(&dir.0, &["rev-parse", "main"]);
    assert_eq!(remote_head, local_head);
}

/// Runs git in `dir` without touching the process working directory.
fn run_in(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}
