//! Scrolling, figures, a queued weiter, job ids, navigation limits and the hints.

use super::tests::*;
use super::*;
use crate::state::fake::MemStore;

fn the_run(fx: Vec<Effect>) -> Job {
    let fx = no_prebuilds(fx);
    let [Effect::Run(job)] = fx.as_slice() else { panic!("expected a run, got {fx:?}") };
    job.clone()
}

fn stdout(app: &App) -> String {
    app.result().unwrap().outcome.run.as_ref().unwrap().stdout.clone()
}

fn save_p(r: &mut Rig) -> Vec<Effect> {
    r.app.on_changes(&[Change { dir: "04.06i_integer_promotion".into(), file: "p.c".into() }], false)
}

#[test]
fn a_newer_run_of_the_file_replaces_an_older_one() {
    let mut r = rig();
    r.app.goto(1);
    let a = the_run(r.app.on_key(Key::Enter));
    let b = the_run(save_p(&mut r));
    assert!(b.id > a.id);
    r.app.on_outcome(&a, ran("old"));
    assert_eq!(r.app.phase, Phase::Running, "the newer run is still going");
    r.app.on_outcome(&b, ran("new"));
    assert_eq!((r.app.phase, stdout(&r.app).as_str()), (Phase::Result, "new"));
    r.app.on_outcome(&a, ran("stale"));
    assert_eq!(stdout(&r.app), "new", "an answer that came late changes nothing");
}

#[test]
fn the_prediction_is_the_one_typed_when_the_run_started() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "x");
    let job = the_run(r.app.on_key(Key::Enter));
    typed(&mut r.app, "yz");
    assert_eq!(r.app.input.text, "x", "typing while it runs is ignored");
    r.app.on_outcome(&job, ran("x\n"));
    assert_eq!(r.app.result().unwrap().prediction, "x");
}

#[test]
fn a_weiter_pressed_while_running_is_recorded_by_the_result() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "y");
    let job = the_run(r.app.on_key(Key::Enter));
    r.app.on_key(Key::Right);
    assert!(r.app.state.cards.is_empty(), "nothing recorded before the result is there");
    r.app.on_outcome(&job, ran("x
"));
    let card = &r.app.state.cards["04.06i_integer_promotion"];
    assert_eq!(card.last, Some(crate::schedule::Mark::Open), "the typed prediction was off");
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß");
}

#[test]
fn a_queued_weiter_does_not_follow_him_to_the_next_example() {
    let mut r = rig();
    r.app.goto(1);
    let job = the_run(r.app.on_key(Key::Enter));
    r.app.on_key(Key::Right);
    r.app.on_key(Key::PageDown);
    r.app.on_outcome(&job, ran("x\n"));
    assert!(r.app.state.cards.is_empty());
}

#[test]
fn a_dead_worker_shows_an_error_and_enter_tries_again() {
    let mut r = rig();
    let job = the_run(r.app.on_key(Key::Enter));
    r.app.on_worker_lost();
    assert_eq!(r.app.phase, Phase::Predict);
    assert_eq!(r.app.error.as_deref(), Some("Fehler: Ausführung abgebrochen – Enter versucht es erneut"));
    r.app.on_outcome(&job, ran("late"));
    assert!(r.app.results.is_empty());
    let again = the_run(r.app.on_key(Key::Enter));
    assert!(again.id > job.id);
    assert_eq!(r.app.error, None);
}

#[test]
fn page_keys_stop_at_the_ends() {
    let mut r = rig();
    r.app.on_key(Key::PageUp);
    assert_eq!((r.app.idx, r.app.hint.as_deref()), (0, Some("Anfang")));
    r.app.on_key(Key::Char('a'));
    assert_eq!(r.app.hint, None, "the hint goes with the next key");
    r.app.goto(2);
    r.app.on_key(Key::PageDown);
    assert_eq!((r.app.idx, r.app.hint.as_deref()), (2, Some("Ende")));
}

#[test]
fn a_removed_example_says_so() {
    let mut r = rig();
    r.app.goto(1);
    r.src.remove_dir("04.06i_integer_promotion");
    r.app.rescan();
    assert_ne!(r.app.current().unwrap().name, "04.06i_integer_promotion");
    assert_eq!(r.app.hint.as_deref(), Some("Beispiel entfernt"));
}

#[test]
fn new_folders_are_announced_until_he_pages_to_them() {
    let mut r = rig();
    r.src.put("05.07a_neu", "p.c", "int main(void){}");
    r.src.put("05.07b_neu", "p.c", "int main(void){}");
    r.app.rescan();
    assert_eq!(r.app.pending_new.len(), 2);
    r.app.goto(3);
    assert_eq!(r.app.pending_new, vec!["05.07b_neu".to_string()]);
    r.app.on_key(Key::PageDown);
    assert!(r.app.pending_new.is_empty());
}

#[test]
fn enter_on_a_gap_opens_the_editor_at_the_marker() {
    let mut r = rig();
    r.app.goto(2);
    assert!(r.app.enter_edits());
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    assert!(matches!(&fx[..], [Effect::Edit { path, line: 1 }] if path.ends_with("05.06m_ß/p.c")), "{fx:?}");
    assert_eq!(r.app.phase, Phase::Predict);
}

#[test]
fn enter_on_an_empty_main_opens_the_editor_inside_it() {
    let mut r = rig();
    r.src.put("04.05d_command_chaining", "p1.c", "#include <stdio.h>\nint main(void) {\n}\n");
    r.app.goto(0);
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    assert!(matches!(&fx[..], [Effect::Edit { line: 3, .. }]), "{fx:?}");
}

#[test]
fn saving_a_filled_gap_runs_it() {
    let mut r = rig();
    r.app.goto(2);
    r.src.put("05.06m_ß", "p.c", "printf(\"ß\\n\");");
    let fx = no_prebuilds(r.app.on_changes(&[Change { dir: "05.06m_ß".into(), file: "p.c".into() }], false));
    assert!(matches!(fx.as_slice(), [Effect::Run(_)]));
    assert!(!r.app.enter_edits());
}

#[test]
fn panel_scroll_is_clamped_and_resets_with_the_example() {
    let mut r = rig();
    *r.app.metrics.borrow_mut() = Metrics { task_max: 20, text_end_off: 3, result_max: 5, page: 10, ..Metrics::default() };
    r.app.on_key(Key::Down);
    assert_eq!(r.app.task_off, Some(19), "a fresh task is at its top: down moves one line toward the end");
    r.app.on_key(Key::Up);
    assert_eq!(r.app.task_off, Some(20), "up is back at the top");
    r.app.on_key(Key::PanelPageUp);
    assert_eq!(r.app.task_off, Some(20), "clamped at the top");
    for _ in 0..30 {
        r.app.on_key(Key::Down);
    }
    assert_eq!(r.app.task_off, Some(0));
    r.app.on_key(Key::PageDown);
    assert_eq!(r.app.task_off, None, "a new example starts at the top of its text");
    r.app.goto(1);
    let job = the_run(r.app.on_key(Key::Enter));
    r.app.on_outcome(&job, ran("x"));
    for _ in 0..9 {
        r.app.on_key(Key::Down);
    }
    assert_eq!(r.app.result_off, 5);
    r.app.on_key(Key::Up);
    assert_eq!(r.app.result_off, 4);
    let job = the_run(save_p(&mut r));
    r.app.on_outcome(&job, ran("y"));
    assert_eq!(r.app.result_off, 0, "a new result is read from its top");
}

#[test]
fn the_code_scrolls_with_its_own_keys() {
    let mut r = rig();
    r.app.goto(1);
    r.app.on_key(Key::CodeDown);
    r.app.on_key(Key::CodeDown);
    assert_eq!(r.app.scroll, 1, "clamped to the last line (two lines)");
    r.app.on_key(Key::Down);
    assert_eq!(r.app.scroll, 1, "the arrow keys belong to the panel");
    r.app.on_key(Key::CodeUp);
    assert_eq!(r.app.scroll, 0);
}

#[test]
fn f2_scrolls_to_the_figures_and_then_opens_them() {
    let mut r = rig();
    r.content.put("04.05d_command_chaining", "C:/c", script(&["a.png", "b.png"]));
    r.app.goto(0);
    r.app.graphics = true;
    r.app.metrics.borrow_mut().figures = vec![12, 4];
    let f2 = |app: &mut App| no_prebuilds(app.on_key(Key::Figure));
    assert_eq!(f2(&mut r.app), vec![]);
    assert_eq!(r.app.task_off, Some(12));
    assert_eq!(f2(&mut r.app), vec![]);
    assert_eq!(r.app.task_off, Some(4));
    assert_eq!(f2(&mut r.app), vec![Effect::Open(PathBuf::from("C:/c").join("b.png"))], "after the last: viewer");
    let fx = no_prebuilds(r.app.on_key(Key::OpenFigure));
    assert_eq!(fx, vec![Effect::Open(PathBuf::from("C:/c").join("b.png"))]);
}

#[test]
fn no_figure_says_so() {
    let mut r = rig();
    r.app.on_key(Key::Figure);
    assert_eq!(r.app.hint.as_deref(), Some("keine Abbildung"));
    r.app.on_key(Key::OpenFigure);
    assert_eq!(r.app.hint.as_deref(), Some("keine Abbildung"));
}

#[test]
fn the_vscode_tip_comes_once() {
    let mut r = rig();
    r.app.offer_vscode_tip(true, true);
    r.app.offer_vscode_tip(false, false);
    assert_eq!(r.app.hint, None, "inside VS Code or without it there is nothing to say");
    r.app.offer_vscode_tip(false, true);
    assert_eq!(r.app.hint.as_deref(), Some(super::view::VSCODE_TIP));
    assert!(r.store.saved.borrow().as_ref().unwrap().vscode_tip);
    r.app.on_key(Key::Char('a'));
    r.app.offer_vscode_tip(false, true);
    assert_eq!(r.app.hint, None);
    let again = rig_with(r.store.clone(), day(5));
    assert!(again.app.state.vscode_tip, "remembered across starts");
}

#[test]
fn broken_content_is_named() {
    let src = crate::catalog::fake::FakeSource::with(&[("04.05d_command_chaining", "p.c", "x")]);
    let content = crate::content::fake::MemContent::default();
    content.put_broken("04.05d_command_chaining", "04.05d_command_chaining.json");
    let app = App::new(
        Box::new(src),
        Box::new(content),
        Box::new(MemStore::default()),
        Box::new(crate::session::fake::MemMarker::default()),
        day(5),
    )
    .unwrap();
    assert_eq!(app.content_error.as_deref(), Some("04.05d_command_chaining.json"));
}
