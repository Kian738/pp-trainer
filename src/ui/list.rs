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
    let width = area.width.min(MAX_WIDTH);
    let height = area.height.saturating_sub(2).max(3).min(area.height);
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
    f.render_widget(Clear, r);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(Span::styled(" Beispiele ", bold()))
        .title_bottom(Line::from(Span::styled(" ↑ ↓ wählen · Enter öffnen · Esc schließen ", dim())).right_aligned());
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

fn row_line(row: &Row, selected: bool, hovered: bool, width: usize) -> Line<'static> {
    match row {
        Row::Chapter(ch) => Line::from(Span::styled(fit(&format!(" Kapitel {ch}"), width), bold())),
        Row::Item(it) => {
            let text = format!(
                " {}  {}  {}  {}  {}",
                if hovered { '›' } else { ' ' },
                fit(&it.name, 8),
                fit(&it.label, 36),
                fit(&it.state, 22),
                it.mode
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
    fn the_box_is_centred_and_keeps_a_margin() {
        let r = rect(Rect::new(0, 0, 120, 40));
        assert_eq!((r.width, r.height), (90, 38));
        assert_eq!((r.x, r.y), (15, 1));
        let small = rect(Rect::new(0, 0, 60, 8));
        assert_eq!(small.width, 60);
    }
}
