//! Side-panel animations for wide terminals. Each row is a pure function of its row number,
//! the width it must fill and the animation tick, so frames stay in step with the screen.

/// One row of the left gutter: a commit graph whose trunk and commit dots flow upward.
pub fn left_row(row: u16, width: usize, tick: u64) -> String {
    let mut cells = vec![' '; width];
    let lane = width / 2;
    let phase = (row as u64 + tick) % 4;
    if let Some(cell) = cells.get_mut(lane) {
        *cell = if phase == 0 { '*' } else { '|' };
    }
    // A short branch leaves the trunk on one row in four.
    if phase == 1 {
        if let Some(cell) = cells.get_mut(lane + 1) {
            *cell = '\\';
        }
    }
    cells.into_iter().collect()
}

/// One row of the right gutter: a wave that rolls sideways as the tick advances.
pub fn right_row(row: u16, width: usize, tick: u64) -> String {
    let mut cells = vec![' '; width];
    if width > 0 {
        let centre = (width - 1) as f32 / 2.0;
        let swing = (width as f32 / 2.0 - 1.0).max(0.0);
        let angle = row as f32 * 0.6 + tick as f32 * 0.5;
        let at = (centre + angle.sin() * swing)
            .round()
            .clamp(0.0, (width - 1) as f32) as usize;
        cells[at] = '*';
        if at > 0 {
            cells[at - 1] = '~';
        }
    }
    cells.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_fills_exactly_its_width_and_moves_over_time() {
        for tick in 0..8 {
            assert_eq!(left_row(3, 20, tick).chars().count(), 20);
            assert_eq!(right_row(3, 20, tick).chars().count(), 20);
        }
        assert_ne!(left_row(0, 20, 0), left_row(0, 20, 1));
        assert_ne!(right_row(0, 20, 0), right_row(0, 20, 1));
        // Narrow gutters must not panic.
        assert_eq!(left_row(0, 1, 0).chars().count(), 1);
        assert_eq!(right_row(0, 0, 0), "");
    }
}
