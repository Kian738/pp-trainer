//! The output pane: in the result phase the program's output (and what goes with it: his
//! prediction, warnings, what the script says) sits in its own box under the code, so the task
//! stays in the right-hand panel. Its height is what the text needs, up to 40 % of the code
//! column, or what he dragged the top border to.

use super::panel::{act_rows, block};
use super::{ACCENT, MIN_CODE_ROWS, dim, result};
use crate::app::{App, Hover};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// The pane keeps at least its border and one line.
pub(super) const MIN_OUTPUT_ROWS: u16 = 3;

/// The code column cut in two. `code` is `None` when the column is too short for both (the
/// output then has all of it); `output` is `None` outside the result phase. `auto` is the
/// automatic height of the output pane (0 without one).
pub(super) struct Split {
    pub code: Option<Rect>,
    pub output: Option<Rect>,
    pub auto: u16,
}

/// Width of the text inside the pane: the border and the padding take two columns each.
fn text_width(pane: u16) -> usize {
    pane.saturating_sub(4) as usize
}

/// Rows the pane needs for its text at the column width `col`, borders included.
fn wanted(app: &App, col: u16) -> Option<u16> {
    let (r, file) = app.result().zip(app.file_name())?;
    let (lines, _) = result::lines(app, r, file, text_width(col).max(1));
    Some(lines.len().min(u16::MAX as usize - 2) as u16 + 2)
}

/// Code on top, the output pane under it (result phase only). The code keeps `MIN_CODE_ROWS`
/// and the pane at least `MIN_OUTPUT_ROWS`; in a column too short for both, the pane takes it all.
pub(super) fn split(app: &App, col: Rect) -> Split {
    let whole = Split { code: Some(col), output: None, auto: 0 };
    if app.phase != crate::app::Phase::Result {
        return whole;
    }
    let Some(need) = wanted(app, col.width) else { return whole };
    let h = col.height;
    if h < MIN_CODE_ROWS + MIN_OUTPUT_ROWS {
        return Split { code: None, output: Some(col), auto: 0 };
    }
    let most = h - MIN_CODE_ROWS;
    let cap = (h * 2 / 5).max(MIN_OUTPUT_ROWS).min(most);
    let auto = need.clamp(MIN_OUTPUT_ROWS, cap);
    let rows = app.state.output_rows.map_or(auto, |r| r.clamp(MIN_OUTPUT_ROWS, most));
    Split {
        code: Some(Rect { height: h - rows, ..col }),
        output: Some(Rect { y: col.y + h - rows, height: rows, ..col }),
        auto,
    }
}

/// The box, from the top of the text; a dim `↓ mehr` on the last row while there is more below.
pub(super) fn draw(f: &mut Frame, app: &App, area: Rect) {
    let inner = block().inner(area);
    let v = app.variant.as_ref();
    let mut frame = block();
    if let Some(v) = v {
        // What the lines say: this is not the real result.
        let title = if v.to == v.from { format!(" {} gewählt ", v.from) } else { format!(" {} ", v.label()) };
        frame = frame.title(Line::from(Span::styled(title, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))));
        // Picked with the keyboard: what the next key does.
        let next = if app.number_waits() { Some(" Enter führt aus ") } else if v.to == v.from && !v.held() { Some(" + − ändert ") } else { None };
        if let Some(next) = next {
            frame = frame.title_bottom(Line::from(Span::styled(next, dim())).right_aligned());
        }
    } else if matches!(app.hover, Some(Hover::Number(_))) {
        frame = frame.title_bottom(Line::from(Span::styled(" Zahl ziehen ←→ · Strg+→ ", dim())).right_aligned());
    }
    f.render_widget(frame, area);
    if app.dragging_output || app.hover == Some(Hover::OutputDivider) {
        // The border that is grabbed, like the divider between the columns.
        let accent = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD);
        let buf = f.buffer_mut();
        for x in area.left()..area.right() {
            buf[(x, area.y)].set_style(accent);
        }
    }
    let Some((r, file)) = app.result().zip(app.file_name()) else { return };
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let width = inner.width as usize;
    // A dragged number: the old output stays (dimmed) while it is held, then "läuft …", then its own.
    let shown = v.and_then(|v| v.outcome.as_ref().map(|o| result::variant_lines(app, o, width)));
    let (lines, acts) = match (v, shown) {
        (Some(v), _) if v.running() && !v.held() => (vec![Line::from(Span::styled("läuft …", dim()))], vec![]),
        (_, Some(s)) => s,
        _ => result::lines(app, r, file, width),
    };
    let h = inner.height as usize;
    let max = lines.len().saturating_sub(h);
    let off = app.result_off.min(max);
    let more = off < max;
    let shown = if more { h - 1 } else { h };
    {
        let mut m = app.metrics.borrow_mut();
        m.result_max = max;
        m.result_page = h;
    }
    let mut visible: Vec<Line> = lines.into_iter().skip(off).take(shown).collect();
    let rows = Rect { height: visible.len() as u16, ..inner };
    act_rows(app, &mut visible, rows, |k| acts.iter().find(|(at, _)| *at == off + k).map(|(_, a)| a.clone()));
    let body = Paragraph::new(visible).style(if v.is_some_and(|v| v.held()) { dim() } else { Style::default() });
    f.render_widget(body, inner);
    if more {
        let row = Rect { y: inner.bottom() - 1, height: 1, ..inner };
        f.render_widget(Paragraph::new(Line::from(Span::styled("↓ mehr", dim()))), row);
    }
}
