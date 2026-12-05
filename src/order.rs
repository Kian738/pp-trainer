//! Ordering of example folders. The course names them `<chapter>.<section><letter>_<topic>`,
//! e.g. `04.06i_integer_promotion`; the order is the natural sort of those names.

use std::cmp::Ordering;

/// The parts of an example folder name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub chapter: u32,
    pub section: u32,
    /// `04.06i` as written in the folder name.
    pub label: String,
    /// `integer promotion`: underscores become spaces.
    pub topic: String,
}

/// Parses `04.06i_integer_promotion`. Anything else (`.git`, `.vscode`, notes) is not an example.
pub fn parse(name: &str) -> Option<Name> {
    let (label, topic) = name.split_once('_').map_or((name, ""), |(l, t)| (l, t));
    let (chapter, rest) = label.split_once('.')?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if chapter.is_empty() || !chapter.bytes().all(|b| b.is_ascii_digit()) || digits == 0 {
        return None;
    }
    let letters = &rest[digits..];
    if !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(Name {
        chapter: chapter.parse().ok()?,
        section: rest[..digits].parse().ok()?,
        label: label.to_string(),
        topic: topic.replace('_', " "),
    })
}

/// Natural order: runs of digits compare as numbers, everything else case-insensitively.
/// `4.10` comes after `4.9`, `p2.c` before `p10.c`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let n = take_number(&mut x);
                let m = take_number(&mut y);
                let by_value = n.trim_start_matches('0').len().cmp(&m.trim_start_matches('0').len());
                let ord = by_value.then_with(|| n.trim_start_matches('0').cmp(m.trim_start_matches('0')));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(c), Some(d)) => {
                let ord = c.to_lowercase().cmp(d.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                x.next();
                y.next();
            }
        }
    }
}

fn take_number(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut s = String::new();
    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
        s.push(c);
        it.next();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_course_names() {
        let n = parse("04.06i_integer_promotion").unwrap();
        assert_eq!((n.chapter, n.section, n.label.as_str()), (4, 6, "04.06i"));
        assert_eq!(n.topic, "integer promotion");
        assert_eq!(parse("05.06m_ß").unwrap().topic, "ß");
        assert_eq!(parse("05.06e_literal_binär").unwrap().topic, "literal binär");
    }

    #[test]
    fn rejects_other_folders() {
        for n in [".git", ".vscode", "notes", "04_x", "a.01_x", "04.x_y", "04.06-i_x"] {
            assert!(parse(n).is_none(), "{n}");
        }
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["10.01a_x", "04.06j_b", "04.10a_c", "04.06i_a", "04.9a_d", "05.04a_e"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["04.06i_a", "04.06j_b", "04.9a_d", "04.10a_c", "05.04a_e", "10.01a_x"]);
        let mut f = vec!["p10.c", "p2.c", "p1.c", "deklaration.c"];
        f.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(f, ["deklaration.c", "p1.c", "p2.c", "p10.c"]);
    }

    #[test]
    fn natural_order_is_total_on_equal_numbers() {
        assert_eq!(natural_cmp("a01", "a1"), "a01".cmp("a1"));
        assert_eq!(natural_cmp("x", "x"), Ordering::Equal);
    }
}
