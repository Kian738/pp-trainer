//! Script blocks (`markup`) as wrapped, styled rows for a width. Shared by the task panel and
//! the reader. Every row knows its block, its page and its nearest heading, and may carry an
//! action (a click target). Text without markup is drawn exactly as the task panel always did.

use super::code::tok_style;
use super::wrap::{wrap_hanging, wrap_line};
use super::{ACCENT, bold, dim, inline};
use crate::highlight;
use crate::markup::{Block, Item, TermLine};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Reader,
    Task,
}

/// What a click on a row does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Copy this command (no prompt, no comment).
    Copy(String),
    /// Open this figure file.
    Fig(String),
    /// Open the current file in the editor at this line (1-based, as gcc says it) and column.
    Goto { line: usize, col: usize },
    /// Reveal the next stage of the Tipp.
    Tip,
    /// Open the script at this 0-based line.
    Before(usize),
    /// Scroll the task panel back to what he is asked to do (the `Aufgabe` row, else the top).
    ToTask,
    /// Show all compiler warnings, or only the first again.
    Compiler,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub line: Line<'static>,
    /// Index of the item in the parsed list this row belongs to.
    pub block: usize,
    /// The printed page the row is on (the latest `@page`, or the start page).
    pub page: u32,
    /// Index into `Doc::heads` of the nearest heading at or above the row.
    pub head: Option<usize>,
    pub action: Option<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub level: u8,
    pub num: String,
    pub title: String,
    pub page: u32,
    /// Index of the heading's first row in `Doc::rows`.
    pub row: usize,
    pub block: usize,
}

impl Head {
    /// "4.5 Die Haupt-Funktion main", or just the title.
    pub fn text(&self) -> String {
        if self.num.is_empty() { self.title.clone() } else { format!("{} {}", self.num, self.title).trim_end().to_string() }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Doc {
    pub rows: Vec<Row>,
    pub heads: Vec<Head>,
    /// The text's `@fig` lines in order, where each one sits.
    pub figs: Vec<FigAt>,
}

/// One `@fig` line: its file and the rows reserved for the image (under the caption rows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigAt {
    pub file: String,
    /// First caption row (a task text without a sizer has none).
    pub caption: Option<usize>,
    /// First reserved image row, its width in columns and its height in rows; `None` when the
    /// image is not drawn (no graphics, unreadable file, no room): the caption alone stays.
    pub image: Option<(usize, u16, u16)>,
}

/// Tells how many columns and rows a figure file takes, or `None` when it is not drawn.
pub type Sizer<'a> = &'a mut dyn FnMut(&str) -> Option<(u16, u16)>;

/// A bar in front of boxed blocks (code and terminal): reads as a box in light and dark themes.
const BAR: &str = "▎ ";

/// Rows for `items` at `width` columns. `label` turns an example id into its label (reader
/// rule); `start_page` is the page before the first `@page`.
pub fn render(items: &[Item], width: usize, mode: Mode, label: &dyn Fn(&str) -> String, start_page: u32) -> Doc {
    render_figs(items, width, mode, label, start_page, None)
}

/// [`render`] with figure rows: with a `sizer` every `@fig` gets its caption row (also in task
/// mode) and the rows its image is drawn over. The reader always has the caption row.
pub fn render_figs(items: &[Item], width: usize, mode: Mode, label: &dyn Fn(&str) -> String, start_page: u32, mut sizer: Option<Sizer>) -> Doc {
    let width = width.max(1);
    let legacy = items.iter().all(|i| matches!(i.block, Block::Para(_)));
    let mut r = Renderer { doc: Doc::default(), page: start_page, head: None, last: None };
    for (idx, item) in items.iter().enumerate() {
        let mut fig: Option<(String, Option<(u16, u16)>)> = None;
        let rows: Vec<(Line<'static>, Option<Action>)> = match &item.block {
            Block::Page(n) => {
                r.page = *n;
                continue;
            }
            Block::Ex(id) => match mode {
                Mode::Reader => vec![(rule(&label(id), width), None)],
                Mode::Task => continue,
            },
            Block::Fig { file, caption } => {
                if mode == Mode::Task && sizer.is_none() {
                    r.doc.figs.push(FigAt { file: file.clone(), caption: None, image: None });
                    continue;
                }
                fig = Some((file.clone(), sizer.as_mut().and_then(|s| s(file))));
                figure(file, caption, width)
            }
            Block::Heading { level, .. } => {
                r.gap(idx, if *level <= 2 { 2 } else { 1 }, &item.block);
                r.heading(idx, &item.block, width);
                continue;
            }
            Block::Para(lines) => para(lines, legacy, width),
            Block::Bullet(text) => bullet(text, width),
            Block::Code { lines } => code(lines, width),
            Block::Term { lines } => term(lines, width),
            Block::Table { header, rows } => table(header, rows, width),
        };
        r.gap(idx, 1, &item.block);
        let caption = r.doc.rows.len();
        for (line, action) in rows {
            r.push(idx, line, action);
        }
        if let Some((file, size)) = fig {
            let image = size.map(|(cols, n)| (r.doc.rows.len(), cols, n));
            for _ in 0..size.map_or(0, |(_, n)| n) {
                r.push(idx, Line::default(), None);
            }
            r.doc.figs.push(FigAt { file, caption: Some(caption), image });
        }
        r.last = Some(&item.block);
    }
    r.doc
}

struct Renderer<'a> {
    doc: Doc,
    page: u32,
    head: Option<usize>,
    /// The last block that put rows out.
    last: Option<&'a Block>,
}

impl<'a> Renderer<'a> {
    fn push(&mut self, block: usize, line: Line<'static>, action: Option<Action>) {
        self.doc.rows.push(Row { line, block, page: self.page, head: self.head, action });
    }

    /// Blank rows between the last block and the next one: none at the top and none between bullets.
    fn gap(&mut self, block: usize, n: usize, next: &Block) {
        let Some(last) = self.last else { return };
        if matches!((last, next), (Block::Bullet(_), Block::Bullet(_))) {
            return;
        }
        for _ in 0..n {
            self.push(block, Line::default(), None);
        }
    }

    fn heading(&mut self, idx: usize, block: &'a Block, width: usize) {
        let Block::Heading { level, num, title } = block else { return };
        let head = Head { level: *level, num: num.clone(), title: title.clone(), page: self.page, row: self.doc.rows.len(), block: idx };
        let style = if *level <= 2 { bold().fg(ACCENT) } else { bold() };
        self.head = Some(self.doc.heads.len());
        let text = head.text();
        self.doc.heads.push(head);
        for line in wrap_line(Line::from(Span::styled(text, style)), width) {
            self.push(idx, line, None);
        }
        self.last = Some(block);
    }
}

fn plain(lines: Vec<Line<'static>>) -> Vec<(Line<'static>, Option<Action>)> {
    lines.into_iter().map(|l| (l, None)).collect()
}

/// `── Beispiel 04.05 a) ───────`, filled to the width.
fn rule(label: &str, width: usize) -> Line<'static> {
    let head = format!("── Beispiel {label} ");
    let fill = width.saturating_sub(head.width());
    Line::from(Span::styled(format!("{head}{}", "─".repeat(fill)), dim()))
}

fn figure(file: &str, caption: &str, width: usize) -> Vec<(Line<'static>, Option<Action>)> {
    let text = if caption.trim().is_empty() { "Abbildung · klicken öffnet".to_string() } else { format!("Abbildung: {} · klicken öffnet", caption.trim()) };
    wrap_line(Line::from(Span::styled(text, dim())), width).into_iter().map(|l| (l, Some(Action::Fig(file.to_string())))).collect()
}

fn bullet(text: &str, width: usize) -> Vec<(Line<'static>, Option<Action>)> {
    let body = wrap_line(Line::from(inline::spans(text, Style::default())), width.saturating_sub(2));
    plain(body.into_iter().enumerate().map(|(k, row)| prefixed(if k == 0 { "• " } else { "  " }, row)).collect())
}

fn prefixed(lead: &'static str, row: Line<'static>) -> Line<'static> {
    let mut spans = vec![Span::raw(lead)];
    spans.extend(row.spans);
    Line::from(spans)
}

/// `a) Geben Sie …` → (`a)`, `Geben Sie …`): a lower-case letter, a parenthesis, a space.
fn label(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_lowercase() && b[1] == b')' && b[2] == b' ').then(|| (&s[..2], &s[3..]))
}

/// A heading: a section number with at least one dot ("5.6 Funktion printf"), then a capital
/// letter; at most 60 columns and no final stop. A list line, a code line or a number in prose
/// ("3.14 ist ungefähr pi") is not one.
pub(super) fn is_heading(s: &str) -> bool {
    let Some((number, title)) = s.split_once(' ') else { return false };
    let parts: Vec<&str> = number.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()))
        && title.chars().next().is_some_and(char::is_uppercase)
        && s.chars().count() <= 60
        && !s.ends_with(['.', ':', '?', '!', ',', ';', ')', '{', '}'])
}

/// Prose. Old text (no markup anywhere) keeps its line breaks and its guessed structure: a lone
/// numbered line is a bold heading, `a)` is bold, `• ` hangs. With markup the lines are one.
fn para(lines: &[String], legacy: bool, width: usize) -> Vec<(Line<'static>, Option<Action>)> {
    let mut out = Vec::new();
    for raw in lines {
        let words = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() {
            out.push(Line::default());
        } else if !legacy {
            out.extend(wrap_line(Line::from(inline::spans(&words, Style::default())), width));
        } else if lines.len() == 1 && is_heading(&words) {
            out.extend(wrap_line(Line::from(Span::styled(words, bold())), width));
        } else if let Some(item) = words.strip_prefix("• ") {
            return_bullet(&mut out, item, width);
        } else {
            let spans = match label(&words) {
                Some((lab, rest)) => {
                    let mut s = vec![Span::styled(format!("{lab} "), bold())];
                    s.extend(inline::spans(rest, Style::default()));
                    s
                }
                None => inline::spans(&words, Style::default()),
            };
            out.extend(wrap_line(Line::from(spans), width));
        }
    }
    plain(out)
}

fn return_bullet(out: &mut Vec<Line<'static>>, item: &str, width: usize) {
    out.extend(bullet(item, width).into_iter().map(|(l, _)| l));
}

fn leading_spaces(s: &str) -> usize {
    s.len() - s.trim_start_matches(' ').len()
}

/// A listing: bar, line numbers, highlighted code. A long line wraps; its next rows start with
/// a dim `↪` at the line's own indentation.
fn code(lines: &[String], width: usize) -> Vec<(Line<'static>, Option<Action>)> {
    let digits = lines.len().max(1).to_string().len();
    let avail = width.saturating_sub(BAR.width() + digits + 1).max(1);
    let mut in_block = false;
    let mut out = Vec::new();
    for (i, raw) in lines.iter().enumerate() {
        let text = raw.replace('\t', "    ");
        let spans: Vec<Span<'static>> = highlight::line(&text, &mut in_block).into_iter().map(|(t, r)| Span::styled(text[r].to_string(), tok_style(t))).collect();
        let indent = leading_spaces(&text).min(avail / 2);
        let rest = avail.saturating_sub(indent + 2).max(1);
        for (k, row) in wrap_hanging(Line::from(spans), avail, rest).into_iter().enumerate() {
            let mut line = vec![Span::styled(BAR, dim())];
            if k == 0 {
                line.push(Span::styled(format!("{:>digits$} ", i + 1), dim()));
            } else {
                line.push(Span::raw(" ".repeat(digits + 1)));
                line.push(Span::raw(" ".repeat(indent)));
                line.push(Span::styled("↪ ", dim()));
            }
            line.extend(row.spans);
            out.push((Line::from(line), None));
        }
    }
    out
}

/// A terminal box: the prompt dim, the command bold, the comment dim, output plain. Every row of
/// a command copies the command alone.
fn term(lines: &[TermLine], width: usize) -> Vec<(Line<'static>, Option<Action>)> {
    let avail = width.saturating_sub(BAR.width()).max(1);
    let mut out = Vec::new();
    for l in lines {
        let (line, action) = match l {
            TermLine::Cmd { command, comment, .. } => {
                // The course's long `user@host:path$` prompt only makes the command wrap; a dim `$`
                // says "you type this" just as well.
                let mut spans = vec![Span::styled("$ ", dim()), Span::styled(command.clone(), bold())];
                if !comment.is_empty() {
                    spans.push(Span::styled(format!("  {comment}"), dim()));
                }
                (Line::from(spans), (!command.is_empty()).then(|| Action::Copy(command.clone())))
            }
            TermLine::Output(text) => (Line::from(Span::raw(text.replace('\t', "    "))), None),
        };
        for row in wrap_line(line, avail) {
            out.push((prefixed_styled(row), action.clone()));
        }
    }
    out
}

fn prefixed_styled(row: Line<'static>) -> Line<'static> {
    let mut spans = vec![Span::styled(BAR, dim())];
    spans.extend(row.spans);
    Line::from(spans)
}

/// A grid; when it is too wide, the widest columns wrap their cells at word boundaries. Only a
/// table whose words alone do not fit becomes one record per row. Cells are never cut.
/// (user report at 04.06d: records repeat every header per row and do not read as a table.)
fn table(header: &[String], rows: &[Vec<String>], width: usize) -> Vec<(Line<'static>, Option<Action>)> {
    // Cells wrap by column width, which a mark would falsify: a table shows its text unmarked.
    let header: Vec<String> = header.iter().map(|c| crate::markup::plain(c)).collect();
    let rows: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| crate::markup::plain(c)).collect()).collect();
    let (header, rows) = (header.as_slice(), rows.as_slice());
    let cols = rows.iter().map(Vec::len).chain([header.len()]).max().unwrap_or(0);
    if cols == 0 {
        return Vec::new();
    }
    let cell = |r: &[String], c: usize| r.get(c).cloned().unwrap_or_default();
    let all = || rows.iter().map(Vec::as_slice).chain([header]);
    let mut widths: Vec<usize> = (0..cols).map(|c| all().map(|r| cell(r, c).width()).max().unwrap_or(0)).collect();
    let words: Vec<usize> = (0..cols).map(|c| all().flat_map(|r| cell(r, c).split_whitespace().map(UnicodeWidthStr::width).collect::<Vec<_>>()).max().unwrap_or(0).max(1)).collect();
    let room = width.saturating_sub(3 * cols + 1);
    // Whole words first; on a narrow panel a long word may break inside its cell.
    let cut: Vec<usize> = words.iter().map(|&w| w.min(MIN_COL)).collect();
    if cut.iter().sum::<usize>() > room {
        return plain(records(header, rows, cols, width));
    }
    // Narrow the widest column that can still give, one column at a time: first down to its
    // longest word, then (still too wide) into its words.
    for floor in [&words, &cut] {
        while widths.iter().sum::<usize>() > room {
            let Some(c) = (0..cols).filter(|&c| widths[c] > floor[c]).max_by_key(|&c| widths[c]) else { break };
            widths[c] -= 1;
        }
    }
    plain(grid(header, rows, &widths))
}

/// The narrowest a column gets when its longest word does not fit.
const MIN_COL: usize = 8;

/// The rows of one table row: each cell wrapped to its column, the shorter ones padded.
fn cell_lines(cells: &[String], widths: &[usize]) -> Vec<Vec<String>> {
    let wrapped: Vec<Vec<String>> = widths
        .iter()
        .enumerate()
        .map(|(c, &w)| {
            let text = cells.get(c).map(String::as_str).unwrap_or("");
            wrap_line(Line::from(text.to_string()), w).iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>().trim_end().to_string()).collect()
        })
        .collect();
    let n = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
    (0..n).map(|k| wrapped.iter().map(|w| w.get(k).cloned().unwrap_or_default()).collect()).collect()
}

fn grid(header: &[String], rows: &[Vec<String>], widths: &[usize]) -> Vec<Line<'static>> {
    let edge = |l: &str, m: &str, r: &str| {
        let parts: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
        Line::from(Span::styled(format!("{l}{}{r}", parts.join(m)), dim()))
    };
    let row = |cells: &[String], style: Style| -> Vec<Line<'static>> {
        cell_lines(cells, widths)
            .into_iter()
            .map(|texts| {
                let mut spans = vec![Span::styled("│", dim())];
                for (text, w) in texts.iter().zip(widths) {
                    let pad = w.saturating_sub(text.width());
                    spans.push(Span::styled(" ", style));
                    spans.extend(inline::guessed(text, style));
                    spans.push(Span::styled(" ".repeat(pad + 1), style));
                    spans.push(Span::styled("│", dim()));
                }
                Line::from(spans)
            })
            .collect()
    };
    let body: Vec<Vec<Line<'static>>> = rows.iter().map(|r| row(r, Style::default())).collect();
    // Wrapped rows are told apart by their first cell; when that is empty or wraps too, a rule
    // goes between the rows.
    let first = |r: &Vec<String>| cell_lines(r, widths).iter().skip(1).any(|l| !l[0].is_empty()) || r.first().is_none_or(|c| c.trim().is_empty());
    let rules = body.iter().any(|b| b.len() > 1) && rows.iter().any(first);
    let mut out = vec![edge("┌", "┬", "┐")];
    out.extend(row(header, bold()));
    for (n, b) in body.into_iter().enumerate() {
        if n == 0 || rules {
            out.push(edge("├", "┼", "┤"));
        }
        out.extend(b);
    }
    out.push(edge("└", "┴", "┘"));
    out
}

fn records(header: &[String], rows: &[Vec<String>], cols: usize, width: usize) -> Vec<Line<'static>> {
    if rows.is_empty() {
        return wrap_line(Line::from(Span::styled(header.join(" · "), dim())), width);
    }
    let mut out = Vec::new();
    for (n, r) in rows.iter().enumerate() {
        if n > 0 {
            out.push(Line::default());
        }
        for c in 0..cols {
            let key = header.get(c).map(String::as_str).unwrap_or("");
            let value = r.get(c).map(String::as_str).unwrap_or("");
            let lead = if key.is_empty() { String::new() } else { format!("{key}: ") };
            let hang = lead.width().min(width / 2);
            let mut spans = vec![Span::styled(lead, dim())];
            spans.extend(inline::guessed(value, Style::default()));
            let line = Line::from(spans);
            out.extend(wrap_hanging(line, width, width.saturating_sub(hang).max(1)).into_iter().enumerate().map(|(k, l)| if k == 0 { l } else { prefixed_spaces(hang, l) }));
        }
    }
    out
}

fn prefixed_spaces(n: usize, row: Line<'static>) -> Line<'static> {
    let mut spans = vec![Span::raw(" ".repeat(n))];
    spans.extend(row.spans);
    Line::from(spans)
}

#[cfg(test)]
#[path = "blocks_tests.rs"]
mod tests;

/// What a command row says right after it was clicked: `✓ kopiert` in green, or that it failed.
pub fn copy_badge(app: &crate::app::App, action: &Action) -> Option<Span<'static>> {
    let Action::Copy(cmd) = action else { return None };
    let ok = app.copy_flash(cmd)?;
    Some(if ok {
        Span::styled(COPIED, bold().fg(ratatui::style::Color::Black).bg(ratatui::style::Color::Green))
    } else {
        Span::styled(" ✗ ging nicht ", bold().fg(ratatui::style::Color::White).bg(ratatui::style::Color::Red))
    })
}

/// The badge a copied row carries for the toast's two seconds.
pub const COPIED: &str = " ✓ kopiert ";

/// `line` cut to leave room for `badge`, which sits at the right end of a row `width` wide.
pub fn with_badge(line: Line<'static>, badge: Span<'static>, width: usize) -> Line<'static> {
    let room = width.saturating_sub(badge.content.width() + 1);
    let mut spans = super::wrap::clip_spans(line.spans, room);
    let used: usize = spans.iter().map(|s| s.content.width()).sum();
    spans.push(Span::raw(" ".repeat(width.saturating_sub(used + badge.content.width()))));
    spans.push(badge);
    Line::from(spans)
}
