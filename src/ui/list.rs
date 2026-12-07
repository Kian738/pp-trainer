//! The list of all examples (Strg+L), drawn over the trainer. The pure rows are in `crate::list`.

use super::{bold, dim};
use crate::list::{Overlay, Row};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

/// Widest the box gets; narrower terminals get the full width.
const MAX_WIDTH: u16 = 90;

/// The box for a frame of `area`: centred, two rows less than the full height.
pub fn rect(area: Rect) -> Rect {
    rect_h(area, area.height.saturating_sub(2).max(3))
}

/// The box with a given height (kept inside `area`), centred like `rect`.
pub fn rect_h(area: Rect, height: u16) -> Rect {
    let width = area.width.min(MAX_WIDTH);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

/// Draws the list and returns its box (the wheel scrolls it). `rows` gets the screen rectangle
/// and the row index of every example row on screen (for hover and click). `hover` is the row
/// under a pointer that moved: it gets a `›` mark, never the selection (the keys own that).
pub fn draw(f: &mut Frame, ov: &Overlay, area: Rect, hover: Option<usize>, rows: &mut Vec<(Rect, usize)>) -> Rect {
    let r = rect(area);
    f.render_widget(Clear, super::margin(r, area));
    let mut block = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(Span::styled(" Beispiele ", bold()));
    if let Some(t) = closing(r.width, &[" ↑ ↓ wählen · Enter öffnen · Esc schließen ", " Enter öffnen · Esc schließt ", " Esc schließt "]) {
        block = block.title_bottom(Line::from(Span::styled(t, dim())).right_aligned());
    }
    let inner = block.inner(r);
    f.render_widget(block, r);
    let view = inner.height as usize;
    let top = ov.scroll_to_cursor(view);
    let width = inner.width as usize;
    let visible = ov.rows.iter().enumerate().skip(top).take(view);
    for (i, row) in visible.clone() {
        if matches!(row, Row::Item(_)) {
            rows.push((Rect { x: inner.x, y: inner.y + (i - top) as u16, width: inner.width, height: 1 }, i));
        }
    }
    let lines: Vec<Line> = visible.map(|(i, row)| row_line(row, i == ov.cursor, hover == Some(i), width)).collect();
    f.render_widget(Paragraph::new(lines), inner);
    r
}

/// The first of `candidates` (longest first) that fits on the bottom border with a corner and a
/// bar of border on each side: a title never runs onto the corners or gets cut.
pub fn closing<'a>(box_width: u16, candidates: &[&'a str]) -> Option<&'a str> {
    candidates.iter().copied().find(|t| t.chars().count() + 4 <= box_width as usize)
}

/// Widths of the columns (name, title, state, kind) for a row `width` wide. The kind word and the
/// name are never cut; the state shrinks first, then the title.
fn columns(width: usize) -> (usize, usize, usize, usize) {
    const NAME: usize = 8;
    const KIND: usize = 12; // "Ausprobieren"
    let avail = width.saturating_sub(4 + NAME + 2 + 2 + 2 + KIND);
    let state = 22.min(avail.saturating_sub(36).max(8)).min(avail);
    let title = avail.saturating_sub(state).min(36);
    (NAME, title, state, KIND)
}

fn row_line(row: &Row, selected: bool, hovered: bool, width: usize) -> Line<'static> {
    match row {
        Row::Chapter(ch) => Line::from(Span::styled(fit(&format!(" Kapitel {ch}"), width), bold())),
        Row::Item(it) => {
            let (n, t, st, k) = columns(width);
            let text = format!(
                " {}  {}  {}  {}  {}",
                if hovered { '›' } else { ' ' },
                fit(&it.name, n),
                fit(&it.label, t),
                fit(&it.state, st),
                fit(it.mode, k)
            );
            let style = if selected { Style::default().add_modifier(Modifier::REVERSED) } else { Style::default() };
            Line::from(Span::styled(fit(&text, width), style))
        }
    }
}

/// Exactly `w` columns: padded, or cut with an ellipsis (nothing runs into the next column).
fn fit(s: &str, w: usize) -> String {
    if s.chars().count() <= w {
        format!("{s:<w$}")
    } else {
        let mut t: String = s.chars().take(w.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_pads_and_cuts() {
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("", 0), "");
    }

    #[test]
    fn the_kind_column_is_whole_at_every_width_the_title_gives_way() {
        for w in 54..=120 {
            let (n, t, st, k) = columns(w);
            assert_eq!(k, 12);
            assert!(4 + n + 2 + t + 2 + st + 2 + k <= w, "{w}: {n} {t} {st} {k}");
            assert!(t >= 1 && st >= 8, "{w}: {t} {st}");
        }
        assert_eq!(columns(78).1, 36, "at 80 columns the title keeps its full width");
    }

    #[test]
    fn the_bottom_title_is_never_wider_than_the_border() {
        let c = [" aaaaaaaaaa ", " bbbbb ", " c "];
        assert_eq!(closing(30, &c), Some(" aaaaaaaaaa "));
        assert_eq!(closing(16, &c), Some(" aaaaaaaaaa "));
        assert_eq!(closing(15, &c), Some(" bbbbb "));
        assert_eq!(closing(7, &c), Some(" c "));
        assert_eq!(closing(6, &c), None);
    }

    #[test]
    fn the_box_is_centred_and_keeps_a_margin() {
        let r = rect(Rect::new(0, 0, 120, 40));
        assert_eq!((r.width, r.height), (90, 38));
        assert_eq!((r.x, r.y), (15, 1));
        let small = rect(Rect::new(0, 0, 60, 8));
        assert_eq!(small.width, 60);
    }
}
