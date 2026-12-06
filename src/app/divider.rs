//! Dragging the line between the code and the task. The width follows the pointer live,
//! snaps back to the automatic width near it, and is kept when he lets go.

use super::*;

/// Within this many columns of the automatic width the divider snaps to it.
const DETENT: u16 = 2;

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

    /// He let go: the width is kept for the next start.
    pub fn end_drag(&mut self) -> bool {
        if let Some(r) = self.reader.as_mut() {
            return r.drag.take().is_some();
        }
        if !std::mem::take(&mut self.dragging) {
            return false;
        }
        let _ = self.store.save(&self.state);
        true
    }
}
