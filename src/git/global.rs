//! Git calls that touch the user's global config and Git Credential Manager.

use anyhow::{bail, Context, Result};
use std::io::Write;
use std::process::{Command, ExitStatus, Stdio};

/// Value of a global key. Ok(None) only for a missing key (exit 1). Any other failure is an error,
/// so a snapshot never records a value that was only unreadable.
pub fn get(key: &str) -> Result<Option<String>> {
    let output = Command::new("git")
        .args(["config", "--global", "--get", key])
        .output()
        .with_context(|| format!("could not read {key}"))?;
    match output.status.code() {
        Some(0) => {
            let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Ok((!value.is_empty()).then_some(value))
        }
        Some(1) => Ok(None),
        _ => bail!("could not read {key}"),
    }
}

pub fn set(key: &str, value: &str) -> Result<()> {
    let status = Command::new("git")
        .args(["config", "--global", key, value])
        .status()
        .with_context(|| format!("could not set {key}"))?;
    if !status.success() {
        bail!("could not set {key}");
    }
    Ok(())
}

/// Puts a key back as it was: `Some` replaces every value, `None` removes the key.
pub fn restore(key: &str, value: Option<&str>) -> Result<()> {
    match value {
        Some(value) => {
            // --replace-all so keys that hold several values restore cleanly.
            let status = Command::new("git")
                .args(["config", "--global", "--replace-all", key, value])
                .status()
                .with_context(|| format!("could not set {key}"))?;
            if !status.success() {
                bail!("could not set {key}");
            }
            Ok(())
        }
        None => {
            let status = Command::new("git")
                .args(["config", "--global", "--unset", key])
                .status()
                .with_context(|| format!("could not unset {key}"))?;
            // Exit code 5 means the key was already unset.
            if status.success() || status.code() == Some(5) {
                Ok(())
            } else {
                bail!("could not unset {key}")
            }
        }
    }
}

/// GitHub usernames that Git Credential Manager has a saved login for. Empty if it cannot run.
pub fn stored_logins() -> Vec<String> {
    Command::new("git")
        .args(["credential-manager", "github", "list"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Runs Credential Manager's GitHub login with the given extra arguments. Opens a browser.
pub fn browser_login(extra: &[&str]) -> Result<ExitStatus> {
    Command::new("git")
        .args(["credential-manager", "github", "login"])
        .args(extra)
        .arg("--browser")
        .status()
        .context("could not start Git Credential Manager")
}

/// The password Credential Manager holds for `username`, or None when there is none.
/// The caller must check the username first. Never put the result in an error or a log.
pub fn saved_password(username: &str) -> Result<Option<String>> {
    let mut child = Command::new("git")
        .args(["credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("could not start git credential")?;
    let request = format!("protocol=https\nhost=github.com\nusername={username}\n\n");
    // Dropping the handle after the write closes stdin, which tells git the request is complete.
    child
        .stdin
        .take()
        .context("could not reach git credential")?
        .write_all(request.as_bytes())
        .context("could not reach git credential")?;
    let output = child
        .wait_with_output()
        .context("could not read git credential")?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("password="))
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty()))
}
