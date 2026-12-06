//! Moving between the files of one example, and what Enter on a write task answers.

use super::tests::*;
use super::*;

/// Regression: the prediction typed for p1.c stood in the field of p2.c.
#[test]
fn the_prediction_does_not_carry_over_to_the_next_file() {
    let mut r = rig();
    typed(&mut r.app, "42");
    run_with(&mut r.app, "42
");
    r.app.on_key(Key::Enter);
    assert_eq!((r.app.file_name(), r.app.phase), (Some("p2.c"), Phase::Predict));
    assert_eq!(r.app.input.text, "", "p2.c starts with an empty field");
}

#[test]
fn tab_to_a_file_with_a_result_shows_that_files_own_prediction() {
    let mut r = rig();
    typed(&mut r.app, "42");
    run_with(&mut r.app, "42
");
    r.app.on_key(Key::Enter);
    typed(&mut r.app, "7");
    run_with(&mut r.app, "7
");
    r.app.on_key(Key::Tab);
    assert_eq!((r.app.file_name(), r.app.phase), (Some("p1.c"), Phase::Result));
    assert_eq!(r.app.result().unwrap().prediction, "42");
    r.app.on_key(Key::Tab);
    assert_eq!(r.app.result().unwrap().prediction, "7");
}

/// Guard for the class: whichever way a file without a result is reached, the field is empty.
#[test]
fn a_file_without_a_result_always_opens_with_an_empty_field() {
    let mut r = rig();
    typed(&mut r.app, "42");
    r.app.on_key(Key::Tab);
    assert_eq!(r.app.phase, Phase::Predict);
    assert_eq!(r.app.input.text, "");
    typed(&mut r.app, "9");
    r.app.on_key(Key::BackTab);
    assert_eq!(r.app.input.text, "");
}

#[test]
fn enter_on_a_write_task_says_it_opens_the_file() {
    let mut r = rig();
    r.app.goto(3);
    assert!(r.app.enter_edits());
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    assert!(matches!(&fx[..], [Effect::Edit { .. }]), "{fx:?}");
    assert_eq!(r.app.hint.as_deref(), Some("öffnet p.c in VS Code …"));
    r.app.on_key(Key::Down);
    assert_eq!(r.app.hint, None, "the hint goes with the next key");
}
