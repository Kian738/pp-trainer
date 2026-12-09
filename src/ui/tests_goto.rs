//! Compiler messages are buttons: a click and Enter open the editor at the line gcc names.

use super::tests::{answer, answer_with, app, render};
use super::blocks::Action;
use super::*;
use crate::app::{Effect, Hover, Key};
use crate::diag::{Diag, Kind};
use crate::exec::Outcome;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Modifier;

fn diag(kind: Kind, line: usize, col: usize, message: &str) -> Diag {
    Diag { kind, line, col, message: message.into(), file: String::new(), flag: None }
}

/// A build that failed with a warning on line 1 and errors on lines 3 and 4.
fn failed() -> App {
    let mut a = app();
    let diags = vec![diag(Kind::Warning, 1, 2, "unused"), diag(Kind::Error, 3, 5, "expected ';'"), diag(Kind::Error, 4, 1, "oops")];
    answer_with(&mut a, Outcome { diags, ..Outcome::default() });
    a
}

fn edit_line(fx: &[Effect]) -> Option<usize> {
    match fx {
        [Effect::Edit { line, .. }] => Some(*line),
        _ => None,
    }
}

#[test]
fn every_diag_row_is_clickable_and_a_click_opens_the_editor_at_its_line() {
    let mut a = failed();
    let (s, hits) = render(&a, 120, 30);
    assert!(s.contains("Z. 3  expected"), "{s}");
    assert_eq!(hits.actions.len(), 3, "two errors and a warning");
    let lines: Vec<_> = a.metrics.borrow().actions.to_vec();
    assert_eq!(lines, [Action::Goto { line: 3, col: 5 }, Action::Goto { line: 4, col: 1 }, Action::Goto { line: 1, col: 2 }]);
    let (r, _) = hits.actions[1];
    let fx = a.on_click(hits.spot(r.x + 1, r.y));
    assert_eq!(edit_line(&fx), Some(4), "{fx:?}");
}

#[test]
fn hovering_a_diag_reverses_the_row_and_says_what_a_click_does() {
    let mut a = failed();
    let (_, hits) = render(&a, 120, 30);
    let (r, i) = hits.actions[0];
    a.on_hover(Some(Hover::Action(i)));
    let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
    t.draw(|f| {
        draw(f, &a);
    })
    .unwrap();
    let b = t.backend().buffer().clone();
    let row: String = (r.x..r.right()).map(|x| b[(x, r.y)].symbol()).collect();
    assert!(row.trim_end().ends_with("klicken öffnet Zeile"), "{row:?}");
    assert!((r.x..r.right()).all(|x| b[(x, r.y)].modifier.contains(Modifier::REVERSED)));
}

#[test]
fn a_narrow_panel_leaves_the_hint_out_and_a_long_message_is_clickable_on_its_first_row() {
    let mut a = app();
    let long = "a very long message that has to wrap around the narrow result panel at least twice over";
    answer_with(&mut a, Outcome { diags: vec![diag(Kind::Error, 2, 1, long)], ..Outcome::default() });
    let (_, hits) = render(&a, 60, 30);
    assert_eq!(hits.actions.len(), 1, "one diag, one button");
    let (_, i) = hits.actions[0];
    a.on_hover(Some(Hover::Action(i)));
    let (s, _) = render(&a, 60, 30);
    assert!(!s.contains("klicken öffnet"), "no room for the hint\n{s}");
}

#[test]
fn enter_on_a_build_that_did_not_compile_opens_the_first_error() {
    let mut a = failed();
    let (s, _) = render(&a, 120, 30);
    assert!(s.contains("Enter Zeile 3 öffnen") && s.contains("→ weiter"), "{s}");
    let fx = a.on_key(Key::Enter);
    assert_eq!(edit_line(&fx), Some(3), "{fx:?}");
    assert_eq!(a.phase, Phase::Result, "the screen stays; → goes on");
    let fx = a.on_key(Key::Right);
    assert!(edit_line(&fx).is_none());
}

#[test]
fn a_link_error_without_a_line_keeps_enter_as_weiter() {
    let mut a = app();
    let raw = "/usr/bin/ld: x.o: undefined reference to `foo'\ncollect2: error: ld returned 1 exit status".to_string();
    answer_with(&mut a, Outcome { raw_error: Some(raw), ..Outcome::default() });
    let (s, _) = render(&a, 120, 30);
    assert!(!s.contains("öffnen") && s.contains("Enter weiter"), "{s}");
    assert!(a.first_error_line().is_none());
}

#[test]
fn enter_on_a_passing_result_still_goes_on() {
    let mut a = app();
    answer(&mut a, "ok\n", vec![diag(Kind::Warning, 1, 1, "unused")]);
    let (s, hits) = render(&a, 120, 30);
    assert!(s.contains("Enter weiter") && !s.contains("öffnen"), "{s}");
    assert_eq!(hits.actions.len(), 1, "a warning is clickable too");
    assert!(a.first_error_line().is_none());
    let fx = a.on_key(Key::Enter);
    assert!(edit_line(&fx).is_none());
    assert_ne!(a.phase, Phase::Result, "weiter left the result");
}
