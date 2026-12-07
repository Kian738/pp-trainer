//! His code against the official solution, line by line: only the lines that differ, with the
//! changed words marked. Comments, blank lines and indentation do not count: the task text puts
//! comments in the code, and how far he indents is his business. Pure logic; `ui` colours it.

use similar::{Algorithm, ChangeTag, DiffOp};

/// Which side a row comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The line before a change, for orientation (dim).
    Context,
    Mine,
    Solution,
}

/// A line's text in pieces; `true` marks a piece that changed.
pub type Parts = Vec<(String, bool)>;

/// A shown line: its pieces, each marked when it is what differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub side: Side,
    pub parts: Parts,
}

impl Row {
    pub fn text(&self) -> String {
        self.parts.iter().map(|p| p.0.as_str()).collect()
    }
}

/// The rows to show; empty when the code is the solution's (comments and spacing aside).
pub fn rows(mine: &str, solution: &str) -> Vec<Row> {
    let (a, b) = (code_lines(mine), code_lines(solution));
    let mut out = Vec::new();
    let plain = |side, s: &str| Row { side, parts: vec![(s.to_string(), false)] };
    for op in similar::capture_diff_slices(Algorithm::Patience, &a, &b) {
        let (old, new) = (op.old_range(), op.new_range());
        if let DiffOp::Equal { .. } = op {
            continue;
        }
        if let Some(prev) = old.start.checked_sub(1).and_then(|i| a.get(i)) {
            out.push(plain(Side::Context, prev));
        }
        // Lines that replace each other in pairs get their changed words marked.
        let pairs = old.len().min(new.len());
        if matches!(op, DiffOp::Replace { .. }) {
            for k in 0..pairs {
                let (m, s) = words(&a[old.start + k], &b[new.start + k]);
                out.push(Row { side: Side::Mine, parts: m });
                out.push(Row { side: Side::Solution, parts: s });
            }
        } else {
            out.extend(a[old.start..old.end].iter().map(|l| plain(Side::Mine, l)));
            out.extend(b[new.start..new.end].iter().map(|l| plain(Side::Solution, l)));
            continue;
        }
        out.extend(a[old.start + pairs..old.end].iter().map(|l| plain(Side::Mine, l)));
        out.extend(b[new.start + pairs..new.end].iter().map(|l| plain(Side::Solution, l)));
    }
    out
}

/// Both lines split into pieces, the changed ones marked.
fn words(old: &str, new: &str) -> (Parts, Parts) {
    let (mut m, mut s) = (Vec::new(), Vec::new());
    for (tag, piece) in similar::utils::diff_words(Algorithm::Myers, old, new) {
        match tag {
            ChangeTag::Equal => {
                m.push((piece.to_string(), false));
                s.push((piece.to_string(), false));
            }
            ChangeTag::Delete => m.push((piece.to_string(), true)),
            ChangeTag::Insert => s.push((piece.to_string(), true)),
        }
    }
    (m, s)
}

/// The code without comments, each line trimmed, blank lines dropped.
pub fn code_lines(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut block = false;
    for line in code.lines() {
        let (text, still) = strip_comments(line, block);
        block = still;
        let t = text.trim();
        if !t.is_empty() {
            out.push(t.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    out
}

/// The line without `//` and `/* */` comments (strings and char literals are kept as they
/// are). `block`: the line starts inside a block comment. Returns whether the next one does.
fn strip_comments(line: &str, mut block: bool) -> (String, bool) {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if block {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block = false;
                out.push(' ');
            }
            continue;
        }
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => break,
            ('/', Some('*')) => {
                chars.next();
                block = true;
            }
            ('"' | '\'', _) => {
                quote = Some(c);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    (out, block)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: &str = "#include <stdio.h>\n\nint main(void)\n{\n    // Ihr Code hier\n\n}\n";
    const SOL: &str = "#include <stdio.h>\n\nint main(void)\n{\n    printf(\"Hallo\\n\");\n}\n";

    fn texts(rows: &[Row]) -> Vec<(Side, String)> {
        rows.iter().map(|r| (r.side, r.text())).collect()
    }

    #[test]
    fn the_same_code_with_other_comments_and_spacing_has_no_rows() {
        let mine = "#include <stdio.h>\nint main(void) {\n\tprintf(\"Hallo\\n\"); // fertig\n}";
        assert_eq!(rows(&mine.replace(" {", "\n{"), SOL), []);
        assert_eq!(rows("int  a = 1; /* x */", "int a = 1;"), []);
    }

    #[test]
    fn a_missing_line_shows_the_line_before_it_and_the_solutions_line() {
        let r = rows(GAP, SOL);
        assert_eq!(texts(&r), [(Side::Context, "{".into()), (Side::Solution, "printf(\"Hallo\\n\");".into())]);
    }

    #[test]
    fn a_changed_line_marks_only_the_changed_word() {
        let r = rows("int main()\n{\n    char a = 0x7f;\n}", "int main()\n{\n    unsigned char a = 0x7f;\n}");
        assert_eq!(r[1].side, Side::Mine);
        assert_eq!(r[2].side, Side::Solution);
        assert!(r[1].parts.iter().all(|p| !p.1), "nothing of his line is missing from the solution's: {r:?}");
        let marked: String = r[2].parts.iter().filter(|p| p.1).map(|p| p.0.as_str()).collect();
        assert_eq!(marked.trim(), "unsigned");
    }

    #[test]
    fn comment_markers_inside_strings_are_code() {
        assert_eq!(code_lines("puts(\"// nein\"); // ja\nchar c = '/'; /* a\n b */ int d;"), ["puts(\"// nein\");", "char c = '/';", "int d;"]);
    }
}
