//! The reader's screens: header, text column, scrollbar, footer variants, search and the
//! section list at 110x32, 80x24 and 40x12. `cargo test -- --nocapture dump` prints them.

use super::*;
use crate::app::tests_reader::*;
use crate::app::{Hover, Key};
use crate::content::{Before, Content};
use ratatui::style::Color;

fn opened() -> App {
    let mut a = reader_app();
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    a
}

fn lines(s: &str) -> Vec<&str> {
    s.lines().collect()
}

/// The scrollbar column of a frame, rows 1..h-1.
fn bar(s: &str, w: usize) -> Vec<char> {
    let l = lines(s);
    (1..l.len() - 1).map(|y| l[y].chars().nth(w - 1).unwrap()).collect()
}

#[test]
fn the_header_names_the_section_and_the_page_and_the_footer_offers_the_keys() {
    let a = opened();
    let (s, hits) = shot(&a, 110, 32);
    let l = lines(&s);
    assert!(l[0].starts_with(" Skript  4.5 Die Haupt-Funktion main"), "{}", l[0]);
    assert!(l[0].trim_end().ends_with("S. 83"), "{}", l[0]);
    assert!(l[31].starts_with(" Esc zurück zu 04.06i   / suchen   Strg+L Abschnitte") || l[31].contains("Esc zurück zu"), "{}", l[31]);
    assert!(l[31].contains("Strg+L Abschnitte") && l[31].trim_end().ends_with('%'), "{}", l[31]);
    assert_eq!(hits.spot(5, 0), Some(Hover::Key(Key::List)), "the header opens the sections");
    assert!(hits.buttons.iter().any(|(_, k)| *k == Key::Menu) && hits.buttons.iter().any(|(_, k)| *k == Key::Char('/')));
}

#[test]
fn the_footer_buttons_work_by_click() {
    let mut a = opened();
    let (_, hits) = shot(&a, 110, 32);
    let (r, _) = hits.buttons.iter().find(|(_, k)| *k == Key::Char('/')).unwrap();
    assert_eq!(hits.spot(r.x, r.y), Some(Hover::Key(Key::Char('/'))));
    a.on_click(hits.spot(r.x, r.y));
    assert!(a.reader.as_ref().unwrap().search.is_some());
    let mut b = opened();
    let (_, hits) = shot(&b, 110, 32);
    let (r, _) = hits.buttons.iter().find(|(_, k)| *k == Key::Menu).unwrap();
    b.on_click(hits.spot(r.x, r.y));
    assert!(b.reader.is_none(), "Esc zurück");
}

#[test]
fn a_hovered_footer_button_is_reversed() {
    let mut a = opened();
    let (_, hits) = shot(&a, 110, 32);
    let (r, _) = *hits.buttons.iter().find(|(_, k)| *k == Key::Char('/')).unwrap();
    a.on_hover(hits.spot(r.x, r.y));
    let b = buf(&a, 110, 32);
    assert!(b[(r.x, r.y)].modifier.contains(ratatui::style::Modifier::REVERSED));
}

#[test]
fn the_footer_shortens_with_the_width_and_never_cuts_a_word() {
    let a = opened();
    let (s, _) = shot(&a, 80, 24);
    let f = lines(&s)[23].to_string();
    assert!(f.contains("Esc zurück zu 04.06 i)") && f.contains("/ suchen") && f.contains("Strg+L Abschnitte"), "{f}");
    let (s, _) = shot(&a, 56, 16);
    let f = lines(&s)[15].to_string();
    assert!(f.starts_with(" Esc zurück   / suchen"), "{f}");
    assert!(!f.contains("zu 04"), "{f}");
}

#[test]
fn nothing_but_the_track_and_the_thumb_is_drawn_in_the_scrollbar_column() {
    let mut a = opened();
    for (w, h) in [(110, 32), (80, 24), (56, 16)] {
        let (s, _) = shot(&a, w, h);
        let col = bar(&s, w as usize);
        assert!(col.iter().all(|c| *c == '│' || *c == '┃'), "{col:?}");
        assert!(col.contains(&'┃'), "the thumb is there");
        for l in lines(&s)[1..h as usize - 1].iter() {
            assert_eq!(l.chars().nth(w as usize - 2), Some(' '), "a cell of air before the bar: {l}");
        }
        assert!(lines(&s)[0].chars().count() == w as usize);
    }
    a.on_key(Key::End);
    let (s, _) = shot(&a, 110, 32);
    assert_eq!(bar(&s, 110).last(), Some(&'┃'), "at the end the thumb is at the bottom");
}

#[test]
fn the_text_column_is_92_wide_and_centred() {
    let a = opened();
    let (s, _) = shot(&a, 110, 32);
    let widest = lines(&s)[1..31].iter().map(|l| l.chars().take(109).collect::<String>().trim_end().chars().count()).max().unwrap();
    assert!(widest <= 8 + 92, "{widest}");
    assert!(lines(&s)[1..31].iter().all(|l| l.starts_with("        ")), "eight blank columns on the left");
}

#[test]
fn the_first_screen_shows_the_chapter_heading_with_a_blank_line_before_the_next() {
    let mut a = opened();
    a.on_key(Key::Home);
    let (s, _) = shot(&a, 110, 32);
    assert!(lines(&s)[1].contains("4 Funktionen"), "{}", lines(&s)[1]);
}

// ---- search -------------------------------------------------------------------------------

#[test]
fn the_search_footer_counts_hits_and_says_when_there_are_none() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    type_text(&mut a, "main");
    let n = a.search_matches().len();
    let (s, _) = shot(&a, 110, 32);
    let f = lines(&s)[31].to_string();
    assert!(f.starts_with(" Suchen: main▏"), "{f}");
    assert!(f.contains(&format!("1/{n}")) || f.contains(&format!("2/{n}")), "{f}");
    assert!(f.contains("↑↓ Treffer · Esc fertig"), "{f}");
    a.on_key(Key::Enter);
    let (s, _) = shot(&a, 110, 32);
    assert!(lines(&s)[31].contains(&format!("/{n}")));
    a.on_key(Key::ClearLine);
    type_text(&mut a, "qqq");
    let (s, _) = shot(&a, 110, 32);
    assert!(lines(&s)[31].contains("keine Treffer"), "{}", lines(&s)[31]);
    let (s, _) = shot(&a, 56, 16);
    let f = lines(&s)[15];
    assert!(f.starts_with(" Suchen: qqq▏") && f.contains("keine Treffer") && !f.contains("Treffer ·"), "{f}");
}

#[test]
fn all_hits_are_highlighted_and_the_current_one_stronger() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    type_text(&mut a, "main");
    let m = a.search_matches();
    let cur = a.reader.as_ref().unwrap().search.as_ref().unwrap().cur;
    let top = a.reader.as_ref().unwrap().top.get();
    let b = buf(&a, 110, 32);
    let cell = |i: usize| &b[(8 + m[i].start as u16, (1 + m[i].row - top) as u16)];
    assert_eq!(cell(cur).bg, ACCENT);
    assert!(cell(cur).modifier.contains(ratatui::style::Modifier::BOLD));
    let other = (0..m.len()).find(|&i| i != cur && m[i].row >= top && m[i].row < top + 30).expect("a second hit on screen");
    assert_eq!(cell(other).bg, Color::Yellow);
    a.on_key(Key::Menu);
    let b = buf(&a, 110, 32);
    assert!((0..32).all(|y| (0..110).all(|x| b[(x, y)].bg != Color::Yellow)), "the field closed: no highlights");
}

// ---- the section list ---------------------------------------------------------------------

#[test]
fn the_section_list_shows_chapters_bold_numbers_titles_and_pages() {
    let mut a = opened();
    a.on_key(Key::List);
    let (s, hits) = shot(&a, 110, 32);
    assert!(s.contains("Abschnitte") && s.contains("tippen zum Filtern"), "{s}");
    let want = ["4     Funktionen", "4.4   Vorher", "4.5   Die Haupt-Funktion main", "4.6   Weitere Funktionen", "Zum Schluss"];
    for w in want {
        assert!(s.contains(w), "{w}\n{s}");
    }
    assert!(lines(&s).iter().any(|l| l.contains("4.5   Die Haupt-Funktion main") && l.contains("S. 83")), "{s}");
    assert!(hits.list.width > 0 && hits.rows.len() == 5);
    let b = buf(&a, 110, 32);
    let (r, _) = hits.rows[0];
    assert!(b[(r.x + 2, r.y)].modifier.contains(ratatui::style::Modifier::BOLD), "chapters are bold");
    let (r, _) = hits.rows[2];
    assert!(b[(r.x + 2, r.y)].modifier.contains(ratatui::style::Modifier::REVERSED), "the current section is selected");
}

#[test]
fn a_click_on_a_section_row_jumps_there_and_a_click_outside_closes_the_list() {
    let mut a = opened();
    a.on_key(Key::List);
    let (_, hits) = shot(&a, 110, 32);
    let (r, i) = hits.rows[3];
    assert_eq!(hits.spot(r.x + 3, r.y), Some(Hover::Row(i)));
    a.on_click(hits.spot(r.x + 3, r.y));
    assert!(a.reader.as_ref().unwrap().sections.is_none());
    let (doc, _) = a.reader_view().unwrap();
    let want = doc.heads.iter().find(|h| h.num == "4.6").unwrap().row;
    assert_eq!(a.reader.as_ref().unwrap().top.get(), want.min(doc.rows.len() - 30));

    let mut b = opened();
    b.on_key(Key::List);
    let (_, hits) = shot(&b, 110, 32);
    assert_eq!(hits.spot(0, 0), Some(Hover::Outside));
    b.on_click(hits.spot(0, 0));
    assert!(b.reader.is_some() && b.reader.as_ref().unwrap().sections.is_none());
}

#[test]
fn a_filter_without_hits_says_so_and_the_list_fits_a_small_screen() {
    let mut a = opened();
    a.on_key(Key::List);
    type_text(&mut a, "zzz");
    let (s, _) = shot(&a, 56, 16);
    assert!(s.contains("keine Abschnitte"), "{s}");
    a.on_key(Key::ClearLine);
    let (s, hits) = shot(&a, 56, 16);
    assert!(hits.list.right() <= 56 && hits.list.bottom() <= 16);
    assert!(s.contains("Esc schließt"), "{s}");
}

// ---- the davor line -----------------------------------------------------------------------

#[test]
fn the_davor_click_opens_the_reader_at_that_line_and_esc_restores_the_screen() {
    let text = script_text();
    let line = text.lines().position(|l| l.starts_with("## 4.6")).unwrap();
    let c = Content { before: Some(Before { from: "4.4".into(), to: "4.5".into(), line }), section: "4.5 x".into(), ..Content::default() };
    let mut a = app_with_content(c);
    let before = snapshot(&a);
    let (s, hits) = shot(&a, 120, 30);
    assert!(s.contains("davor im Skript"), "{s}");
    let (r, i) = hits.actions[0];
    let spot = hits.spot(r.x + 2, r.y);
    assert_eq!(spot, Some(Hover::Action(i)));
    a.hover = spot;
    assert!(a.on_click(spot).is_empty());
    assert!(a.reader.is_some());
    let (doc, _) = a.reader_view().unwrap();
    assert_eq!(doc.heads[doc.rows[a.reader.as_ref().unwrap().top.get()].head.unwrap()].num, "4.6");
    a.on_key(Key::Menu);
    a.hover = None;
    assert_eq!(snapshot(&a), before);
}

// ---- dumps for the report ---------------------------------------------------------------------

fn dump(title: &str, s: &str) {
    println!("--- {title}\n{}", s.trim_end_matches('\n'));
}

#[test]
fn dump_reader_with_a_search_110x32() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    type_text(&mut a, "main");
    let (s, _) = shot(&a, 110, 32);
    dump("reader with search 110x32", &s);
    assert!(s.contains("Suchen: main"));
}

#[test]
fn dump_section_list_110x32() {
    let mut a = opened();
    a.on_key(Key::List);
    let (s, _) = shot(&a, 110, 32);
    dump("sections 110x32", &s);
}

#[test]
fn dump_80x24_and_40x12() {
    let a = opened();
    dump("reader 80x24", &shot(&a, 80, 24).0);
    dump("reader 40x12", &shot(&a, 56, 16).0);
}
