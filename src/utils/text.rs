/// Single-line, length-capped text for menus and summaries; newlines would break the frame.
pub fn preview(value: &str, max: usize) -> String {
    truncate(&value.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

pub fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() > max {
        format!("{}…", value.chars().take(max - 1).collect::<String>())
    } else {
        value.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_joins_lines_and_caps_length() {
        assert_eq!(preview("one\n  two\tthree", 40), "one two three");
        assert_eq!(preview("abcdef", 4), "abc…");
    }
}
