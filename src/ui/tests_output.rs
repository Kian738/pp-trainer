//! The output pane: after the run the output sits in its own box under the code and the task
//! stays in the right-hand panel; the pane's height is automatic or dragged.

use super::tests::{answer, answer_with, app, app_on, files, ran, render};
use super::*;
use crate::app::{App, Effect, Hover, Key, Phase};
use crate::catalog::fake::FakeSource;
use crate::content::Content;
use crate::content::fake::MemContent;
use crate::diag::{Diag, Kind};
use crate::exec::Outcome;
use crate::session::fake::MemMarker;
use crate::state::fake::MemStore;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

const NAME: &str = "04.06i_integer_promotion";

fn with_task(task: &str) -> App {
    let m = MemContent::default();
    m.put(NAME, "c", Content { task: task.into(), ..Content::default() });
    app_on(files(), m)
}

fn lines(n: usize) -> String {
    (0..n).map(|i| format!("zeile {i}\n")).collect()
}

fn buffer(a: &App, w: u16, h: u16) -> (Buffer, Hits) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut hits = Hits::default();
    t.draw(|f| hits = draw(f, a)).unwrap();
    (t.backend().buffer().clone(), hits)
}

/// The text inside `r` of a rendered screen.
fn region(s: &str, r: Rect) -> String {
    s.lines().skip(r.y as usize).take(r.height as usize).map(|l| l.chars().skip(r.x as usize).take(r.width as usize).collect::<String>()).collect::<Vec<_>>().join("\n")
}

fn diag(kind: Kind, line: usize, message: &str) -> Diag {
    Diag { kind, line, col: 1, message: message.into(), file: String::new(), flag: None }
}

#[test]
fn the_output_is_under_the_code_and_the_task_stays_beside_it() {
    let mut a = with_task("Was druckt dieses Programm?");
    answer(&mut a, "b: 255\n", vec![]);
    let (s, hits) = render(&a, 120, 30);
    let (code, out, panel) = (hits.code, hits.output, hits.panel);
    assert!(out.width > 0, "{s}");
    assert_eq!((out.x, out.width), (code.x, code.width), "the pane is as wide as the code");
    assert_eq!(out.y, code.bottom(), "directly under the code");
    assert_eq!(out.bottom(), panel.bottom(), "down to the bottom of the column");
    assert!(panel.x >= out.right(), "the task panel is beside, not under");
    let (o, p) = (region(&s, out), region(&s, panel));
    assert!(o.contains("Ausgabe") && o.contains("b: 255"), "{s}");
    assert!(!p.contains("Ausgabe") && !p.contains("b: 255"), "the panel has no result any more\n{s}");
    assert!(p.contains("Was druckt dieses Programm?") && p.contains("Was gibt es aus?"), "task and mode line stay\n{s}");
    assert!(!p.contains('›') && !p.contains("Tippen oder nur denken."), "no input field after the run\n{s}");
    assert!(!region(&s, code).contains("Ausgabe"), "{s}");
    assert_eq!(hits.output_divider, Rect { height: 1, ..out });
    // Before the run there is no pane.
    let (_, before) = render(&with_task("x"), 120, 30);
    assert_eq!((before.output.width, before.output_divider.width), (0, 0));
}

#[test]
fn a_revealed_tipp_stays_visible_in_the_result_phase() {
    let gap = "printf(\"ß: %s\\n\", \"ToDo: Hier Hex-Werte einfügen\");";
    let m = MemContent::default();
    let mut c = Content { task: "Schreibe es.".into(), explain: "Hex ist Basis 16.".into(), ..Content::default() };
    c.expected.insert("p.c".into(), "ß: 3c".into());
    m.put("05.06m_ß", "c", c);
    let mut a = app_on(FakeSource::with(&[("05.06m_ß", "p.c", gap)]), m);
    a.on_key(Key::Tip);
    let fx = a.on_key(Key::Run);
    let job = fx.into_iter().find_map(|e| if let Effect::Run(j) = e { Some(j) } else { None }).expect("x runs a write task");
    a.on_outcome(&job, Outcome { run: Some(ran("ß: 3c\n")), ..Outcome::default() });
    assert_eq!(a.phase, Phase::Result);
    let (s, hits) = render(&a, 120, 30);
    let p = region(&s, hits.panel);
    assert!(p.contains("Schreibe es.") && p.contains("So soll die Ausgabe aussehen:"), "task and Tipp stay in the panel\n{s}");
    assert!(p.contains("Hex ist Basis 16."), "after the run the script's explanation is revealed\n{s}");
    assert!(!p.contains("Tipp 2 von 2 ›"), "nothing is left to offer\n{s}");
    assert!(region(&s, hits.output).contains("Ausgabe"), "{s}");
}

#[test]
fn the_auto_height_is_the_text_plus_borders_capped_at_forty_percent() {
    let mut a = app();
    answer(&mut a, "x\n", vec![]);
    let (_, hits) = render(&a, 120, 40);
    let r = a.result().unwrap();
    let (text, _) = result::lines(&a, r, "p.c", hits.output.width as usize - 4);
    assert_eq!(hits.output.height as usize, text.len() + 2, "a short output gives a small pane");
    assert!(hits.output.height < 8);
    assert_eq!(hits.auto_output, hits.output.height);

    let mut a = app();
    answer(&mut a, &lines(80), vec![]);
    let (s, hits) = render(&a, 120, 40);
    let column = hits.code.height + hits.output.height;
    assert_eq!(column, 40 - 3, "the column is the screen without the header rows and the footer");
    assert_eq!(hits.output.height, column * 2 / 5, "40 % of the code column: {s}");
    assert!(region(&s, hits.output).contains("↓ mehr"), "{s}");
    assert!(hits.code.height >= 5);
}

#[test]
fn the_split_keeps_the_code_five_rows_and_the_pane_three() {
    let mut a = app();
    answer(&mut a, &lines(80), vec![]);
    let col = |h| Rect::new(0, 0, 60, h);
    let s = output::split(&a, col(30));
    assert_eq!((s.code.unwrap().height, s.output.unwrap().height), (18, 12));
    let s = output::split(&a, col(8));
    assert_eq!((s.code.unwrap().height, s.output.unwrap().height), (5, 3), "40 % of 8 rows is less than the minimum");
    let s = output::split(&a, col(7));
    assert_eq!((s.code, s.output), (None, Some(col(7))), "no room for both: the result keeps the column");
    a.state.output_rows = Some(100);
    assert_eq!(output::split(&a, col(30)).output.unwrap().height, 25, "dragged to the limit, the code keeps its five rows");
    a.state.output_rows = Some(0);
    assert_eq!(output::split(&a, col(30)).output.unwrap().height, 3);
}

#[test]
fn dragging_the_border_changes_the_height_live_snaps_to_auto_and_release_saves() {
    let store = MemStore::default();
    let mut a = App::new(Box::new(files()), Box::new(MemContent::default()), Box::new(store.clone()), Box::new(MemMarker::default()), chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()).unwrap();
    answer(&mut a, &lines(80), vec![]);
    let (_, hits) = render(&a, 120, 40);
    let (auto, bottom) = (hits.auto_output, hits.output.bottom());
    assert_eq!(hits.spot(hits.output_divider.x + 3, hits.output_divider.y), Some(Hover::OutputDivider));
    assert!(!a.drag_output_to(20, auto), "no drag without a press");
    a.on_click(hits.spot(hits.output_divider.x + 3, hits.output_divider.y));
    assert!(a.dragging_output);

    // The pointer is on row `bottom - 20`: the pane is 20 rows high, while he holds it.
    assert!(a.drag_output_to(20, auto));
    let (_, now) = render(&a, 120, 40);
    assert_eq!((now.output.height, now.output.bottom()), (20, bottom), "live, and the bottom stays");
    assert_eq!(now.code.height, 37 - 20);
    assert!(!a.drag_output_to(20, auto), "same height: nothing to draw again");
    assert_eq!(store.saves.borrow().to_owned(), saves_before(&store), "nothing is written while he drags");

    // Within one row of the automatic height it snaps to it.
    assert!(a.drag_output_to(auto + 1, auto));
    assert_eq!(a.state.output_rows, None);
    assert_eq!(render(&a, 120, 40).1.output.height, auto);
    a.drag_output_to(9, auto);
    assert!(a.end_drag());
    assert!(!a.dragging_output);
    assert_eq!(store.saved.borrow().as_ref().unwrap().output_rows, Some(9), "release saves it");
    assert_eq!(render(&a, 120, 40).1.output.height, 9);

    // Too high or too low: the pane keeps three rows and the code five.
    a.dragging_output = true;
    a.drag_output_to(500, auto);
    let (_, big) = render(&a, 120, 40);
    assert_eq!(big.code.height, 5);
    a.drag_output_to(0, auto);
    assert_eq!(render(&a, 120, 40).1.output.height, 3);
    assert!(a.end_drag());
}

fn saves_before(store: &MemStore) -> usize {
    *store.saves.borrow()
}

#[test]
fn the_grabbed_border_is_accented_like_the_divider_between_the_columns() {
    let mut a = app();
    answer(&mut a, "x\n", vec![]);
    let (_, hits) = render(&a, 120, 30);
    let at = (hits.output.x + 4, hits.output.y);
    let (b, _) = buffer(&a, 120, 30);
    assert_eq!(b[at].fg, Color::Reset, "dim border at rest");
    a.on_hover(Some(Hover::OutputDivider));
    let (b, _) = buffer(&a, 120, 30);
    assert_eq!(b[at].fg, ACCENT);
    assert!(b[at].modifier.contains(Modifier::BOLD));
    assert_eq!(b[(at.0, at.1 + 1)].fg, Color::Reset, "only the border row");
}

#[test]
fn the_vertical_divider_covers_the_whole_column_with_the_pane() {
    let mut a = app();
    answer(&mut a, "x\n", vec![]);
    let (_, hits) = render(&a, 120, 30);
    let d = hits.divider;
    assert_eq!((d.y, d.height), (hits.code.y, hits.code.height + hits.output.height));
    assert_eq!(hits.spot(d.x, hits.output.y + 1), Some(Hover::Divider), "also beside the pane");
    assert_eq!(hits.spot(hits.output.x + 3, hits.output.y), Some(Hover::OutputDivider));
}

#[test]
fn the_narrow_stacked_layout_has_code_output_and_task_without_overlap() {
    let mut a = with_task("Was druckt dieses Programm?");
    answer(&mut a, &lines(30), vec![]);
    let (s, hits) = render(&a, 80, 30);
    let rects = [hits.code, hits.output, hits.panel];
    for (i, x) in rects.iter().enumerate() {
        assert!(x.width > 0 && x.height > 0, "{s}");
        for y in &rects[i + 1..] {
            assert!(!x.intersects(*y), "{x:?} overlaps {y:?}\n{s}");
        }
    }
    assert_eq!((hits.output.y, hits.panel.y), (hits.code.bottom(), hits.output.bottom()), "code, output, task from top to bottom");
    assert!(hits.code.height >= 5 && hits.output.height >= 3 && hits.panel.height >= 8, "{s}");
    assert_eq!(hits.divider.width, 0, "stacked: no vertical divider");
    wants(&region(&s, hits.code), &["Code"]);
    wants(&region(&s, hits.output), &["Ausgabe", "zeile 0"]);
    wants(&region(&s, hits.panel), &["Was druckt dieses Programm?", "Ausprobieren"]);
}

fn wants(s: &str, list: &[&str]) {
    for w in list {
        assert!(s.contains(w), "missing {w:?} in\n{s}");
    }
}

#[test]
fn a_click_on_a_compiler_error_in_the_pane_opens_the_editor_at_its_line() {
    let mut a = app();
    answer_with(&mut a, Outcome { diags: vec![diag(Kind::Warning, 1, "unused"), diag(Kind::Error, 3, "expected ';'")], ..Outcome::default() });
    let (s, hits) = render(&a, 120, 30);
    assert_eq!(hits.actions.len(), 2);
    for (r, _) in &hits.actions {
        assert!(r.y >= hits.output.y && r.bottom() <= hits.output.bottom() && r.x >= hits.output.x, "the rows are in the output pane\n{s}");
    }
    let (r, _) = hits.actions[0];
    assert!(region(&s, r).contains("expected"), "{s}");
    let fx = a.on_click(hits.spot(r.x + 1, r.y));
    assert!(matches!(fx.as_slice(), [Effect::Edit { line: 3, .. }]), "{fx:?}");
    // Enter still goes to the first error.
    assert!(matches!(a.on_key(Key::Enter).as_slice(), [Effect::Edit { line: 3, .. }]));
}

#[test]
fn the_wheel_scrolls_the_pane_under_the_pointer() {
    let mut a = with_task(&(0..40).map(|i| format!("Absatz {i}")).collect::<Vec<_>>().join("\n\n"));
    answer(&mut a, &lines(80), vec![]);
    let (_, hits) = render(&a, 120, 30);
    let at = |r: Rect| (r.x + 2, r.y + 2);
    let (cx, cy) = at(hits.code);
    let (ox, oy) = at(hits.output);
    let (px, py) = at(hits.panel);
    assert_eq!(hits.wheel(cx, cy, false), Some(Key::CodeDown));
    assert_eq!(hits.wheel(ox, oy, false), Some(Key::Down));
    assert_eq!(hits.wheel(ox, oy, true), Some(Key::Up));
    assert_eq!(hits.wheel(px, py, false), Some(Key::TaskDown));
    assert_eq!(hits.wheel(px, py, true), Some(Key::TaskUp));

    // The arrow keys and the wheel over the pane move the output; over the panel, the task.
    a.on_key(Key::Down);
    a.on_key(Key::Down);
    assert_eq!((a.result_off, a.task_off), (2, None));
    render(&a, 120, 30);
    a.on_key(Key::TaskUp);
    assert_eq!(a.result_off, 2, "the output stays");
    assert!(a.task_off.is_some(), "the task moved");
    let before = a.task_off;
    a.on_key(Key::TaskDown);
    assert_ne!(a.task_off, before);
    // A page is the pane's text height, not the panel's.
    let page = a.metrics.borrow().result_page;
    assert_eq!(page, hits.output.height as usize - 2);
    a.on_key(Key::PanelPageDown);
    assert_eq!(a.result_off, 2 + page);
    render(&a, 120, 30);
    a.on_key(Key::PanelPageUp);
    assert_eq!(a.result_off, 2);
}

#[test]
fn the_output_pane_scrolls_from_its_top_and_says_when_there_is_more() {
    let mut a = app();
    answer(&mut a, &lines(80), vec![]);
    let (s, hits) = render(&a, 120, 30);
    let o = region(&s, hits.output);
    assert!(o.contains("Ausgabe") && o.contains("zeile 0") && o.contains("↓ mehr"), "{s}");
    for _ in 0..200 {
        a.on_key(Key::PanelPageDown);
        render(&a, 120, 30);
    }
    let (s, hits) = render(&a, 120, 30);
    let o = region(&s, hits.output);
    assert!(o.contains("zeile 79") && !o.contains("↓ mehr") && !o.contains("Ausgabe"), "{s}");
}
