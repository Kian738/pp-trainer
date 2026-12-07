//! Dragging the line between the code and the task, and the top border of the output pane. The
//! width (or height) follows the pointer live, snaps back to the automatic one near it, and is
//! kept when he lets go.

use super::*;

/// Within this many columns of the automatic width the divider snaps to it.
const DETENT: u16 = 2;

/// Within this many rows of the automatic height the output pane snaps to it.
const ROW_DETENT: u16 = 1;

impl App {
    /// The held divider is at code width `width`; `auto` is the automatic width.
    /// Returns true when the width changed (the screen is drawn again only then).
    pub fn drag_to(&mut self, width: u16, auto: u16) -> bool {
        if !self.dragging {
            return false;
        }
        let next = (width.abs_diff(auto) > DETENT).then_some(width);
        let changed = self.state.code_width != next;
        self.state.code_width = next;
        changed
    }

    /// The held output border is at pane height `rows` (border rows included); `auto` is the
    /// automatic height. Returns true when the height changed. The drawing clamps it to what fits.
    pub fn drag_output_to(&mut self, rows: u16, auto: u16) -> bool {
        if !self.dragging_output {
            return false;
        }
        let next = (rows.abs_diff(auto) > ROW_DETENT).then_some(rows);
        let changed = self.state.output_rows != next;
        self.state.output_rows = next;
        changed
    }

    /// He let go: the width or height is kept for the next start.
    pub fn end_drag(&mut self) -> bool {
        if self.read_mark_held() {
            return self.drop_read_mark();
        }
        if let Some(r) = self.reader.as_mut() {
            return r.drag.take().is_some();
        }
        let (a, b) = (std::mem::take(&mut self.dragging), std::mem::take(&mut self.dragging_output));
        if !(a || b) {
            return false;
        }
        let _ = self.store.save(&self.state);
        true
    }
}
