use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    git,
    tui::{
        input::{is_interrupt, read_key, CANCELLED},
        screen,
    },
};

const HISTORY_HINT: &str =
    "Tab switch  ·  Up/Down or W/S scroll  ·  PgUp/PgDn  ·  Home/End  ·  Esc/Q back  ·  Ctrl+C quit";

/// Read-only history: recent commits and remote branches, one tab each. Load errors show as text.
pub fn history() -> Result<()> {
    let head = match git::current_branch() {
        Ok(name) if name == "HEAD" => "detached HEAD".to_string(),
        Ok(name) => match git::upstream(&name) {
            Ok(Some(upstream)) => format!("{name} -> {upstream}"),
            _ => format!("{name} (no upstream)"),
        },
        Err(error) => format!("Branch unknown: {error}"),
    };
    let commits: Vec<String> = match git::recent_commits(200) {
        Ok(list) if list.is_empty() => vec![screen::muted("No commits yet")],
        Ok(list) => list
            .iter()
            .map(|commit| {
                let refs = if commit.refs.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", commit.refs)
                };
                format!("{}  {}{refs}  {}", commit.hash, commit.date, commit.subject)
            })
            .collect(),
        Err(error) => vec![screen::danger(format!("Could not read commits: {error}"))],
    };
    let branches: Vec<String> = match git::remote_branches() {
        Ok(list) if list.is_empty() => vec![screen::muted("No remote branches")],
        Ok(list) => list,
        Err(error) => vec![screen::danger(format!("Could not read branches: {error}"))],
    };
    let lists = [commits, branches];
    let mut tab = 0usize;
    let mut offset = 0usize;
    loop {
        // The branch line and the tab bar sit above the list.
        let visible = screen::body_rows().saturating_sub(2);
        let rows = &lists[tab];
        offset = offset.min(rows.len().saturating_sub(visible));
        let tabs: Vec<String> = ["Recent commits", "Remote branches"]
            .iter()
            .enumerate()
            .map(|(index, name)| {
                if index == tab {
                    screen::selected(format!("[{name}]"))
                } else {
                    screen::muted(name)
                }
            })
            .collect();
        let mut body = vec![screen::accent(&head), tabs.join("  ")];
        body.extend(rows.iter().skip(offset).take(visible).cloned());
        screen::draw(&body, HISTORY_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Tab => {
                tab = 1 - tab;
                offset = 0;
            }
            KeyCode::Up | KeyCode::Char('w' | 'W') => offset = offset.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('s' | 'S') => offset = offset.saturating_add(1),
            KeyCode::PageUp => offset = offset.saturating_sub(visible),
            KeyCode::PageDown => offset = offset.saturating_add(visible),
            KeyCode::Home => offset = 0,
            KeyCode::End => offset = usize::MAX,
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(()),
            _ => {}
        }
    }
}
