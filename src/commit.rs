//! Helpers shared by the TUI commit flow and the flag-based commit.

use crate::{
    accounts, git,
    model::{Config, Values},
};

/// The config to save after a commit: the same accounts, with this commit's last-used fields.
pub fn remember(config: &Config, date: &str, values: &Values) -> Config {
    Config {
        last_date: date.into(),
        last_branch: values.branch.clone(),
        last_message: values.message.clone(),
        ..config.clone()
    }
}

pub fn active_account(config: &Config) -> Option<&accounts::Account> {
    config
        .active_account
        .as_deref()
        .and_then(|label| config.accounts.iter().find(|a| a.label == label))
}

/// With no active account, both stay None and git uses its own config as before.
pub fn identity_and_login(
    account: Option<&accounts::Account>,
) -> (Option<git::Identity>, Option<&str>) {
    let identity = account.map(|a| git::Identity {
        name: if a.name.trim().is_empty() {
            a.github_username.clone()
        } else {
            a.name.clone()
        },
        email: a.email.clone(),
    });
    let login = account
        .map(|a| a.github_username.as_str())
        .filter(|login| !login.is_empty());
    (identity, login)
}
