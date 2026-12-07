//! The task text next to the code: where it comes from, the text, the figures. Built as one
//! list of lines so the panel can scroll it; figure slots are reserved rows the image is
//! drawn over.

use super::wrap::clip_spans;
use super::blocks::{self, Action, Mode};
use super::{bold, dim, wrap};
use crate::tips::Stage;
#[cfg(test)]
use super::blocks::is_heading;
use crate::app::App;
use crate::content::Content;
use crate::markup;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;

/// Word-wraps `text` to `width` columns. Line breaks stay; blank lines are paragraph breaks.
pub fn wrap(text: &str, width: usize, style: Style) -> Vec<Line<'static>> {
    text.trim_end()
        .lines()
        .flat_map(|raw| {
            let words = Line::from(Span::styled(raw.split_whitespace().collect::<Vec<_>>().join(" "), style));
            wrap::wrap_line(words, width)
        })
        .collect()
}

/// The task text with its structure, from the text alone (the words stay as they are); see
/// `blocks` for what is drawn. Old text without markup keeps its line breaks, a lone numbered
/// line is a bold heading, `a)` is bold, a `•` item hangs, and inline C takes the highlighter's
/// colours (see `inline`).
pub fn rich(text: &str, width: usize) -> Vec<Line<'static>> {
    blocks::render(&markup::parse(text), width, Mode::Task, &markup::label_of, 0).rows.into_iter().map(|r| r.line).collect()
}

/// Reserved rows for one figure: `rows` rows for the image from line `top` (under its caption).
pub struct Slot {
    pub top: usize,
    pub cols: u16,
    pub rows: u16,
    pub path: PathBuf,
    /// Columns left of the figure (the Tipp's gutter).
    pub indent: u16,
}

pub struct Task {
    pub lines: Vec<Line<'static>>,
    /// First line of each paragraph.
    pub paras: Vec<usize>,
    /// Figures that are drawn, in order of appearance.
    pub slots: Vec<Slot>,
    /// The caption line of every `@fig` of the text (drawn or not), in order.
    pub fig_lines: Vec<usize>,
    /// Where the text ends and the figures begin.
    pub text_len: usize,
    /// What each line in `lines` is on: its page, its heading, what a click does.
    pub meta: Vec<Meta>,
    /// The panel shows a sticky header row (a section, a page or a heading is known).
    pub header: bool,
    /// The line each revealed Tipp stage starts at (its title), in order.
    pub tip_starts: Vec<usize>,
    /// The `Aufgabe` row above what he is asked to do, when the text has more than that.
    pub question: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub page: u32,
    /// "4.5 Die Haupt-Funktion main": the nearest heading at or above the line.
    pub head: Option<String>,
    pub action: Option<Action>,
}

/// The sticky header for the line at the top of the view: the heading (else the example's
/// section) at the left and `S. n` at the right, on one row of `width` columns.
/// A title that a row on screen already shows (`shown`) is left out: the page stays.
pub fn header_line(c: Option<&Content>, meta: Option<&Meta>, shown: &[Line], width: usize) -> Line<'static> {
    let mut left = meta.and_then(|m| m.head.clone()).or_else(|| c.map(|c| c.section.trim().to_string()).filter(|s| !s.is_empty())).unwrap_or_default();
    if !left.is_empty() && shown.iter().any(|l| plain(l) == left.trim()) {
        left.clear();
    }
    let page = header_page(c, meta);
    let right = page.map(|p| format!("S. {p}")).unwrap_or_default();
    let room = width.saturating_sub(right.chars().count() + 2);
    let left = clip_spans(vec![Span::raw(left)], room).into_iter().map(|s| s.content.to_string()).collect::<String>();
    let gap = width.saturating_sub(left.chars().count() + right.chars().count());
    Line::from(Span::styled(format!("{left}{}{right}", " ".repeat(gap)), dim()))
}

/// The page the header names: the line's, else the example's.
pub fn header_page(c: Option<&Content>, meta: Option<&Meta>) -> Option<u32> {
    meta.map(|m| m.page).filter(|&p| p > 0).or_else(|| c.map(|c| c.page).filter(|&p| p > 0))
}

/// Rows a figure may take in a right panel `inner_h` rows high: the panel minus two. Zero when
/// the panel is too short for any image; then the caption alone is shown.
pub fn figure_max_rows(inner_h: usize) -> u16 {
    inner_h.saturating_sub(2).min(u16::MAX as usize) as u16
}

/// Shown when the script has no text for the example (its pages are not in the script yet).
const NO_TEXT: &str = "Zu dieser Aufgabe steht noch kein Text im Skript.";

/// Shown when no script is loaded at all, so the empty panel is not taken for a bug.
pub const NO_SCRIPT: &str = "Kein Skript geladen – die Aufgabenstellung steht im PP-Skript auf Moodle.";

/// After [`NO_SCRIPT`] when `pp-import` is there: the way to load it.
pub const IMPORT_HINT: &str = "Esc, dann i: Skript aus den PDFs in Downloads importieren.";

/// Source, task and figures. `panel_h` is the height of the whole right panel, not of the part
/// the task scrolls in: a figure is fitted to the panel and scrolled into view.
pub fn build(app: &App, width: usize, panel_h: usize) -> Rc<Task> {
    // Parsing and wrapping a long text with its Tipp took up to 15 ms a frame (user report: scrolling
    // lags); a frame only scrolls, so the same inputs reuse the last build.
    let key = build_key(app, width, panel_h);
    if let Some(t) = LAST.with_borrow(|l| l.as_ref().filter(|(k, _)| *k == key).map(|(_, t)| t.clone())) {
        return t;
    }
    let t = Rc::new(build_fresh(app, width, panel_h));
    LAST.with_borrow_mut(|l| *l = Some((key, t.clone())));
    t
}

thread_local! {
    static LAST: RefCell<Option<(u64, Rc<Task>)>> = const { RefCell::new(None) };
}

/// Everything `build_fresh` reads, hashed.
fn build_key(app: &App, width: usize, panel_h: usize) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (width, panel_h, app.graphics, app.cell, app.is_write(), app.script.is_some(), app.import.available, app.import.running).hash(&mut h);
    (&app.content_error, app.figure_dir(), app.tips_revealed(), app.tip_row()).hash(&mut h);
    if let Some(c) = &app.content {
        (&c.task, c.page, &c.section, c.before.as_ref().map(|b| (&b.from, &b.to, b.line))).hash(&mut h);
    }
    h.finish()
}

fn build_fresh(app: &App, width: usize, panel_h: usize) -> Task {
    let mut t = Task { lines: Vec::new(), paras: Vec::new(), slots: Vec::new(), fig_lines: Vec::new(), text_len: 0, meta: Vec::new(), header: false, tip_starts: Vec::new(), question: None };
    // With a script but nothing for this example the panel says so instead of staying blank
    // (user report: "bei Kapitel 5 und 6 fehlen fast alle Aufgabenstellungen").
    let gap = app.script.is_some() && app.content.as_ref().is_none_or(|c| c.task.trim().is_empty());
    let Some(c) = &app.content else {
        let note = match &app.content_error {
            Some(file) => Some(format!("Inhalt fehlerhaft: {file}")),
            None if gap => Some(NO_TEXT.to_string()),
            None if app.script.is_none() && app.import.available && !app.import.running => Some(format!("{NO_SCRIPT}
{IMPORT_HINT}")),
            None => app.script.is_none().then(|| NO_SCRIPT.to_string()),
        };
        if let Some(note) = note {
            t.lines.extend(note.lines().map(|l| Line::from(Span::styled(l.to_string(), dim()))));
            t.lines.push(Line::default());
            t.text_len = t.lines.len();
            t.meta.resize(t.lines.len(), Meta::default());
        }
        return t;
    };
    if gap {
        t.lines.push(Line::from(Span::styled(NO_TEXT, dim())));
        t.lines.push(Line::default());
    }
    if let (Some(b), true) = (&c.before, app.script.is_some()) {
        let text = format!("davor im Skript: {}–{} ›", b.from, b.to);
        t.lines.push(Line::from(Span::styled(text, dim())));
        t.meta.push(Meta { page: c.page, head: None, action: Some(Action::Before(b.line)) });
        t.lines.push(Line::default());
    }
    t.meta.resize(t.lines.len(), Meta::default());
    // Each `@fig` of the text is drawn where the text has it, fitted to the panel.
    let max = (width.min(u16::MAX as usize) as u16, figure_max_rows(panel_h));
    let dir = app.figure_dir();
    let mut sizer = |file: &str| dir.as_ref().and_then(|d| app.figure_size(&d.join(file), max));
    let doc = blocks::render_figs(&markup::parse(&c.task), width, Mode::Task, &markup::label_of, c.page, Some(&mut sizer));
    place_figs(&mut t, &doc.figs, dir.as_deref(), 0);
    // The rows above the text are on the page the text starts on (a text that begins with an
    // earlier `@page` must not show the example's page first and then step back).
    let first_page = doc.rows.iter().map(|r| r.page).find(|&p| p > 0).unwrap_or(c.page);
    for m in &mut t.meta {
        m.page = first_page;
    }
    // What he is asked to do gets its own label, in the colour of the mode: the script text
    // above it is context. Figures placed after it move down by that row.
    let base = t.lines.len();
    let q = question_row(&doc.rows.iter().map(|r| plain(&r.line)).collect::<Vec<_>>());
    if let Some(q) = q {
        t.slots.iter_mut().filter(|s| s.top >= base + q).for_each(|s| s.top += 1);
        t.fig_lines.iter_mut().filter(|l| **l >= base + q).for_each(|l| *l += 1);
    }
    let mode = if app.is_write() { super::panel::WRITE } else { super::ACCENT };
    for (i, r) in doc.rows.into_iter().enumerate() {
        let head = r.head.map(|h| doc.heads[h].text());
        if q == Some(i) {
            t.question = Some(t.lines.len());
            t.meta.push(Meta { page: r.page, head: head.clone(), action: None });
            t.lines.push(Line::from(Span::styled(QUESTION, bold().fg(mode))));
        }
        t.meta.push(Meta { page: r.page, head, action: r.action });
        t.lines.push(r.line);
    }
    t.header = c.page > 0 || !c.section.trim().is_empty() || !doc.heads.is_empty() || t.meta.iter().any(|m| m.page > 0);
    // The Tipp: the stages he asked for below the text, then the row that asks for the next.
    // Its rows hang off an accent gutter, so the task text and the Tipp never blur together.
    let tw = width.saturating_sub(GUTTER.len()).max(1);
    let tmax = ((tw.min(u16::MAX as usize)) as u16, max.1);
    let mut tip_sizer = |file: &str| dir.as_ref().and_then(|d| app.figure_size(&d.join(file), tmax));
    for stage in app.tips_revealed() {
        t.tip_starts.push(t.lines.len() + 1);
        t.lines.push(Line::default());
        if let Some(title) = stage.title() {
            t.lines.push(gutter(Line::from(Span::styled(title, bold()))));
        }
        t.meta.resize(t.lines.len(), Meta { page: c.page, ..Meta::default() });
        let rows = match &stage {
            Stage::Output(text) => text.lines().flat_map(|l| wrap::wrap_line(Line::from(l.to_string()), tw)).map(|line| (line, None)).collect::<Vec<_>>(),
            Stage::Script(text) | Stage::Answer(text) => {
                let doc = blocks::render_figs(&markup::parse(text), tw, Mode::Task, &markup::label_of, 0, Some(&mut tip_sizer));
                place_figs(&mut t, &doc.figs, dir.as_deref(), GUTTER.len() as u16);
                doc.rows.into_iter().map(|r| (r.line, r.action)).collect()
            }
        };
        for (line, action) in rows {
            t.lines.push(gutter(line));
            t.meta.push(Meta { page: c.page, head: None, action });
        }
    }
    if let Some(row) = app.tip_row() {
        t.lines.push(Line::default());
        t.lines.push(Line::from(Span::styled(row, dim())));
        t.meta.resize(t.lines.len() - 1, Meta::default());
        t.meta.push(Meta { page: c.page, head: None, action: Some(Action::Tip) });
    }
    if !t.lines.is_empty() {
        t.lines.push(Line::default());
    }
    t.text_len = t.lines.len();
    t.meta.resize(t.lines.len(), Meta::default());
    t.paras = paragraph_starts(&t.lines);
    t
}

/// Records where the figures of a doc sit. Its rows are pushed next, so they start at the
/// current end of `t.lines`.
fn place_figs(t: &mut Task, figs: &[blocks::FigAt], dir: Option<&std::path::Path>, indent: u16) {
    let base = t.lines.len();
    for f in figs {
        let Some(caption) = f.caption else { continue };
        t.fig_lines.push(base + caption);
        if let (Some((row, cols, rows)), Some(dir)) = (f.image, dir) {
            t.slots.push(Slot { top: base + row, cols, rows, path: dir.join(&f.file), indent });
        }
    }
}

/// The label above what he is asked to do.
pub const QUESTION: &str = "Aufgabe";

fn plain(line: &Line) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect::<String>().trim().to_string()
}

/// The row where what he is asked to do starts: the first `a)`, else the last paragraph.
/// `None` when that is where the text starts anyway (the whole text is the question).
fn question_row(rows: &[String]) -> Option<usize> {
    let label = |s: &str| {
        let mut c = s.chars();
        matches!((c.next(), c.next(), c.next()), (Some(l), Some(')'), Some(' ')) if l.is_ascii_lowercase())
    };
    let starts: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].is_empty() && (i == 0 || rows[i - 1].is_empty())).collect();
    // Only a lettered row ("a) …") is surely the question: the last paragraph is often prose or an `@page` mark.
    let q = rows.iter().position(|r| label(r))?;
    (starts.first() != Some(&q)).then_some(q)
}

/// What the Tipp's rows start with.
const GUTTER: &str = "▎ ";

fn gutter(mut line: Line<'static>) -> Line<'static> {
    line.spans.insert(0, Span::styled(GUTTER, Style::default().fg(super::ACCENT)));
    line
}

/// Lines that start a block of text: not blank, and the line before is blank (or there is none).
fn paragraph_starts(lines: &[Line]) -> Vec<usize> {
    (0..lines.len()).filter(|&i| lines[i].width() > 0 && (i == 0 || lines[i - 1].width() == 0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect()
    }

    #[test]
    fn wraps_words_and_keeps_paragraphs() {
        let got = text(&wrap("aa bb cc\n\ndd", 5, Style::default()));
        assert_eq!(got, ["aa bb", "cc", "", "dd"]);
        assert_eq!(text(&wrap("abcdefgh", 3, Style::default())), ["abc", "def", "gh"]);
    }

    /// Real task text: section titles are bold, nothing else that is short is.
    #[test]
    fn only_numbered_section_titles_are_headings() {
        for h in ["5.6 Funktion printf", "4.6 Funktion printf zur Textausgabe", "3.3.1 Kontroll-Operatoren", "10.2 Zeiger und Felder"] {
            assert!(is_heading(h), "{h}");
        }
        for t in [
            "Ausgabe",
            "Schreiben Sie ein Programm",
            "• p1 && p2 führt zunächst p1 aus",
            "a) Geben Sie x aus",
            "1. Schreiben Sie ein Programm",
            "3.14 ist ungefähr pi",
            "int main(void)",
            "return 0;",
            "5.6 Das ist ein ganzer Satz.",
            "5.6 printf(\"x\")",
            "1234.5 Euro",
        ] {
            assert!(!is_heading(t), "{t}");
        }
    }

    #[test]
    fn a_lone_numbered_line_is_bold_and_a_lone_list_line_is_not() {
        let bold_rows = |t: &str| rich(t, 60).iter().flat_map(|l| l.spans.iter()).any(|s| s.style.add_modifier.contains(ratatui::style::Modifier::BOLD));
        assert!(bold_rows("Text davor\n\n5.6 Funktion printf\n\nText danach"));
        assert!(!bold_rows("Text davor\n\n• Eingabe lesen\n\nText danach"));
        assert!(!bold_rows("Text davor\n\nAusgabe\n\nText danach"));
    }

    #[test]
    fn the_header_uses_what_is_known() {
        let line = |c: &Content, m: Option<&Meta>, w| text(&[header_line(Some(c), m, &[], w)]).remove(0);
        let c = Content { section: "4.6 printf".into(), page: 95, ..Content::default() };
        assert_eq!(line(&c, None, 20), "4.6 printf     S. 95");
        let m = Meta { page: 97, head: Some("4.7 scanf".into()), action: None };
        assert_eq!(line(&c, Some(&m), 20), "4.7 scanf      S. 97");
        let c = Content { page: 95, ..Content::default() };
        assert_eq!(line(&c, None, 20), "               S. 95");
        assert_eq!(line(&Content::default(), None, 20).trim(), "");
        let long = Meta { page: 3, head: Some("4.7 Ein sehr langer Titel".into()), action: None };
        let clipped = line(&c, Some(&long), 14);
        assert!(clipped.ends_with("S. 3") && clipped.chars().count() == 14, "{clipped:?}");
    }

    /// Regression: a VS Code panel (10–15 rows, or a narrow window where the panel goes under
    /// the code) left fewer than three rows for the figure, which then read "nicht darstellbar".
    #[test]
    fn short_panels_still_get_a_figure_height() {
        assert_eq!(figure_max_rows(15), 13);
        assert_eq!(figure_max_rows(5), 3);
        assert_eq!(figure_max_rows(3), 1);
        assert_eq!(figure_max_rows(2), 0, "too short for any image: caption only");
        assert_eq!(figure_max_rows(0), 0);
    }

    /// Real paragraph (4.6): the text is the same words as before; only the styles are new.
    #[test]
    fn rich_keeps_the_words() {
        let t = "Deklaration von printf\n\nIm folgenden führen Sie im Übersetzungsprozess nur den Präprozessor aus.";
        assert_eq!(text(&rich(t, 30)), text(&wrap(t, 30, Style::default())));
    }

    #[test]
    fn a_short_line_without_a_stop_is_a_bold_heading() {
        let lines = rich("5.6 Literale\n\nEin Satz steht hier.", 40);
        assert_eq!(text(&lines)[0], "5.6 Literale");
        assert!(lines[0].spans[0].style.add_modifier.contains(ratatui::style::Modifier::BOLD));
        assert!(!lines[2].spans[0].style.add_modifier.contains(ratatui::style::Modifier::BOLD), "prose is not bold");
        assert_eq!(text(&rich("Was gibt es aus?", 40)), ["Was gibt es aus?"]);
    }

    #[test]
    fn sub_task_labels_are_bold() {
        let lines = rich("b) Überprüfen Sie, welchen Wert.", 60);
        assert_eq!(lines[0].spans[0].content, "b) ");
        assert!(lines[0].spans[0].style.add_modifier.contains(ratatui::style::Modifier::BOLD));
    }

    #[test]
    fn bullets_hang_their_continuation_lines() {
        let t = "• p1 && p2 führt zunächst das Programm p1 aus und dann p2, wenn das gelingt.";
        let got = text(&rich(t, 30));
        assert!(got[0].starts_with("• p1"), "{got:?}");
        assert!(got[1..].iter().all(|l| l.starts_with("  ")), "{got:?}");
    }

    #[test]
    fn paragraphs_start_after_blank_lines() {
        let lines = wrap("a\nb\n\nc\n\n\nd", 9, Style::default());
        assert_eq!(paragraph_starts(&lines), [0, 3, 6]);
    }

    #[test]
    fn the_question_is_the_first_lettered_row_after_the_lead_in() {
        let rows = |s: &str| s.split('\n').map(String::from).collect::<Vec<_>>();
        assert_eq!(question_row(&rows("Text aus dem Skript.\n\na) Erweitern Sie\ndas Programm.\n\nb) Und dann")), Some(2));
        assert_eq!(question_row(&rows("a) Gleich die Frage.\n\nb) Noch eine")), None, "nothing to find above it");
        assert_eq!(question_row(&rows("Prosa.\n\nMehr Prosa.\n\n@page 101")), None, "without a lettered row no guess");
        assert_eq!(question_row(&rows("Siehe Abschnitt a) oben.\n\nx")), None, "a letter inside a sentence is not a label");
    }
}
