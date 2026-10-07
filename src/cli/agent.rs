//! Agent-facing output: the usage guide printed by `--agent`, and the GCT.md file `--init-agent` writes.

use anyhow::{anyhow, Context, Result};

pub(super) const AGENT_GUIDE: &str = r#"gct - commit with a custom date/time. Run inside a git repo.
It runs `git add .` (stages everything) and commits. With --push it also pushes to origin/<branch>.

Command format:
  gct -d YYYY-MM-DD -t HH:MM:SS -b <branch> -m "<type>: <one-line summary>" -ml "- <item> - <item>" [--push]

Flags:
  -d   commit date YYYY-MM-DD (default: today)
  -t   commit time HH:MM:SS, 24h (default: now)
  -b   branch to push to (default: current branch)
  -m   one-line commit message (required)
  -ml  optional description; each item becomes a bullet
  --push  push after committing (without it the commit stays local)

Example:
  gct -d 2026-05-05 -t 15:45:15 -b main -m "feat: add auth" -ml "- integrate login - integrate register"
Produces the commit message:
  feat: add auth

  - integrate login
  - integrate register

Rules: quote -m and -ml values. In -ml, separate items with " - " (space, dash, space).
Text inside an item may then contain flags like -d or --agent and words like log-in.
Short form "-one -two" also works, but splits at every " -", so avoid it when items mention flags.
Without any of these flags, gct opens its TUI."#;

/// The rules file `--init-agent` writes. Kept as a markdown file so it is easy to review.
pub(super) const AGENT_MD: &str = include_str!("../../assets/gct-rules.md");

/// Writes GCT.md into the current directory. Refuses to overwrite: `create_new` is atomic,
/// so two runs cannot race each other into clobbering the file.
pub(super) fn init_agent_file() -> Result<String> {
    use std::io::{ErrorKind, Write};
    let path = std::env::current_dir()
        .context("could not read the current directory")?
        .join("GCT.md");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => anyhow!(
                "{} already exists; rename or delete it, then run this again",
                path.display()
            ),
            _ => anyhow!("could not write {}: {error}", path.display()),
        })?;
    file.write_all(AGENT_MD.as_bytes())
        .with_context(|| format!("could not write {}", path.display()))?;
    Ok(format!(
        "Wrote {}. Agents read it only if told to: add the line `@GCT.md` to CLAUDE.md or AGENTS.md.",
        path.display()
    ))
}
