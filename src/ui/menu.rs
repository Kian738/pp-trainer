//! The Esc menu: the rare actions as rows (a letter, a text, mouse hover and click), then the
//! frequent keys and how it works. One box over the trainer; it replaces the old help box.

use super::{ACCENT, Hits, bold, dim};
use crate::app::{App, Hover, MenuItem};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

/// Widest the box gets.
const MAX_WIDTH: u16 = 60;

const SO: &[(&str, &str)] = &[
    ("Vorhersagen", "denken oder tippen, dann Enter"),
    ("Schreiben", "in VS Code schreiben, dann speichern"),
];

/// The frequent keys; the write-mode ones come last.
const TASTEN: &[(&str, &str)] = &[
    ("Enter", "ausführen · weiter"),
    ("← →", "nochmal · weiter"),
    ("Tab", "nächste Datei im Ordner"),
    ("Bild↑ Bild↓", "voriges / nächstes Beispiel"),
    ("↑ ↓  Mausrad", "rechte Spalte scrollen"),
    ("Strg+L", "Liste aller Beispiele"),
];
const TASTEN_WRITE: (&str, &str) = ("Strg+R / Strg+Z", "von vorn / zurückholen");

fn heading(text: &str) -> Line<'static> {
    Line::from(Span::styled(format!(" {text}"), bold()))
}

fn entry(key: &str, text: &str) -> Line<'static> {
    Line::from(vec![Span::styled(format!(" {key:<16}"), bold().fg(ACCENT)), Span::raw(text.to_string())])
}

fn action(item: &MenuItem, hovered: bool) -> Line<'static> {
    let mut spans = vec![
        Span::styled(format!("  {}", item.letter), bold().fg(ACCENT)),
        Span::raw(format!("  {}", item.text)),
    ];
    if let Some(s) = &item.status {
        spans.push(Span::styled(format!(" · {s}"), dim()));
    }
    let line = Line::from(spans);
    if hovered { line.style(Style::default().add_modifier(Modifier::REVERSED)) } else { line }
}

/// Rows of the box: the actions and the closing line always (`base`); the key section and then
/// "So geht's" only when the height has room for them.
fn rows_for(items: usize, write: bool, keys: bool, so: bool) -> u16 {
    let base = 2 + items + 1 + 1;
    let keys_rows = if keys { 1 + 1 + TASTEN.len() + write as usize } else { 0 };
    let so_rows = if keys && so { 1 + 1 + SO.len() } else { 0 };
    (base + keys_rows + so_rows) as u16
}

/// What fits in `height` rows: (the key section, "So geht's").
fn sections_for(items: usize, write: bool, height: u16) -> (bool, bool) {
    let keys = rows_for(items, write, true, false) <= height;
    let so = rows_for(items, write, true, true) <= height;
    (keys, keys && so)
}

/// Draws the box centred in `area`; the action rows become buttons in `hits.menu_rows` and the
/// box itself `hits.menu` (a click outside closes it). The box and a cell of margin around it are
/// cleared, so nothing of the screen below shows at its edges.
pub fn draw(f: &mut Frame, app: &App, area: Rect, hits: &mut Hits) {
    let items = app.menu_items();
    let write = app.is_write();
    let (with_keys, with_so) = sections_for(items.len(), write, area.height);
    let mut lines: Vec<Line<'static>> = items
        .iter()
        .map(|i| action(i, app.hover == Some(Hover::Key(i.key))))
        .collect();
    if with_keys {
        lines.push(Line::default());
        lines.push(heading("Tasten"));
        lines.extend(TASTEN.iter().map(|(k, v)| entry(k, v)));
        if write {
            lines.push(entry(TASTEN_WRITE.0, TASTEN_WRITE.1));
        }
    }
    if with_so {
        lines.push(Line::default());
        lines.push(heading("So geht's"));
        lines.extend(SO.iter().map(|(k, v)| entry(k, v)));
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled("Esc oder Klick schließt ", dim())).right_aligned());

    let w = MAX_WIDTH.min(area.width);
    let h = (lines.len() as u16 + 2).min(area.height);
    let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, super::margin(r, area));
    let block = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).title(Span::styled(" Menü ", bold()));
    let inner = block.inner(r);
    f.render_widget(block, r);
    f.render_widget(Paragraph::new(lines), inner);
    for (i, item) in items.iter().enumerate().take(inner.height as usize) {
        hits.menu_rows.push((Rect { y: inner.y + i as u16, height: 1, ..inner }, item.key));
    }
    hits.menu = r;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_box_is_what_an_80_by_24_terminal_has_room_for() {
        // All eight actions and the write keys: 2 + 8 + 1 + 1 + 6 + 1 + 1 + 1 = 21 rows.
        assert_eq!(rows_for(8, true, true, false), 21);
        assert_eq!(sections_for(8, true, 24), (true, false));
        assert_eq!(sections_for(8, true, 32), (true, true));
    }

    #[test]
    fn a_low_screen_drops_so_then_the_keys_never_the_actions() {
        assert_eq!(sections_for(8, true, 16), (false, false));
        assert_eq!(sections_for(4, false, 19), (true, false));
        assert_eq!(sections_for(8, true, 12), (false, false));
        assert!(rows_for(8, true, false, false) <= 16);
    }

    /// Each entry is one row: the key column (17) and the text fit the box's inner width (58).
    #[test]
    fn every_entry_fits_one_row() {
        for (k, v) in SO.iter().chain(TASTEN.iter()).chain(std::iter::once(&TASTEN_WRITE)) {
            assert!(17 + v.chars().count() <= 58, "{k}: {v}");
        }
    }
}
