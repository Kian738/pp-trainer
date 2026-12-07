//! VS Code open on entering a write task, the example list (Strg+L) and the course pull results.

use super::tests::*;
use super::*;
use crate::course::RepoMsg;

/// Index of `05.06m_ß`, the one write task in the rig.
const WRITE: usize = 2;
const PREDICT: usize = 1;

fn opens(fx: &[Effect]) -> Vec<&PathBuf> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Edit { path, .. } => Some(path),
            _ => None,
        })
        .collect()
}

#[test]
fn esc_empties_the_filter_first_and_enter_on_no_match_stays() {
    let mut r = rig();
    r.app.on_key(Key::List);
    for c in "zz qq".chars() {
        r.app.on_key(Key::Char(c));
    }
    r.app.on_key(Key::DeleteWord);
    assert_eq!(r.app.list.as_ref().unwrap().filter, "zz ");
    let at = r.app.idx;
    assert!(r.app.on_key(Key::Enter).is_empty());
    assert!(r.app.list.is_some() && r.app.idx == at, "nothing matches: Enter goes nowhere");
    r.app.on_key(Key::Menu);
    assert!(r.app.list.as_ref().is_some_and(|l| l.filter.is_empty()), "Esc empties the filter");
    r.app.on_key(Key::Menu);
    assert!(r.app.list.is_none(), "the second Esc closes");
}

#[test]
fn a_write_task_opens_once_per_visit_in_vscode() {
    let mut r = rig();
    r.app.set_vscode(true);
    r.app.goto(WRITE);
    assert!(opens(&r.app.take_effects()).is_empty(), "the probe has not answered yet");
    r.app.code_probe = Some(true);
    let fx = r.app.take_effects();
    assert!(matches!(&opens(&fx)[..], [p] if p.ends_with("05.06m_ß/p.c")), "{fx:?}");
    assert!(opens(&r.app.take_effects()).is_empty(), "once per visit");
    r.app.goto(WRITE);
    assert_eq!(opens(&r.app.take_effects()).len(), 1, "a new visit opens it again");
}

#[test]
fn entering_a_write_task_by_key_opens_it_too() {
    let mut r = rig();
    r.app.set_vscode(true);
    r.app.code_probe = Some(true);
    r.app.goto(0);
    assert!(opens(&r.app.take_effects()).is_empty(), "predict tasks never open");
    let fx = r.app.on_key(Key::PageDown);
    assert!(opens(&fx).is_empty(), "next is a predict task");
    let fx = r.app.on_key(Key::PageDown);
    assert_eq!(opens(&fx).len(), 1, "PageDown into the write task opens it: {fx:?}");
}

#[test]
fn outside_vscode_nothing_opens() {
    let mut r = rig();
    r.app.code_probe = Some(true);
    r.app.goto(WRITE);
    assert!(opens(&r.app.take_effects()).is_empty());
}

#[test]
fn a_failed_probe_drops_the_automatic_open() {
    let mut r = rig();
    r.app.set_vscode(true);
    r.app.code_probe = Some(false);
    r.app.goto(WRITE);
    assert!(opens(&r.app.take_effects()).is_empty());
}

#[test]
fn ctrl_l_opens_the_list_on_the_current_example_and_enter_goes() {
    let mut r = rig();
    r.app.goto(PREDICT);
    r.app.on_key(Key::List);
    assert_eq!(r.app.list.as_ref().unwrap().selected(), PREDICT);
    r.app.on_key(Key::Down);
    r.app.on_key(Key::Down);
    assert_eq!(r.app.list.as_ref().unwrap().selected(), WRITE, "the rows of the list move the cursor");
    r.app.on_key(Key::Char('x'));
    assert!(r.app.input.text.is_empty(), "letters do not reach the prediction while the list is open");
    assert_eq!(r.app.list.as_ref().unwrap().filter, "x", "they filter the list");
    r.app.on_key(Key::Backspace);
    r.app.on_key(Key::Enter);
    assert!(r.app.list.is_none());
    assert_eq!(r.app.idx, WRITE);
}

#[test]
fn esc_closes_the_list_and_does_not_open_the_menu() {
    let mut r = rig();
    r.app.on_key(Key::List);
    let fx = r.app.on_key(Key::Menu);
    assert!(!fx.contains(&Effect::Quit));
    assert!(r.app.list.is_none() && !r.app.menu);
    assert_eq!(r.app.idx, 0, "the example stays");
}

#[test]
fn a_pull_request_asks_for_a_pull_and_results_arrive_in_the_header_state() {
    let mut r = rig();
    assert!(r.app.on_key(Key::Pull).contains(&Effect::Pull));
    r.app.on_repo(RepoMsg::News(Some(2)));
    assert_eq!(r.app.repo.news, 2);
    r.app.on_repo(RepoMsg::Pulled(Err("Holen nicht möglich: x".into())));
    assert_eq!(r.app.repo.message.as_deref(), Some("Holen nicht möglich: x"));
    assert_eq!(r.app.repo.news, 2, "a refused pull keeps the count");
    r.app.on_repo(RepoMsg::Pulled(Ok(crate::course::PullReport { commits: 3, kept: vec![] })));
    assert!(r.app.repo.done.is_some(), "the visit says what was pulled");
    assert_eq!((r.app.repo.news, r.app.repo.message.clone()), (0, None), "the news notice is gone");
    r.app.goto(0);
    let repo = &r.app.repo;
    assert_eq!((repo.news, repo.message.as_ref(), repo.done.as_ref()), (0, None, None), "the next visit is quiet again");
}

#[test]
fn menu_x_runs_a_write_task_as_it_is_without_a_save() {
    let mut r = rig();
    r.app.goto(WRITE);
    r.app.take_effects();
    let fx = r.app.on_key(Key::Run);
    assert!(fx.iter().any(|e| matches!(e, Effect::Run(_))), "{fx:?}");
    assert_eq!(r.app.phase, Phase::Running);
    assert!(r.app.notice.is_none(), "no \"gespeichert\": nothing was saved");
    r.app.goto(PREDICT);
    r.app.take_effects();
    let fx = r.app.on_key(Key::Run);
    assert!(!fx.iter().any(|e| matches!(e, Effect::Run(_))), "a prediction runs with Enter only");
}
