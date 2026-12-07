//! Pointer tests on the drawn screen: hover styles, clicks that do what their key does, the F1
//! box, the list rows, the path and the Kursrepo notice in the header.

use super::*;
use crate::app::{App, Effect, Hover, Key};
use crate::catalog::fake::FakeSource;
use crate::content::fake::MemContent;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use chrono::NaiveDate;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Modifier;

const P: &str = "int main(void)\n{\n\treturn 0;\n}\n";

fn app() -> App {
    let src = FakeSource::with(&[("04.06i_integer_promotion", "p.c", P), ("05.06m_zwei", "p.c", "int main(void) { return 1; }\n")]);
    let day = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
    App::new(Box::new(src), Box::new(MemContent::default()), Box::new(MemStore::default()), Box::new(MemMarker::default()), day).unwrap()
}

/// The hits and the buffer of one frame.
/// The effects without the background compiles that come with every visit.
fn not_prebuild(v: Vec<Effect>) -> Vec<Effect> {
    v.into_iter().filter(|e| !matches!(e, Effect::Prebuild(_))).collect()
}

fn frame(app: &App, w: u16, h: u16) -> (Hits, Buffer) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut hits = Hits::default();
    t.draw(|f| hits = draw(f, app)).unwrap();
    (hits, t.backend().buffer().clone())
}

/// The top-left cell of the first button for `key`.
fn at(hits: &Hits, key: Key) -> (u16, u16) {
    let (r, _) = hits.buttons.iter().find(|(_, k)| *k == key).unwrap_or_else(|| panic!("no button for {key:?}"));
    (r.x, r.y)
}

#[test]
fn hovering_a_button_draws_it_reversed_and_only_a_change_redraws() {
    let mut app = app();
    let (hits, _) = frame(&app, 110, 32);
    let (x, y) = at(&hits, Key::Enter);
    assert!(app.on_hover(hits.spot(x, y)), "the first hover changes the screen");
    assert!(!app.on_hover(hits.spot(x, y)), "the same target again: no redraw");
    let (_, buf) = frame(&app, 110, 32);
    assert!(buf[(x, y)].modifier.contains(Modifier::REVERSED), "the hovered button is reversed");
    assert!(app.on_hover(None), "leaving changes the screen back");
    let (_, buf) = frame(&app, 110, 32);
    assert!(!buf[(x, y)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn a_click_on_a_button_does_what_its_key_does() {
    let mut by_click = app();
    let (hits, _) = frame(&by_click, 110, 32);
    let (x, y) = at(&hits, Key::Enter);
    let clicked = not_prebuild(by_click.on_click(hits.spot(x, y)));
    let by_key = not_prebuild(app().on_key(Key::Enter));
    assert_eq!(clicked, by_key);
    assert!(matches!(clicked.as_slice(), [Effect::Run(_)]), "{clicked:?}");
}

#[test]
fn a_click_on_the_path_opens_the_editor_like_the_key() {
    let mut app = app();
    let (hits, _) = frame(&app, 110, 32);
    // The path sits in the header row (row 1), the footer's own F4 button is lower.
    let (r, _) = hits.buttons.iter().find(|(r, k)| *k == Key::Open && r.y == 1).expect("path is clickable");
    let (x, y) = (r.x, r.y);
    let by_click = not_prebuild(app.on_click(hits.spot(x, y)));
    let by_key = not_prebuild(app.on_key(Key::Open));
    assert_eq!(by_click, by_key);
    assert!(matches!(by_click.as_slice(), [Effect::Edit { .. }]), "{by_click:?}");
}

#[test]
fn the_kursrepo_notice_pulls_when_clicked() {
    let mut app = app();
    app.repo.news = 2;
    let (hits, _) = frame(&app, 110, 32);
    let (x, y) = at(&hits, Key::Pull);
    assert_eq!(not_prebuild(app.on_click(hits.spot(x, y))), vec![Effect::Pull]);
}

#[test]
fn a_click_outside_the_menu_closes_it_and_inside_does_nothing() {
    let mut app = app();
    app.on_key(Key::Menu);
    let (hits, _) = frame(&app, 110, 32);
    let r = hits.menu;
    assert!(r.width > 0, "the box is drawn");
    assert_eq!(hits.spot(r.x + 2, r.y + r.height - 2), None, "inside, off the rows: nothing");
    assert!(app.on_click(None).is_empty() && app.menu, "nothing is pointed at: still open");
    assert!(app.on_click(hits.spot(0, 31)).is_empty());
    assert!(!app.menu, "outside closes the box");
}

#[test]
fn hovering_a_list_row_marks_it_without_moving_the_cursor_and_a_click_opens_it() {
    let mut app = app();
    app.open_list();
    let (hits, _) = frame(&app, 110, 32);
    let row = app.list.as_ref().unwrap().rows.iter().position(|r| matches!(r, crate::list::Row::Item(i) if i.idx == 1)).unwrap();
    let (r, _) = hits.rows.iter().find(|(_, i)| *i == row).expect("the row is on screen");
    let spot = hits.spot(r.x + 1, r.y);
    assert_eq!(spot, Some(Hover::Row(row)));
    let before = app.list.as_ref().unwrap().cursor;
    assert!(app.on_hover(spot));
    assert_eq!(app.list.as_ref().unwrap().cursor, before, "a nudged mouse never steals the selection");
    let (_, buf) = frame(&app, 110, 32);
    assert!(buf[(r.x + 4, r.y)].modifier.contains(ratatui::style::Modifier::BOLD), "the hovered row is bold");
    assert!(app.keys_take_over(), "a key clears the mark");
    assert_eq!(app.hover, None);
    assert!(!app.keys_take_over(), "nothing left to clear");
    app.on_hover(spot);
    app.on_click(spot);
    assert!(app.list.is_none(), "the click closes the list");
    assert_eq!(app.idx, 1, "and opens the example");
}

#[test]
fn a_click_outside_the_list_closes_it() {
    let mut app = app();
    app.open_list();
    let (hits, _) = frame(&app, 110, 32);
    assert_eq!(hits.spot(0, 0), Some(Hover::Outside));
    app.on_click(hits.spot(0, 0));
    assert!(app.list.is_none());
}

/// Regression: the "Esc Menü" hint sits on the right end of the footer; a wide button before it
/// (a long hint, "von vorn") used to win the hit test over the cells they shared.
#[test]
fn the_menu_hint_is_never_covered_by_an_earlier_footer_button() {
    let mut app = app();
    app.hint = Some("ein sehr langer Hinweis der bis weit nach rechts reicht und den Rest des Fusses fuellt ·····".to_string());
    for w in [56u16, 60, 80, 110] {
        let (hits, _) = frame(&app, w, 24);
        let (r, _) = hits.buttons.iter().find(|(_, k)| *k == Key::Menu).expect("the hint is a button");
        for (other, k) in hits.buttons.iter().filter(|(_, k)| *k != Key::Menu) {
            assert!(other.right() <= r.x || other.y != r.y, "{k:?} overlaps the menu hint at width {w}");
        }
        assert_eq!(hits.spot(r.x, r.y), Some(Hover::Key(Key::Menu)), "width {w}");
        assert_eq!(hits.spot(r.right() - 1, r.y), Some(Hover::Key(Key::Menu)), "width {w}");
    }
}

/// Regression: after a good pull the header says what came, for this visit only, and the
/// "neue Beispiele" notice is gone.
#[test]
fn a_good_pull_is_reported_in_the_header_for_one_visit() {
    let mut app = app();
    app.repo.news = 2;
    app.on_repo(crate::course::RepoMsg::Pulled(Ok(crate::course::PullReport { commits: 2, kept: vec![("a/p.c".into(), "a/p.c.meins".into())] })));
    let (_, buf) = frame(&app, 140, 24);
    let s = (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n");
    assert!(s.contains("deine Fassung von a/p.c liegt in a/p.c.meins"), "{s}");
    assert!(!s.contains("neue Beispiele ·"), "the notice is gone");
}

/// A resting pointer follows the screen: the hover is recomputed, the list cursor is left alone.
#[test]
fn rehover_follows_the_screen_without_moving_the_list_cursor() {
    let mut app = app();
    app.open_list();
    let before = app.list.as_ref().unwrap().cursor;
    app.on_hover(Some(Hover::Outside));
    assert!(app.rehover(Some(Hover::Row(3))), "rows scrolling under a still pointer are not hovered");
    assert_eq!(app.hover, None);
    assert_eq!(app.list.as_ref().unwrap().cursor, before, "keys own the cursor");
    assert!(!app.rehover(Some(Hover::Row(3))), "no change, no redraw");
    app.on_hover(Some(Hover::Outside));
    app.on_key(Key::Quit);
    assert!(app.rehover(None), "the box closed: the stale hover goes");
    assert_eq!(app.hover, None);
}

#[test]
fn the_pulse_redraws_only_while_the_dot_is_on_screen() {
    let mut app = app();
    assert!(!app.pulses(), "a predict task has no dot");
    app.still = true;
    assert!(!app.pulses(), "a still screen needs no redraw");
}

/// The divider between code and task: grabbed, dragged live, snaps back near the automatic
/// width, kept on release, and both columns stay usable.
#[test]
fn the_divider_drags_live_snaps_to_auto_and_is_kept() {
    let mut app = app();
    let (hits, _) = frame(&app, 110, 32);
    let d = hits.divider;
    assert_eq!(d.width, 2, "two columns to grab");
    assert_eq!(hits.spot(d.x, d.y + 3), Some(Hover::Divider));
    assert!(!app.drag_to(60, hits.auto_code), "no drag without a press");
    app.on_click(Some(Hover::Divider));
    assert!(app.dragging);
    assert!(app.drag_to(hits.auto_code + 20, hits.auto_code));
    let (wide, _) = frame(&app, 110, 32);
    assert_eq!(wide.code.width, hits.auto_code + 20, "the code column follows the pointer");
    assert!(app.drag_to(hits.auto_code + 1, hits.auto_code), "near auto");
    assert_eq!(app.state.code_width, None, "snaps to the automatic width");
    app.drag_to(500, hits.auto_code);
    assert!(app.end_drag());
    assert!(!app.dragging);
    let (clamped, _) = frame(&app, 110, 32);
    assert_eq!(clamped.panel.width, crate::ui::measure::MIN_DRAG, "the task column keeps its minimum");
}
