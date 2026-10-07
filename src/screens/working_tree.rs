use anyhow::Result;

use crate::{git, screens::viewer, tui::screen};

/// Full `git status --short`, read fresh, scrollable. Load errors show as text.
pub fn working_tree() -> Result<()> {
    let rows = match git::status_lines() {
        Ok(lines) => lines,
        Err(error) => vec![screen::danger(format!("Could not read status: {error}"))],
    };
    let title = if rows == ["(clean working tree)"] {
        screen::success("Working tree clean")
    } else {
        screen::warning(format!(
            "Working tree: {} changes (all are staged by commit)",
            rows.len()
        ))
    };
    viewer::scroll(title, &rows)
}
