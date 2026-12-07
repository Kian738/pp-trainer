//! The code pane: line numbers, C colours, a mark on lines gcc complained about.

use super::wrap::clip_spans;
use super::{ACCENT, bold, dim};
use crate::app::{App, Hover, NumberSpot};
use crate::app::variant::literal;
use unicode_width::UnicodeWidthStr;
use crate::diag::Kind;
use crate::highlight::{self, Tok};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

const PREPROC: Color = Color::Rgb(140, 115, 205);

pub(super) fn tok_style(t: Tok) -> Style {
    match t {
        Tok::Plain => Style::default(),
        Tok::Keyword => Style::default().fg(Color::Magenta),
        Tok::Type => Style::default().fg(Color::LightBlue).add_modifier(Modifier::BOLD),
        Tok::Str => Style::default().fg(Color::Green),
        Tok::Number => Style::default().fg(Color::Yellow),
        Tok::Comment => Style::default().add_modifier(Modifier::DIM | Modifier::ITALIC),
        // Lavender, apart from the magenta keywords and readable on light and dark backgrounds
        // (contrast about 4:1 on both); DIM made `#include` look disabled.
        Tok::Preproc => Style::default().fg(PREPROC),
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
    // Rows of text and the first one shown, for the rectangles of the numbers he can drag.
    let inner_h = area.height.saturating_sub(2) as usize;
    let scroll = app.scroll.min(total.saturating_sub(inner_h));
    let grab = app.variants_allowed();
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
        let mut nth = 0;
        for (t, r) in highlight::line(&text, &mut in_block) {
            let mut style = tok_style(t);
            if t == Tok::Number
                && let Some((_, value)) = literal(&text[r.clone()]).filter(|_| grab)
            {
                // Where it is on screen: border, marker, line number and two spaces, then the text so far.
                let x = area.x + 2 + (num_w + 2) as u16 + text[..r.start].width() as u16;
                let right = area.right().saturating_sub(1);
                let (row, rows) = (i.wrapping_sub(scroll), inner_h);
                if x < right && i >= scroll && row < rows {
                    let width = (text[r.clone()].width() as u16).min(right - x);
                    let rect = Rect { x, y: area.y + 1 + row as u16, width, height: 1 };
                    let mut m = app.metrics.borrow_mut();
                    let hot = app.hover == Some(Hover::Number(m.numbers.len()));
                    let changed = app.variant.as_ref().is_some_and(|v| v.is_at(i, nth));
                    if changed {
                        style = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                    } else if hot {
                        style = style.add_modifier(Modifier::UNDERLINED | Modifier::BOLD);
                    }
                    m.numbers.push(NumberSpot { rect, line: i, nth, value });
                }
                nth += 1;
            }
            spans.push(Span::styled(text[r].to_string(), style));
        }
        lines.push(Line::from(clip_spans(spans, area.width.saturating_sub(2) as usize)));
    }
    let max = total.saturating_sub(inner_h);
    app.metrics.borrow_mut().code_max = Some(max);
    let scroll = app.scroll.min(max) as u16;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(dim())
        .title(file_tabs(app, area.width.saturating_sub(2) as usize));
    let block = if total > inner_h {
        let pos = format!(" {}–{} / {total} ", scroll as usize + 1, (scroll as usize + inner_h).min(total));
        block.title_bottom(Line::from(Span::styled(pos, dim())).right_aligned())
    } else {
        block
    };
    f.render_widget(Paragraph::new(lines).block(block).scroll((scroll, 0)), area);
}

/// What the pane is for, longest wording first: a prediction example is read here, a write task
/// is edited in VS Code. The shorter ones are for narrow panes.
fn pane_words(write: bool) -> &'static [&'static str] {
    if write {
        &["Code · in VS Code bearbeiten", "Code · in VS Code", "Code"]
    } else {
        &["Code · nur lesen", "Code"]
    }
}

/// The pane's title: what it is, then the files (` p.c ` for one; ` p1.c  p2.c ` with the
/// current one bold and a check on files that ran). `width` is what fits between the corners.
/// Tabs that do not fit scroll so the current one stays visible, and a dim `+N` says how many
/// are hidden.
fn file_tabs(app: &App, width: usize) -> Line<'static> {
    let Some(e) = app.current() else { return Line::default() };
    let many = e.files.len() > 1;
    let tabs: Vec<(String, bool)> = e
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (format!("{f}{}", if app.results.contains_key(f) && many { "✓" } else { "" }), i == app.file))
        .collect();
    let w = |s: &str| s.chars().count();
    // The words give way first, but never below the bare "Code" and the current tab.
    let current = tabs.get(app.file).map_or(0, |t| w(&t.0));
    let words = pane_words(app.is_write());
    let word = words.iter().find(|x| 1 + w(x) + 3 + current < width).unwrap_or(&words[words.len() - 1]);
    let budget = width.saturating_sub(1 + w(word) + 3 + 1);
    // The first tab to show: the earliest start from which the current tab is in view.
    let span = |from: usize, to: usize| -> usize { tabs[from..to].iter().map(|t| w(&t.0)).sum::<usize>() + 2 * (to - from).saturating_sub(1) };
    let fits = |from: usize, to: usize| {
        let hidden = tabs.len() - (to - from);
        span(from, to) + if hidden > 0 { 1 + w(&format!("+{hidden}")) } else { 0 } <= budget
    };
    let (mut from, mut to) = (0, tabs.len());
    'find: for s in 0..=app.file.min(tabs.len().saturating_sub(1)) {
        for e in (s + 1..=tabs.len()).rev() {
            if e > app.file && fits(s, e) {
                (from, to) = (s, e);
                break 'find;
            }
        }
        (from, to) = (s, (s + 1).min(tabs.len()));
    }
    let mut spans = vec![Span::raw(" "), Span::styled(*word, bold()), Span::raw("   ")];
    for (i, (name, cur)) in tabs[from..to].iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  ", dim()));
        }
        spans.push(Span::styled(name.clone(), if *cur { bold().fg(ACCENT) } else { dim() }));
    }
    let hidden = tabs.len() - (to - from);
    if hidden > 0 {
        spans.push(Span::styled(format!(" +{hidden}"), dim()));
    } else if many && Line::from(spans.clone()).width() + "   Tab ".len() < width {
        spans.push(Span::styled("   Tab ", dim()));
    } else {
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}
