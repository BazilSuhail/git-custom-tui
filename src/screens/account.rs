use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    accounts::{self, Account},
    model::Config,
    screens::menu::styled_menu_line,
    tui::input::{confirm, is_interrupt, read_key, read_line, text_input, wait_key, CANCELLED},
    tui::screen,
    utils::list::window_start,
};

const PICK_HINT: &str = "Up/Down or W/S move  ·  Enter select  ·  Esc/Q cancel  ·  Ctrl+C quit";
const ACCOUNTS_HINT: &str = "Up/Down or W/S move  ·  Enter/Space set active  ·  A add  ·  E edit  ·  D delete  ·  L sign in  ·  R refresh  ·  Esc/Q back  ·  Ctrl+C quit";

#[derive(Debug, PartialEq)]
pub enum Pick {
    Account(String),
    GitDefault,
}

/// Account chooser: "git default" first, then one row per account. Esc/Q gives None.
pub fn pick_account(accounts: &[Account], active: Option<&str>) -> Result<Option<Pick>> {
    let mut index = 0usize;
    let logins = accounts::stored_logins();
    loop {
        let mut body = vec![screen::accent("SELECT ACCOUNT"), String::new()];
        let rows = account_rows(accounts, active, &logins, index);
        let visible = screen::body_rows().saturating_sub(body.len() + 3);
        let start = window_start(index, rows.len(), visible);
        body.extend(rows.into_iter().skip(start).take(visible));
        if accounts.is_empty() {
            body.push(String::new());
            body.push(screen::muted(
                "No accounts yet. Use gct --account to add one.",
            ));
        }
        screen::draw(&body, PICK_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        let count = accounts.len() + 1;
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => index = (index + count - 1) % count,
            KeyCode::Down | KeyCode::Char('s' | 'S') => index = (index + 1) % count,
            KeyCode::Enter | KeyCode::Char(' ') => {
                return Ok(Some(if index == 0 {
                    Pick::GitDefault
                } else {
                    Pick::Account(accounts[index - 1].label.clone())
                }))
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(None),
            _ => {}
        }
    }
}

/// Account manager: set active, add, edit, refresh, sign in, delete. Failures show in the body instead of exiting.
pub fn accounts_screen(config: &mut Config) -> Result<()> {
    let mut index = 0usize;
    let mut notice: Option<String> = None;
    let mut logins = accounts::stored_logins();
    loop {
        // Deleting the last account can leave the index past the end.
        index = index.min(config.accounts.len());
        let mut body = vec![
            screen::accent("ACCOUNTS"),
            format!(
                "Active in git: {}",
                identity_text(&crate::git::config::read())
            ),
            screen::muted("Press A to add a GitHub account; a browser window opens to sign in."),
            String::new(),
        ];
        if let Some(message) = &notice {
            body.push(screen::danger(message));
            body.push(String::new());
        }
        let rows = account_rows(
            &config.accounts,
            config.active_account.as_deref(),
            &logins,
            index,
        );
        let visible = screen::body_rows().saturating_sub(body.len() + 3);
        let start = window_start(index, rows.len(), visible);
        body.extend(rows.into_iter().skip(start).take(visible));
        if config.accounts.is_empty() {
            body.push(String::new());
            body.push(screen::muted(
                "No accounts yet. Press A, give it a label, and sign in with GitHub.",
            ));
        }
        screen::draw(&body, ACCOUNTS_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        notice = None;
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        let count = config.accounts.len() + 1;
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => index = (index + count - 1) % count,
            KeyCode::Down | KeyCode::Char('s' | 'S') => index = (index + 1) % count,
            KeyCode::Enter | KeyCode::Char(' ') => {
                let result = if index == 0 {
                    accounts::deactivate(config)
                } else {
                    let label = config.accounts[index - 1].label.clone();
                    accounts::activate(config, &label)
                };
                if let Err(error) = result {
                    notice = Some(error.to_string());
                }
            }
            KeyCode::Char('a' | 'A') => {
                notice = Some(match add_form(&config.accounts)? {
                    Some(label) => {
                        let mut username = String::new();
                        if ask("GitHub username:", &mut username)? {
                            match suspended(|| accounts::sign_in_new(&label, &username))? {
                                Ok(account) => {
                                    let message = format!(
                                        "Added {label}, signed in to GitHub as @{}",
                                        account.github_username
                                    );
                                    config.accounts.push(account);
                                    index = config.accounts.len();
                                    message
                                }
                                Err(error) => error.to_string(),
                            }
                        } else {
                            "Cancelled, no account saved".into()
                        }
                    }
                    None => "Cancelled, no account saved".into(),
                });
                logins = accounts::stored_logins();
            }
            KeyCode::Char('l' | 'L') if index > 0 => {
                notice = Some(
                    update_account(config, index - 1, true)
                        .unwrap_or_else(|error| error.to_string()),
                );
                logins = accounts::stored_logins();
            }
            KeyCode::Char('r' | 'R') if index > 0 => {
                notice = Some(
                    update_account(config, index - 1, false)
                        .unwrap_or_else(|error| error.to_string()),
                );
                logins = accounts::stored_logins();
            }
            KeyCode::Char('e' | 'E') if index > 0 => {
                notice = Some(match edit_form(&config.accounts, index - 1)? {
                    Some(edited) => {
                        let label = edited.label.clone();
                        let old = config.accounts[index - 1].clone();
                        let old_active = config.active_account.clone();
                        match replace_account(config, index - 1, edited) {
                            Ok(()) => format!("Saved {label}"),
                            Err(error) => {
                                // Activation failed, so the edit must not stay saved.
                                config.accounts[index - 1] = old;
                                config.active_account = old_active;
                                error.to_string()
                            }
                        }
                    }
                    None => "Cancelled, account unchanged".into(),
                });
            }
            KeyCode::Char('d' | 'D') if index > 0 => {
                let label = config.accounts[index - 1].label.clone();
                let prompt = format!(
                    "Delete account '{label}'? Its GitHub sign-in stays saved in Git Credential Manager."
                );
                if confirm(&[], &prompt, false)? {
                    let was_active = config.active_account.as_deref() == Some(label.as_str());
                    let deactivated = if was_active {
                        accounts::deactivate(config)
                    } else {
                        Ok(())
                    };
                    match deactivated {
                        Ok(()) => {
                            config.accounts.remove(index - 1);
                        }
                        Err(error) => notice = Some(error.to_string()),
                    }
                }
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(()),
            _ => {}
        }
    }
}

/// Runs `work` with the TUI suspended, so the browser or Credential Manager can use the terminal.
/// The outer error is a failed resume; the inner one is `work`'s own result.
fn suspended<T>(work: impl FnOnce() -> Result<T>) -> Result<Result<T>> {
    screen::suspend();
    let result = work();
    screen::resume()?;
    Ok(result)
}

/// Re-fetches name and email from GitHub for the account at `position`, signing in first when asked.
fn update_account(config: &mut Config, position: usize, sign_in: bool) -> Result<String> {
    let account = config.accounts[position].clone();
    let username = account.github_username.clone();
    let fresh = suspended(|| {
        if sign_in {
            accounts::login(&username)?;
        }
        let mut fresh = account;
        accounts::refresh(&mut fresh)?;
        Ok(fresh)
    })??;
    let label = fresh.label.clone();
    replace_account(config, position, fresh)?;
    Ok(if sign_in {
        format!("Signed in to GitHub as @{username}, {label} updated")
    } else {
        format!("Refreshed {label} from GitHub")
    })
}

/// Stores `account` at `position`. When it is the active one, git is re-pointed at the new values.
fn replace_account(config: &mut Config, position: usize, account: Account) -> Result<()> {
    let was_active =
        config.active_account.as_deref() == Some(config.accounts[position].label.as_str());
    let label = account.label.clone();
    let old_label = config.accounts[position].label.clone();
    let old = std::mem::replace(&mut config.accounts[position], account);
    if was_active {
        config.active_account = Some(label.clone());
        if let Err(error) = accounts::activate(config, &label) {
            // The switch failed, so keep the old values rather than the unapplied new ones.
            config.accounts[position] = old;
            config.active_account = Some(old_label);
            return Err(error);
        }
    }
    Ok(())
}

/// "Name <email>", the email alone without a name, or "not set" when git has neither.
fn identity_text(identity: &crate::git::config::Identity) -> String {
    match (identity.name.as_deref(), identity.email.as_deref()) {
        (Some(name), Some(email)) => format!("{name} <{email}>"),
        (Some(name), None) => name.into(),
        (None, Some(email)) => email.into(),
        (None, None) => "not set".into(),
    }
}

/// "git default" row then the accounts, with the active one marked and its sign-in state shown.
fn account_rows(
    accounts: &[Account],
    active: Option<&str>,
    logins: &[String],
    index: usize,
) -> Vec<String> {
    let mut rows = vec![styled_menu_line(
        index == 0,
        &marked("git default", active.is_none()),
    )];
    for (position, account) in accounts.iter().enumerate() {
        let is_active = active == Some(account.label.as_str());
        let signed_in = logins
            .iter()
            .any(|login| login.eq_ignore_ascii_case(&account.github_username));
        rows.push(styled_menu_line(
            index == position + 1,
            &account_line(account, is_active, signed_in),
        ));
    }
    rows
}

/// One account: label, display name (the email when no name is saved), email, @username, sign-in state.
fn account_line(account: &Account, active: bool, signed_in: bool) -> String {
    let mut parts = vec![format!("{:<10}", account.label)];
    if account.name.trim().is_empty() {
        parts.push(account.email.clone());
    } else {
        parts.push(account.name.clone());
        parts.push(format!("<{}>", account.email));
    }
    parts.push(format!("@{}", account.github_username));
    parts.push(
        if signed_in {
            "[signed in]"
        } else {
            "[not signed in]"
        }
        .into(),
    );
    if active {
        parts.push("(active)".into());
    }
    parts.join("  ")
}

fn marked(text: &str, active: bool) -> String {
    if active {
        format!("{text}  (active)")
    } else {
        text.into()
    }
}

/// Asks one value. Returns false when it came back empty, which only happens when Esc is pressed on an empty prompt.
fn ask(prompt: &str, value: &mut String) -> Result<bool> {
    let answer = read_line(prompt, value.as_str(), false)?;
    let filled = !answer.is_empty();
    *value = answer;
    Ok(filled)
}

/// Label for a new account, pre-filled with the next free "account N". None on cancel.
fn add_form(accounts: &[Account]) -> Result<Option<String>> {
    let mut label = (1..)
        .map(|number| format!("account {number}"))
        .find(|label| !accounts.iter().any(|account| account.label == *label))
        .unwrap_or_default();
    loop {
        if !ask("Label (short name, e.g. work):", &mut label)? {
            return Ok(None);
        }
        if accounts.iter().any(|account| account.label == label) {
            wait_key(
                &[screen::danger(format!("label {label} is already used"))],
                "Press any key to fix the label",
            )?;
            continue;
        }
        return Ok(Some(label));
    }
}

/// Label and display name for the account at `position`. Name and email come from GitHub, so only these two change.
fn edit_form(accounts: &[Account], position: usize) -> Result<Option<Account>> {
    let mut candidate = accounts[position].clone();
    loop {
        if !ask("Label (short name, e.g. work):", &mut candidate.label)? {
            return Ok(None);
        }
        candidate.name = text_input(
            "Display name (blank shows the email):",
            &candidate.name,
            false,
            true,
        )?;
        let others: Vec<Account> = accounts
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != position)
            .map(|(_, account)| account.clone())
            .collect();
        match accounts::problem(&candidate, &others) {
            None => return Ok(Some(candidate)),
            Some(message) => wait_key(
                &[screen::danger(message)],
                "Press any key to fix the values",
            )?,
        }
    }
}
