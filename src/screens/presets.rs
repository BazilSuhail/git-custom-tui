use anyhow::{bail, Result};
use crossterm::event::KeyCode;

use crate::{
    config,
    model::{preset_problem, Config, Preset, Values},
    screens::menu::styled_menu_line,
    tui::input::{self, confirm, is_interrupt, read_key, CANCELLED},
    tui::screen,
    utils::{list::window_start, text::preview},
};

const PRESETS_HINT: &str = "Up/Down or W/S move  ·  Enter apply  ·  A save current  ·  D delete  ·  Esc/Q back  ·  Ctrl+C quit";

/// Lines the screen uses besides the list: title, blank line, and the notice with its gap.
const CHROME_ROWS: usize = 4;

/// Lists saved presets. Returns the one to apply, or None when the user goes back.
/// Saving and deleting write the config at once; a failed write is shown and undone.
pub fn presets_screen(config: &mut Config, current: &Values) -> Result<Option<Preset>> {
    let mut index = 0usize;
    let mut notice: Option<String> = None;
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
        let rows: Vec<String> = config
            .presets
            .iter()
            .enumerate()
            .map(|(position, preset)| {
                styled_menu_line(
                    position == index,
                    &format!(
                        "{}  ·  {}  ·  {}",
                        preset.name,
                        preset.branch,
                        preview(&preset.message, 40)
                    ),
                )
            })
            .collect();
        let visible = screen::body_rows().saturating_sub(CHROME_ROWS);
        let start = window_start(index, rows.len(), visible);
        body.extend(rows.into_iter().skip(start).take(visible));
        if let Some(notice) = &notice {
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
                if let Some(preset) = config.presets.get(index).cloned() {
                    // Applying replaces the branch and message, so a typed message needs a confirm.
                    let replaces =
                        !current.message.trim().is_empty() && current.message != preset.message;
                    if !replaces
                        || confirm(
                            &["Your typed commit message will be replaced.".into()],
                            "Apply this preset",
                            false,
                        )?
                    {
                        return Ok(Some(preset));
                    }
                }
            }
            KeyCode::Char('a' | 'A') => notice = save_current(config, current)?,
            KeyCode::Char('d' | 'D') => {
                if let Some(preset) = config.presets.get(index).cloned() {
                    let context = [format!("Delete preset \"{}\"?", preset.name)];
                    if confirm(&context, "Delete it", false)? {
                        config.presets.remove(index);
                        if let Err(error) = config::save(config) {
                            config.presets.insert(index, preset);
                            notice = Some(format!("Could not save presets: {error:#}"));
                        }
                    }
                }
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(None),
            _ => {}
        }
    }
}

/// Asks for a name and saves the current branch and message. Returns a notice to show, if any.
/// An empty name cancels silently; Ctrl+C propagates and quits.
fn save_current(config: &mut Config, current: &Values) -> Result<Option<String>> {
    let name = input::read_line("Preset name:", "", false)?;
    if name.trim().is_empty() {
        return Ok(None);
    }
    if let Some(problem) = preset_problem(&name, &current.branch, &current.message, &config.presets)
    {
        return Ok(Some(problem.to_string()));
    }
    config.presets.push(Preset {
        name: name.trim().to_string(),
        branch: current.branch.trim().to_string(),
        message: current.message.clone(),
    });
    if let Err(error) = config::save(config) {
        config.presets.pop();
        return Ok(Some(format!("Could not save presets: {error:#}")));
    }
    Ok(None)
}
