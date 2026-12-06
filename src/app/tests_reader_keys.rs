//! The reader's scrolling, the scrollbar drag and the copy click.

use super::tests_reader::*;
use super::*;
use crate::clipboard::fake::Fake;
use crate::reader as rd;
use ratatui::style::Modifier;

fn opened_at_top() -> App {
    let mut a = reader_app();
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    shot(&a, 110, 32);
    a.on_key(Key::Home);
    a
}

fn dims(a: &App) -> (usize, usize) {
    let r = a.reader.as_ref().unwrap();
    (a.reader_view().unwrap().0.rows.len(), r.view.get())
}

#[test]
fn the_scroll_keys_move_by_a_row_a_page_or_to_the_ends() {
    let mut a = opened_at_top();
    let (total, view) = dims(&a);
    assert_eq!(view, 30, "the frame is 32 rows: header and footer take two");
    a.on_key(Key::Down);
    assert_eq!(top(&a), 1);
    a.on_key(Key::PageDown);
    assert_eq!(top(&a), 1 + view - 2);
    a.on_key(Key::PageUp);
    assert_eq!(top(&a), 1);
    a.on_key(Key::Char(' '));
    assert_eq!(top(&a), 1 + view - 2, "space is a page too");
    a.on_key(Key::End);
    assert_eq!(top(&a), total - view);
    a.on_key(Key::Down);
    assert_eq!(top(&a), total - view, "the end stops");
    a.on_key(Key::Home);
    a.on_key(Key::Up);
    assert_eq!(top(&a), 0);
    for _ in 0..3 {
        a.on_key(Key::ScrollDown);
    }
    assert_eq!(top(&a), 3, "a wheel notch is three of these in the shell");
}

#[test]
fn the_wheel_scrolls_the_reader_wherever_the_pointer_is_but_only_the_open_list_when_there_is_one() {
    let mut a = opened_at_top();
    let (_, hits) = shot(&a, 110, 32);
    assert_eq!(hits.wheel(2, 2, false), Some(Key::ScrollDown));
    assert_eq!(hits.wheel(109, 20, true), Some(Key::ScrollUp));
    a.on_key(Key::List);
    let (_, hits) = shot(&a, 110, 32);
    assert_eq!(hits.wheel(0, 0, false), None, "outside the list");
    assert_eq!(hits.wheel(hits.list.x + 3, hits.list.y + 3, false), Some(Key::ScrollDown));
}

#[test]
fn a_new_width_keeps_the_block_at_the_top() {
    let mut a = opened_at_top();
    a.on_key(Key::PageDown);
    a.on_key(Key::PageDown);
    let block = |a: &App| a.reader_view().unwrap().0.rows[top(a)].block;
    let before = block(&a);
    shot(&a, 60, 24);
    assert_eq!(block(&a), before);
    shot(&a, 110, 32);
    assert_eq!(block(&a), before);
}

// ---- the scrollbar ------------------------------------------------------------------------

fn head_text(a: &App) -> String {
    let (doc, _) = a.reader_view().unwrap();
    doc.rows[top(a)].head.map(|i| doc.heads[i].text()).unwrap_or_default()
}

#[test]
fn dragging_the_thumb_moves_the_text_and_the_header_live_and_letting_go_commits() {
    let mut a = opened_at_top();
    let (total, view) = dims(&a);
    let (_, hits) = shot(&a, 110, 32);
    assert_eq!(hits.spot(109, 5), Some(Hover::Scrollbar));
    let first_head = head_text(&a);
    a.reader_press(1);
    assert!(a.reader_dragging());
    assert_eq!(top(&a), 0, "pressing on the thumb does not move it");
    assert!(a.reader_drag_to(1 + 20));
    let t = top(&a);
    assert!(t > 0, "the text follows the pointer");
    let (s, _) = shot(&a, 110, 32);
    let header = s.lines().next().unwrap();
    assert!(header.contains(&head_text(&a)), "{header}");
    assert_ne!(head_text(&a), first_head, "the header names the section under the thumb");
    assert!(top(&a) <= total - view);
    // Letting go keeps it.
    assert!(a.end_drag());
    assert!(!a.reader_dragging());
    assert_eq!(top(&a), t);
    assert!(!a.end_drag());
}

#[test]
fn near_a_heading_the_thumb_snaps_to_it() {
    let mut a = opened_at_top();
    let (total, view) = dims(&a);
    let (doc, _) = a.reader_view().unwrap();
    let heads: Vec<usize> = doc.heads.iter().filter(|h| h.level <= 2).map(|h| h.row).collect();
    a.reader_press(1);
    let tol = (total / view).max(1);
    let mut snapped = 0;
    for y in 1..=(view as u16) {
        a.reader_drag_to(y);
        let raw = rd::top_for(y as usize - 1, total, view, view).min(total - view);
        if heads.contains(&top(&a)) && top(&a) != raw {
            snapped += 1;
            assert!(top(&a).abs_diff(raw) <= tol);
        }
    }
    assert!(snapped > 0, "some pointer position lands on a heading it did not reach");
    a.end_drag();
}

#[test]
fn a_click_on_the_track_jumps_there_and_the_bottom_reaches_the_end() {
    let mut a = opened_at_top();
    a.reader_press(25);
    assert!(a.reader_dragging());
    let t = top(&a);
    assert!(t > 0, "the thumb's middle went under the pointer");
    a.end_drag();
    assert_eq!(top(&a), t);
    a.reader_press(25);
    a.reader_drag_to(40);
    assert_eq!(top(&a), dims(&a).0 - dims(&a).1);
    a.end_drag();
}

// ---- copy ---------------------------------------------------------------------------------

/// Scrolls so that the terminal box is in the middle of the screen.
fn to_commands(a: &mut App) {
    let k = a.reader_view().unwrap().0.rows.iter().position(|r| r.action.is_some()).unwrap();
    for _ in 0..k.saturating_sub(3) {
        a.on_key(Key::Down);
    }
}

fn command_rows(a: &App) -> Vec<(ratatui::layout::Rect, usize)> {
    shot(a, 110, 32).1.actions
}

#[test]
fn clicking_a_command_copies_it_alone_and_the_footer_says_so() {
    let mut a = opened_at_top();
    to_commands(&mut a);
    let (fake, texts) = Fake::new(true);
    a.set_clipboard(Box::new(fake));
    let rows = command_rows(&a);
    assert_eq!(rows.len(), 2, "both command lines of the terminal box: {rows:?}");
    let (r, i) = rows[0];
    let (_, hits) = shot(&a, 110, 32);
    assert_eq!(hits.spot(r.x + 4, r.y), Some(Hover::Action(i)));
    assert!(a.on_click(Some(Hover::Action(i))).is_empty());
    assert_eq!(*texts.borrow(), vec!["gcc -o hallo hallo.c".to_string()], "no prompt, no comment");
    let (s, _) = shot(&a, 110, 32);
    assert!(s.lines().nth(31).unwrap().contains("kopiert: gcc -o hallo hallo.c"), "{s}");
    assert_eq!(a.toast(), Some("kopiert: gcc -o hallo hallo.c"));
}

#[test]
fn a_failed_copy_says_so() {
    let mut a = opened_at_top();
    to_commands(&mut a);
    let (fake, _) = Fake::new(false);
    a.set_clipboard(Box::new(fake));
    let (_, i) = command_rows(&a)[1];
    a.on_click(Some(Hover::Action(i)));
    let (s, _) = shot(&a, 110, 32);
    assert!(s.lines().nth(31).unwrap().contains("Kopieren ging nicht"), "{s}");
}

#[test]
fn hovering_a_command_reverses_the_row_and_offers_the_click() {
    let mut a = opened_at_top();
    to_commands(&mut a);
    let (r, i) = command_rows(&a)[0];
    let plain = buf(&a, 110, 32);
    assert!(!plain[(r.x, r.y)].modifier.contains(Modifier::REVERSED));
    a.on_hover(Some(Hover::Action(i)));
    let b = buf(&a, 110, 32);
    assert!((r.x..r.right()).all(|x| b[(x, r.y)].modifier.contains(Modifier::REVERSED)));
    let row: String = (r.x..r.right()).map(|x| b[(x, r.y)].symbol()).collect();
    assert!(row.trim_end().ends_with("klicken kopiert"), "{row}");
}

#[test]
fn the_toast_goes_after_two_seconds() {
    let mut a = opened_at_top();
    let (fake, _) = Fake::new(true);
    a.set_clipboard(Box::new(fake));
    a.copy_command("ls");
    assert_eq!(a.toast(), Some("kopiert: ls"));
    assert!(!a.toast_expired());
    a.expire_toast_for_test();
    assert!(a.toast().is_none() && a.toast_expired());
    assert!(!a.toast_expired());
}

#[test]
fn clicking_a_figure_line_opens_the_file_next_to_the_script() {
    let mut a = app_with_script("# T\n\n@fig bild.png Ein Bild\n");
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    let (s, hits) = shot(&a, 80, 24);
    assert!(s.contains("Abbildung: Ein Bild"), "{s}");
    let [(_, i)] = hits.actions.as_slice() else { panic!("{:?}", hits.actions) };
    let fx = a.on_click(Some(Hover::Action(*i)));
    let [Effect::Open(p)] = fx.as_slice() else { panic!("{fx:?}") };
    assert!(p.ends_with("bild.png"));
}

#[test]
fn shift_enter_is_enter_outside_the_reader() {
    let mut a = plain_app();
    let enter = a.on_key(Key::Enter);
    let mut b = plain_app();
    assert_eq!(b.on_key(Key::ShiftEnter), enter);
    assert_eq!(snapshot(&a), snapshot(&b));
}
