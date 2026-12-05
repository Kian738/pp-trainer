//! A small C highlighter: enough to read the course examples, not a parser.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tok {
    Plain,
    Keyword,
    Type,
    Str,
    Number,
    Comment,
    Preproc,
}

const KEYWORDS: &[&str] = &[
    "if", "else", "for", "while", "do", "return", "switch", "case", "default", "break", "continue", "goto",
    "sizeof", "typedef", "struct", "union", "enum", "static", "const", "extern", "volatile", "register",
    "inline", "restrict", "auto", "constexpr", "nullptr", "true", "false", "alignof", "typeof",
];
const TYPES: &[&str] = &[
    "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "bool", "_Bool",
    "_BitInt", "_Complex", "_Decimal32", "_Decimal64", "_Decimal128", "size_t", "int8_t", "int16_t",
    "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "complex",
];

/// Spans of one line as `(kind, byte range)`. `in_block` carries `/* ... */` across lines.
pub fn line(text: &str, in_block: &mut bool) -> Vec<(Tok, std::ops::Range<usize>)> {
    let b = text.as_bytes();
    let mut out: Vec<(Tok, std::ops::Range<usize>)> = Vec::new();
    let mut push = |t: Tok, r: std::ops::Range<usize>| {
        if r.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((lt, lr)) if *lt == t && lr.end == r.start => lr.end = r.end,
            _ => out.push((t, r)),
        }
    };
    let mut i = 0;
    if *in_block {
        match text.find("*/") {
            Some(e) => {
                push(Tok::Comment, 0..e + 2);
                i = e + 2;
                *in_block = false;
            }
            None => {
                push(Tok::Comment, 0..b.len());
                return out;
            }
        }
    }
    if text.trim_start().starts_with('#') {
        push(Tok::Preproc, i..b.len());
        return out;
    }
    while i < b.len() {
        let c = b[i];
        if text[i..].starts_with("//") {
            push(Tok::Comment, i..b.len());
            break;
        }
        if text[i..].starts_with("/*") {
            match text[i + 2..].find("*/") {
                Some(e) => {
                    push(Tok::Comment, i..i + 2 + e + 2);
                    i += e + 4;
                }
                None => {
                    push(Tok::Comment, i..b.len());
                    *in_block = true;
                    break;
                }
            }
            continue;
        }
        if c == b'"' || c == b'\'' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            let end = (j + 1).min(b.len());
            push(Tok::Str, i..end);
            i = end;
            continue;
        }
        if c.is_ascii_alphanumeric() || c == b'_' {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || (c.is_ascii_digit() && b[j] == b'.'))
            {
                j += 1;
            }
            let w = &text[i..j];
            let t = if c.is_ascii_digit() {
                Tok::Number
            } else if KEYWORDS.contains(&w) {
                Tok::Keyword
            } else if TYPES.contains(&w) {
                Tok::Type
            } else {
                Tok::Plain
            };
            push(t, i..j);
            i = j;
            continue;
        }
        let w = text[i..].chars().next().map_or(1, char::len_utf8);
        push(Tok::Plain, i..i + w);
        i += w;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<(Tok, String)> {
        let mut blk = false;
        line(src, &mut blk).into_iter().map(|(t, r)| (t, src[r].to_string())).collect()
    }

    #[test]
    fn colours_a_course_line() {
        let k = kinds("\tchar b = 0xff; // ß");
        assert!(k.contains(&(Tok::Type, "char".into())));
        assert!(k.contains(&(Tok::Number, "0xff".into())));
        assert_eq!(k.last().unwrap(), &(Tok::Comment, "// ß".into()));
    }

    #[test]
    fn strings_with_escapes_and_preproc() {
        let k = kinds(r#"printf("a\"b %d\n", 1.5DD);"#);
        assert!(k.contains(&(Tok::Str, r#""a\"b %d\n""#.into())));
        assert!(k.contains(&(Tok::Number, "1.5DD".into())));
        assert_eq!(kinds("#include <stdio.h>"), [(Tok::Preproc, "#include <stdio.h>".into())]);
    }

    #[test]
    fn block_comments_span_lines() {
        let mut blk = false;
        let a = line("int a; /* start", &mut blk);
        assert!(blk);
        assert_eq!(a.last().unwrap().0, Tok::Comment);
        let b = line("still */ return 0;", &mut blk);
        assert!(!blk);
        assert_eq!(b[0], (Tok::Comment, 0..8));
        assert!(b.iter().any(|(t, _)| *t == Tok::Keyword));
    }

    #[test]
    fn char_literals_with_escaped_quotes_stay_whole() {
        let k = kinds(r#"char q = '\''; char d = '"';"#);
        assert!(k.contains(&(Tok::Str, r"'\''".into())), "{k:?}");
        assert!(k.contains(&(Tok::Str, "'\"'".into())), "a double quote inside a char literal: {k:?}");
        assert!(k.contains(&(Tok::Type, "char".into())));
    }

    #[test]
    fn line_comments_win_over_code_before_them() {
        let k = kinds("x = 1; // printf(\"a\"); /* b */");
        assert_eq!(k.last().unwrap(), &(Tok::Comment, "// printf(\"a\"); /* b */".into()));
        assert!(!k.iter().any(|(t, s)| *t == Tok::Str && s.contains('a')), "no string inside a comment: {k:?}");
    }

    #[test]
    fn unterminated_string_does_not_panic() {
        let k = kinds("\"abc\\");
        assert_eq!(k[0].0, Tok::Str);
    }
}
