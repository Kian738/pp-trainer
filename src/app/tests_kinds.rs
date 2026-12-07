//! The kinds with their own flow: exit codes he must see, the `&&` chain run program by
//! program, a build that must fail, values that go to Moodle.

use super::tests::*;
use super::*;
use crate::content::Content;
use crate::exec::Ran;
use crate::kind::Kind;
use crate::schedule::Mark;

const CHAIN: &str = "04.05d_command_chaining";
const ONE: &str = "04.06i_integer_promotion";

fn on(ex: &str, at: usize, c: Content) -> Rig {
    let mut r = rig();
    r.content.put(ex, "c", c);
    r.app.goto(at);
    assert_eq!(r.app.current().unwrap().name, ex);
    r
}

fn task(t: &str) -> Content {
    Content { task: t.into(), ..Content::default() }
}

fn exited(code: i32) -> Outcome {
    Outcome { run: Some(Ran { code: Some(code), ..Ran::default() }), ..Outcome::default() }
}

fn broken() -> Outcome {
    Outcome { raw_error: Some("p.c:3:1: error: expected ';'".into()), ..Outcome::default() }
}

/// He saves p.c; the run it starts ends with `outcome`.
fn save_with(r: &mut Rig, outcome: Outcome) {
    let fx = no_prebuilds(r.app.on_changes(&[Change { dir: ONE.into(), file: "p.c".into() }], false));
    let Some(Effect::Run(job)) = fx.into_iter().find(|e| matches!(e, Effect::Run(_))) else { panic!("the save runs it") };
    r.app.on_outcome(&job, outcome);
    r.app.take_effects();
}

#[test]
fn exit_codes_are_a_checklist_across_runs() {
    let mut r = on(ONE, 1, task("Ändern Sie das Programm so, dass es einmal mit Rückgabewert 0 und einmal mit Rückgabewert 1 endet."));
    assert_eq!(r.app.kind(), Kind::ExitCode(vec![0, 1]));
    save_with(&mut r, exited(1));
    assert_eq!(r.app.exits_seen(), &[1]);
    assert_eq!(r.app.suggested(), Mark::Open, "0 is still missing");
    save_with(&mut r, exited(1));
    assert_eq!(r.app.exits_seen(), &[1], "no repeats");
    save_with(&mut r, exited(0));
    assert_eq!(r.app.suggested(), Mark::Done);
    assert!(r.app.reference().is_none(), "the bogus stdout of `echo $?` is never the reference");
}

#[test]
fn exit_codes_start_over_on_the_next_visit() {
    let mut r = on(ONE, 1, task("Ändern Sie das Programm so, dass es mit Rückgabewert 0 endet."));
    save_with(&mut r, exited(0));
    r.app.goto(0);
    r.app.goto(1);
    assert!(r.app.exits_seen().is_empty());
}

#[test]
fn a_build_that_does_not_run_is_no_exit_code() {
    let mut r = on(ONE, 1, task("Ändern Sie das Programm so, dass es mit Rückgabewert 0 endet."));
    save_with(&mut r, broken());
    assert!(r.app.exits_seen().is_empty());
}

fn chain() -> Rig {
    let mut c = task("Führen Sie ./p1 && ./p2 aus. Welche Ausgabe erwarten Sie?");
    c.expected.insert("p1.c".into(), "p1".into());
    on(CHAIN, 0, c)
}

/// Enter in Predict starts the chain with its first program.
fn start_chain(r: &mut Rig) -> Job {
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    let [Effect::Run(job)] = fx.as_slice() else { panic!("one program at a time, got {fx:?}") };
    assert_eq!(r.app.phase, Phase::Running);
    job.clone()
}

fn answer(r: &mut Rig, job: &Job, stdout: &str, code: i32) -> Vec<Effect> {
    r.app.on_outcome(job, Outcome { run: Some(Ran { stdout: stdout.into(), code: Some(code), ..Ran::default() }), ..Outcome::default() });
    no_prebuilds(r.app.take_effects())
}

#[test]
fn the_chain_runs_one_program_after_the_other() {
    let mut r = chain();
    assert_eq!(r.app.kind(), Kind::Chain);
    assert_eq!(r.app.chain_line(), "./p1 && ./p2");
    typed(&mut r.app, "p1");
    let first = start_chain(&mut r);
    assert_eq!(first.file, "p1.c");
    let fx = answer(&mut r, &first, "p1\n", 0);
    let [Effect::Run(second)] = fx.as_slice() else { panic!("p2 follows once p1 ended with 0: {fx:?}") };
    assert_eq!(second.file, "p2.c");
    assert!(r.app.result().is_none(), "no result while the chain still runs");
    let second = second.clone();
    assert!(answer(&mut r, &second, "p2\n", 1).is_empty());
    let res = r.app.result().expect("the chain's result");
    assert_eq!(res.outcome.run.as_ref().unwrap().stdout, "p1\np2\n");
    assert_eq!(res.outcome.run.as_ref().unwrap().code, Some(1));
    assert!(r.app.chain_stop().is_none(), "all programs ran");
    assert!(r.app.reference().is_none(), "p1's output alone is not the chain's");
}

#[test]
fn the_chain_stops_at_a_program_that_fails() {
    let mut r = chain();
    let first = start_chain(&mut r);
    assert!(answer(&mut r, &first, "p1\n", 1).is_empty(), "&& never starts p2 after a failure");
    let res = r.app.result().expect("the chain ended");
    assert_eq!(res.outcome.run.as_ref().unwrap().stdout, "p1\n");
    assert_eq!(r.app.chain_stop().as_deref(), Some("p1"));
}

#[test]
fn the_chain_compares_with_his_prediction() {
    let mut r = chain();
    typed(&mut r.app, "p1");
    let first = start_chain(&mut r);
    answer(&mut r, &first, "p1\n", 1);
    assert!(r.app.result().unwrap().comparison.as_ref().unwrap().exact());
}

#[test]
fn a_chain_program_that_does_not_build_ends_the_chain() {
    let mut r = chain();
    let first = start_chain(&mut r);
    r.app.on_outcome(&first, broken());
    assert!(no_prebuilds(r.app.take_effects()).is_empty());
    assert!(!r.app.result().unwrap().outcome.compiled());
}

#[test]
fn a_build_error_the_script_expects_is_done() {
    let mut c = task("Übersetzen Sie das Programm.");
    c.expected.insert("p.c".into(), "p.c:3:1: error: expected ';' before '}' token".into());
    let mut r = on(ONE, 1, c);
    assert_eq!(r.app.kind(), Kind::CompileError);
    let job = start_chain(&mut r);
    r.app.on_outcome(&job, broken());
    assert_eq!(r.app.suggested(), Mark::Done);
    assert!(r.app.reference().is_none(), "the compiler's message is no program output");
}

#[test]
fn a_build_error_task_that_builds_stays_open() {
    let mut c = task("Übersetzen Sie das Programm.");
    c.expected.insert("p.c".into(), "p.c:3:1: error: expected ';'".into());
    let mut r = on(ONE, 1, c);
    let job = start_chain(&mut r);
    r.app.on_outcome(&job, exited(0));
    assert_eq!(r.app.suggested(), Mark::Open);
}

#[test]
fn values_for_moodle_are_done_once_it_ran() {
    let mut r = on(ONE, 1, task("Messen Sie die Zeit und tragen Sie den Wert in Moodle ein."));
    assert_eq!(r.app.kind(), Kind::Measure);
    save_with(&mut r, exited(0));
    assert_eq!(r.app.suggested(), Mark::Done);
}
