use super::*;
use crate::catalog::fake::FakeSource;
use crate::exec::Ran;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

struct Rig {
    app: App,
    src: FakeSource,
    store: MemStore,
    marker: MemMarker,
}

fn rig_with(store: MemStore, today: NaiveDate) -> Rig {
    let src = FakeSource::with(&[
        ("04.05d_command_chaining", "p1.c", "int main(void){ return 0; }"),
        ("04.05d_command_chaining", "p2.c", "int main(void){ return 1; }"),
        ("04.06i_integer_promotion", "p.c", "char b = 0xff;\nprintf(\"b: %u\\n\", b);"),
        ("05.06m_ß", "p.c", "printf(\"ß: %s\\n\", \"ToDo: Hier Hex-Werte einfügen\");"),
    ]);
    let marker = MemMarker::default();
    let app = App::new(Box::new(src.clone()), Box::new(store.clone()), Box::new(marker.clone()), today).unwrap();
    Rig { app, src, store, marker }
}

fn rig() -> Rig {
    rig_with(MemStore::default(), day(5))
}

fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| {
        app.on_key(Key::Char(c));
    });
}

fn ran(stdout: &str) -> Outcome {
    Outcome { run: Some(Ran { stdout: stdout.into(), code: Some(0), ..Ran::default() }), ..Outcome::default() }
}

/// Enter, then the worker answers with `stdout`.
fn run_with(app: &mut App, stdout: &str) -> Job {
    let fx = app.on_key(Key::Enter);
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
fn predict_run_compare_grade() {
    let mut r = rig();
    r.app.goto(1);
    typed(&mut r.app, "b: 255");
    let job = run_with(&mut r.app, "b: 4294967295\n");
    assert!(job.path.ends_with("04.06i_integer_promotion/p.c"));
    assert_eq!(r.app.phase, Phase::Result);
    let res = r.app.result().unwrap();
    assert_eq!(res.prediction, "b: 255");
    assert!(!res.comparison.as_ref().unwrap().exact());
    assert_eq!(r.app.suggested(), Grade::Nochmal);
    r.app.on_key(Key::Enter);
    let saved = r.store.saved.borrow().clone().unwrap();
    let card = &saved.cards["04.06i_integer_promotion"];
    assert_eq!((card.last, card.due), (Some(Grade::Nochmal), Some(day(8))));
    assert_eq!(r.app.current().unwrap().name, "05.06m_ß", "moves on to the next new one");
    assert_eq!(r.marker.last.borrow().as_ref().unwrap().graded, 1);
}

#[test]
fn just_thinking_suggests_gewusst() {
    let mut r = rig();
    r.app.goto(1);
    run_with(&mut r.app, "b: 4294967295\n");
    assert_eq!(r.app.result().unwrap().comparison, None);
    assert_eq!(r.app.suggested(), Grade::Gewusst);
    r.app.on_key(Key::Right);
    let saved = r.store.saved.borrow().clone().unwrap();
    assert_eq!(saved.cards["04.06i_integer_promotion"].due, None);
}

#[test]
fn arrows_and_letters_grade_only_on_the_result() {
    let mut r = rig();
    r.app.goto(1);
    r.app.on_key(Key::Char('n'));
    r.app.on_key(Key::Left);
    assert_eq!(r.app.input.text, "n", "in the field, n is a letter and ← moves the cursor");
    assert_eq!(r.app.input.cursor, 0);
    assert!(r.store.saved.borrow().as_ref().unwrap().cards.is_empty());
}

#[test]
fn multi_file_enter_walks_the_files_before_grading() {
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
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion", "all ran: Enter grades");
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
    let fx = r.app.on_changes(&[Change { dir: "04.06i_integer_promotion".into(), file: "p.c".into() }], false);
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
    let fx = r.app.on_changes(&[Change { dir: "05.06m_ß".into(), file: "p.c".into() }], false);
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
    assert!(r.app.on_changes(&many, false).is_empty());
    assert_eq!(r.app.examples.len(), 4);
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion", "stays where he was");
    assert_eq!(r.app.notice.as_deref(), Some("1 neue Beispiele"));
}

#[test]
fn a_late_result_for_a_left_example_is_dropped() {
    let mut r = rig();
    r.app.goto(1);
    let fx = r.app.on_key(Key::Enter);
    let [Effect::Run(job)] = fx.as_slice() else { panic!() };
    let job = job.clone();
    r.app.on_key(Key::PageDown);
    r.app.on_outcome(&job, ran("x"));
    assert!(r.app.results.is_empty());
    assert_eq!(r.app.phase, Phase::Predict);
}

#[test]
fn due_returns_come_first_on_start_and_all_done_shows_done() {
    let store = MemStore::default();
    {
        let mut r = rig_with(store.clone(), day(1));
        r.app.goto(1);
        r.app.grade(Grade::Nochmal); // back on the 4th
        r.app.goto(0);
        r.app.grade(Grade::Gewusst);
        r.app.goto(2);
        r.app.grade(Grade::Gewusst);
        assert_eq!(r.app.phase, Phase::Done, "the 04.06i return is not due yet");
        r.app.on_key(Key::Quit);
        assert!(!r.marker.last.borrow().as_ref().unwrap().active);
    }
    let r = rig_with(store, day(4));
    assert_eq!(r.app.current().unwrap().name, "04.06i_integer_promotion");
    assert_eq!(r.app.phase, Phase::Predict);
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
fn help_closes_on_any_key_and_open_points_at_the_file() {
    let mut r = rig();
    r.app.on_key(Key::Help);
    assert!(r.app.help);
    r.app.on_key(Key::Char('x'));
    assert!(!r.app.help);
    assert_eq!(r.app.input.text, "", "the closing key is not typed");
    // Regression (real run): Esc on the help overlay quit pp instead of closing it.
    r.app.on_key(Key::Help);
    assert!(r.app.on_key(Key::Quit).is_empty());
    assert!(!r.app.help);
    let fx = r.app.on_key(Key::Open);
    assert!(matches!(&fx[..], [Effect::Open(p)] if p.ends_with("04.05d_command_chaining/p1.c")));
}

#[test]
fn ctrl_backspace_in_the_field() {
    let mut r = rig();
    typed(&mut r.app, "a: 127 b: 255");
    r.app.on_key(Key::DeleteWord);
    assert_eq!(r.app.input.text, "a: 127 b: ");
}
