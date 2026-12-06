//! The real git on a local bare repository in a temp folder: clone, a new upstream commit, the
//! count, a fast-forward pull and a refused pull. Nothing touches the network.

use super::*;
use std::process::Command;

fn git_in(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c", "init.defaultBranch=main"])
        .args(args)
        .output()
        .expect("git is installed");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn commit_all(dir: &Path, msg: &str) {
    git_in(dir, &["add", "-A"]);
    git_in(dir, &["commit", "-q", "-m", msg]);
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

struct Setup {
    base: PathBuf,
    remote: PathBuf,
    seed: PathBuf,
}

fn setup(name: &str) -> Setup {
    let base = std::env::temp_dir().join(format!("pp-course-git-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let remote = base.join("remote.git");
    let seed = base.join("seed");
    std::fs::create_dir_all(&remote).unwrap();
    git_in(&remote, &["init", "-q", "--bare"]);
    git_in(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    std::fs::create_dir_all(&seed).unwrap();
    git_in(&seed, &["init", "-q"]);
    git_in(&seed, &["checkout", "-q", "-B", "main"]);
    write(&seed, "04.05a_x/p.c", "int main(void) { return 0; }\n");
    commit_all(&seed, "first");
    git_in(&seed, &["remote", "add", "origin", remote.to_str().unwrap()]);
    git_in(&seed, &["push", "-q", "origin", "main"]);
    Setup { base, remote, seed }
}

/// The lecturer adds an example upstream.
fn upstream_adds(s: &Setup, dir: &str, file: &str, text: &str) {
    write(&s.seed, &format!("{dir}/{file}"), text);
    commit_all(&s.seed, "new example");
    git_in(&s.seed, &["push", "-q", "origin", "main"]);
}

#[test]
fn clone_news_pull_and_a_refused_pull_with_real_git() {
    let s = setup("flow");
    let course = s.base.join("Programmierpraktikum");

    clone(&SystemGit, s.remote.to_str().unwrap(), &course).expect("clone from the local bare repo");
    assert!(course.join("04.05a_x/p.c").is_file());
    assert_eq!(news(&SystemGit, &course), None, "a fresh clone has nothing new");

    upstream_adds(&s, "05.06a_y", "p.c", "int main(void) { return 1; }\n");
    assert_eq!(news(&SystemGit, &course), Some(1), "one new upstream commit after the fetch");

    pull(&SystemGit, &course).expect("fast-forward pull");
    assert!(course.join("05.06a_y/p.c").is_file(), "the new example arrived");
    assert_eq!(news(&SystemGit, &course), None);

    // A local edit to a file the lecturer also changed: git refuses and nothing is lost.
    write(&course, "04.05a_x/p.c", "local edit\n");
    upstream_adds(&s, "04.05a_x", "p.c", "upstream edit\n");
    assert_eq!(news(&SystemGit, &course), Some(1));
    let err = pull(&SystemGit, &course).expect_err("refused");
    assert_eq!(err, "Holen nicht möglich: lokale Änderungen in 04.05a_x/p.c – erst in VS Code sichern/committen");
    assert_eq!(std::fs::read_to_string(course.join("04.05a_x/p.c")).unwrap(), "local edit\n");

    let _ = std::fs::remove_dir_all(&s.base);
}

#[test]
fn a_missing_origin_is_silent() {
    let s = setup("noorigin");
    let course = s.base.join("local");
    git_in(&s.base, &["init", "-q", "local"]);
    assert_eq!(news(&SystemGit, &course), None);
    let _ = std::fs::remove_dir_all(&s.base);
}
