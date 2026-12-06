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

    let _ = std::fs::remove_dir_all(&s.base);
}

#[test]
fn a_local_edit_upstream_did_not_touch_is_kept_and_the_pull_goes_through() {
    let s = setup("kept");
    let course = s.base.join("Programmierpraktikum");
    clone(&SystemGit, s.remote.to_str().unwrap(), &course).unwrap();

    write(&course, "04.05a_x/p.c", "my edit\n");
    upstream_adds(&s, "05.06a_y", "p.c", "new example\n");

    let report = pull_report(&SystemGit, &course).expect("pull with a local edit elsewhere");
    assert_eq!(report.commits, 1);
    assert!(report.kept.is_empty());
    assert_eq!(read_lf(&course.join("04.05a_x/p.c")), "my edit\n", "edit untouched");
    assert!(course.join("05.06a_y/p.c").is_file(), "the new example arrived");
    assert!(!course.join("04.05a_x/p.c.meins").exists());
    assert_eq!(report.message(), "Neue Beispiele geholt (1)");

    let _ = std::fs::remove_dir_all(&s.base);
}

#[test]
fn an_overlapping_local_edit_is_moved_to_meins_and_the_pull_goes_through() {
    let s = setup("overlap");
    let course = s.base.join("Programmierpraktikum");
    clone(&SystemGit, s.remote.to_str().unwrap(), &course).unwrap();

    write(&course, "04.05a_x/p.c", "local edit\n");
    upstream_adds(&s, "04.05a_x", "p.c", "upstream edit\n");

    let report = pull_report(&SystemGit, &course).expect("overlap is handled, not refused");
    assert_eq!(read_lf(&course.join("04.05a_x/p.c.meins")), "local edit\n", "his version is kept as .meins");
    assert_eq!(read_lf(&course.join("04.05a_x/p.c")), "upstream edit\n", "the course version is in place");
    assert_eq!(report.kept, vec![("04.05a_x/p.c".to_string(), "04.05a_x/p.c.meins".to_string())]);
    assert_eq!(report.message(), "Neue Beispiele geholt · deine Fassung von 04.05a_x/p.c liegt in 04.05a_x/p.c.meins");

    let _ = std::fs::remove_dir_all(&s.base);
}

#[test]
fn a_local_commit_on_other_files_is_replayed_on_the_new_examples() {
    let s = setup("owncommit");
    let course = s.base.join("Programmierpraktikum");
    clone(&SystemGit, s.remote.to_str().unwrap(), &course).unwrap();

    write(&course, "04.05a_x/p.c", "my commit
");
    commit_all(&course, "my own");
    upstream_adds(&s, "05.06a_y", "p.c", "new example
");

    pull_report(&SystemGit, &course).expect("no shared file: rebased");
    assert_eq!(read_lf(&course.join("04.05a_x/p.c")), "my commit
", "his commit survives");
    assert_eq!(read_lf(&course.join("05.06a_y/p.c")), "new example
", "the new example arrived");
    assert_eq!(git_stdout(&course, &["rev-list", "--count", "@{u}..HEAD"]).trim(), "1", "his commit sits on top");

    let _ = std::fs::remove_dir_all(&s.base);
}

#[test]
fn a_local_commit_on_a_file_upstream_changed_refuses_and_changes_nothing() {
    let s = setup("owncommit2");
    let course = s.base.join("Programmierpraktikum");
    clone(&SystemGit, s.remote.to_str().unwrap(), &course).unwrap();

    write(&course, "04.05a_x/p.c", "my commit
");
    commit_all(&course, "my own");
    let head_before = git_stdout(&course, &["rev-parse", "HEAD"]);
    upstream_adds(&s, "04.05a_x", "p.c", "upstream edit
");

    let err = pull_report(&SystemGit, &course).expect_err("same file on both sides refuses");
    assert_eq!(err, "Holen nicht möglich: 04.05a_x/p.c ist bei dir committet und im Kurs geändert");
    assert_eq!(git_stdout(&course, &["rev-parse", "HEAD"]), head_before, "HEAD untouched");
    assert_eq!(read_lf(&course.join("04.05a_x/p.c")), "my commit
");

    let _ = std::fs::remove_dir_all(&s.base);
}

#[test]
fn an_untracked_file_where_upstream_adds_one_is_moved_to_meins() {
    let s = setup("untracked");
    let course = s.base.join("Programmierpraktikum");
    clone(&SystemGit, s.remote.to_str().unwrap(), &course).unwrap();

    write(&course, "05.06a_y/p.c", "my own file
");
    upstream_adds(&s, "05.06a_y", "p.c", "new example
");

    let report = pull_report(&SystemGit, &course).expect("moved aside, pulled");
    assert_eq!(read_lf(&course.join("05.06a_y/p.c")), "new example
");
    assert_eq!(read_lf(&course.join("05.06a_y/p.c.meins")), "my own file
");
    assert_eq!(report.kept.len(), 1);

    let _ = std::fs::remove_dir_all(&s.base);
}

/// Reads a text file with LF endings: git may check files out with CRLF on Windows.
fn read_lf(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")
}

fn git_stdout(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(dir).args(args).output().expect("git is installed");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_missing_origin_is_silent() {
    let s = setup("noorigin");
    let course = s.base.join("local");
    git_in(&s.base, &["init", "-q", "local"]);
    assert_eq!(news(&SystemGit, &course), None);
    let _ = std::fs::remove_dir_all(&s.base);
}

/// With his own commit on a file and an uncommitted edit on top of it, the file did not change
/// upstream: no `.meins` copy. (A two-dot diff against `@{u}` listed his commit's file as incoming.)
#[test]
fn an_edit_on_top_of_his_own_commit_is_not_an_overlap_with_upstream() {
    let s = setup("owncommit-edit");
    let course = s.base.join("Programmierpraktikum");
    clone(&SystemGit, s.remote.to_str().unwrap(), &course).unwrap();

    write(&course, "04.05a_x/p.c", "my commit\n");
    commit_all(&course, "my own");
    write(&course, "04.05a_x/p.c", "my commit and more\n");
    upstream_adds(&s, "05.06a_y", "p.c", "new example\n");

    let report = pull_report(&SystemGit, &course).expect("pull goes through");
    assert!(report.kept.is_empty(), "nothing upstream touched p.c: {:?}", report.kept);
    assert_eq!(read_lf(&course.join("04.05a_x/p.c")), "my commit and more\n");
    assert!(!course.join("04.05a_x/p.c.meins").exists());
    assert_eq!(read_lf(&course.join("05.06a_y/p.c")), "new example\n");

    let _ = std::fs::remove_dir_all(&s.base);
}
