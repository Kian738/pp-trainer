//! Drawing. Named terminal colours only, so light and dark terminal themes both work.

pub mod blocks;
mod code;
mod inline;
mod kinds;
mod list;
mod measure;
mod menu;
mod output;
mod panel;
mod reader;
mod sections;
mod solution;
pub mod tokens;
pub(crate) mod verdict;
pub(crate) mod result;
pub mod start;
pub mod task;
mod wrap;

use crate::app::{App, Hover, Key, Phase};
use crate::editor;
use crate::figures::Gallery;
use crate::schedule;
use crate::write_task;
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
    /// The code pane (above the output pane in the result phase).
    pub code: Rect,
    /// The output pane under the code, in the result phase (empty otherwise).
    pub output: Rect,
    pub panel: Rect,
    /// The example list's box while it is open (the wheel scrolls it, nothing else gets it).
    pub list: Rect,
    /// The rows of the open list (row index in the overlay): hover moves the cursor, a click opens.
    pub rows: Vec<(Rect, usize)>,
    /// The Esc menu's box while it is open: a click outside it closes it.
    pub menu: Rect,
    /// The action rows of the open menu; a click does the row's action.
    pub menu_rows: Vec<(Rect, Key)>,
    /// The clickable rows of the task text (see `Metrics::actions`): rectangle and index.
    pub actions: Vec<(Rect, usize)>,
    /// The clickable words of the task text (see `Metrics::tokens`): rectangle and index.
    pub tokens: Vec<(Rect, usize)>,
    /// The numbers of the code that can be dragged (see `Metrics::numbers`): rectangle and index.
    pub numbers: Vec<(Rect, usize)>,
    /// The two columns where code and task meet (empty when they are stacked).
    pub divider: Rect,
    /// The automatic code width for this example, the detent the divider snaps to.
    pub auto_code: u16,
    /// The output pane's top border row, which is dragged to resize it (empty without the pane).
    pub output_divider: Rect,
    /// The automatic height of the output pane, the detent its border snaps to.
    pub auto_output: u16,
    /// The reader's scrollbar column (empty outside the reader).
    pub scroll: Rect,
    /// The reader is on screen: the wheel scrolls it wherever the pointer is.
    pub reading: bool,
    /// What scrolled and where the cursor is, for the painter.
    pub drawn: crate::scroll_region::Drawn,
}

fn inside(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

impl Hits {
    /// What the pointer at (x, y) is on. While the menu or the list is open only those count:
    /// outside the box is `Outside` (a click closes it), inside it nothing but the rows.
    pub fn spot(&self, x: u16, y: u16) -> Option<Hover> {
        if self.menu.width > 0 {
            if let Some((_, k)) = self.menu_rows.iter().find(|(r, _)| inside(*r, x, y)) {
                return Some(Hover::Key(*k));
            }
            return (!inside(self.menu, x, y)).then_some(Hover::Outside);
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
        if let Some((_, i)) = self.actions.iter().find(|(r, _)| inside(*r, x, y)) {
            return Some(Hover::Action(*i));
        }
        if let Some((_, i)) = self.tokens.iter().find(|(r, _)| inside(*r, x, y)) {
            return Some(Hover::Token(*i));
        }
        if let Some((_, i)) = self.numbers.iter().find(|(r, _)| inside(*r, x, y)) {
            return Some(Hover::Number(*i));
        }
        if inside(self.scroll, x, y) {
            return Some(Hover::Scrollbar);
        }
        if inside(self.divider, x, y) {
            return Some(Hover::Divider);
        }
        inside(self.output_divider, x, y).then_some(Hover::OutputDivider)
    }

    /// The key a wheel turn at this point stands for: the pane under the pointer scrolls.
    pub fn wheel(&self, x: u16, y: u16, up: bool) -> Option<Key> {
        if self.reading {
            let key = if up { Key::ScrollUp } else { Key::ScrollDown };
            return (self.list.width == 0 || inside(self.list, x, y)).then_some(key);
        }
        if self.list.width > 0 {
            return inside(self.list, x, y).then_some(if up { Key::Up } else { Key::Down });
        }
        if inside(self.code, x, y) {
            Some(if up { Key::CodeUp } else { Key::CodeDown })
        } else if inside(self.output, x, y) {
            Some(if up { Key::Up } else { Key::Down })
        } else if inside(self.panel, x, y) {
            // With the output pane on screen the arrow keys belong to it: the task has its own keys.
            let task = self.output.width > 0;
            Some(match (up, task) {
                (true, false) => Key::Up,
                (false, false) => Key::Down,
                (true, true) => Key::TaskUp,
                (false, true) => Key::TaskDown,
            })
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

/// Rows the code pane keeps when the panel is stacked under it (borders and three lines).
const MIN_CODE_ROWS: u16 = 5;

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

/// Smallest window the screens are designed for; below it only [`TOO_SMALL`] is drawn.
pub const MIN_W: u16 = 56;
pub const MIN_H: u16 = 16;
pub const TOO_SMALL: [&str; 2] = ["Fenster zu klein – größer ziehen", "(mind. 56×16)"];

/// The message of a window that cannot hold the screens, centred; nothing else is drawn.
fn too_small(f: &mut Frame, area: Rect) -> Hits {
    let lines: Vec<Line> = TOO_SMALL.iter().map(|l| Line::from(Span::styled(*l, dim())).centered()).collect();
    let h = (lines.len() as u16).min(area.height);
    let r = Rect { y: area.y + (area.height - h) / 2, height: h, ..area };
    f.render_widget(Paragraph::new(lines), r);
    Hits::default()
}

pub fn draw_with(f: &mut Frame, app: &App, gallery: &mut Gallery) -> Hits {
    let area = f.area();
    let small = area.width < MIN_W || area.height < MIN_H;
    app.metrics.borrow_mut().too_small = small;
    if small {
        return too_small(f, area);
    }
    if app.reader.is_some() {
        return reader::draw(f, app, gallery);
    }
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(4), Constraint::Length(1)])
        .split(area);
    f.render_widget(Paragraph::new(progress_line(app, rows[0].width)), rows[0]);
    let mut hits = Hits::default();
    {
        let mut m = app.metrics.borrow_mut();
        m.actions.clear();
        m.action_rects.clear();
        m.numbers.clear();
        m.tokens.clear();
    }
    let (head, regions) = if app.phase == Phase::Done { done_line(app) } else { title_line(app) };
    f.render_widget(Paragraph::new(head), rows[1]);
    hits.buttons.extend(regions.into_iter().map(|(x, w, k)| (Rect { x: rows[1].x + x, width: w, height: 1, ..rows[1] }, k)));
    if app.phase == Phase::Done {
        panel::done(f, app, rows[2]);
    } else {
        let (main, auto) = columns(app, rows[2]);
        let split = output::split(app, main[0]);
        if let Some(code) = split.code {
            code::draw(f, app, code);
        }
        if let Some(out) = split.output {
            output::draw(f, app, out);
            hits.output = out;
            hits.output_divider = Rect { height: 1, ..out };
            hits.auto_output = split.auto;
        }
        hits.drawn = panel::draw(f, app, gallery, main[1]);
        hits.code = split.code.unwrap_or_default();
        hits.panel = main[1];
        hits.actions = app.metrics.borrow().action_rects.iter().copied().enumerate().map(|(i, r)| (r, i)).collect();
        hits.tokens = app.metrics.borrow().tokens.iter().enumerate().map(|(i, (r, _))| (*r, i)).collect();
        hits.numbers = app.metrics.borrow().numbers.iter().enumerate().map(|(i, n)| (n.rect, i)).collect();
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
        hits.numbers.clear();
        hits.tokens.clear();
        hits.output = Rect::default();
        hits.output_divider = Rect::default();
        hits.panel = Rect::default();
    }
    if app.menu {
        menu::draw(f, app, area, &mut hits);
    }
    hits
}

/// Code and task panel: side by side when the terminal is wide (the code takes what it needs,
/// or the width he dragged the divider to, the task the rest), one above the other otherwise.
/// Also returns the automatic code width.
fn columns(app: &App, area: Rect) -> (std::rc::Rc<[Rect]>, u16) {
    if area.width < WIDE {
        // Half and half, but the panel always gets the rows its input block needs (see
        // `panel::MIN_PANEL`) and the code keeps a few lines.
        let panel = (area.height - area.height / 2).max(panel::MIN_PANEL).min(area.height.saturating_sub(MIN_CODE_ROWS));
        let code = area.height - panel;
        return (Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(code), Constraint::Length(panel)]).split(area), 0);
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

/// Quiet while nothing is wrong: "neue Beispiele" until a click (or the menu) pulls them;
/// a refused pull in yellow.
fn repo_spans(app: &App) -> Vec<(Span<'static>, Option<Key>)> {
    let mut v = import_spans(app);
    v.extend(course_spans(app));
    v
}

/// The script import (menu `i`): running, then its answer for the visit it arrived in.
fn import_spans(app: &App) -> Vec<(Span<'static>, Option<Key>)> {
    let span = match (&app.import.answer, app.import.running) {
        (_, true) => Span::styled("   Skript wird importiert (etwa 2 min)", dim()),
        (Some(Ok(m)), _) => Span::styled(format!("   {m}"), Style::default().fg(Color::Green)),
        (Some(Err(m)), _) => Span::styled(format!("   {m}"), Style::default().fg(Color::Yellow)),
        (None, false) => return vec![],
    };
    vec![(span, None)]
}

fn course_spans(app: &App) -> Vec<(Span<'static>, Option<Key>)> {
    if let Some(m) = &app.repo.message {
        vec![(Span::styled(format!("   {m}"), Style::default().fg(Color::Yellow)), None)]
    } else if let Some(done) = &app.repo.done {
        vec![(Span::styled(format!("   {done}"), Style::default().fg(Color::Green)), None)]
    } else if app.repo.news > 0 {
        vec![(Span::styled("   Kursrepo: neue Beispiele · klicken zum Holen", dim()), Some(Key::Pull))]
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

/// "neu", "offen" or "erledigt".
fn status(app: &App) -> Option<String> {
    let e = app.current()?;
    Some(schedule::state_word(app.state.cards.get(&e.name)).into())
}

/// What an overlay at `r` clears: everything below the header rows (at most 2, never into `r`),
/// so the overlay sits on an empty backdrop and no sliver of the screen below shows beside it.
pub fn margin(r: Rect, area: Rect) -> Rect {
    let y = (area.y + 2).min(r.y.saturating_sub(1)).max(area.y);
    Rect { x: area.x, y, width: area.width, height: area.bottom().saturating_sub(y) }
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
        // A passing hint (no key) is shown whole or not at all: never cut by "Esc Menü".
        if k.is_none() && x + w > area.right().saturating_sub(14) {
            return;
        }
        let r = Rect { x, y: area.y, width: w.min(area.right().saturating_sub(x)), height: 1 };
        f.render_widget(Paragraph::new(line), r);
        if let Some(k) = k {
            hits.buttons.push((r, k));
        }
        x += w + 3;
    };
    // One format for every button: the key in the accent colour, then what it does.
    let enter = |text: String| vec![Span::styled("Enter", key), Span::raw(format!(" {text}"))];
    // While the list or the menu is open, the footer would describe the screen underneath:
    // only the way out is shown.
    let overlay = app.list.is_some() || app.menu;
    match app.phase {
        _ if overlay => {}
        _ if app.toast().is_some() => {
            let t = app.toast().unwrap_or_default().to_string();
            let color = if t.starts_with('✗') { Color::Red } else { Color::Green };
            put(f, vec![Span::styled(t, Style::default().fg(color))], None, hits);
        }
        Phase::Predict if app.enter_edits() => {
            put(f, enter("im Editor öffnen".into()), Some(Key::Enter), hits);
            put(f, vec![Span::styled("→", key), Span::raw(" überspringen")], Some(Key::Right), hits);
        }
        Phase::Predict => {
            let word = if app.enter_breaks_line() { "nächste Zeile" } else { "ausführen" };
            put(f, enter(word.into()), Some(Key::Enter), hits);
            // With text in the field the arrows move the cursor.
            if app.input.text.is_empty() {
                put(f, vec![Span::styled("→", key), Span::raw(" überspringen")], Some(Key::Right), hits);
            }
        }
        Phase::Running => put(f, vec![Span::styled("läuft …", dim())], None, hits),
        Phase::Result if app.self_grades() => {
            // A written answer: he compares it with the Lösung himself; both keys move on.
            put(f, vec![Span::styled("Enter", key), Span::raw(" hatte ich")], Some(Key::Enter), hits);
            put(f, vec![Span::styled("→", key), Span::raw(" nicht ganz")], Some(Key::Right), hits);
        }
        Phase::Result => {
            // One button per action; the same in the same places, whatever the result says.
            let label = match app.next_unrun().and_then(|i| app.current().map(|e| e.files[i].clone())) {
                Some(file) => format!(" weiter mit {file}"),
                None => " weiter".into(),
            };
            // Green when the result matched, like the stimmt verdict.
            let word = if app.matched() { Style::default().fg(Color::Green) } else { Style::default() };
            // A build that did not compile: Enter goes to the error, → moves on.
            if let Some(line) = app.first_error_line() {
                put(f, vec![Span::styled("Enter", key), Span::raw(format!(" Zeile {line} öffnen"))], Some(Key::Enter), hits);
                put(f, vec![Span::styled("→", key), Span::raw(" weiter")], Some(Key::Right), hits);
            } else {
                put(f, vec![Span::styled("Enter", key), Span::styled(label, word)], Some(Key::Enter), hits);
            }
        }
        Phase::Done => put(f, vec![Span::styled("Strg+C", key), Span::raw(" beenden")], Some(Key::Quit), hits),
    }
    if (app.restart_offered() || app.resets_prediction()) && !overlay {
        put(f, vec![Span::styled("Strg+R", key), Span::raw(" von vorn")], Some(Key::Restart), hits);
    }
    // After "von vorn": the way back, for this visit.
    if app.restored.is_some() && !overlay {
        put(f, vec![Span::styled("zurückgesetzt · ", dim()), Span::styled("Strg+Z", key), Span::styled(" holt zurück", dim())], Some(Key::Undo), hits);
    }
    // The list key is shown when the footer has room for it beside the menu hint.
    if area.width >= 90 && !overlay {
        put(f, vec![Span::styled("Strg+L", key), Span::raw(" Liste")], Some(Key::List), hits);
    }
    if let Some(h) = &app.hint {
        put(f, vec![Span::styled(h.clone(), dim())], None, hits);
    }
    // An overlay says how to close it inside its own box.
    if overlay {
        return;
    }
    let hint = Line::from(Span::styled("Esc Menü ", dim())).right_aligned();
    let hint_area = Rect { x: area.right().saturating_sub(14), width: 14.min(area.width), ..area };
    // The right-hand "Esc Menü" wins over a hint that would run into it.
    f.render_widget(Clear, hint_area);
    let hint_style = if app.hover == Some(Hover::Key(Key::Menu)) { Style::default().add_modifier(Modifier::REVERSED) } else { Style::default() };
    f.render_widget(Paragraph::new(hint).style(hint_style), hint_area);
    // The hint covers the right end of the footer: earlier buttons must not claim those cells.
    hits.buttons.retain_mut(|(r, _)| {
        if r.right() > hint_area.x {
            r.width = hint_area.x.saturating_sub(r.x);
        }
        r.width > 0
    });
    hits.buttons.push((hint_area, Key::Menu));
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_reader;
#[cfg(test)]
mod tests_diff;
#[cfg(test)]
mod tests_goto;
#[cfg(test)]
mod tests_tip;
#[cfg(test)]
mod tests_list;
#[cfg(test)]
mod tests_menu;
#[cfg(test)]
mod tests_mouse;
#[cfg(test)]
mod tests_task;
#[cfg(test)]
mod tests_small;
#[cfg(test)]
mod tests_output;
