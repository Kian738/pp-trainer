//! Course material for an example (task text, the script's output, figures). Kept out of git:
//! it lives in `<home>/content` or `<repo>/content` as `<example folder>.json`.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Figure {
    pub page: u32,
    pub caption: String,
    /// Relative to the folder of the content file.
    pub file: String,
}

/// Script text between the previous example and this one's task (see `docs/content-format.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Before {
    pub from: String,
    pub to: String,
    /// 0-based line in `script.md` where it starts.
    pub line: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Content {
    pub id: String,
    pub label: String,
    pub section: String,
    pub page: u32,
    /// Paragraphs separated by a blank line.
    pub task: String,
    /// What the script's own run printed, by file name.
    pub expected: BTreeMap<String, String>,
    pub explain: String,
    /// The course data's figure list. Never shown: the `@fig` lines of `task` and `explain`
    /// decide which figure is drawn and where (this list does not match the script).
    pub figures: Vec<Figure>,
    pub before: Option<Before>,
    /// 0-based line in `script.md` where `task` starts.
    pub line: Option<usize>,
    /// The official solution's complete program for the example's file (from the "Lösung"
    /// edition of the script), when it differs from the given code.
    pub solution: Option<String>,
    /// What the "Lösung" edition adds to the task: written answers, filled boxes (markup).
    pub answer: String,
    /// What the example's program reads from its input; the run needs no question then.
    pub stdin: Option<String>,
    /// Program arguments (`./p a b`) the example's run is given; empty: none.
    pub args: Vec<String>,
}

/// The file with the whole script, next to the example files.
pub const SCRIPT: &str = "script.md";

pub trait ContentSource {
    fn get(&self, id: &str) -> Option<Content>;
    /// The folder the content for `id` was found in (figure files are relative to it).
    fn dir_of(&self, id: &str) -> Option<PathBuf>;
    /// The file name of a content file for `id` that exists but does not parse.
    fn error(&self, _id: &str) -> Option<String> {
        None
    }
    /// The whole script (`script.md`) and the folder it is in, if there is one.
    fn script(&self) -> Option<(String, PathBuf)> {
        None
    }
}

/// Looks in each dir in turn; the first one with `<id>.json` wins.
pub struct FsContent {
    pub dirs: Vec<PathBuf>,
}

impl FsContent {
    fn found(&self, id: &str) -> Option<(PathBuf, Content)> {
        self.found_as(id).or_else(|| self.found_as(short_key(id)?))
    }

    fn found_as(&self, name: &str) -> Option<(PathBuf, Content)> {
        self.dirs.iter().find_map(|d| {
            let text = std::fs::read_to_string(d.join(format!("{name}.json"))).ok()?;
            let c = serde_json::from_str(&text).ok()?;
            Some((d.clone(), c))
        })
    }
}

/// "05.07b" of "05.07b_implicit_cast_short": the extractor names a file by this key when the
/// script prints only the key (user report: most tasks of chapter 5 had no text).
fn short_key(id: &str) -> Option<&str> {
    id.split_once('_').map(|(k, _)| k).filter(|k| !k.is_empty())
}

impl ContentSource for FsContent {
    fn get(&self, id: &str) -> Option<Content> {
        self.found(id).map(|f| f.1)
    }

    fn dir_of(&self, id: &str) -> Option<PathBuf> {
        self.found(id).map(|f| f.0)
    }

    fn error(&self, id: &str) -> Option<String> {
        if self.found(id).is_some() {
            return None;
        }
        let name = format!("{id}.json");
        self.dirs.iter().any(|d| d.join(&name).is_file()).then_some(name)
    }

    fn script(&self) -> Option<(String, PathBuf)> {
        self.dirs.iter().find_map(|d| Some((std::fs::read_to_string(d.join(SCRIPT)).ok()?, d.clone())))
    }
}

/// Nothing at all.
pub struct NoContent;

impl ContentSource for NoContent {
    fn get(&self, _: &str) -> Option<Content> {
        None
    }

    fn dir_of(&self, _: &str) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    /// In-memory content, shared between clones.
    #[derive(Clone, Default)]
    pub struct MemContent {
        map: Rc<RefCell<HashMap<String, (PathBuf, Content)>>>,
        broken: Rc<RefCell<HashMap<String, String>>>,
        script: Rc<RefCell<Option<String>>>,
        script_dir: Rc<RefCell<Option<PathBuf>>>,
    }

    impl MemContent {
        pub fn put_script(&self, text: &str) {
            *self.script.borrow_mut() = Some(text.into());
        }

        /// Where the script's figure files are (default `c`).
        pub fn put_script_dir(&self, dir: &std::path::Path) {
            *self.script_dir.borrow_mut() = Some(dir.to_path_buf());
        }

        pub fn put_broken(&self, id: &str, file: &str) {
            self.broken.borrow_mut().insert(id.into(), file.into());
        }

        pub fn put(&self, id: &str, dir: &str, c: Content) {
            self.map.borrow_mut().insert(id.into(), (PathBuf::from(dir), c));
        }
    }

    impl ContentSource for MemContent {
        fn get(&self, id: &str) -> Option<Content> {
            self.map.borrow().get(id).map(|e| e.1.clone())
        }

        fn dir_of(&self, id: &str) -> Option<PathBuf> {
            self.map.borrow().get(id).map(|e| e.0.clone())
        }

        fn error(&self, id: &str) -> Option<String> {
            self.broken.borrow().get(id).cloned()
        }

        fn script(&self) -> Option<(String, PathBuf)> {
            self.script.borrow().clone().map(|s| (s, self.script_dir.borrow().clone().unwrap_or_else(|| PathBuf::from("c"))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-content-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_file_is_none() {
        let src = FsContent { dirs: vec![tmp("missing")] };
        assert_eq!(src.get("04.06i_x"), None);
        assert_eq!(src.dir_of("04.06i_x"), None);
    }

    #[test]
    fn partial_json_parses() {
        let d = tmp("partial");
        std::fs::write(d.join("a.json"), r#"{"id":"a","task":"t1\n\nt2","figures":[{"file":"a-1.png"}]}"#).unwrap();
        let c = FsContent { dirs: vec![d.clone()] }.get("a").unwrap();
        assert_eq!(c.task, "t1\n\nt2");
        assert_eq!(c.page, 0);
        assert!(c.expected.is_empty() && c.explain.is_empty());
        assert_eq!(c.figures[0].file, "a-1.png");
    }

    #[test]
    fn args_default_to_none_and_are_read_in_order() {
        let d = tmp("args");
        std::fs::write(d.join("a.json"), r#"{"id":"a"}"#).unwrap();
        std::fs::write(d.join("b.json"), r#"{"id":"b","args":["eins","zwei drei"]}"#).unwrap();
        let src = FsContent { dirs: vec![d] };
        assert!(src.get("a").unwrap().args.is_empty());
        assert_eq!(src.get("b").unwrap().args, ["eins", "zwei drei"]);
    }

    #[test]
    fn before_and_line_are_optional() {
        let d = tmp("before");
        std::fs::write(d.join("a.json"), r#"{"line":12,"before":{"from":"3.3","to":"4.4","line":120}}"#).unwrap();
        let c = FsContent { dirs: vec![d.clone()] }.get("a").unwrap();
        assert_eq!(c.line, Some(12));
        assert_eq!(c.before, Some(Before { from: "3.3".into(), to: "4.4".into(), line: 120 }));
        assert_eq!(FsContent { dirs: vec![d.clone()] }.script(), None, "no script.md");
        std::fs::write(d.join(SCRIPT), "# 1 K").unwrap();
        assert_eq!(FsContent { dirs: vec![d.clone()] }.script(), Some(("# 1 K".into(), d)));
    }

    #[test]
    fn broken_json_is_none() {
        let d = tmp("broken");
        std::fs::write(d.join("a.json"), "{ nope").unwrap();
        let src = FsContent { dirs: vec![d] };
        assert_eq!(src.get("a"), None);
        assert_eq!(src.error("a").as_deref(), Some("a.json"), "a broken file is reported by name");
        assert_eq!(src.error("missing"), None, "no file is not an error");
    }

    #[test]
    fn a_good_file_in_a_later_dir_is_no_error() {
        let (one, two) = (tmp("err-one"), tmp("err-two"));
        std::fs::write(one.join("a.json"), "{ nope").unwrap();
        std::fs::write(two.join("a.json"), r#"{"task":"ok"}"#).unwrap();
        let src = FsContent { dirs: vec![one, two] };
        assert_eq!(src.get("a").unwrap().task, "ok");
        assert_eq!(src.error("a"), None);
    }

    #[test]
    fn a_file_named_by_the_short_key_is_found() {
        let d = tmp("short");
        std::fs::write(d.join("05.07b.json"), r#"{"task":"b) Welche?"}"#).unwrap();
        let src = FsContent { dirs: vec![d.clone()] };
        assert_eq!(src.get("05.07b_implicit_cast_short").map(|c| c.task).as_deref(), Some("b) Welche?"));
        assert_eq!(src.dir_of("05.07b_implicit_cast_short"), Some(d.clone()));
        assert!(src.get("05.07c_sizeof_addition").is_none(), "another key is not taken");
        std::fs::write(d.join("05.07b_implicit_cast_short.json"), r#"{"task":"full"}"#).unwrap();
        assert_eq!(src.get("05.07b_implicit_cast_short").map(|c| c.task).as_deref(), Some("full"), "the full name wins");
    }

    #[test]
    fn first_dir_wins() {
        let (one, two) = (tmp("first"), tmp("second"));
        std::fs::write(one.join("a.json"), r#"{"task":"one"}"#).unwrap();
        std::fs::write(two.join("a.json"), r#"{"task":"two"}"#).unwrap();
        std::fs::write(two.join("b.json"), r#"{"task":"only two"}"#).unwrap();
        let src = FsContent { dirs: vec![one.clone(), two.clone()] };
        assert_eq!(src.get("a").unwrap().task, "one");
        assert_eq!(src.dir_of("a"), Some(one));
        assert_eq!(src.get("b").unwrap().task, "only two");
        assert_eq!(src.dir_of("b"), Some(two));
    }
}
