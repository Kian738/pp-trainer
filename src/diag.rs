//! gcc diagnostics: `F:\...\p.c:6:18: warning: overflow in conversion ... [-Woverflow]`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diag {
    pub kind: Kind,
    /// The file name gcc named (no folders); empty when unknown. An error in a header is not
    /// a place in the example's `p.c`.
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    /// `-Woverflow`, when gcc names the flag.
    pub flag: Option<String>,
}

/// Warnings and errors from gcc's stderr. Notes, context lines and caret lines are dropped;
/// the trainer shows the code itself.
pub fn parse(stderr: &str) -> Vec<Diag> {
    let mut out = Vec::new();
    for line in stderr.lines() {
        let found = [(": fatal error: ", Kind::Error), (": error: ", Kind::Error), (": warning: ", Kind::Warning)]
            .into_iter()
            .find_map(|(tag, kind)| line.find(tag).map(|i| (i, tag, kind)));
        let Some((i, tag, kind)) = found else { continue };
        let Some((file, ln, col)) = position(&line[..i]) else { continue };
        let mut message = line[i + tag.len()..].trim().to_string();
        let mut flag = None;
        if message.ends_with(']')
            && let Some(open) = message.rfind(" [-")
        {
            flag = Some(message[open + 2..message.len() - 1].to_string());
            message.truncate(open);
        }
        // gcc prints some warnings twice (once per pass); absolute paths are noise.
        let d = Diag { kind, file, line: ln, col, message: crate::present::strip_paths(&message), flag };
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// `<path>:<line>:<col>` at the end of `prefix`. The path may itself contain `:` (drive letters).
fn position(prefix: &str) -> Option<(String, usize, usize)> {
    let mut parts = prefix.rsplitn(3, ':');
    let col = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let path = parts.next()?;
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    Some((file.to_string(), line, col))
}

/// What to tell him when the build failed because there is no `main`: an empty file, or a link
/// error that names `main`/`WinMain` (gcc on Windows asks for `WinMain` when `main` is missing).
/// `None` for every other failure.
pub fn missing_main(source: &str, file: &str, raw: &str) -> Option<String> {
    if source.trim().is_empty() {
        return Some(format!("{file} ist leer – schreib zuerst int main(void) {{ … }}"));
    }
    let names_main = raw.lines().filter(|l| l.contains("undefined reference to")).any(|l| {
        let sym = l.rsplit("undefined reference to").next().unwrap_or("").trim().trim_matches(['`', '\'', '‘', '’', '"']);
        sym == "main" || sym == "WinMain"
    });
    names_main.then(|| "Es fehlt die Funktion main".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Captured from gcc 13.2 on the course examples.
    const WARN: &str = "F:\\Coding\\Programmierpraktikum\\04.06i_integer_promotion\\p.c: In function 'main':
F:\\Coding\\Programmierpraktikum\\04.06i_integer_promotion\\p.c:6:18: warning: overflow in conversion from 'int' to 'char' changes value from '255' to '-1' [-Woverflow]
    6 |         char b = 0xff;
      |                  ^~~~
";
    const ERR: &str = "05.06i_uint16/p.c: In function 'main':
05.06i_uint16/p.c:8:9: error: 'a' undeclared (first use in this function)
    8 |         a = a + a;
      |         ^
05.06i_uint16/p.c:8:9: note: each undeclared identifier is reported only once for each function it appears in
";

    #[test]
    fn parses_a_warning_with_a_drive_letter() {
        let d = parse(WARN);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].kind, d[0].line, d[0].col), (Kind::Warning, 6, 18));
        assert_eq!(d[0].message, "overflow in conversion from 'int' to 'char' changes value from '255' to '-1'");
        assert_eq!(d[0].flag.as_deref(), Some("-Woverflow"));
    }

    #[test]
    fn parses_errors_and_drops_notes() {
        let d = parse(ERR);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].kind, d[0].line), (Kind::Error, 8));
        assert_eq!(d[0].flag, None);
    }

    #[test]
    fn repeated_warnings_show_once_and_paths_are_short() {
        let one = "p.c:6:18: warning: x in F:\\a\\b.h [-Wx]\n";
        let d = parse(&format!("{one}{one}"));
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message, "x in b.h");
    }

    #[test]
    fn ignores_linker_and_other_noise() {
        assert!(parse("collect2.exe: error: ld returned 1 exit status\n").is_empty());
        assert!(parse("").is_empty());
    }

    #[test]
    fn an_empty_file_or_a_missing_main_is_named() {
        let raw = "ld: crt0.o: in function `__main': undefined reference to `WinMain'
collect2: error: ld returned 1 exit status
";
        assert_eq!(missing_main("  
	", "p.c", raw).unwrap(), "p.c ist leer – schreib zuerst int main(void) { … }");
        assert_eq!(missing_main("int f(void){return 1;}", "p.c", raw).unwrap(), "Es fehlt die Funktion main");
        assert_eq!(missing_main("x", "p.c", "p.c:5: undefined reference to `main'").unwrap(), "Es fehlt die Funktion main");
        assert_eq!(missing_main("x", "p.c", "p.c:5: undefined reference to `foo'"), None);
        assert_eq!(missing_main("x", "p.c", ""), None);
    }
}
