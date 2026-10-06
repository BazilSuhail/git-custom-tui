use anyhow::Result;

use crate::{config, git, gitconfig, model::Config, screen, screens::viewer};

/// Read-only facts for support and bug reports. Each value that needs git or the disk shows
/// "unavailable" with the reason, instead of failing the screen.
pub fn about_screen(config: &Config) -> Result<()> {
    let identity = gitconfig::read();
    let rows = vec![
        row("gct", format!("v{}", env!("CARGO_PKG_VERSION"))),
        row("git", or_unavailable(git::version())),
        row(
            "config file",
            or_unavailable(config::path().map(|path| path.display().to_string())),
        ),
        row("repository", or_unavailable(git::toplevel())),
        row("branch", or_unavailable(git::current_branch())),
        row(
            "remotes",
            or_unavailable(git::remotes().map(|r| join_or(&r, "none"))),
        ),
        row(
            "git name",
            identity.name.unwrap_or_else(|| "not set".into()),
        ),
        row(
            "git email",
            identity.email.unwrap_or_else(|| "not set".into()),
        ),
        row(
            "active account",
            config
                .active_account
                .clone()
                .unwrap_or_else(|| "git default".into()),
        ),
        row("accounts", config.accounts.len().to_string()),
        row("presets", config.presets.len().to_string()),
        row(
            "start screen",
            match config.start_screen {
                crate::model::StartScreen::Settings => "Settings".into(),
                crate::model::StartScreen::Main => "Commit menu".into(),
            },
        ),
    ];
    viewer::scroll(screen::accent("ABOUT AND DIAGNOSTICS"), &rows)
}

fn row(label: &str, value: String) -> String {
    format!("{}  {value}", screen::muted(format!("{label:<15}")))
}

fn or_unavailable(result: Result<String>) -> String {
    match result {
        Ok(value) => value,
        Err(error) => screen::warning(format!("unavailable ({error:#})")),
    }
}

fn join_or(items: &[String], empty: &str) -> String {
    if items.is_empty() {
        empty.to_string()
    } else {
        items.join(", ")
    }
}
