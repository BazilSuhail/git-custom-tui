use anyhow::Result;

use crate::{git, screen, screens::viewer};

/// Longest diff shown in full. Past this the list is cut and says so, to keep huge diffs cheap.
const MAX_LINES: usize = 5000;

/// Shows what the next commit will include, scrollable.
pub fn diff_screen() -> Result<()> {
    let rows = match git::pending_changes() {
        Ok(lines) => render(lines),
        Err(error) => vec![screen::danger(format!(
            "Could not read the diff: {error:#}"
        ))],
    };
    let title = if rows.is_empty() {
        screen::success("No changes to commit")
    } else {
        screen::accent("Changes the next commit will include")
    };
    viewer::scroll(title, &rows)
}

fn render(lines: Vec<String>) -> Vec<String> {
    let total = lines.len();
    let mut rows: Vec<String> = lines
        .iter()
        .take(MAX_LINES)
        .map(|line| style(line))
        .collect();
    if total > MAX_LINES {
        rows.push(screen::warning(format!(
            "... diff cut at {MAX_LINES} of {total} lines; run git diff for the rest"
        )));
    }
    rows
}

fn style(line: &str) -> String {
    if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") {
        screen::muted(line)
    } else if line.starts_with('+') {
        screen::success(line)
    } else if line.starts_with('-') {
        screen::danger(line)
    } else if line.starts_with("@@") || line.starts_with("new file") {
        screen::accent(line)
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_diffs_are_cut_with_a_note() {
        let lines: Vec<String> = (0..MAX_LINES + 3).map(|i| format!("+{i}")).collect();
        let rows = render(lines);
        assert_eq!(rows.len(), MAX_LINES + 1);
        assert!(rows.last().unwrap().contains("diff cut at"));
    }
}
