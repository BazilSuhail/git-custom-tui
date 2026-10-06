use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    accounts, config,
    input::{confirm, is_interrupt, read_key, CANCELLED},
    model::{Config, StartScreen},
    screen,
    screens::{about::about_screen, help::help_screen, menu::styled_menu_line},
};

const SETTINGS_HINT: &str = "Up/Down or W/S move  ·  Enter select  ·  Esc/Q quit  ·  Ctrl+C quit";

/// Where the Settings screen sends the user next.
pub enum Next {
    Commit,
    Accounts,
    Quit,
}

/// Lists the settings and returns when the user picks a screen to open or quits.
/// `notice` is a message from the router, e.g. why the commit menu could not open.
pub fn settings_screen(config: &mut Config, notice: Option<&str>) -> Result<Next> {
    let mut index = 0;
    // Result of the last action on this screen. It replaces the router's notice until the next key.
    let mut local: Option<String> = None;
    loop {
        let startup = match config.start_screen {
            StartScreen::Settings => "Settings",
            StartScreen::Main => "Commit menu",
        };
        let rows = [
            format!("Open on startup : {startup}"),
            "Accounts".to_string(),
            "Commit menu".to_string(),
            "About and diagnostics".to_string(),
            "Reset saved values".to_string(),
            "Help".to_string(),
        ];
        let mut body = vec![screen::accent("SETTINGS"), String::new()];
        body.extend(
            rows.iter()
                .enumerate()
                .map(|(position, text)| styled_menu_line(position == index, text)),
        );
        if let Some(message) = local.as_deref().or(notice) {
            body.push(String::new());
            body.push(screen::danger(message));
        }
        screen::draw(&body, SETTINGS_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        local = None;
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
                1 => return Ok(Next::Accounts),
                2 => return Ok(Next::Commit),
                3 => about_screen(config)?,
                4 => local = reset_saved(config)?,
                _ => help_screen()?,
            },
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(Next::Quit),
            _ => {}
        }
    }
}

/// Asks first, then clears the saved values. Returns the message to show, or None if declined.
/// An active git account is switched off first, so the global identity comes back.
fn reset_saved(config: &mut Config) -> Result<Option<String>> {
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
                "Saved values cleared.".to_string()
            }
            Err(error) => format!("Reset failed: {error:#}"),
        },
    ))
}
