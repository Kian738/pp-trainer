//! The right-hand panel. Before the run: the task, opened at its top, above a fixed
//! block with the mode and, for a prediction, the field. After the run: the result, scrolled
//! from its top, and the task again below it, so he can still read what was asked.

use super::{ACCENT, bold, dim, measure, result, task};
use super::blocks::Action;
use crate::app::{App, Hover, Phase};
use crate::figures::{Gallery, visible_band};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph};

/// Rows of the stacked panel: two border rows, the mode line, the blank, the prompt, the hint
/// and two rows of task text.
pub const MIN_PANEL: u16 = 8;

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
    let (mut lines, acts) = result::lines(app, r, file, inner.width as usize);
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
    let mut visible: Vec<Line> = lines.into_iter().skip(off).take(shown).collect();
    let rows = Rect { height: visible.len() as u16, ..inner };
    act_rows(app, &mut visible, rows, |k| acts.iter().find(|(at, _)| *at == off + k).map(|(_, a)| a.clone()));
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
    // Each row has a rank: when the panel is too short the highest ranks go first, so the prompt
    // (rank 0) is never pushed out, then the mode line, then the rest.
    let mut fixed: Vec<(Line, u8)> = Vec::new();
    if write {
        fixed.push((write_line(app), 0));
    } else {
        fixed.push((Line::from(vec![Span::styled("Vorhersagen", bold().fg(ACCENT)), Span::styled(" · Was gibt es aus?", bold())]), 2));
    }
    fixed.push((Line::default(), 3));
    let mut cursor_x = None;
    if !write {
        let text_width = inner.width.saturating_sub(2) as usize;
        let (shown, x) = visible(&app.input.text, app.input.cursor, text_width);
        cursor_x = Some(x);
        fixed.push((Line::from(vec![Span::styled("› ", bold().fg(ACCENT)), Span::raw(shown)]), 0));
        if app.input.text.is_empty() {
            fixed.push((Line::from(Span::styled("Tippen oder nur denken.", dim())), 4));
        }
    }
    if app.phase == Phase::Running && !write {
        fixed.push((Line::default(), 5));
        fixed.push((Line::from(Span::styled("kompiliert und läuft …", dim())), 5));
    }
    if let Some(e) = &app.error {
        fixed.push((Line::default(), 5));
        fixed.extend(task::wrap(e, width, Style::default().fg(Color::Red)).into_iter().map(|l| (l, 5)));
    }
    for rank in (1..=5).rev() {
        if fixed.len() <= inner.height as usize {
            break;
        }
        fixed.retain(|(_, r)| *r != rank);
    }
    // Row of the cursor in the field, when there is one.
    let cursor = cursor_x.and_then(|x| fixed.iter().position(|(_, r)| *r == 0).map(|row| (row, x)));
    let fixed: Vec<Line> = fixed.into_iter().map(|(l, _)| l).collect();
    let fixed_h = (fixed.len() as u16).min(inner.height);
    let bottom = Rect { y: inner.bottom() - fixed_h, height: fixed_h, ..inner };
    let top = Rect { height: inner.height - fixed_h, ..inner };
    f.render_widget(Paragraph::new(fixed), bottom);
    if top.height > 0 {
        scrolled_task(f, app, gallery, top, inner.height as usize);
    }
    if let Some((row, x)) = cursor
        && app.phase != Phase::Running
        && !app.menu
        && (row as u16) < fixed_h
    {
        f.set_cursor_position(Position { x: inner.x + 2 + x as u16, y: bottom.y + row as u16 });
    }
}

/// The task area. `task_off` counts lines hidden below; `None` is the top of the text. A dim
/// `↑ N Absätze davor` takes the top row while something is hidden above, a dim `↓ mehr` the
/// last row while something is hidden below.
/// `panel_h` is the height of the whole panel, which the figures are fitted to.
fn scrolled_task(f: &mut Frame, app: &App, gallery: &mut Gallery, area: Rect, panel_h: usize) {
    let t = task::build(app, area.width as usize, panel_h);
    // The sticky header takes the first row; the text scrolls beneath it.
    let head_h = u16::from(t.header && area.height > 1);
    let head_area = Rect { height: head_h, ..area };
    let area = Rect { y: area.y + head_h, height: area.height - head_h, ..area };
    let h = area.height as usize;
    // The blank line after the text is the gap above the fixed block; a short area keeps the
    // last line of the text instead.
    let mut len = t.lines.len();
    if h < 4 && len == t.text_len && t.slots.is_empty() && len > 1 && t.lines[len - 1].width() == 0 {
        len -= 1;
    }
    let task_max = len.saturating_sub(h);
    // The last text line stays visible with the `↓ mehr` row under it: one line less is hidden.
    let text_end_off = len.saturating_sub(t.text_len).saturating_sub(1);
    // A Tipp stage that was just revealed goes to the top: the marker row and the `↓ mehr` row
    // take two of the rows, the rest shows the stage from its title on.
    let jump = app.tip_jump.and_then(|k| t.tip_starts.get(k)).map(|&s| len.saturating_sub(s + h.saturating_sub(2)).min(task_max));
    app.metrics.borrow_mut().tip_off = jump;
    // A fresh task opens at its top (the davor line, then the section heading), read top-down
    // like the script; opening at its end cut into the middle of listings.
    let off = if len <= h { 0 } else { jump.unwrap_or_else(|| app.task_off.unwrap_or(task_max)).min(task_max) };
    // Text hidden below takes the last row for a dim `↓ mehr`; the window above it keeps its
    // top, so one scrolled line moves the text by one line.
    // (A very short area keeps its rows for the text.)
    let below = off > 0 && h >= 3;
    let end = len - off - usize::from(below);
    let rows = h - usize::from(below);
    let mut start = end.saturating_sub(rows);
    let marker = start > 0;
    if marker {
        start = end.saturating_sub(rows.saturating_sub(1));
        // A blank row right under the marker is only the gap between two paragraphs: leave it out.
        if start + 1 < end && t.lines[start].width() == 0 {
            start += 1;
        }
    }
    {
        let mut m = app.metrics.borrow_mut();
        m.task_max = task_max;
        m.text_end_off = text_end_off.min(task_max);
        m.page = h;
        m.figures = t.fig_lines.iter().map(|&l| len.saturating_sub(l + h - 1).min(task_max)).collect();
    }
    // The marker sits right above the text it counts; the text hangs from the bottom.
    let body_bottom = area.bottom() - u16::from(below);
    let body_y = if marker { body_bottom - (end - start) as u16 } else { area.y };
    if head_h > 0 {
        f.render_widget(Paragraph::new(task::header_line(app.content.as_ref(), t.meta.get(start), area.width as usize)), head_area);
    }
    let mut visible: Vec<Line> = t.lines[start..end].to_vec();
    clickable_rows(app, &t, start, &mut visible, Rect { y: body_y, height: (end - start) as u16, ..area });
    f.render_widget(Paragraph::new(visible), Rect { y: body_y, height: (end - start) as u16, ..area });
    if marker {
        let row = Rect { y: body_y - 1, height: 1, ..area };
        // Once only the Tipp is on screen, the row above it leads back to the task.
        if t.tip_starts.first().is_some_and(|&s| start >= s.saturating_sub(1)) {
            let mut back = vec![Line::from(Span::styled("↑ zur Aufgabe", Style::default().fg(super::ACCENT)))];
            act_rows(app, &mut back, row, |_| Some(Action::ToTask));
            f.render_widget(Paragraph::new(back), row);
        } else {
            let n = t.paras.iter().filter(|&&p| p < start).count().max(1);
            let text = format!("↑ {n} {} davor", if n == 1 { "Absatz" } else { "Absätze" });
            f.render_widget(Paragraph::new(Line::from(Span::styled(text, dim()))), row);
        }
    }
    if below {
        f.render_widget(Paragraph::new(Line::from(Span::styled("↓ mehr", dim()))), Rect { y: area.bottom() - 1, height: 1, ..area });
    }
    // A figure is drawn from the rows of it that are on screen, however little that is.
    for s in &t.slots {
        let Some((first, rows, at)) = visible_band(s.top, s.rows as usize, start, end) else { continue };
        let r = Rect { x: area.x + s.indent, y: body_y + at as u16, width: s.cols, height: rows };
        gallery.draw_band(f, &s.path, r, first, s.rows);
    }
}

/// Records the rows of `t[start..]` that a click acts on (for the hit list) and draws the one
/// under the pointer reversed; for a command it says what the click does.
fn clickable_rows(app: &App, t: &task::Task, start: usize, visible: &mut [Line<'static>], rows: Rect) {
    act_rows(app, visible, rows, |k| t.meta.get(start + k).and_then(|x| x.action.clone()));
}

/// `clickable_rows` for any panel: `action_at(k)` is what row `k` of `visible` does.
fn act_rows(app: &App, visible: &mut [Line<'static>], rows: Rect, action_at: impl Fn(usize) -> Option<Action>) {
    let mut m = app.metrics.borrow_mut();
    for (k, line) in visible.iter_mut().enumerate() {
        let Some(action) = action_at(k) else { continue };
        let index = m.actions.len();
        if let Some(badge) = super::blocks::copy_badge(app, &action) {
            // Right after the click the row answers in place, hovered or not.
            *line = super::blocks::with_badge(std::mem::take(line), badge, rows.width as usize);
        } else if app.hover == Some(Hover::Action(index)) {
            // The whole row is reversed, so it reads as one button.
            let width = rows.width as usize;
            let hint = match action {
                Action::Copy(_) => COPY_HINT,
                Action::Goto { .. } => GOTO_HINT,
                _ => "",
            };
            let hint = if !hint.is_empty() && line.width() + 2 + hint.chars().count() <= width { hint } else { "" };
            let gap = width.saturating_sub(line.width() + hint.chars().count());
            line.spans.push(Span::raw(" ".repeat(gap)));
            if !hint.is_empty() {
                line.spans.push(Span::styled(hint, dim()));
            }
            for span in &mut line.spans {
                span.style = span.style.add_modifier(Modifier::REVERSED);
            }
        }
        m.action_rects.push(Rect { y: rows.y + k as u16, height: 1, ..rows });
        m.actions.push(action);
    }
}

/// Said on a hovered command row.
const COPY_HINT: &str = "klicken kopiert";
/// Said on a hovered compiler message.
const GOTO_HINT: &str = "klicken öffnet Zeile";

/// The part of `text` that fits `width`, scrolled so the cursor stays visible.
fn visible(text: &str, cursor: usize, width: usize) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let width = width.max(1);
    let start = (cursor + 1).saturating_sub(width);
    (chars[start..chars.len().min(start + width)].iter().collect(), cursor - start)
}

/// Nothing new and nothing open, or nothing at all.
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
