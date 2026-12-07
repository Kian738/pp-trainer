//! The official solution after his attempt: the solution's run as the reference with a code
//! diff for write tasks, the answer with two keys for written questions.

use super::tests::*;
use super::*;
use crate::content::Content;
use crate::exec::Ran;
use crate::schedule::Mark;
use crate::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

const EX: &str = "04.06i_integer_promotion";
const SOLUTION: &str = "char b = 0xff;\nprintf(\"b: %d\\n\", b);";

/// The rig on the one-file example, with `c` as its content.
fn on(c: Content) -> Rig {
    let mut r = rig();
    r.content.put(EX, "c", c);
    r.app.goto(1);
    assert_eq!(r.app.current().unwrap().name, EX);
    r
}

fn write_task() -> Rig {
    on(Content { task: "Schreiben Sie den Code.".into(), solution: Some(SOLUTION.into()), ..Content::default() })
}

fn question() -> Rig {
    on(Content { task: "Welche Ausgabe?".into(), answer: "Es wird 255 ausgegeben.".into(), ..Content::default() })
}

fn solution_runs(fx: Vec<Effect>) -> Vec<(Job, String)> {
    fx.into_iter()
        .filter_map(|e| match e {
            Effect::RunSolution { job, code } => Some((job, code)),
            _ => None,
        })
        .collect()
}

fn render(a: &App) -> String {
    let mut t = Terminal::new(TestBackend::new(120, 50)).unwrap();
    t.draw(|f| {
        ui::draw(f, a);
    })
    .unwrap();
    let buf = t.backend().buffer().clone();
    (0..50).map(|y| (0..120).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

/// He saves the file: that runs it (Enter on a write task opens the editor).
fn saved(r: &mut Rig) -> Vec<Effect> {
    no_prebuilds(r.app.on_changes(&[Change { dir: EX.into(), file: "p.c".into() }], false))
}

/// His run, then the solution's run that follows it.
fn his_result_then_solution(r: &mut Rig) -> Job {
    let fx = saved(r);
    assert!(solution_runs(fx.clone()).is_empty(), "never next to his own run: {fx:?}");
    let [Effect::Run(job)] = fx.as_slice() else { panic!("{fx:?}") };
    assert!(solution_runs(r.app.take_effects()).is_empty(), "not while his run is going");
    r.app.on_outcome(&job.clone(), ran("b: 4294967295\n"));
    let runs = solution_runs(r.app.take_effects());
    let [(sol, code)] = runs.as_slice() else { panic!("{runs:?}") };
    assert_eq!(code, SOLUTION);
    assert_eq!(sol.example, EX);
    assert!(r.app.solution_pending());
    assert!(solution_runs(r.app.take_effects()).is_empty(), "one at a time");
    sol.clone()
}

#[test]
fn the_solution_runs_only_after_his_result_and_becomes_the_reference() {
    let mut r = write_task();
    assert!(r.app.is_write());
    let sol = his_result_then_solution(&mut r);
    assert_eq!(r.app.reference(), None);
    assert!(render(&r.app).contains("Musterlösung läuft"));
    r.app.on_outcome(&sol, ran("b: -1\n"));
    assert!(!r.app.solution_pending());
    assert_eq!(r.app.phase, Phase::Result);
    let stdout = &r.app.result().unwrap().outcome.run.as_ref().unwrap().stdout;
    assert_eq!(stdout, "b: 4294967295\n", "the solution's output is never his result");
    assert_eq!(r.app.reference().as_deref(), Some("b: -1\n"));
    assert!(r.app.reference_is_solution());
    assert_eq!(r.app.suggested(), Mark::Open);
    assert!(solution_runs(r.app.take_effects()).is_empty(), "once per visit");
    let s = render(&r.app);
    assert!(s.contains("Ausgabe der Musterlösung"), "{s}");
    assert!(s.contains("Code der Musterlösung"), "{s}");
    assert!(s.contains("+ printf(\"b: %d\\n\", b);"), "{s}");
    assert!(s.contains("− printf(\"b: %u\\n\", b);"), "{s}");
}

#[test]
fn the_same_output_as_the_solution_is_done() {
    let mut r = write_task();
    let sol = his_result_then_solution(&mut r);
    r.app.on_outcome(&sol, ran("b: 4294967295\n"));
    assert_eq!(r.app.suggested(), Mark::Done);
    assert!(render(&r.app).contains("Ausgabe     ✓ wie Musterlösung"));
}

#[test]
fn a_stopped_solution_run_is_tried_once_more() {
    let mut r = write_task();
    let stopped = || Outcome { run: Some(Ran { code: None, ..Ran::default() }), ..Outcome::default() };
    let sol = his_result_then_solution(&mut r);
    r.app.on_outcome(&sol, stopped());
    let runs = solution_runs(r.app.take_effects());
    let [(again, _)] = runs.as_slice() else { panic!("{runs:?}") };
    assert!(again.id > sol.id);
    r.app.on_outcome(&again.clone(), stopped());
    assert!(solution_runs(r.app.take_effects()).is_empty(), "a program that never ends is not run a third time");
    assert_eq!(r.app.reference(), None);
}

#[test]
fn a_soll_comment_wins_over_the_solution() {
    let mut r = rig();
    r.src.put(EX, "p.c", "printf(\"b\\n\"); // soll: b");
    r.content.put(EX, "c", Content { solution: Some(SOLUTION.into()), ..Content::default() });
    r.app.goto(1);
    let fx = saved(&mut r);
    let [Effect::Run(job)] = fx.as_slice() else { panic!("{fx:?}") };
    r.app.on_outcome(&job.clone(), ran("b\n"));
    assert!(solution_runs(r.app.take_effects()).is_empty());
    assert!(!r.app.reference_is_solution());
}

#[test]
fn a_question_shows_the_answer_only_after_his_attempt() {
    let mut r = question();
    assert!(!r.app.tips_revealed().iter().any(|s| matches!(s, crate::tips::Stage::Answer(_))));
    assert!(!r.app.self_grades());
    run_with(&mut r.app, "b: 4294967295\n");
    assert!(r.app.tips_revealed().iter().any(|s| matches!(s, crate::tips::Stage::Answer(a) if a.contains("255"))));
    assert!(r.app.self_grades());
    assert!(solution_runs(r.app.take_effects()).is_empty(), "a question has no solution run");
    let s = render(&r.app);
    assert!(s.contains("hatte ich") && s.contains("nicht ganz"), "{s}");
}

#[test]
fn enter_is_hatte_ich_and_right_is_nicht_ganz() {
    for (key, mark) in [(Key::Enter, Mark::Done), (Key::Right, Mark::Open)] {
        let mut r = question();
        run_with(&mut r.app, "b: 4294967295\n");
        r.app.on_key(key);
        let saved = r.store.saved.borrow().clone().unwrap();
        assert_eq!(saved.cards[EX].last, Some(mark), "{key:?}");
        assert_ne!(r.app.current().unwrap().name, EX, "moves on");
    }
}

/// Regression: on `04.05a_main` he wrote into the empty `main`, and the task turned into
/// "Vorhersagen · Was gibt es aus?". Whether he writes comes from the course version.
#[test]
fn a_write_task_stays_one_after_he_wrote_code() {
    let r = rig();
    let key = (EX.to_string(), "p.c".to_string());
    r.src.files.borrow_mut().insert(key.clone(), "int main()\n{\n\tint a = 2;\n}\n".into());
    r.src.course.borrow_mut().insert(key, "int main()\n{\n\n}\n".into());
    let mut r = r;
    r.app.goto(1);
    assert!(r.app.is_write());
    assert!(!render(&r.app).contains("Was gibt es aus?"));
}

/// Regression (04.05): his code was the Musterlösung and the example stayed offen. And moving
/// on without a run is a skip, not erledigt.
#[test]
fn a_write_task_is_skipped_without_a_run_and_done_when_his_code_is_the_solution() {
    let mut r = write_task();
    assert_eq!(r.app.suggested(), Mark::Skipped);
    r.src.put(EX, "p.c", "char b = 0xff;\n\tprintf(\"b: %d\\n\",  b);\n");
    saved(&mut r);
    assert!(r.app.code_is_solution(), "whitespace does not count");
    assert_eq!(r.app.suggested(), Mark::Done, "whatever the run prints");
}
