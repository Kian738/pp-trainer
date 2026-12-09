//! One key press does one thing. Regressions for "Enter opened VS Code and also did something
//! else" and a guard for the class: in every phase Enter has at most one effect.
use super::tests::{no_prebuilds, ran, rig, typed};
use super::*;
use crate::diag;
use crate::exec::Outcome;
use crate::schedule::Mark;

const WRITE: usize = 2;

fn opens(fx: &[Effect]) -> usize {
    fx.iter().filter(|e| matches!(e, Effect::Edit { .. })).count()
}

fn job_of(fx: Vec<Effect>) -> Job {
    match no_prebuilds(fx).as_slice() {
        [Effect::Run(j)] => j.clone(),
        other => panic!("expected one run, got {other:?}"),
    }
}

fn compile_error(file: &str) -> Outcome {
    let stderr = format!("{file}:9:3: error: expected ';' before 'x'\n");
    Outcome { diags: diag::parse(&stderr), raw_error: Some(stderr.trim().into()), ..Outcome::default() }
}

/// What one Enter did: effects (runs and editor opens, prebuilds do not count) plus a move to
/// another example.
fn actions(app: &mut App) -> usize {
    let before = app.idx;
    let fx = no_prebuilds(app.on_key(Key::Enter));
    fx.len() + usize::from(app.idx != before)
}

#[test]
fn guard_every_phase_does_one_thing_on_enter() {
    // Predict, an experiment: one run.
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 255");
    assert_eq!(actions(&mut r.app), 1, "predict: run");
    // Running: Enter does nothing (and queues nothing).
    let (idx, phase) = (r.app.idx, r.app.phase);
    assert_eq!(actions(&mut r.app), 0, "running");
    assert_eq!((r.app.idx, r.app.phase, r.app.queued), (idx, phase, false));
    // Result that matched: one step on, no extra effect.
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 4294967295");
    let job = job_of(r.app.on_key(Key::Enter));
    r.app.on_outcome(&job, ran("b: 4294967295\n"));
    assert_eq!(r.app.phase, Phase::Result);
    assert_eq!(actions(&mut r.app), 1, "result: weiter");
    // Result of a build that did not compile: only the editor, the example stays.
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "x");
    let job = job_of(r.app.on_key(Key::Enter));
    r.app.on_outcome(&job, compile_error("p.c"));
    let idx = r.app.idx;
    assert_eq!(actions(&mut r.app), 1, "compile error: editor");
    assert_eq!((r.app.idx, r.app.phase), (idx, Phase::Result));
    // Write task in VS Code, probe not answered yet: Enter opens once, the late answer adds none.
    let mut r = rig();
    r.app.set_vscode(true);
    r.app.goto(WRITE);
    let mut n = opens(&r.app.take_effects());
    n += opens(&r.app.on_key(Key::Enter));
    r.app.code_probe = Some(true);
    n += opens(&r.app.take_effects());
    assert_eq!(n, 1, "write task: one open");
}

#[test]
fn a_second_enter_during_a_run_does_not_skip_the_result() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 255");
    let job = job_of(r.app.on_key(Key::Enter));
    assert_eq!(r.app.phase, Phase::Running);
    r.app.on_key(Key::Enter);
    r.app.on_outcome(&job, ran("b: 4294967295\n"));
    assert_eq!(r.app.phase, Phase::Result, "the result stays on screen");
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion");
    // → is still kept and applied with the result.
    let mut r = rig();
    r.app.goto(1);
    let job = job_of(r.app.on_key(Key::Enter));
    r.app.on_key(Key::Right);
    r.app.on_outcome(&job, ran("x\n"));
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß");
}

#[test]
fn enter_before_the_code_probe_answers_opens_the_editor_once() {
    let mut r = rig();
    r.app.set_vscode(true);
    r.app.goto(WRITE);
    assert_eq!(opens(&r.app.take_effects()), 0, "probe pending");
    assert_eq!(opens(&r.app.on_key(Key::Enter)), 1);
    r.app.code_probe = Some(true);
    assert_eq!(opens(&r.app.take_effects()), 0, "one visit, one open");
}

#[test]
fn a_stale_result_is_not_recorded_after_a_new_guess_was_started() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 4294967295");
    let job = job_of(r.app.on_key(Key::Enter));
    r.app.on_outcome(&job, ran("b: 4294967295\n"));
    assert_eq!(r.app.suggested(), Mark::Done);
    r.app.on_key(Key::Char('x'));
    r.app.on_key(Key::Backspace);
    assert_eq!(r.app.phase, Phase::Predict);
    r.app.on_key(Key::Right);
    let saved = r.store.saved.borrow().clone().unwrap();
    assert_eq!(saved.cards["04.06i_integer_promotion"].last, Some(Mark::Skipped));
}

#[test]
fn an_error_in_a_header_does_not_open_the_example_file() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "x");
    let job = job_of(r.app.on_key(Key::Enter));
    r.app.on_outcome(&job, compile_error("pp.h"));
    assert_eq!(r.app.phase, Phase::Result);
    assert_eq!(r.app.first_error_line(), None);
    assert_eq!(opens(&r.app.on_key(Key::Enter)), 0, "the error is not in p.c");
}
