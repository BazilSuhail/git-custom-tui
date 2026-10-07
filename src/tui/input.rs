use anyhow::{anyhow, bail, Context, Result};
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use std::{
    fs,
    process::{Command, Stdio},
};

use crate::{
    model::{current_year, valid_date, valid_time, Values},
    tui::screen,
};

/// Error text for every user cancel, so `main` can tell a cancel from a failure.
pub const CANCELLED: &str = "Cancelled";

const CONFIRM_HINT: &str = "Y yes  ·  N no  ·  Enter default  ·  Ctrl+C quit";
const LINE_HINT: &str = "Enter save  ·  Esc cancel  ·  Ctrl+C quit";
const MESSAGE_HINT: &str = "Enter new line  ·  Ctrl+S save  ·  Esc cancel  ·  Ctrl+C quit";
const MASK_HINT: &str =
    "Up/Down change  ·  Digits type  ·  Left/Right move  ·  Backspace clear  ·  Enter save  ·  Esc cancel  ·  Ctrl+C quit";

pub enum Input {
    Key(KeyEvent),
    /// Left click on this body line.
    Click(usize),
}

/// Next key press or body click, or None when the screen should redraw (a tick, resize, or the pointer moved the mascot).
pub fn read_input() -> Result<Option<Input>> {
    loop {
        if !event::poll(screen::TICK)? {
            return Ok(None);
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => return Ok(Some(Input::Key(key))),
            Event::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => {
                if let Some(line) = screen::body_line(mouse.row) {
                    return Ok(Some(Input::Click(line)));
                }
            }
            Event::Mouse(mouse) if screen::track_pointer(mouse.column) => return Ok(None),
            Event::Resize(..) => return Ok(None),
            _ => {}
        }
    }
}

/// Like `read_input`, for screens that ignore clicks.
pub fn read_key() -> Result<Option<KeyEvent>> {
    loop {
        match read_input()? {
            Some(Input::Key(key)) => return Ok(Some(key)),
            Some(Input::Click(_)) => {}
            None => return Ok(None),
        }
    }
}

pub fn is_interrupt(key: &KeyEvent) -> bool {
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub fn is_cancel(error: &anyhow::Error) -> bool {
    error.to_string() == CANCELLED
}

/// Shows a frame until a key is pressed; the frame redraws when the mascot moves.
pub fn wait_key(body: &[String], footer: &str) -> Result<()> {
    loop {
        screen::draw(body, footer, None)?;
        if read_key()?.is_some() {
            return Ok(());
        }
    }
}

pub fn read_line(prompt: &str, initial: &str, multiline: bool) -> Result<String> {
    text_input(prompt, initial, multiline, false)
}

/// `read_line` that can also be saved empty when `optional` is set.
pub fn text_input(prompt: &str, initial: &str, multiline: bool, optional: bool) -> Result<String> {
    let mut chars: Vec<char> = initial.chars().collect();
    let mut cursor = chars.len();
    let mut notice: Option<&str> = None;
    let hint = if multiline { MESSAGE_HINT } else { LINE_HINT };
    loop {
        let text: String = chars.iter().collect();
        let before: String = chars[..cursor].iter().collect();
        // Body row 0 is the prompt, so text starts on row 1.
        let row = (1 + before.matches('\n').count()) as u16;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |line| line.chars().count()) as u16;

        let mut body = vec![prompt.to_string()];
        body.extend(text.split('\n').map(str::to_owned));
        if let Some(message) = notice {
            body.push(String::new());
            body.push(screen::danger(message));
        }
        screen::draw(&body, hint, Some((row, column)))?;

        let Some(key) = read_key()? else { continue };
        notice = None;
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let submit = match key.code {
            KeyCode::Char('s') if ctrl => true,
            KeyCode::Enter => ctrl || !multiline,
            _ => false,
        };
        if submit {
            let value = text.trim();
            if value.is_empty() && !optional {
                notice = Some(if multiline {
                    "Message is required"
                } else {
                    "Value is required"
                });
                continue;
            }
            return Ok(value.to_string());
        }
        match key.code {
            KeyCode::Esc => return Ok(initial.into()),
            KeyCode::Enter => {
                chars.insert(cursor, '\n');
                cursor += 1;
            }
            KeyCode::Backspace if cursor > 0 => {
                cursor -= 1;
                chars.remove(cursor);
            }
            KeyCode::Delete if cursor < chars.len() => {
                chars.remove(cursor);
            }
            KeyCode::Left => cursor = cursor.saturating_sub(1),
            KeyCode::Right => cursor = (cursor + 1).min(chars.len()),
            KeyCode::Home => cursor = 0,
            KeyCode::End => cursor = chars.len(),
            KeyCode::Char(ch) if !ctrl => {
                chars.insert(cursor, ch);
                cursor += 1;
            }
            _ => {}
        }
    }
}

/// Steps the whole date or time field under `position` by `delta`, wrapping inside its range.
fn bump(chars: &mut [char], template: &str, position: usize, delta: i64) {
    let Some(token) = template.chars().nth(position) else {
        return;
    };
    let group: Vec<usize> = template
        .char_indices()
        .filter(|(_, c)| *c == token)
        .map(|(index, _)| index)
        .collect();
    let (low, high) = match token {
        'Y' => (1000, 9999),
        'M' => (1, 12),
        'D' => (1, 31),
        'h' => (0, 23),
        _ => (0, 59),
    };
    let digits: String = group
        .iter()
        .map(|&index| {
            if chars[index] == '_' {
                '0'
            } else {
                chars[index]
            }
        })
        .collect();
    let Ok(value) = digits.parse::<i64>() else {
        return;
    };
    let next = (value - low + delta).rem_euclid(high - low + 1) + low;
    let text = format!("{next:0width$}", width = group.len());
    for (&index, digit) in group.iter().zip(text.chars()) {
        chars[index] = digit;
    }
}

pub fn masked(prompt: &str, initial: &str, date: bool) -> Result<String> {
    let template = if date { "YYYY-MM-DD" } else { "hh:mm:ss" };
    let fallback = if date {
        format!("{}-__-__", current_year())
    } else {
        "00:__:__".into()
    };
    let initial_is_valid = (date && valid_date(initial)) || (!date && valid_time(initial));
    let mut chars: Vec<char> = if initial_is_valid {
        initial.chars().collect()
    } else {
        fallback.chars().collect()
    };
    let slots: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            (*value == '_'
                || template.chars().nth(index).is_some_and(|token| {
                    token == 'Y'
                        || token == 'M'
                        || token == 'D'
                        || token == 'h'
                        || token == 'm'
                        || token == 's'
                }))
            .then_some(index)
        })
        .collect();
    let mut slot = 0usize;
    let mut notice: Option<&str> = None;
    loop {
        let rendered: String = chars
            .iter()
            .enumerate()
            .map(|(index, value)| {
                if slots[slot] == index {
                    screen::field(value.to_string())
                } else {
                    value.to_string()
                }
            })
            .collect();
        let column = prompt.chars().count() as u16 + 1 + slots[slot] as u16;
        let mut body = vec![format!("{prompt} {rendered}")];
        if let Some(message) = notice {
            body.push(String::new());
            body.push(screen::danger(message));
        }
        screen::draw(&body, MASK_HINT, Some((0, column)))?;

        let Some(key) = read_key()? else { continue };
        notice = None;
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Char(ch) if ch.is_ascii_digit() => {
                chars[slots[slot]] = ch;
                if slot + 1 < slots.len() {
                    slot += 1;
                }
            }
            KeyCode::Up => bump(&mut chars, template, slots[slot], 1),
            KeyCode::Down => bump(&mut chars, template, slots[slot], -1),
            KeyCode::Left => slot = slot.saturating_sub(1),
            KeyCode::Right => slot = (slot + 1).min(slots.len() - 1),
            KeyCode::Home => slot = 0,
            KeyCode::End => slot = slots.len() - 1,
            KeyCode::Backspace => {
                chars[slots[slot]] = '_';
                slot = slot.saturating_sub(1);
            }
            KeyCode::Delete => chars[slots[slot]] = '_',
            KeyCode::Esc => return Ok(initial.into()),
            KeyCode::Enter => {
                let result: String = chars.iter().collect();
                if result.contains('_') {
                    notice = Some("Complete all fields before continuing");
                } else if (date && !valid_date(&result)) || (!date && !valid_time(&result)) {
                    notice = Some(if date {
                        "Not a valid calendar date"
                    } else {
                        "Time out of range (00:00:00 - 23:59:59)"
                    });
                } else {
                    return Ok(result);
                }
            }
            _ => {}
        }
    }
}

pub fn external_editor(initial: &str) -> Result<String> {
    let path = std::env::temp_dir().join(format!("git-cc-{}.txt", std::process::id()));
    fs::write(&path, initial)?;
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| {
            if cfg!(windows) {
                "notepad".into()
            } else {
                "vi".into()
            }
        });
    let mut parts = editor.split_whitespace();
    let program = parts.next().context("editor command is empty")?;
    // The editor needs the normal terminal, so leave the TUI while it runs.
    screen::suspend();
    let status = Command::new(program)
        .args(parts)
        .arg(&path)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();
    let resumed = screen::resume();
    let result = match status {
        Ok(status) if status.success() => {
            fs::read_to_string(&path).context("could not read editor output")
        }
        Ok(status) => Err(anyhow!("editor exited with status {status}")),
        Err(error) => Err(error.into()),
    };
    let _ = fs::remove_file(&path);
    resumed?;
    let message = result?;
    if message.trim().is_empty() {
        bail!("Commit message is required");
    }
    Ok(message.trim().into())
}

pub fn options(values: &mut Values) -> Result<()> {
    values.amend = confirm(
        &[],
        "Amend the last commit instead of creating a new one?",
        false,
    )?;
    values.dry_run = confirm(&[], "Preview only (dry run, do not commit/push)?", false)?;
    Ok(())
}

/// Shows `context` above the question. Ctrl+C cancels with `CANCELLED`.
pub fn confirm(context: &[String], prompt: &str, default: bool) -> Result<bool> {
    let mut body = context.to_vec();
    if !body.is_empty() {
        body.push(String::new());
    }
    body.push(format!(
        "{prompt} ({})",
        if default { "Y/n" } else { "y/N" }
    ));
    loop {
        screen::draw(&body, CONFIRM_HINT, None)?;
        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
            KeyCode::Enter => return Ok(default),
            KeyCode::Char('y' | 'Y') => return Ok(true),
            KeyCode::Char('n' | 'N') => return Ok(false),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::bump;

    fn run(text: &str, template: &str, at: usize, delta: i64) -> String {
        let mut chars: Vec<char> = text.chars().collect();
        bump(&mut chars, template, at, delta);
        chars.into_iter().collect()
    }

    #[test]
    fn up_and_down_step_a_field_and_wrap_inside_its_range() {
        assert_eq!(run("2026-12-31", "YYYY-MM-DD", 8, 1), "2026-12-01");
        assert_eq!(run("2026-01-15", "YYYY-MM-DD", 5, -1), "2026-12-15");
        assert_eq!(run("23:59:59", "hh:mm:ss", 0, 1), "00:59:59");
        assert_eq!(run("00:__:__", "hh:mm:ss", 3, 1), "00:01:__");
    }
}
