//! The result footer, the Esc menu and the screens that must never say "gewusst".

use super::tests::*;
use super::*;
use crate::app::{App, Change, Effect, Key};
use crate::course::RepoMsg;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use crate::exec::Outcome;

fn predict_match() -> App {
    let mut a = app();
    typed(&mut a, "b: 255");
    answer(&mut a, "b: 255\n", vec![]);
    a
}

fn write_result() -> App {
    let mut a = pi_app();
    let save = Change { dir: "05.06l_pi".into(), file: "p.c".into() };
    let fx = a.on_changes(&[save], false);
    let job = fx.into_iter().find_map(|e| if let Effect::Run(j) = e { Some(j) } else { None }).unwrap();
    a.on_outcome(&job, Outcome { run: Some(ran("pi: 3.141592653589793\n")), ..Outcome::default() });
    a
}

fn menu_open(mut a: App) -> App {
    a.on_key(Key::Menu);
    a
}

fn list_open(mut a: App) -> App {
    a.on_key(Key::List);
    a
}

fn done() -> App {
    let mut a = app();
    a.advance();
    a.advance();
    a
}

/// Every screen kind.
fn screens() -> Vec<(&'static str, App)> {
    vec![
        ("predict result", predict_match()),
        ("write result", write_result()),
        ("menu", menu_open(app())),
        ("menu on a write result", menu_open(write_result())),
        ("list", list_open(app())),
        ("done", done()),
        ("done menu", menu_open(done())),
    ]
}

#[test]
fn gewusst_is_on_no_screen() {
    for (name, a) in screens() {
        for (w, h) in [(110, 32), (80, 24)] {
            let (s, _) = render(&a, w, h);
            assert!(!s.contains("gewusst"), "{name} at {w}x{h}:\n{s}");
            assert!(!s.contains("Wiederholung") && !s.contains("Tagen") && !s.contains("fällig"), "{name} at {w}x{h}:\n{s}");
        }
    }
}

#[test]
fn weiter_is_in_the_result_footer_exactly_once() {
    for (name, a) in [("predict result", predict_match()), ("write result", write_result())] {
        for (w, h) in [(110, 32), (80, 24)] {
            let (s, _) = render(&a, w, h);
            let footer = s.lines().last().unwrap();
            assert_eq!(footer.matches("weiter").count(), 1, "{name} at {w}x{h}: {footer}");
            assert_eq!(footer.matches("Enter").count(), 1, "Enter is shown once: {footer}");
            assert!(footer.contains("Enter weiter"), "{footer}");
        }
    }
}

#[test]
fn a_predict_result_has_nochmal_and_a_write_result_does_not() {
    let (s, hits) = render(&predict_match(), 110, 32);
    assert!(s.lines().last().unwrap().contains("← nochmal"));
    assert!(hits.buttons.iter().any(|(_, k)| *k == Key::Left));
    let (s, hits) = render(&write_result(), 110, 32);
    assert!(!s.lines().last().unwrap().contains("nochmal"));
    assert!(!hits.buttons.iter().any(|(_, k)| *k == Key::Left));
}

fn weiter_colour(a: &App) -> Color {
    let mut t = Terminal::new(TestBackend::new(110, 32)).unwrap();
    t.draw(|f| {
        draw(f, a);
    })
    .unwrap();
    let buf = t.backend().buffer().clone();
    let x = (0..109).find(|&x| buf[(x, 31)].symbol() == "w" && buf[(x + 1, 31)].symbol() == "e").unwrap();
    buf[(x, 31)].fg
}

#[test]
fn weiter_is_green_when_the_result_matched_and_not_when_it_did_not() {
    assert_eq!(weiter_colour(&predict_match()), Color::Green);
    let mut a = app();
    typed(&mut a, "b: 1");
    answer(&mut a, "b: 255\n", vec![]);
    assert_ne!(weiter_colour(&a), Color::Green);
}

#[test]
fn no_f_key_hint_and_no_editor_button_anywhere() {
    for (name, a) in screens() {
        let (s, _) = render(&a, 110, 32);
        for f in ["F1", "F2", "F4", "F8", "F9", "Strg+E", "Strg+G"] {
            assert!(!s.contains(f), "{name}: {f}\n{s}");
        }
    }
    let (s, hits) = render(&app(), 110, 32);
    assert!(s.lines().last().unwrap().contains("Esc Menü"));
    assert!(hits.buttons.iter().any(|(_, k)| *k == Key::Menu));
    assert!(!s.lines().last().unwrap().contains("im Editor öffnen") || s.lines().last().unwrap().contains("Enter im Editor"));
}

#[test]
fn the_menu_shows_actions_keys_and_how_it_works_in_a_big_terminal() {
    let (s, hits) = render(&menu_open(app()), 110, 32);
    wants(
        &s,
        &[
            "Menü",
            "l  Liste aller Beispiele",
            "e  Datei in VS Code öffnen",
            "h  Neue Beispiele holen",
            "q  Beenden",
            "Tasten",
            "Enter",
            "← →",
            "Tab",
            "Bild↑ Bild↓",
            "Mausrad",
            "Strg+L",
            "So geht's",
            "Esc oder Klick schließt",
        ],
    );
    assert!(!s.contains("Strg+R / Strg+Z"), "write mode only");
    assert!(!s.contains("Abbildung") && !s.contains("Von vorn") && !s.contains("Zurückholen"));
    assert!(hits.menu.width > 0 && hits.menu_rows.len() == 4);
    let (s, _) = render(&menu_open(write_result()), 110, 32);
    assert!(s.contains("Strg+R / Strg+Z"), "{s}");
}

#[test]
fn the_menu_fits_80_by_24_with_every_line_inside_the_box() {
    let mut a = write_result();
    a.can_restore = true;
    a.restored = Some((std::path::PathBuf::from("p.c"), std::path::PathBuf::from("b")));
    let a = menu_open(a);
    let (s, hits) = render(&a, 80, 24);
    let m = hits.menu;
    assert!(m.right() <= 80 && m.bottom() <= 24 && m.width > 0, "{m:?}");
    wants(&s, &["Von vorn", "Zurückholen", "Beenden", "Strg+R / Strg+Z", "Esc oder Klick schließt"]);
    let (short, _) = render(&a, 80, 20);
    assert!(!short.contains("So geht's"), "dropped first when space is short:
{short}");
    wants(&short, &["Beenden", "Strg+R / Strg+Z", "Esc oder Klick schließt"]);
    assert_eq!(hits.menu_rows.len(), a.menu_items().len());
    for (r, _) in &hits.menu_rows {
        assert!(r.x >= m.x && r.right() <= m.right() && r.y > m.y && r.bottom() < m.bottom());
    }
    // Nothing is cut: the closing line is inside the box, above its bottom border.
    let lines: Vec<&str> = s.lines().collect();
    assert!(lines[(m.bottom() - 2) as usize].contains("Esc oder Klick schließt"), "{s}");
}

#[test]
fn a_click_on_a_menu_row_does_its_action_and_hover_marks_it() {
    let mut a = menu_open(app());
    let (_, hits) = render(&a, 110, 32);
    let (row, _) = hits.menu_rows.iter().find(|(_, k)| *k == Key::Pull).cloned().unwrap();
    let spot = hits.spot(row.x + 3, row.y);
    assert_eq!(spot, Some(Hover::Key(Key::Pull)));
    a.hover = spot;
    let mut t = Terminal::new(TestBackend::new(110, 32)).unwrap();
    t.draw(|f| {
        draw(f, &a);
    })
    .unwrap();
    assert!(t.backend().buffer()[(row.x + 3, row.y)].modifier.contains(Modifier::REVERSED));
    let fx = a.on_click(spot);
    assert!(fx.contains(&Effect::Pull) && !a.menu);
}

#[test]
fn the_header_notice_says_to_click() {
    let mut a = app();
    a.on_repo(RepoMsg::News(Some(2)));
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Kursrepo: neue Beispiele · klicken zum Holen"]);
}

/// The four screens at 110x32 (run with `--nocapture` to read them).
#[test]
fn print_the_four_screens() {
    for (name, a) in [
        ("PREDICT RESULT (match)", predict_match()),
        ("WRITE RESULT", write_result()),
        ("MENU", menu_open(app())),
        ("STRG+L LIST", list_open(app())),
    ] {
        let (s, _) = render(&a, 110, 32);
        let s: Vec<&str> = s.lines().map(str::trim_end).collect();
        println!("=== {name} ===\n{}\n", s.join("\n"));
    }
}
