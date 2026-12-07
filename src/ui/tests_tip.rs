//! The Tipp of a write task: a dim row at the end of the task text reveals one stage per click.

use super::tests::{app_on, render};
use super::*;
use crate::app::{Effect, Key};
use crate::exec::Outcome;
use crate::catalog::fake::FakeSource;
use crate::content::Content;
use crate::content::fake::MemContent;
use crate::tips::Stage;

const GAP: &str = "printf(\"ß: %s\n\", \"ToDo: Hier Hex-Werte einfügen\");";
const SOLL: &str = "int main()\n{\n\tputs(\"a\"); // soll: a\n}";
const NAME: &str = "05.06m_ß";
const OTHER: &str = "05.06n_zwei";

fn content(expected: Option<&str>, explain: &str, task: &str) -> Content {
    let mut c = Content { task: task.into(), explain: explain.into(), ..Content::default() };
    if let Some(e) = expected {
        c.expected.insert("p.c".into(), e.into());
    }
    c
}

fn write_app(code: &str, c: Content) -> App {
    let m = MemContent::default();
    m.put(NAME, "c", c);
    app_on(FakeSource::with(&[(NAME, "p.c", code), (OTHER, "p.c", GAP)]), m)
}

fn click_row(a: &mut App) {
    let (_, hits) = render(a, 120, 30);
    let [(r, _)] = hits.actions.as_slice() else { panic!("one clickable row: {:?}", hits.actions) };
    a.on_click(hits.spot(r.x + 2, r.y));
}

#[test]
fn the_stages_that_exist_depend_on_the_example() {
    let both = write_app(GAP, content(Some("ß: 3c"), "Hex ist Basis 16.", "Schreibe."));
    assert_eq!(both.tip_stages(), [Stage::Output("ß: 3c".into()), Stage::Script("Hex ist Basis 16.".into())]);
    let expected_only = write_app(GAP, content(Some("ß: 3c"), "", "Schreibe."));
    assert_eq!(expected_only.tip_stages(), [Stage::Output("ß: 3c".into())]);
    let soll = write_app(SOLL, content(Some("a"), "Erklärung.", "Schreibe."));
    assert_eq!(soll.tip_stages(), [Stage::Script("Erklärung.".into())], "the soll comment is in his code already");
    let none = write_app(GAP, content(None, "", "Schreibe."));
    assert!(none.tip_stages().is_empty());
}

#[test]
fn the_row_counts_the_stages_that_exist_and_a_predict_task_has_none() {
    let a = write_app(GAP, content(Some("ß: 3c"), "Hex ist Basis 16.", "Schreibe."));
    let (s, hits) = render(&a, 120, 30);
    assert!(s.contains("Tipp 1 von 2 ›"), "{s}");
    assert!(!s.contains("So soll die Ausgabe"), "nothing is revealed yet");
    assert_eq!(hits.actions.len(), 1);
    let one = write_app(GAP, content(Some("ß: 3c"), "", "Schreibe."));
    assert!(render(&one, 120, 30).0.contains("Tipp 1 von 1 ›"));
    let none = write_app(GAP, content(None, "", "Schreibe."));
    assert!(!render(&none, 120, 30).0.contains("Tipp 1"));
    // A predict task: the tip would spoil the prediction.
    let m = MemContent::default();
    m.put("04.06i_integer_promotion", "c", content(Some("b: 255"), "Erklärung.", "Was steht da?"));
    let predict = app_on(super::tests::files(), m);
    let (s, hits) = render(&predict, 120, 30);
    assert!(!s.contains("Tipp 1") && hits.actions.is_empty(), "{s}");
    assert!(predict.tip_stages().is_empty() && !predict.tip_available());
}

#[test]
fn each_click_reveals_the_next_stage_and_the_row_goes_after_the_last() {
    let mut a = write_app(GAP, content(Some("ß: 3c"), "Hex ist **Basis 16**.", "Schreibe."));
    click_row(&mut a);
    let (s, _) = render(&a, 120, 30);
    assert!(s.contains("So soll die Ausgabe aussehen:") && s.contains("ß: 3c"), "{s}");
    assert!(s.contains("Tipp 2 von 2 ›") && !s.contains("Aus dem Skript"), "{s}");
    click_row(&mut a);
    let (s, hits) = render(&a, 120, 30);
    let (out, script) = (s.find("So soll die Ausgabe").unwrap(), s.find("Basis 16").unwrap());
    assert!(out < script, "in order\n{s}");
    assert!(!s.contains("Aus dem Skript"), "no title above the explanation\n{s}");
    assert!(s.contains("Basis 16"), "the explanation is rendered as task text\n{s}");
    assert!(!s.contains("Tipp 2 von 2") && !s.contains("Tipp 1") && hits.actions.is_empty(), "no row after the last stage\n{s}");
}

#[test]
fn a_new_stage_is_scrolled_to_the_top_of_a_long_task() {
    let long = (0..40).map(|i| format!("Absatz {i}")).collect::<Vec<_>>().join("\n\n");
    let mut a = write_app(GAP, content(Some("ß: 3c"), "", &long));
    a.task_off = Some(0);
    let (s, _) = render(&a, 120, 24);
    assert!(!s.contains("So soll die Ausgabe"));
    a.on_key(Key::Tip);
    let (s, _) = render(&a, 120, 24);
    assert!(s.contains("So soll die Ausgabe aussehen:") && s.contains("ß: 3c"), "the stage is on screen\n{s}");
    assert!(a.metrics.borrow().tip_off.is_some());
    // The next event makes the jump the panel's scroll position.
    a.on_key(Key::Down);
    assert!(a.task_off.is_some() && a.tip_jump.is_none());
    let (s, _) = render(&a, 120, 24);
    assert!(s.contains("So soll die Ausgabe aussehen:"), "{s}");
}

#[test]
fn a_new_example_starts_without_revealed_stages() {
    let mut a = write_app(GAP, content(Some("ß: 3c"), "Erklärung.", "Schreibe."));
    a.on_key(Key::Tip);
    assert_eq!(a.tips_shown, 1);
    a.goto(1);
    assert_eq!(a.tips_shown, 0);
    a.goto(0);
    let (s, _) = render(&a, 120, 30);
    assert!(s.contains("Tipp 1 von 2 ›") && !s.contains("So soll die Ausgabe"), "{s}");
}

#[test]
fn the_menu_has_a_tipp_entry_only_while_a_stage_remains_and_it_closes_the_menu() {
    let mut a = write_app(GAP, content(Some("ß: 3c"), "", "Schreibe."));
    a.on_key(Key::Menu);
    let (s, hits) = render(&a, 120, 40);
    assert!(s.contains("t  Tipp"), "{s}");
    assert!(hits.menu_rows.iter().any(|(_, k)| *k == Key::Tip));
    a.on_key(Key::Char('t'));
    assert!(!a.menu, "the menu closes");
    assert_eq!(a.tips_shown, 1);
    a.on_key(Key::Menu);
    let (s, _) = render(&a, 120, 40);
    assert!(!s.contains("t  Tipp"), "all stages are shown\n{s}");
    // No stages at all: no entry.
    let mut none = write_app(GAP, content(None, "", "Schreibe."));
    none.on_key(Key::Menu);
    assert!(!render(&none, 120, 40).0.contains("t  Tipp"));
}

#[test]
fn after_a_tip_the_row_above_it_leads_back_to_the_task() {
    // User report: after the Tipp is shown the task is hard to find again.
    let long = (0..40).map(|i| format!("Absatz {i}")).collect::<Vec<_>>().join("\n\n");
    let out = (0..40).map(|i| format!("ß: {i}")).collect::<Vec<_>>().join("
");
    let mut a = write_app(GAP, content(Some(&out), "", &long));
    a.on_key(Key::Tip);
    let (s, hits) = render(&a, 120, 24);
    assert!(s.contains("↑ zur Aufgabe") && !s.contains("Absätze davor"), "{s}");
    assert!(s.contains("▎ So soll die Ausgabe aussehen:") && s.contains("▎ ß: 0"), "the Tipp hangs off a gutter\n{s}");
    let (r, _) = hits.actions.iter().find(|(r, _)| s.lines().nth(r.y as usize).is_some_and(|l| l.contains("zur Aufgabe"))).expect("clickable");
    a.on_click(hits.spot(r.x + 2, r.y));
    let (s, _) = render(&a, 120, 24);
    assert!(s.contains("Absatz 0") && !s.contains("zur Aufgabe"), "back at the top of the task\n{s}");
}

#[test]
fn the_question_is_labelled_and_back_to_the_task_lands_on_it() {
    // User report: "zurück zur Aufgabe bringt mich nur nach ganz oben, und ich kann nicht erkennen wo genau die Aufgabe ist".
    let lead = (0..30).map(|i| format!("Absatz {i}")).collect::<Vec<_>>().join("\n\n");
    let task = format!("{lead}\n\na) Schreiben Sie das Programm.");
    let out = (0..40).map(|i| format!("ß: {i}")).collect::<Vec<_>>().join("\n");
    let mut a = write_app(GAP, content(Some(&out), "", &task));
    a.on_key(Key::Tip);
    let (s, hits) = render(&a, 120, 24);
    let (r, _) = hits.actions.iter().find(|(r, _)| s.lines().nth(r.y as usize).is_some_and(|l| l.contains("zur Aufgabe"))).expect("clickable");
    a.on_click(hits.spot(r.x + 2, r.y));
    let (s, _) = render(&a, 120, 24);
    let at = |n: &str| s.lines().position(|l| l.contains(n));
    let (label, q) = (at("Aufgabe").expect("label"), at("a) Schreiben Sie").expect("question"));
    assert_eq!(q, label + 1, "the label sits right above the question\n{s}");
    assert!(!s.contains("Absatz 0"), "it lands on the question, not the top\n{s}");
}

#[test]
fn after_a_run_the_script_explanation_shows_as_a_tipp_even_when_none_was_asked_for() {
    // User report: "Soll das mit dem Tipp nicht immer gelesen werden? Also auch wenn man die Aufgabe so gelöst kriegt?"
    let mut a = write_app(GAP, content(Some("ß: 3c"), "Hex ist Basis 16.", "Schreibe."));
    let fx = a.on_key(Key::Right);
    let job = fx.into_iter().find_map(|e| if let Effect::Run(j) = e { Some(j) } else { None }).expect("runs");
    a.on_outcome(&job, Outcome { run: Some(super::tests::ran("ß: 3c\n")), ..Outcome::default() });
    let (s, _) = render(&a, 120, 30);
    assert!(s.contains("▎ Hex ist Basis 16."), "{s}");
}

#[test]
fn scrolling_reuses_the_built_task_and_a_new_stage_rebuilds_it() {
    // User report: scrolling lagged; every frame parsed and wrapped the whole text again.
    let mut a = write_app(GAP, content(Some("ß: 3c"), "Erklärung.", "Schreibe."));
    let first = super::task::build(&a, 60, 20);
    a.on_key(Key::TaskDown);
    assert!(std::rc::Rc::ptr_eq(&first, &super::task::build(&a, 60, 20)), "a scroll reuses it");
    assert!(!std::rc::Rc::ptr_eq(&first, &super::task::build(&a, 50, 20)), "a new width rebuilds");
    a.on_key(Key::Tip);
    let t = super::task::build(&a, 60, 20);
    assert!(t.tip_starts.len() == 1 && first.tip_starts.is_empty(), "a revealed stage rebuilds");
}
