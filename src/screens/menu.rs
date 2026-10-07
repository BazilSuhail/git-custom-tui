use anyhow::Result;
use crossterm::event::KeyCode;

use crate::{
    model::Values,
    tui::input::{is_interrupt, read_input, Input, CANCELLED},
    tui::screen,
    utils::text::preview,
};

const MENU_HINT: &str =
    "Up/Down or W/S move  ·  Enter or click select  ·  Esc/Q back  ·  Ctrl+C quit";

/// Separator row. It is drawn but never selected.
const SEPARATOR: &str = "-";

/// Rows in display order. Each name is the value `menu` returns for that row.
const ROWS: [&str; 14] = [
    "date", "time", "branch", "message", "editor", "options", "presets", "history", "tree", "diff",
    "account", SEPARATOR, "undo", "finalize",
];

/// Shows the commit menu and returns the name of the row the user picked, or "back" for Esc/Q.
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
    let labels: Vec<String> = ROWS
        .iter()
        .map(|name| label(name, values, &message, mode, active))
        .collect();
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
        for (position, text) in labels.iter().enumerate() {
            body.push(if ROWS[position] == SEPARATOR {
                screen::muted("  ------------")
            } else {
                styled_menu_line(position == *index, text)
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
                // Rows start after the context, a blank line and the title.
                match (line + offset).checked_sub(context.len() + 2) {
                    Some(position) if position < ROWS.len() && ROWS[position] != SEPARATOR => {
                        *index = position;
                        return Ok(ROWS[position].into());
                    }
                    _ => continue,
                }
            }
        };
        if is_interrupt(&key) {
            anyhow::bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => *index = step(*index, false),
            KeyCode::Down | KeyCode::Char('s' | 'S') => *index = step(*index, true),
            KeyCode::Enter | KeyCode::Char(' ') => return Ok(ROWS[*index].into()),
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok("back".into()),
            _ => {}
        }
    }
}

fn label(name: &str, values: &Values, message: &str, mode: &str, active: &str) -> String {
    let or_unset = |value: &str| {
        if value.is_empty() {
            "[not set]".to_string()
        } else {
            value.to_string()
        }
    };
    match name {
        "date" => format!("Edit date     : {}", or_unset(&values.date)),
        "time" => format!("Edit time     : {}", or_unset(&values.time)),
        "branch" => format!("Edit branch   : {}", or_unset(&values.branch)),
        "message" => format!("Edit message  : {message}"),
        "editor" => format!("Edit msg (editor): {message}"),
        "options" => format!("Edit options  : {mode}"),
        "presets" => "Presets (saved branch and message)".into(),
        "undo" => "Undo last commit (if not pushed)".into(),
        "history" => "View history".into(),
        "tree" => "View working tree".into(),
        "diff" => "View diff (what the commit includes)".into(),
        "account" => format!("Account: {active}"),
        SEPARATOR => "------------".into(),
        "finalize" => "Finalize & commit".into(),
        other => other.into(),
    }
}

/// The next selectable row in one direction, skipping separators and wrapping around.
fn step(index: usize, forward: bool) -> usize {
    let mut next = index;
    loop {
        next = if forward {
            (next + 1) % ROWS.len()
        } else {
            (next + ROWS.len() - 1) % ROWS.len()
        };
        if ROWS[next] != SEPARATOR || next == index {
            return next;
        }
    }
}

pub fn styled_menu_line(active: bool, text: &str) -> String {
    if active {
        screen::selected(format!("  ▶ {text}"))
    } else {
        format!("  {}", screen::muted(format!("◇ {text}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_skips_the_separator_and_wraps() {
        let at = |name: &str| ROWS.iter().position(|row| *row == name).unwrap();
        assert_eq!(
            step(0, false),
            at("finalize"),
            "up from the first row wraps to the last"
        );
        assert_eq!(
            step(at("finalize"), true),
            0,
            "down from the last row wraps to the first"
        );
        assert_eq!(
            step(at("account"), true),
            at("undo"),
            "down from account skips the separator"
        );
        assert_eq!(
            step(at("undo"), false),
            at("account"),
            "up from undo skips the separator"
        );
    }
}
