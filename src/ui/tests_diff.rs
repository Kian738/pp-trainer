//! Soll/Ist on the result screen: the first difference is named and marked, not hunted by eye.

use super::tests::{answer, app_on, files};
use super::*;
use crate::app::{Effect, Key};
use crate::catalog::fake::FakeSource;
use crate::content::Content;
use crate::content::fake::MemContent;
use crate::exec::{Outcome, Ran};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

const W: u16 = 120;
const H: u16 = 30;

/// A write task whose reference is the `soll:` comments of `code`, run with `stdout`.
fn written(code: &str, stdout: &str) -> App {
    let mut a = app_on(FakeSource::with(&[("05.06l_pi", "p.c", code)]), MemContent::default());
    let fx = a.on_key(Key::Run);
    let job = fx
        .into_iter()
        .find_map(|e| match e {
            Effect::Run(j) => Some(j),
            _ => None,
        })
        .expect("→ runs the file");
    let run = Ran { stdout: stdout.into(), code: Some(0), millis: 1, ..Ran::default() };
    a.on_outcome(&job, Outcome { run: Some(run), ..Outcome::default() });
    a
}

fn buffer(a: &App) -> (Buffer, Hits) {
    let mut t = Terminal::new(TestBackend::new(W, H)).unwrap();
    let mut hits = Hits::default();
    t.draw(|f| hits = draw(f, a)).unwrap();
    (t.backend().buffer().clone(), hits)
}

/// Where `needle` starts in the output pane: every (column, row) it appears at.
fn find(b: &Buffer, panel: ratatui::layout::Rect, needle: &str) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    for y in panel.y..panel.bottom() {
        let row: Vec<&str> = (panel.x..panel.right()).map(|x| b[(x, y)].symbol()).collect();
        let text = row.concat();
        if row.iter().all(|s| s.chars().count() == 1) {
            let mut from = 0;
            while let Some(i) = text[from..].find(needle) {
                out.push((panel.x + (text[..from + i].chars().count()) as u16, y));
                from += i + needle.len();
            }
        }
    }
    out
}

fn style_at(b: &Buffer, (x, y): (u16, u16)) -> (Color, bool, bool) {
    let c = &b[(x, y)];
    (c.fg, c.modifier.contains(Modifier::UNDERLINED), c.modifier.contains(Modifier::BOLD))
}

const PI: &str = "int main()\n{\n\tprintf(\"pi: %.15lf\\n\", pi); // soll: pi: 3.141592653589793\n}";

#[test]
fn a_short_output_names_the_character_and_marks_where_the_text_is_missing() {
    let a = written(PI, "pi: 3.14\n");
    let (b, hits) = buffer(&a);
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("Zeile 1, ab Zeichen 9 anders"), "{s}");
    // The reference: green, bold and underlined from the 9th character on, plain before it.
    let [at] = find(&b, hits.output, "pi: 3.141592653589793")[..] else { panic!("one Erwartet row\n{s}") };
    assert_eq!(style_at(&b, (at.0 + 8, at.1)), (Color::Green, true, true));
    assert!(!style_at(&b, (at.0 + 7, at.1)).1, "the characters before are not marked");
    // The output: complete up to the end, then a red bar where the rest should be.
    let [out] = find(&b, hits.output, "pi: 3.14").into_iter().filter(|p| p.1 != at.1).collect::<Vec<_>>()[..] else { panic!("one output row\n{s}") };
    assert_eq!(b[(out.0 + 8, out.1)].symbol(), "▏");
    assert_eq!(style_at(&b, (out.0 + 8, out.1)), (Color::Red, true, true));
}

#[test]
fn a_wrong_character_is_red_in_the_output_and_green_in_the_reference() {
    let a = written(PI, "pi: 3.15\n");
    let (b, hits) = buffer(&a);
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("Zeile 1, ab Zeichen 8 anders"), "{s}");
    let [want] = find(&b, hits.output, "pi: 3.141592653589793")[..] else { panic!("{s}") };
    assert_eq!(style_at(&b, (want.0 + 7, want.1)), (Color::Green, true, true));
    let [got] = find(&b, hits.output, "pi: 3.15")[..] else { panic!("{s}") };
    assert_eq!(style_at(&b, (got.0 + 7, got.1)), (Color::Red, true, true));
    assert!(!style_at(&b, (got.0 + 6, got.1)).1);
}

const TWO: &str = "int main()\n{\n\tputs(\"a\"); // soll: a\n\tputs(\"b\"); // soll: b\n}";

#[test]
fn a_missing_line_is_named_and_the_reference_line_is_marked() {
    let a = written(TWO, "a\n");
    let (b, hits) = buffer(&a);
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("Zeile 2 fehlt"), "{s}");
    // The reference's second line "b" is marked whole.
    assert!(find(&b, hits.output, "b").iter().any(|&p| style_at(&b, p) == (Color::Green, true, true)), "{s}");
}

#[test]
fn an_extra_line_is_named_and_marked_in_the_output() {
    let a = written(TWO, "a\nb\nzu viel\n");
    let (b, hits) = buffer(&a);
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("Zeile 3 zu viel"), "{s}");
    // Once in the header (plain), once in the output (marked whole).
    assert!(find(&b, hits.output, "zu viel").iter().any(|&p| style_at(&b, p) == (Color::Red, true, true)), "{s}");
}

#[test]
fn spacing_only_is_said_in_one_dim_line() {
    let a = written(PI, "pi:  3.141592653589793\n");
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("nur Leerzeichen anders") && s.contains("Zeile 1, ab Zeichen 5 anders"), "{s}");
    let a = written(PI, "pi: 3.14\n");
    let (s, _) = super::tests::render(&a, W, H);
    assert!(!s.contains("nur Leerzeichen"), "{s}");
}

#[test]
fn umlauts_are_cut_on_char_boundaries() {
    let code = "int main()\n{\n\tputs(\"x\"); // soll: Größe: 5\n}";
    let a = written(code, "Grösse: 5\n");
    let (b, hits) = buffer(&a);
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("Zeile 1, ab Zeichen 4"), "{s}");
    let [want] = find(&b, hits.output, "Größe: 5")[..] else { panic!("{s}") };
    assert_eq!(style_at(&b, (want.0 + 3, want.1)), (Color::Green, true, true));
    assert!(!style_at(&b, (want.0 + 2, want.1)).1);
    let [got] = find(&b, hits.output, "Grösse: 5")[..] else { panic!("{s}") };
    assert_eq!(style_at(&b, (got.0 + 3, got.1)), (Color::Red, true, true));
}

#[test]
fn a_matching_write_task_has_no_marks() {
    let a = written(PI, "pi: 3.141592653589793\n");
    let (s, _) = super::tests::render(&a, W, H);
    assert!(s.contains("✓ wie im Skript") && !s.contains("anders"), "{s}");
}

/// A predict task: the dim "Ausgabe im Skript" block marks where the script's output starts to differ.
#[test]
fn the_script_block_of_a_predict_task_marks_the_first_difference() {
    let m = MemContent::default();
    let mut c = Content::default();
    c.expected.insert("p.c".into(), "b: 255".into());
    m.put("04.06i_integer_promotion", "c", c);
    let mut a = app_on(files(), m);
    answer(&mut a, "b: 256\n", vec![]);
    let (b, hits) = buffer(&a);
    let (s, _) = super::tests::render(&a, W, H);
    let head = find(&b, hits.output, "Ausgabe im Skript")[0];
    let want = (hits.output.x + (head.0 - hits.output.x), head.1 + 1);
    assert_eq!(b[(want.0, want.1)].symbol(), "b");
    assert_eq!(style_at(&b, (want.0 + 5, want.1)), (Color::Green, true, true), "{s}");
    assert!(!style_at(&b, (want.0 + 4, want.1)).1);
    assert!(!s.contains("ab Zeichen"), "a predict task shows no write header\n{s}");
}
