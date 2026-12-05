use super::*;
use crate::app::{App, Effect, Key};
use crate::catalog::fake::FakeSource;
use crate::diag::{Diag, Kind};
use crate::exec::{Outcome, Ran};
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()
}

fn app() -> App {
    let src = FakeSource::with(&[
        ("04.06i_integer_promotion", "p.c", "#include <stdio.h>\n\nint main(void)\n{\n\tchar b = 0xff;\n\tprintf(\"b: %u\\n\", b);\n}\n"),
        ("05.06m_ß", "p.c", "printf(\"ß: %s\\n\", \"ToDo: Hier Hex-Werte einfügen\");"),
    ]);
    App::new(Box::new(src), Box::new(MemStore::default()), Box::new(MemMarker::default()), day()).unwrap()
}

fn render(app: &App, w: u16, h: u16) -> (String, Hits) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut hits = Hits::new();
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

fn answer(app: &mut App, stdout: &str, diags: Vec<Diag>) {
    let fx = app.on_key(Key::Enter);
    let [Effect::Run(job)] = fx.as_slice() else { panic!() };
    let job = job.clone();
    app.on_outcome(&job, Outcome { diags, run: Some(Ran { stdout: stdout.into(), code: Some(0), millis: 12, ..Ran::default() }), ..Outcome::default() });
}

#[test]
fn predict_screen() {
    let a = app();
    let (s, hits) = render(&a, 120, 24);
    for want in ["Kap. 4", "0/1", "04.06i", "integer promotion", "neu", "Was gibt es aus?", "Tippen oder nur denken.", "Enter  ausführen", "F1 Hilfe", "char b = 0xff;"] {
        assert!(s.contains(want), "missing {want:?} in\n{s}");
    }
    assert!(hits.iter().any(|(_, k)| *k == Key::Enter));
}

#[test]
fn result_screen_with_a_wrong_word_and_a_warning() {
    let mut a = app();
    "b: 255".chars().for_each(|c| {
        a.on_key(Key::Char(c));
    });
    let w = Diag { kind: Kind::Warning, line: 5, col: 11, message: "overflow in conversion".into(), flag: Some("-Woverflow".into()) };
    answer(&mut a, "b: 4294967295\n", vec![w]);
    let (s, hits) = render(&a, 120, 24);
    for want in ["Ausgabe", "Exit 0 · 12 ms", "b: 4294967295", "Deine Vorhersage", "1 Wort anders", "Warnung", "Z. 5", "-Woverflow", "← nochmal", "gewusst →", "▌"] {
        assert!(s.contains(want), "missing {want:?} in\n{s}");
    }
    let keys: Vec<Key> = hits.iter().map(|h| h.1).collect();
    assert!(keys.contains(&Key::Left) && keys.contains(&Key::Right));
}

#[test]
fn gap_examples_say_so() {
    let mut a = app();
    a.on_key(Key::PageDown);
    let (s, _) = render(&a, 120, 24);
    assert!(s.contains("Hier fehlt Code"), "{s}");
}

#[test]
fn done_screen_names_the_next_return() {
    let mut a = app();
    a.grade(crate::schedule::Grade::Nochmal);
    a.grade(crate::schedule::Grade::Gewusst);
    let (s, _) = render(&a, 100, 20);
    for want in ["Alles durch.", "Nächste Wiederholung", "04.06i integer promotion", "in 3 Tagen", "Esc  beenden", "Kap. 5", "1/1"] {
        assert!(s.contains(want), "missing {want:?} in\n{s}");
    }
}

#[test]
fn small_terminals_do_not_panic() {
    let mut a = app();
    for (w, h) in [(60, 20), (30, 8), (10, 4), (1, 1)] {
        render(&a, w, h);
    }
    a.on_key(Key::Help);
    for (w, h) in [(120, 30), (20, 6)] {
        let (s, _) = render(&a, w, h);
        if w == 120 {
            assert!(s.contains("Strg+E"), "{s}");
        }
    }
}

#[test]
fn relative_days() {
    let d = day();
    assert_eq!(relative(d, d), "heute");
    assert_eq!(relative(d, d + chrono::Days::new(1)), "morgen");
    assert_eq!(relative(d, d + chrono::Days::new(10)), "in 10 Tagen");
}
