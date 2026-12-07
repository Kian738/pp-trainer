use super::*;
use ratatui::backend::{ClearType, TestBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::Size;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

/// A test terminal that understands the shift escape: it shifts its screen like a real one
/// and counts the cells drawn after it.
struct Screen {
    inner: TestBackend,
    drawn: usize,
    pending: Vec<u8>,
}

impl Screen {
    fn new(w: u16, h: u16) -> Self {
        Screen { inner: TestBackend::new(w, h), drawn: 0, pending: Vec::new() }
    }

    /// Parses `escape` output: margins, then SU or SD.
    fn apply(&mut self) {
        let s = String::from_utf8(std::mem::take(&mut self.pending)).unwrap();
        let nums = |t: &str| -> Vec<u16> { t.split(';').map(|n| n.parse().unwrap()).collect() };
        let mut cols = None;
        let mut rows = None;
        for part in s.split("\x1b[").filter(|p| !p.is_empty()) {
            let (body, cmd) = part.split_at(part.len() - 1);
            match cmd {
                "s" if !body.is_empty() => cols = Some(nums(body)),
                "r" if !body.is_empty() => rows = Some(nums(body)),
                "S" | "T" => {
                    let size = self.inner.buffer().area;
                    let (l, r) = cols.as_ref().map_or((1, size.width), |c| (c[0], c[1]));
                    let rows = rows.as_ref().unwrap();
                    let rect = Rect::new(l - 1, rows[0] - 1, r - l + 1, rows[1] - rows[0] + 1);
                    let n: i32 = body.parse().unwrap();
                    let mut buf = self.inner.buffer().clone();
                    shift(&mut buf, rect, if cmd == "S" { n } else { -n });
                    let cells: Vec<(u16, u16, Cell)> =
                        buf.content.iter().enumerate().map(|(i, c)| { let (x, y) = buf.pos_of(i); (x, y, c.clone()) }).collect();
                    self.inner.draw(cells.iter().map(|(x, y, c)| (*x, *y, c))).unwrap();
                }
                _ => {}
            }
        }
    }
}

impl Write for Screen {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.pending.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Backend for Screen {
    type Error = std::io::Error;
    fn draw<'a, I: Iterator<Item = (u16, u16, &'a Cell)>>(&mut self, content: I) -> std::io::Result<()> {
        self.apply();
        let cells: Vec<_> = content.collect();
        self.drawn += cells.len();
        self.inner.draw(cells.into_iter()).map_err(|e| match e {})
    }
    fn hide_cursor(&mut self) -> std::io::Result<()> {
        Ok(())
    }
    fn show_cursor(&mut self) -> std::io::Result<()> {
        Ok(())
    }
    fn get_cursor_position(&mut self) -> std::io::Result<Position> {
        Ok(Position::ORIGIN)
    }
    fn set_cursor_position<P: Into<Position>>(&mut self, _: P) -> std::io::Result<()> {
        Ok(())
    }
    fn clear(&mut self) -> std::io::Result<()> {
        self.inner.clear().map_err(|e| match e {})
    }
    fn clear_region(&mut self, t: ClearType) -> std::io::Result<()> {
        self.inner.clear_region(t).map_err(|e| match e {})
    }
    fn size(&self) -> std::io::Result<Size> {
        self.inner.size().map_err(|e| match e {})
    }
    fn window_size(&mut self) -> std::io::Result<WindowSize> {
        self.inner.window_size().map_err(|e| match e {})
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.apply();
        Ok(())
    }
}

const TEXT: usize = 40;

/// A screen with a fixed title row and lines `top..` of a text in `rect`.
fn frame(f: &mut Frame, rect: Rect, top: usize) -> Drawn {
    f.render_widget(Paragraph::new("Titel"), Rect::new(0, 0, f.area().width, 1));
    let lines: Vec<Line> = (top..TEXT).map(|i| Line::from(format!("Zeile {i:02}"))).collect();
    f.render_widget(Paragraph::new(lines), rect);
    Drawn { view: Some(View { rect, top, key: 7 }), cursor: None }
}

fn plain(rect: Rect, top: usize, size: (u16, u16)) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
    t.draw(|f| {
        frame(f, rect, top);
    })
    .unwrap();
    t.backend().buffer().clone()
}

#[test]
fn a_scrolled_line_sends_only_the_new_row() {
    for (rect, columns) in [(Rect::new(0, 1, 20, 8), false), (Rect::new(4, 1, 10, 8), true)] {
        let mut term = Terminal::new(Screen::new(20, 10)).unwrap();
        let mut p = Painter::new(true, columns);
        p.draw(&mut term, |f| frame(f, rect, 0)).unwrap();
        let mut was = 0usize;
        for top in [1, 2, 3, 2, 5, 4] {
            term.backend_mut().drawn = 0;
            p.draw(&mut term, |f| frame(f, rect, top)).unwrap();
            // What is on screen is the plain frame, cell for cell.
            assert_eq!(term.backend().inner.buffer(), &plain(rect, top, (20, 10)), "top {top}");
            // N lines down send N rows ("Zeile NN", 8 cells each), not the whole area.
            let moved = top.abs_diff(was);
            assert!(term.backend().drawn <= moved * 8, "top {top}: {} cells", term.backend().drawn);
            was = top;
        }
    }
}

#[test]
fn without_margins_a_narrow_area_is_drawn_plainly_and_still_right() {
    let rect = Rect::new(4, 1, 10, 8);
    let mut term = Terminal::new(Screen::new(20, 10)).unwrap();
    let mut p = Painter::new(true, false);
    p.draw(&mut term, |f| frame(f, rect, 0)).unwrap();
    p.draw(&mut term, |f| frame(f, rect, 1)).unwrap();
    assert!(term.backend().pending.is_empty());
    assert_eq!(term.backend().inner.buffer(), &plain(rect, 1, (20, 10)));
}

#[test]
fn only_the_same_text_in_the_same_place_is_shifted() {
    let v = |top, key, y| View { rect: Rect::new(0, y, 10, 5), top, key };
    assert_eq!(plan(Some(&v(0, 1, 0)), Some(&v(2, 1, 0))), Some((Rect::new(0, 0, 10, 5), 2)));
    assert_eq!(plan(Some(&v(4, 1, 0)), Some(&v(1, 1, 0))), Some((Rect::new(0, 0, 10, 5), -3)));
    // Other text, other place, nothing moved, or a jump past the area: drawn plainly.
    assert_eq!(plan(Some(&v(0, 1, 0)), Some(&v(1, 2, 0))), None);
    assert_eq!(plan(Some(&v(0, 1, 0)), Some(&v(1, 1, 1))), None);
    assert_eq!(plan(Some(&v(3, 1, 0)), Some(&v(3, 1, 0))), None);
    assert_eq!(plan(Some(&v(0, 1, 0)), Some(&v(5, 1, 0))), None);
    assert_eq!(plan(None, Some(&v(1, 1, 0))), None);
}

#[test]
fn the_escape_sets_and_clears_the_margins() {
    let r = Rect::new(4, 2, 10, 6);
    assert_eq!(escape(r, 2, false), "\x1b[3;8r\x1b[2S\x1b[r");
    assert_eq!(escape(r, -1, true), "\x1b[?69h\x1b[5;14s\x1b[3;8r\x1b[1T\x1b[r\x1b[s\x1b[?69l");
}

#[test]
fn off_is_a_plain_draw() {
    let rect = Rect::new(0, 1, 20, 8);
    let mut term = Terminal::new(Screen::new(20, 10)).unwrap();
    let mut p = Painter::new(false, true);
    p.draw(&mut term, |f| frame(f, rect, 0)).unwrap();
    p.draw(&mut term, |f| frame(f, rect, 1)).unwrap();
    assert!(term.backend().pending.is_empty());
    assert_eq!(term.backend().inner.buffer(), &plain(rect, 1, (20, 10)));
}
