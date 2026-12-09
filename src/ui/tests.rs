use super::*;
use crate::app::{App, Change, Effect, Key};
use crate::catalog::fake::FakeSource;
use crate::content::Content;
use crate::content::fake::MemContent;
use crate::diag::{Diag, Kind};
use crate::exec::{Outcome, Ran};
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use chrono::NaiveDate;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()
}

const P: &str = "#include <stdio.h>\n\nint main(void)\n{\n\tchar b = 0xff;\n\tprintf(\"b: %u\\n\", b);\n}\n";

pub(super) fn files() -> FakeSource {
    FakeSource::with(&[
        ("04.06i_integer_promotion", "p.c", P),
        ("05.06m_ß", "p.c", "printf(\"ß: %s\\n\", \"ToDo: Hier Hex-Werte einfügen\");"),
    ])
}

pub(super) fn app() -> App {
    app_with(MemContent::default())
}

fn app_with(content: MemContent) -> App {
    app_on(files(), content)
}

pub(super) fn app_on(src: FakeSource, content: MemContent) -> App {
    App::new(Box::new(src), Box::new(content), Box::new(MemStore::default()), Box::new(MemMarker::default()), day()).unwrap()
}

pub(super) fn render(app: &App, w: u16, h: u16) -> (String, Hits) {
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

pub(super) fn ran(stdout: &str) -> Ran {
    Ran { stdout: stdout.into(), code: Some(0), millis: 12, ..Ran::default() }
}

pub(super) fn answer_with(app: &mut App, outcome: Outcome) {
    let fx = app.on_key(Key::Enter);
    let fx: Vec<_> = fx.into_iter().filter(|e| !matches!(e, Effect::Prebuild(_))).collect();
    let [Effect::Run(job)] = fx.as_slice() else { panic!("{fx:?}") };
    let job = job.clone();
    app.on_outcome(&job, outcome);
}

pub(super) fn answer(app: &mut App, stdout: &str, diags: Vec<Diag>) {
    answer_with(app, Outcome { diags, run: Some(ran(stdout)), ..Outcome::default() });
}

pub(super) fn typed(app: &mut App, text: &str) {
    text.chars().for_each(|c| {
        app.on_key(Key::Char(c));
    });
}

pub(super) fn wants(s: &str, list: &[&str]) {
    for want in list {
        assert!(s.contains(want), "missing {want:?} in\n{s}");
    }
}

#[test]
fn predict_screen() {
    let a = app();
    let (s, hits) = render(&a, 120, 24);
    wants(&s, &["Kap. 4", "0/1", "04.06i", "integer promotion", "neu", "Ausprobieren", "Was gibt es aus?", "Tippen oder nur denken.", "Enter ausführen", "Esc Menü", "char b = 0xff;", "Code · nur lesen"]);
    assert!(hits.buttons.iter().any(|(_, k)| *k == Key::Enter));
}

#[test]
fn result_screen_with_a_wrong_word_and_a_warning() {
    let mut a = app();
    typed(&mut a, "b: 255");
    let w = Diag { kind: Kind::Warning, line: 5, col: 11, message: "overflow in conversion".into(), file: String::new(), flag: Some("-Woverflow".into()) };
    answer(&mut a, "b: 4294967295\n", vec![w]);
    // Tall enough for the whole result: the output pane holds at most 40 % of the code column.
    let (s, hits) = render(&a, 120, 40);
    wants(&s, &["Ausgabe", "Exit 0 · 12 ms", "b: 4294967295", "Deine Vorhersage", "b: 255", "Zeile 1 anders", "Warnung", "Z. 5", "-Woverflow", "Strg+R von vorn", "Enter weiter", "▌"]);
    let keys: Vec<Key> = hits.buttons.iter().map(|h| h.1).collect();
    assert!(keys.contains(&Key::Restart) && keys.contains(&Key::Enter));
    assert!(!keys.contains(&Key::Right), "one button per action: weiter is Enter");
}

#[test]
fn a_right_prediction_is_called_right_and_the_footer_has_a_green_weiter() {
    let mut a = app();
    typed(&mut a, "b: 255");
    answer(&mut a, "b: 255\n", vec![]);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["stimmt", "Enter weiter"]);
}

#[test]
fn a_missing_line_is_named() {
    let mut a = app();
    typed(&mut a, "a 1");
    answer(&mut a, "a 1\nb 2\n", vec![]);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Zeile 2 fehlt"]);
}

#[test]
fn gap_examples_say_so() {
    let mut a = app();
    a.on_key(Key::PageDown);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Schreiben", "wartet aufs Speichern", "Enter im Editor öffnen"]);
    assert!(!s.contains("Enter ausführen") && !s.contains("Was gibt es aus?"));
}

#[test]
fn done_screen_says_all_through_and_how_to_quit() {
    let mut a = app();
    a.finish_all();
    let (s, _) = render(&a, 100, 20);
    wants(&s, &["Alles durch.", "Strg+C beenden", "Kap. 5", "1/1"]);
    assert!(!s.contains("Wiederholung") && !s.contains("Tagen"), "{s}");
}

#[test]
fn no_examples_is_said_in_words() {
    let a = app_on(FakeSource::default(), MemContent::default());
    let (s, hits) = render(&a, 100, 20);
    wants(&s, &["Keine Beispiele gefunden."]);
    assert!(!s.contains("Alles durch."));
    assert!(hits.buttons.iter().any(|(_, k)| *k == Key::Quit), "the way out is there");
}

#[test]
fn small_terminals_do_not_panic() {
    let mut a = app();
    for (w, h) in [(60, 20), (56, 16), (55, 15), (30, 8), (10, 4), (1, 1)] {
        render(&a, w, h);
    }
    answer(&mut a, "x\n", vec![]);
    for (w, h) in [(60, 20), (56, 16), (55, 15), (30, 8), (10, 4), (1, 1)] {
        render(&a, w, h);
    }
    render(&a, 120, 30);
    a.on_key(Key::Menu);
    for (w, h) in [(120, 30), (80, 24), (20, 6)] {
        let (s, _) = render(&a, w, h);
        if w == 120 {
            wants(&s, &["Liste aller Beispiele", "Esc oder Klick schließt"]);
        }
    }
}

const NAME: &str = "04.06i_integer_promotion";

fn script(task: &str) -> Content {
    let mut c = Content {
        section: "4.6 Funktion printf zur Textausgabe".into(),
        page: 95,
        task: task.into(),
        explain: "Das char wird zu int erweitert.".into(),
        figures: vec![crate::content::Figure { file: "f-1.png".into(), ..Default::default() }],
        ..Content::default()
    };
    c.expected.insert("p.c".into(), "b: 255".into());
    c
}

fn with_content(c: Content) -> App {
    let m = MemContent::default();
    m.put(NAME, "c", c);
    app_with(m)
}

/// Regression (real terminal, 04.05b): an exit-code task said ` Schreiben ` in its badge; the
/// badge of every editor kind is that kind's own word.
#[test]
fn an_exit_code_task_says_exit_code_in_its_badge() {
    let (s, _) = render(&with_content(script("Beenden Sie das Programm einmal mit dem Rückgabewert 0 und einmal mit dem Rückgabewert 1.")), 120, 24);
    wants(&s, &["Exit-Code", "wartet aufs Speichern"]);
    assert!(!s.contains("Schreiben"), "{s}");
}

#[test]
fn task_text_shows_in_predict() {
    let (s, _) = render(&with_content(script("Was druckt dieses Programm?\n\nDenk an die Promotion.")), 120, 24);
    let head = s.lines().find(|l| l.contains("4.6 Funktion printf zur Textausgabe")).expect("the sticky header");
    assert!(head.find("S. 95").unwrap() > head.find("Textausgabe").unwrap() + 10 && head.trim_end_matches(['│', ' ']).ends_with("S. 95"), "heading left, page right: {head}");
    wants(&s, &["Was druckt dieses Programm?", "Denk an die Promotion.", "Was gibt es aus?", "Tippen oder nur denken."]);
}

/// Regression: every file of the JSON `figures` list was appended after the task text, wherever
/// the script has the image. Now only the `@fig` lines of the text count, each at its row.
#[test]
fn only_the_fig_lines_of_the_text_show_a_figure_and_at_their_row() {
    let (s, _) = render(&with_content(script("Was druckt dieses Programm?

Denk an die Promotion.")), 120, 24);
    assert!(!s.contains("Abbildung"), "a JSON-only figure is not shown:
{s}");
    let (s, _) = render(&with_content(script("Was druckt dieses Programm?

@fig g.png Ein Bild

Denk an die Promotion.")), 120, 24);
    let at = |needle: &str| s.lines().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle} missing in
{s}"));
    assert!(at("Was druckt") < at("Abbildung: Ein Bild") && at("Abbildung: Ein Bild") < at("Denk an die Promotion."), "{s}");
    assert_eq!(s.matches("Abbildung").count(), 1);
}

#[test]
fn a_drawable_figure_reserves_its_rows_at_the_fig_line() {
    let dir = std::env::temp_dir().join(format!("pp-fig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 100x50 px in 10x20 cells: 10 columns, 3 rows.
    image::RgbaImage::from_pixel(100, 50, image::Rgba([255, 255, 255, 255])).save(dir.join("g.png")).unwrap();
    let m = MemContent::default();
    m.put(NAME, dir.to_str().unwrap(), script("Davor

@fig g.png

Danach"));
    let mut a = app_with(m);
    a.graphics = true;
    let t = task::build(&a, 60, 20);
    let text: Vec<String> = t.lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect();
    let cap = text.iter().position(|l| l.starts_with("Abbildung")).unwrap();
    let danach = text.iter().position(|l| l == "Danach").unwrap();
    assert_eq!(t.slots.len(), 1);
    assert_eq!((t.slots[0].top, t.slots[0].rows, t.slots[0].cols), (cap + 1, 3, 10));
    assert_eq!(t.fig_lines, [cap]);
    assert_eq!(danach, cap + 1 + 3 + 1, "the text goes on under the image: {text:?}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn without_content_the_panel_has_only_the_note() {
    let (s, _) = render(&app(), 120, 24);
    assert!(!s.contains("S. 95") && !s.contains("Abbildung") && !s.contains("↑"), "{s}");
    assert_eq!(s.matches("Skript").count(), 2, "the note names it once (PP-Skript) besides 'Kein Skript': {s}");
}

#[test]
fn broken_content_is_named_in_the_panel() {
    let m = MemContent::default();
    m.put_broken(NAME, "04.06i_integer_promotion.json");
    let (s, _) = render(&app_with(m), 120, 24);
    wants(&s, &["Inhalt fehlerhaft: 04.06i_integer_promotion.json"]);
}

fn long_task() -> String {
    (0..58).map(|i| format!("Absatz {i}: {}", "wort ".repeat(49).trim_end())).collect::<Vec<_>>().join("\n\n") + "\n\nSCHLUSSWORT am Ende."
}

/// Scrolls the task panel to its end, drawing between the keys so the metrics follow.
pub(super) fn task_to_end(a: &mut App, w: u16, h: u16) {
    for _ in 0..400 {
        render(a, w, h);
        a.on_key(Key::PanelPageDown);
    }
}

#[test]
fn a_long_task_opens_at_its_top_and_a_scroll_down_reaches_the_end() {
    let c = script(&long_task());
    let words = c.task.split_whitespace().count();
    assert!(words > 2800, "{words}");
    let mut a = with_content(c);
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["Absatz 0:", "↓ mehr", "Was gibt es aus?", "› ", "Tippen oder nur denken."]);
    assert!(!s.contains("SCHLUSSWORT") && !s.contains("Absätze davor"), "nothing is scrolled away yet
{s}");
    task_to_end(&mut a, 120, 30);
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["SCHLUSSWORT am Ende.", "Absätze davor", "Was gibt es aus?", "› ", "Tippen oder nur denken."]);
    assert!(!s.contains("Absatz 0:") && !s.contains("↓ mehr"), "{s}");
}

#[test]
fn scrolling_up_from_the_end_reaches_the_start_and_drops_the_marker() {
    let mut a = with_content(script(&long_task()));
    task_to_end(&mut a, 120, 30);
    for _ in 0..400 {
        a.on_key(Key::PanelPageUp);
        render(&a, 120, 30);
    }
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["4.6 Funktion printf zur Textausgabe", "Absatz 0:", "Was gibt es aus?", "↓ mehr"]);
    assert!(!s.contains("Absätze davor"), "{s}");
}

#[test]
fn the_field_is_where_it_was_whatever_is_scrolled() {
    let mut a = with_content(script(&long_task()));
    let row = |s: &str| s.lines().position(|l| l.contains("Was gibt es aus?"));
    let (s0, _) = render(&a, 120, 30);
    a.on_key(Key::PanelPageUp);
    let (s1, _) = render(&a, 120, 30);
    assert!(row(&s0).is_some());
    assert_eq!(row(&s0), row(&s1));
}

#[test]
fn a_long_explanation_scrolls_and_says_there_is_more() {
    let mut c = script("Aufgabe.");
    c.explain = (0..80).map(|i| format!("Erklärung Zeile {i}")).collect::<Vec<_>>().join("\n");
    let mut a = with_content(c);
    answer(&mut a, "b: 255\n", vec![]);
    // After the run the explanation is a revealed Tipp in the task panel, scrolled to its start.
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["Ausgabe", "▎ Erklärung Zeile 0"]);
    assert!(!s.contains("Erklärung Zeile 79"));
    for _ in 0..100 {
        a.on_key(Key::TaskDown);
        render(&a, 120, 30);
    }
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["Erklärung Zeile 79"]);
}

#[test]
fn result_shows_script_output_when_it_differs_and_the_explanation() {
    let mut a = with_content(script("Aufgabe."));
    answer(&mut a, "b: 4294967295\n", vec![]);
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["b: 4294967295", "Ausgabe im Skript", "○ anders als im Skript", "b: 255", "Skript", "Das char wird zu int erweitert."]);
}

#[test]
fn result_says_when_the_output_matches_the_script() {
    let mut a = with_content(script("Aufgabe."));
    answer(&mut a, "b: 255  \n\n", vec![]);
    let (s, _) = render(&a, 120, 30);
    wants(&s, &["Ausgabe     ✓ wie im Skript", "Das char wird zu int erweitert."]);
    assert!(!s.contains("Ausgabe im Skript"), "{s}");
}

#[test]
fn empty_script_parts_leave_no_headings() {
    let mut c = script("Aufgabe.");
    c.expected.insert("p.c".into(), String::new());
    c.explain = String::new();
    let mut a = with_content(c);
    answer(&mut a, "b: 255\n", vec![]);
    let (s, _) = render(&a, 120, 30);
    assert!(!s.contains("Skript") && !s.contains("Im Skript"), "{s}");
}

#[test]
fn a_crash_is_said_in_german() {
    let mut a = app();
    answer_with(&mut a, Outcome { run: Some(Ran { code: Some(11 << 8), ..ran("") }), ..Outcome::default() });
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Absturz: Speicherzugriff", "(keine Ausgabe)"]);
}

#[test]
fn a_link_error_names_the_symbol_without_paths() {
    let mut a = app();
    let raw = "C:\\build\\ccX.o:p.c:(.text+0x1a): undefined reference to `foo'\ncollect2: error: ld returned 1 exit status\n";
    answer_with(&mut a, Outcome { raw_error: Some(raw.into()), ..Outcome::default() });
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Verlinkt nicht", "foo"]);
    assert!(!s.contains("C:\\build") && !s.contains("ld returned") && !s.contains("Kompiliert nicht"), "{s}");
}

#[test]
fn a_missing_main_is_said_plainly_with_the_raw_text_dim_below() {
    let mut a = app();
    let raw = "crt0.o: in function `__main': undefined reference to `WinMain'
collect2: error: ld returned 1 exit status
";
    answer_with(&mut a, Outcome { raw_error: Some(raw.into()), explained: Some("Es fehlt die Funktion main".into()), ..Outcome::default() });
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Es fehlt die Funktion main", "WinMain"]);
    assert!(!s.contains("ist nicht definiert"), "{s}");
}

#[test]
fn cut_output_is_counted_and_control_characters_are_visible() {
    let mut a = app();
    answer_with(&mut a, Outcome { run: Some(Ran { omitted: 1200, ..ran("a\u{1b}[0mb\tc\n") }), ..Outcome::default() });
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Zeilen weggelassen"]);
    assert!(!s.contains('\u{1b}'), "no raw escape reaches the terminal");
}

#[test]
fn a_program_that_reads_input_warns_that_its_values_are_random() {
    let src = FakeSource::with(&[("04.07a_x", "p.c", "#include <stdio.h>\nint main(void){int n; scanf(\"%d\", &n); printf(\"%d\\n\", n);}\n")]);
    let mut a = app_on(src, MemContent::default());
    // Enter asks for the input first; the field is on screen with its label.
    a.on_key(Key::Enter);
    let (s, _) = render(&a, 200, 24);
    wants(&s, &["Eingabe für das Programm", "› "]);
    typed(&mut a, "5");
    answer_with(&mut a, Outcome { run: Some(ran("5\n")), ..Outcome::default() });
    let (s, _) = render(&a, 200, 24);
    // What he gave stands above the output.
    wants(&s, &["Eingabe: 5"]);
}

#[test]
fn new_folders_are_counted_in_the_title() {
    let src = files();
    let mut a = app_on(src.clone(), MemContent::default());
    src.put("05.07a_neu", "p.c", "int main(void){}");
    a.rescan();
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["+1 neu"]);
}

#[test]
fn hints_show_in_the_footer() {
    let mut a = app();
    a.on_key(Key::PageUp);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Anfang", "Esc Menü"]);
}

#[test]
fn a_start_note_takes_the_footer_and_leaves_again() {
    let mut a = app();
    a.notify("✓ 87 Aufgabentexte aus content.zip übernommen".into(), 6);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["87 Aufgabentexte aus content.zip übernommen", "Esc Menü"]);
    a.expire_toast_for_test();
    let (s, _) = render(&a, 120, 24);
    assert!(!s.contains("content.zip"), "{s}");
}

#[test]
fn an_empty_main_shows_the_gap_hint_instead_of_a_bare_question() {
    let src = FakeSource::with(&[("04.07a_x", "p.c", "#include <stdio.h>\n\nint main(void)\n{\n    // hier schreiben\n}\n")]);
    let a = app_on(src, MemContent::default());
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Schreiben", "Code · in VS Code bearbeiten"]);
    assert!(!s.contains("Was gibt es aus?"), "a gap is written, not predicted");
}

pub(super) const PI_SRC: &str = "#include <stdio.h>\n\nint main()\n{\n\n\tprintf(\"pi: %.15lf\\n\", pi); // soll: pi: 3.141592653589793\n}";

pub(super) fn pi_app() -> App {
    let content = MemContent::default();
    let task = "Die Konstante entspricht der Bitkombination 0x400921fb54442d18.\n\nc) Geben Sie den Code an, mit dem Sie die Variable pi definieren.";
    content.put("05.06l_pi", "/x", Content { task: task.into(), ..Content::default() });
    app_on(FakeSource::with(&[("05.06l_pi", "p.c", PI_SRC)]), content)
}

/// Regression: a write task used to ask "Was gibt es aus?" and take a prediction. Enter opens
/// the editor at the `soll:` line, typing does nothing, and a save is checked against `soll:`.
#[test]
fn a_write_task_opens_the_editor_and_checks_the_soll_output() {
    let mut a = pi_app();
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Schreiben", "Enter im Editor öffnen", "Geben Sie den Code an"]);
    assert!(!s.contains("Was gibt es aus?"), "{s}");
    let fx = a.on_key(Key::Enter);
    assert!(fx.iter().any(|e| matches!(e, Effect::Edit { line: 6, .. })), "{fx:?}");
    a.on_key(Key::Char('x'));
    assert!(a.input.text.is_empty(), "no prediction field for a write task");

    let save = Change { dir: "05.06l_pi".into(), file: "p.c".into() };
    let job = |fx: Vec<Effect>| {
        fx.into_iter()
            .find_map(|e| match e {
                Effect::Run(j) => Some(j),
                _ => None,
            })
            .expect("saving runs the file")
    };
    let j = job(a.on_changes(std::slice::from_ref(&save), false));
    a.on_outcome(&j, Outcome { run: Some(ran("pi: 3.141592653589793\n")), ..Outcome::default() });
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["✓ wie im Skript", "Ausgabe"]);
    assert_eq!(a.suggested(), crate::schedule::Mark::Done);

    let j = job(a.on_changes(std::slice::from_ref(&save), false));
    a.on_outcome(&j, Outcome { run: Some(ran("pi: 3.14\n")), ..Outcome::default() });
    let (s, _) = render(&a, 120, 40);
    wants(&s, &["Zeile 1, ab Zeichen 9", "Ausgabe im Skript", "pi: 3.141592653589793"]);
    assert_eq!(a.suggested(), crate::schedule::Mark::Open);
}

#[test]
fn long_code_lines_end_in_an_ellipsis() {
    let src = FakeSource::with(&[("04.07a_x", "p.c", &format!("int main(void) {{ /* {} */ }}\n", "x".repeat(200)))]);
    let a = app_on(src, MemContent::default());
    let (s, _) = render(&a, 120, 24);
    assert!(s.contains('…'), "{s}");
}

#[test]
fn the_pane_under_the_pointer_gets_the_wheel() {
    let a = app();
    let (_, hits) = render(&a, 120, 24);
    let (cx, cy) = (hits.code.x + 2, hits.code.y + 2);
    let (px, py) = (hits.panel.x + 2, hits.panel.y + 2);
    assert_eq!(hits.wheel(cx, cy, false), Some(Key::CodeDown));
    assert_eq!(hits.wheel(px, py, true), Some(Key::Up));
    assert_eq!(hits.wheel(0, 0, true), None);
}

#[test]
fn without_any_script_the_panel_says_where_the_task_is() {
    let (s, _) = render(&app_with(MemContent::default()), 120, 24);
    wants(&s, &["Kein Skript geladen"]);
}

#[test]
fn without_a_script_the_panel_names_the_import_when_there_is_one() {
    let mut a = app_with(MemContent::default());
    let (s, _) = render(&a, 120, 24);
    assert!(!s.contains("importieren"), "no importer, no promise: {s}");
    a.set_importer(true);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Kein Skript geladen", "Esc, dann i"]);
    a.on_key(Key::Import);
    let (s, _) = render(&a, 120, 24);
    wants(&s, &["Skript wird importiert"]);
    assert!(!s.contains("Esc, dann i"), "while it runs the hint is the header: {s}");
}

#[test]
fn an_example_without_script_text_says_so() {
    // User report: "bei Kapitel 5 und 6 fehlen fast alle Aufgabenstellungen"; a blank panel looked like a bug.
    let m = MemContent::default();
    m.put_script("# Skript\n");
    let (s, _) = render(&app_with(m), 120, 24);
    wants(&s, &["Zu dieser Aufgabe steht noch kein Text im Skript."]);
    let m = MemContent::default();
    m.put_script("# Skript\n");
    m.put(NAME, "c", Content { task: "  \n".into(), ..Content::default() });
    let (s, _) = render(&app_with(m), 120, 24);
    wants(&s, &["Zu dieser Aufgabe steht noch kein Text im Skript."]);
    let m = MemContent::default();
    m.put_script("# Skript\n");
    m.put(NAME, "c", Content { task: "Was gibt es aus?".into(), ..Content::default() });
    let (s, _) = render(&app_with(m), 120, 24);
    assert!(s.contains("Was gibt es aus?") && !s.contains("kein Text im Skript"), "{s}");
}

#[test]
fn the_old_compiler_hint_stands_above_the_raw_errors() {
    use crate::diag::{Diag, Kind};
    let mut a = app();
    let err = Diag { kind: Kind::Error, file: "bi.c".into(), line: 2, col: 19, message: "expected ';' before 'b'".into(), flag: None };
    let hint = "Dein Compiler (gcc 13) kennt C23 `_BitInt` noch nicht · clang oder gcc ≥ 14 installieren";
    answer_with(&mut a, Outcome { diags: vec![err], hint: Some(hint.into()), ..Outcome::default() });
    let (s, _) = render(&a, 140, 24);
    wants(&s, &["Dein Compiler (gcc 13)", "installieren", "expected"]);
    assert!(s.find("kennt C23").unwrap() < s.find("expected ';'").unwrap(), "{s}");
}
