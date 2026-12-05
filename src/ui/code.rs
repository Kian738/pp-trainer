//! The code pane: line numbers, C colours, a mark on lines gcc complained about.

use super::wrap::clip_spans;
use super::{ACCENT, bold, dim};
use crate::app::App;
use crate::diag::Kind;
use crate::highlight::{self, Tok};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

fn tok_style(t: Tok) -> Style {
    match t {
        Tok::Plain => Style::default(),
        Tok::Keyword => Style::default().fg(Color::Magenta),
        Tok::Type => Style::default().fg(Color::LightBlue).add_modifier(Modifier::BOLD),
        Tok::Str => Style::default().fg(Color::Green),
        Tok::Number => Style::default().fg(Color::Yellow),
        Tok::Comment => Style::default().add_modifier(Modifier::DIM | Modifier::ITALIC),
        Tok::Preproc => Style::default().fg(Color::Magenta).add_modifier(Modifier::DIM),
    }
}

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let diags = app.result().map(|r| r.outcome.diags.as_slice()).unwrap_or_default();
    let mark = |n: usize| {
        let worst = diags.iter().filter(|d| d.line == n).map(|d| d.kind).min_by_key(|k| *k == Kind::Warning)?;
        Some(if worst == Kind::Error { Color::Red } else { Color::Yellow })
    };
    let total = app.code.lines().count();
    let num_w = total.max(1).to_string().len();
    let mut in_block = false;
    let mut lines = Vec::with_capacity(total);
    for (i, raw) in app.code.lines().enumerate() {
        let text = raw.replace('\t', "    ");
        let n = i + 1;
        let mut spans = vec![
            match mark(n) {
                Some(c) => Span::styled("▌", Style::default().fg(c)),
                None => Span::raw(" "),
            },
            Span::styled(format!("{n:>num_w$}  "), dim()),
        ];
        for (t, r) in highlight::line(&text, &mut in_block) {
            spans.push(Span::styled(text[r].to_string(), tok_style(t)));
        }
        lines.push(Line::from(clip_spans(spans, area.width.saturating_sub(2) as usize)));
    }
    let inner_h = area.height.saturating_sub(2) as usize;
    let max = total.saturating_sub(inner_h);
    app.metrics.borrow_mut().code_max = Some(max);
    let scroll = app.scroll.min(max) as u16;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(dim())
        .title(file_tabs(app));
    let block = if total > inner_h {
        let pos = format!(" {}–{} / {total} ", scroll as usize + 1, (scroll as usize + inner_h).min(total));
        block.title_bottom(Line::from(Span::styled(pos, dim())).right_aligned())
    } else {
        block
    };
    f.render_widget(Paragraph::new(lines).block(block).scroll((scroll, 0)), area);
}

/// The pane says it is read-only and how to change it, then the files: ` p.c ` for one file;
/// ` p1.c · p2.c · … ` with the current one bold and a dot on files that ran.
fn file_tabs(app: &App) -> Line<'static> {
    let Some(e) = app.current() else { return Line::default() };
    let mut spans = vec![
        Span::raw(" "),
        Span::styled("Code · nur lesen · Strg+E öffnet in VS Code", bold()),
        Span::raw("   "),
    ];
    for (i, f) in e.files.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  ", dim()));
        }
        let ran = app.results.contains_key(f) && e.files.len() > 1;
        let style = if i == app.file { bold().fg(ACCENT) } else { dim() };
        spans.push(Span::styled(format!("{f}{}", if ran { "✓" } else { "" }), style));
    }
    if e.files.len() > 1 {
        spans.push(Span::styled("   Tab ", dim()));
    } else {
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}
