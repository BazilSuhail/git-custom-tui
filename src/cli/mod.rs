//! Command-line entry: parses flags and chooses between the TUI and the flag-based commit.

mod agent;
mod direct;
#[cfg(test)]
mod tests;

use anyhow::{bail, Result};
use clap::Parser;
use std::io::{stdin, stdout, IsTerminal};

use crate::{accounts, config, screens, tui::screen};

#[derive(Parser, Debug)]
#[command(name = "gct", version, about = "Fast Git commit TUI")]
struct Args {
    /// Open the saved-accounts screen
    #[arg(long, conflicts_with = "clear_config")]
    account: bool,
    /// Delete the saved configuration file
    #[arg(long)]
    clear_config: bool,
    /// Print a usage guide for AI agents and exit
    #[arg(long)]
    agent: bool,
    /// Write GCT.md (agent rules for this CLI) into the current directory and exit
    #[arg(long = "init-agent")]
    init_agent: bool,
    /// Commit date YYYY-MM-DD (YYYY:MM:DD also works); default today. Any of -d/-t/-b/-m/-ml skips the TUI
    #[arg(short = 'd', long)]
    date: Option<String>,
    /// Commit time HH:MM:SS; default now
    #[arg(short = 't', long)]
    time: Option<String>,
    /// Branch to push to; default the current branch
    #[arg(short = 'b', long)]
    branch: Option<String>,
    /// One-line commit message (required without the TUI)
    #[arg(short = 'm', long)]
    message: Option<String>,
    /// Description as bullets: -ml "- first item - second item"
    #[arg(long = "ml", allow_hyphen_values = true)]
    ml: Option<String>,
    /// Also push to origin/<branch> after committing (default: local commit only)
    #[arg(long)]
    push: bool,
}

/// `-ml` is one letter per clap short flag, so it would parse as `-m l`; rewrite it to `--ml`.
/// args_os: std::env::args panics on arguments that are not valid Unicode.
pub fn normalize_args<I, T>(args: I) -> Vec<std::ffi::OsString>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString>,
{
    args.into_iter()
        .map(|arg| {
            let arg: std::ffi::OsString = arg.into();
            if arg == "-ml" {
                "--ml".into()
            } else {
                arg
            }
        })
        .collect()
}

/// Runs the requested mode and returns the lines to print after the terminal is restored.
pub fn run() -> Result<Vec<String>> {
    let args = Args::parse_from(normalize_args(std::env::args_os()));
    if args.agent {
        return Ok(vec![agent::AGENT_GUIDE.into()]);
    }
    if args.init_agent {
        return Ok(vec![agent::init_agent_file()?]);
    }
    if args.clear_config {
        // Restore the global identity first: clearing the config deletes the only snapshot.
        // A corrupt file cannot be read, so clear it anyway, as asked, and say what to check.
        match config::load() {
            Ok(mut saved) => accounts::deactivate(&mut saved)?,
            Err(error) => eprintln!(
                "warning: the saved config could not be read ({error:#}); check your global git user.name and user.email"
            ),
        }
        config::clear()?;
        return Ok(vec!["Saved configuration cleared.".into()]);
    }
    if args.date.is_some()
        || args.time.is_some()
        || args.branch.is_some()
        || args.message.is_some()
        || args.ml.is_some()
        || args.push
    {
        return direct::direct_commit(args);
    }
    if !stdin().is_terminal() || !stdout().is_terminal() {
        bail!("gct needs an interactive terminal; run it directly in a shell");
    }
    if args.account {
        let _terminal = screen::Guard::enter()?;
        let mut config = config::load()?;
        // Save before propagating any error, so a Ctrl+C after a switch keeps the snapshot.
        let result = screens::account::accounts_screen(&mut config);
        config::save(&config)?;
        result?;
        return Ok(vec![]);
    }
    crate::app::run_tui()
}
