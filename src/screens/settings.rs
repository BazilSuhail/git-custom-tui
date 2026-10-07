use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    accounts, config,
    model::{Config, StartScreen},
    screens::{about::about_screen, help::help_screen, menu::styled_menu_line},
    tui::input::{confirm, is_interrupt, read_key, CANCELLED},
    tui::screen,
    utils::list::window_start,
};

const SETTINGS_HINT: &str = "Up/Down or W/S move  ·  Enter select  ·  Esc/Q quit  ·  Ctrl+C quit";

/// Lines the screen uses besides the list: title, hint sentence, blank line, and room for a notice.
const CHROME_ROWS: usize = 6;

/// Where the Settings screen sends the user next.
pub enum Next {
    Commit,
    Accounts,
    Quit,
}

/// A message under the list. Problems are red; confirmations are green.
enum Note {
    Info(String),
    Problem(String),
}

/// Lists the settings and returns when the user picks a screen to open or quits.
/// `notice` is a message from the router, e.g. why the commit menu could not open.
pub fn settings_screen(config: &mut Config, notice: Option<&str>) -> Result<Next> {
    let mut index = 0;
    // Shown until the next key press, whichever screen it came from.
    let mut note = notice.map(|message| Note::Problem(message.to_string()));
    loop {
        // Re-applied each pass, so a theme picked on this screen recolours it at once.
        screen::set_theme(config.theme);
        let startup = match config.start_screen {
            StartScreen::Settings => "Settings",
            StartScreen::Main => "Commit menu",
        };
        let rows = [
            format!("Open on startup : {startup}"),
            format!("Theme : {}", config.theme.name()),
            "Accounts".to_string(),
            "Commit menu".to_string(),
            "About and diagnostics".to_string(),
            "Reset saved values".to_string(),
            "Help".to_string(),
        ];
        let lines: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(position, text)| styled_menu_line(position == index, text))
            .collect();
        let visible = screen::body_rows().saturating_sub(CHROME_ROWS);
        let start = window_start(index, lines.len(), visible);
        let mut body = vec![
            screen::accent("SETTINGS"),
            screen::muted(
                "Use ↑/↓ to move and Enter to change a setting. Open on startup sets the screen gct opens first.",
            ),
            String::new(),
        ];
        body.extend(lines.into_iter().skip(start).take(visible));
        match &note {
            Some(Note::Info(message)) => {
                body.push(String::new());
                body.push(screen::success(message));
            }
            Some(Note::Problem(message)) => {
                body.push(String::new());
                body.push(screen::danger(message));
            }
            None => {}
        }
        screen::draw(&body, SETTINGS_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        note = None;
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => index = (index + rows.len() - 1) % rows.len(),
            KeyCode::Down | KeyCode::Char('s' | 'S') => index = (index + 1) % rows.len(),
            KeyCode::Enter | KeyCode::Char(' ') => match index {
                0 => {
                    config.start_screen = match config.start_screen {
                        StartScreen::Settings => StartScreen::Main,
                        StartScreen::Main => StartScreen::Settings,
                    };
                    config::save(config)?;
                }
                1 => {
                    config.theme = config.theme.next();
                    config::save(config)?;
                }
                2 => return Ok(Next::Accounts),
                3 => return Ok(Next::Commit),
                4 => about_screen(config)?,
                5 => note = reset_saved(config)?,
                _ => help_screen()?,
            },
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(Next::Quit),
            _ => {}
        }
    }
}

/// Asks first, then clears the saved values. Returns the outcome, or None if declined.
/// An active git account is switched off first, so the global identity comes back.
fn reset_saved(config: &mut Config) -> Result<Option<Note>> {
    let context = [
        "This deletes saved accounts, presets and the last commit values.".to_string(),
        "An active git account is switched off first, restoring your global git identity.".into(),
    ];
    if !confirm(&context, "Reset everything", false)? {
        return Ok(None);
    }
    // Switch the account off first: clearing the config deletes the only snapshot of the identity.
    Ok(Some(
        match accounts::deactivate(config).and_then(|()| config::clear()) {
            Ok(()) => {
                *config = Config::default();
                Note::Info("Saved values cleared.".to_string())
            }
            Err(error) => Note::Problem(format!("Reset failed: {error:#}")),
        },
    ))
}
