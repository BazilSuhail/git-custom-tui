mod accounts;
mod config;
mod git;
mod gitconfig;
mod input;
mod mascot;
mod model;
mod screen;
mod screens;
mod utils;

use anyhow::{anyhow, bail, Context, Result};
use clap::Parser;
use mascot::Mood;
use model::{first_problem, initial_values, Config, StartScreen, Values};
use screens::settings;
use std::io::{stdin, stdout, IsTerminal};
use utils::text::preview;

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

const AGENT_GUIDE: &str = r#"gct - commit with a custom date/time. Run inside a git repo.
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

/// What the menu does after a finalize attempt.
enum Step {
    /// Stay in the menu, optionally explaining why the commit did not run.
    Stay(Option<String>),
    /// Leave the TUI and print these lines to the normal terminal.
    Finish(Vec<String>),
}

fn run() -> Result<Vec<String>> {
    // clap short flags are one letter, so `-ml` would parse as `-m l`; rewrite it to `--ml`.
    let args = Args::parse_from(
        // args_os: std::env::args panics on arguments that are not valid Unicode.
        std::env::args_os().map(|arg| if arg == "-ml" { "--ml".into() } else { arg }),
    );
    if args.agent {
        return Ok(vec![AGENT_GUIDE.into()]);
    }
    if args.init_agent {
        return Ok(vec![init_agent_file()?]);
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
        return direct_commit(args);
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

    let mut config = config::load()?;
    let _terminal = screen::Guard::enter()?;
    // Built on the first visit to the commit menu, so Settings works outside a git repository.
    let mut commit: Option<CommitState> = None;
    let mut showing = config.start_screen;
    // Shown on Settings when the commit menu cannot open, e.g. outside a repository.
    let mut settings_notice: Option<String> = None;
    loop {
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
            "history" => input::history()?,
            "tree" => {
                input::working_tree()?;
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
    let who = gitconfig::read().name.unwrap_or_else(|| "not set".into());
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

/// Runs a blocking git step on a thread while an animated spinner frame redraws.
fn working<T: Send>(message: impl AsRef<str>, job: impl FnOnce() -> Result<T> + Send) -> Result<T> {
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

/// The config to save after a commit: the same accounts, with this commit's last-used fields.
fn remember(config: &Config, date: &str, values: &Values) -> Config {
    Config {
        last_date: date.into(),
        last_branch: values.branch.clone(),
        last_message: values.message.clone(),
        ..config.clone()
    }
}

fn active_account(config: &Config) -> Option<&accounts::Account> {
    config
        .active_account
        .as_deref()
        .and_then(|label| config.accounts.iter().find(|a| a.label == label))
}

/// With no active account, both stay None and git uses its own config as before.
fn identity_and_login(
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

/// The rules file `--init-agent` writes. Kept as a markdown file so it is easy to review.
const AGENT_MD: &str = include_str!("GCT.template.md");

/// Writes GCT.md into the current directory. Refuses to overwrite: `create_new` is atomic,
/// so two runs cannot race each other into clobbering the file.
fn init_agent_file() -> Result<String> {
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

/// Commits from flags without the TUI, so scripts and agents can run gct.
fn direct_commit(args: Args) -> Result<Vec<String>> {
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

    git::run(&["add", "."]).context("Staging all files failed")?;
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

fn finalize(values: &Values, config: &Config, account: Option<&accounts::Account>) -> Result<Step> {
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
    let committed = working("Staging all files...", || {
        git::run(&["add", "."]).context("Staging all files failed")
    })
    .and_then(|_| {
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

fn main() {
    // Restore the terminal before the panic message prints, so it is not lost on the alternate screen.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        screen::restore();
        default_hook(info);
    }));

    match run() {
        Ok(summary) => {
            for line in summary {
                println!("{line}");
            }
        }
        Err(error) if input::is_cancel(&error) => {
            println!("Cancelled.");
            std::process::exit(130);
        }
        Err(error) => {
            eprintln!("Error: {error:#}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod agent_file_tests {
    use super::*;
    use clap::CommandFactory;

    /// Flags the rules file mentions only to say they do not exist.
    const NOT_FLAGS: &[&str] = &["--amend", "--dry-run"];

    #[test]
    fn every_flag_named_in_the_rules_file_exists() {
        let known: Vec<String> = Args::command()
            .get_arguments()
            .filter_map(|arg| arg.get_long().map(|long| format!("--{long}")))
            .collect();
        for token in AGENT_MD.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
            // "--name" with a letter after the dashes; markdown rules like "---" do not count.
            let is_flag = token.starts_with("--")
                && token.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic);
            if !is_flag {
                continue;
            }
            // The rules file names these only to say they do not exist; they must stay absent.
            if NOT_FLAGS.contains(&token) {
                assert!(
                    !known.iter().any(|k| k == token),
                    "{token} is listed as absent but gct has it"
                );
            } else {
                assert!(
                    known.iter().any(|k| k == token),
                    "{token} is in GCT.md but gct has no such flag"
                );
            }
        }
    }
}
