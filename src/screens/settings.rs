use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    config,
    input::{is_interrupt, read_key, CANCELLED},
    model::{Config, StartScreen},
    screen,
    screens::{help::help_screen, menu::styled_menu_line},
};

const SETTINGS_HINT: &str = "Up/Down or W/S move  ·  Enter select  ·  Esc/Q quit  ·  Ctrl+C quit";

/// Where the Settings screen sends the user next.
pub enum Next {
    Commit,
    Accounts,
    Quit,
}

/// Lists the settings and returns when the user picks a screen to open or quits.
pub fn settings_screen(config: &mut Config, notice: Option<&str>) -> Result<Next> {
    let mut index = 0;
    loop {
        let startup = match config.start_screen {
            StartScreen::Settings => "Settings",
            StartScreen::Main => "Commit menu",
        };
        let rows = [
            format!("Open on startup : {startup}"),
            "Accounts".to_string(),
            "Commit menu".to_string(),
            "Help".to_string(),
        ];
        let mut body = vec![screen::accent("SETTINGS"), String::new()];
        body.extend(
            rows.iter()
                .enumerate()
                .map(|(position, text)| styled_menu_line(position == index, text)),
        );
        if let Some(notice) = notice {
            body.push(String::new());
            body.push(screen::danger(notice));
        }
        screen::draw(&body, SETTINGS_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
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
                _ => help_screen()?,
            },
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(Next::Quit),
            _ => {}
        }
    }
}
