//! The script reader, full screen: a header with the section under the top row, the text column,
//! a scrollbar at the right edge and a footer that is either the buttons or the search field.

use super::{ACCENT, Hits, bold, dim, sections};
use crate::app::{App, Hover, Key};
use crate::figures::{Gallery, visible_band};
use crate::reader::{self as rd, MAX_WIDTH, Match};
use crate::ui::blocks::{Action, Row};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

const HOVER_LABEL: &str = "klicken kopiert";

/// Width of the text column for a frame `w` columns wide (the scrollbar takes the last one).
pub fn text_width(w: u16) -> usize {
    (w as usize).saturating_sub(4).clamp(1, MAX_WIDTH)
}

pub fn draw(f: &mut Frame, app: &App, gallery: &mut Gallery) -> Hits {
    let area = f.area();
    let mut hits = Hits { reading: true, ..Hits::default() };
    let Some(r) = app.reader.as_ref() else { return hits };
    let view = (area.height as usize).saturating_sub(2).max(1);
    let tw = text_width(area.width);
    r.width.set(tw);
    r.view.set(view);
    let Some((doc, _)) = app.reader_view() else { return hits };
    let total = doc.rows.len();
    let max = rd::max_top(total, view);
    r.top.set(r.top.get().min(max));
    let top = r.top.get();
    if let Some(row) = doc.rows.get((top + view).min(total).saturating_sub(1)) {
        r.view_at(top, row.block, std::time::Instant::now());
    }
    let seen_row = doc.rows.iter().rposition(|row| row.block <= r.seen.get()).map_or(0, |k| k + 1);
    let x0 = area.x + (area.width.saturating_sub(1).saturating_sub(tw as u16)) / 2;

    // Header: the section under the top row.
    let here = doc.rows.get(top);
    let title = here.and_then(|row| row.head).and_then(|i| doc.heads.get(i)).map(|h| h.text()).unwrap_or_default();
    let page = here.map_or(0, |row| row.page);
    header(f, app, Rect { height: 1, ..area }, &title, page, &mut hits);

    // Body.
    let matches: Vec<Match> = if r.search.is_some() { app.search_matches() } else { Vec::new() };
    let cur = r.search.as_ref().map(|s| s.cur.min(matches.len().saturating_sub(1)));
    let mut actions = r.actions.borrow_mut();
    actions.clear();
    for (k, row) in doc.rows.iter().enumerate().skip(top).take(view) {
        let y = area.y + 1 + (k - top) as u16;
        let rect = Rect { x: x0, y, width: tw as u16, height: 1 };
        let mine: Vec<(usize, usize, bool)> =
            matches.iter().enumerate().filter(|(_, m)| m.row == k).map(|(i, m)| (m.start, m.len, Some(i) == cur)).collect();
        let line = if mine.is_empty() { row.line.clone() } else { mark(&row.line, &mine) };
        f.render_widget(Paragraph::new(line), rect);
        if let Some(action) = &row.action {
            actions.push(action.clone());
            let i = actions.len() - 1;
            hits.actions.push((rect, i));
            if let Some(badge) = super::blocks::copy_badge(app, action) {
                let line = super::blocks::with_badge(row.line.clone(), badge, rect.width as usize);
                f.render_widget(Paragraph::new(line), rect);
            } else if app.hover == Some(Hover::Action(i)) {
                hover_row(f, rect, row, action);
            }
        }
    }
    drop(actions);

    // Figures: the rows of each that are on screen, drawn over the rows reserved for it.
    if let (Some(script), None) = (app.script.as_ref(), r.sections.as_ref()) {
        for fig in &doc.figs {
            let Some((row, cols, rows)) = fig.image else { continue };
            let Some((first, n, at)) = visible_band(row, rows as usize, top, top + view) else { continue };
            let rect = Rect { x: x0, y: area.y + 1 + at as u16, width: cols.min(tw as u16), height: n };
            gallery.draw_band(f, &script.dir.join(&fig.file), rect, first, rows);
        }
    }
    // Every row of the body is the document's: a scrolled line is a shift of the whole width.
    let body = Rect { x: area.x, y: area.y + 1, width: area.width, height: (view.min(total.saturating_sub(top))) as u16 };
    let key = std::rc::Rc::as_ptr(&doc) as usize as u64;
    hits.drawn.view = Some(crate::scroll_region::View { rect: body, top, key });

    scrollbar(f, app, Rect { x: area.right().saturating_sub(1), y: area.y + 1, width: 1, height: view as u16 }, (top, total, view), seen_row, &mut hits);
    footer(f, app, Rect { y: area.bottom().saturating_sub(1), height: 1, ..area }, rd::percent(top, max), &matches, cur, &mut hits);
    if r.sections.is_some() {
        sections::draw(f, app, area, &mut hits);
    }
    hits
}

/// `Skript  4.5 Die Haupt-Funktion main      S. 83`; a click opens the section list.
fn header(f: &mut Frame, app: &App, area: Rect, title: &str, page: u32, hits: &mut Hits) {
    let w = area.width as usize;
    let right = if page > 0 { format!("S. {page} ") } else { String::new() };
    let room = w.saturating_sub(" Skript  ".width() + right.width() + 2);
    let title = cut(title, room);
    let hovered = app.hover == Some(Hover::Key(Key::List));
    let head_style = if hovered { bold().fg(ACCENT).add_modifier(Modifier::UNDERLINED) } else { bold().fg(ACCENT) };
    let left = Line::from(vec![Span::styled(" Skript", dim()), Span::raw("  "), Span::styled(title, head_style)]);
    f.render_widget(Paragraph::new(left), area);
    f.render_widget(Paragraph::new(Line::from(Span::styled(right, dim())).right_aligned()), area);
    hits.buttons.push((area, Key::List));
}

/// A clickable row under the pointer: reversed, with what the click does.
fn hover_row(f: &mut Frame, rect: Rect, row: &Row, action: &Action) {
    let buf = f.buffer_mut();
    for x in rect.left()..rect.right() {
        buf[(x, rect.y)].modifier.insert(Modifier::REVERSED);
    }
    let used = row.line.width();
    if matches!(action, Action::Copy(_)) && used + HOVER_LABEL.width() + 2 <= rect.width as usize {
        let x = rect.right() - HOVER_LABEL.width() as u16;
        buf.set_string(x, rect.y, HOVER_LABEL, dim().add_modifier(Modifier::REVERSED));
    }
}

/// The line with the char ranges `(start, len, current)` marked.
fn mark(line: &Line<'static>, marks: &[(usize, usize, bool)]) -> Line<'static> {
    let all = Style::default().bg(Color::Yellow).fg(Color::Black);
    let now = Style::default().bg(ACCENT).fg(Color::Black).add_modifier(Modifier::BOLD);
    let mut out = Vec::new();
    let mut pos = 0usize;
    for span in &line.spans {
        let mut buf = String::new();
        let mut style: Option<Style> = None;
        for c in span.content.chars() {
            let hit = marks.iter().find(|(s, l, _)| pos >= *s && pos < s + l);
            let st = match hit {
                Some((.., true)) => span.style.patch(now),
                Some(_) => span.style.patch(all),
                None => span.style,
            };
            if style.is_some_and(|s| s != st) {
                out.push(Span::styled(std::mem::take(&mut buf), style.unwrap_or_default()));
            }
            style = Some(st);
            buf.push(c);
            pos += 1;
        }
        if !buf.is_empty() {
            out.push(Span::styled(buf, style.unwrap_or(span.style)));
        }
    }
    Line::from(out)
}

/// The track is coloured as far as he has read (`seen` rows), the thumb shows where he is.
fn scrollbar(f: &mut Frame, app: &App, track: Rect, (top, total, view): (usize, usize, usize), seen: usize, hits: &mut Hits) {
    let (start, len) = rd::thumb(top, total, view, track.height as usize);
    let held = app.reader_dragging() || app.hover == Some(Hover::Scrollbar);
    let thumb = if held { Style::default().fg(ACCENT) } else { Style::default() };
    let h = track.height as usize;
    let read = rd::read_cells(seen, total, h);
    let mark_held = app.read_mark_held();
    for i in 0..h {
        let handle = read > 0 && i == read - 1;
        let on = i >= start && i < start + len;
        let (glyph, style) = if on && !(mark_held && handle) {
            ("┃", thumb)
        } else if handle {
            // The handle of the read mark: grab it to move the mark.
            let s = Style::default().fg(ACCENT);
            ("━", if mark_held { s.add_modifier(Modifier::BOLD) } else { s })
        } else if i < read {
            ("│", Style::default().fg(ACCENT).add_modifier(Modifier::DIM))
        } else {
            ("│", dim())
        };
        f.buffer_mut().set_string(track.x, track.y + i as u16, glyph, style);
    }
    hits.scroll = track;
}

/// One footer layout: the buttons, the gap between them and whether the percent fits.
type Variant = (Vec<(Vec<Span<'static>>, Key)>, usize, bool);

fn footer(f: &mut Frame, app: &App, area: Rect, pct: usize, matches: &[Match], cur: Option<usize>, hits: &mut Hits) {
    let key = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD);
    let w = area.width as usize;
    let pct_text = format!("{pct} %");
    let pct_room = pct_text.width() + 2;
    let Some(r) = app.reader.as_ref() else { return };
    let button = |k: &str, text: &str| vec![Span::styled(k.to_string(), key), Span::raw(format!(" {text}"))];

    if let Some(s) = &r.search {
        let (before, after): (String, String) = (s.input.text.chars().take(s.input.cursor).collect(), s.input.text.chars().skip(s.input.cursor).collect());
        let count = if s.input.text.is_empty() {
            String::new()
        } else if matches.is_empty() {
            "keine Treffer".to_string()
        } else {
            format!("{}/{}", cur.unwrap_or(0) + 1, matches.len())
        };
        let field = format!(" Suchen: {before}▏{after}");
        let tails = [format!("   {count}   ↑↓ Treffer · Esc fertig"), format!("   {count}   Esc fertig"), format!("   {count}"), String::new()];
        let tail = tails.iter().find(|t| field.width() + t.width() + pct_room <= w).cloned().unwrap_or_default();
        let shown = cut(&field, w.saturating_sub(tail.width() + pct_room));
        let line = Line::from(vec![
            Span::styled(shown, Style::default()),
            Span::styled(tail, dim()),
        ]);
        f.render_widget(Paragraph::new(line), area);
        percent(f, area, &pct_text);
        return;
    }
    if r.sections.is_some() {
        return;
    }
    if let Some(t) = app.toast() {
        let line = Line::from(Span::styled(format!(" {}", cut(t, w.saturating_sub(pct_room + 1))), Style::default().fg(Color::Green)));
        f.render_widget(Paragraph::new(line), area);
        percent(f, area, &pct_text);
        return;
    }
    let back = app.current().map_or_else(|| "zurück".to_string(), |e| format!("zurück zu {}", crate::markup::label_of(&e.label)));
    let variants: [Variant; 4] = [
        (vec![(button("Esc", &back), Key::Menu), (button("/", "suchen"), Key::Char('/')), (button("Strg+L", "Abschnitte"), Key::List)], 3, true),
        (vec![(button("Esc", "zurück"), Key::Menu), (button("/", "suchen"), Key::Char('/')), (button("Strg+L", "Abschnitte"), Key::List)], 3, true),
        (vec![(button("Esc", "zurück"), Key::Menu), (button("/", "suchen"), Key::Char('/'))], 2, true),
        (vec![(button("Esc", "zurück"), Key::Menu), (button("/", "suchen"), Key::Char('/'))], 2, false),
    ];
    let fits = |v: &Variant| {
        let used: usize = v.0.iter().map(|(s, _)| Line::from(s.clone()).width()).sum::<usize>() + v.1 * (v.0.len() - 1) + 1;
        used + if v.2 { pct_room } else { 0 } <= w
    };
    let chosen = variants.iter().find(|v| fits(v)).unwrap_or(&variants[3]);
    let mut x = area.x + 1;
    for (spans, k) in &chosen.0 {
        let hovered = app.hover == Some(Hover::Key(*k));
        let spans: Vec<Span<'static>> = if hovered { spans.iter().map(|s| Span::styled(s.content.clone(), s.style.add_modifier(Modifier::REVERSED))).collect() } else { spans.clone() };
        let line = Line::from(spans);
        let width = (line.width() as u16).min(area.right().saturating_sub(x));
        let rect = Rect { x, y: area.y, width, height: 1 };
        f.render_widget(Paragraph::new(line), rect);
        hits.buttons.push((rect, *k));
        x += width + chosen.1 as u16;
    }
    if chosen.2 {
        percent(f, area, &pct_text);
    }
}

fn percent(f: &mut Frame, area: Rect, text: &str) {
    f.render_widget(Paragraph::new(Line::from(Span::styled(format!("{text} "), dim())).right_aligned()), area);
}

/// `s` cut to `w` columns with an ellipsis.
pub fn cut(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if out.width() + unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) + 1 > w {
            break;
        }
        out.push(c);
    }
    if w > 0 {
        out.push('…');
    }
    out
}
