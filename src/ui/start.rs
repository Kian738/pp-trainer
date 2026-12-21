//! The setup screen at first start (see `crate::start`): two rows with their status, the path
//! being dropped or typed with what it is, and the keys.

use super::{ACCENT, bold, dim};
use crate::remote;
use crate::start::{Course, Kind, Script, Start, classify, path_of};
use ratatui::Frame;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

/// One row: glyph, name, what it is now.
fn row<'a>(glyph: &'a str, color: Style, name: &'a str, text: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("  {glyph} "), color),
        Span::styled(format!("{name:<13}"), bold()),
        Span::raw(text),
    ])
}

fn green() -> Style {
    Style::default().fg(Color::Green)
}
fn red() -> Style {
    Style::default().fg(Color::Red)
}

fn course_row(st: &Start) -> Line<'_> {
    match &st.course {
        Course::Missing => row("○", dim(), "Kursordner", format!("Enter klont nach {}, oder eigenen Ordner hineinziehen", st.dir.display())),
        Course::Cloning => row("…", Style::default().fg(ACCENT), "Kursordner", "wird geklont …".into()),
        Course::Ready(dir) => row("✓", green(), "Kursordner", dir.display().to_string()),
        Course::Failed(msg) => row("✗", red(), "Kursordner", format!("{msg} · Enter: nochmal")),
    }
}

fn script_row(st: &Start) -> Line<'_> {
    let name = "Skript";
    match &st.script {
        Script::NoImporter => row("○", dim(), name, "Link zum Skript einfügen, oder ohne Skript üben".into()),
        Script::Missing => row("○", dim(), name, "Ordner mit den Skript-PDFs hineinziehen oder Link einfügen (optional)".into()),
        Script::Present => row("✓", green(), name, "vorhanden".into()),
        Script::Importing => row("…", Style::default().fg(ACCENT), name, "wird aus den PDFs gebaut, etwa 2 min …".into()),
        Script::Fetching => row("…", Style::default().fg(ACCENT), name, format!("lädt von {} …", st.link.as_deref().map_or("Link", remote::host))),
        Script::Done(line) => row("✓", green(), name, line.clone()),
        Script::Failed(msg) => row("✗", red(), name, format!("{msg} · Ordner oder Link nochmal")),
    }
}

/// What the path being typed is, live.
fn typed_line(st: &Start) -> Option<Line<'_>> {
    if st.typed.is_empty() {
        return None;
    }
    if remote::is_link(&st.typed) {
        // The link is a secret: the screen shows its host only (screen sharing, a photo).
        let shown = format!("{} …", remote::host(&remote::clean(&st.typed)));
        let what = Span::styled("  Link · Enter lädt", green());
        return Some(Line::from(vec![Span::styled("  › ", Style::default().fg(ACCENT)), Span::raw(shown), what]));
    }
    let what = match classify(&path_of(&st.typed)) {
        Kind::Course => Span::styled("  Kursordner · Enter", green()),
        Kind::Pdfs(n) => Span::styled(format!("  {n} Skript-PDFs · Enter"), green()),
        Kind::Other => Span::styled("  weder Beispiele noch PDFs", dim()),
        Kind::NoDir => Span::styled("  kein Ordner", dim()),
    };
    Some(Line::from(vec![Span::styled("  › ", Style::default().fg(ACCENT)), Span::raw(st.typed.clone()), what]))
}

pub fn draw(f: &mut Frame, st: &Start) {
    let key = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD);
    let mut lines = vec![
        Line::default(),
        Line::from(Span::styled("  pp einrichten", bold())),
        Line::default(),
        course_row(st),
        script_row(st),
        Line::default(),
    ];
    if let Some(l) = typed_line(st) {
        lines.push(l);
    }
    if let Some(note) = &st.note {
        lines.push(Line::from(Span::styled(format!("  {note}"), red())));
    }
    lines.push(Line::default());
    // With a path typed, Enter takes that path: it says so, and only when the path is usable.
    let enter = if st.typed.is_empty() {
        Some(match &st.course {
            Course::Missing => "klonen",
            Course::Failed(_) => "nochmal",
            _ => "los",
        })
    } else {
        match classify(&path_of(&st.typed)) {
            Kind::Course | Kind::Pdfs(_) => Some("übernehmen"),
            Kind::Other | Kind::NoDir => None,
        }
    };
    let mut hints = Vec::new();
    if let Some(enter) = enter {
        hints.extend([Span::styled("  Enter", key), Span::raw(format!(" {enter}   "))]);
    } else {
        hints.push(Span::raw("  "));
    }
    hints.extend([Span::styled("Ordner ziehen", key), Span::raw(" oder Pfad tippen   ")]);
    if !matches!(st.course, Course::Cloning) && st.script != Script::Importing {
        hints.extend([Span::styled("Strg+C", key), Span::raw(" beenden")]);
    }
    lines.push(Line::from(hints));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), f.area());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Key;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::path::PathBuf;
    use std::time::Instant;

    fn text(st: &Start) -> String {
        let mut t = Terminal::new(TestBackend::new(110, 14)).unwrap();
        t.draw(|f| draw(f, st)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..14)
            .map(|y| (0..110).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn both_rows_and_the_keys_are_shown() {
        let st = Start::new(PathBuf::from("C:/Users/x/PP"), None, Script::Missing);
        let s = text(&st);
        assert!(s.contains("○ Kursordner"), "{s}");
        assert!(s.contains("Enter klont nach C:/Users/x/PP"), "{s}");
        assert!(s.contains("○ Skript"), "{s}");
        assert!(s.contains("Enter klonen"), "{s}");
        assert!(s.contains("Strg+C beenden"), "{s}");
    }

    #[test]
    fn cloning_hides_quit_and_failure_offers_retry() {
        let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
        st.on_key(Key::Enter, Instant::now());
        let s = text(&st);
        assert!(s.contains("wird geklont"), "{s}");
        assert!(!s.contains("Strg+C"), "{s}");
        st.cloned(Err("git nicht gefunden".into()));
        let s = text(&st);
        assert!(s.contains("✗ Kursordner"), "{s}");
        assert!(s.contains("Enter nochmal"), "{s}");
    }

    #[test]
    fn a_typed_path_says_what_it_is() {
        let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
        st.typed = "Z:/gibt/es/nicht".into();
        let s = text(&st);
        assert!(s.contains("kein Ordner"), "{s}");
        assert!(!s.contains("Enter klonen"), "Enter would not clone with a path typed: {s}");
    }

    /// Regression (oracle, 07.12.): with a path typed the footer still said `Enter klonen`.
    #[test]
    fn a_typed_course_folder_is_taken_with_enter() {
        let dir = std::env::temp_dir().join(format!("pp-start-ui-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("04.01a_x")).unwrap();
        std::fs::write(dir.join("04.01a_x").join("p.c"), "int main(void){}").unwrap();
        let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
        st.typed = dir.display().to_string();
        let s = text(&st);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(s.contains("Kursordner · Enter"), "{s}");
        assert!(s.contains("Enter übernehmen") && !s.contains("Enter klonen"), "{s}");
    }

    #[test]
    fn without_the_importer_the_script_row_uses_no_internal_name() {
        let s = text(&Start::new(PathBuf::from("/d"), None, Script::NoImporter));
        assert!(s.contains("Link zum Skript einfügen") && !s.contains("pp-import"), "{s}");
    }

    #[test]
    fn a_link_shows_only_its_host() {
        let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
        st.typed = "https://gist.githubusercontent.com/k/secret123/raw/content.zip".into();
        let s = text(&st);
        assert!(s.contains("gist.githubusercontent.com …") && s.contains("Link · Enter lädt"), "{s}");
        st.dropped(&st.typed.clone());
        let s = text(&st);
        assert!(s.contains("lädt von gist.githubusercontent.com"), "{s}");
        assert!(!s.contains("secret123"), "{s}");
    }
}
