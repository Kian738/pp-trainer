//! How wide the two columns are and how wide the task text may run. Pure, so the split is tested
//! without a terminal.

use ratatui::layout::Rect;

/// The code pane never gets less than this: a short example still needs room for its title.
pub const MIN_CODE: u16 = 44;

/// Longest line of task text. A wider panel centres the text instead of stretching the lines.
pub const MEASURE: u16 = 72;

/// Width of the code pane in a row `total` columns wide: the longest code line with its gutter
/// (change mark, line number, two spaces), borders and 4 columns of air, at least `MIN_CODE`, at most half.
pub fn code_width(total: u16, longest: usize, number_width: usize) -> u16 {
    let want = longest.saturating_add(number_width + 3 + 2 + 4).min(u16::MAX as usize) as u16;
    let max = total / 2;
    want.max(MIN_CODE.min(max)).min(max)
}

/// (code pane, task panel) widths for a row `total` columns wide. The task column gets the rest.
pub fn split(total: u16, longest: usize, number_width: usize) -> (u16, u16) {
    let code = code_width(total, longest, number_width);
    (code, total - code)
}

/// The narrowest either column may be dragged to.
pub const MIN_DRAG: u16 = 24;

/// The code width he dragged to, kept inside the row: both columns stay at least `MIN_DRAG`.
pub fn dragged(total: u16, want: u16) -> u16 {
    want.clamp(MIN_DRAG.min(total / 2), total.saturating_sub(MIN_DRAG).max(total / 2))
}

/// The task text's area inside the panel's `inner`: at most `MEASURE` columns, centred.
pub fn text_area(inner: Rect) -> Rect {
    let width = inner.width.min(MEASURE);
    Rect { x: inner.x + (inner.width - width) / 2, width, ..inner }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_example_gets_the_minimum_and_the_task_the_rest() {
        // Longest line 30 columns, one-digit numbers: 30 + 1 + 3 + 2 + 4 = 40, so the minimum applies.
        assert_eq!(split(110, 30, 1), (44, 66));
    }

    #[test]
    fn a_long_line_gets_its_width_up_to_half() {
        assert_eq!(code_width(200, 60, 2), 71, "60 + 2 + 3 + 2 + 4");
        assert_eq!(code_width(110, 60, 2), 55, "half of 110, never more");
        assert_eq!(code_width(110, 200, 2), 55, "never more than half");
    }

    #[test]
    fn the_task_column_takes_the_larger_share() {
        for total in [100u16, 120, 160, 200] {
            let (code, task) = split(total, 40, 2);
            assert_eq!(code + task, total);
            assert!(task >= code, "{total}: {code} {task}");
        }
    }

    #[test]
    fn text_is_capped_and_centred() {
        let wide = text_area(Rect::new(10, 2, 90, 20));
        assert_eq!((wide.x, wide.width), (19, 72), "(90 - 72) / 2 = 9 columns of padding on the left");
        let narrow = text_area(Rect::new(0, 0, 50, 5));
        assert_eq!((narrow.x, narrow.width), (0, 50));
    }
}
