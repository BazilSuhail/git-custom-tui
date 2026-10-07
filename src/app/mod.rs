//! The interactive app: the screen router, the commit menu, and the undo action.

mod finalize;

use anyhow::{anyhow, bail, Result};

use crate::{
    accounts,
    commit::active_account,
    config, git,
    model::{initial_values, Config, StartScreen, Values},
    screens::{self, settings},
    tui::{input, mascot::Mood, screen},
};
use finalize::{finalize, Step};

/// Runs the router until the user quits or a commit finishes. Returns lines to print afterwards.
pub fn run_tui() -> Result<Vec<String>> {
    let mut config = config::load()?;
    let _terminal = screen::Guard::enter()?;
    // Built on the first visit to the commit menu, so Settings works outside a git repository.
    let mut commit: Option<CommitState> = None;
    let mut showing = config.start_screen;
    // Shown on Settings when the commit menu cannot open, e.g. outside a repository.
    let mut settings_notice: Option<String> = None;
    loop {
        screen::set_theme(config.theme);
        if showing == StartScreen::Settings {
            showing =
                match settings::settings_screen(&mut config, settings_notice.take().as_deref())? {
                    settings::Next::Commit => StartScreen::Main,
                    settings::Next::Accounts => {
                        // Save before propagating any error, so a Ctrl+C after a switch keeps the snapshot.
                        let result = screens::account::accounts_screen(&mut config);
                        config::save(&config)?;
                        result?;
                        StartScreen::Settings
                    }
                    settings::Next::Quit => return Ok(vec![]),
                };
            continue;
        }
        if commit.is_none() {
            match CommitState::load(&config) {
                Ok(state) => commit = Some(state),
                Err(error) => {
                    settings_notice = Some(error.to_string());
                    showing = StartScreen::Settings;
                    continue;
                }
            }
        }
        let state = commit.as_mut().expect("commit state was just loaded");
        // The header identity and file count may have changed while on Settings.
        state.refresh();
        match commit_screen(&mut config, state)? {
            Some(summary) => return Ok(summary),
            None => showing = StartScreen::Settings,
        }
    }
}

/// Undoes the last commit after a confirm. Returns the notice to show, or None when declined.
fn undo_last(values: &mut Values) -> Result<Option<String>> {
    if let Some(reason) = git::undo_blocker()? {
        return Ok(Some(reason));
    }
    let Some(last) = git::recent_commits(1)?.into_iter().next() else {
        return Ok(Some("There is no commit to undo".into()));
    };
    let context = [
        format!("Undo {}  {}?", last.hash, last.subject),
        "Its changes stay staged for the next commit.".into(),
    ];
    if !input::confirm(&context, "Undo it", false)? {
        return Ok(None);
    }
    let message = git::undo_last_commit()?;
    // Restore the message only into an empty field, so text the user typed is never lost.
    let restored = values.message.trim().is_empty();
    if restored {
        values.message = message;
    }
    Ok(Some(format!(
        "Undid {}. Changes are staged{}.",
        last.hash,
        if restored {
            "; its message is restored"
        } else {
            "; the undone message was not restored because the field is not empty. git reflog shows it"
        }
    )))
}

/// The commit menu's state. It outlives visits to Settings, so typed fields are kept.
struct CommitState {
    branch: String,
    values: Values,
    context: Vec<String>,
    index: usize,
    notice: Option<String>,
}

impl CommitState {
    /// Rebuilds the header from git, e.g. after the active account changed. Keeps the old header on error.
    fn refresh(&mut self) {
        if let Ok(status) = git::status_lines() {
            self.context = status_context(&self.branch, &status);
        }
    }

    fn load(config: &Config) -> Result<Self> {
        let branch =
            git::current_branch().map_err(|error| anyhow!("Not a git repository: {error:#}"))?;
        if branch == "HEAD" {
            bail!("HEAD is detached; check out a branch before committing");
        }
        let status = git::status_lines().map_err(|_| anyhow!("Not a git repository"))?;
        Ok(Self {
            values: initial_values(config.clone(), &branch),
            context: status_context(&branch, &status),
            branch,
            index: 0,
            notice: None,
        })
    }
}

/// Runs the commit menu. Some(summary) ends gct; None goes back to Settings.
fn commit_screen(config: &mut Config, state: &mut CommitState) -> Result<Option<Vec<String>>> {
    let CommitState {
        branch,
        values,
        context,
        index,
        notice,
    } = state;
    loop {
        screen::set_mood(if notice.is_some() {
            Mood::Error
        } else {
            Mood::Idle
        });
        let active = config
            .active_account
            .clone()
            .unwrap_or_else(|| "git default".into());
        screen::set_subtitle(false);
        let choice = screens::menu::menu(context, values, notice.take().as_deref(), index, &active);
        screen::set_subtitle(true);
        match choice?.as_str() {
            "back" => return Ok(None),
            "account" => {
                match screens::account::pick_account(
                    &config.accounts,
                    config.active_account.as_deref(),
                )? {
                    Some(screens::account::Pick::Account(label)) => {
                        if let Err(error) = accounts::activate(config, &label) {
                            *notice = Some(error.to_string());
                        } else {
                            config::save(config)?;
                        }
                    }
                    Some(screens::account::Pick::GitDefault) => {
                        accounts::deactivate(config)?;
                        config::save(config)?;
                    }
                    None => {}
                }
                // The account change alters the header's GitHub name.
                if let Ok(status) = git::status_lines() {
                    *context = status_context(branch, &status);
                }
            }
            "date" => values.date = input::masked("Commit date (YYYY-MM-DD):", &values.date, true)?,
            "time" => values.time = input::masked("Commit time (HH:MM:SS):", &values.time, false)?,
            "branch" => match screens::branch::pick_branch(&values.branch) {
                Ok(screens::branch::BranchPick::Branch(name)) => values.branch = name,
                Ok(screens::branch::BranchPick::Type) => {
                    values.branch = input::read_line("Branch to push:", &values.branch, false)?
                }
                Ok(screens::branch::BranchPick::Cancel) => {}
                Err(error) if input::is_cancel(&error) => return Err(error),
                Err(error) => *notice = Some(error.to_string()),
            },
            "message" => {
                values.message = input::read_line("Commit message:", &values.message, true)?
            }
            "editor" => match input::external_editor(&values.message) {
                Ok(message) => values.message = message,
                Err(error) if input::is_cancel(&error) => {}
                Err(error) => *notice = Some(error.to_string()),
            },
            "diff" => screens::diff::diff_screen()?,
            "undo" => match undo_last(values) {
                Ok(message) => {
                    *notice = message;
                    // The working-tree line changed, so rebuild the header.
                    if let Ok(status) = git::status_lines() {
                        *context = status_context(branch, &status);
                    }
                }
                Err(error) if input::is_cancel(&error) => return Err(error),
                Err(error) => *notice = Some(error.to_string()),
            },
            "presets" => {
                if let Some(preset) = screens::presets::presets_screen(config, values)? {
                    values.branch = preset.branch;
                    values.message = preset.message;
                }
            }
            "options" => input::options(values)?,
            "history" => screens::history::history()?,
            "tree" => {
                screens::working_tree::working_tree()?;
                // Files may have changed since startup, so refresh the header too.
                if let Ok(status) = git::status_lines() {
                    *context = status_context(branch, &status);
                }
            }
            "finalize" => match finalize(values, config, active_account(config))? {
                Step::Stay(message) => *notice = message,
                Step::Finish(summary) => return Ok(Some(summary)),
            },
            _ => unreachable!(),
        }
    }
}

fn status_context(branch: &str, status: &[String]) -> Vec<String> {
    let mut lines = vec![format!(
        "{} {}",
        screen::muted("Branch"),
        screen::accent(branch)
    )];
    let who = git::config::read().name.unwrap_or_else(|| "not set".into());
    lines.push(format!("{} {}", screen::muted("GitHub"), screen::tag(who)));
    // The file list lives in the working-tree view; selecting this line opens it.
    let tree = if status == ["(clean working tree)"] {
        "Working tree clean".to_string()
    } else {
        format!("Working tree: {} changes", status.len())
    };
    lines.push(format!(
        "{} {}",
        screen::tag(tree),
        screen::muted("(click to view)")
    ));
    lines
}
