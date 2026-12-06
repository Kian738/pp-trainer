//! The guard for every screen at the sizes a real window has: no text on a border, the prompt
//! never pushed out, and below the smallest size only the "too small" message.

use super::tests::*;
use crate::app::tests_reader::{reader_app, shot};
use crate::app::{App, Change, Effect, Key};
use crate::content::fake::MemContent;
use crate::content::{Before, Content};
use crate::exec::Outcome;

const SIZES: [(u16, u16); 4] = [(56, 16), (60, 20), (80, 24), (110, 32)];

fn menu(mut a: App) -> App {
    a.on_key(Key::Menu);
    a
}

fn list(mut a: App) -> App {
    a.on_key(Key::List);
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

fn predict_result() -> App {
    let mut a = app();
    typed(&mut a, "b: 255");
    answer(&mut a, "b: 4294967295\n", vec![]);
    a
}

fn done() -> App {
    let mut a = app();
    a.advance();
    a.advance();
    a
}

/// A task with a script, a "davor" line and enough text to scroll.
fn task_with_davor() -> App {
    let text = (0..12).map(|i| format!("Absatz {i}: ein Satz, der in der Aufgabe steht und umbrochen wird."));
    let task = text.collect::<Vec<_>>().join("\n\n");
    let m = MemContent::default();
    m.put(
        "04.06i_integer_promotion",
        "c",
        Content { section: "4.5 Erste".into(), page: 88, task, before: Some(Before { from: "3.3".into(), to: "4.4".into(), line: 42 }), ..Content::default() },
    );
    m.put_script("# Skript\n");
    app_on(files(), m)
}

fn reader_search() -> App {
    let mut a = reader_app();
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    a.on_key(Key::Char('/'));
    typed(&mut a, "main");
    a
}

fn reader_sections() -> App {
    let mut a = reader_app();
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    a.on_key(Key::List);
    a
}

/// A box is `╭ … ╮` over `╰ … ╯`. Its two sides hold no letters, and its top and bottom rows no
/// letter next to a corner: a title sits between bars. A box an overlay covers in part has no four corners and is skipped.
fn border_faults(s: &str, only: Option<&str>) -> Vec<String> {
    let g: Vec<Vec<char>> = s.lines().map(|l| l.chars().collect()).collect();
    let at = |x: usize, y: usize| g.get(y).and_then(|r| r.get(x)).copied().unwrap_or(' ');
    let letter = |c: char| c.is_alphanumeric();
    let mut faults = vec![];
    for (y0, row) in g.iter().enumerate() {
        for (x0, &c) in row.iter().enumerate() {
            if c != '╭' {
                continue;
            }
            // A box that an overlay covers in part has no four corners: only whole boxes count.
            let Some(x1) = (x0 + 1..row.len()).find(|&x| row[x] == '╮') else { continue };
            let Some(y1) = (y0 + 1..g.len()).find(|&y| at(x0, y) == '╰') else { continue };
            if at(x1, y1) != '╯' {
                continue;
            }
            // Under an overlay only the overlay's own box is whole; the others are covered in part.
            if only.is_some_and(|t| !row[x0..x1].iter().collect::<String>().contains(t)) {
                continue;
            }
            for y in y0 + 1..y1 {
                for x in [x0, x1] {
                    if letter(at(x, y)) {
                        faults.push(format!("letter {:?} on the side of the box at {x0},{y0} (row {y})", at(x, y)));
                    }
                }
            }
            for y in [y0, y1] {
                for x in [x0 + 1, x1 - 1] {
                    if letter(at(x, y)) {
                        faults.push(format!("letter {:?} next to a corner of the box at {x0},{y0} (row {y})", at(x, y)));
                    }
                }
            }
        }
    }
    faults
}

#[test]
fn no_screen_has_text_on_a_border_at_any_size() {
    let typed_app = {
        let mut a = app();
        typed(&mut a, "b: 255");
        a
    };
    let screens: Vec<(&str, App, Option<&str>)> = vec![
        ("predict", app(), None),
        ("predict with text", typed_app, None),
        ("result", predict_result(), None),
        ("write", pi_app(), None),
        ("write result", write_result(), None),
        ("menu", menu(app()), Some("Menü")),
        ("menu on a write result", menu(write_result()), Some("Menü")),
        ("list", list(app()), Some("Beispiele")),
        ("done", done(), None),
        ("done menu", menu(done()), Some("Menü")),
        ("task with davor", task_with_davor(), None),
        ("reader", reader_app(), None),
        ("reader search", reader_search(), None),
        ("reader sections", reader_sections(), Some("Abschnitte")),
    ];
    for (name, a, only) in &screens {
        for (w, h) in SIZES {
            let (s, _) = shot(a, w, h);
            let faults = border_faults(&s, *only);
            assert!(faults.is_empty(), "{name} at {w}x{h}: {faults:?}
{s}");
        }
    }
}

#[test]
fn the_prompt_is_visible_in_predict_at_every_size() {
    let long = "ein sehr langer Tipp der nicht in die Zeile passt und weiter geht und weiter";
    for text in ["", "b: 255", long] {
        let mut a = app();
        typed(&mut a, text);
        for (w, h) in SIZES {
            let (s, _) = render(&a, w, h);
            assert!(s.contains("› "), "no prompt at {w}x{h} with {text:?}\n{s}");
        }
    }
}

#[test]
fn the_task_opens_at_its_top_and_its_end_sits_above_the_prompt() {
    let mut a = task_with_davor();
    let (s, _) = render(&a, 80, 24);
    assert!(s.contains("› ") && s.contains("davor im Skript") && s.contains("Absatz 0") && s.contains("↓ mehr"), "{s}");
    assert!(!s.contains("Absatz 11"), "{s}");
    task_to_end(&mut a, 80, 24);
    let (s, _) = render(&a, 80, 24);
    let l: Vec<&str> = s.lines().collect();
    let prompt = l.iter().position(|x| x.contains("› ")).unwrap();
    assert!(l[..prompt].iter().any(|x| x.contains("Absatz 11")), "{s}");
}

#[test]
fn below_the_smallest_size_only_the_message_shows_and_esc_opens_nothing() {
    let mut a = app();
    for (w, h) in [(55, 16), (56, 15), (40, 12), (20, 6)] {
        let (s, hits) = render(&a, w, h);
        assert!(hits.buttons.is_empty() && !s.contains("Esc Menü"), "{w}x{h}\n{s}");
        if w >= 33 {
            assert!(s.contains("Fenster zu klein – größer ziehen") || s.contains("Fenster zu klein"), "{w}x{h}\n{s}");
        }
        a.on_key(Key::Menu);
        assert!(!a.menu, "Esc opens nothing at {w}x{h}");
    }
    let (s, _) = render(&a, 56, 16);
    assert!(s.contains("Esc Menü"), "at the smallest size the screen is back\n{s}");
    a.on_key(Key::Menu);
    assert!(a.menu);
}

#[test]
fn the_menu_keeps_its_actions_and_drops_the_help_when_it_is_low() {
    let a = menu(write_result());
    let (s, _) = render(&a, 56, 16);
    assert!(s.contains("Beenden") && s.contains("Esc oder Klick schließt"), "{s}");
    assert!(!s.contains("So geht's") && !s.contains("Tasten"), "{s}");
    let (s, _) = render(&a, 80, 24);
    assert!(s.contains("Tasten"), "{s}");
    let (s, _) = render(&a, 110, 40);
    assert!(s.contains("So geht's"), "{s}");
}

#[test]
fn a_menu_has_one_bottom_border_and_no_hint_outside_it() {
    let a = menu(app());
    for (w, h) in SIZES {
        let (s, hits) = render(&a, w, h);
        let l: Vec<Vec<char>> = s.lines().map(|x| x.chars().collect()).collect();
        let m = hits.menu;
        let row = |y: u16| -> String { l[y as usize][m.x as usize..m.right() as usize].iter().collect() };
        assert!(row(m.bottom() - 1).starts_with('╰'), "{w}x{h}
{s}");
        if m.bottom() < h {
            assert!(row(m.bottom()).trim().is_empty(), "a second border under the box at {w}x{h}
{s}");
        }
        assert_eq!(s.matches("schließt").count(), 1, "the way out is said once, inside the box: {w}x{h}
{s}");
    }
}

#[test]
fn the_task_panel_has_no_empty_row_under_the_davor_marker() {
    for (w, h) in [(56, 16), (60, 20), (80, 24)] {
        let mut a = task_with_davor();
        task_to_end(&mut a, w, h);
        let (s, _) = render(&a, w, h);
        let l: Vec<&str> = s.lines().collect();
        let i = l.iter().position(|x| x.contains("Absätze davor") || x.contains("Absatz davor")).unwrap_or_else(|| panic!("no marker at {w}x{h}
{s}"));
        let right: String = l[i + 1].rsplit('│').nth(1).unwrap_or("").trim().to_string();
        assert!(!right.is_empty(), "an empty row under the marker at {w}x{h}
{s}");
    }
}

#[test]
fn the_task_panel_opens_with_the_davor_line_in_its_first_text_row() {
    for (w, h) in [(56, 16), (60, 20), (80, 24), (110, 32)] {
        let (s, _) = render(&task_with_davor(), w, h);
        let l: Vec<&str> = s.lines().collect();
        let i = l.iter().position(|x| x.contains("davor im Skript")).unwrap_or_else(|| panic!("no davor line at {w}x{h}
{s}"));
        assert!(l[i - 1].contains("4.5 Erste"), "the sticky header is right above it at {w}x{h}
{s}");
        // (Up to 60x20 the task has two text rows at most, which are for the text.)
        assert!(h < 24 || s.contains("↓ mehr"), "text below says so at {w}x{h}
{s}");
    }
}

#[test]
fn the_kind_is_whole_in_the_list_at_every_size() {
    let a = list(app());
    for (w, h) in SIZES {
        let (s, _) = render(&a, w, h);
        assert!(s.contains("Vorhersagen") || s.contains("Schreiben"), "{w}x{h}\n{s}");
        assert!(!s.contains("V…") && !s.contains("S…"), "{w}x{h}\n{s}");
    }
}

#[test]
fn a_section_list_of_few_rows_is_a_short_cleared_box() {
    let a = reader_sections();
    let (s, hits) = shot(&a, 110, 32);
    assert!(hits.list.height >= 8 && hits.list.height <= 28, "{:?}", hits.list);
    let l: Vec<Vec<char>> = s.lines().map(|x| x.chars().collect()).collect();
    let r = hits.list;
    for y in r.y.saturating_sub(1)..(r.bottom() + 1).min(32) {
        for x in [r.x.saturating_sub(1), r.right()] {
            if (x as usize) < l[y as usize].len() {
                assert_eq!(l[y as usize][x as usize], ' ', "reader text beside the box at {x},{y}\n{s}");
            }
        }
    }
}

/// Under an overlay nothing of the screen below shows: outside the box no letter is left in any
/// row but the header rows (two on the main screen, one in the reader).
#[test]
fn an_overlay_clears_everything_below_the_header_but_its_own_box() {
    let cases: [(&str, App, u16, bool); 3] = [("menu", menu(app()), 2, false), ("list", list(app()), 2, true), ("sections", reader_sections(), 1, true)];
    for (name, a, header, list) in &cases {
        for (w, h) in [(110, 32), (56, 16)] {
            let (s, hits) = shot(a, w, h);
            let r = if *list { hits.list } else { hits.menu };
            assert!(r.width > 0 && r.height > 0, "no box for the {name} at {w}x{h}
{s}");
            for (y, row) in s.lines().enumerate().skip(*header as usize) {
                for (x, c) in row.chars().enumerate() {
                    let inside = (x as u16) >= r.x && (x as u16) < r.right() && (y as u16) >= r.y && (y as u16) < r.bottom();
                    assert!(inside || !c.is_alphanumeric(), "{c:?} outside the {name} box at {x},{y} ({w}x{h})
{s}");
                }
            }
        }
    }
}

fn six_files() -> App {
    let src = crate::catalog::fake::FakeSource::with(&[
        ("04.06i_x", "p1.c", "int main(void)
{
}
"),
        ("04.06i_x", "p2.c", "int main(void)
{
}
"),
        ("04.06i_x", "p3.c", "int main(void)
{
}
"),
        ("04.06i_x", "p4.c", "int main(void)
{
}
"),
        ("04.06i_x", "p5.c", "int main(void)
{
}
"),
        ("04.06i_x", "p6.c", "int main(void)
{
}
"),
    ]);
    app_on(src, MemContent::default())
}

fn title_row(s: &str) -> String {
    s.lines().find(|l| l.starts_with("╭ Code")).unwrap_or_default().to_string()
}

#[test]
fn tabs_that_do_not_fit_end_in_a_count_and_the_current_one_stays_in_view() {
    let mut a = six_files();
    let (s, _) = render(&a, 56, 16);
    let t = title_row(&s);
    assert!(t.contains("p1.c") && t.contains("+") && !t.contains("p6.c"), "{t}");
    for _ in 0..5 {
        a.on_key(Key::Tab);
    }
    assert_eq!(a.file_name(), Some("p6.c"));
    for (w, h) in SIZES {
        let (s, _) = render(&a, w, h);
        assert!(title_row(&s).contains("p6.c"), "the current tab is in view at {w}x{h}: {}", title_row(&s));
    }
    let (s, _) = render(&a, 110, 32);
    assert!(!title_row(&s).contains('+') || !title_row(&s).contains("+0"), "{}", title_row(&s));
}

#[test]
fn a_write_task_is_not_called_read_only_and_a_predict_task_is() {
    let (s, _) = render(&pi_app(), 110, 32);
    assert!(s.contains("Code · in VS Code bearbeiten") && !s.contains("nur lesen"), "{s}");
    let (s, _) = render(&pi_app(), 56, 16);
    assert!(s.contains("Code") && !s.contains("nur lesen"), "{s}");
    let (s, _) = render(&app(), 110, 32);
    assert!(s.contains("Code · nur lesen"), "{s}");
}
