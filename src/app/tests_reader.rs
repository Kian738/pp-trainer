//! The script reader on the app's side: opening and closing, search, the section list.
//! Also the shared synthetic script and helpers of the reader's tests.

use super::*;
use crate::catalog::fake::FakeSource;
use crate::content::Content;
use crate::content::fake::MemContent;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use crate::ui::Hits;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

pub(crate) const NAME: &str = "04.06i_integer_promotion";

/// A made-up script: headings, prose, a code block, a terminal block and a table.
pub(crate) fn script_text() -> String {
    let prose = |n: usize, tag: &str| {
        (0..n)
            .map(|i| format!("Absatz {tag}{i}: Dieser Text ist nur ein Beispiel und füllt die Zeile, damit der Umbruch greift und mehrere Zeilen entstehen."))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    format!(
        "@page 80\n\n# 4 Funktionen\n\n## 4.4 Vorher\n\n{}\n\n@page 83\n\n## 4.5 Die Haupt-Funktion main\n\nJedes Programm hat genau eine main, und dort beginnt es.\n\n\
         ```c\nint main(void)\n{{\n    return 0;\n}}\n```\n\n\
         ```sh\nuser@pc:~/pp$ gcc -o hallo hallo.c  # uebersetzen\nuser@pc:~/pp$ ./hallo\nHallo\n```\n\n\
         | Typ | Bytes |\n|---|---|\n| char | 1 |\n| int | 4 |\n\n{}\n\n\
         @page 84\n\n## 4.6 Weitere Funktionen\n\nMainz liegt am Rhein.\n\n{}\n\n### Zum Schluss\n\n{}\n",
        prose(6, "v"),
        prose(5, "h"),
        prose(8, "w"),
        prose(10, "s"),
    )
}

fn make(script: Option<&str>, content: Content) -> App {
    let m = MemContent::default();
    m.put(NAME, "c", content);
    if let Some(s) = script {
        m.put_script(s);
    }
    let src = FakeSource::with(&[(NAME, "p.c", "int main(void)\n{\n}\n")]);
    App::new(Box::new(src), Box::new(m), Box::new(MemStore::default()), Box::new(MemMarker::default()), NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()).unwrap()
}

/// An example of section 4.5 with the script.
pub(crate) fn reader_app() -> App {
    make(Some(&script_text()), Content { section: "4.5 Die Haupt-Funktion main".into(), page: 83, ..Content::default() })
}

pub(crate) fn plain_app() -> App {
    make(None, Content::default())
}

pub(crate) fn app_with_content(c: Content) -> App {
    make(Some(&script_text()), c)
}

/// The screen as text, and the clickable areas.
pub(crate) fn shot(app: &App, w: u16, h: u16) -> (String, Hits) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut hits = Hits::default();
    t.draw(|f| hits = crate::ui::draw(f, app)).unwrap();
    let buf = t.backend().buffer().clone();
    let mut s = String::new();
    for y in 0..h {
        for x in 0..w {
            s.push_str(buf[(x, y)].symbol());
        }
        s.push('\n');
    }
    (s, hits)
}

/// Everything of the trainer's own screen that opening the reader must not touch.
pub(crate) fn snapshot(a: &App) -> String {
    format!(
        "{:?} {:?} {} {} {:?} {} {:?} {:?} {} {} {:?} {:?} {}",
        a.phase,
        a.input,
        a.scroll,
        a.result_off,
        a.task_off,
        a.file,
        a.idx,
        a.hover,
        a.menu,
        a.list.is_some(),
        a.notice,
        a.hint,
        a.state.code_width.is_some()
    )
}

pub(crate) fn top(a: &App) -> usize {
    a.reader.as_ref().map_or(usize::MAX, |r| r.top.get())
}

pub(crate) fn type_text(a: &mut App, s: &str) {
    for c in s.chars() {
        a.on_key(Key::Char(c));
    }
}

/// The heading text above the top row, as the header shows it.
fn here(a: &App) -> String {
    let (doc, _) = a.reader_view().unwrap();
    doc.rows[top(a)].head.map(|i| doc.heads[i].text()).unwrap_or_default()
}

pub(crate) fn opened() -> App {
    let mut a = reader_app();
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    shot(&a, 110, 32);
    a
}

#[test]
fn s_in_the_menu_opens_the_reader_and_esc_gives_the_screen_back_unchanged() {
    let mut a = reader_app();
    type_text(&mut a, "42");
    a.scroll = 1;
    let before = snapshot(&a);
    a.on_key(Key::Menu);
    assert!(a.menu_items().iter().any(|i| i.letter == 's' && i.text == "Skript lesen"));
    a.on_key(Key::Char('s'));
    assert!(a.reader.is_some() && !a.menu);
    shot(&a, 110, 32);
    a.on_key(Key::Down);
    a.on_key(Key::Menu);
    assert!(a.reader.is_none());
    assert_eq!(snapshot(&a), before);
}

#[test]
fn it_opens_at_the_examples_section_heading_and_at_the_examples_own_line() {
    let a = opened();
    assert!(here(&a).starts_with("4.5 Die Haupt-Funktion"), "{}", here(&a));
    let (doc, _) = a.reader_view().unwrap();
    assert_eq!(top(&a), doc.heads.iter().find(|h| h.num == "4.5").unwrap().row);

    // The example's own line wins over its section.
    let text = script_text();
    let line = text.lines().position(|l| l.starts_with("## 4.6")).unwrap();
    let mut b = app_with_content(Content { section: "4.5 x".into(), line: Some(line), ..Content::default() });
    b.on_key(Key::Menu);
    b.on_key(Key::Char('s'));
    assert!(here(&b).starts_with("4.6"), "{}", here(&b));
    // Without section and line: the top.
    let mut c = app_with_content(Content::default());
    c.on_key(Key::Menu);
    c.on_key(Key::Char('s'));
    assert_eq!(top(&c), 0);
}

#[test]
fn the_menu_has_no_s_without_a_script_and_the_key_then_does_nothing() {
    let mut a = plain_app();
    a.on_key(Key::Menu);
    assert!(!a.menu_items().iter().any(|i| i.letter == 's'));
    let before = snapshot(&a);
    a.on_key(Key::Char('s'));
    assert!(a.reader.is_none() && a.menu, "the menu stays as it was");
    assert_eq!(snapshot(&a), before);
    assert!(a.script.is_none());
}

#[test]
fn ctrl_c_quits_from_the_reader_and_other_keys_are_ignored() {
    let mut a = opened();
    let t = top(&a);
    assert!(a.on_key(Key::Char('x')).is_empty() && a.on_key(Key::Enter).is_empty() && a.on_key(Key::Left).is_empty());
    assert_eq!((top(&a), a.input.text.as_str()), (t, ""), "letters never reach the prediction field");
    assert_eq!(a.on_key(Key::Quit), vec![Effect::Quit]);
}

// ---- search -------------------------------------------------------------------------------

fn cur(a: &App) -> usize {
    a.reader.as_ref().unwrap().search.as_ref().unwrap().cur
}

fn query(a: &mut App, q: &str) {
    a.on_key(Key::ClearLine);
    type_text(a, q);
}

#[test]
fn typing_jumps_to_the_first_match_at_or_after_the_top_a_third_from_the_top() {
    let mut a = opened();
    let start = top(&a);
    a.on_key(Key::Char('/'));
    type_text(&mut a, "main");
    let m = a.search_matches();
    assert!(m.len() >= 4, "{m:?}");
    let first = m.iter().position(|x| x.row >= start).unwrap();
    assert_eq!(cur(&a), first);
    let view = a.reader.as_ref().unwrap().view.get();
    let total = a.reader_view().unwrap().0.rows.len();
    assert_eq!(top(&a), m[first].row.saturating_sub(view / 3).min(total - view), "about a third from the top");
}

#[test]
fn enter_and_down_go_forward_shift_enter_and_up_back_and_both_wrap() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    type_text(&mut a, "main");
    let n = a.search_matches().len();
    let first = cur(&a);
    a.on_key(Key::Enter);
    assert_eq!(cur(&a), (first + 1) % n);
    a.on_key(Key::ShiftEnter);
    a.on_key(Key::Up);
    assert_eq!(cur(&a), (first + n - 1) % n, "Up goes back past the start and wraps");
    for _ in 0..n {
        a.on_key(Key::Down);
    }
    assert_eq!(cur(&a), (first + n - 1) % n, "a full round");
    // The last match, then forward: the first.
    let mut b = opened();
    b.on_key(Key::Char('/'));
    type_text(&mut b, "main");
    b.reader.as_mut().unwrap().search.as_mut().unwrap().cur = n - 1;
    b.on_key(Key::Enter);
    assert_eq!(cur(&b), 0);
}

#[test]
fn a_lower_case_query_ignores_case_a_capital_makes_it_exact() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    query(&mut a, "main");
    let loose = a.search_matches();
    query(&mut a, "Main");
    let exact = a.search_matches();
    assert!(!exact.is_empty() && exact.len() < loose.len(), "{} vs {}", exact.len(), loose.len());
    let (_, texts) = a.reader_view().unwrap();
    assert!(exact.iter().all(|m| texts[m.row].chars().skip(m.start).take(m.len).collect::<String>() == "Main"));
}

#[test]
fn escape_closes_the_field_and_keeps_the_place_a_second_escape_closes_the_reader() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    type_text(&mut a, "weitere");
    let at = top(&a);
    assert!(at > 0);
    a.on_key(Key::Menu);
    assert!(a.reader.is_some() && a.reader.as_ref().unwrap().search.is_none());
    assert_eq!(top(&a), at, "stays at the match");
    a.on_key(Key::Menu);
    assert!(a.reader.is_none());
}

#[test]
fn backspace_on_an_empty_field_closes_it_and_ctrl_backspace_deletes_a_word() {
    let mut a = opened();
    a.on_key(Key::Char('/'));
    type_text(&mut a, "foo bar");
    a.on_key(Key::DeleteWord);
    assert_eq!(a.reader.as_ref().unwrap().search.as_ref().unwrap().input.text, "foo ");
    a.on_key(Key::DeleteWord);
    assert!(a.reader.as_ref().unwrap().search.as_ref().unwrap().input.text.is_empty());
    assert!(a.reader.as_ref().unwrap().search.is_some(), "the word went, the field stays");
    a.on_key(Key::Backspace);
    assert!(a.reader.as_ref().unwrap().search.is_none());
    assert!(a.reader.is_some());
}

#[test]
fn a_search_without_hits_leaves_the_text_where_it_is() {
    let mut a = opened();
    let t = top(&a);
    a.on_key(Key::Char('/'));
    type_text(&mut a, "qqqqq");
    assert!(a.search_matches().is_empty());
    assert_eq!(top(&a), t);
    a.on_key(Key::Enter);
    assert_eq!(top(&a), t);
}

// ---- sections -----------------------------------------------------------------------------

fn sections(a: &App) -> &crate::reader::Sections {
    a.reader.as_ref().unwrap().sections.as_ref().unwrap()
}

#[test]
fn the_section_list_preselects_the_current_section_and_filters_by_substring() {
    let mut a = opened();
    a.on_key(Key::List);
    let (doc, _) = a.reader_view().unwrap();
    let all = a.section_list();
    assert_eq!(all.len(), doc.heads.len());
    assert_eq!(doc.heads[all[sections(&a).cursor]].num, "4.5", "the heading above the top row");
    type_text(&mut a, "FUNKTION");
    let shown: Vec<String> = a.section_list().iter().map(|&i| doc.heads[i].text()).collect();
    assert_eq!(shown, vec!["4 Funktionen".to_string(), "4.5 Die Haupt-Funktion main".to_string(), "4.6 Weitere Funktionen".to_string()]);
    a.on_key(Key::ClearLine);
    type_text(&mut a, "4.6");
    assert_eq!(a.section_list().len(), 1);
}

#[test]
fn enter_jumps_to_the_heading_and_escape_closes_only_the_list() {
    let mut a = opened();
    a.on_key(Key::List);
    type_text(&mut a, "weitere");
    a.on_key(Key::Enter);
    assert!(a.reader.as_ref().unwrap().sections.is_none());
    let (doc, _) = a.reader_view().unwrap();
    let want = doc.heads.iter().find(|h| h.num == "4.6").unwrap().row;
    assert_eq!(top(&a), want.min(doc.rows.len().saturating_sub(30)));
    assert!(here(&a).starts_with("4.6") || top(&a) < want, "{}", here(&a));

    let mut b = opened();
    let t = top(&b);
    b.on_key(Key::List);
    b.on_key(Key::Down);
    b.on_key(Key::Menu);
    assert!(b.reader.is_some() && b.reader.as_ref().unwrap().sections.is_none());
    assert_eq!(top(&b), t, "nothing moved");
    b.on_key(Key::Menu);
    assert!(b.reader.is_none());
}

#[test]
fn arrows_move_in_the_list_and_do_not_scroll_the_text() {
    let mut a = opened();
    let t = top(&a);
    a.on_key(Key::List);
    let c = sections(&a).cursor;
    a.on_key(Key::Down);
    assert_eq!(sections(&a).cursor, c + 1);
    a.on_key(Key::Up);
    a.on_key(Key::Up);
    assert_eq!(sections(&a).cursor, c - 1);
    assert_eq!(top(&a), t);
    a.on_key(Key::End);
    assert_eq!(sections(&a).cursor, a.section_list().len() - 1);
}

/// The same frame as a buffer, for styles.
pub(crate) fn buf(app: &App, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| {
        crate::ui::draw(f, app);
    })
    .unwrap();
    t.backend().buffer().clone()
}

pub(crate) fn app_with_script(script: &str) -> App {
    make(Some(script), Content::default())
}


/// The reader draws a figure at its `@fig` row: its caption row, then the rows for the image,
/// then the text that follows. Without graphics only the caption stays.
#[test]
fn the_reader_reserves_rows_for_a_figure_at_its_row() {
    let dir = std::env::temp_dir().join(format!("pp-rfig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 100x50 px in 10x20 cells: 10 columns, 3 rows.
    image::RgbaImage::from_pixel(100, 50, image::Rgba([255, 255, 255, 255])).save(dir.join("g.png")).unwrap();
    let m = MemContent::default();
    m.put(NAME, "c", Content::default());
    m.put_script("Davor

@fig g.png Ein Bild

Danach
");
    m.put_script_dir(&dir);
    let src = FakeSource::with(&[(NAME, "p.c", "int main(void)
{
}
")]);
    let mut a = App::new(Box::new(src), Box::new(m), Box::new(MemStore::default()), Box::new(MemMarker::default()), NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()).unwrap();
    a.graphics = true;
    a.open_reader(None);
    let rows = |a: &App| a.reader_view().unwrap().1.iter().cloned().collect::<Vec<_>>();
    let t = rows(&a);
    let cap = t.iter().position(|l| l.starts_with("Abbildung: Ein Bild")).unwrap();
    let (doc, _) = a.reader_view().unwrap();
    assert_eq!(doc.figs[0].image, Some((cap + 1, 10, 3)));
    assert_eq!(t.iter().position(|l| l == "Danach"), Some(cap + 1 + 3 + 1), "{t:?}");
    a.graphics = false;
    a.reader.as_ref().unwrap().view.set(5);
    let t = rows(&a);
    assert_eq!(t.iter().position(|l| l == "Danach"), Some(cap + 2), "caption only: {t:?}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn closing_and_opening_the_script_comes_back_where_he_was_and_keeps_how_far_he_read() {
    // User report: after leaving the script he never finds where he was.
    let mut a = opened();
    let start = top(&a);
    for _ in 0..12 {
        a.on_key(Key::Down);
    }
    shot(&a, 110, 32);
    let there = (top(&a), here(&a));
    assert!(there.0 > start);
    a.on_key(Key::Menu);
    assert!(a.reader.is_none() && a.state.script_at.is_some() && a.state.script_read.is_some());
    a.on_key(Key::Menu);
    a.on_key(Key::Char('s'));
    shot(&a, 110, 32);
    // The same paragraph, from its first line (a blank row above it is skipped).
    assert_eq!(here(&a), there.1);
    assert!(top(&a).abs_diff(there.0) <= 1, "{} vs {}", top(&a), there.0);
    // Scrolling up again does not take back how far he read.
    let read = a.state.script_read;
    for _ in 0..12 {
        a.on_key(Key::Up);
    }
    shot(&a, 110, 32);
    a.on_key(Key::Menu);
    assert!(a.state.script_read >= read, "{:?} < {read:?}", a.state.script_read);
}

#[test]
fn only_a_view_that_rested_counts_as_read() {
    // User report: "wenn ich im Skript zu weit scrolle, denkt das Programm ich bin viel weiter als ich bin".
    let mut a = opened();
    let r = || a.reader.as_ref().unwrap();
    shot(&a, 110, 32);
    let first = r().rest.get().expect("a view").bottom;
    // A fast pass to the end and back: nothing on the way counts.
    for _ in 0..40 {
        a.on_key(Key::Down);
        shot(&a, 110, 32);
    }
    for _ in 0..40 {
        a.on_key(Key::Up);
        shot(&a, 110, 32);
    }
    let r = || a.reader.as_ref().unwrap();
    assert!(r().seen.get() <= first, "{} > {first}", r().seen.get());
    // A view that stays for the dwell counts once he moves on, and when he closes.
    let back = |a: &App| {
        let r = a.reader.as_ref().unwrap();
        let mut rest = r.rest.get().unwrap();
        rest.since = rest.since.checked_sub(crate::reader::DWELL).unwrap();
        r.rest.set(Some(rest));
        rest.bottom
    };
    for _ in 0..6 {
        a.on_key(Key::Down);
    }
    shot(&a, 110, 32);
    let rested = back(&a);
    a.on_key(Key::Down);
    shot(&a, 110, 32);
    assert_eq!(a.reader.as_ref().unwrap().seen.get(), rested);
    let last = back(&a);
    a.on_key(Key::Menu);
    let line = |b: usize| a.script.as_ref().unwrap().items[b].line;
    assert_eq!(a.state.script_read, Some(line(last)));
}

/// "vgl. Abschnitt 4.6" in the task is a link: a click, or `g` in the menu, opens the script at
/// that heading; a deeper number than the script has falls back to its parent heading.
#[test]
fn a_section_reference_in_the_task_opens_the_reader_at_that_heading() {
    let task = "Wie in Abschnitt 4.6 gezeigt, rechnen Sie 7 aus.";
    let mut a = app_with_content(Content { section: "4.5 x".into(), task: task.into(), ..Content::default() });
    let (s, hits) = shot(&a, 120, 30);
    let at = a.metrics.borrow().tokens.iter().position(|t| t.1 == crate::ui::tokens::Spot::Section("4.6".into()));
    let i = at.unwrap_or_else(|| panic!("no link\n{s}"));
    let r = hits.tokens.iter().find(|t| t.1 == i).unwrap().0;
    assert_eq!(r.width as usize, "Abschnitt 4.6".len());
    a.on_click(hits.spot(r.x + 2, r.y));
    assert!(here(&a).starts_with("4.6"), "{}", here(&a));

    let mut b = app_with_content(Content { section: "4.5 x".into(), task: task.into(), ..Content::default() });
    assert!(b.menu_items().iter().any(|m| m.letter == 'g'));
    b.on_key(Key::Menu);
    b.on_key(Key::Char('g'));
    assert!(here(&b).starts_with("4.6"), "{}", here(&b));

    let mut c = app_with_content(Content { section: "4.5 x".into(), ..Content::default() });
    assert!(!c.menu_items().iter().any(|m| m.letter == 'g'), "no reference, no entry");
    c.open_section("4.6.9");
    assert!(here(&c).starts_with("4.6"), "{}", here(&c));
}

/// "S. 84" and "Kapitel 4" are links too, and the header's page opens the script at the task's
/// place; a target the script does not have ("S. 58", "Abschnitt 7.21 in [2]") is plain text.
#[test]
fn page_and_chapter_references_link_only_to_what_the_script_has() {
    use crate::ui::tokens::Spot;
    let task = "Von S. 84 und S. 58, vgl. Kapitel 4 und Abschnitt 7.21 in [2].";
    let c = || Content { section: "4.5 x".into(), task: task.into(), page: 83, ..Content::default() };
    let mut a = app_with_content(c());
    let (s, hits) = shot(&a, 120, 30);
    let spots: Vec<Spot> = a.metrics.borrow().tokens.iter().map(|t| t.1.clone()).collect();
    for want in [Spot::Page(84), Spot::Section("4".into()), Spot::Page(83)] {
        assert!(spots.contains(&want), "{want:?} missing in {spots:?}\n{s}");
    }
    for not in [Spot::Page(58), Spot::Section("7.21".into())] {
        assert!(!spots.contains(&not), "{not:?} is a link\n{s}");
    }
    let click = |a: &mut App, hits: &Hits, spot: Spot| {
        let i = a.metrics.borrow().tokens.iter().position(|t| t.1 == spot).unwrap();
        let r = hits.tokens.iter().find(|t| t.1 == i).unwrap().0;
        a.on_click(hits.spot(r.x + 1, r.y));
    };
    click(&mut a, &hits, Spot::Page(84));
    assert!(here(&a).starts_with("4.6"), "{}", here(&a));

    let mut b = app_with_content(c());
    let (_, hits) = shot(&b, 120, 30);
    click(&mut b, &hits, Spot::Page(83));
    assert!(b.reader.is_some() && here(&b).starts_with("4.5"), "{}", here(&b));
}
