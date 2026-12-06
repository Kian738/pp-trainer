//! The task text next to the code: where it comes from, the text, the figures. Built as one
//! list of lines so the panel can scroll it; figure slots are reserved rows the image is
//! drawn over.

use super::wrap::clip_spans;
use super::{bold, dim, inline, wrap};
use crate::app::App;
use crate::content::Content;
use crate::figures::Gallery;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::path::PathBuf;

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

/// The task text with its structure, from the text alone (the words stay as they are): a
/// sub-task label `a)` is bold, a short line on its own without a final stop is a heading, a
/// `•` item hangs its continuation lines by two columns, and inline C takes the highlighter's
/// colours (see `inline`).
pub fn rich(text: &str, width: usize) -> Vec<Line<'static>> {
    let raws: Vec<&str> = text.trim_end().lines().collect();
    let mut out = Vec::new();
    for (i, raw) in raws.iter().enumerate() {
        let words = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() {
            out.push(Line::default());
            continue;
        }
        let alone = (i == 0 || raws[i - 1].trim().is_empty()) && (i + 1 == raws.len() || raws[i + 1].trim().is_empty());
        if alone && is_heading(&words) {
            out.extend(wrap::wrap_line(Line::from(Span::styled(words, bold())), width));
        } else if let Some(item) = words.strip_prefix("• ") {
            let body = wrap::wrap_line(Line::from(inline::spans(item, Style::default())), width.saturating_sub(2));
            for (k, row) in body.into_iter().enumerate() {
                let lead = if k == 0 { "• " } else { "  " };
                let mut spans = vec![Span::raw(lead)];
                spans.extend(row.spans);
                out.push(Line::from(spans));
            }
        } else {
            let spans = match label(&words) {
                Some((lab, rest)) => {
                    let mut s = vec![Span::styled(format!("{lab} "), bold())];
                    s.extend(inline::spans(rest, Style::default()));
                    s
                }
                None => inline::spans(&words, Style::default()),
            };
            out.extend(wrap::wrap_line(Line::from(spans), width));
        }
    }
    out
}

/// `a) Geben Sie …` → (`a)`, `Geben Sie …`): a lower-case letter, a parenthesis, a space.
fn label(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_lowercase() && b[1] == b')' && b[2] == b' ').then(|| (&s[..2], &s[3..]))
}

/// A heading: a section number with at least one dot ("5.6 Funktion printf"), then a capital
/// letter; at most 60 columns and no final stop. A list line, a code line or a number in prose
/// ("3.14 ist ungefähr pi") is not one.
fn is_heading(s: &str) -> bool {
    let Some((number, title)) = s.split_once(' ') else { return false };
    let parts: Vec<&str> = number.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()))
        && title.chars().next().is_some_and(char::is_uppercase)
        && s.chars().count() <= 60
        && !s.ends_with(['.', ':', '?', '!', ',', ';', ')', '{', '}'])
}

/// "4.6 Funktion printf zur Textausgabe · S. 95", from whatever of the two is known.
pub fn source_line(c: &Content) -> Option<String> {
    let page = (c.page > 0).then(|| format!("S. {}", c.page));
    match (c.section.trim(), page) {
        ("", None) => None,
        ("", Some(p)) => Some(p),
        (s, None) => Some(s.to_string()),
        (s, Some(p)) => Some(format!("{s} · {p}")),
    }
}

/// Reserved rows for one figure: the caption line at `start`, then `rows` rows for the image.
pub struct Slot {
    pub start: usize,
    pub cols: u16,
    pub rows: u16,
    pub path: PathBuf,
}

pub struct Task {
    pub lines: Vec<Line<'static>>,
    /// First line of each paragraph.
    pub paras: Vec<usize>,
    /// Figures that are drawn, in order of appearance.
    pub slots: Vec<Slot>,
    /// Where the text ends and the figures begin.
    pub text_len: usize,
}

/// Rows a figure may take in a right panel `inner_h` rows high: the panel minus two. Zero when
/// the panel is too short for any image; then the caption alone is shown.
pub fn figure_max_rows(inner_h: usize) -> u16 {
    inner_h.saturating_sub(2).min(u16::MAX as usize) as u16
}

/// Source, task and figures. `panel_h` is the height of the whole right panel, not of the part
/// the task scrolls in: a figure is fitted to the panel and scrolled into view.
pub fn build(app: &App, gallery: &mut Gallery, width: usize, panel_h: usize) -> Task {
    let mut t = Task { lines: Vec::new(), paras: Vec::new(), slots: Vec::new(), text_len: 0 };
    let Some(c) = &app.content else {
        if let Some(file) = &app.content_error {
            t.lines.push(Line::from(Span::styled(format!("Inhalt fehlerhaft: {file}"), dim())));
            t.lines.push(Line::default());
            t.text_len = t.lines.len();
        }
        return t;
    };
    if let Some(s) = source_line(c) {
        t.lines.extend(wrap(&s, width, dim()));
    }
    t.lines.extend(rich(&c.task, width));
    let n = c.figures.len();
    let inline = gallery.active();
    if n > 0 && !inline {
        let hint = if n == 1 { "Abbildung · Esc, dann b öffnet sie".to_string() } else { format!("{n} Abbildungen · Esc, dann b öffnet sie") };
        t.lines.push(Line::from(Span::styled(hint, dim())));
    }
    if !t.lines.is_empty() {
        t.lines.push(Line::default());
    }
    t.text_len = t.lines.len();
    if !inline {
        t.paras = paragraph_starts(&t.lines);
        return t;
    }
    let max_rows = figure_max_rows(panel_h);
    for (i, fig) in c.figures.iter().enumerate() {
        let name = if n == 1 { "Abbildung".to_string() } else { format!("Abbildung {}/{n}", i + 1) };
        let mut caption = vec![name];
        if fig.page > 0 {
            caption.push(format!("S. {}", fig.page));
        }
        if !fig.caption.trim().is_empty() {
            caption.push(fig.caption.trim().to_string());
        }
        let path = app.figure_path(i);
        let size = path.as_ref().filter(|_| max_rows >= 1).and_then(|p| gallery.size(p, (width.min(u16::MAX as usize) as u16, max_rows)));
        let start = t.lines.len();
        match (size, path) {
            (Some((cols, rows)), Some(path)) => {
                t.lines.push(Line::from(clip_spans(vec![Span::styled(caption.join(" · "), dim())], width)));
                t.lines.extend(std::iter::repeat_n(Line::default(), rows as usize));
                t.slots.push(Slot { start, cols, rows, path });
            }
            _ => {
                caption.insert(1, "nicht darstellbar".into());
                caption.push("Esc, dann b öffnet sie".into());
                t.lines.push(Line::from(clip_spans(vec![Span::styled(caption.join(" · "), dim())], width)));
            }
        }
        t.lines.push(Line::default());
    }
    t.paras = paragraph_starts(&t.lines[..t.text_len]);
    t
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
    fn source_line_uses_what_is_known() {
        let mut c = Content { section: "4.6 printf".into(), page: 95, ..Content::default() };
        assert_eq!(source_line(&c).unwrap(), "4.6 printf · S. 95");
        c.section.clear();
        assert_eq!(source_line(&c).unwrap(), "S. 95");
        c.page = 0;
        assert_eq!(source_line(&c), None);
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
}
