use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    git,
    screens::menu::styled_menu_line,
    tui::input::{is_interrupt, read_key, CANCELLED},
    tui::screen,
    utils::list::window_start,
};

const BRANCH_HINT: &str =
    "Up/Down or Left/Right move  ·  Enter select  ·  Esc/Q cancel  ·  Ctrl+C quit";

/// Lines the screen uses besides the list: the title and the blank line under it.
const CHROME_ROWS: usize = 2;

/// What the branch picker returned.
pub enum BranchPick {
    Branch(String),
    /// The user chose to type a name instead.
    Type,
    Cancel,
}

/// Lists the local branches, with the current push target preselected. Enter picks one.
/// The last row types a name instead; the list scrolls when it is taller than the screen.
pub fn pick_branch(current: &str) -> Result<BranchPick> {
    let branches = git::local_branches()?;
    // One extra row at the end for "Type a branch name...".
    let rows_len = branches.len() + 1;
    let mut index = branches.iter().position(|b| b == current).unwrap_or(0);
    loop {
        let mut rows: Vec<String> = branches
            .iter()
            .enumerate()
            .map(|(position, name)| styled_menu_line(position == index, name))
            .collect();
        rows.push(styled_menu_line(
            index == branches.len(),
            "Type a branch name...",
        ));
        let visible = screen::body_rows().saturating_sub(CHROME_ROWS);
        let start = window_start(index, rows_len, visible);
        let mut body = vec![
            screen::accent("Choose the branch to push to"),
            String::new(),
        ];
        body.extend(rows.into_iter().skip(start).take(visible));
        screen::draw(&body, BRANCH_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Up | KeyCode::Left | KeyCode::Char('w' | 'W') => {
                index = (index + rows_len - 1) % rows_len
            }
            KeyCode::Down | KeyCode::Right | KeyCode::Char('s' | 'S') => {
                index = (index + 1) % rows_len
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                return Ok(match branches.get(index) {
                    Some(name) => BranchPick::Branch(name.clone()),
                    None => BranchPick::Type,
                })
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(BranchPick::Cancel),
            _ => {}
        }
    }
}
