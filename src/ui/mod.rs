//! Drawing. Named terminal colours only, so light and dark terminal themes both work.

mod code;
mod help;
mod inline;
mod list;
mod measure;
mod panel;
mod result;
pub mod start;
mod task;
mod wrap;

use crate::app::{App, Hover, Key, Phase};
use crate::editor;
use crate::figures::Gallery;
use crate::schedule::{self, Grade};
use crate::write_task;
use chrono::NaiveDate;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

/// Clickable areas of the last frame.
#[derive(Debug, Clone, Default)]
pub struct Hits {
    /// A click there acts like the key.
    pub buttons: Vec<(Rect, Key)>,
    pub code: Rect,
    pub panel: Rect,
    /// The example list's box while it is open (the wheel scrolls it, nothing else gets it).
    pub list: Rect,
    /// The rows of the open list (row index in the overlay): hover moves the cursor, a click opens.
    pub rows: Vec<(Rect, usize)>,
    /// The F1 box while it is open: a click outside it closes it.
    pub help: Rect,
    /// The two columns where code and task meet (empty when they are stacked).
    pub divider: Rect,
    /// The automatic code width for this example, the detent the divider snaps to.
    pub auto_code: u16,
}

fn inside(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

impl Hits {
    /// What the pointer at (x, y) is on. While the F1 box or the list is open only those count:
    /// outside the box is `Outside` (a click closes it), inside it nothing but the rows.
    pub fn spot(&self, x: u16, y: u16) -> Option<Hover> {
        if self.help.width > 0 {
            return (!inside(self.help, x, y)).then_some(Hover::Outside);
        }
        if self.list.width > 0 {
            if let Some((_, row)) = self.rows.iter().find(|(r, _)| inside(*r, x, y)) {
                return Some(Hover::Row(*row));
            }
            return (!inside(self.list, x, y)).then_some(Hover::Outside);
        }
        if let Some(h) = self.buttons.iter().find(|(r, _)| inside(*r, x, y)) {
            return Some(Hover::Key(h.1));
        }
        inside(self.divider, x, y).then_some(Hover::Divider)
    }

    /// The key a wheel turn at this point stands for: the pane under the pointer scrolls.
    pub fn wheel(&self, x: u16, y: u16, up: bool) -> Option<Key> {
        if self.list.width > 0 {
            return inside(self.list, x, y).then_some(if up { Key::Up } else { Key::Down });
        }
        if inside(self.code, x, y) {
            Some(if up { Key::CodeUp } else { Key::CodeDown })
        } else if inside(self.panel, x, y) {
            Some(if up { Key::Up } else { Key::Down })
        } else {
            None
        }
    }
}

pub(crate) fn dim() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

pub(crate) fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

pub(crate) const ACCENT: Color = Color::Cyan;

/// Below this width the panel goes under the code.
const WIDE: u16 = 100;

/// Whether the "wartet" dot is bright in this 600 ms phase.
pub fn blink_on(millis: u128) -> bool {
    (millis / 600).is_multiple_of(2)
}

/// No animation and no colour: the dot stays still. `NO_COLOR` and `TERM=dumb` have no colour;
/// `PP_REDUCED_MOTION` asks for less motion.
pub fn still(no_color: bool, term: Option<&str>, reduced: bool) -> bool {
    no_color || reduced || term == Some("dumb")
}

#[cfg(test)]
mod tests_pulse {
    use super::*;

    #[test]
    fn the_dot_alternates_every_600_ms() {
        assert!(blink_on(0) && blink_on(599));
        assert!(!blink_on(600) && !blink_on(1199));
        assert!(blink_on(1200));
    }

    #[test]
    fn no_colour_or_reduced_motion_keeps_the_dot_still() {
        assert!(still(true, None, false));
        assert!(still(false, Some("dumb"), false));
        assert!(still(false, None, true));
        assert!(!still(false, Some("xterm-256color"), false));
    }
}

/// Without inline figures (tests, and terminals that cannot draw images).
pub fn draw(f: &mut Frame, app: &App) -> Hits {
    draw_with(f, app, &mut Gallery::off())
}

/// A clickable piece of a header row: its first column, its width, its key.
type Region = (u16, u16, Key);

pub fn draw_with(f: &mut Frame, app: &App, gallery: &mut Gallery) -> Hits {
    let area = f.area();
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(4), Constraint::Length(1)])
        .split(area);
    f.render_widget(Paragraph::new(progress_line(app, rows[0].width)), rows[0]);
    let mut hits = Hits::default();
    let (head, regions) = if app.phase == Phase::Done { done_line(app) } else { title_line(app) };
    f.render_widget(Paragraph::new(head), rows[1]);
    hits.buttons.extend(regions.into_iter().map(|(x, w, k)| (Rect { x: rows[1].x + x, width: w, height: 1, ..rows[1] }, k)));
    if app.phase == Phase::Done {
        panel::done(f, app, rows[2]);
    } else {
        let (main, auto) = columns(app, rows[2]);
        code::draw(f, app, main[0]);
        panel::draw(f, app, gallery, main[1]);
        hits.code = main[0];
        hits.panel = main[1];
        if main[0].y == main[1].y {
            hits.divider = Rect { x: main[0].right().saturating_sub(1), width: 2, ..main[0] };
            hits.auto_code = auto;
            if app.dragging || app.hover == Some(Hover::Divider) {
                let buf = f.buffer_mut();
                for y in main[0].top()..main[0].bottom() {
                    for x in [main[0].right() - 1, main[1].x] {
                        buf[(x, y)].set_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
                    }
                }
            }
        }
    }
    footer(f, app, rows[3], &mut hits);
    if let Some(ov) = &app.list {
        let hover = match app.hover {
            Some(Hover::Row(r)) => Some(r),
            _ => None,
        };
        hits.list = list::draw(f, ov, area, hover, &mut hits.rows);
        hits.code = Rect::default();
        hits.panel = Rect::default();
    }
    if app.help {
        hits.help = help::draw(f, area);
    }
    hits
}

/// Code and task panel: side by side when the terminal is wide (the code takes what it needs,
/// or the width he dragged the divider to, the task the rest), one above the other otherwise.
/// Also returns the automatic code width.
fn columns(app: &App, area: Rect) -> (std::rc::Rc<[Rect]>, u16) {
    if area.width < WIDE {
        return (Layout::default().direction(Direction::Vertical).constraints([Constraint::Percentage(50), Constraint::Percentage(50)]).split(area), 0);
    }
    let longest = app.code.lines().map(|l| l.replace('\t', "    ").chars().count()).max().unwrap_or(0);
    let number_width = app.code.lines().count().max(1).to_string().len();
    let (auto, _) = measure::split(area.width, longest, number_width);
    let code = app.state.code_width.map_or(auto, |w| measure::dragged(area.width, w));
    let cols = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Length(code), Constraint::Min(0)]).split(area);
    (cols, auto)
}

/// A header row from its pieces; the clickable ones report their columns and are underlined
/// while the pointer is on them.
fn header(app: &App, pieces: Vec<(Span<'static>, Option<Key>)>) -> (Line<'static>, Vec<Region>) {
    let mut x = 0u16;
    let mut regions = Vec::new();
    let mut spans = Vec::new();
    for (mut span, key) in pieces {
        let w = span.width() as u16;
        if let Some(k) = key {
            regions.push((x, w, k));
            if app.hover == Some(Hover::Key(k)) {
                span.style = span.style.add_modifier(Modifier::UNDERLINED);
            }
        }
        x += w;
        spans.push(span);
    }
    (Line::from(spans), regions)
}

/// `Kap. 4 ━━━━━━──── 12/31   Kap. 5 ━━────── 5/29`, the current chapter in bold.
fn progress_line(app: &App, width: u16) -> Line<'static> {
    let chapters = schedule::progress(&app.examples, &app.state.cards);
    let current = (app.phase != Phase::Done).then(|| app.current().map(|e| e.chapter)).flatten();
    let per = (width as usize).saturating_sub(1) / chapters.len().max(1);
    let bar_len = per.saturating_sub(18).clamp(4, 20);
    let mut spans = vec![Span::raw(" ")];
    for (ch, seen, total) in chapters {
        let on = Some(ch) == current;
        let full = (seen * bar_len).div_ceil(total.max(1)).min(bar_len);
        let label = if on { bold() } else { dim() };
        spans.push(Span::styled(format!("Kap. {ch} "), label));
        spans.push(Span::styled("━".repeat(full), Style::default().fg(ACCENT)));
        spans.push(Span::styled("─".repeat(bar_len - full), dim()));
        spans.push(Span::styled(format!(" {seen}/{total}   "), label));
    }
    Line::from(spans)
}

fn title_line(app: &App) -> (Line<'static>, Vec<Region>) {
    let Some(e) = app.current() else { return (Line::default(), vec![]) };
    let mut p: Vec<(Span<'static>, Option<Key>)> = vec![
        (Span::styled(format!(" {}", e.label), bold().fg(ACCENT)), None),
        (Span::styled(format!("  {}", e.topic), bold()), None),
    ];
    if let Some(s) = status(app) {
        p.push((Span::styled(format!("   {s}"), dim()), None));
    }
    if !app.pending_new.is_empty() {
        p.push((Span::styled(format!("   +{} neu", app.pending_new.len()), dim()), None));
    }
    if let Some(n) = &app.notice {
        p.push((Span::styled(format!("   {n}"), Style::default().fg(Color::Green)), None));
    }
    p.extend(repo_spans(app));
    if let (Some(path), Some(_)) = (app.current_path(), app.file_name()) {
        let line = if app.is_write() { write_task::edit_line(&app.code) } else { 1 };
        let cwd = std::env::current_dir().ok();
        p.push((Span::raw("   "), None));
        p.push((Span::styled(editor::location(&path, cwd.as_deref(), line), dim()), Some(Key::Open)));
    }
    header(app, p)
}

/// Quiet while nothing is wrong: "neue Beispiele" until Strg+G pulls them (a click pulls too);
/// a refused pull in yellow.
fn repo_spans(app: &App) -> Vec<(Span<'static>, Option<Key>)> {
    if let Some(m) = &app.repo.message {
        vec![(Span::styled(format!("   {m}"), Style::default().fg(Color::Yellow)), None)]
    } else if let Some(done) = &app.repo.done {
        vec![(Span::styled(format!("   {done}"), Style::default().fg(Color::Green)), None)]
    } else if app.repo.news > 0 {
        vec![(Span::styled(format!("   Kursrepo: neue Beispiele · {} holt", crate::keys::PULL_KEY), dim()), Some(Key::Pull))]
    } else {
        vec![]
    }
}

/// The second header line when no example is on screen.
fn done_line(app: &App) -> (Line<'static>, Vec<Region>) {
    let mut p = vec![(Span::styled(" pp", bold()), None)];
    p.extend(repo_spans(app));
    header(app, p)
}

/// "neu", "Wiederholung", "kommt in 3 Tagen wieder", "gewusst".
fn status(app: &App) -> Option<String> {
    let e = app.current()?;
    let card = app.state.cards.get(&e.name);
    Some(match card {
        None => "neu".into(),
        Some(c) if c.seen.is_none() => "neu".into(),
        Some(c) if c.is_due(app.today) => "Wiederholung".into(),
        Some(c) => match c.due {
            Some(d) => format!("kommt {} wieder", relative(app.today, d)),
            None => "gewusst".into(),
        },
    })
}

/// "heute", "morgen", "in 3 Tagen".
pub fn relative(today: NaiveDate, day: NaiveDate) -> String {
    match (day - today).num_days() {
        ..=0 => "heute".into(),
        1 => "morgen".into(),
        n => format!("in {n} Tagen"),
    }
}

fn footer(f: &mut Frame, app: &App, area: Rect, hits: &mut Hits) {
    let key = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD);
    let mut x = area.x + 1;
    let mut put = |f: &mut Frame, spans: Vec<Span<'static>>, k: Option<Key>, hits: &mut Hits| {
        // A button under the pointer is drawn reversed, so it reads as something to press.
        let hovered = k.is_some_and(|k| app.hover == Some(Hover::Key(k)));
        let spans: Vec<Span<'static>> = if hovered {
            spans.into_iter().map(|s| Span::styled(s.content, s.style.add_modifier(Modifier::REVERSED))).collect()
        } else {
            spans
        };
        let line = Line::from(spans);
        let w = line.width() as u16;
        let r = Rect { x, y: area.y, width: w.min(area.right().saturating_sub(x)), height: 1 };
        f.render_widget(Paragraph::new(line), r);
        if let Some(k) = k {
            hits.buttons.push((r, k));
        }
        x += w + 3;
    };
    let enter = |text: String| vec![Span::styled("Enter", key), Span::raw(format!(": {text}"))];
    let open = || vec![Span::styled("F4", key), Span::raw(": im Editor öffnen")];
    match app.phase {
        Phase::Predict if app.enter_edits() => put(f, enter("im Editor öffnen".into()), Some(Key::Enter), hits),
        Phase::Predict => put(f, enter("ausführen".into()), Some(Key::Enter), hits),
        Phase::Running => put(f, vec![Span::styled("läuft …", dim())], None, hits),
        Phase::Result => {
            // The same three things in the same places, whatever the result says.
            put(f, vec![Span::styled("← nochmal", key)], Some(Key::Left), hits);
            put(f, vec![Span::styled("gewusst →", key)], Some(Key::Right), hits);
            let next = app.next_unrun().and_then(|i| app.current().map(|e| e.files[i].clone()));
            let last = next.is_none();
            let what = match next {
                Some(file) => format!("weiter mit {file}"),
                None => match app.suggested() {
                    Grade::Nochmal => "nochmal".into(),
                    Grade::Gewusst => "gewusst".into(),
                },
            };
            // The suggested "gewusst" is green, like the stimmt verdict.
            let mut spans = enter(what);
            if last && app.suggested() == Grade::Gewusst {
                spans[1] = Span::styled(spans[1].content.to_string(), Style::default().fg(Color::Green));
            }
            put(f, spans, Some(Key::Enter), hits);
        }
        Phase::Done => put(f, vec![Span::styled("Esc", key), Span::raw("  beenden")], Some(Key::Quit), hits),
    }
    if matches!(app.phase, Phase::Predict | Phase::Result) {
        if !app.is_write() {
            put(f, open(), Some(Key::Open), hits);
        }
        if app.restart_offered() {
            put(f, vec![Span::styled("Strg+R", key), Span::raw(" von vorn")], Some(Key::Restart), hits);
        }
    }
    // After "von vorn": the way back, for this visit.
    if app.restored.is_some() {
        put(f, vec![Span::styled("zurückgesetzt · ", dim()), Span::styled("Strg+Z", key), Span::styled(" holt zurück", dim())], Some(Key::Undo), hits);
    }
    // The list key is shown when the footer has room for it beside the F1 hint.
    if area.width >= 90 && app.list.is_none() {
        put(f, vec![Span::styled("Strg+L", key), Span::raw(" Liste")], Some(Key::List), hits);
    }
    if let Some(h) = &app.hint {
        put(f, vec![Span::styled(h.clone(), dim())], None, hits);
    }
    let hint = Line::from(Span::styled(format!("{} Hilfe ", crate::keys::HELP_KEY), dim())).right_aligned();
    let hint_area = Rect { x: area.right().saturating_sub(10), width: 10.min(area.width), ..area };
    // The right-hand "F1 Hilfe" wins over a hint that would run into it.
    f.render_widget(Clear, hint_area);
    let hint_style = if app.hover == Some(Hover::Key(Key::Help)) { Style::default().add_modifier(Modifier::REVERSED) } else { Style::default() };
    f.render_widget(Paragraph::new(hint).style(hint_style), hint_area);
    // The hint covers the right end of the footer: earlier buttons must not claim those cells.
    hits.buttons.retain_mut(|(r, _)| {
        if r.right() > hint_area.x {
            r.width = hint_area.x.saturating_sub(r.x);
        }
        r.width > 0
    });
    hits.buttons.push((hint_area, Key::Help));
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_list;
#[cfg(test)]
mod tests_mouse;
