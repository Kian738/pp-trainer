//! Under a write task's result: his code against the official solution, only the lines that
//! differ (like a review diff), the changed words marked. Shown once his code compiled and ran.

use super::{bold, dim};
use crate::app::App;
use crate::code_diff::{self, Side};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// Rows shown at most; the rest is counted.
const MAX_ROWS: usize = 40;

/// The `Musterlösung` section, or nothing when there is no solution for this file.
pub(super) fn section(lines: &mut Vec<Line<'static>>, app: &App) {
    let Some(solution) = app.solution_code() else { return };
    let rows = code_diff::rows(&app.code, solution);
    if !lines.is_empty() {
        lines.push(Line::default());
    }
    if rows.is_empty() {
        lines.push(Line::from(vec![Span::styled("Musterlösung", bold()), Span::styled("   dein Code ist derselbe", dim())]));
        return;
    }
    lines.push(Line::from(vec![Span::styled("Musterlösung", bold()), Span::styled("   − deins · + Lösung", dim())]));
    for row in rows.iter().take(MAX_ROWS) {
        let (sign, base) = match row.side {
            Side::Context => ("  ", dim()),
            Side::Mine => ("− ", Style::default().fg(Color::Red)),
            Side::Solution => ("+ ", Style::default().fg(Color::Green)),
        };
        let mut spans = vec![Span::styled(sign, base)];
        spans.extend(row.parts.iter().map(|(text, changed)| {
            let style = if *changed { base.add_modifier(Modifier::BOLD | Modifier::UNDERLINED) } else { base };
            Span::styled(text.clone(), style)
        }));
        lines.push(Line::from(spans));
    }
    if rows.len() > MAX_ROWS {
        lines.push(Line::from(Span::styled(format!("… {} Zeilen weggelassen", rows.len() - MAX_ROWS), dim())));
    }
}
