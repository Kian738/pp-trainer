//! The right-hand panel: the question, the real output next to his prediction, gcc's warnings.

use super::{ACCENT, bold, dim, relative};
use crate::app::{App, FileResult, Phase};
use crate::catalog::is_gap;
use crate::compare::Comparison;
use crate::diag::{Diag, Kind};
use crate::exec::TIMEOUT;
use crate::schedule;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph, Wrap};

fn block() -> Block<'static> {
    Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(dim()).padding(Padding::horizontal(1))
}

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let inner = block().inner(area);
    let mut lines: Vec<Line> = Vec::new();
    match (app.phase, app.result()) {
        (Phase::Result, Some(r)) => result(&mut lines, r),
        _ => {
            lines.push(Line::from(Span::styled("Was gibt es aus?", bold())));
            if is_gap(&app.code) {
                lines.push(Line::from(Span::styled(
                    "Hier fehlt Code: im Editor ergänzen und speichern, dann läuft es von selbst.",
                    Style::default().fg(Color::Yellow),
                )));
            }
            lines.push(Line::default());
            let field_y = inner.y + lines.len() as u16;
            let width = inner.width.saturating_sub(2) as usize;
            let (shown, cursor_x) = visible(&app.input.text, app.input.cursor, width);
            lines.push(Line::from(vec![Span::styled("› ", bold().fg(ACCENT)), Span::raw(shown)]));
            if app.input.text.is_empty() {
                lines.push(Line::from(Span::styled("Tippen oder nur denken.", dim())));
            }
            if app.phase == Phase::Running {
                lines.push(Line::default());
                lines.push(Line::from(Span::styled("kompiliert und läuft …", dim())));
            } else if !app.help && field_y < inner.bottom() {
                f.set_cursor_position(Position { x: inner.x + 2 + cursor_x as u16, y: field_y });
            }
        }
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block()), area);
}

/// The part of `text` that fits `width`, scrolled so the cursor stays visible.
fn visible(text: &str, cursor: usize, width: usize) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let width = width.max(1);
    let start = (cursor + 1).saturating_sub(width);
    (chars[start..chars.len().min(start + width)].iter().collect(), cursor - start)
}

fn section(lines: &mut Vec<Line<'static>>, title: &str, right: Option<Span<'static>>) {
    if !lines.is_empty() {
        lines.push(Line::default());
    }
    let mut spans = vec![Span::styled(title.to_string(), bold())];
    if let Some(r) = right {
        spans.push(Span::raw("   "));
        spans.push(r);
    }
    lines.push(Line::from(spans));
}

fn result(lines: &mut Vec<Line<'static>>, r: &FileResult) {
    let o = &r.outcome;
    if let Some(p) = &o.problem {
        section(lines, "Ging nicht", None);
        lines.push(Line::from(Span::styled(p.clone(), Style::default().fg(Color::Red))));
        return;
    }
    if !o.compiled() {
        section(lines, "Kompiliert nicht", None);
        diags(lines, &o.diags, Kind::Error);
        if let Some(raw) = &o.raw_error {
            lines.extend(raw.lines().map(|l| Line::from(Span::styled(l.to_string(), dim()))));
        }
        diags_section(lines, &o.diags);
        return;
    }
    let Some(run) = &o.run else { return };
    let exit = match run.code {
        Some(0) => Span::styled(format!("Exit 0 · {} ms", run.millis), dim()),
        Some(c) => Span::styled(format!("Exit {c} · {} ms", run.millis), Style::default().fg(Color::Yellow)),
        None => Span::styled(format!("nach {} s gestoppt", TIMEOUT.as_secs()), Style::default().fg(Color::Yellow)),
    };
    section(lines, "Ausgabe", Some(exit));
    output(lines, &run.stdout, r.comparison.as_ref());
    if !run.stderr.trim().is_empty() {
        lines.extend(run.stderr.lines().map(|l| Line::from(Span::styled(l.to_string(), Style::default().fg(Color::Red)))));
    }
    if let Some(c) = &r.comparison {
        let verdict = if c.exact() {
            Span::styled("stimmt", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD))
        } else {
            let n = c.misses();
            Span::styled(format!("{n} {} anders", if n == 1 { "Wort" } else { "Wörter" }), Style::default().fg(Color::Yellow))
        };
        section(lines, "Deine Vorhersage", Some(verdict));
        let mut spans = Vec::new();
        for (w, hit) in &c.predicted {
            let st = if *hit { Style::default().fg(Color::Green) } else { Style::default().fg(Color::Red).add_modifier(Modifier::CROSSED_OUT) };
            spans.push(Span::styled(w.clone(), st));
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }
    diags_section(lines, &o.diags);
}

/// The real output; words he did not predict are underlined in yellow.
fn output(lines: &mut Vec<Line<'static>>, stdout: &str, cmp: Option<&Comparison>) {
    if stdout.is_empty() {
        lines.push(Line::from(Span::styled("(keine Ausgabe)", dim())));
        return;
    }
    let miss = Style::default().fg(Color::Yellow).add_modifier(Modifier::UNDERLINED | Modifier::BOLD);
    for (i, text) in stdout.lines().enumerate() {
        let mut spans = Vec::new();
        let mut at = 0;
        for w in cmp.into_iter().flat_map(|c| c.actual.iter()).filter(|w| w.line == i && !w.hit) {
            spans.push(Span::raw(text[at..w.start].to_string()));
            spans.push(Span::styled(text[w.start..w.end].to_string(), miss));
            at = w.end;
        }
        spans.push(Span::raw(text[at..].to_string()));
        lines.push(Line::from(spans));
    }
    if !stdout.ends_with('\n') {
        lines.push(Line::from(Span::styled("(ohne Zeilenumbruch am Ende)", dim())));
    }
}

fn diags_section(lines: &mut Vec<Line<'static>>, all: &[Diag]) {
    let n = all.iter().filter(|d| d.kind == Kind::Warning).count();
    if n > 0 {
        section(lines, if n == 1 { "Warnung" } else { "Warnungen" }, None);
        diags(lines, all, Kind::Warning);
    }
}

fn diags(lines: &mut Vec<Line<'static>>, all: &[Diag], kind: Kind) {
    let color = if kind == Kind::Error { Color::Red } else { Color::Yellow };
    for d in all.iter().filter(|d| d.kind == kind) {
        let mut spans = vec![Span::styled(format!("Z. {}  ", d.line), Style::default().fg(color)), Span::raw(d.message.clone())];
        if let Some(fl) = &d.flag {
            spans.push(Span::styled(format!("  {fl}"), dim()));
        }
        lines.push(Line::from(spans));
    }
}

/// Nothing new and nothing due.
pub fn done(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![
        Line::default(),
        Line::from(Span::styled("Alles durch.", bold().fg(ACCENT))),
        Line::default(),
        Line::from("Neue Beispiele kommen nach git pull von selbst dazu."),
    ];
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
