//! The example list drawn on a TestBackend: what it shows, and that the wheel scrolls it.

use super::*;
use crate::app::{App, Key};
use crate::catalog::fake::FakeSource;
use crate::content::fake::MemContent;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn app() -> App {
    let src = FakeSource::with(&[
        ("04.05d_command_chaining", "p1.c", "int main(void){ return 0; }"),
        ("05.06m_ß", "p.c", "printf(\"ß: %s\\n\", \"ToDo: Hier Hex-Werte einfügen\");"),
    ]);
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    App::new(Box::new(src), Box::new(MemContent::default()), Box::new(MemStore::default()), Box::new(MemMarker::default()), today).unwrap()
}

fn text(app: &App, w: u16, h: u16) -> (String, Hits) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut hits = Hits::default();
    t.draw(|f| hits = draw(f, app)).unwrap();
    let buf = t.backend().buffer().clone();
    let mut s = String::new();
    for y in 0..h {
        for x in 0..w {
            s.push_str(buf[(x, y)].symbol());
        }
        s.push('\n');
    }
    (s, hits)
}

#[test]
fn the_list_shows_chapters_names_states_and_modes() {
    let mut app = app();
    app.on_key(Key::List);
    let (s, hits) = text(&app, 100, 24);
    assert!(s.contains("Beispiele"), "{s}");
    assert!(s.contains("Kapitel 4") && s.contains("Kapitel 5"), "{s}");
    assert!(s.contains("04.05d") && s.contains("command chaining") && s.contains("neu") && s.contains("Ausprobieren"), "no script: nothing to predict against: {s}");
    assert!(s.contains("Schreiben"), "the gap example is a write task: {s}");
    assert!(hits.list.width > 0, "the box is known for the wheel");
}

#[test]
fn the_wheel_scrolls_the_list_and_nothing_else_while_it_is_open() {
    let mut app = app();
    app.on_key(Key::List);
    let (_, hits) = text(&app, 100, 24);
    let inside = (hits.list.x + 2, hits.list.y + 2);
    assert_eq!(hits.wheel(inside.0, inside.1, false), Some(Key::Down));
    assert_eq!(hits.wheel(0, 0, false), None, "outside the box the wheel does nothing");
}

#[test]
fn the_box_fits_a_small_terminal() {
    let mut app = app();
    app.on_key(Key::List);
    let (s, _) = text(&app, 56, 16);
    assert!(s.contains("Beispiele"), "{s}");
}
