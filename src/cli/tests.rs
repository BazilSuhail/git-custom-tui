//! Flag checks: every flag that the README, the agent guide and the rules file mention must exist
//! on the command line, and each flag must parse the way its help text says.

use super::{agent::AGENT_GUIDE, agent::AGENT_MD, normalize_args, Args};
use clap::{CommandFactory, Parser};

const README: &str = include_str!("../../README.md");

/// Long flags the CLI defines, with the leading dashes.
fn long_flags() -> Vec<String> {
    Args::command()
        .get_arguments()
        .filter_map(|arg| arg.get_long().map(|long| format!("--{long}")))
        .collect()
}

/// Every `--name` token in `text`, where a letter follows the dashes (so markdown rules like `---` are skipped).
fn flags_in(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|token| {
            token.starts_with("--") && token.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic)
        })
        .collect()
}

/// Flags the rules file names only to say they do not exist.
const ABSENT: &[&str] = &["--amend", "--dry-run"];

#[test]
fn rules_file_names_only_real_flags() {
    let known = long_flags();
    for token in flags_in(AGENT_MD) {
        if ABSENT.contains(&token) {
            assert!(
                !known.iter().any(|k| k == token),
                "{token} is listed as absent but gct has it"
            );
        } else {
            assert!(
                known.iter().any(|k| k == token),
                "{token} is in the rules file but gct has no such flag"
            );
        }
    }
}

#[test]
fn agent_guide_names_only_real_flags() {
    let known = long_flags();
    for token in flags_in(AGENT_GUIDE) {
        assert!(
            known.iter().any(|k| k == token),
            "{token} is in `gct --agent` but gct has no such flag"
        );
    }
}

#[test]
fn readme_mentions_every_flag_the_cli_defines() {
    // Short flags appear as `-d`; long flags appear as `--date`, or `-ml` for the ml flag.
    for arg in Args::command().get_arguments() {
        let Some(long) = arg.get_long() else { continue };
        // Long forms may sit inside a command example, so they only need to appear.
        let mentioned = README.contains(&format!("--{long}"))
            || README.contains(&format!("`-{long}`"))
            || arg
                .get_short()
                .is_some_and(|short| README.contains(&format!("`-{short}`")));
        assert!(
            mentioned,
            "--{long} is a gct flag but the README never mentions it"
        );
    }
}

#[test]
fn commit_flags_parse_with_their_values() {
    let args = Args::try_parse_from([
        "gct",
        "-d",
        "2026-01-02",
        "-t",
        "10:00:00",
        "-b",
        "main",
        "-m",
        "feat: x",
        "--push",
    ])
    .expect("the documented commit form must parse");
    assert_eq!(args.date.as_deref(), Some("2026-01-02"));
    assert_eq!(args.time.as_deref(), Some("10:00:00"));
    assert_eq!(args.branch.as_deref(), Some("main"));
    assert_eq!(args.message.as_deref(), Some("feat: x"));
    assert!(args.push);
}

#[test]
fn ml_accepts_items_that_start_with_a_dash_once_rewritten() {
    // The rewrite is what makes `-ml` work at all: clap would read it as `-m l`.
    let args = Args::try_parse_from(normalize_args([
        "gct",
        "-m",
        "feat: x",
        "-ml",
        "- one - two --push",
    ]))
    .expect("-ml must parse after normalisation");
    assert_eq!(args.ml.as_deref(), Some("- one - two --push"));
    assert!(!args.push, "text inside -ml must not turn into a flag");
}

#[test]
fn account_and_clear_config_cannot_be_combined() {
    assert!(Args::try_parse_from(["gct", "--account", "--clear-config"]).is_err());
}

#[test]
fn mode_flags_parse_on_their_own() {
    assert!(Args::try_parse_from(["gct", "--agent"]).unwrap().agent);
    assert!(
        Args::try_parse_from(["gct", "--init-agent"])
            .unwrap()
            .init_agent
    );
    assert!(Args::try_parse_from(["gct", "--account"]).unwrap().account);
    assert!(
        Args::try_parse_from(["gct", "--clear-config"])
            .unwrap()
            .clear_config
    );
}

#[test]
fn unknown_flags_are_rejected() {
    assert!(Args::try_parse_from(["gct", "--no-such-flag"]).is_err());
}
