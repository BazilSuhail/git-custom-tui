use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    tui::input::{is_interrupt, read_key, CANCELLED},
    tui::screen,
};

/// Footer for every read-only screen that scrolls a list of lines.
pub const SCROLL_HINT: &str =
    "Up/Down or W/S scroll  ·  PgUp/PgDn  ·  Home/End  ·  Esc/Q back  ·  Ctrl+C quit";

/// Shows `rows` under `title` and lets the user scroll until Esc or Q.
pub fn scroll(title: String, rows: &[String]) -> Result<()> {
    let mut offset = 0usize;
    loop {
        // The title sits above the list.
        let visible = screen::body_rows().saturating_sub(1);
        offset = offset.min(rows.len().saturating_sub(visible));
        let mut body = vec![title.clone()];
        body.extend(rows.iter().skip(offset).take(visible).cloned());
        screen::draw(&body, SCROLL_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        match key.code {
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
