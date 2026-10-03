use anyhow::Result;
use crossterm::event::KeyCode;

use crate::{
    config,
    input::{self, confirm, is_interrupt, read_key, CANCELLED},
    model::{preset_problem, Config, Preset, Values},
    screen,
    screens::menu::styled_menu_line,
    utils::text::preview,
};
use anyhow::bail;

const PRESETS_HINT: &str = "Up/Down or W/S move  ·  Enter apply  ·  A save current  ·  D delete  ·  Esc/Q back  ·  Ctrl+C quit";

/// Lists saved presets. Returns the one to apply, or None when the user goes back.
/// Saving the current branch and message, and deleting presets, are saved to the config at once.
pub fn presets_screen(config: &mut Config, current: &Values) -> Result<Option<Preset>> {
    let mut index = 0;
    let mut notice: Option<&'static str> = None;
    loop {
        // Clamp in case the last preset was just deleted.
        index = index.min(config.presets.len().saturating_sub(1));
        let mut body = vec![
            screen::accent("PRESETS  (branch and message)"),
            String::new(),
        ];
        if config.presets.is_empty() {
            body.push(screen::muted(
                "  No presets yet. Press A to save the current branch and message.",
            ));
        }
        for (position, preset) in config.presets.iter().enumerate() {
            body.push(styled_menu_line(
                position == index,
                &format!(
                    "{}  ·  {}  ·  {}",
                    preset.name,
                    preset.branch,
                    preview(&preset.message, 40)
                ),
            ));
        }
        if let Some(notice) = notice {
            body.push(String::new());
            body.push(screen::danger(notice));
        }
        screen::draw(&body, PRESETS_HINT, None)?;

        let Some(key) = read_key()? else { continue };
        if is_interrupt(&key) {
            bail!(CANCELLED);
        }
        notice = None;
        match key.code {
            KeyCode::Up | KeyCode::Char('w' | 'W') => index = index.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('s' | 'S') => {
                index = (index + 1).min(config.presets.len().saturating_sub(1))
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(preset) = config.presets.get(index) {
                    return Ok(Some(preset.clone()));
                }
            }
            KeyCode::Char('a' | 'A') => match save_current(config, current) {
                Ok(problem) => notice = problem,
                Err(error) if input::is_cancel(&error) => {}
                Err(error) => return Err(error),
            },
            KeyCode::Char('d' | 'D') => {
                if let Some(preset) = config.presets.get(index).cloned() {
                    let context = [format!("Delete preset \"{}\"?", preset.name)];
                    if confirm(&context, "Delete it", false)? {
                        config.presets.remove(index);
                        config::save(config)?;
                    }
                }
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(None),
            _ => {}
        }
    }
}

/// Asks for a name and saves the current branch and message. Returns a validation message to show.
fn save_current(config: &mut Config, current: &Values) -> Result<Option<&'static str>> {
    let name = input::read_line("Preset name:", "", false)?;
    if let Some(problem) = preset_problem(&name, &current.branch, &current.message, &config.presets)
    {
        return Ok(Some(problem));
    }
    config.presets.push(Preset {
        name: name.trim().to_string(),
        branch: current.branch.trim().to_string(),
        message: current.message.clone(),
    });
    config::save(config)?;
    Ok(None)
}
