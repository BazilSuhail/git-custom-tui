/// First row to draw so that `selected` stays on screen, for a list of `total` rows shown
/// `visible` at a time. The selection sits at the bottom edge once the list has scrolled.
pub fn window_start(selected: usize, total: usize, visible: usize) -> usize {
    if visible == 0 || total <= visible {
        return 0;
    }
    (selected + 1).saturating_sub(visible).min(total - visible)
}

#[cfg(test)]
mod tests {
    use super::window_start;

    #[test]
    fn selection_stays_inside_the_window() {
        assert_eq!(window_start(0, 10, 3), 0);
        assert_eq!(window_start(2, 10, 3), 0);
        assert_eq!(window_start(3, 10, 3), 1);
        assert_eq!(window_start(9, 10, 3), 7, "never scrolls past the end");
        assert_eq!(window_start(4, 3, 10), 0, "short lists do not scroll");
        assert_eq!(window_start(4, 10, 0), 0, "no room means no window");
    }
}
