//! The Esc menu: opening, the letters, availability, and the keys that were removed.

use super::tests::*;
use super::*;
use crate::course::RepoMsg;

fn open_menu(r: &mut Rig) {
    r.app.on_key(Key::Menu);
    assert!(r.app.menu);
}

fn letters(app: &App) -> String {
    app.menu_items().iter().map(|i| i.letter).collect()
}

#[test]
fn esc_opens_the_menu_and_esc_closes_it_and_nothing_quits() {
    let mut r = rig();
    assert!(no_prebuilds(r.app.on_key(Key::Menu)).is_empty());
    assert!(r.app.menu);
    assert!(no_prebuilds(r.app.on_key(Key::Menu)).is_empty());
    assert!(!r.app.menu);
    assert_eq!(r.app.phase, Phase::Predict);
}

#[test]
fn ctrl_c_quits_at_once_even_with_the_menu_open() {
    let mut r = rig();
    assert!(r.app.on_key(Key::Quit).contains(&Effect::Quit));
    let mut r = rig();
    open_menu(&mut r);
    assert!(r.app.on_key(Key::Quit).contains(&Effect::Quit));
}

#[test]
fn letters_work_only_inside_the_menu() {
    let mut r = rig();
    r.app.on_key(Key::Char('q'));
    assert_eq!(r.app.input.text, "q", "outside the menu a letter is typed");
    let mut r = rig();
    open_menu(&mut r);
    assert!(r.app.on_key(Key::Char('q')).contains(&Effect::Quit));
}

#[test]
fn each_letter_does_its_action_and_closes_the_menu() {
    let mut r = rig();
    open_menu(&mut r);
    r.app.on_key(Key::Char('l'));
    assert!(r.app.list.is_some() && !r.app.menu);

    let mut r = rig();
    open_menu(&mut r);
    assert!(r.app.on_key(Key::Char('h')).contains(&Effect::Pull));
    assert!(!r.app.menu);

    let mut r = rig();
    open_menu(&mut r);
    let fx = no_prebuilds(r.app.on_key(Key::Char('e')));
    assert!(matches!(&fx[..], [Effect::Edit { path, line: 1 }] if path.ends_with("04.05d_command_chaining/p1.c")), "{fx:?}");
    assert!(!r.app.menu);
    assert_eq!(r.app.input.text, "", "the letter is not typed");
}

#[test]
fn unavailable_actions_are_absent_and_their_letters_do_nothing() {
    let mut r = rig();
    assert_eq!(letters(&r.app), "lehq", "no figure, nothing to restart or undo");
    open_menu(&mut r);
    for c in ['b', 'a', 'r', 'z'] {
        assert!(r.app.on_key(Key::Char(c)).is_empty());
        assert!(r.app.menu, "{c} is not an action: the menu stays");
    }
    r.app.on_key(Key::Char('x'));
    assert!(r.app.menu);
    assert_eq!(r.app.input.text, "");
}

#[test]
fn figures_restart_and_undo_appear_when_they_exist() {
    let mut r = rig();
    r.content.put("04.05d_command_chaining", "C:/c", script(&["a.png"]));
    r.app.goto(0);
    assert_eq!(letters(&r.app), "lebhq", "one figure: open it, no next");
    r.content.put("04.05d_command_chaining", "C:/c", script(&["a.png", "b.png"]));
    r.app.goto(0);
    assert_eq!(letters(&r.app), "lebahq");
    r.app.restored = Some((PathBuf::from("p.c"), PathBuf::from("b")));
    assert!(letters(&r.app).contains('z'));
    r.app.can_restore = true;
    r.app.restored = None;
    // Only write tasks can start over.
    assert!(!letters(&r.app).contains('r'));
}

#[test]
fn the_pull_status_is_unknown_none_or_a_count() {
    let mut r = rig();
    let status = |a: &App| a.menu_items().into_iter().find(|i| i.letter == 'h').unwrap().status;
    assert_eq!(status(&r.app), None);
    r.app.on_repo(RepoMsg::News(Some(0)));
    assert_eq!(status(&r.app).as_deref(), Some("keine neuen"));
    r.app.on_repo(RepoMsg::News(Some(3)));
    assert_eq!(status(&r.app).as_deref(), Some("3 neue"));
    r.app.on_repo(RepoMsg::News(None));
    assert_eq!(status(&r.app), None, "a failed check is unknown again");
}

#[test]
fn a_click_key_on_a_row_does_the_same_as_its_letter() {
    let mut r = rig();
    open_menu(&mut r);
    // Clicks arrive as the action's own key.
    assert!(r.app.on_key(Key::Pull).contains(&Effect::Pull));
    assert!(!r.app.menu);
}

#[test]
fn esc_closes_the_list_first_and_the_menu_opens_with_the_next_esc() {
    let mut r = rig();
    r.app.on_key(Key::List);
    r.app.on_key(Key::Menu);
    assert!(r.app.list.is_none() && !r.app.menu);
    r.app.on_key(Key::Menu);
    assert!(r.app.menu);
}

#[test]
fn the_done_screen_has_a_menu_without_file_actions() {
    let mut r = rig();
    for _ in 0..3 {
        r.app.advance();
    }
    assert_eq!(r.app.phase, Phase::Done);
    open_menu(&mut r);
    assert_eq!(letters(&r.app), "lhq");
}
