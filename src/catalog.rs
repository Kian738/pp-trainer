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

/// All examples, in course order. Folders without a non-empty `.c` file are skipped
/// (e.g. `04.06b` has an empty `deklaration.c` next to `p.c`).
pub fn scan(src: &dyn Source) -> io::Result<Vec<Example>> {
    let mut out = Vec::new();
    for dir in src.dirs()? {
        let Some(name) = order::parse(&dir) else { continue };
        let mut files: Vec<String> = src
            .c_files(&dir)?
            .into_iter()
            .filter(|f| src.read(&dir, f).is_ok_and(|s| !s.trim().is_empty()))
            .collect();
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
    let lower = code.to_lowercase();
    lower.contains("todo") || lower.contains("hier angeben") || lower.contains("hier einfügen")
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
    }

    impl FakeSource {
        pub fn with(entries: &[(&str, &str, &str)]) -> Self {
            let s = Self::default();
            for (d, f, c) in entries {
                s.put(d, f, c);
            }
            s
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
        ]);
        let ex = scan(&src).unwrap();
        let names: Vec<&str> = ex.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["04.05d_command_chaining", "04.06b_printf_deklaration", "05.04a_sizeof"]);
        assert_eq!(ex[0].files, ["p2.c", "p10.c"]);
        assert_eq!(ex[1].files, ["p.c"], "empty deklaration.c is not a program");
        assert_eq!((ex[2].chapter, ex[2].label.as_str(), ex[2].topic.as_str()), (5, "05.04a", "sizeof"));
    }

    #[test]
    fn detects_gaps() {
        assert!(is_gap(r#"printf("ß: %s\n", "ToDo: Hier Hex-Werte einfügen");"#));
        assert!(is_gap("// Definition von a und b hier angeben"));
        assert!(!is_gap("printf(\"Hallo\\n\");"));
    }
}
