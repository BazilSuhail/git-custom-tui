use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    git,
    input::{is_interrupt, read_key, CANCELLED},
    screen,
    screens::menu::styled_menu_line,
};

const BRANCH_HINT: &str = "Up/Down or W/S move  ·  Enter select  ·  Esc/Q cancel  ·  Ctrl+C quit";

/// What the branch picker returned.
pub enum BranchPick {
    Branch(String),
    /// The user chose to type a name instead.
    Type,
    Cancel,
}

/// Lists the local branches, with the current push target preselected. Enter picks one.
pub fn pick_branch(current: &str) -> Result<BranchPick> {
    let branches = git::local_branches()?;
    let rows_len = branches.len() + 1;
    let mut index = branches.iter().position(|b| b == current).unwrap_or(0);
    loop {
        let mut body = vec![
            screen::accent("Choose the branch to push to"),
            String::new(),
        ];
        for (position, name) in branches.iter().enumerate() {
            body.push(styled_menu_line(position == index, name));
        }
        body.push(styled_menu_line(
            index == branches.len(),
            "Type a branch name...",
        ));
        screen::draw(&body, BRANCH_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => index = (index + rows_len - 1) % rows_len,
            KeyCode::Down | KeyCode::Char('s' | 'S') => index = (index + 1) % rows_len,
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
