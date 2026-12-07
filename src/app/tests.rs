use super::*;
use crate::catalog::fake::FakeSource;
use crate::content::fake::MemContent;
use crate::content::Content;
use crate::exec::Ran;
use crate::schedule::Mark;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;

pub(super) fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

pub(super) struct Rig {
    pub(super) app: App,
    pub(super) src: FakeSource,
    pub(super) store: MemStore,
    pub(super) marker: MemMarker,
    pub(super) content: MemContent,
}

pub(super) fn rig_with(store: MemStore, today: NaiveDate) -> Rig {
    let src = FakeSource::with(&[
        ("04.05d_command_chaining", "p1.c", "int main(void){ return 0; }"),
        ("04.05d_command_chaining", "p2.c", "int main(void){ return 1; }"),
        ("04.06i_integer_promotion", "p.c", "char b = 0xff;\nprintf(\"b: %u\\n\", b);"),
        ("05.06m_ß", "p.c", "printf(\"ß: %s\\n\", \"ToDo: Hier Hex-Werte einfügen\");"),
    ]);
    let marker = MemMarker::default();
    let content = MemContent::default();
    let app = App::new(Box::new(src.clone()), Box::new(content.clone()), Box::new(store.clone()), Box::new(marker.clone()), today).unwrap();
    Rig { app, src, store, marker, content }
}

pub(super) fn rig() -> Rig {
    rig_with(MemStore::default(), day(5))
}

/// Most tests are about runs; prebuilds have their own tests.
pub(super) fn no_prebuilds(fx: Vec<Effect>) -> Vec<Effect> {
    fx.into_iter().filter(|e| !matches!(e, Effect::Prebuild(_))).collect()
}

pub(super) fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| {
        app.on_key(Key::Char(c));
    });
}

pub(super) fn ran(stdout: &str) -> Outcome {
    Outcome { run: Some(Ran { stdout: stdout.into(), code: Some(0), ..Ran::default() }), ..Outcome::default() }
}

/// Enter, then the worker answers with `stdout`.
pub(super) fn run_with(app: &mut App, stdout: &str) -> Job {
    let fx = no_prebuilds(app.on_key(Key::Enter));
    let [Effect::Run(job)] = fx.as_slice() else { panic!("expected a run, got {fx:?}") };
    let job = job.clone();
    assert_eq!(app.phase, Phase::Running);
    app.on_outcome(&job, ran(stdout));
    job
}

#[test]
fn starts_at_the_first_example_in_course_order() {
    let r = rig();
    assert_eq!(r.app.current().unwrap().name, "04.05d_command_chaining");
    assert_eq!(r.app.phase, Phase::Predict);
    assert_eq!(r.app.code, "int main(void){ return 0; }");
    assert!(r.marker.last.borrow().as_ref().unwrap().active);
}

#[test]
fn predict_run_compare_weiter() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 255");
    let job = run_with(&mut r.app, "b: 4294967295\n");
    assert!(job.path.ends_with("04.06i_integer_promotion/p.c"));
    assert_eq!(r.app.phase, Phase::Result);
    let res = r.app.result().unwrap();
    assert_eq!(res.prediction, "b: 255");
    assert!(!res.comparison.as_ref().unwrap().exact());
    assert_eq!(r.app.suggested(), Mark::Open);
    assert!(!r.app.matched());
    r.app.on_key(Key::Enter);
    let saved = r.store.saved.borrow().clone().unwrap();
    let card = &saved.cards["04.06i_integer_promotion"];
    assert_eq!((card.last, card.seen), (Some(Mark::Open), Some(day(5))));
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß", "moves on to the next new one");
    assert_eq!(r.marker.last.borrow().as_ref().unwrap().graded, 1);
}

#[test]
fn just_thinking_is_done_on_weiter() {
    let mut r = rig();
    r.app.goto(1);
    run_with(&mut r.app, "b: 4294967295\n");
    assert_eq!(r.app.result().unwrap().comparison, None);
    assert_eq!(r.app.suggested(), Mark::Done);
    assert!(r.app.matched());
    r.app.on_key(Key::Right);
    let saved = r.store.saved.borrow().clone().unwrap();
    assert_eq!(saved.cards["04.06i_integer_promotion"].last, Some(Mark::Done));
}

#[test]
fn arrows_and_letters_act_only_on_the_result() {
    let mut r = rig();
    r.app.goto(1);
    r.app.on_key(Key::Char('n'));
    r.app.on_key(Key::Left);
    assert_eq!(r.app.input.text, "n", "in the field, n is a letter and ← moves the cursor");
    assert_eq!(r.app.input.cursor, 0);
    assert!(r.store.saved.borrow().as_ref().unwrap().cards.is_empty());
}

#[test]
fn multi_file_enter_walks_the_files_before_weiter() {
    let mut r = rig();
    run_with(&mut r.app, "");
    assert_eq!(r.app.file_name(), Some("p1.c"));
    r.app.on_key(Key::Enter);
    assert_eq!((r.app.file_name(), r.app.phase), (Some("p2.c"), Phase::Predict));
    assert_eq!(r.app.code, "int main(void){ return 1; }");
    run_with(&mut r.app, "");
    r.app.on_key(Key::Tab);
    assert_eq!((r.app.file_name(), r.app.phase), (Some("p1.c"), Phase::Result), "Tab keeps results");
    r.app.on_key(Key::Enter);
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion", "all ran: Enter is weiter");
}

#[test]
fn typing_on_the_result_starts_a_new_prediction() {
    let mut r = rig();
    r.app.goto(1);
    run_with(&mut r.app, "b: 4294967295\n");
    r.app.on_key(Key::Char('b'));
    assert_eq!((r.app.phase, r.app.input.text.as_str()), (Phase::Predict, "b"));
}

#[test]
fn saving_the_file_reruns_it() {
    let mut r = rig();
    r.app.goto(1);
    r.src.put("04.06i_integer_promotion", "p.c", "unsigned char b = 0xff;");
    let fx = no_prebuilds(r.app.on_changes(&[Change { dir: "04.06i_integer_promotion".into(), file: "p.c".into() }], false));
    let [Effect::Run(job)] = fx.as_slice() else { panic!("{fx:?}") };
    assert_eq!(r.app.code, "unsigned char b = 0xff;", "code reloads");
    assert_eq!(r.app.notice.as_deref(), Some("p.c gespeichert"));
    let job = job.clone();
    r.app.on_outcome(&job, ran("b: 255\n"));
    assert!(r.app.result().unwrap().from_save);
    assert_eq!(r.app.phase, Phase::Result);
}

#[test]
fn saving_in_another_example_follows_vs_code() {
    let mut r = rig();
    let fx = no_prebuilds(r.app.on_changes(&[Change { dir: "05.06m_ß".into(), file: "p.c".into() }], false));
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß");
    assert!(matches!(fx.as_slice(), [Effect::Run(_)]));
}

#[test]
fn git_pull_reloads_without_running() {
    let mut r = rig();
    r.app.goto(1);
    r.src.put("05.07a_neu", "p.c", "int main(void){}");
    let many: Vec<Change> =
        ["a", "b", "c", "d"].iter().map(|f| Change { dir: "04.06i_integer_promotion".into(), file: f.to_string() }).collect();
    assert!(no_prebuilds(r.app.on_changes(&many, false)).is_empty());
    assert_eq!(r.app.examples.len(), 4);
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion", "stays where he was");
    assert_eq!(r.app.pending_new, vec!["05.07a_neu".to_string()]);
    assert_eq!(r.app.notice, None);
}

#[test]
fn a_late_result_for_a_left_example_is_dropped() {
    let mut r = rig();
    r.app.goto(1);
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    let [Effect::Run(job)] = fx.as_slice() else { panic!() };
    let job = job.clone();
    r.app.on_key(Key::PageDown);
    r.app.on_outcome(&job, ran("x"));
    assert!(r.app.results.is_empty());
    assert_eq!(r.app.phase, Phase::Predict);
}

#[test]
fn open_ones_come_back_after_the_new_ones_and_then_it_is_all_done() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "x");
    run_with(&mut r.app, "b: 4294967295
");
    r.app.on_key(Key::Enter); // mismatch: open, on to the next new one
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß");
    r.app.goto(0);
    r.app.advance(); // skipped; 05.06m is still new
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß");
    r.app.advance(); // skipped; nothing new is left, the skipped one returns first in order
    assert_eq!(r.app.current().unwrap().name, "04.05d_command_chaining");
    r.app.advance();
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion", "then the open one");
    assert_eq!(r.app.state.cards["04.06i_integer_promotion"].last, Some(Mark::Open));
    r.app.finish_all();
    assert_eq!(r.app.phase, Phase::Done);
    r.app.on_key(Key::Quit);
    assert!(!r.marker.last.borrow().as_ref().unwrap().active);
}

#[test]
fn strg_r_starts_the_prediction_over_on_the_same_example() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 255");
    run_with(&mut r.app, "b: 4294967295
");
    assert!(r.app.resets_prediction());
    r.app.on_key(Key::Down);
    r.app.on_key(Key::Restart);
    assert_eq!((r.app.phase, r.app.input.text.as_str()), (Phase::Predict, ""));
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion");
    assert!(r.app.result().is_none(), "the old result goes too");
    assert!(r.app.state.cards.is_empty(), "von vorn records nothing");
    assert_eq!((r.app.task_off, r.app.result_off), (None, 0), "the task like a fresh visit");
    assert_eq!(r.marker.last.borrow().as_ref().unwrap().graded, 0);
    assert!(!r.app.resets_prediction(), "nothing left to reset");
}

#[test]
fn left_goes_to_the_example_before_and_right_skips_without_a_check() {
    let mut r = rig();
    r.app.goto(1);
    r.app.on_key(Key::Left);
    assert_eq!(r.app.idx, 0);
    assert!(r.app.state.cards.is_empty(), "going back records nothing");
    let name = r.app.current().unwrap().name.clone();
    r.app.on_key(Key::Right);
    assert_eq!(r.app.state.cards[&name].last, Some(Mark::Skipped));
    assert_eq!(crate::schedule::state_word(r.app.state.cards.get(&name)), "übersprungen");
    assert_ne!(r.app.current().unwrap().name, name);
}

#[test]
fn with_text_in_the_field_the_arrows_move_the_cursor() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "ab");
    r.app.on_key(Key::Left);
    r.app.on_key(Key::Right);
    r.app.on_key(Key::Left);
    assert_eq!((r.app.idx, r.app.input.cursor), (1, 1));
    assert!(r.app.state.cards.is_empty());
}

#[test]
fn enter_fills_the_slots_line_by_line_and_runs_on_the_last() {
    let mut r = rig();
    let mut c = Content::default();
    c.expected.insert("p.c".into(), "1\n2\n3".into());
    r.content.put("04.06i_integer_promotion", "c", c);
    r.app.goto(1);
    assert_eq!(r.app.slots(), 3, "one slot per output line");
    typed(&mut r.app, "1");
    assert!(no_prebuilds(r.app.on_key(Key::Enter)).is_empty(), "Enter goes to the next slot");
    typed(&mut r.app, "2");
    r.app.on_key(Key::Enter);
    typed(&mut r.app, "3");
    assert_eq!(r.app.input.text, "1\n2\n3");
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    assert!(matches!(fx.as_slice(), [Effect::Run(_)]), "the last slot runs: {fx:?}");
    // An empty line, or Enter before the end, runs at once: he is done typing.
    r.app.goto(1);
    typed(&mut r.app, "1");
    r.app.on_key(Key::ShiftEnter);
    let fx = no_prebuilds(r.app.on_key(Key::Enter));
    assert!(matches!(fx.as_slice(), [Effect::Run(_)]), "{fx:?}");
}

#[test]
fn enter_or_right_while_running_is_applied_with_the_result() {
    let mut r = rig();
    r.app.goto(1);
    for key in [Key::Enter, Key::Right] {
        r.app.goto(1);
        let fx = no_prebuilds(r.app.on_key(Key::Enter));
        let [Effect::Run(job)] = fx.as_slice() else { panic!("{fx:?}") };
        let job = job.clone();
        r.app.on_key(key);
        r.app.on_key(Key::Left); // does nothing while it runs
        assert_eq!(r.app.phase, Phase::Running);
        assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion", "not yet");
        r.app.on_outcome(&job, ran("b: 4294967295
"));
        assert_eq!(r.app.current().unwrap().name, "05.06m_ß", "{key:?}: weiter came with the result");
    }
    assert_eq!(r.marker.last.borrow().as_ref().unwrap().graded, 2);
}

#[test]
fn resumes_the_example_he_left() {
    let store = MemStore::default();
    {
        let mut r = rig_with(store.clone(), day(1));
        r.app.on_key(Key::PageDown);
        r.app.on_key(Key::PageDown);
        r.app.on_key(Key::Quit);
    }
    let r = rig_with(store, day(1));
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß");
}

#[test]
fn ctrl_backspace_in_the_field() {
    let mut r = rig();
    typed(&mut r.app, "a: 127 b: 255");
    r.app.on_key(Key::DeleteWord);
    assert_eq!(r.app.input.text, "a: 127 b: ");
}

pub(super) fn script(figures: &[&str]) -> Content {
    Content {
        // The figures are where the text has its `@fig` lines; the JSON list is not used.
        task: figures.iter().fold("Aufgabe".to_string(), |t, f| format!("{t}

@fig {f}")),
        ..Content::default()
    }
}

#[test]
fn content_loads_on_start_and_on_page_down() {
    let src = FakeSource::with(&[("04.05d_command_chaining", "p.c", "x"), ("04.06i_integer_promotion", "p.c", "y")]);
    let content = MemContent::default();
    content.put("04.05d_command_chaining", "c", script(&[]));
    let mut app = App::new(
        Box::new(src),
        Box::new(content.clone()),
        Box::new(MemStore::default()),
        Box::new(MemMarker::default()),
        day(5),
    )
    .unwrap();
    assert_eq!(app.content.as_ref().map(|c| c.task.as_str()), Some("Aufgabe"));
    app.on_key(Key::PageDown);
    assert_eq!(app.content, None);
    content.put("04.06i_integer_promotion", "c", script(&[]));
    app.on_key(Key::PageUp);
    app.on_key(Key::PageDown);
    assert!(app.content.is_some());
}

#[test]
fn the_figure_action_opens_the_figures_in_turn() {
    let mut r = rig();
    assert_eq!(no_prebuilds(r.app.on_key(Key::Figure)), vec![], "no content, nothing to open");
    assert_eq!(r.app.content, None);
    r.content.put("04.05d_command_chaining", "C:/c", script(&["a.png", "b.png"]));
    r.app.goto(0);
    let open = |app: &mut App| no_prebuilds(app.on_key(Key::Figure));
    assert_eq!(open(&mut r.app), vec![Effect::Open(PathBuf::from("C:/c").join("a.png"))]);
    assert_eq!(open(&mut r.app), vec![Effect::Open(PathBuf::from("C:/c").join("b.png"))]);
    assert_eq!(open(&mut r.app), vec![Effect::Open(PathBuf::from("C:/c").join("a.png"))]);
}

#[test]
fn the_figure_action_without_figures_does_nothing() {
    let mut r = rig();
    r.content.put("04.05d_command_chaining", "c", script(&[]));
    r.app.goto(0);
    assert_eq!(no_prebuilds(r.app.on_key(Key::Figure)), vec![]);
}

fn prebuilds(fx: &[Effect]) -> Vec<(String, String)> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Prebuild(j) => Some((j.example.clone(), j.file.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn showing_an_example_prebuilds_it_and_the_next_one() {
    let mut r = rig();
    r.app.take_prebuilds();
    let fx = r.app.on_key(Key::PageDown);
    let pre = prebuilds(&fx);
    assert_eq!(pre[0], ("04.06i_integer_promotion".to_string(), "p.c".to_string()));
    assert!(pre.contains(&("05.06m_ß".to_string(), "p.c".to_string())), "the next example too: {pre:?}");
    assert!(fx.iter().all(|e| matches!(e, Effect::Prebuild(_))), "prebuild never runs: {fx:?}");
}

#[test]
fn tab_prebuilds_the_other_file_and_enter_does_not() {
    let mut r = rig();
    r.app.take_prebuilds();
    assert_eq!(prebuilds(&r.app.on_key(Key::Tab)), [("04.05d_command_chaining".to_string(), "p2.c".to_string())]);
    assert!(prebuilds(&r.app.on_key(Key::Char('1'))).is_empty());
    assert!(prebuilds(&r.app.on_key(Key::Enter)).is_empty(), "the run itself builds");
}

#[test]
fn weiter_moves_on_and_prebuilds_what_comes_after() {
    let mut r = rig();
    r.app.goto(0);
    run_with(&mut r.app, "");
    r.app.take_prebuilds();
    let fx = r.app.on_key(Key::Enter);
    assert!(!prebuilds(&fx).is_empty(), "{fx:?}");
}

/// Regression (E2E): 30 quick Enter/weiter cycles ended at 27/30. A weiter key that arrives
/// before the worker answered was typed into the field or lost.
#[test]
fn quick_cycles_do_not_lose_weiters() {
    let names: Vec<String> = (1..=30).map(|i| format!("04.{i:02}a_x")).collect();
    let files: Vec<(&str, &str, &str)> = names.iter().map(|n| (n.as_str(), "p.c", "int main(void){return 1;}")).collect();
    let src = FakeSource::with(&files);
    let mut app = App::new(Box::new(src), Box::new(MemContent::default()), Box::new(MemStore::default()), Box::new(MemMarker::default()), day(5)).unwrap();
    for _ in 0..30 {
        let fx = no_prebuilds(app.on_key(Key::Enter));
        let [Effect::Run(job)] = fx.as_slice() else { panic!("expected a run, got {fx:?}") };
        let job = job.clone();
        app.on_key(Key::Right); // pressed before the answer is back
        app.on_outcome(&job, ran("x\n"));
    }
    assert_eq!(app.state.cards.len(), 30, "every example was recorded once");
}
