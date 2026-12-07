//! The examples in the course repository. Read through [`Source`] so the logic runs on fakes.

use crate::order::{self, natural_cmp};
use std::io;
use std::path::{Path, PathBuf};

/// Filesystem access the trainer needs from the course repository.
pub trait Source {
    /// Names of the folders directly under the root.
    fn dirs(&self) -> io::Result<Vec<String>>;
    /// Names of the `.c` files directly in `dir`.
    fn c_files(&self, dir: &str) -> io::Result<Vec<String>>;
    fn read(&self, dir: &str, file: &str) -> io::Result<String>;
    fn path(&self, dir: &str, file: &str) -> PathBuf;
    /// The course version of the file (git `HEAD`), which his edits do not change.
    fn course(&self, _dir: &str, _file: &str) -> Option<String> {
        None
    }
}

/// One example folder: one card for scheduling, one or more programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// Folder name, also the key in the state file.
    pub name: String,
    pub chapter: u32,
    pub label: String,
    pub topic: String,
    /// Non-empty `.c` files in natural order.
    pub files: Vec<String>,
}

/// All examples, in course order. A blank `.c` file next to a non-blank one is skipped
/// (`04.06b` has an empty `deklaration.c` next to `p.c`). A folder whose files are all blank
/// is kept: there he writes the whole program himself (`04.05a_main`, `04.05b_return`).
pub fn scan(src: &dyn Source) -> io::Result<Vec<Example>> {
    let mut out = Vec::new();
    for dir in src.dirs()? {
        let Some(name) = order::parse(&dir) else { continue };
        let all = src.c_files(&dir)?;
        let filled: Vec<String> =
            all.iter().filter(|f| src.read(&dir, f).is_ok_and(|s| !s.trim().is_empty())).cloned().collect();
        let mut files = if filled.is_empty() { all } else { filled };
        if files.is_empty() {
            continue;
        }
        files.sort_by(|a, b| natural_cmp(a, b));
        out.push(Example { name: dir, chapter: name.chapter, label: name.label, topic: name.topic, files });
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(out)
}

/// True when the source asks him to write code (a gap) rather than to read it:
/// `ToDo: Hier Hex-Werte einfügen`, `// Definition von a und b hier angeben`.
pub fn is_gap(code: &str) -> bool {
    code.trim().is_empty() || marker_line(code).is_some() || main_is_empty(code)
}

/// 1-based line of the first gap marker (`ToDo`, `hier angeben`, `hier einfügen`).
fn marker_line(code: &str) -> Option<usize> {
    code.lines().position(|l| {
        let lower = l.to_lowercase();
        lower.contains("todo") || lower.contains("hier angeben") || lower.contains("hier einfügen")
    }).map(|i| i + 1)
}

/// The line to put the cursor on when he has to fill a gap: the marker, else the line after
/// the `{` of an empty `main` (the same line when `{}` sits on one line).
pub fn gap_line(code: &str) -> Option<usize> {
    if code.trim().is_empty() {
        return Some(1);
    }
    if let Some(n) = marker_line(code) {
        return Some(n);
    }
    let brace = empty_main_brace(code)?;
    let line = code[..brace].matches('\n').count() + 1;
    let has_next = code[brace..].contains('\n');
    let same_line_close = code[brace..].lines().next().is_some_and(|l| l.contains('}'));
    Some(if has_next && !same_line_close { line + 1 } else { line })
}

/// `int main(void) { }`, also with only comments or blank lines inside: he writes the body.
pub fn main_is_empty(code: &str) -> bool {
    empty_main_brace(code).is_some()
}

/// 1-based line where the body of `main` starts: the line after its `{` (or the `{` line itself
/// when code follows the brace there). `None` without a `main` function.
pub fn main_body_line(code: &str) -> Option<usize> {
    let (brace, _) = main_brace(code)?;
    let line = code[..brace].matches('\n').count() + 1;
    let rest = code[brace + 1..].lines().next().unwrap_or("");
    Some(if rest.trim().is_empty() { line + 1 } else { line })
}

/// Byte index of the `{` of an empty `main`.
fn empty_main_brace(code: &str) -> Option<usize> {
    main_brace(code).filter(|&(_, empty)| empty).map(|(i, _)| i)
}

/// Byte index of the `{` of the first `main` with a body, and whether that body is empty.
fn main_brace(code: &str) -> Option<(usize, bool)> {
    let b = code.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut from = 0;
    while let Some(at) = code[from..].find("main") {
        let (start, end) = (from + at, from + at + 4);
        from = end;
        if (start > 0 && ident(b[start - 1])) || b.get(end).is_some_and(|&c| ident(c)) {
            continue;
        }
        let i = skip_blank(b, end);
        if b.get(i) != Some(&b'(') {
            continue;
        }
        let Some(close) = code[i..].find(')') else { continue };
        let j = skip_blank(b, i + close + 1);
        if b.get(j) == Some(&b'{') {
            return Some((j, b.get(skip_blank(b, j + 1)) == Some(&b'}')));
        }
    }
    None
}

/// Index of the next byte that is not whitespace or inside a comment.
fn skip_blank(b: &[u8], mut i: usize) -> usize {
    loop {
        match (b.get(i), b.get(i + 1)) {
            (Some(c), _) if c.is_ascii_whitespace() => i += 1,
            (Some(b'/'), Some(b'/')) => i += b[i..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - i),
            (Some(b'/'), Some(b'*')) => {
                i += b[i + 2..].windows(2).position(|w| w == b"*/").map_or(b.len() - i, |p| p + 4)
            }
            _ => return i,
        }
    }
}

/// The real repository on disk.
pub struct FsSource {
    pub root: PathBuf,
}

impl FsSource {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// True when `root` holds at least one example folder.
    pub fn looks_like_course(root: &Path) -> bool {
        std::fs::read_dir(root).is_ok_and(|rd| {
            rd.flatten().any(|e| e.path().is_dir() && order::parse(&e.file_name().to_string_lossy()).is_some())
        })
    }
}

impl Source for FsSource {
    fn dirs(&self) -> io::Result<Vec<String>> {
        Ok(std::fs::read_dir(&self.root)?
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect())
    }

    fn c_files(&self, dir: &str) -> io::Result<Vec<String>> {
        Ok(std::fs::read_dir(self.root.join(dir))?
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.to_lowercase().ends_with(".c"))
            .collect())
    }

    fn read(&self, dir: &str, file: &str) -> io::Result<String> {
        let bytes = std::fs::read(self.path(dir, file))?;
        Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
    }

    fn path(&self, dir: &str, file: &str) -> PathBuf {
        self.root.join(dir).join(file)
    }

    fn course(&self, dir: &str, file: &str) -> Option<String> {
        use crate::course::Git;
        let spec = format!("HEAD:./{dir}/{file}");
        let out = crate::course::SystemGit.run(Some(&self.root), &["show", &spec], Some(std::time::Duration::from_secs(3))).ok()?;
        out.ok.then(|| out.stdout.replace("\r\n", "\n"))
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    /// In-memory repository: `(dir, file) -> content`; a dir with no files is `(dir, "")`.
    /// Clones share the files, so a test can change them after handing one to the app.
    #[derive(Default, Clone)]
    pub struct FakeSource {
        pub files: Rc<RefCell<BTreeMap<(String, String), String>>>,
        /// The git `HEAD` versions, where a test sets one.
        pub course: Rc<RefCell<BTreeMap<(String, String), String>>>,
    }

    impl FakeSource {
        pub fn with(entries: &[(&str, &str, &str)]) -> Self {
            let s = Self::default();
            for (d, f, c) in entries {
                s.put(d, f, c);
            }
            s
        }
        pub fn remove_dir(&self, dir: &str) {
            self.files.borrow_mut().retain(|k, _| k.0 != dir);
        }
        pub fn put(&self, dir: &str, file: &str, content: &str) {
            self.files.borrow_mut().insert((dir.into(), file.into()), content.into());
        }
    }

    impl Source for FakeSource {
        fn dirs(&self) -> io::Result<Vec<String>> {
            let mut d: Vec<String> = self.files.borrow().keys().map(|k| k.0.clone()).collect();
            d.dedup();
            Ok(d)
        }
        fn c_files(&self, dir: &str) -> io::Result<Vec<String>> {
            Ok(self.files.borrow().keys().filter(|k| k.0 == dir && k.1.ends_with(".c")).map(|k| k.1.clone()).collect())
        }
        fn read(&self, dir: &str, file: &str) -> io::Result<String> {
            self.files
                .borrow()
                .get(&(dir.to_string(), file.to_string()))
                .cloned()
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        }
        fn path(&self, dir: &str, file: &str) -> PathBuf {
            PathBuf::from("/fake").join(dir).join(file)
        }
        fn course(&self, dir: &str, file: &str) -> Option<String> {
            self.course.borrow().get(&(dir.to_string(), file.to_string())).cloned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeSource;
    use super::*;

    #[test]
    fn scans_in_course_order_and_skips_noise() {
        let src = FakeSource::with(&[
            ("05.04a_sizeof", "p.c", "int main(){}"),
            ("04.06b_printf_deklaration", "deklaration.c", "\n\n  \n"),
            ("04.06b_printf_deklaration", "p.c", "int main(){}"),
            ("04.05d_command_chaining", "p10.c", "x"),
            ("04.05d_command_chaining", "p2.c", "x"),
            ("04.05d_command_chaining", "notes.txt", "x"),
            (".vscode", "run.c", "x"),
            ("04.99z_empty", "", ""),
            ("04.05a_main", "p.c", "

"),
        ]);
        let ex = scan(&src).unwrap();
        let names: Vec<&str> = ex.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["04.05a_main", "04.05d_command_chaining", "04.06b_printf_deklaration", "05.04a_sizeof"]);
        assert_eq!(ex[0].files, ["p.c"], "a folder of only blank files is a write-from-scratch task");
        assert_eq!(ex[1].files, ["p2.c", "p10.c"]);
        assert_eq!(ex[2].files, ["p.c"], "empty deklaration.c is not a program");
        assert_eq!((ex[3].chapter, ex[3].label.as_str(), ex[3].topic.as_str()), (5, "05.04a", "sizeof"));
    }

    #[test]
    fn detects_gaps() {
        assert!(is_gap(r#"printf("ß: %s\n", "ToDo: Hier Hex-Werte einfügen");"#));
        assert!(is_gap("// Definition von a und b hier angeben"));
        assert!(!is_gap("printf(\"Hallo\\n\");"));
    }
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    #[test]
    fn the_gap_line_is_the_marker_or_the_empty_main_body() {
        assert_eq!(gap_line("#include <stdio.h>\n// ToDo: x\nint main(void) {\n}\n"), Some(2), "marker first");
        assert_eq!(gap_line("#include <stdio.h>\n\nint main(void) {\n}\n"), Some(4), "line after the brace");
        assert_eq!(gap_line("int main(void) {\n    // hier\n}\n"), Some(2));
        assert_eq!(gap_line("int main(void) { }\n"), Some(1), "one-liner");
        assert_eq!(gap_line("int main(void){return 0;}"), None);
        assert!(is_gap("int main(void) {}") && !is_gap("int main(void){return 0;}"));
        assert!(is_gap("

") && gap_line("

") == Some(1), "blank file: write it all");
    }
}
