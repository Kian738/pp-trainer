//! Inline figures. Sixel, Kitty or iTerm2 only; without one of them the figure opens in the
//! viewer. Never halfblocks: tables and diagrams are unreadable at that resolution.
//!
//! A figure is drawn as bands: when only part of it is on screen, the matching pixel rows are
//! cropped out and drawn alone, so a figure never vanishes while it is being scrolled.

use crate::term::{DEFAULT_CELL, Env, Graphics, Query, protocol_choice};
use image::DynamicImage;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use ratatui_image::picker::{Capability, Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{Resize, StatefulImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How long the terminal gets to answer the capability query. Windows Terminal answers in
/// about 5 ms; a terminal that stays silent costs this much once at start.
const QUERY_TIMEOUT_MS: i32 = 150;

/// Band protocols kept at once. Scrolling makes a new band per line; past this the cache is
/// emptied and refilled, so memory stays bounded.
const BAND_CACHE: usize = 32;

struct Loaded {
    px: (u32, u32),
    img: DynamicImage,
}

/// Which rows of a figure are drawn: `first` and `rows` of the `total` rows it is fitted to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BandKey {
    path: PathBuf,
    first: u16,
    rows: u16,
    cols: u16,
    total: u16,
}

/// The figures of the example on screen, loaded once and kept.
pub struct Gallery {
    picker: Option<Picker>,
    cell: (u16, u16),
    /// The terminal's background colour when it told us; figures are drawn onto it.
    bg: Option<[u8; 3]>,
    cache: HashMap<PathBuf, Option<Loaded>>,
    bands: HashMap<BandKey, StatefulProtocol>,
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

/// Pixel size of an image file, from its header (nothing is decoded).
pub fn image_px(path: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path).ok()?.into_dimensions().ok()
}

/// The rows of a figure that are on screen. The figure occupies `fig_rows` rows from line
/// `fig_top`; the view shows lines `start..end`. Returns `(first figure row shown, rows shown,
/// screen row offset of the first one)`, or `None` when nothing of it is on screen.
pub fn visible_band(fig_top: usize, fig_rows: usize, start: usize, end: usize) -> Option<(u16, u16, usize)> {
    let lo = fig_top.max(start);
    let hi = (fig_top + fig_rows).min(end);
    (hi > lo).then(|| ((lo - fig_top) as u16, (hi - lo) as u16, lo - start))
}

/// Pixel rows `y0..y1` of an image `px_h` high that belong to rows `first..first + count` of
/// the `total` rows it is drawn in. Never empty and never past the image.
pub fn band_px(px_h: u32, total: u16, first: u16, count: u16) -> (u32, u32) {
    let total = u64::from(total.max(1));
    let px_h = u64::from(px_h.max(1));
    let at = |row: u64| ((row.min(total) * px_h) / total) as u32;
    let y0 = at(u64::from(first)).min(px_h as u32 - 1);
    let y1 = at(u64::from(first) + u64::from(count.max(1))).min(px_h as u32);
    (y0, y1.max(y0 + 1).min(px_h as u32))
}

impl Gallery {
    /// No inline figures: F2 opens the viewer.
    pub fn off() -> Self {
        Gallery { picker: None, cell: DEFAULT_CELL, bg: None, cache: HashMap::new(), bands: HashMap::new() }
    }

    /// Asks the terminal (once, after raw mode is on and before the first key is read) and
    /// decides with [`protocol_choice`].
    pub fn detect(env: &Env) -> Self {
        let options = QueryStdioOptions { timeout_ms: QUERY_TIMEOUT_MS, terminal_background_color_osc: true, ..QueryStdioOptions::default() };
        let mut picker = Picker::from_query_stdio_with_options(options).ok();
        let bg = picker.as_ref().and_then(|p| {
            p.capabilities().iter().find_map(|c| match c {
                Capability::Background(r, g, b) => Some([*r, *g, *b]),
                _ => None,
            })
        });
        let query = picker.as_ref().map(|p| {
            let f = p.font_size();
            Query { protocol: graphics_of(p.protocol_type()), cell: (f.width > 0 && f.height > 0).then_some((f.width, f.height)) }
        });
        let Some(choice) = protocol_choice(env, query.as_ref()) else { return Gallery::off() };
        let mut p = picker.take().unwrap_or_else(Picker::halfblocks);
        p.set_protocol_type(protocol_type(choice));
        // One cell size for both: the rows and columns we reserve here are the cells the picker
        // sizes the pixels it sends for. (Halfblocks and the fallback use the default cell.)
        let f = p.font_size();
        let cell = if f.width > 0 && f.height > 0 { (f.width, f.height) } else { DEFAULT_CELL };
        Gallery { picker: Some(p), cell, bg, cache: HashMap::new(), bands: HashMap::new() }
    }

    /// Pixels of one cell, as the figures are sized for.
    pub fn cell(&self) -> (u16, u16) {
        self.cell
    }

    pub fn active(&self) -> bool {
        self.picker.is_some()
    }

    fn load(&mut self, path: &Path) -> Option<&Loaded> {
        self.picker.as_ref()?;
        let bg = self.bg;
        self.cache
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                let mut img = image::ImageReader::open(path).ok()?.decode().ok()?;
                if let Some(bg) = bg {
                    let mut rgba = img.to_rgba8();
                    crate::recolor::onto_background(&mut rgba, bg);
                    img = DynamicImage::ImageRgba8(rgba);
                }
                let px = (img.width(), img.height());
                Some(Loaded { px, img })
            })
            .as_ref()
    }

    /// Cells the figure takes within `max`; `None` when it cannot be read or drawn.
    pub fn size(&mut self, path: &Path, max: (u16, u16)) -> Option<(u16, u16)> {
        let cell = self.cell;
        self.load(path).map(|l| fit_cells(l.px, cell, max))
    }

    /// Draws rows `first..first + area.height` of the figure, fitted to `total` rows, into
    /// `area` (whose width is the figure's width in columns).
    pub fn draw_band(&mut self, f: &mut Frame, path: &Path, area: Rect, first: u16, total: u16) {
        let key = BandKey { path: path.to_path_buf(), first, rows: area.height, cols: area.width, total };
        if !self.bands.contains_key(&key) {
            let Some(proto) = self.band_protocol(path, first, area.height, total) else { return };
            if self.bands.len() >= BAND_CACHE {
                self.bands.clear();
            }
            self.bands.insert(key.clone(), proto);
        }
        if let Some(p) = self.bands.get_mut(&key) {
            f.render_stateful_widget(StatefulImage::default().resize(Resize::Fit(None)), area, p);
        }
    }

    /// A protocol for the pixel band of rows `first..first + rows` (see [`band_px`]).
    fn band_protocol(&mut self, path: &Path, first: u16, rows: u16, total: u16) -> Option<StatefulProtocol> {
        self.load(path)?;
        let picker = self.picker.as_ref()?;
        let img = &self.cache.get(path)?.as_ref()?.img;
        let (y0, y1) = band_px(img.height(), total, first, rows);
        let crop = img.crop_imm(0, y0, img.width(), y1 - y0);
        Some(picker.new_resize_protocol(crop))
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
    fn a_half_visible_figure_shows_its_visible_half() {
        // Figure at lines 10..20, view shows 15..30: rows 5..10 of the figure, at screen row 0.
        assert_eq!(visible_band(10, 10, 15, 30), Some((5, 5, 0)));
        // View ends inside the figure: its top rows, placed below the view's top.
        assert_eq!(visible_band(10, 10, 0, 14), Some((0, 4, 10)));
        // Figure fully inside the view: all rows.
        assert_eq!(visible_band(10, 4, 0, 30), Some((0, 4, 10)));
        // Nothing on screen.
        assert_eq!(visible_band(10, 4, 0, 10), None);
        assert_eq!(visible_band(10, 4, 14, 30), None);
    }

    #[test]
    fn bands_cover_the_figure_without_gaps() {
        // 1000 px high in 10 rows: each row is 100 px.
        assert_eq!(band_px(1000, 10, 0, 10), (0, 1000));
        assert_eq!(band_px(1000, 10, 5, 2), (500, 700));
        // Tiny image: a band is never empty, never past the end.
        assert_eq!(band_px(3, 10, 9, 1), (2, 3));
        assert_eq!(band_px(1, 10, 0, 1), (0, 1));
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
