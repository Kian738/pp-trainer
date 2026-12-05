//! Inline figures. Sixel, Kitty or iTerm2 only; without one of them the figure opens in the
//! viewer. Never halfblocks: tables and diagrams are unreadable at that resolution.

use crate::term::{DEFAULT_CELL, Env, Graphics, Query, protocol_choice};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{Resize, StatefulImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How long the terminal gets to answer the capability query. Windows Terminal answers in
/// about 5 ms; a terminal that stays silent costs this much once at start.
const QUERY_TIMEOUT_MS: i32 = 150;

struct Loaded {
    px: (u32, u32),
    proto: StatefulProtocol,
}

/// The figures of the example on screen, loaded once and kept.
pub struct Gallery {
    picker: Option<Picker>,
    cell: (u16, u16),
    cache: HashMap<PathBuf, Option<Loaded>>,
}

fn protocol_type(g: Graphics) -> ProtocolType {
    match g {
        Graphics::Sixel => ProtocolType::Sixel,
        Graphics::Kitty => ProtocolType::Kitty,
        Graphics::Iterm2 => ProtocolType::Iterm2,
    }
}

fn graphics_of(t: ProtocolType) -> Option<Graphics> {
    match t {
        ProtocolType::Sixel => Some(Graphics::Sixel),
        ProtocolType::Kitty => Some(Graphics::Kitty),
        ProtocolType::Iterm2 => Some(Graphics::Iterm2),
        ProtocolType::Halfblocks => None,
    }
}

/// Columns and rows an image of `px` pixels takes in cells of `cell` pixels, shrunk to fit
/// `max` (never enlarged).
pub fn fit_cells(px: (u32, u32), cell: (u16, u16), max: (u16, u16)) -> (u16, u16) {
    let (w, h) = (f64::from(px.0.max(1)), f64::from(px.1.max(1)));
    let (cw, ch) = (f64::from(cell.0.max(1)), f64::from(cell.1.max(1)));
    let scale = 1f64.min(f64::from(max.0) * cw / w).min(f64::from(max.1) * ch / h);
    let cols = ((w * scale / cw).ceil() as u16).clamp(1, max.0.max(1));
    let rows = ((h * scale / ch).ceil() as u16).clamp(1, max.1.max(1));
    (cols, rows)
}

impl Gallery {
    /// No inline figures: F2 opens the viewer.
    pub fn off() -> Self {
        Gallery { picker: None, cell: DEFAULT_CELL, cache: HashMap::new() }
    }

    /// Asks the terminal (once, after raw mode is on and before the first key is read) and
    /// decides with [`protocol_choice`].
    pub fn detect(env: &Env) -> Self {
        let options = QueryStdioOptions { timeout_ms: QUERY_TIMEOUT_MS, ..QueryStdioOptions::default() };
        let mut picker = Picker::from_query_stdio_with_options(options).ok();
        let query = picker.as_ref().map(|p| {
            let f = p.font_size();
            Query { protocol: graphics_of(p.protocol_type()), cell: (f.width > 0 && f.height > 0).then_some((f.width, f.height)) }
        });
        let Some(choice) = protocol_choice(env, query.as_ref()) else { return Gallery::off() };
        let cell = query.and_then(|q| q.cell).unwrap_or(DEFAULT_CELL);
        let p = picker.get_or_insert_with(Picker::halfblocks);
        p.set_protocol_type(protocol_type(choice));
        Gallery { picker, cell, cache: HashMap::new() }
    }

    pub fn active(&self) -> bool {
        self.picker.is_some()
    }

    fn load(&mut self, path: &Path) -> Option<&mut Loaded> {
        let picker = self.picker.as_ref()?;
        self.cache
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                let img = image::ImageReader::open(path).ok()?.decode().ok()?;
                let px = (img.width(), img.height());
                Some(Loaded { px, proto: picker.new_resize_protocol(img) })
            })
            .as_mut()
    }

    /// Cells the figure takes within `max`; `None` when it cannot be read or drawn.
    pub fn size(&mut self, path: &Path, max: (u16, u16)) -> Option<(u16, u16)> {
        let cell = self.cell;
        self.load(path).map(|l| fit_cells(l.px, cell, max))
    }

    /// Draws the figure into `area` (from [`Gallery::size`]).
    pub fn draw(&mut self, f: &mut Frame, path: &Path, area: Rect) {
        if let Some(l) = self.load(path) {
            f.render_stateful_widget(StatefulImage::default().resize(Resize::Fit(None)), area, &mut l.proto);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_shrink_to_the_panel_and_keep_their_shape() {
        // 1000x500 px in 10x20 cells: 100x25 cells at full size; the width allows 50.
        assert_eq!(fit_cells((1000, 500), (10, 20), (50, 20)), (50, 13));
        // A tall image is limited by the rows.
        assert_eq!(fit_cells((100, 400), (10, 20), (50, 10)), (5, 10));
        // Small images are not enlarged.
        assert_eq!(fit_cells((100, 40), (10, 20), (50, 20)), (10, 2));
        assert_eq!(fit_cells((0, 0), (0, 0), (0, 0)), (1, 1));
    }

    #[test]
    fn halfblocks_are_never_a_choice() {
        assert_eq!(graphics_of(ProtocolType::Halfblocks), None);
        assert_eq!(graphics_of(protocol_type(Graphics::Kitty)), Some(Graphics::Kitty));
    }

    #[test]
    fn without_a_protocol_nothing_is_active() {
        let mut g = Gallery::off();
        assert!(!g.active());
        assert_eq!(g.size(Path::new("x.png"), (10, 10)), None);
    }
}
