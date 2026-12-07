//! Inline figures. Sixel, Kitty or iTerm2 only; without one of them the figure opens in the
//! viewer. Never halfblocks: tables and diagrams are unreadable at that resolution.
//!
//! A figure is scaled and encoded once per size, on a worker thread, and kept sliced by rows:
//! when only part of it is on screen, the slices of the visible rows are drawn. Scrolling never
//! re-encodes. With sixel each row is its own image, so a terminal that shifts the screen
//! itself (`scroll_region`) moves the figure without it being sent again.

use crate::term::{DEFAULT_CELL, Env, Graphics, Query, protocol_choice};
use encoder::{Encoded, Encoder, Job, SizeKey};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use ratatui_image::picker::{Capability, Picker, ProtocolType};
use ratatui_image::sliced::{SignedPosition, SlicedImage};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod encoder;
mod rows;

/// How long the terminal gets to answer the capability query. Windows Terminal answers in
/// about 5 ms; a terminal that stays silent costs this much once at start.
const QUERY_TIMEOUT_MS: i32 = 150;

/// Encoded figures kept at once (one per figure and size); past this the cache is emptied and
/// refilled, so memory stays bounded.
const SLICED_CACHE: usize = 16;

/// The figures of the example on screen, loaded once and kept.
pub struct Gallery {
    picker: Option<Picker>,
    cell: (u16, u16),
    /// The terminal's background colour when it told us; figures are drawn onto it.
    bg: Option<[u8; 3]>,
    /// Sixel drawn as one image per cell row.
    rows: bool,
    /// Pixel sizes, from the file headers.
    px: HashMap<PathBuf, Option<(u32, u32)>>,
    ready: HashMap<SizeKey, Option<Encoded>>,
    /// Sent to the worker, not back yet.
    pending: HashSet<SizeKey>,
    /// Started at the first figure.
    worker: Option<Encoder>,
    /// How often a figure was scaled and encoded (scrolling must not add to it).
    encodes: usize,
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

impl Gallery {
    /// No inline figures: F2 opens the viewer.
    pub fn off() -> Self {
        Gallery::new(None, DEFAULT_CELL, None, false)
    }

    fn new(picker: Option<Picker>, cell: (u16, u16), bg: Option<[u8; 3]>, rows: bool) -> Self {
        Gallery {
            picker,
            cell,
            bg,
            rows,
            px: HashMap::new(),
            ready: HashMap::new(),
            pending: HashSet::new(),
            worker: None,
            encodes: 0,
        }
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
        // Inside tmux a sixel row would be wrapped and passed through: keep ratatui-image's own.
        let rows = choice == Graphics::Sixel && std::env::var_os("TMUX").is_none();
        Gallery::new(Some(p), cell, bg, rows)
    }

    /// Figures are sixel rows, which a terminal that shifts the screen moves for free.
    pub fn sixel_rows(&self) -> bool {
        self.rows && self.picker.is_some()
    }

    /// Pixels of one cell, as the figures are sized for.
    pub fn cell(&self) -> (u16, u16) {
        self.cell
    }

    pub fn active(&self) -> bool {
        self.picker.is_some()
    }

    /// Cells the figure takes within `max`; `None` when it cannot be read or drawn.
    pub fn size(&mut self, path: &Path, max: (u16, u16)) -> Option<(u16, u16)> {
        self.picker.as_ref()?;
        let px = (*self.px.entry(path.to_path_buf()).or_insert_with(|| image_px(path)))?;
        Some(fit_cells(px, self.cell, max))
    }

    /// Draws rows `first..first + area.height` of the figure, fitted to `total` rows, into
    /// `area` (whose width is the figure's width in columns). The figure is encoded once per
    /// size, in the background; until then its rows stay blank.
    pub fn draw_band(&mut self, f: &mut Frame, path: &Path, area: Rect, first: u16, total: u16) {
        let key = SizeKey { path: path.to_path_buf(), cols: area.width, total };
        match self.ready.get(&key) {
            Some(Some(Encoded::Rows(r))) => rows::render(r, area, first, f.buffer_mut()),
            Some(Some(Encoded::Sliced(p))) => {
                let top = -i16::try_from(first).unwrap_or(i16::MAX);
                f.render_widget(SlicedImage::new(p, SignedPosition { x: 0, y: top }), area);
            }
            Some(None) => {}
            None => self.request(key),
        }
    }

    fn request(&mut self, key: SizeKey) {
        let Some(picker) = self.picker.clone() else { return };
        if self.pending.contains(&key) {
            return;
        }
        self.encodes += 1;
        let job = Job { key: key.clone(), picker, cell: self.cell, bg: self.bg, rows: self.rows };
        self.worker.get_or_insert_with(Encoder::spawn).send(job);
        self.pending.insert(key);
    }

    /// Takes what the worker finished; true when a figure became ready (draw again).
    pub fn poll(&mut self) -> bool {
        let Some(w) = &self.worker else { return false };
        let done: Vec<_> = w.ready().collect();
        let any = !done.is_empty();
        for (key, out) in done {
            self.keep(key, out);
        }
        any
    }

    fn keep(&mut self, key: SizeKey, out: Option<Encoded>) {
        self.pending.remove(&key);
        if self.ready.len() >= SLICED_CACHE {
            self.ready.clear();
        }
        self.ready.insert(key, out);
    }

    /// A figure is being encoded: the loop looks again soon.
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Waits until every figure sent is ready (tests).
    #[cfg(test)]
    fn settle(&mut self) {
        while self.busy() {
            let Some((key, out)) = self.worker.as_ref().and_then(Encoder::wait) else { break };
            self.keep(key, out);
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

    /// Regression: every scroll step cropped, rescaled and re-encoded the visible band, so
    /// scrolling over a figure lagged and the figure flashed. Now one encode per figure and size.
    #[test]
    fn scrolling_a_figure_encodes_it_once() {
        let dir = std::env::temp_dir().join(format!("pp-fig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.png");
        image::RgbaImage::from_pixel(80, 160, image::Rgba([0, 0, 0, 255])).save(&path).unwrap();
        let mut g = Gallery::new(Some(Picker::halfblocks()), (10, 20), None, false);
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(20, 10)).unwrap();
        for first in 0..8u16 {
            term.draw(|f| g.draw_band(f, &path, Rect::new(0, 0, 8, 8 - first), first, 8)).unwrap();
            g.settle();
        }
        assert_eq!(g.encodes, 1);
        // Another size is another encode.
        term.draw(|f| g.draw_band(f, &path, Rect::new(0, 0, 4, 4), 0, 4)).unwrap();
        assert_eq!(g.encodes, 2);
    }

    /// The screen never waits for an image: the first frame draws without it, the worker
    /// reports it ready, the next frame has it.
    #[test]
    fn a_figure_arrives_after_the_frame_that_asked_for_it() {
        let dir = std::env::temp_dir().join(format!("pp-fig-bg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.png");
        image::RgbaImage::from_pixel(40, 60, image::Rgba([200, 0, 0, 255])).save(&path).unwrap();
        let mut g = Gallery::new(Some(Picker::halfblocks()), (10, 20), None, true);
        assert_eq!(g.size(&path, (20, 20)), Some((4, 3)));
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(20, 10)).unwrap();
        term.draw(|f| g.draw_band(f, &path, Rect::new(0, 0, 4, 3), 0, 3)).unwrap();
        assert!(g.busy());
        assert_eq!(term.backend().buffer()[(0, 0)].symbol(), " ");
        while !g.poll() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!g.busy());
        term.draw(|f| g.draw_band(f, &path, Rect::new(0, 0, 4, 3), 0, 3)).unwrap();
        assert!(term.backend().buffer()[(0, 0)].symbol().contains("\x1bP"));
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
