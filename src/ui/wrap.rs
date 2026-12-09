//! Cutting styled text to a width: wrapping (result and task panel) and clipping with `…`
//! (code pane). Widths are display columns, not chars.

use super::dim;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

fn cell_width(c: char) -> usize {
    UnicodeWidthChar::width(c).unwrap_or(0)
}

/// Wraps one styled line to `width` columns. Breaks at the last space of a full row; a word
/// longer than the row is cut. Leading spaces of the line stay (output is often indented).
pub fn wrap_line(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    wrap_hanging(line, width, width)
}

/// Like [`wrap_line`], but the rows after the first are `rest` columns wide (for a prefix
/// such as a code continuation mark).
pub fn wrap_hanging(line: Line<'static>, first: usize, rest: usize) -> Vec<Line<'static>> {
    let (first, rest) = (first.max(1), rest.max(1));
    let cells: Vec<(char, Style)> = line.spans.iter().flat_map(|s| s.content.chars().map(|c| (c, s.style))).collect();
    let mut rows: Vec<Vec<(char, Style)>> = Vec::new();
    let mut row: Vec<(char, Style)> = Vec::new();
    let mut used = 0;
    for cell in cells {
        let width = if rows.is_empty() { first } else { rest };
        // A cell wider than the row (a wide character in a one-column row) becomes a `…`.
        let (cell, w) = match cell_width(cell.0) {
            w if w > width.max(1) => (('…', cell.1), 1),
            w => (cell, w),
        };
        if used + w > width && !row.is_empty() {
            // Carry the unfinished word to the next row when the row has a space to break at.
            let indent = row.iter().position(|c| c.0 != ' ');
            // The carried part plus this cell must fit the next row, else the word is cut.
            let fits = |i: usize| row[i + 1..].iter().map(|c| cell_width(c.0)).sum::<usize>() + w <= rest;
            let space = row
                .iter()
                .rposition(|c| c.0 == ' ')
                .filter(|&i| cell.0 != ' ' && indent.is_some_and(|f| f < i) && fits(i));
            let carry = match space {
                Some(i) => {
                    let tail = row.split_off(i + 1);
                    row.pop();
                    tail
                }
                None => Vec::new(),
            };
            rows.push(std::mem::replace(&mut row, carry));
            used = row.iter().map(|c| cell_width(c.0)).sum();
            if cell.0 == ' ' && row.is_empty() {
                continue;
            }
        }
        used += w;
        row.push(cell);
    }
    rows.push(row);
    rows.into_iter().map(|r| Line::from(regroup(r))).collect()
}

/// Cells back into spans of equal style.
fn regroup(cells: Vec<(char, Style)>) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut text = String::new();
    let mut style = Style::default();
    for (c, s) in cells {
        if !text.is_empty() && s != style {
            spans.push(Span::styled(std::mem::take(&mut text), style));
        }
        style = s;
        text.push(c);
    }
    if !text.is_empty() {
        spans.push(Span::styled(text, style));
    }
    spans
}

/// `spans` cut to `width` columns; when something was cut the last column is a dim `…`.
pub fn clip_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    let total: usize = spans.iter().flat_map(|s| s.content.chars()).map(cell_width).sum();
    if total <= width || width == 0 {
        return if width == 0 { vec![] } else { spans };
    }
    let keep = width - 1;
    let mut out = Vec::new();
    let mut used = 0;
    for s in spans {
        let mut text = String::new();
        for c in s.content.chars() {
            let w = cell_width(c);
            if used + w > keep {
                break;
            }
            used += w;
            text.push(c);
        }
        let full = text.chars().count() == s.content.chars().count();
        if !text.is_empty() {
            out.push(Span::styled(text, s.style));
        }
        if !full {
            break;
        }
    }
    out.push(Span::styled("…", dim()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect()
    }

    #[test]
    fn wraps_at_spaces_and_cuts_long_words() {
        let got = wrap_line(Line::from("aa bb cc dd"), 5);
        assert_eq!(text(&got), ["aa bb", "cc dd"]);
        assert_eq!(text(&wrap_line(Line::from("abcdefgh"), 3)), ["abc", "def", "gh"]);
        assert_eq!(text(&wrap_line(Line::from("  indented text"), 8)), ["  indent", "ed text"]);
        assert_eq!(text(&wrap_line(Line::default(), 4)), [""]);
    }

    #[test]
    fn hanging_rows_are_narrower() {
        let got = wrap_hanging(Line::from("aaaa bbbb cccc"), 9, 4);
        assert_eq!(text(&got), ["aaaa bbbb", "cccc"]);
        for l in wrap_hanging(Line::from("aaaaaa bbbbbbb"), 12, 4).iter().skip(1) {
            assert!(l.width() <= 4, "{l:?}");
        }
    }

    #[test]
    fn styles_survive_the_wrap() {
        let red = Style::default().fg(Color::Red);
        let got = wrap_line(Line::from(vec![Span::raw("ab "), Span::styled("cdef", red)]), 4);
        assert_eq!(text(&got), ["ab", "cdef"]);
        assert_eq!(got[1].spans[0].style, red);
    }

    #[test]
    fn rows_never_exceed_the_width() {
        for width in 1..9 {
            for l in wrap_line(Line::from("ein Satz mit längeren Wörtern und ß"), width) {
                assert!(l.width() <= width, "{width}: {l:?}");
            }
        }
    }

    #[test]
    fn clipping_ends_in_a_dim_ellipsis() {
        let got = clip_spans(vec![Span::raw("abc"), Span::raw("defgh")], 6);
        let s: String = got.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(s, "abcde…");
        assert_eq!(got.last().unwrap().style, dim());
        let fits = clip_spans(vec![Span::raw("abc")], 3);
        assert_eq!(fits.len(), 1);
        assert!(clip_spans(vec![Span::raw("abc")], 0).is_empty());
    }
}

#[cfg(test)]
mod wide_tests {
    use super::*;

    #[test]
    fn a_wide_character_never_makes_a_row_wider_than_the_width() {
        for width in [1, 2, 3] {
            for l in wrap_line(Line::from("日x本y"), width) {
                assert!(l.width() <= width, "row wider than {width} columns: {l:?}");
            }
        }
    }
}
