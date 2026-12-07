//! The read mark's handle: dragged back, kept, taken back with Strg+Z.

use super::*;
use super::tests_reader::{opened, shot};

#[test]
fn a_mark_that_went_too_far_is_dragged_back_and_strg_z_restores_it() {
    let mut a = opened();
    shot(&a, 110, 32);
    let last = a.script.as_ref().unwrap().items.len() - 1;
    a.reader.as_ref().unwrap().seen.set(last);
    let (screen, _) = shot(&a, 110, 32);
    assert!(screen.contains('━'), "the handle is drawn:\n{screen}");
    let view = a.reader.as_ref().unwrap().view.get();
    let cell = a.read_mark_cell(view).expect("a handle");
    a.reader_press(reader::BODY_TOP + cell as u16);
    assert!(a.read_mark_held(), "pressing the handle grabs the mark, not the thumb");
    assert!(a.reader_drag_to(reader::BODY_TOP + 2));
    let moved = a.reader.as_ref().unwrap().seen.get();
    assert!(moved < last, "the mark follows live: {moved}");
    assert!(a.toast().is_some_and(|t| t.starts_with("Lesemarke: S.")));
    assert!(a.end_drag());
    let line = |a: &App, b: usize| a.script.as_ref().unwrap().items[b].line;
    assert_eq!(a.state.script_read, Some(line(&a, moved)), "release keeps it");
    a.on_key(Key::Undo);
    assert_eq!(a.reader.as_ref().unwrap().seen.get(), last);
    assert_eq!(a.state.script_read, Some(line(&a, last)), "Strg+Z puts the old mark back");
}

#[test]
fn a_press_on_the_track_away_from_the_handle_still_moves_the_view() {
    let mut a = opened();
    shot(&a, 110, 32);
    let view = a.reader.as_ref().unwrap().view.get();
    a.reader_press(reader::BODY_TOP + view as u16 - 1);
    assert!(!a.read_mark_held());
    assert!(a.reader_dragging());
}
