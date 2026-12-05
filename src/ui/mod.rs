//! Drawing. Named terminal colours only, so light and dark terminal themes both work.

mod code;
mod panel;

use crate::app::{App, Key, Phase};
use crate::schedule::{self, Grade};
use chrono::NaiveDate;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

/// Clickable areas of the last frame: a click there acts like the key.
pub type Hits = Vec<(Rect, Key)>;

pub(crate) fn dim() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

pub(crate) fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

pub(crate) const ACCENT: Color = Color::Cyan;

/// Below this width the panel goes under the code.
const WIDE: u16 = 100;

pub fn draw(f: &mut Frame, app: &App) -> Hits {
    let area = f.area();
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(4), Constraint::Length(1)])
        .split(area);
    f.render_widget(Paragraph::new(progress_line(app, rows[0].width)), rows[0]);
    let mut hits = Hits::new();
    if app.phase == Phase::Done {
        f.render_widget(Paragraph::new(Line::from(Span::styled(" pp", bold()))), rows[1]);
        panel::done(f, app, rows[2]);
    } else {
        f.render_widget(Paragraph::new(title_line(app)), rows[1]);
        let dir = if area.width >= WIDE { Direction::Horizontal } else { Direction::Vertical };
        let split = [Constraint::Percentage(55), Constraint::Percentage(45)];
        let main = Layout::default().direction(dir).constraints(split).split(rows[2]);
        code::draw(f, app, main[0]);
        panel::draw(f, app, main[1]);
    }
    footer(f, app, rows[3], &mut hits);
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
    if let Some(n) = &app.notice {
        spans.push(Span::styled(format!("   {n}"), Style::default().fg(Color::Green)));
    }
    Line::from(spans)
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
            hits.push((r, k));
        }
        x += w + 4;
    };
    match app.phase {
        Phase::Predict => put(f, vec![Span::styled("Enter", key), Span::raw("  ausführen")], Some(Key::Enter), hits),
        Phase::Running => put(f, vec![Span::styled("läuft …", dim())], None, hits),
        Phase::Result => match app.next_unrun().and_then(|i| app.current().map(|e| e.files[i].clone())) {
            Some(next) => {
                put(f, vec![Span::styled("Enter", key), Span::raw(format!("  weiter mit {next}"))], Some(Key::Enter), hits);
                put(f, vec![Span::styled("← →", key), Span::raw("  bewerten")], None, hits);
            }
            None => {
                let pick = app.suggested();
                let button = |label: &'static str, g: Grade| {
                    if g == pick {
                        vec![Span::styled(format!(" {label} "), key.add_modifier(Modifier::REVERSED)), Span::styled(" Enter", dim())]
                    } else {
                        vec![Span::styled(format!(" {label} "), key)]
                    }
                };
                put(f, button("← nochmal", Grade::Nochmal), Some(Key::Left), hits);
                put(f, button("gewusst →", Grade::Gewusst), Some(Key::Right), hits);
            }
        },
        Phase::Done => put(f, vec![Span::styled("Esc", key), Span::raw("  beenden")], Some(Key::Quit), hits),
    }
    let hint = Line::from(Span::styled("F1 Hilfe ", dim())).right_aligned();
    let hint_area = Rect { x: area.right().saturating_sub(10), width: 10.min(area.width), ..area };
    f.render_widget(Paragraph::new(hint), hint_area);
    hits.push((hint_area, Key::Help));
}

const HELP: &[(&str, &str)] = &[
    ("Enter", "ausführen · weiter · Vorschlag nehmen"),
    ("← / n", "nochmal (kommt nach 3, 10, 30 Tagen)"),
    ("→ / g", "gewusst"),
    ("Tab", "nächste Datei im Ordner"),
    ("Bild↑ Bild↓", "voriges / nächstes Beispiel"),
    ("↑ ↓  Mausrad", "Code scrollen"),
    ("Strg+E", "Datei in VS Code öffnen"),
    ("Strg+Rücktaste", "Wort löschen"),
    ("Strg+U", "Vorhersage leeren"),
    ("Speichern", "in VS Code: läuft sofort neu"),
    ("Esc", "beenden (alles ist gespeichert)"),
];

fn help(f: &mut Frame, area: Rect) {
    let w = 58.min(area.width);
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
