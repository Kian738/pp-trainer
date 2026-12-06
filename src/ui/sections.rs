//! The section list of the reader (Strg+L), a centred box in the style of the example list.

use super::reader::cut;
use super::{Hits, bold, dim, list};
use crate::app::{App, Hover};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

pub fn draw(f: &mut Frame, app: &App, area: Rect, hits: &mut Hits) {
    let (Some(r), Some((doc, _))) = (app.reader.as_ref(), app.reader_view()) else { return };
    let Some(s) = r.sections.as_ref() else { return };
    // As high as its rows (and the filter row), between 8 and the screen minus 4.
    let wanted = (app.section_list().len() + 3) as u16;
    let boxed = list::rect_h(area, wanted.max(8).min(area.height.saturating_sub(4).max(8)));
    // The reader's header is one row; everything below it is cleared.
    f.render_widget(Clear, Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area });
    let mut block = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(Span::styled(" Abschnitte ", bold()));
    if let Some(t) = list::closing(boxed.width, &[" ↑ ↓ wählen · Enter springt · Esc schließt ", " Enter springt · Esc schließt ", " Esc schließt "]) {
        block = block.title_bottom(Line::from(Span::styled(t, dim())).right_aligned());
    }
    let inner = block.inner(boxed);
    f.render_widget(block, boxed);
    hits.list = boxed;
    if inner.height < 2 {
        return;
    }
    // Row 0 of the box is the filter; the sections follow.
    let field = if s.filter.text.is_empty() {
        Line::from(vec![Span::raw(" ▏"), Span::styled("tippen zum Filtern", dim())])
    } else {
        let before: String = s.filter.text.chars().take(s.filter.cursor).collect();
        let after: String = s.filter.text.chars().skip(s.filter.cursor).collect();
        Line::from(format!(" {before}▏{after}"))
    };
    f.render_widget(Paragraph::new(field), Rect { height: 1, ..inner });
    let body = Rect { y: inner.y + 1, height: inner.height - 1, ..inner };
    let view = body.height as usize;
    s.view.set(view);
    let visible = app.section_list();
    let cursor = s.cursor.min(visible.len().saturating_sub(1));
    let mut scroll = s.scroll.get().min(visible.len().saturating_sub(view));
    if cursor < scroll {
        scroll = cursor;
    } else if cursor >= scroll + view {
        scroll = cursor + 1 - view;
    }
    s.scroll.set(scroll);
    if visible.is_empty() {
        f.render_widget(Paragraph::new(Line::from(Span::styled(" keine Abschnitte", dim()))), body);
        return;
    }
    let width = body.width as usize;
    for (n, &hi) in visible.iter().enumerate().skip(scroll).take(view) {
        let Some(h) = doc.heads.get(hi) else { continue };
        let rect = Rect { x: body.x, y: body.y + (n - scroll) as u16, width: body.width, height: 1 };
        let selected = n == cursor;
        let hovered = app.hover == Some(Hover::Row(n));
        let page = format!("S. {} ", h.page);
        let indent = format!("{}{}", if h.level >= 3 { "  " } else { "" }, if hovered { '›' } else { ' ' });
        let num = if h.num.is_empty() { String::new() } else { format!("{:<5} ", h.num) };
        let room = width.saturating_sub(page.width() + 2);
        let text = cut(&format!("{indent}{num}{}", h.title), room);
        let mut style = if h.level == 1 { bold() } else { Style::default() };
        if selected {
            style = style.add_modifier(Modifier::REVERSED);
        }
        let pad = " ".repeat(width.saturating_sub(text.width() + page.width()));
        let page_style = if selected { dim().add_modifier(Modifier::REVERSED) } else { dim() };
        let line = Line::from(vec![Span::styled(text, style), Span::styled(pad, style), Span::styled(page, page_style)]);
        f.render_widget(Paragraph::new(line), rect);
        hits.rows.push((rect, n));
    }
}
