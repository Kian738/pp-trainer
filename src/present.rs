//! Pure text helpers for the result screen: exit statuses, control characters, linker
//! errors, paths. No terminal and no colours in here.

/// Signals Cygwin programs die from. Cygwin reports them as `sig << 8` in the exit status.
fn is_signal(sig: i32) -> bool {
    (1..=31).contains(&sig)
}

/// German crash text for an exit status that is really a signal (`sig << 8`, low byte 0).
/// `None` for an ordinary exit code.
pub fn crash_text(code: i32) -> Option<String> {
    if code <= 0xff || code & 0xff != 0 {
        return None;
    }
    let sig = code >> 8;
    if !is_signal(sig) {
        return None;
    }
    Some(match sig {
        11 => "Absturz: Speicherzugriff (SIGSEGV)".to_string(),
        8 => "Absturz: SIGFPE (Division durch 0?)".to_string(),
        6 => "abgebrochen (SIGABRT)".to_string(),
        n => format!("Absturz (Signal {n})"),
    })
}

/// Control characters made visible: `\a` becomes `␇` and so on; other C0 characters `^X`.
/// Newlines and tabs stay, they are layout.
pub fn visible_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' | '\t' => out.push(c),
            '\x07' => out.push('␇'),
            '\x08' => out.push('␈'),
            '\x0c' => out.push('␌'),
            '\x0b' => out.push('␋'),
            '\r' => out.push('␍'),
            '\0' => out.push('␀'),
            c if (c as u32) < 0x20 => {
                out.push('^');
                out.push((c as u8 + 0x40) as char);
            }
            '\x7f' => out.push_str("^?"),
            c => out.push(c),
        }
    }
    out
}

/// `99973` becomes `99 973`.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// `… 99 973 Zeilen weggelassen`.
pub fn omitted_note(lines: usize) -> String {
    format!("… {} {} weggelassen", thousands(lines), if lines == 1 { "Zeile" } else { "Zeilen" })
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// True when `code` calls `name(` (not `fscanf` for `scanf`, not a longer identifier).
fn calls(code: &str, name: &str) -> bool {
    let mut from = 0;
    while let Some(at) = code[from..].find(name) {
        let start = from + at;
        let end = start + name.len();
        from = end;
        if code[..start].chars().next_back().is_some_and(is_ident) {
            continue;
        }
        if code[end..].trim_start().starts_with('(') {
            return true;
        }
    }
    false
}

/// The program reads standard input; the run gives it an empty one.
pub fn reads_stdin(code: &str) -> bool {
    ["scanf", "getchar", "gets", "vscanf"].iter().any(|n| calls(code, n))
        || (code.contains("stdin") && ["fgets", "fscanf", "getc", "fgetc", "fread", "getline"].iter().any(|n| calls(code, n)))
}

/// Replaces absolute paths in `text` by their file name: `F:\a\p.c:5:` becomes `p.c:5:`.
pub fn strip_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token = String::new();
    for c in text.chars() {
        if c.is_whitespace() || matches!(c, '\'' | '`' | '"' | '‘' | '’' | '(' | ')') {
            out.push_str(&short_token(&token));
            token.clear();
            out.push(c);
        } else {
            token.push(c);
        }
    }
    out.push_str(&short_token(&token));
    out
}

fn short_token(t: &str) -> String {
    let b = t.as_bytes();
    let drive = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    if !(t.starts_with('/') || t.starts_with("\\\\") || drive) {
        return t.to_string();
    }
    match t.rsplit(['/', '\\']).next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => t.to_string(),
    }
}

/// One undefined symbol from the linker, with the source line when ld named it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkIssue {
    pub symbol: String,
    pub line: Option<usize>,
}

impl LinkIssue {
    pub fn text(&self) -> String {
        match self.line {
            Some(n) => format!("Verlinken fehlgeschlagen: {} ist nicht definiert (Z. {n})", self.symbol),
            None => format!("Verlinken fehlgeschlagen: {} ist nicht definiert", self.symbol),
        }
    }
}

/// `p.c:5: undefined reference to `foo'` becomes one issue per symbol and line.
pub fn link_issues(raw: &str) -> Vec<LinkIssue> {
    let mut out: Vec<LinkIssue> = Vec::new();
    for l in raw.lines() {
        let Some(at) = l.find("undefined reference to") else { continue };
        let rest = &l[at + "undefined reference to".len()..];
        let symbol = rest.trim().trim_matches(['`', '\'', '‘', '’', '"']).to_string();
        if symbol.is_empty() {
            continue;
        }
        let line = l[..at].trim_end().trim_end_matches(':').rsplit(':').next().and_then(|n| n.trim().parse().ok());
        if !out.iter().any(|i| i.symbol == symbol && i.line == line) {
            out.push(LinkIssue { symbol, line });
        }
    }
    out
}

/// The raw lines of a failed build, with paths stripped and ld's own noise dropped.
pub fn raw_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .filter(|l| !l.starts_with("collect2") && !l.trim().is_empty() && !l.contains("ld returned"))
        .map(strip_paths)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_become_german_crash_texts() {
        assert_eq!(crash_text(2816).unwrap(), "Absturz: Speicherzugriff (SIGSEGV)");
        assert_eq!(crash_text(8 << 8).unwrap(), "Absturz: SIGFPE (Division durch 0?)");
        assert_eq!(crash_text(6 << 8).unwrap(), "abgebrochen (SIGABRT)");
        assert_eq!(crash_text(3328).unwrap(), "Absturz (Signal 13)");
    }

    #[test]
    fn ordinary_exit_codes_are_not_crashes() {
        for code in [0, 1, 42, 255, 257, 2817, 32 << 8, -1073741819] {
            assert_eq!(crash_text(code), None, "{code}");
        }
    }

    #[test]
    fn control_characters_are_visible() {
        assert_eq!(visible_controls("a\x07b\x08c\x0cd\x0be\rf\0g\x01h\x1b"), "a␇b␈c␌d␋e␍f␀g^Ah^[");
        assert_eq!(visible_controls("x\ny\tz"), "x\ny\tz", "layout characters stay");
        assert_eq!(visible_controls("ß ä"), "ß ä");
    }

    #[test]
    fn numbers_get_groups() {
        assert_eq!(thousands(5), "5");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1 000");
        assert_eq!(thousands(99973), "99 973");
        assert_eq!(omitted_note(99973), "… 99 973 Zeilen weggelassen");
        assert_eq!(omitted_note(1), "… 1 Zeile weggelassen");
    }

    #[test]
    fn stdin_readers_are_found() {
        assert!(reads_stdin("int x; scanf(\"%d\", &x);"));
        assert!(reads_stdin("c = getchar ();"));
        assert!(reads_stdin("fgets(buf, 8, stdin);"));
        assert!(!reads_stdin("sscanf(s, \"%d\", &x); fscanf(f, \"%d\", &x);"), "other streams");
        assert!(!reads_stdin("int scanfx = 1; printf(\"scanf\");"));
        assert!(!reads_stdin("fgets(buf, 8, f);"));
    }

    #[test]
    fn absolute_paths_are_cut_to_the_file() {
        assert_eq!(strip_paths(r"F:\Coding\PP\04.05a_main\p.c:5: undefined"), "p.c:5: undefined");
        assert_eq!(strip_paths("/cygdrive/f/Coding/PP/04.05a_main/p.c:6:2: x"), "p.c:6:2: x");
        assert_eq!(strip_paths("in 'F:\\a\\b.c' and a / b"), "in 'b.c' and a / b");
        assert_eq!(strip_paths("relative/dir/p.c"), "relative/dir/p.c");
    }

    #[test]
    fn linker_errors_name_the_symbol_and_line() {
        let raw = "/usr/lib/gcc/x86_64-pc-cygwin/ld: /tmp/ccAB.o: in function `main':\n/cygdrive/f/PP/p.c:5: undefined reference to `foo'\n/cygdrive/f/PP/p.c:5: undefined reference to `foo'\n/cygdrive/f/PP/p.c:7: undefined reference to `bar'\ncollect2: error: ld returned 1 exit status\n";
        let issues = link_issues(raw);
        assert_eq!(issues, [LinkIssue { symbol: "foo".into(), line: Some(5) }, LinkIssue { symbol: "bar".into(), line: Some(7) }]);
        assert_eq!(issues[0].text(), "Verlinken fehlgeschlagen: foo ist nicht definiert (Z. 5)");
        let none = link_issues("undefined reference to `WinMain'\n");
        assert_eq!(none[0].text(), "Verlinken fehlgeschlagen: WinMain ist nicht definiert");
    }

    #[test]
    fn raw_errors_lose_noise_and_paths() {
        let lines = raw_lines("/cygdrive/f/x/p.c: weird thing\ncollect2: error: ld returned 1 exit status\n\n");
        assert_eq!(lines, ["p.c: weird thing"]);
    }
}
