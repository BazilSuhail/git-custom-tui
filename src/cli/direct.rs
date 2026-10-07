//! The flag-based commit: no TUI, for scripts and agents.

use anyhow::{anyhow, bail, Context, Result};

use super::Args;
use crate::{
    accounts,
    commit::{active_account, identity_and_login, remember},
    config, git,
    model::{self, first_problem, Values},
};

/// Commits from flags without the TUI, so scripts and agents can run gct.
pub(super) fn direct_commit(args: Args) -> Result<Vec<String>> {
    let branch =
        git::current_branch().map_err(|error| anyhow!("Not a git repository: {error:#}"))?;
    // A detached commit would not be on the branch that gets pushed, same rule as the TUI.
    if branch == "HEAD" {
        bail!("HEAD is detached; check out a branch before committing");
    }
    let now = chrono::Local::now();
    let values = Values {
        date: args.date.map_or_else(
            || now.format("%Y-%m-%d").to_string(),
            |d| d.replace(':', "-"),
        ),
        time: args
            .time
            .unwrap_or_else(|| now.format("%H:%M:%S").to_string()),
        branch: args.branch.unwrap_or(branch),
        message: match (args.message, args.ml) {
            (Some(m), Some(list)) => model::with_bullets(&m, &list),
            (Some(m), None) => m.trim().into(),
            (None, _) => bail!("-m <message> is required (run `gct --agent` for the format)"),
        },
        amend: false,
        dry_run: false,
    };
    if let Some(problem) = first_problem(&values) {
        bail!("{problem}");
    }
    let config = config::load()?;
    let account = active_account(&config);
    // Check the push login before committing, so a wrong token never leaves a commit behind.
    if let (Some(account), true) = (account, args.push) {
        accounts::verify_login(&account.github_username).context("Not committed")?;
    }
    let (identity, login) = identity_and_login(account);
    let date = format!("{} {}", values.date, values.time);

    git::stage_all()?;
    git::commit(&values.message, &date, false, identity.as_ref())?;
    // Best effort, as in the TUI: a failed save must not skip the push of a commit that exists.
    config::save(&remember(&config, &date, &values)).ok();
    if !args.push {
        return Ok(vec![format!(
            "Done. commit ({date}) -> local only (add --push to push)"
        )]);
    }
    git::push(&values.branch, false, login).context("Committed locally, but push failed")?;
    Ok(vec![format!(
        "Done. commit ({date}) -> push origin/{}",
        values.branch
    )])
}
