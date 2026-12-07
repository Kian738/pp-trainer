//! "Zahl ziehen": drag a number of the code after the run, see the output of that variant.

use super::*;
use crate::catalog::fake::FakeSource;
use crate::content::fake::MemContent;
use crate::exec::Ran;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use crate::ui::{self, Hits};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

const CODE: &str = "int main(void)\n{\n\tint a = 5;\n\tint b = 0x10;\n\tprintf(\"%d 7\\n\", a); // 9\n}\n";
const NAME: &str = "04.06i_x";

fn make(src: FakeSource) -> (App, MemStore) {
    let store = MemStore::default();
    let day = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    let app = App::new(Box::new(src), Box::new(MemContent::default()), Box::new(store.clone()), Box::new(MemMarker::default()), day).unwrap();
    (app, store)
}

fn out(s: &str) -> Outcome {
    Outcome { run: Some(Ran { stdout: s.into(), code: Some(0), ..Ran::default() }), ..Outcome::default() }
}

fn runs(fx: Vec<Effect>) -> Vec<Effect> {
    fx.into_iter().filter(|e| !matches!(e, Effect::Prebuild(_))).collect()
}

/// A predict task with its real result on screen.
fn on_result_of(code: &str) -> (App, MemStore) {
    let (mut a, store) = make(FakeSource::with(&[(NAME, "p.c", code)]));
    let fx = runs(a.on_key(Key::Enter));
    let [Effect::Run(job)] = fx.as_slice() else { panic!("{fx:?}") };
    a.on_outcome(&job.clone(), out("5 7\n"));
    assert_eq!(a.phase, Phase::Result);
    (a, store)
}

fn on_result() -> (App, MemStore) {
    on_result_of(CODE)
}

fn buffer(a: &App) -> (ratatui::buffer::Buffer, Hits) {
    let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
    let mut hits = Hits::default();
    t.draw(|f| hits = ui::draw(f, a)).unwrap();
    (t.backend().buffer().clone(), hits)
}

fn render(a: &App) -> (String, Hits) {
    let (buf, hits) = buffer(a);
    let s = (0..30).map(|y| (0..120).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n");
    (s, hits)
}

/// Grabs the first number (the 5) and returns its column.
fn grab(a: &mut App) -> u16 {
    let (_, hits) = render(a);
    let (r, i) = hits.numbers[0];
    assert_eq!(hits.spot(r.x, r.y), Some(Hover::Number(i)));
    a.on_click(hits.spot(r.x, r.y));
    r.x
}

fn variant_run(fx: Vec<Effect>) -> (Job, String) {
    let fx = runs(fx);
    let [Effect::RunVariant { job, code }] = fx.as_slice() else { panic!("{fx:?}") };
    (job.clone(), code.clone())
}

#[test]
fn only_decimal_integers_of_a_predict_result_can_be_grabbed() {
    let (a, _) = on_result();
    let (s, hits) = render(&a);
    // 5 on line 3; 0x10, the 7 inside the string and the 9 in the comment are not numbers to grab.
    assert_eq!(hits.numbers.len(), 1, "{s}");
    let n = a.metrics.borrow().numbers[0].clone();
    assert_eq!((n.line, n.nth, n.value, n.rect.width), (2, 0, 5, 1));
    // Before the run, and in a write task, nothing.
    let (before, _) = make(FakeSource::with(&[(NAME, "p.c", CODE)]));
    assert!(render(&before).1.numbers.is_empty());
    let gap = "int main(void){ int a = 5; // ToDo: Hier ergänzen\n}\n";
    let (mut w, _) = make(FakeSource::with(&[(NAME, "p.c", gap)]));
    assert!(w.is_write());
    w.phase = Phase::Result;
    assert!(render(&w).1.numbers.is_empty());
}

#[test]
fn hover_underlines_the_number_and_hints_in_the_output_title() {
    let (mut a, _) = on_result();
    let (s, hits) = render(&a);
    assert!(!s.contains("Zahl ziehen"));
    let (r, i) = hits.numbers[0];
    a.on_hover(Some(Hover::Number(i)));
    let (buf, _) = buffer(&a);
    assert!(buf[(r.x, r.y)].modifier.contains(ratatui::style::Modifier::UNDERLINED));
    assert!(render(&a).0.contains("Zahl ziehen"));
}

#[test]
fn dragging_changes_the_code_live_and_release_starts_exactly_one_run() {
    let (mut a, store) = on_result();
    let saves = *store.saves.borrow();
    let x = grab(&mut a);
    assert!(a.number_held());
    assert!(a.number_drag_to(x + 3));
    assert!(a.code.contains("int a = 7;"), "{}", a.code);
    assert!(render(&a).0.contains("mit 7 statt 5"), "live label");
    assert!(!a.number_drag_to(x + 3), "same value: nothing to draw");
    let (job, code) = variant_run(a.end_number_drag());
    assert!(code.contains("int a = 7;") && code.contains("0x10"));
    assert_eq!(job.file, "p.c");
    assert!(!a.number_held());
    assert!(a.end_number_drag().is_empty(), "no second run");
    assert!(render(&a).0.contains("läuft"));
    assert_eq!(*store.saves.borrow(), saves, "nothing saved");
}

#[test]
fn the_detent_keeps_the_original_for_one_column_either_way() {
    let (mut a, _) = on_result();
    let x = grab(&mut a);
    assert!(!a.number_drag_to(x + 1));
    assert!(!a.number_drag_to(x - 1));
    assert!(a.code.contains("int a = 5;"));
    assert!(a.end_number_drag().is_empty());
    assert!(a.variant.is_none());
    // Out and back to the original: the real result again.
    let x = grab(&mut a);
    a.number_drag_to(x + 3);
    assert!(a.number_drag_to(x));
    assert!(a.end_number_drag().is_empty());
    assert!(a.variant.is_none() && a.code == CODE);
}

#[test]
fn negative_values_are_bracketed_and_the_range_is_limited() {
    let (mut a, _) = on_result_of("int a = 3 - 5;\n");
    let x = grab(&mut a);
    // Columns cannot go below 0: take hold far right and move to the left edge.
    a.variant.as_mut().unwrap().start_col = x + 20;
    a.number_drag_to(x);
    assert!(a.code.contains("3 - 5") || a.code.contains("(-"), "{}", a.code);
    let (mut b, _) = on_result_of("int a = 4;\n");
    let x = grab(&mut b);
    b.variant.as_mut().unwrap().start_col = x + 10;
    b.number_drag_to(x);
    assert_eq!(b.code, "int a = (-5);\n");
    let (mut c, _) = on_result_of("int a = 999998;
");
    let x = grab(&mut c);
    c.number_drag_to(x + 9);
    assert_eq!(c.variant.as_ref().unwrap().to, super::variant::LIMIT);
}

#[test]
fn the_variant_output_replaces_the_result_without_touching_the_grade() {
    let (mut a, store) = on_result();
    let cards = a.state.cards.clone();
    let runs_before = a.marker.runs;
    let x = grab(&mut a);
    a.number_drag_to(x + 3);
    let (job, _) = variant_run(a.end_number_drag());
    a.on_outcome(&job, out("7 7\n"));
    let (s, _) = render(&a);
    assert!(s.contains("mit 7 statt 5") && s.contains("7 7"), "{s}");
    assert!(!s.contains("läuft"));
    assert_eq!(a.result().unwrap().outcome.run.as_ref().unwrap().stdout, "5 7\n", "the real result stays");
    assert_eq!((a.state.cards.clone(), a.marker.runs, a.phase), (cards, runs_before, Phase::Result));
    assert!(store.saved.borrow().as_ref().is_none_or(|s| s.cards.is_empty()));
}

#[test]
fn a_compile_error_of_a_variant_is_shown_like_a_normal_one() {
    let (mut a, _) = on_result();
    let x = grab(&mut a);
    a.number_drag_to(x + 3);
    let (job, _) = variant_run(a.end_number_drag());
    a.on_outcome(&job, Outcome { problem: Some("gcc kaputt".into()), ..Outcome::default() });
    let (s, _) = render(&a);
    assert!(s.contains("Ging nicht") && s.contains("mit 7 statt 5"), "{s}");
}

#[test]
fn a_superseded_run_is_ignored() {
    let (mut a, _) = on_result();
    let x = grab(&mut a);
    a.number_drag_to(x + 3);
    let (old, _) = variant_run(a.end_number_drag());
    // A new drag of the same number before the first run answered.
    let x = grab(&mut a);
    a.number_drag_to(x + 4);
    let (new, code) = variant_run(a.end_number_drag());
    assert!(code.contains("int a = 11;"), "{code}");
    assert_ne!(old.id, new.id);
    a.on_outcome(&old, out("old\n"));
    assert!(a.variant.as_ref().unwrap().outcome.is_none() && a.variant.as_ref().unwrap().running());
    a.on_outcome(&new, out("new\n"));
    assert!(render(&a).0.contains("new"));
}

#[test]
fn leaving_and_undo_bring_the_original_code_back() {
    let (mut a, _) = on_result();
    let x = grab(&mut a);
    a.number_drag_to(x + 3);
    a.end_number_drag();
    assert!(a.variant.is_some());
    a.on_key(Key::Undo);
    assert!(a.variant.is_none() && a.code == CODE);

    let x = grab(&mut a);
    a.number_drag_to(x + 3);
    a.end_number_drag();
    a.goto(0);
    assert!(a.variant.is_none() && a.code == CODE);
    assert!(a.state.places.values().all(|p| !p.input.contains("int a = 7")), "a place never holds a variant");

    // A key that only scrolls keeps it; any other drops it.
    let (mut b, _) = on_result();
    let x = grab(&mut b);
    b.number_drag_to(x + 3);
    b.end_number_drag();
    b.on_key(Key::CodeDown);
    assert!(b.variant.is_some());
    b.on_key(Key::Restart);
    assert!(b.variant.is_none() && b.code == CODE && b.phase == Phase::Predict);
}

#[test]
fn grabbing_another_number_puts_the_first_back() {
    let (mut a, _) = on_result_of("int a = 5, b = 8;\n");
    let (_, hits) = render(&a);
    let (first, second) = (hits.numbers[0].0, hits.numbers[1].0);
    a.on_click(hits.spot(first.x, first.y));
    a.number_drag_to(first.x + 6);
    a.end_number_drag();
    assert!(a.code.contains("a = 10, b = 8"), "{}", a.code);
    let (_, hits) = render(&a);
    let r = hits.numbers[1].0;
    assert_eq!(r.x, second.x + 1, "the second number moved right with the longer first one");
    a.on_click(hits.spot(r.x, r.y));
    assert_eq!(a.code, "int a = 5, b = 8;\n");
    a.number_drag_to(r.x + 3);
    assert_eq!(a.code, "int a = 5, b = 10;\n");
}

/// Without a mouse: Strg+→ picks the 5, + makes it 6 in the code, Enter runs it, Strg+Z goes back.
#[test]
fn a_number_is_picked_changed_and_run_with_the_keyboard() {
    let (mut a, _) = on_result();
    render(&a);
    assert!(a.on_key(Key::WordRight).is_empty());
    assert!(render(&a).0.contains("5 gewählt"));
    a.on_key(Key::Char('+'));
    assert!(a.code.contains("int a = 6;"), "{}", a.code);
    assert!(render(&a).0.contains("Enter führt aus"));
    let fx = runs(a.on_key(Key::Enter));
    assert!(matches!(fx.as_slice(), [Effect::RunVariant { code, .. }] if code.contains("int a = 6;")), "{fx:?}");
    assert_eq!(a.phase, Phase::Result, "Enter ran the variant, it did not go on");
    a.on_key(Key::Undo);
    assert!(a.variant.is_none() && a.code.contains("int a = 5;"));
}

/// User report: dragging a 1 to the left jumped straight to -1, the 0 was unreachable.
#[test]
fn every_value_next_to_the_original_is_reachable_past_the_detent() {
    let (mut a, _) = on_result_of("int a = 1;\n");
    let x = grab(&mut a);
    a.variant.as_mut().unwrap().start_col = x + 5;
    let seen: Vec<i64> = (0..5u16).rev().map(|d| {
        a.number_drag_to(x + d);
        a.variant.as_ref().unwrap().to
    }).collect();
    assert_eq!(seen, vec![1, 0, -1, -2, -3]);
    let mut seen = Vec::new();
    for d in 5..9u16 {
        a.number_drag_to(x + d);
        seen.push(a.variant.as_ref().unwrap().to);
    }
    assert_eq!(seen, vec![1, 1, 2, 3]);
}
