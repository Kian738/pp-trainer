//! The task panel with structured text: the sticky header, the `davor` line, command rows.

use super::tests::{app_on, files, render};
use super::*;
use crate::app::Hover;
use crate::content::fake::MemContent;
use crate::content::{Before, Content};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

const NAME: &str = "04.06i_integer_promotion";

fn app_with(c: Content, script: bool) -> App {
    let m = MemContent::default();
    m.put(NAME, "c", c);
    if script {
        m.put_script("# Skript\n");
    }
    app_on(files(), m)
}

fn two_sections() -> String {
    let part = |n: &str| (0..8).map(|i| format!("{n} Absatz {i}")).collect::<Vec<_>>().join("\n\n");
    format!("## 4.5 Erste\n\n{}\n\n@page 90\n\n## 4.6 Zweite\n\n{}", part("a"), part("b"))
}

fn content(task: &str) -> Content {
    Content { section: "4.5 Fallback".into(), page: 88, task: task.into(), ..Content::default() }
}

fn header_row(s: &str) -> String {
    s.lines().find(|l| l.contains("S. ")).unwrap_or_default().to_string()
}

#[test]
fn the_sticky_header_follows_the_text_that_scrolls_under_it() {
    let mut a = app_with(content(&two_sections()), false);
    let (s, _) = render(&a, 120, 24);
    let top = header_row(&s);
    // User report: "Der Titel steht oben doppelt." While the heading itself is on screen the header shows only the page.
    assert!(!top.contains("4.5 Erste") && top.trim_end_matches(['│', ' ']).ends_with("S. 88"), "{top}");
    assert!(s.contains("a Absatz 0") && !s.contains("b Absatz 7"));
    assert_eq!(s.matches("4.5 Erste").count(), 1, "at the very top the heading shows, the header does not repeat it");
    assert!(top.contains("S. 88"), "the page stays in the header: {top}");

    a.task_off = Some(0);
    let (s, _) = render(&a, 120, 24);
    let end = header_row(&s);
    assert!(end.contains("4.6 Zweite") && end.trim_end_matches(['│', ' ']).ends_with("S. 90"), "{end}");
    assert!(s.contains("b Absatz 7") && !s.contains("a Absatz 0"));
}

#[test]
fn without_any_heading_the_header_falls_back_to_the_section() {
    let a = app_with(content("Nur Text."), false);
    let (s, _) = render(&a, 120, 24);
    let h = header_row(&s);
    assert!(h.contains("4.5 Fallback") && h.trim_end_matches(['│', ' ']).ends_with("S. 88"), "{h}");
}

fn before() -> Option<Before> {
    Some(Before { from: "3.3".into(), to: "4.4".into(), line: 42 })
}

#[test]
fn the_davor_line_needs_a_before_and_a_script_and_opens_the_script() {
    let c = Content { before: before(), ..content("Nur Text.") };
    let (s, hits) = render(&app_with(c.clone(), false), 120, 24);
    assert!(!s.contains("davor im Skript") && hits.actions.is_empty(), "no script, no line");
    let (s, _) = render(&app_with(content("Nur Text."), true), 120, 24);
    assert!(!s.contains("davor im Skript"), "no before, no line");

    let mut a = app_with(c, true);
    let (s, hits) = render(&a, 120, 24);
    assert!(s.contains("davor im Skript: 3.3–4.4 ›"), "{s}");
    let [(rect, i)] = hits.actions.as_slice() else { panic!("{:?}", hits.actions) };
    let spot = hits.spot(rect.x + 3, rect.y);
    assert_eq!(spot, Some(Hover::Action(*i)));
    assert!(a.on_click(spot).is_empty() && a.reader.is_some(), "the click opens the reader");
}

fn buffer(a: &App, w: u16, h: u16) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| {
        draw(f, a);
    })
    .unwrap();
    t.backend().buffer().clone()
}

fn row_text(b: &Buffer, y: u16, x0: u16, x1: u16) -> String {
    (x0..x1).map(|x| b[(x, y)].symbol()).collect()
}

#[test]
fn hovering_the_davor_line_reverses_it() {
    let c = Content { before: before(), ..content("Nur Text.") };
    let mut a = app_with(c, true);
    let (_, hits) = render(&a, 120, 24);
    let (r, i) = hits.actions[0];
    assert!(!buffer(&a, 120, 24)[(r.x, r.y)].modifier.contains(Modifier::REVERSED));
    a.on_hover(Some(Hover::Action(i)));
    let b = buffer(&a, 120, 24);
    assert!((r.x..r.right()).all(|x| b[(x, r.y)].modifier.contains(Modifier::REVERSED)), "the whole row is reversed");
    assert!(!row_text(&b, r.y, r.x, r.right()).contains("klicken kopiert"), "only commands say that");
}

#[test]
fn a_command_row_says_what_a_click_does_and_copies_the_command_alone() {
    let task = "Tippe:\n\n```term\nuser@pc:~/pp$ git clone https://x.y/z.git  # holen\nfertig\n```";
    let mut a = app_with(content(task), true);
    let (s, hits) = render(&a, 120, 24);
    assert!(s.contains("$ git clone https://x.y/z.git  # holen"), "{s}");
    assert!(!s.contains("klicken kopiert"));
    let [(r, i)] = hits.actions.as_slice() else { panic!("only the command is clickable: {:?}", hits.actions) };
    a.on_hover(hits.spot(r.x + 2, r.y));
    assert_eq!(a.hover, Some(Hover::Action(*i)));
    let b = buffer(&a, 120, 24);
    assert!(row_text(&b, r.y, r.x, r.right()).trim_end().ends_with("klicken kopiert"));
    assert!((r.x..r.right()).all(|x| b[(x, r.y)].modifier.contains(Modifier::REVERSED)));
    let (fake, texts) = crate::clipboard::fake::Fake::new(true);
    a.set_clipboard(Box::new(fake));
    assert!(a.on_click(hits.spot(r.x + 2, r.y)).is_empty());
    assert_eq!(*texts.borrow(), vec!["git clone https://x.y/z.git".to_string()]);
    assert_eq!(a.toast(), Some("kopiert: git clone https://x.y/z.git"));
}

/// Regression (user report): a click on a command changed nothing on screen. The row itself
/// now answers with a green badge for the toast's two seconds, then reads as before.
#[test]
fn a_clicked_command_row_answers_in_place_until_the_toast_goes() {
    let task = "Tippe:

```term
user@pc:~/pp$ git clone https://x.y/z.git  # holen
```";
    let mut a = app_with(content(task), true);
    let (_, hits) = render(&a, 120, 24);
    let (r, _) = hits.actions[0];
    let (fake, _) = crate::clipboard::fake::Fake::new(true);
    a.set_clipboard(Box::new(fake));
    a.on_click(hits.spot(r.x + 2, r.y));
    a.on_hover(None);
    let b = buffer(&a, 120, 24);
    let row = row_text(&b, r.y, r.x, r.right());
    assert!(row.contains("git clone") && row.trim_end().ends_with("✓ kopiert"), "{row}");
    assert_eq!(b[(r.right() - 3, r.y)].bg, ratatui::style::Color::Green);
    a.expire_toast_for_test();
    assert!(a.toast_expired());
    let row = row_text(&buffer(&a, 120, 24), r.y, r.x, r.right());
    assert!(!row.contains("kopiert"), "{row}");
}

/// A failed copy says so on the row, never silently.
#[test]
fn a_failed_copy_says_so_on_the_row() {
    let task = "```term
user@pc:~/pp$ ls
```";
    let mut a = app_with(content(task), true);
    let (_, hits) = render(&a, 120, 24);
    let (r, _) = hits.actions[0];
    let (fake, _) = crate::clipboard::fake::Fake::new(false);
    a.set_clipboard(Box::new(fake));
    a.on_click(hits.spot(r.x + 2, r.y));
    let row = row_text(&buffer(&a, 120, 24), r.y, r.x, r.right());
    assert!(row.contains("✗ ging nicht"), "{row}");
}

/// The panel with a code block, a terminal box and the davor line, as text (printed with
/// `cargo test -- --nocapture the_panel_dump`).
#[test]
fn the_panel_dump() {
    let task = "## 4.5 Die Haupt-Funktion\n\nSo sieht sie aus:\n\n```c\n#include <stdio.h>\nint main(void)\n{\n    printf(\"Hallo\\n\");\n    return 0;\n}\n```\n\nUebersetzen und starten:\n\n```term\nuser@pc:~/pp$ gcc -o hallo hallo.c  # uebersetzen\nuser@pc:~/pp$ ./hallo\nHallo\n```";
    let c = Content { before: before(), ..content(task) };
    let a = app_with(c, true);
    let (s, _) = render(&a, 110, 32);
    println!("{s}");
    for want in ["davor im Skript: 3.3–4.4 ›", "▎ 1 #include <stdio.h>", "▎ $ gcc -o hallo hallo.c  # uebersetzen", "▎ Hallo"] {
        assert!(s.contains(want), "{want}\n{s}");
    }
}

#[test]
fn a_text_starting_on_an_earlier_page_never_shows_the_later_page_first() {
    // User report: scrolling down from the top of the first task the page went from 83 to 82.
    let c = Content { page: 83, before: before(), ..content("@page 82\n\n## 4.5 Main\n\nText.") };
    let (s, _) = render(&app_with(c, true), 120, 24);
    let h = header_row(&s);
    assert!(h.trim_end_matches(['│', ' ']).ends_with("S. 82"), "{h}");
}

/// Click-to-copy: a number, a hex literal or an inline code word of the prose is copied alone
/// and turns green in place; hovering reverses only that word.
#[test]
fn a_number_in_the_prose_is_copied_by_a_click_and_answers_in_place() {
    let mut a = app_with(content("Speichern Sie 0x7FFF in der Variablen."), true);
    let (s, hits) = render(&a, 120, 24);
    let spots = a.metrics.borrow().tokens.clone();
    let [(r, crate::ui::tokens::Spot::Copy(word))] = spots.as_slice() else { panic!("{spots:?}\n{s}") };
    assert_eq!(word, "0x7FFF");
    assert_eq!(hits.tokens.len(), 1);
    a.on_hover(hits.spot(r.x + 1, r.y));
    assert_eq!(a.hover, Some(Hover::Token(0)));
    let b = buffer(&a, 120, 24);
    assert!((r.x..r.right()).all(|x| b[(x, r.y)].modifier.contains(Modifier::REVERSED)));
    assert!(!b[(r.right(), r.y)].modifier.contains(Modifier::REVERSED), "only the word");
    let (fake, texts) = crate::clipboard::fake::Fake::new(true);
    a.set_clipboard(Box::new(fake));
    assert!(a.on_click(hits.spot(r.x + 1, r.y)).is_empty());
    assert_eq!(*texts.borrow(), vec!["0x7FFF".to_string()]);
    a.on_hover(None);
    assert_eq!(buffer(&a, 120, 24)[(r.x, r.y)].bg, ratatui::style::Color::Green);
    a.expire_toast_for_test();
    assert_ne!(buffer(&a, 120, 24)[(r.x, r.y)].bg, ratatui::style::Color::Green);
}
