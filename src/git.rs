use anyhow::{bail, Context, Result};
use std::process::{Command, Stdio};

pub fn run(args: &[&str]) -> Result<String> {
    run_env(args, &[])
}

fn run_env(args: &[&str], env: &[(&str, &str)]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .envs(env.iter().copied())
        .output()
        .with_context(|| format!("could not start git {}", args.join(" ")))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        bail!(
            "{}",
            if detail.is_empty() {
                "git command failed".to_string()
            } else {
                detail
            }
        );
    }
    // trim_end only: `status --short` lines start with a meaningful space (" M file").
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_string())
}

/// Works on a branch with no commits yet (symbolic-ref), and returns "HEAD" when detached.
pub fn current_branch() -> Result<String> {
    run(&["symbolic-ref", "--short", "-q", "HEAD"])
        .or_else(|_| run(&["rev-parse", "--abbrev-ref", "HEAD"]))
}

pub fn status_lines() -> Result<Vec<String>> {
    let status = run(&["status", "--short"])?;
    Ok(if status.is_empty() {
        vec!["(clean working tree)".into()]
    } else {
        status.lines().map(str::to_owned).collect()
    })
}

#[derive(Debug, Clone)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

/// True when the repo's own config sets `key`. `git config --get` exits 1 when unset.
pub fn has_local_config(key: &str) -> bool {
    run(&["config", "--local", "--get", key]).is_ok_and(|value| !value.is_empty())
}

pub fn commit(message: &str, date: &str, amend: bool, identity: Option<&Identity>) -> Result<()> {
    let args = if amend {
        vec!["commit", "--amend", "-m", message]
    } else {
        vec!["commit", "-m", message]
    };
    let mut env = vec![("GIT_AUTHOR_DATE", date), ("GIT_COMMITTER_DATE", date)];
    // Explicit identity beats repo-local user.name/user.email.
    if let Some(id) = identity {
        // Amend keeps the original author, as git's own --amend does; only the committer changes.
        if !amend {
            env.extend([
                ("GIT_AUTHOR_NAME", id.name.as_str()),
                ("GIT_AUTHOR_EMAIL", id.email.as_str()),
            ]);
        }
        env.extend([
            ("GIT_COMMITTER_NAME", id.name.as_str()),
            ("GIT_COMMITTER_EMAIL", id.email.as_str()),
        ]);
    }
    let output = Command::new("git")
        .args(args)
        .envs(env)
        .output()
        .context("could not start git commit")?;
    if !output.status.success() {
        // Hook and "nothing to commit" messages go to stdout, so fall back to it.
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        } else {
            stderr
        };
        bail!(
            "{}",
            if detail.is_empty() {
                "git commit failed".into()
            } else {
                detail
            }
        );
    }
    Ok(())
}

pub fn push(branch: &str, amend: bool, login: Option<&str>) -> Result<()> {
    // -c must come before the subcommand; it overrides a repo-local credential.username.
    let credential = login.map(|login| format!("credential.https://github.com.username={login}"));
    let mut args: Vec<&str> = Vec::new();
    if let Some(credential) = credential.as_deref() {
        args.extend(["-c", credential]);
    }
    // Limits on the transfer stop a stalled connection from hanging the TUI forever.
    args.extend([
        "-c",
        "http.lowSpeedLimit=1000",
        "-c",
        "http.lowSpeedTime=60",
    ]);
    args.push("push");
    if amend {
        args.push("--force-with-lease");
    }
    // An explicit refspec. The branch was checked by model::branch_problem, so it cannot be ":x" or "+x".
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    args.extend(["origin", refspec.as_str()]);
    // Never prompt on the terminal: the TUI is in raw mode, so a prompt would hang it.
    run_env(&args, &[("GIT_TERMINAL_PROMPT", "0")])?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Commit {
    pub hash: String,
    pub date: String,
    pub subject: String,
    pub refs: String,
}

pub fn recent_commits(limit: usize) -> Result<Vec<Commit>> {
    let limit = limit.to_string();
    let log = match run(&[
        "log",
        "-n",
        &limit,
        "--no-color",
        "--date=short",
        "--format=%h%x1f%ad%x1f%s%x1f%D",
    ]) {
        Ok(log) => log,
        // Fresh repo: git exits non-zero, which is not an error for the caller.
        Err(e) if e.to_string().contains("does not have any commits") => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    Ok(log
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\u{1f}').collect();
            match fields[..] {
                [hash, date, subject, refs] => Some(Commit {
                    hash: hash.to_string(),
                    date: date.to_string(),
                    subject: subject.to_string(),
                    refs: refs.to_string(),
                }),
                _ => None,
            }
        })
        .collect())
}

pub fn remote_branches() -> Result<Vec<String>> {
    // strip=2 drops "refs/remotes/", leaving "origin/main".
    let out = run(&["branch", "-r", "--no-color", "--format=%(refname:strip=2)"])?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|b| !b.is_empty() && !b.ends_with("/HEAD"))
        .map(str::to_owned)
        .collect())
}

pub fn upstream(branch: &str) -> Result<Option<String>> {
    let refname = format!("refs/heads/{branch}");
    let out = run(&["for-each-ref", "--format=%(upstream:short)", &refname])?;
    Ok(if out.is_empty() { None } else { Some(out) })
}

/// Git's empty tree for this repository's hash algorithm (SHA-1 or SHA-256), the base for a
/// repository with no commits yet. Hashing empty input as a tree gives that object's id.
fn empty_tree() -> Result<String> {
    let output = Command::new("git")
        .args(["hash-object", "-t", "tree", "--stdin"])
        .stdin(Stdio::null())
        .output()
        .context("could not start git hash-object")?;
    if !output.status.success() {
        bail!("could not find git's empty tree");
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// What the next commit will include: the diff against HEAD, with untracked files listed first.
/// `git add .` stages untracked files too, so they belong in the preview.
pub fn pending_changes() -> Result<Vec<String>> {
    let base = if run(&["rev-parse", "--verify", "-q", "HEAD"]).is_ok() {
        "HEAD".to_string()
    } else {
        empty_tree()?
    };
    // `git add .` stages only the current directory, so the preview is limited to it too.
    let diff = run(&[
        "-c",
        "core.quotepath=off",
        "diff",
        "--no-color",
        "--no-ext-diff",
        &base,
        "--",
        ".",
    ])?;
    // core.quotepath=off keeps non-ASCII file names readable instead of quoted.
    let untracked = run(&[
        "-c",
        "core.quotepath=off",
        "ls-files",
        "--others",
        "--exclude-standard",
    ])?;
    let mut lines: Vec<String> = untracked
        .lines()
        .map(|path| format!("new file (untracked): {path}"))
        .collect();
    if !lines.is_empty() && !diff.is_empty() {
        lines.push(String::new());
    }
    lines.extend(diff.lines().map(str::to_owned));
    Ok(lines)
}

/// Local branch names, for the branch picker.
pub fn local_branches() -> Result<Vec<String>> {
    let out = run(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Why the last commit cannot be undone, or None when it can. Every check happens here,
/// so no caller can skip one.
pub fn undo_blocker() -> Result<Option<String>> {
    if current_branch()? == "HEAD" {
        return Ok(Some("Undo needs a branch; HEAD is detached".into()));
    }
    if run(&["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return Ok(Some("There is no commit to undo".into()));
    }
    if run(&["rev-parse", "--verify", "-q", "HEAD~1"]).is_err() {
        return Ok(Some("The first commit cannot be undone here".into()));
    }
    // A soft reset would drop the second parent of a merge commit.
    if run(&["rev-parse", "--verify", "-q", "HEAD^2"]).is_ok() {
        return Ok(Some(
            "The last commit is a merge and cannot be undone here".into(),
        ));
    }
    for state in ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"] {
        if run(&["rev-parse", "--verify", "-q", state]).is_ok() {
            return Ok(Some(format!(
                "Finish or abort the {} in progress first",
                state_name(state)
            )));
        }
    }
    // Undoing a pushed commit would leave the remote and local history out of step.
    if !run(&["branch", "-r", "--contains", "HEAD", "--format=%(refname)"])?.is_empty() {
        return Ok(Some(
            "This commit is already on the remote; it cannot be undone here".into(),
        ));
    }
    Ok(None)
}

fn state_name(state: &str) -> &'static str {
    match state {
        "MERGE_HEAD" => "merge",
        "CHERRY_PICK_HEAD" => "cherry-pick",
        _ => "revert",
    }
}

/// Removes the last commit and keeps its changes staged. Returns the commit's message.
/// Checks `undo_blocker` itself, so no caller can skip the guards.
pub fn undo_last_commit() -> Result<String> {
    if let Some(reason) = undo_blocker()? {
        bail!("{reason}");
    }
    let message = run(&["log", "-1", "--format=%B"])?;
    run(&["reset", "--soft", "HEAD~1"])?;
    Ok(message)
}

pub fn version() -> Result<String> {
    run(&["--version"])
}

pub fn toplevel() -> Result<String> {
    run(&["rev-parse", "--show-toplevel"])
}

pub fn remotes() -> Result<Vec<String>> {
    Ok(run(&["remote"])?
        .lines()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(str::to_owned)
        .collect())
}

#[cfg(test)]
mod tests {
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
}
