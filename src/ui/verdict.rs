//! The rows on top of a result, one per thing that was checked:
//!
//! ```text
//! Vorhersage  ✓ stimmt
//! Ausgabe     ✗ Zeile 2 anders
//! Code        ○ weicht ab
//! ```
//!
//! Only the rows that apply: a prediction needs his words, `Ausgabe` a reference (the script or
//! the solution's run), `Code` a write task with a solution. ✓ green passed, ✗ red failed, ○ dim
//! "different, and that is fine".

use super::dim;
use crate::app::{App, FileResult};
use crate::compare::Verdict;
use crate::diff::Diff;
use crate::words;
use crate::write_task::{self, Check};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Pass,
    Fail,
    Other,
    Waiting,
}

impl Mark {
    fn glyph(self) -> &'static str {
        match self {
            Mark::Pass => "✓ ",
            Mark::Fail => "✗ ",
            Mark::Other => "○ ",
            Mark::Waiting => "… ",
        }
    }

    fn style(self) -> Style {
        match self {
            Mark::Pass => Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            Mark::Fail => Style::default().fg(Color::Red),
            Mark::Other => Style::default().fg(Color::Yellow),
            Mark::Waiting => dim(),
        }
    }
}

/// One row: label, glyph, words.
pub fn row(label: &str, mark: Mark, text: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<w$}", w = words::ROW_WIDTH), dim()),
        Span::styled(mark.glyph(), mark.style()),
        Span::styled(text.to_string(), mark.style()),
    ])
}

/// The rows for a run that compiled and ended. `script_same`: the script's output for this
/// file, compared with his (None: the script has none, or it is no reference for this kind).
pub fn rows(app: &App, r: &FileResult, stdout: &str, diff: Option<&Diff>, script_same: Option<bool>) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    // A value the program never set is different on every run: nothing to check it against.
    if r.outcome.uninitialized() {
        out.push(row(words::ROW_OUTPUT, Mark::Other, words::RANDOM_VALUE));
        return out;
    }
    if let Some(c) = &r.comparison {
        let (mark, text) = match c.verdict() {
            Verdict::Exact => (Mark::Pass, words::MATCHES.to_string()),
            v @ Verdict::Differs(_) => (Mark::Fail, v.text()),
            v => (Mark::Other, v.text()),
        };
        out.push(row(words::ROW_PREDICTION, mark, &text));
    }
    let mut output_ok = false;
    if app.is_write() {
        let from_solution = app.reference_is_solution();
        match write_task::check(app.reference().as_deref(), stdout) {
            Check::Match => {
                output_ok = true;
                let same = if from_solution { words::SAME_AS_SOLUTION } else { words::SAME_AS_SCRIPT };
                out.push(row(words::ROW_OUTPUT, Mark::Pass, same));
            }
            Check::Differs { line, .. } => {
                let text = diff.map_or_else(|| format!("Zeile {line} anders"), Diff::text);
                out.push(row(words::ROW_OUTPUT, Mark::Fail, &text));
            }
            Check::NoReference if app.solution_pending() => out.push(row(words::ROW_OUTPUT, Mark::Waiting, words::SOLUTION_RUNNING)),
            Check::NoReference => {}
        }
        if app.solution_code().is_some() {
            if app.code_is_solution() {
                out.push(row(words::ROW_CODE, Mark::Pass, words::SAME_AS_SOLUTION));
            } else {
                let text = if output_ok { words::CODE_DIFFERS_OUTPUT_OK } else { words::CODE_DIFFERS };
                out.push(row(words::ROW_CODE, Mark::Other, text));
            }
        }
    } else if let Some(same) = script_same {
        out.push(if same { row(words::ROW_OUTPUT, Mark::Pass, words::SAME_AS_SCRIPT) } else { row(words::ROW_OUTPUT, Mark::Other, words::OTHER_THAN_SCRIPT) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(l: &Line) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn a_row_lines_up_its_glyph_after_the_label() {
        let a = row(words::ROW_PREDICTION, Mark::Pass, "stimmt");
        let b = row(words::ROW_CODE, Mark::Other, "weicht ab");
        assert_eq!(text(&a), "Vorhersage  ✓ stimmt");
        assert_eq!(text(&b), "Code        ○ weicht ab");
        assert_eq!(a.spans[1].style.fg, Some(Color::Green));
        assert_eq!(row("Ausgabe", Mark::Fail, "x").spans[1].style.fg, Some(Color::Red));
    }
}
