//! A program that reads input asks for it, runs with it, and a value it never set is no mistake.
use super::tests::{no_prebuilds, ran, typed};
use super::*;
use crate::catalog::fake::FakeSource;
use crate::content::fake::MemContent;
use crate::content::Content;
use crate::diag::{self, Diag, Kind as DiagKind};
use crate::exec::Outcome;
use crate::schedule::Mark;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;

const NAME: &str = "06.05_scanf";
const SCANF: &str = "int x;\nscanf(\"%d\", &x);\nprintf(\"%d\n\", x);";

fn app_with(code: &str, stdin: Option<&str>) -> App {
    let src = FakeSource::with(&[(NAME, "p.c", code)]);
    let content = MemContent::default();
    if let Some(s) = stdin {
        content.put(NAME, "c", Content { stdin: Some(s.into()), ..Content::default() });
    }
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    App::new(Box::new(src), Box::new(content), Box::new(MemStore::default()), Box::new(MemMarker::default()), day).unwrap()
}

fn the_run(fx: Vec<Effect>) -> Job {
    match no_prebuilds(fx).as_slice() {
        [Effect::Run(j)] => j.clone(),
        other => panic!("expected one run, got {other:?}"),
    }
}

#[test]
fn a_program_that_reads_input_asks_first_and_runs_with_the_answer() {
    let mut app = app_with(SCANF, None);
    assert!(no_prebuilds(app.on_key(Key::Enter)).is_empty(), "no run before the question is answered");
    assert!(app.stdin_ask.is_some());
    assert_eq!(app.phase, Phase::Predict);
    typed(&mut app, "42");
    let job = the_run(app.on_key(Key::Enter));
    assert_eq!(job.stdin.as_deref(), Some("42\n"));
    assert!(app.stdin_ask.is_none());
    assert_eq!(app.phase, Phase::Running);
    app.on_outcome(&job, ran("42\n"));
    assert_eq!(app.result().unwrap().stdin.as_deref(), Some("42\n"));
}

#[test]
fn the_question_is_prefilled_with_the_last_input_and_esc_drops_it() {
    let mut app = app_with(SCANF, None);
    app.on_key(Key::Enter);
    typed(&mut app, "7 8");
    let job = the_run(app.on_key(Key::Enter));
    assert_eq!(app.state.inputs.get(NAME).map(String::as_str), Some("7 8"), "kept for the next time");
    // He runs again from the prediction field (a new visit of the example).
    app.on_outcome(&job, ran("7\n"));
    app.phase = Phase::Predict;
    app.on_key(Key::Enter);
    let ask = app.stdin_ask.clone().expect("a question again");
    assert_eq!((ask.text.as_str(), ask.cursor), ("7 8", 3), "the last input, cursor at its end");
    app.on_key(Key::DeleteWord);
    assert_eq!(app.stdin_ask.as_ref().unwrap().text, "7 ", "Ctrl+Backspace deletes a word");
    app.on_key(Key::Menu);
    assert!(app.stdin_ask.is_none());
    assert_eq!(app.phase, Phase::Predict, "Esc starts nothing");
}

#[test]
fn a_given_input_in_the_content_needs_no_question() {
    let mut app = app_with(SCANF, Some("5"));
    let job = the_run(app.on_key(Key::Enter));
    assert_eq!(job.stdin.as_deref(), Some("5\n"));
    assert!(app.stdin_ask.is_none());
}

#[test]
fn a_program_without_input_runs_at_once_with_none() {
    let mut app = app_with("printf(\"hi\n\");", None);
    let job = the_run(app.on_key(Key::Enter));
    assert_eq!(job.stdin, None);
    // Reading from another stream, or a word that only contains the name, is no input.
    assert!(!app_with("sscanf(s, \"%d\", &x); int scanfx = 1;", None).reads_input());
}

fn unset_value() -> Outcome {
    let stderr = "p.c:3:5: warning: 'x' is used uninitialized [-Wuninitialized]\n";
    let mut o = ran("32767\n");
    o.diags = diag::parse(stderr);
    assert!(o.diags.iter().any(|d: &Diag| d.kind == DiagKind::Warning));
    o
}

#[test]
fn a_value_that_was_never_set_is_no_mistake() {
    let mut app = app_with("int x;\nprintf(\"%d\n\", x);", None);
    typed(&mut app, "0");
    let job = the_run(app.on_key(Key::Enter));
    app.on_outcome(&job, unset_value());
    let r = app.result().unwrap();
    assert!(r.comparison.is_none(), "his guess is not compared with a random value");
    assert_eq!(app.suggested(), Mark::Done, "no open card for a value nobody can know");
    let rows: Vec<String> = crate::ui::verdict::rows(&app, r, "32767\n", None, Some(false))
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].contains("Wert zufällig (nicht initialisiert)"), "{rows:?}");
    // The same mismatch without the warning is a mistake.
    let mut app = app_with("int x = 3;\nprintf(\"%d\n\", x);", None);
    typed(&mut app, "0");
    let job = the_run(app.on_key(Key::Enter));
    app.on_outcome(&job, ran("3\n"));
    assert_eq!(app.suggested(), Mark::Open);
}

#[test]
fn the_contents_arguments_go_with_the_run_and_into_the_result() {
    let src = FakeSource::with(&[(NAME, "p.c", "int main(int argc, char *argv[]) { return argc; }")]);
    let content = MemContent::default();
    content.put(NAME, "c", Content { args: vec!["eins".into(), "zwei".into()], ..Content::default() });
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    let mut app = App::new(Box::new(src), Box::new(content), Box::new(MemStore::default()), Box::new(MemMarker::default()), day).unwrap();
    let job = the_run(app.on_key(Key::Enter));
    assert_eq!(job.args, ["eins", "zwei"]);
    assert_eq!(job.stdin, None, "no question for arguments");
    app.on_outcome(&job, ran("x\n"));
    assert_eq!(app.result().unwrap().args, ["eins", "zwei"]);
}

#[test]
fn an_example_without_arguments_runs_without_them_even_if_main_takes_argv() {
    let mut app = app_with("int main(int argc, char *argv[]) { return argc; }", None);
    let job = the_run(app.on_key(Key::Enter));
    assert!(job.args.is_empty());
}
