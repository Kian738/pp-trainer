//! Scrolling by the terminal itself.
//!
//! A redraw after one scrolled line sends every moved cell again, and a moved figure means its
//! whole image again. Here the terminal is told to shift the scrolled area (DECSTBM for the
//! rows, DECSLRM for the columns when the area is narrower than the screen, then SU or SD), and
//! the frame it now shows is shifted the same way in our copy of it. The buffer diff then sends
//! only what is new: the rows that came into view.
//!
//! Correctness does not depend on the view report: whatever the terminal shows after the shift
//! is exactly the shifted copy, and the diff repairs every cell that differs from the new frame.
//! The report only says when a shift saves work.

use ratatui::backend::Backend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::{Frame, Terminal};
use std::io::Write;

/// The part of the screen that scrolls, as the frame drew it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    /// Where the scrolled lines are on screen.
    pub rect: Rect,
    /// Index of the line at the top of `rect`.
    pub top: usize,
    /// What is scrolled (the same text with the same layout keeps its key).
    pub key: u64,
}

/// What a frame reports besides its cells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drawn {
    pub view: Option<View>,
    pub cursor: Option<Position>,
}

/// The shift from the last frame to this one: area and lines (positive: the content moved up,
/// the view went down). `None` when nothing scrolled, something else changed, or every line
/// is new anyway.
pub fn plan(last: Option<&View>, now: Option<&View>) -> Option<(Rect, i32)> {
    let (a, b) = (last?, now?);
    if a.key != b.key || a.rect != b.rect {
        return None;
    }
    let d = b.top as i64 - a.top as i64;
    (d != 0 && d.unsigned_abs() < u64::from(b.rect.height)).then_some((b.rect, d as i32))
}

/// Shifts the cells of `rect` by `delta` rows as the terminal does: rows that leave are gone,
/// rows that come in are blank.
pub fn shift(buf: &mut Buffer, rect: Rect, delta: i32) {
    let rect = rect.intersection(buf.area);
    let h = i32::from(rect.height);
    let rows: Vec<i32> = if delta > 0 { (0..h).collect() } else { (0..h).rev().collect() };
    for r in rows {
        let y = rect.y + r as u16;
        let src = r + delta;
        for x in rect.left()..rect.right() {
            if (0..h).contains(&src) {
                let cell = buf[(x, rect.y + src as u16)].clone();
                buf[(x, y)] = cell;
            } else {
                buf[(x, y)].reset();
            }
        }
    }
}

/// The escape that shifts `rect` by `delta` rows. `columns`: the area is narrower than the
/// screen, so left and right margins are set too (DECLRMM on, DECSLRM, and both off again).
pub fn escape(rect: Rect, delta: i32, columns: bool) -> String {
    let mut s = String::new();
    if columns {
        s += &format!("\x1b[?69h\x1b[{};{}s", rect.x + 1, rect.right());
    }
    s += &format!("\x1b[{};{}r", rect.y + 1, rect.bottom());
    s += &if delta > 0 { format!("\x1b[{delta}S") } else { format!("\x1b[{}T", -delta) };
    s += "\x1b[r";
    if columns {
        s += "\x1b[s\x1b[?69l";
    }
    s
}

/// Draws frames, letting the terminal shift what scrolled.
pub struct Painter {
    /// Shift at all (only where it pays: figures drawn as sixel rows).
    on: bool,
    /// The terminal has left and right margins (DECSLRM); without them only full-width areas
    /// are shifted.
    columns: bool,
    last: Option<(Buffer, Option<View>)>,
}

impl Painter {
    pub fn new(on: bool, columns: bool) -> Self {
        Painter { on, columns, last: None }
    }

    /// The screen was changed behind our back: the next frame is drawn plainly.
    pub fn forget(&mut self) {
        self.last = None;
    }

    /// One frame, like `Terminal::draw`; `render` says what scrolled and where the cursor is.
    pub fn draw<B>(&mut self, term: &mut Terminal<B>, render: impl FnOnce(&mut Frame) -> Drawn) -> Result<(), B::Error>
    where
        B: Backend + Write,
        B::Error: From<std::io::Error>,
    {
        term.autoresize()?;
        let mut frame = term.get_frame();
        let drawn = render(&mut frame);
        let screen = frame.area();
        let last = self.last.take();
        if self.on
            && let Some((mut before, view)) = last
            && let Some((rect, delta)) = plan(view.as_ref(), drawn.view.as_ref())
            && before.area == term.current_buffer_mut().area
        {
            let full = rect.x == screen.x && rect.width == screen.width;
            if full || self.columns {
                shift(&mut before, rect, delta);
                // The diff runs against the previous buffer: make that the shifted one.
                let now = std::mem::take(term.current_buffer_mut());
                term.swap_buffers();
                *term.current_buffer_mut() = before;
                term.swap_buffers();
                *term.current_buffer_mut() = now;
                term.backend_mut().write_all(escape(rect, delta, !full).as_bytes())?;
            }
        }
        let kept = self.on.then(|| term.current_buffer_mut().clone());
        term.apply_buffer_with_cursor(drawn.cursor)?;
        self.last = kept.map(|b| (b, drawn.view));
        Ok(())
    }
}

#[cfg(test)]
#[path = "scroll_region_tests.rs"]
mod tests;
