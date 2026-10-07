use anyhow::Result;

use crate::{git, screens::viewer, tui::screen};

/// Most diff lines drawn. Past this the list is cut and says so. git still reads the whole diff first.
const MAX_LINES: usize = 5000;

/// Shows what the next commit will include, scrollable.
pub fn diff_screen() -> Result<()> {
    let (title, rows) = match git::pending_changes() {
        Ok(lines) => {
            let rows = render(lines);
            let title = if rows.is_empty() {
                screen::success("No changes to commit")
            } else {
                screen::accent("Changes the next commit will include")
            };
            (title, rows)
        }
        Err(error) => (
            screen::danger("Could not read the diff"),
            vec![screen::danger(format!("{error:#}"))],
        ),
    };
    viewer::scroll(title, &rows)
}

fn render(lines: Vec<String>) -> Vec<String> {
    let total = lines.len();
    let mut rows: Vec<String> = lines
        .iter()
        .take(MAX_LINES)
        // CRLF files end each line with a carriage return; drop it so it does not show as '?'.
        .map(|line| style(&sanitize(line.strip_suffix('\r').unwrap_or(line))))
        .collect();
    if total > MAX_LINES {
        rows.push(screen::warning(format!(
            "... diff cut at {MAX_LINES} of {total} lines; run git diff for the rest"
        )));
    }
    rows
}

/// Makes file content safe to draw. Tabs become spaces; other control characters, including
/// ESC that starts terminal escape sequences, become '?'.
fn sanitize(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if c == '\t' {
            out.push_str("    ");
        } else if c.is_control() {
            out.push('?');
        } else {
            out.push(c);
        }
    }
    out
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
    fn control_characters_cannot_reach_the_frame() {
        assert_eq!(sanitize("a\tb"), "a    b");
        assert_eq!(sanitize("x\u{1b}[2Jy\r"), "x?[2Jy?");
    }

    #[test]
    fn crlf_line_endings_do_not_show_as_question_marks() {
        let rows = render(vec!["+let x = 1;\r".to_string()]);
        assert!(!rows[0].contains('?'), "{:?}", rows[0]);
    }

    #[test]
    fn long_diffs_are_cut_with_a_note() {
        let lines: Vec<String> = (0..MAX_LINES + 3).map(|i| format!("+{i}")).collect();
        let rows = render(lines);
        assert_eq!(rows.len(), MAX_LINES + 1);
        assert!(rows.last().unwrap().contains("diff cut at"));
    }
}
