//! The start screen without a course folder (see `crate::start`).

use super::{ACCENT, bold, dim};
use crate::start::{Stage, Start};
use ratatui::Frame;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

const USAGE: &str = "Aufruf: pp <Kursordner>";

pub fn draw(f: &mut Frame, st: &Start) {
    let key = Style::default().fg(ACCENT).add_modifier(ratatui::style::Modifier::BOLD);
    let mut lines = vec![
        Line::from(Span::styled(" Kein Kursordner gefunden.", bold())),
        Line::default(),
        Line::from(vec![
            Span::styled(" Enter", key),
            Span::raw(format!(": Kursrepo klonen nach {}", st.dir.display())),
        ]),
        Line::from(vec![Span::styled(" Strg+C", key), Span::raw(" beenden")]),
        Line::default(),
    ];
    match &st.stage {
        Stage::Ask => {}
        Stage::Cloning => lines.push(Line::from(Span::styled(" klone …", dim()))),
        Stage::Failed(msg) => {
            lines.push(Line::from(Span::styled(format!(" {msg}"), Style::default().fg(Color::Red))));
            lines.push(Line::from(vec![Span::styled(" Enter", key), Span::raw(": nochmal")]));
        }
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(format!(" {USAGE}"), dim())));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), f.area());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Key;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::path::PathBuf;

    fn text(st: &Start) -> String {
        let mut t = Terminal::new(TestBackend::new(80, 14)).unwrap();
        t.draw(|f| draw(f, st)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..14)
            .map(|y| (0..80).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_start_screen_says_what_to_press() {
        let st = Start::new(PathBuf::from("C:/Users/x/Programmierpraktikum"));
        let s = text(&st);
        assert!(s.contains("Kein Kursordner gefunden."), "{s}");
        assert!(s.contains("Enter: Kursrepo klonen nach C:/Users/x/Programmierpraktikum"), "{s}");
        assert!(s.contains("Strg+C beenden"), "{s}");
        assert!(s.contains("Aufruf: pp <Kursordner>"), "{s}");
    }

    #[test]
    fn cloning_and_failure_are_shown_and_enter_retries() {
        let mut st = Start::new(PathBuf::from("/d"));
        st.on_key(Key::Enter);
        assert!(text(&st).contains("klone …"));
        st.cloned(Err("git nicht gefunden – Git installieren".into()));
        let s = text(&st);
        assert!(s.contains("git nicht gefunden – Git installieren"), "{s}");
        assert!(s.contains("Enter: nochmal"), "{s}");
    }
}
