//! Inline C inside the task's prose: which parts of a paragraph are code, and how they look.
//! Pure: the ranges come from the text alone, the colours from `highlight` (keywords, types).

use super::code::tok_style;
use crate::highlight::{self, Tok};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use std::ops::Range;

/// What plain identifiers get: the highlighter has no colour for them.
const IDENT: Color = Color::Cyan;

/// Longest `<...>` that counts as a header name (`<stdio.h>`).
const MAX_ANGLE: usize = 30;

/// The directives that follow a `#` in C.
const DIRECTIVES: [&str; 10] = ["include", "define", "undef", "ifdef", "ifndef", "if", "elif", "else", "endif", "pragma"];

/// `printf(` and `read_input(` are calls; "Zahl(en)" and "Größe(n)" are German plurals in
/// brackets: a call name is ASCII and starts lower-case, or has an underscore or a digit.
fn looks_like_a_call(word: &str) -> bool {
    word.is_ascii() && (word.starts_with(|c: char| c.is_ascii_lowercase()) || word.contains(['_', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9']))
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word that ends at byte `end` (trailing spaces skipped), if there is one.
fn word_before(text: &str, end: usize) -> Option<Range<usize>> {
    let head = text[..end].trim_end();
    let start = head.rfind(|c: char| !word_char(c)).map_or(0, |k| k + head[k..].chars().next().map_or(1, char::len_utf8));
    (start < head.len()).then_some(start..head.len())
}

/// The word that starts at byte `start` (leading spaces skipped), if there is one.
fn word_after(text: &str, start: usize) -> Option<Range<usize>> {
    let tail = &text[start..];
    let lead = tail.len() - tail.trim_start().len();
    let from = start + lead;
    let len: usize = text[from..].chars().take_while(|&c| word_char(c)).map(char::len_utf8).sum();
    (len > 0).then_some(from..from + len)
}

/// `%d`, `%.2lf`, `%-5s`: a `%` with flags, width, precision and length, then one conversion letter.
fn format_spec(text: &str, at: usize) -> Option<Range<usize>> {
    let rest = &text[at + 1..];
    let body: usize = rest.chars().take_while(|c| "-+ #0123456789.lhLzjt".contains(*c)).map(char::len_utf8).sum();
    let conv = rest[body..].chars().next().filter(|c| "diouxXeEfFgGaAcspn".contains(*c))?;
    Some(at..at + 1 + body + conv.len_utf8())
}

/// A number that can only be C: hex (`0xffffffff`, `0x7b`) or with an exponent (`1.4142136e+00`).
/// Plain numbers and section numbers ("Abschnitt 4.6") stay prose. Returns the length in bytes.
fn literal(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at..];
    let b = rest.as_bytes();
    let end = |n: usize| (!rest[n..].starts_with(word_char)).then_some(n);
    if (rest.starts_with("0x") || rest.starts_with("0X")) && b.get(2).is_some_and(u8::is_ascii_hexdigit) {
        let n = 2 + b[2..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
        let n = n + b[n..].iter().take_while(|c| matches!(c, b'u' | b'U' | b'l' | b'L')).count();
        return end(n);
    }
    let int = b.iter().take_while(|c| c.is_ascii_digit()).count();
    let frac = if b.get(int) == Some(&b'.') { 1 + b[int + 1..].iter().take_while(|c| c.is_ascii_digit()).count() } else { 0 };
    let e = int + frac;
    if int == 0 || !matches!(b.get(e), Some(b'e' | b'E')) {
        return None;
    }
    let sign = usize::from(matches!(b.get(e + 1), Some(b'+' | b'-')));
    let digits = b[(e + 1 + sign).min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    (digits > 0).then_some(e + 1 + sign + digits).and_then(end)
}

/// Byte ranges of `text` that are code. Identifiers followed by `(`, `&&` and `||` with their
/// operands, format specifiers, escapes (`\n`), `#include`, `<stdio.h>`, and C keywords and
/// types. German prose such as "C17-Standard" has none of these and stays plain.
pub fn code_ranges(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for op in ["&&", "||"] {
        for (at, _) in text.match_indices(op) {
            out.push(at..at + 2);
            // Operands are code when they look like identifiers (`p1`, `x_2`), not German words.
            for operand in [word_before(text, at), word_after(text, at + 2)].into_iter().flatten() {
                if text[operand.clone()].chars().any(|c| c.is_ascii_digit() || c == '_') {
                    out.push(operand);
                }
            }
        }
    }
    let mut prev: Option<char> = None;
    for (at, c) in text.char_indices() {
        match c {
            '%' => out.extend(format_spec(text, at)),
            // An escape of C, not a path (`C:\Users`) and not a word (`\Zeichen`).
            // `\temp` and `\new` in a path are words: the letter after the escape ends the word.
            '\\' if prev != Some(':') => {
                let mut next = text[at + 1..].chars();
                if let Some(n) = next.next().filter(|n| "ntr0abfv\\\"'".contains(*n))
                    && !next.next().is_some_and(char::is_alphabetic)
                {
                    out.push(at..at + 1 + n.len_utf8());
                }
            }
            // A preprocessor directive: `#include`, never `# Zeichen` (a number sign in prose).
            '#' if prev.is_none_or(char::is_whitespace) => {
                let name: String = text[at + 1..].chars().take_while(|c| c.is_ascii_lowercase()).collect();
                if DIRECTIVES.contains(&name.as_str()) {
                    out.push(at..at + 1 + name.len());
                }
            }
            '<' => {
                if let Some(len) = text[at..].find('>').filter(|&e| e > 1 && e <= MAX_ANGLE) {
                    let inside = &text[at + 1..at + len];
                    if !inside.contains(char::is_whitespace) {
                        out.push(at..at + len + 1);
                    }
                }
            }
            c if word_char(c) && !prev.is_some_and(word_char) => {
                let end = at + text[at..].chars().take_while(|&x| word_char(x)).map(char::len_utf8).sum::<usize>();
                let word = &text[at..end];
                let call = text[end..].starts_with('(') && looks_like_a_call(word);
                let kw = highlight::line(word, &mut false)
                    .iter()
                    .any(|(t, r)| matches!(t, Tok::Keyword | Tok::Type) && r.start == 0 && r.end == word.len());
                if call || kw {
                    // A pointer type reads as one: `char*`, `void *` stays `void` and `*`.
                    let star = if kw && text[end..].starts_with('*') { 1 } else { 0 };
                    out.push(at..end + star);
                } else if let Some(n) = literal(text, at) {
                    out.push(at..at + n);
                }
            }
            _ => {}
        }
        prev = Some(c);
    }
    merge(out)
}

/// Sorted, with overlapping and touching ranges joined.
fn merge(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.retain(|r| !r.is_empty());
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start < last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// The text as spans: `base` for prose, and for code the highlighter's colour of the token it
/// starts in (identifiers in `IDENT`).
pub fn spans(text: &str, base: Style) -> Vec<Span<'static>> {
    if !text.contains(['*', '`']) {
        return guessed(text, base);
    }
    let mut out = Vec::new();
    for run in crate::markup::runs(text) {
        let mut style = base;
        if run.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        if run.italic {
            style = style.add_modifier(Modifier::ITALIC);
        }
        if run.code {
            out.extend(marked_code(&run.text, style));
        } else {
            out.extend(guessed(&run.text, style));
        }
    }
    out
}

/// Code the text says is code (a `` `…` `` mark): every part is code, coloured by token.
fn marked_code(text: &str, base: Style) -> Vec<Span<'static>> {
    let toks = highlight::line(text, &mut false);
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let tok = toks.iter().find(|(_, r)| r.contains(&at));
        let end = tok.map_or(text.len(), |(_, r)| r.end.min(text.len()));
        let end = if end > at { end } else { text.len() };
        let style = match tok.map_or(Tok::Plain, |(t, _)| *t) {
            Tok::Plain => Style::default().fg(IDENT),
            t => tok_style(t),
        };
        out.push(Span::styled(text[at..end].to_string(), base.patch(style)));
        at = end;
    }
    out
}

/// The spans of text without marks: code is guessed (see `code_ranges`).
pub(super) fn guessed(text: &str, base: Style) -> Vec<Span<'static>> {
    let toks = highlight::line(text, &mut false);
    let code_style = |at: usize| {
        let tok = toks.iter().find(|(_, r)| r.contains(&at)).map_or(Tok::Plain, |(t, _)| *t);
        match tok {
            Tok::Plain => Style::default().fg(IDENT),
            t => tok_style(t),
        }
    };
    let mut out = Vec::new();
    let mut at = 0;
    for r in code_ranges(text) {
        if r.start > at {
            out.push(Span::styled(text[at..r.start].to_string(), base));
        }
        out.push(Span::styled(text[r.clone()].to_string(), base.patch(code_style(r.start))));
        at = r.end;
    }
    if at < text.len() {
        out.push(Span::styled(text[at..].to_string(), base));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code parts of `text`, as the reader will see them.
    fn code(text: &str) -> Vec<&str> {
        code_ranges(text).into_iter().map(|r| &text[r]).collect()
    }

    /// Real paragraph (3.3, Kontroll-Operatoren): the operators; German words beside them are prose.
    #[test]
    fn operators_are_code_and_prose_next_to_them_is_not() {
        let t = "Mit den Kontroll-Operatoren && und || lässt sich in der Shell die Ausführung koppeln.";
        assert_eq!(code(t), ["&&", "||"]);
    }

    /// Real paragraph (3.3, `p1 && p2`): operands that look like identifiers are code too.
    #[test]
    fn identifier_operands_with_digits_are_code() {
        let t = "• p1 && p2 führt zunächst das Programm p1 aus.";
        assert_eq!(code(t), ["p1", "&&", "p2"]);
    }

    /// Real paragraph (4.6 printf): a header name is code, the word printf in prose is not.
    #[test]
    fn header_names_are_code_and_prose_is_not() {
        let t = "Die Funktion printf ist in der Header-Datei <stdio.h> deklariert.";
        assert_eq!(code(t), ["<stdio.h>"]);
    }

    /// A call, a format specifier and an escape inside a printed string.
    #[test]
    fn calls_specifiers_and_escapes() {
        let t = "Mit printf(\"b: %u\\n\", b); gibt man aus.";
        assert_eq!(code(t), ["printf", "%u", "\\n"]);
    }

    /// German prose with a standard's name: nothing is code.
    #[test]
    fn german_prose_with_c17_is_plain() {
        assert!(code("Der C17-Standard ist für diese Übung gültig.").is_empty());
        assert_eq!(code("Der Typ int speichert eine Ganzzahl."), ["int"], "a keyword or type is code");
    }

    /// Regression: these German texts were coloured as code.
    #[test]
    fn prose_that_looks_like_code_stays_plain() {
        assert!(code("Geben Sie die Zahl(en) ein und lesen Sie Wert(e) aus.").is_empty(), "plural in brackets");
        assert!(code("Ordner anna\\temp und anna\\new sind Pfade.").is_empty(), "a letter after the escape: a word");
        assert!(code("Die Datei liegt in C:\\Users\\anna\\Uebung.").is_empty(), "a Windows path");
        assert!(code("# Zeichen sind hier gemeint, Größe # 3").is_empty(), "a number sign in prose");
        assert!(code("Ist a < b und c > d, dann gilt a < c.").is_empty(), "comparisons with spaces");
        assert_eq!(code("Schreiben Sie #include <stdio.h> an den Anfang."), ["#include", "<stdio.h>"]);
        assert_eq!(code("Aufruf f(x) und main(void) und read_input(a)"), ["f", "main", "void", "read_input"]);
    }

    /// The printf table (S. 90): pointer types, hex and exponent literals; prose numbers stay plain.
    #[test]
    fn pointer_types_and_unmistakable_literals() {
        assert_eq!(code("Zeigern char* bzw. void*"), ["char*", "void*"]);
        assert_eq!(code("unsigned int a = 0xffffffff; gibt 7b als 0x7b"), ["unsigned", "int", "0xffffffff", "0x7b"]);
        assert_eq!(code("Exponentialdarstellung, z.B. 1.4142136e+00"), ["1.4142136e+00"]);
        assert!(code("Abschnitt 4.6 auf S. 90, also 3 Werte, 0xZZ und 12e").is_empty());
    }

    /// Regression guard: umlauts and `…` next to code never split a character.
    #[test]
    fn multibyte_neighbours_do_not_panic() {
        for t in ["…printf(…)…", "äöü&&ß", "Größe<stdio.h>…", "ä%dö", "…\\n…", "#…", "<…>", "&&", "||…", "…%", "\\", "#", "<"] {
            let joined: String = spans(t, Style::default()).iter().map(|s| s.content.to_string()).collect();
            assert_eq!(joined, t);
        }
    }

    fn styled(t: &str) -> Vec<(String, bool, bool, Option<Color>)> {
        spans(t, Style::default())
            .into_iter()
            .map(|s| (s.content.to_string(), s.style.add_modifier.contains(Modifier::BOLD), s.style.add_modifier.contains(Modifier::ITALIC), s.style.fg))
            .collect()
    }

    #[test]
    fn marks_render_bold_italic_and_code() {
        let s = styled("Der **Zeiger** zeigt auf *irgendwas* und `x + 1`.");
        assert_eq!(s[0], ("Der ".into(), false, false, None));
        assert_eq!(s[1], ("Zeiger".into(), true, false, None));
        assert_eq!(s[3], ("irgendwas".into(), false, true, None));
        assert!(s.iter().any(|(t, b, i, c)| t == "x + " && !b && !i && *c == Some(IDENT)), "{s:?}");
        assert!(s.iter().any(|(t, _, _, c)| t == "1" && c.is_some()), "tokens keep their colour: {s:?}");
        let joined: String = s.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(joined, "Der Zeiger zeigt auf irgendwas und x + 1.", "marks are not shown");
    }

    /// An explicit mark wins over the guess; bold keeps the guess for what the mark leaves open.
    #[test]
    fn marked_code_is_code_even_when_it_does_not_look_like_it() {
        assert_eq!(code("Der Wert `Zahl` und `p1`"), Vec::<&str>::new(), "the guess alone finds nothing here");
        let s = styled("Der Wert `Zahl`");
        assert_eq!(s.last().unwrap(), &("Zahl".to_string(), false, false, Some(IDENT)));
        let s = styled("**nutze printf(x)**");
        assert!(s.iter().all(|x| x.1), "bold throughout");
        assert!(s.iter().any(|x| x.0 == "printf" && x.3.is_some()), "the guess still runs inside bold: {s:?}");
    }

    /// Text without marks renders as it always did, stars of C included.
    #[test]
    fn text_without_marks_is_unchanged() {
        for t in ["Zeiger *p und *q, a * b", "char* bzw. void*", "x*y*z", "int *p = &x;"] {
            let marked = spans(t, Style::default());
            assert_eq!(marked, guessed(t, Style::default()), "{t}");
        }
    }

    #[test]
    fn spans_keep_the_whole_text_in_order() {
        let t = "Mit printf(\"%d\") gehts";
        let joined: String = spans(t, Style::default()).iter().map(|s| s.content.to_string()).collect();
        assert_eq!(joined, t);
        let s = spans("int x", Style::default());
        assert_eq!(s[0].style.fg, Some(Color::LightBlue), "a type takes the highlighter's colour");
        assert_eq!(s[1].style.fg, None, "prose stays plain");
    }
}
