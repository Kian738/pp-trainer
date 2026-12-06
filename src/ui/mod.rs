//! Drawing. Named terminal colours only, so light and dark terminal themes both work.

mod code;
mod list;
mod panel;
mod result;
pub mod start;
mod task;
mod wrap;

use crate::app::{App, Key, Phase};
use crate::editor;
use crate::figures::Gallery;
use crate::write_task;
use crate::schedule::{self, Grade};
use chrono::NaiveDate;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

/// Clickable areas of the last frame.
#[derive(Debug, Clone, Default)]
pub struct Hits {
    /// A click there acts like the key.
    pub buttons: Vec<(Rect, Key)>,
    pub code: Rect,
    pub panel: Rect,
    /// The example list's box while it is open (the wheel scrolls it, nothing else gets it).
    pub list: Rect,
}

fn inside(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

impl Hits {
    pub fn click(&self, x: u16, y: u16) -> Option<Key> {
        self.buttons.iter().find(|(r, _)| inside(*r, x, y)).map(|h| h.1)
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

/// Without inline figures (tests, and terminals that cannot draw images).
pub fn draw(f: &mut Frame, app: &App) -> Hits {
    draw_with(f, app, &mut Gallery::off())
}

pub fn draw_with(f: &mut Frame, app: &App, gallery: &mut Gallery) -> Hits {
    let area = f.area();
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(4), Constraint::Length(1)])
        .split(area);
    f.render_widget(Paragraph::new(progress_line(app, rows[0].width)), rows[0]);
    let mut hits = Hits::default();
    if app.phase == Phase::Done {
        f.render_widget(Paragraph::new(Line::from(spans_done(app))), rows[1]);
        panel::done(f, app, rows[2]);
    } else {
        f.render_widget(Paragraph::new(title_line(app)), rows[1]);
        let dir = if area.width >= WIDE { Direction::Horizontal } else { Direction::Vertical };
        let split = [Constraint::Percentage(50), Constraint::Percentage(50)];
        let main = Layout::default().direction(dir).constraints(split).split(rows[2]);
        code::draw(f, app, main[0]);
        panel::draw(f, app, gallery, main[1]);
        hits.code = main[0];
        hits.panel = main[1];
    }
    footer(f, app, rows[3], &mut hits);
    if let Some(ov) = &app.list {
        hits.list = list::draw(f, ov, area);
        hits.code = Rect::default();
        hits.panel = Rect::default();
    }
    if app.help {
        help(f, area);
    }
    hits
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

fn title_line(app: &App) -> Line<'static> {
    let Some(e) = app.current() else { return Line::default() };
    let mut spans = vec![
        Span::styled(format!(" {}", e.label), bold().fg(ACCENT)),
        Span::styled(format!("  {}", e.topic), bold()),
    ];
    if let Some(s) = status(app) {
        spans.push(Span::styled(format!("   {s}"), dim()));
    }
    if !app.pending_new.is_empty() {
        spans.push(Span::styled(format!("   +{} neu", app.pending_new.len()), dim()));
    }
    if let Some(n) = &app.notice {
        spans.push(Span::styled(format!("   {n}"), Style::default().fg(Color::Green)));
    }
    spans.extend(repo_spans(app));
    if let (Some(path), Some(_)) = (app.current_path(), app.file_name()) {
        let line = if app.is_write() { write_task::edit_line(&app.code) } else { 1 };
        let cwd = std::env::current_dir().ok();
        spans.push(Span::styled(format!("   {}", editor::location(&path, cwd.as_deref(), line)), dim()));
    }
    Line::from(spans)
}

/// Quiet while nothing is wrong: "neue Beispiele" until Strg+G pulls them; a refused pull in yellow.
fn repo_spans(app: &App) -> Vec<Span<'static>> {
    if let Some(m) = &app.repo.message {
        vec![Span::styled(format!("   {m}"), Style::default().fg(Color::Yellow))]
    } else if app.repo.news > 0 {
        vec![Span::styled("   Kursrepo: neue Beispiele · Strg+G holt".to_string(), dim())]
    } else {
        vec![]
    }
}

/// The second header line when no example is on screen.
fn spans_done(app: &App) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(" pp", bold())];
    spans.extend(repo_spans(app));
    spans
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
    // The list key is shown when the footer has room for it beside the F1 hint.
    if area.width >= 90 && app.list.is_none() {
        put(f, vec![Span::styled("Strg+L", key), Span::raw(" Liste")], Some(Key::List), hits);
    }
    if let Some(h) = &app.hint {
        put(f, vec![Span::styled(h.clone(), dim())], None, hits);
    }
    let hint = Line::from(Span::styled("F1 Hilfe ", dim())).right_aligned();
    let hint_area = Rect { x: area.right().saturating_sub(10), width: 10.min(area.width), ..area };
    // The right-hand "F1 Hilfe" wins over a hint that would run into it.
    f.render_widget(Clear, hint_area);
    f.render_widget(Paragraph::new(hint), hint_area);
    hits.buttons.push((hint_area, Key::Help));
}

const HELP: &[(&str, &str)] = &[
    ("Vorhersagen", "denken oder tippen, dann Enter"),
    ("Schreiben", "in VS Code schreiben, dann speichern"),
    ("Enter", "ausführen · im Editor öffnen · Vorschlag"),
    ("← / n", "nochmal (kommt nach 3, 10, 30 Tagen)"),
    ("→ / g", "gewusst"),
    ("Tab", "nächste Datei im Ordner"),
    ("Bild↑ Bild↓", "voriges / nächstes Beispiel"),
    ("↑ ↓  Mausrad", "rechte Spalte scrollen"),
    ("Umschalt+↑ ↓", "rechte Spalte seitenweise"),
    ("Alt+↑ ↓", "Code scrollen (Mausrad über dem Code)"),
    ("Strg+E", "Datei in VS Code öffnen"),
    ("F2", "nächste Abbildung · danach öffnen"),
    ("Umschalt+F2", "Abbildung in voller Größe öffnen"),
    ("Strg+← →", "Wort springen (auch Alt+B / F)"),
    ("Strg+Rücktaste", "Wort löschen"),
    ("Strg+U", "Vorhersage leeren"),
    ("Strg+L", "alle Beispiele · Enter öffnet"),
    ("Strg+G", "neue Beispiele aus dem Kursrepo holen"),
    ("Speichern", "in VS Code: läuft sofort neu"),
    ("Esc", "beenden (alles ist gespeichert)"),
];

fn help(f: &mut Frame, area: Rect) {
    let w = 62.min(area.width);
    let h = (HELP.len() as u16 + 2).min(area.height);
    let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(k, v)| {
            Line::from(vec![Span::styled(format!(" {k:<16}"), bold().fg(ACCENT)), Span::raw(v.to_string())])
        })
        .collect();
    f.render_widget(Clear, r);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(Span::styled(" Tasten ", bold()))
        .title_bottom(Line::from(Span::styled(" beliebige Taste schließt ", dim())).right_aligned());
    f.render_widget(Paragraph::new(lines).block(block), r);
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_list;
