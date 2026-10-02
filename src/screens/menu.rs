use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    input::{is_interrupt, read_input, Input, CANCELLED},
    model::Values,
    screen,
    utils::text::preview,
};

const MENU_HINT: &str =
    "Up/Down or W/S move  ·  Enter or click select  ·  Esc/Q back  ·  Ctrl+C quit";

pub fn menu(
    context: &[String],
    values: &Values,
    notice: Option<&str>,
    index: &mut usize,
    active: &str,
) -> Result<String> {
    let mode = match (values.amend, values.dry_run) {
        (true, true) => "amend, dry-run",
        (true, false) => "amend",
        (false, true) => "dry-run",
        _ => "normal",
    };
    let message = if values.message.is_empty() {
        "[not set]".into()
    } else {
        preview(&values.message, 40)
    };
    let choices = [
        format!(
            "Edit date     : {}",
            if values.date.is_empty() {
                "[not set]"
            } else {
                &values.date
            }
        ),
        format!(
            "Edit time     : {}",
            if values.time.is_empty() {
                "[not set]"
            } else {
                &values.time
            }
        ),
        format!(
            "Edit branch   : {}",
            if values.branch.is_empty() {
                "[not set]"
            } else {
                &values.branch
            }
        ),
        format!("Edit message  : {message}"),
        format!("Edit msg (editor): {message}"),
        format!("Edit options  : {mode}"),
        "View history".into(),
        "View working tree".into(),
        format!("Account: {active}"),
        "------------".into(),
        "Finalize & commit".into(),
    ];
    let ready = [
        !values.date.is_empty(),
        !values.time.is_empty(),
        !values.branch.is_empty(),
        !values.message.trim().is_empty(),
    ]
    .into_iter()
    .filter(|ready| *ready)
    .count();
    loop {
        let mut body = context.to_vec();
        body.push(String::new());
        body.push(screen::accent(format!(
            "MISSION CONTROL  [{ready}/4 FIELDS READY]"
        )));
        for (position, choice) in choices.iter().enumerate() {
            body.push(if position == SEPARATOR {
                screen::muted("  ------------")
            } else {
                styled_menu_line(position == *index, choice)
            });
        }
        if let Some(notice) = notice {
            body.push(String::new());
            body.push(screen::danger(notice));
        }
        // Scroll so the selected row stays visible on short terminals.
        let selected_line = context.len() + 2 + *index;
        let offset = selected_line.saturating_sub(screen::body_rows().saturating_sub(1));
        screen::draw(&body[offset.min(body.len())..], MENU_HINT, None)?;

        let key = match read_input()? {
            None => continue,
            Some(Input::Key(key)) => key,
            // Context lines 0-1 are branch and identity; the working-tree lines follow.
            Some(Input::Click(line)) if (2..context.len()).contains(&(line + offset)) => {
                return Ok("tree".into())
            }
            Some(Input::Click(line)) => {
                let line = line + offset;
                // Choices start after the context, a blank line and the title.
                match line.checked_sub(context.len() + 2) {
                    Some(position) if position < choices.len() && position != SEPARATOR => {
                        *index = position;
                        return Ok(choice_name(position).into());
                    }
                    _ => continue,
                }
            }
        };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => *index = previous_choice(*index),
            KeyCode::Down | KeyCode::Char('s' | 'S') => *index = next_choice(*index),
            KeyCode::Enter | KeyCode::Char(' ') => return Ok(choice_name(*index).into()),
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok("back".into()),
            _ => {}
        }
    }
}

const SEPARATOR: usize = 9;

fn choice_name(index: usize) -> &'static str {
    match index {
        0 => "date",
        1 => "time",
        2 => "branch",
        3 => "message",
        4 => "editor",
        5 => "options",
        6 => "history",
        7 => "tree",
        8 => "account",
        _ => "finalize",
    }
}

pub fn styled_menu_line(active: bool, text: &str) -> String {
    if active {
        screen::selected(format!("  ▶ {text}"))
    } else {
        format!("  {}", screen::muted(format!("◇ {text}")))
    }
}

/// Menu rows 0-5 are the fields, 6 History, 7 Working tree, 8 Account, 9 a separator, 10 Finalize.
fn previous_choice(index: usize) -> usize {
    match index {
        0 => 10,
        9 | 10 => 8,
        _ => index - 1,
    }
}

fn next_choice(index: usize) -> usize {
    match index {
        8 => 10,
        10 => 0,
        _ => index + 1,
    }
}
