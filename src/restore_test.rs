use super::*;
use crate::course::{GitErr, GitOut, SystemGit};
use std::cell::RefCell;
use std::process::Command;

/// Answers the git questions of `restore` from a map; `checkout` writes the course text.
struct FakeGit {
    head: Vec<(&'static str, &'static str)>,
    /// Paths git reports as changed against HEAD.
    changed: Vec<&'static str>,
    root: PathBuf,
    calls: RefCell<Vec<String>>,
}

impl FakeGit {
    fn new(root: &Path, head: Vec<(&'static str, &'static str)>, changed: Vec<&'static str>) -> Self {
        FakeGit { head, changed, root: root.to_path_buf(), calls: RefCell::default() }
    }
}

fn out(ok: bool, stdout: &str) -> Result<GitOut, GitErr> {
    Ok(GitOut { ok, stdout: stdout.into(), stderr: if ok { String::new() } else { "fatal".into() } })
}

impl Git for FakeGit {
    fn run(&self, _dir: Option<&Path>, args: &[&str], _t: Option<Duration>) -> Result<GitOut, GitErr> {
        let key = args.join(" ");
        self.calls.borrow_mut().push(key.clone());
        if let Some(p) = key.strip_prefix("diff --name-only HEAD -- ") {
            let text = if self.changed.contains(&p) { format!("{p}\n") } else { String::new() };
            return out(true, &text);
        }
        if let Some(p) = key.strip_prefix("cat-file -e HEAD:") {
            return out(self.head.iter().any(|(h, _)| *h == p), "");
        }
        if let Some(p) = key.strip_prefix("checkout HEAD -- ") {
            return match self.head.iter().find(|(h, _)| *h == p) {
                Some((_, text)) => {
                    std::fs::write(self.root.join(p), text).unwrap();
                    out(true, "")
                }
                None => out(false, ""),
            };
        }
        out(false, "")
    }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pp-restore-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("ex")).unwrap();
    d
}

const COURSE: &str = "int main(void)\n{\n\treturn 0;\n}\n";

#[test]
fn paths_are_relative_with_forward_slashes() {
    assert_eq!(repo_path(Path::new("/c"), Path::new("/c/ex/p.c")).as_deref(), Some("ex/p.c"));
    assert_eq!(repo_path(Path::new("/c"), Path::new("/other/p.c")), None);
}

#[test]
fn hidden_without_git_when_git_sees_no_change_or_when_not_in_head() {
    let root = dir("hide");
    let file = root.join("ex/p.c");
    std::fs::write(&file, COURSE).unwrap();
    let no_git = FakeGit::new(&root, vec![], vec![]);
    assert!(!can_restore(&no_git, &root, &file), "not a git repo, untracked or not in HEAD");
    let same = FakeGit::new(&root, vec![("ex/p.c", COURSE)], vec![]);
    assert!(!can_restore(&same, &root, &file), "git sees no difference");
    let changed = FakeGit::new(&root, vec![("ex/p.c", COURSE)], vec!["ex/p.c"]);
    assert!(can_restore(&changed, &root, &file), "git sees a change");
    assert_eq!(changed.calls.borrow()[0], "diff --name-only HEAD -- ex/p.c", "git's own view, not a byte compare");
    let staged_new = FakeGit::new(&root, vec![], vec!["ex/p.c"]);
    assert!(!can_restore(&staged_new, &root, &file), "added but not in HEAD: nothing to go back to");
}

#[test]
fn restore_keeps_the_text_then_undo_gives_it_back() {
    let root = dir("undo");
    let home = root.join("home");
    let file = root.join("ex/p.c");
    let mine = "int main(void) { /* eigener Text */ }\r\n";
    std::fs::write(&file, mine).unwrap();
    let git = FakeGit::new(&root, vec![("ex/p.c", COURSE)], vec!["ex/p.c"]);

    let backup = restore(&git, &root, &file, &home, "ex", 1_700_000_000).unwrap();
    assert_eq!(backup, home.join("backup/ex/p.c.1700000000"));
    assert_eq!(git.calls.borrow().last().unwrap(), "checkout HEAD -- ex/p.c");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), COURSE, "course version written");
    assert_eq!(std::fs::read(&backup).unwrap(), mine.as_bytes(), "his bytes kept, line endings included");

    undo(&backup, &file).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), mine.as_bytes(), "Strg+Z brings it back");
}

#[test]
fn two_restores_in_one_second_keep_both_backups() {
    let root = dir("collide");
    let home = root.join("home");
    let file = root.join("ex/p.c");
    let git = FakeGit::new(&root, vec![("ex/p.c", COURSE)], vec!["ex/p.c"]);
    std::fs::write(&file, "first").unwrap();
    let a = restore(&git, &root, &file, &home, "ex", 5).unwrap();
    std::fs::write(&file, "second").unwrap();
    let b = restore(&git, &root, &file, &home, "ex", 5).unwrap();
    assert_ne!(a, b);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "first");
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "second");
}

#[test]
fn restore_without_a_course_version_changes_nothing_and_leaves_no_backup() {
    let root = dir("none");
    let file = root.join("ex/p.c");
    let home = root.join("h");
    std::fs::write(&file, "mine").unwrap();
    let git = FakeGit::new(&root, vec![], vec![]);
    assert!(restore(&git, &root, &file, &home, "ex", 1).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    assert!(!home.join("backup/ex/p.c.1").exists(), "a failed restore keeps no backup");
}

fn git_in(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "init.defaultBranch=main"])
        .args(args)
        .output()
        .expect("git is installed");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// The real git with `core.autocrlf=true`: the repository holds LF, the disk CRLF. A file nobody
/// touched is not "changed" (a byte compare with `git show` said it was), an edit is, and
/// "von vorn" brings the checkout back.
#[test]
fn autocrlf_does_not_make_an_untouched_file_look_edited() {
    let root = dir("autocrlf");
    git_in(&root, &["init", "-q"]);
    git_in(&root, &["config", "core.autocrlf", "true"]);
    let file = root.join("ex/p.c");
    let course = "int main(void)\r\n{\r\n\treturn 0;\r\n}\r\n";
    std::fs::write(&file, course).unwrap();
    git_in(&root, &["add", "-A"]);
    git_in(&root, &["commit", "-q", "-m", "course"]);

    assert!(!can_restore(&SystemGit, &root, &file), "CRLF on disk, LF in HEAD, same text");

    let mine = "int main(void)\r\n{\r\n\treturn 1;\r\n}\r\n";
    std::fs::write(&file, mine).unwrap();
    assert!(can_restore(&SystemGit, &root, &file), "an edited file is offered");

    let home = root.join("home");
    let backup = restore(&SystemGit, &root, &file, &home, "ex", 7).unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), mine.as_bytes());
    assert!(!can_restore(&SystemGit, &root, &file), "after the checkout git sees no change");
    assert!(std::fs::read_to_string(&file).unwrap().contains("return 0;"));

    undo(&backup, &file).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), mine.as_bytes());
    assert!(can_restore(&SystemGit, &root, &file));
}
