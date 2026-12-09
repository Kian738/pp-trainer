//! The right-hand panel: always the task, opened at its top, above a fixed block with the
//! question and, for a prediction before the run, the field. The mode is a badge in the top
//! right of the border. After the run the result is in its own pane under the code (see
//! `output`), so the task, the revealed Tipp and the script link stay where they were.

use super::{ACCENT, bold, dim, measure, task};
use super::blocks::Action;
use super::tokens::Spot;
use crate::app::{App, Hover, Phase};
use crate::figures::{Gallery, visible_band};
use crate::scroll_region::{Drawn, View};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph};

/// Rows of the stacked panel: two border rows, the question, the blank, the prompt, the hint
/// and two rows of task text.
pub const MIN_PANEL: u16 = 8;

/// The colour of the write mode word (predictions use ACCENT).
pub const WRITE: Color = Color::Magenta;

/// The mode badge in the border's top right: ` Vorhersage `, or for a write task
/// ` Schreiben · ● wartet aufs Speichern `. The dot pulses (bright and dim every 600 ms) unless
/// the screen is still; while his file runs: ` Schreiben · ● läuft … `.
fn badge(app: &App) -> Line<'static> {
    let kind = app.kind();
    if !app.is_write() {
        return Line::from(Span::styled(format!(" {} ", kind.badge()), bold().fg(ACCENT)));
    }
    let mut spans = vec![Span::styled(format!(" {}", kind.badge()), bold().fg(WRITE))];
    if app.phase == Phase::Running {
        spans.extend([Span::styled(" · ", dim()), Span::styled("●", Style::default().fg(WRITE)), Span::styled(" läuft … ", dim())]);
    } else if app.phase == Phase::Predict {
        let dot = if app.still || app.blink { Style::default().fg(WRITE) } else { dim().fg(WRITE) };
        spans.extend([Span::styled(" · ", dim()), Span::styled("●", dot), Span::styled(" wartet aufs Speichern ", dim())]);
    } else {
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

pub(super) fn block() -> Block<'static> {
    Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(dim()).padding(Padding::horizontal(1))
}

pub fn draw(f: &mut Frame, app: &App, gallery: &mut Gallery, area: Rect) -> Drawn {
    let inner = block().inner(area);
    let mut badge = badge(app);
    if badge.width() + 4 > area.width as usize {
        badge = Line::default();
    }
    f.render_widget(block().title_top(badge.right_aligned()), area);
    if inner.width == 0 || inner.height == 0 {
        return Drawn::default();
    }
    show_task(f, app, gallery, inner)
}

/// The fixed block at the bottom never moves; the task fills what is above it. A prediction
/// has the field there; a write task has its one hint line.
fn show_task(f: &mut Frame, app: &App, gallery: &mut Gallery, panel: Rect) -> Drawn {
    // The text is at most `MEASURE` columns wide and centred in the panel.
    let inner = measure::text_area(panel);
    let width = inner.width as usize;
    let write = app.is_write();
    // Each row has a rank: when the panel is too short the highest ranks go first, so the prompt
    // (rank 0) is never pushed out, then the mode line, then the rest.
    let mut fixed: Vec<(Line, u8)> = Vec::new();
    if !write {
        let ask = match app.kind() {
            crate::kind::Kind::Chain => format!("Was gibt {} aus?", app.chain_line()),
            crate::kind::Kind::CompileError => "Was meldet der Compiler?".to_string(),
            _ => "Was gibt es aus?".to_string(),
        };
        fixed.push((Line::from(Span::styled(ask, bold())), 2));
        fixed.push((Line::default(), 3));
    }
    let mut cursor_at = None;
    // After the run the result is in the output pane; the block keeps the mode line only.
    let asking = !write && app.phase != Phase::Result;
    if asking {
        // One row per line of the output: his lines, then dim empty slots for the rest.
        let text_width = inner.width.saturating_sub(2) as usize;
        let (rows, first, row, col) = field(&app.input.text, app.input.cursor, app.slots());
        for (k, r) in rows.into_iter().enumerate() {
            let mark = if first + k == 0 { Span::styled("› ", bold().fg(ACCENT)) } else { Span::styled("│ ", dim()) };
            let (shown, x) = visible(r.as_deref().unwrap_or(""), if k == row { col } else { 0 }, text_width);
            if k == row && app.stdin_ask.is_none() {
                cursor_at = Some((k, x));
            }
            // While the program waits for its input, that field has the cursor.
            fixed.push((Line::from(vec![mark, Span::raw(shown)]), u8::from(app.stdin_ask.is_some())));
        }
        if app.input.text.is_empty() {
            fixed.push((Line::from(Span::styled("Tippen oder nur denken.", dim())), 4));
        }
    }
    if let Some(ask) = &app.stdin_ask {
        let text_width = inner.width.saturating_sub(2) as usize;
        fixed.push((Line::default(), 1));
        fixed.push((Line::from(Span::styled(crate::words::STDIN_LABEL, bold())), 0));
        let (shown, x) = visible(&ask.text, ask.cursor, text_width);
        cursor_at = Some((1, x));
        fixed.push((Line::from(vec![Span::styled("› ", bold().fg(ACCENT)), Span::raw(shown)]), 0));
    }
    if app.phase == Phase::Running && asking {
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
    // Row of the cursor in the field, when there is one: the `k`-th row of the field.
    let cursor = cursor_at.and_then(|(k, x)| fixed.iter().enumerate().filter(|(_, (_, r))| *r == 0).nth(k).map(|(row, _)| (row, x)));
    let fixed: Vec<Line> = fixed.into_iter().map(|(l, _)| l).collect();
    let fixed_h = (fixed.len() as u16).min(inner.height);
    let bottom = Rect { y: inner.bottom() - fixed_h, height: fixed_h, ..inner };
    let top = Rect { height: inner.height - fixed_h, ..inner };
    f.render_widget(Paragraph::new(fixed), bottom);
    let view = (top.height > 0).then(|| scrolled_task(f, app, gallery, top, inner.height as usize)).flatten();
    let cursor = cursor
        .filter(|&(row, _)| (app.phase == Phase::Predict || app.stdin_ask.is_some()) && !app.menu && (row as u16) < fixed_h)
        .map(|(row, x)| Position { x: inner.x + 2 + x as u16, y: bottom.y + row as u16 });
    if let Some(at) = cursor {
        f.set_cursor_position(at);
    }
    Drawn { view, cursor }
}

/// The task area. `task_off` counts lines hidden below; `None` is the top of the text. A dim
/// `↑ N Absätze davor` takes the top row while something is hidden above, a dim `↓ mehr` the
/// last row while something is hidden below.
/// `panel_h` is the height of the whole panel, which the figures are fitted to.
/// Returns the scrolled lines' place on screen.
fn scrolled_task(f: &mut Frame, app: &App, gallery: &mut Gallery, area: Rect, panel_h: usize) -> Option<View> {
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
        m.question_off = t.question.map(|q| len.saturating_sub(q + h - 1).min(task_max));
        m.figures = t.fig_lines.iter().map(|&l| len.saturating_sub(l + h - 1).min(task_max)).collect();
    }
    // The marker sits right above the text it counts; the text hangs from the bottom.
    let body_bottom = area.bottom() - u16::from(below);
    let body_y = if marker { body_bottom - (end - start) as u16 } else { area.y };
    let mut visible: Vec<Line> = t.lines[start..end].to_vec();
    clickable_rows(app, &t, start, &mut visible, Rect { y: body_y, height: (end - start) as u16, ..area });
    if head_h > 0 {
        let line = task::header_line(app.content.as_ref(), t.meta.get(start), &t.lines[start..end], area.width as usize);
        f.render_widget(Paragraph::new(header_link(app, line, task::header_page(app.content.as_ref(), t.meta.get(start)), head_area)), head_area);
    }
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
    // The same built task keeps its lines where they were: one scrolled line is a shift.
    let key = std::rc::Rc::as_ptr(&t) as usize as u64;
    Some(View { rect: Rect { y: body_y, height: (end - start) as u16, ..area }, top: start, key })
}

/// Records the rows of `t[start..]` that a click acts on (for the hit list) and draws the one
/// under the pointer reversed; for a command it says what the click does.
fn clickable_rows(app: &App, t: &task::Task, start: usize, visible: &mut [Line<'static>], rows: Rect) {
    act_rows(app, visible, rows, |k| t.meta.get(start + k).and_then(|x| x.action.clone()));
    let mut m = app.metrics.borrow_mut();
    let mut words: Vec<Vec<super::tokens::Token>> = visible
        .iter()
        .enumerate()
        .map(|(k, line)| if t.meta.get(start + k).is_some_and(|x| x.action.is_some()) { Vec::new() } else { super::tokens::tokens(line) })
        .map(|mut row| {
            row.retain(|w| app.leads_somewhere(&w.spot));
            row
        })
        .collect();
    let source = app.content.as_ref().map_or(String::new(), |c| crate::markup::plain(&c.task));
    super::tokens::join_wrapped(&mut words, visible, &source);
    // A split run is one word: hovering either part reverses both.
    let hovered = match app.hover {
        Some(Hover::Token(i)) => words.iter().flatten().nth(i).filter(|w| w.joined).map(|w| w.spot.clone()),
        _ => None,
    };
    for (k, line) in visible.iter_mut().enumerate() {
        for w in std::mem::take(&mut words[k]) {
            let index = m.tokens.len();
            let flash = match &w.spot {
                Spot::Copy(text) => app.copy_flash(text),
                Spot::Section(_) | Spot::Page(_) => None,
            };
            let link = !matches!(w.spot, Spot::Copy(_));
            let lit = app.hover == Some(Hover::Token(index)) || (w.joined && hovered.as_ref() == Some(&w.spot));
            let style = move |s: Style| match flash {
                Some(true) => s.fg(Color::Black).bg(Color::Green),
                Some(false) => s.fg(Color::White).bg(Color::Red),
                None if lit => s.add_modifier(Modifier::REVERSED),
                // A link reads as one before the pointer finds it.
                None if link => s.add_modifier(Modifier::UNDERLINED),
                None => s,
            };
            *line = super::tokens::restyle(std::mem::take(line), w.col, w.width, style);
            let rect = Rect { x: rows.x + w.col as u16, y: rows.y + k as u16, width: w.width as u16, height: 1 };
            m.tokens.push((rect.intersection(rows), w.spot));
        }
    }
}

/// The header's "S. 79" opens the script at that page, so the script is one click from the
/// task (user report: he did not find the script mode, it sat in the Esc menu only).
fn header_link(app: &App, line: Line<'static>, page: Option<u32>, row: Rect) -> Line<'static> {
    let Some(page) = page.filter(|&p| app.leads_somewhere(&Spot::Page(p))) else { return line };
    let width = format!("S. {page}").chars().count();
    let col = (line.width()).saturating_sub(width);
    let mut m = app.metrics.borrow_mut();
    let index = m.tokens.len();
    let rect = Rect { x: row.x + col as u16, y: row.y, width: width as u16, height: 1 };
    m.tokens.push((rect.intersection(row), Spot::Page(page)));
    let lit = app.hover == Some(Hover::Token(index));
    super::tokens::restyle(line, col, width, |s| if lit { s.add_modifier(Modifier::REVERSED) } else { s.add_modifier(Modifier::UNDERLINED) })
}

/// `clickable_rows` for any panel: `action_at(k)` is what row `k` of `visible` does.
pub(super) fn act_rows(app: &App, visible: &mut [Line<'static>], rows: Rect, action_at: impl Fn(usize) -> Option<Action>) {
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

/// Rows the prediction field shows at most; the cursor's row stays among them.
const FIELD_ROWS: usize = 6;

/// The field's rows for `text` with `slots` output lines: his lines (`Some`), then empty slots
/// (`None`), at most [`FIELD_ROWS`]. Also the index of the first shown row, and the cursor's
/// row (among the shown ones) and column (chars).
fn field(text: &str, cursor: usize, slots: usize) -> (Vec<Option<String>>, usize, usize, usize) {
    let before: String = text.chars().take(cursor).collect();
    let row = before.matches('\n').count();
    let col = before.rsplit('\n').next().unwrap_or("").chars().count();
    let mut rows: Vec<Option<String>> = text.split('\n').map(|l| Some(l.to_string())).collect();
    while rows.len() < slots {
        rows.push(None);
    }
    let first = (row + 1).saturating_sub(FIELD_ROWS);
    (rows.into_iter().skip(first).take(FIELD_ROWS).collect(), first, row - first, col)
}

/// The part of `text` that fits `width`, scrolled so the cursor stays visible.
fn visible(text: &str, cursor: usize, width: usize) -> (String, usize) {
    use unicode_width::UnicodeWidthChar;
    let cols = |c: &char| c.width().unwrap_or(0);
    let chars: Vec<char> = text.chars().collect();
    let width = width.max(1);
    // Columns, not chars: a wide character takes two. The cursor's own cell must stay inside.
    let mut start = 0;
    while start < cursor && chars[start..cursor].iter().map(cols).sum::<usize>() >= width {
        start += 1;
    }
    let mut shown = String::new();
    let mut used = 0;
    for c in &chars[start..] {
        if used + cols(c) > width {
            break;
        }
        used += cols(c);
        shown.push(*c);
    }
    (shown, chars[start..cursor].iter().map(cols).sum())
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
    use super::{field, visible};

    #[test]
    fn the_field_has_a_row_per_output_line_and_follows_the_cursor() {
        let (rows, first, row, col) = field("a\nbc", 4, 3);
        assert_eq!(rows, [Some("a".to_string()), Some("bc".into()), None]);
        assert_eq!((first, row, col), (0, 1, 2));
        let long = "1\n2\n3\n4\n5\n6\n7\n8";
        let (rows, first, row, _) = field(long, long.chars().count(), 8);
        assert_eq!((rows.len(), first, row), (6, 2, 5), "the cursor's row stays in view");
    }

    #[test]
    fn long_predictions_scroll_with_the_cursor() {
        assert_eq!(visible("abc", 3, 10), ("abc".into(), 3));
        assert_eq!(visible("abcdefgh", 8, 4), ("fgh".into(), 3));
        assert_eq!(visible("abcdefgh", 2, 4), ("abcd".into(), 2));
        assert_eq!(visible("äöü", 1, 2), ("äö".into(), 1));
    }
}

#[cfg(test)]
mod field_width_tests {
    use super::*;

    #[test]
    fn the_cursor_column_counts_display_columns() {
        assert_eq!(visible("日本", 2, 10), ("日本".to_string(), 4));
        assert_eq!(visible("a日", 1, 10).1, 1);
    }

    #[test]
    fn a_long_wide_text_scrolls_by_columns_and_keeps_the_cursor_inside() {
        let (shown, x) = visible("日本語日本語", 6, 5);
        assert!(x < 5, "cursor cell inside the field: {x}");
        assert!(unicode_width::UnicodeWidthStr::width(shown.as_str()) <= 5, "{shown}");
        let (_, x) = visible("abcdefgh", 8, 5);
        assert_eq!(x, 4, "narrow text behaves as before");
    }
}
