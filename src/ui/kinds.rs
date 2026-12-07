//! The result rows that depend on the example's kind: the exit codes still to see, the chain
//! that ran, the build that had to fail, the value that goes to Moodle.

use super::{bold, dim};
use crate::app::{App, FileResult};
use crate::kind::Kind;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

fn ok() -> Style {
    Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
}

/// Rows above the output.
pub fn head(lines: &mut Vec<Line<'static>>, app: &App, kind: &Kind, r: &FileResult) {
    match kind {
        Kind::ExitCode(want) => {
            let code = r.outcome.run.as_ref().filter(|_| r.outcome.compiled()).and_then(|x| x.code);
            let mut spans = vec![Span::styled("Exit-Code  ", bold())];
            spans.push(code.map_or_else(|| Span::styled("–", dim()), |c| Span::styled(c.to_string(), bold().fg(Color::Yellow))));
            lines.push(Line::from(spans));
            lines.push(Line::from(checklist(want, app.exits_seen())));
        }
        Kind::Chain => {
            let mut spans = vec![Span::styled(app.chain_line(), dim())];
            if let Some(stop) = app.chain_stop() {
                spans.push(Span::styled(format!("   stoppt nach {stop}"), Style::default().fg(Color::Yellow)));
            }
            lines.push(Line::from(spans));
        }
        Kind::CompileError if !r.outcome.compiled() && r.outcome.problem.is_none() => {
            lines.push(Line::from(vec![Span::styled("✓ ", ok()), Span::raw("Compiler meldet Fehler, wie im Skript")]));
        }
        Kind::CompileError if r.outcome.compiled() => {
            lines.push(Line::from(Span::styled("○ kompiliert – im Skript meldet der Compiler einen Fehler", Style::default().fg(Color::Yellow))));
        }
        _ => {}
    }
}

/// Rows below the output.
pub fn tail(lines: &mut Vec<Line<'static>>, kind: &Kind, r: &FileResult) {
    if *kind == Kind::Measure && r.outcome.compiled() && r.outcome.run.is_some() {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled("Werte in Moodle eintragen", dim())));
    }
}

/// `0 ✓  1 ○`: each code the task names, ticked once a run of his ended with it. Without
/// named codes: the codes seen.
fn checklist(want: &[i32], seen: &[i32]) -> Vec<Span<'static>> {
    let codes: &[i32] = if want.is_empty() { seen } else { want };
    let mut spans = Vec::new();
    for (i, c) in codes.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        let hit = seen.contains(c);
        spans.push(Span::raw(c.to_string()));
        spans.push(if hit { Span::styled(" ✓", ok()) } else { Span::styled(" ○", dim()) });
    }
    if codes.is_empty() {
        spans.push(Span::styled("noch kein Lauf", dim()));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &[Span]) -> String {
        s.iter().map(|x| x.content.as_ref()).collect()
    }

    #[test]
    fn the_checklist_ticks_what_he_saw() {
        assert_eq!(text(&checklist(&[0, 1], &[1])), "0 ○   1 ✓");
        assert_eq!(text(&checklist(&[], &[3])), "3 ✓");
        assert_eq!(text(&checklist(&[], &[])), "noch kein Lauf");
    }
}
