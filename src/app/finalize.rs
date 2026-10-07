//! The finalize step: confirm, stage, commit, optionally push. Also runs blocking git work with a spinner.

use anyhow::{anyhow, Result};

use crate::{
    accounts,
    commit::{identity_and_login, remember},
    config, git,
    model::{first_problem, Config, Values},
    tui::{input, mascot::Mood, screen},
    utils::text::preview,
};

/// What the menu does after a finalize attempt.
pub(super) enum Step {
    /// Stay in the menu, optionally explaining why the commit did not run.
    Stay(Option<String>),
    /// Leave the TUI and print these lines to the normal terminal.
    Finish(Vec<String>),
}

/// Runs a blocking git step on a thread while an animated spinner frame redraws.
pub(super) fn working<T: Send>(
    message: impl AsRef<str>,
    job: impl FnOnce() -> Result<T> + Send,
) -> Result<T> {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    screen::set_mood(Mood::Thinking);
    std::thread::scope(|scope| {
        let handle = scope.spawn(job);
        let mut tick = 0;
        while !handle.is_finished() {
            let line = format!("{} {}", FRAMES[tick % FRAMES.len()], message.as_ref());
            screen::draw(&[screen::accent(line)], "Please wait...", None)?;
            tick += 1;
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        handle.join().map_err(|_| anyhow!("git step panicked"))?
    })
}

pub(super) fn finalize(
    values: &Values,
    config: &Config,
    account: Option<&accounts::Account>,
) -> Result<Step> {
    if let Some(problem) = first_problem(values) {
        return Ok(Step::Stay(Some(problem.into())));
    }
    // Check the push login before committing, so a wrong token never leaves a commit behind.
    if let Some(account) = account {
        if let Err(error) = accounts::verify_login(&account.github_username) {
            return Ok(Step::Stay(Some(format!("Not committed: {error}"))));
        }
    }

    let (identity, login) = identity_and_login(account);

    let date = format!("{} {}", values.date, values.time);
    let mut summary = vec![
        screen::accent("Final summary"),
        format!("  Date:   {date}"),
        format!("  Branch: {}", values.branch),
        format!("  Msg:    {}", preview(&values.message, 60)),
    ];
    if values.amend {
        summary.push("  Mode:   amend last commit".into());
        if let Some(id) = &identity {
            summary.push(format!(
                "  Mode:   amend keeps the original author; committer is {}",
                id.name
            ));
        }
    }
    if values.dry_run {
        summary.push("  Mode:   dry run".into());
    }
    if identity.is_some() {
        let mut keys = vec!["user.name", "user.email"];
        if login.is_some() {
            keys.push("credential.https://github.com.username");
        }
        for key in keys {
            if git::has_local_config(key) {
                summary.push(screen::warning(format!(
                    "This repo sets its own {key}; gct overrides it for this commit."
                )));
            }
        }
    }
    if !input::confirm(&summary, "Proceed with these actions?", true)? {
        return Ok(Step::Stay(None));
    }

    if values.dry_run {
        let command = if values.amend {
            "commit --amend"
        } else {
            "commit"
        };
        return Ok(Step::Finish(vec![
            "Dry run - commands that would be executed:".into(),
            "  git add .".into(),
            format!(
                "  git {command} -m {:?} (author/committer date: {date})",
                values.message
            ),
            format!("  git push origin {}", values.branch),
        ]));
    }

    // A failed stage or commit keeps the form open so the message or date can be fixed.
    let committed = working("Staging all files...", git::stage_all).and_then(|_| {
        working("Creating commit...", || {
            git::commit(&values.message, &date, values.amend, identity.as_ref())
        })
    });
    if let Err(error) = committed {
        return Ok(Step::Stay(Some(format!("{error:#}"))));
    }
    // Best effort: the commit exists, so a failed save of the last-used fields must not stop the push.
    config::save(&remember(config, &date, values)).ok();

    screen::set_mood(Mood::Happy);
    // Ctrl+C at the push question means "keep the local commit", not an error.
    let push = match input::confirm(
        &[screen::success("Commit created.")],
        "Push to GitHub?",
        true,
    ) {
        Ok(answer) => answer,
        Err(error) if input::is_cancel(&error) => false,
        Err(error) => return Err(error),
    };
    let outcome = if push {
        let pushed = working(format!("Pushing to origin/{}...", values.branch), || {
            git::push(&values.branch, values.amend, login)
        });
        match pushed {
            Ok(()) => format!("Done. commit -> push origin/{}", values.branch),
            // The commit is already safe locally; say so, and show git's reason.
            Err(error) => format!("Committed locally, but push failed: {error:#}"),
        }
    } else {
        "Done. commit -> local only (no push)".to_string()
    };
    screen::set_mood(Mood::Happy);
    input::wait_key(&[screen::success(&outcome)], "Press any key to exit")?;
    Ok(Step::Finish(vec![outcome]))
}
