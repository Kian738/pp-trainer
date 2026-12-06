//! Soll/Ist: where the output first leaves the reference. Pure text logic; the screens colour it.

use crate::write_task::normalized;

/// What is wrong at the first differing line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// Both sides have the line; the texts start to differ at this 0-based char column.
    Col(usize),
    /// The output ends before this line (the reference has it).
    Missing,
    /// The reference ends before this line (the output has more).
    Extra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diff {
    /// 0-based line of the first difference.
    pub line: usize,
    pub at: At,
    /// Every difference is spaces or tabs: removing them makes the texts equal.
    pub whitespace_only: bool,
}

impl Diff {
    /// The right side of the verdict header: `Zeile 2, ab Zeichen 9 anders`, `Zeile 3 fehlt`.
    pub fn text(&self) -> String {
        let n = self.line + 1;
        match self.at {
            At::Col(c) => format!("Zeile {n}, ab Zeichen {} anders", c + 1),
            At::Missing => format!("Zeile {n} fehlt"),
            At::Extra => format!("Zeile {n} zu viel"),
        }
    }

    /// The char column the marks of line `line` start at, if that line is the differing one.
    /// A line that only one side has is marked from its start.
    pub fn mark_from(&self, line: usize, side: Side) -> Option<usize> {
        if line != self.line {
            return None;
        }
        match (self.at, side) {
            (At::Col(c), _) => Some(c),
            (At::Missing, Side::Reference) | (At::Extra, Side::Output) => Some(0),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Reference,
    Output,
}

/// The first difference between reference and output, compared like `write_task::check` does
/// (trailing spaces per line and trailing blank lines are ignored). `None` when they match.
pub fn first_difference(reference: &str, output: &str) -> Option<Diff> {
    let (a, b) = (normalized(reference), normalized(output));
    let line = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i))?;
    let at = match (a.get(line), b.get(line)) {
        (Some(r), Some(o)) => At::Col(r.chars().zip(o.chars()).take_while(|(x, y)| x == y).count()),
        (Some(_), None) => At::Missing,
        _ => At::Extra,
    };
    let strip = |s: &str| s.chars().filter(|c| *c != ' ' && *c != '\t').collect::<String>();
    let whitespace_only = a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| strip(x) == strip(y));
    Some(Diff { line, at, whitespace_only })
}

/// `text` cut at char column `col` (not a byte offset): the part before and the part from there.
/// A column past the end gives the whole text and an empty rest.
pub fn split_at_col(text: &str, col: usize) -> (&str, &str) {
    let at = text.char_indices().nth(col).map_or(text.len(), |(i, _)| i);
    text.split_at(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_has_no_difference() {
        assert_eq!(first_difference("a \n\n", "a\n"), None);
        assert_eq!(first_difference("", ""), None);
    }

    #[test]
    fn the_column_is_the_first_char_that_differs() {
        let d = first_difference("pi: 3.14159", "pi: 3.15159\n").unwrap();
        assert_eq!((d.line, d.at), (0, At::Col(7)));
        assert_eq!(d.text(), "Zeile 1, ab Zeichen 8 anders");
        assert!(!d.whitespace_only);
        let d = first_difference("a\nb\nc", "a\nb\nx").unwrap();
        assert_eq!((d.line, d.at), (2, At::Col(0)));
    }

    #[test]
    fn a_short_output_line_differs_where_it_ends() {
        let d = first_difference("pi: 3.1415", "pi: 3.14").unwrap();
        assert_eq!(d.at, At::Col(8), "the text that is missing starts right after the output");
        let d = first_difference("pi: 3.14", "pi: 3.1415").unwrap();
        assert_eq!(d.at, At::Col(8), "the output has more than the reference");
    }

    #[test]
    fn a_line_only_one_side_has_is_missing_or_extra() {
        let d = first_difference("a\nb", "a\n").unwrap();
        assert_eq!((d.line, d.at, d.text().as_str()), (1, At::Missing, "Zeile 2 fehlt"));
        let d = first_difference("a", "a\nzu viel\n").unwrap();
        assert_eq!((d.line, d.at, d.text().as_str()), (1, At::Extra, "Zeile 2 zu viel"));
        let d = first_difference("a", "").unwrap();
        assert_eq!((d.line, d.at), (0, At::Missing));
    }

    #[test]
    fn whitespace_only_is_told_apart() {
        let d = first_difference("a: 1", "a:  1").unwrap();
        assert!(d.whitespace_only);
        assert_eq!(d.at, At::Col(3));
        assert!(first_difference("a:\t1\nb", "a: 1\nb").unwrap().whitespace_only);
        assert!(!first_difference("a: 1", "a: 2").unwrap().whitespace_only);
        assert!(!first_difference("a\nb", "a").unwrap().whitespace_only, "a missing line is no spacing");
        assert!(!first_difference("a b\nc", "a  b\nd").unwrap().whitespace_only, "a later real difference counts");
    }

    #[test]
    fn columns_are_chars_not_bytes() {
        let d = first_difference("Größe: 5", "Grösse: 5").unwrap();
        assert_eq!(d.at, At::Col(3), "ö is one char");
        let (head, tail) = split_at_col("Größe: 5", 3);
        assert_eq!((head, tail), ("Grö", "ße: 5"));
        assert_eq!(split_at_col("äöü", 3), ("äöü", ""));
        assert_eq!(split_at_col("äöü", 9), ("äöü", ""));
        assert_eq!(split_at_col("äöü", 0), ("", "äöü"));
    }

    #[test]
    fn marks_start_where_each_side_needs_them() {
        let d = first_difference("a\nbcd", "a\nbx").unwrap();
        assert_eq!(d.mark_from(1, Side::Reference), Some(1));
        assert_eq!(d.mark_from(1, Side::Output), Some(1));
        assert_eq!(d.mark_from(0, Side::Output), None);
        let missing = first_difference("a\nb", "a").unwrap();
        assert_eq!(missing.mark_from(1, Side::Reference), Some(0));
        assert_eq!(missing.mark_from(1, Side::Output), None);
        let extra = first_difference("a", "a\nb").unwrap();
        assert_eq!(extra.mark_from(1, Side::Output), Some(0));
        assert_eq!(extra.mark_from(1, Side::Reference), None);
    }
}
