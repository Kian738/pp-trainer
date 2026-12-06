//! The F8 box (F1 too): three groups, the most used keys first. "Mehr" collapses to its key names when the
//! box would not fit (80x24), so a small terminal still shows everything it can.

use super::{ACCENT, bold, dim};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

/// Widest the box gets.
const MAX_WIDTH: u16 = 76;

const SO: &[(&str, &str)] = &[
    ("Vorhersagen", "denken oder tippen, dann Enter"),
    ("Schreiben", "in VS Code schreiben, dann speichern"),
];

/// The eight keys used most.
const TASTEN: &[(&str, &str)] = &[
    ("Enter", "ausführen · im Editor öffnen · oder unten klicken"),
    ("← / n", "nochmal (3, 10, 30 Tage) · oder unten klicken"),
    ("→ / g", "gewusst · oder unten klicken"),
    ("Tab", "nächste Datei im Ordner"),
    ("Bild↑ Bild↓", "voriges / nächstes Beispiel"),
    ("↑ ↓  Mausrad", "rechte Spalte scrollen"),
    ("F4", "Datei in VS Code öffnen · oder auf den Pfad klicken"),
    ("Strg+L", "alle Beispiele · Enter öffnet"),
];

const MEHR: &[(&str, &str)] = &[
    ("Umschalt+↑ ↓", "rechte Spalte seitenweise"),
    ("Alt+↑ ↓", "Code scrollen (Mausrad über dem Code)"),
    ("F2", "nächste Abbildung · danach öffnen"),
    ("Umschalt+F2", "Abbildung in voller Größe öffnen"),
    ("Strg+← →", "Wort springen (auch Alt+B / F)"),
    ("Strg+Rücktaste", "Wort löschen"),
    ("Strg+U", "Vorhersage leeren"),
    ("F9", "neue Beispiele holen · auch Strg+G, oder klicken"),
    ("Strg+R", "Schreiben: von vorn · Strg+Z holt zurück"),
    ("Speichern", "in VS Code: läuft sofort neu"),
    ("Esc", "beenden (alles ist gespeichert)"),
];

/// Rows of the full box, borders included: groups, a blank line between them, the closing line.
const FULL_ROWS: u16 = 2 + (1 + SO.len() as u16) + 1 + (1 + TASTEN.len() as u16) + 1 + (1 + MEHR.len() as u16) + 1 + 1;
/// Rows of the collapsed box: "Mehr" as two wrapped key lines instead of eleven entries.
const COLLAPSED_ROWS: u16 = 21;

fn heading(text: &str) -> Line<'static> {
    Line::from(Span::styled(text.to_string(), bold()))
}

fn entry(key: &str, text: &str) -> Line<'static> {
    Line::from(vec![Span::styled(format!(" {key:<16}"), bold().fg(ACCENT)), Span::raw(text.to_string())])
}

/// The box's lines. `full` lists "Mehr" with its texts; otherwise only its key names, which wrap.
fn body(full: bool) -> Vec<Line<'static>> {
    let mut out = vec![heading("So geht's")];
    out.extend(SO.iter().map(|(k, v)| entry(k, v)));
    out.push(Line::default());
    out.push(heading("Tasten"));
    out.extend(TASTEN.iter().map(|(k, v)| entry(k, v)));
    out.push(Line::default());
    out.push(heading("Mehr"));
    if full {
        out.extend(MEHR.iter().map(|(k, v)| entry(k, v)));
    } else {
        let names: Vec<&str> = MEHR.iter().map(|(k, _)| *k).collect();
        out.push(Line::from(Span::styled(format!(" {}", names.join(" · ")), dim())));
    }
    out.push(Line::default());
    out.push(Line::from(Span::styled("Esc oder Klick schließt", dim())).right_aligned());
    out
}

/// Draws the box centred in `area` and returns it (a click outside closes it).
pub fn draw(f: &mut Frame, area: Rect) -> Rect {
    let w = MAX_WIDTH.min(area.width);
    let full = area.height >= FULL_ROWS;
    let h = (if full { FULL_ROWS } else { COLLAPSED_ROWS }).min(area.height);
    let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, r);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(Span::styled(" Hilfe ", bold()));
    let inner = block.inner(r);
    f.render_widget(block, r);
    f.render_widget(Paragraph::new(body(full)).wrap(Wrap { trim: false }), inner);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn screen(w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| {
            draw(f, f.area());
        })
        .unwrap();
        let buf = t.backend().buffer().clone();
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn three_groups_and_the_closing_line() {
        let s = screen(110, 40);
        for want in ["So geht's", "Tasten", "Mehr", "Esc oder Klick schließt", "Umschalt+↑ ↓", "oder unten klicken"] {
            assert!(s.contains(want), "missing {want}:\n{s}");
        }
    }

    /// 80x24: the full box does not fit, so "Mehr" collapses, and the closing line still shows.
    #[test]
    fn at_80_by_24_mehr_collapses_and_everything_fits() {
        let s = screen(80, 24);
        assert!(s.contains("Esc oder Klick schließt"), "{s}");
        assert!(s.contains("Mehr") && s.contains("Strg+R"), "{s}");
        assert!(!s.contains("Abbildung in voller"), "the texts of Mehr are gone:\n{s}");
        assert!(s.contains("Tasten") && s.contains("Enter"), "{s}");
    }

    /// Each entry is one row: the key column (17) and the text fit the box's inner width (74).
    #[test]
    fn every_entry_fits_one_row() {
        for (k, v) in SO.iter().chain(TASTEN.iter()).chain(MEHR.iter()) {
            assert!(17 + v.chars().count() <= 74, "{k}: {v}");
        }
    }

    #[test]
    fn the_key_list_is_the_eight_most_used_and_the_rest_is_mehr() {
        assert_eq!(TASTEN.len(), 8);
        assert_eq!(SO.len(), 2);
    }
}
