//! The right-hand panel. Before the run: the task, scrolled from its bottom, above a fixed
//! block with the mode and, for a prediction, the field. After the run: the result, scrolled
//! from its top, and the task again below it, so he can still read what was asked.

use super::{ACCENT, bold, dim, measure, relative, result, task};
use crate::app::{App, Phase};
use crate::figures::{Gallery, visible_band};
use crate::schedule;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph};

/// The colour of the write mode word (predictions use ACCENT).
pub const WRITE: Color = Color::Magenta;

/// The mode line of a write task: "In VS Code schreiben · ● wartet aufs Speichern". The dot
/// pulses (bright and dim every 600 ms) unless the screen is still; while it runs: "● läuft …".
fn write_line(app: &App) -> Line<'static> {
    if app.phase == Phase::Running {
        return Line::from(vec![Span::styled("● ", Style::default().fg(WRITE)), Span::styled("läuft …", dim())]);
    }
    let dot = if app.still || app.blink { Style::default().fg(WRITE) } else { dim().fg(WRITE) };
    Line::from(vec![
        Span::styled("In VS Code schreiben", bold().fg(WRITE)),
        Span::styled(" · ", dim()),
        Span::styled("●", dot),
        Span::styled(" wartet aufs Speichern", dim()),
    ])
}

fn block() -> Block<'static> {
    Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(dim()).padding(Padding::horizontal(1))
}

pub fn draw(f: &mut Frame, app: &App, gallery: &mut Gallery, area: Rect) {
    let inner = block().inner(area);
    f.render_widget(block(), area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    match (app.phase, app.result(), app.file_name()) {
        (Phase::Result, Some(r), Some(file)) => show_result(f, app, r, file, inner),
        _ => show_task(f, app, gallery, inner),
    }
}

/// From the top; a dim `↓ mehr` on the last row while there is more below. The task follows
/// the result under its own heading (figures stay on F2).
fn show_result(f: &mut Frame, app: &App, r: &crate::app::FileResult, file: &str, panel: Rect) {
    let inner = measure::text_area(panel);
    let mut lines = result::lines(app, r, file, inner.width as usize);
    let task_at = lines.len();
    if let Some(c) = app.content.as_ref().filter(|c| !c.task.trim().is_empty()) {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled("Aufgabe", bold())));
        lines.extend(task::rich(&c.task, inner.width as usize));
    }
    let h = inner.height as usize;
    let lines_len = lines.len();
    let max = lines_len.saturating_sub(h);
    let off = app.result_off.min(max);
    let more = off < max;
    let shown = if more { h - 1 } else { h };
    {
        let mut m = app.metrics.borrow_mut();
        m.result_max = max;
        m.page = h;
    }
    let visible: Vec<Line> = lines.into_iter().skip(off).take(shown).collect();
    f.render_widget(Paragraph::new(visible), inner);
    if more {
        let row = Rect { y: inner.bottom() - 1, height: 1, ..inner };
        let below = off + shown <= task_at && task_at < lines_len;
        let hint = if below { "↓ mehr · darunter die Aufgabe" } else { "↓ mehr" };
        f.render_widget(Paragraph::new(Line::from(Span::styled(hint, dim()))), row);
    }
}

/// The fixed block at the bottom never moves; the task fills what is above it. A prediction
/// has the field there; a write task has its one hint line.
fn show_task(f: &mut Frame, app: &App, gallery: &mut Gallery, panel: Rect) {
    // The text is at most `MEASURE` columns wide and centred in the panel.
    let inner = measure::text_area(panel);
    let width = inner.width as usize;
    let write = app.is_write();
    let mut fixed: Vec<Line> = Vec::new();
    if write {
        fixed.push(write_line(app));
    } else {
        fixed.push(Line::from(vec![Span::styled("Vorhersagen", bold().fg(ACCENT)), Span::styled(" · Was gibt es aus?", bold())]));
    }
    fixed.push(Line::default());
    // Row and column of the cursor in the field, when there is one.
    let mut cursor = None;
    if !write {
        let text_width = inner.width.saturating_sub(2) as usize;
        let (shown, cursor_x) = visible(&app.input.text, app.input.cursor, text_width);
        cursor = Some((fixed.len(), cursor_x));
        fixed.push(Line::from(vec![Span::styled("› ", bold().fg(ACCENT)), Span::raw(shown)]));
        if app.input.text.is_empty() {
            fixed.push(Line::from(Span::styled("Tippen oder nur denken.", dim())));
        }
    }
    if app.phase == Phase::Running && !write {
        fixed.push(Line::default());
        fixed.push(Line::from(Span::styled("kompiliert und läuft …", dim())));
    }
    if let Some(e) = &app.error {
        fixed.push(Line::default());
        fixed.extend(task::wrap(e, width, Style::default().fg(Color::Red)));
    }
    let fixed_h = (fixed.len() as u16).min(inner.height);
    let bottom = Rect { y: inner.bottom() - fixed_h, height: fixed_h, ..inner };
    let top = Rect { height: inner.height - fixed_h, ..inner };
    f.render_widget(Paragraph::new(fixed), bottom);
    if top.height > 0 {
        scrolled_task(f, app, gallery, top, inner.height as usize);
    }
    if let Some((row, x)) = cursor
        && app.phase != Phase::Running
        && !app.help
        && (row as u16) < fixed_h
    {
        f.set_cursor_position(Position { x: inner.x + 2 + x as u16, y: bottom.y + row as u16 });
    }
}

/// The task area: bottom-anchored. `task_off` counts lines hidden below; `None` is the end of
/// the text. A dim `↑ N Absätze davor` takes the top row while something is hidden above.
/// `panel_h` is the height of the whole panel, which the figures are fitted to.
fn scrolled_task(f: &mut Frame, app: &App, gallery: &mut Gallery, area: Rect, panel_h: usize) {
    let h = area.height as usize;
    let t = task::build(app, gallery, area.width as usize, panel_h);
    let len = t.lines.len();
    let task_max = len.saturating_sub(h);
    let text_end_off = len - t.text_len;
    let off = if len <= h { 0 } else { app.task_off.unwrap_or(text_end_off).min(task_max) };
    let end = len - off;
    let mut start = end.saturating_sub(h);
    let marker = start > 0;
    if marker {
        start = end.saturating_sub(h - 1);
    }
    {
        let mut m = app.metrics.borrow_mut();
        m.task_max = task_max;
        m.text_end_off = text_end_off.min(task_max);
        m.page = h;
        m.figures = t.slots.iter().map(|s| len.saturating_sub(s.start + h - 1).min(task_max)).collect();
    }
    let body_y = area.y + u16::from(marker);
    let visible: Vec<Line> = t.lines[start..end].to_vec();
    f.render_widget(Paragraph::new(visible), Rect { y: body_y, height: (end - start) as u16, ..area });
    if marker {
        let n = t.paras.iter().filter(|&&p| p < start).count().max(1);
        let text = format!("↑ {n} {} davor", if n == 1 { "Absatz" } else { "Absätze" });
        f.render_widget(Paragraph::new(Line::from(Span::styled(text, dim()))), Rect { height: 1, ..area });
    }
    // A figure is drawn from the rows of it that are on screen, however little that is.
    for s in &t.slots {
        // The image starts one line below its caption.
        let Some((first, rows, at)) = visible_band(s.start + 1, s.rows as usize, start, end) else { continue };
        let r = Rect { x: area.x, y: body_y + at as u16, width: s.cols, height: rows };
        gallery.draw_band(f, &s.path, r, first, s.rows);
    }
}

/// The part of `text` that fits `width`, scrolled so the cursor stays visible.
fn visible(text: &str, cursor: usize, width: usize) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let width = width.max(1);
    let start = (cursor + 1).saturating_sub(width);
    (chars[start..chars.len().min(start + width)].iter().collect(), cursor - start)
}

/// Nothing new and nothing due, or nothing at all.
pub fn done(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![Line::default()];
    if app.examples.is_empty() {
        lines.push(Line::from(Span::styled("Keine Beispiele gefunden.", bold().fg(ACCENT))));
        lines.push(Line::default());
        lines.push(Line::from("Sie erscheinen von selbst, sobald sie im Kursordner liegen."));
        f.render_widget(Paragraph::new(lines).block(block()), area);
        return;
    }
    lines.push(Line::from(Span::styled("Alles durch.", bold().fg(ACCENT))));
    lines.push(Line::default());
    lines.push(Line::from("Neue Beispiele kommen nach git pull von selbst dazu."));
    if let Some((e, d)) = schedule::next_return(&app.examples, &app.state.cards) {
        lines.push(Line::from(vec![
            Span::raw("Nächste Wiederholung: "),
            Span::styled(format!("{} {}", e.label, e.topic), bold()),
            Span::raw(format!(", {}.", relative(app.today, d))),
        ]));
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled("Bild↑ Bild↓ blättert durch alle Beispiele.", dim())));
    f.render_widget(Paragraph::new(lines).block(block()), area);
}

#[cfg(test)]
mod tests {
    use super::visible;

    #[test]
    fn long_predictions_scroll_with_the_cursor() {
        assert_eq!(visible("abc", 3, 10), ("abc".into(), 3));
        assert_eq!(visible("abcdefgh", 8, 4), ("fgh".into(), 3));
        assert_eq!(visible("abcdefgh", 2, 4), ("abcd".into(), 2));
        assert_eq!(visible("äöü", 1, 2), ("äö".into(), 1));
    }
}
