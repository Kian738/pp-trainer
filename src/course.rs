//! The course repository: cloning it when it is missing, fetching to learn about new examples,
//! and `git pull --ff-only` on request. Git sits behind [`Git`] so the decisions are tested
//! with a fake; the integration test runs the real git on a local bare repository only.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The official course repository. Only ever cloned or fetched by the user's own request or at start.
pub const COURSE_URL: &str = "https://gitlab.lrz.de/ctpr/2026-27.git";

/// Where a fetch may take at most this long; offline or slow, it is silently skipped.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(15);

/// A pull may take a while on a slow network; it is still bounded.
pub const PULL_TIMEOUT: Duration = Duration::from_secs(120);

pub const GIT_MISSING: &str = "git nicht gefunden – Git installieren";

/// Where the course is cloned when pp finds none: `%USERPROFILE%\Programmierpraktikum`
/// (`$HOME/Programmierpraktikum` elsewhere).
pub fn default_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_else(|| ".".into());
    default_under(Path::new(&home))
}

pub fn default_under(home: &Path) -> PathBuf {
    home.join("Programmierpraktikum")
}

/// What git printed, when it ran.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitOut {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitErr {
    /// No `git` program on the PATH.
    Missing,
    /// Still running after the timeout; it was stopped.
    Timeout,
    Io(String),
}

/// Runs git. `dir` is the working directory (`None`: the process one).
pub trait Git {
    fn run(&self, dir: Option<&Path>, args: &[&str], timeout: Option<Duration>) -> Result<GitOut, GitErr>;
}

/// The real git. Its own terminal prompts are off (they would draw over the trainer); the
/// Git Credential Manager still opens its own window, which is git's business.
pub struct SystemGit;

impl Git for SystemGit {
    fn run(&self, dir: Option<&Path>, args: &[&str], timeout: Option<Duration>) -> Result<GitOut, GitErr> {
        let mut cmd = Command::new("git");
        // `pull --autostash` makes a stash commit, which needs an identity. A friend's machine may have
        // none; the stash is dropped again on apply, so the name only has to exist.
        cmd.args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "pp")
            .env("GIT_AUTHOR_EMAIL", "pp@localhost")
            .env("GIT_COMMITTER_NAME", "pp")
            .env("GIT_COMMITTER_EMAIL", "pp@localhost")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => GitErr::Missing,
            _ => GitErr::Io(e.to_string()),
        })?;
        // Drained on their own threads: a long clone writes more than a pipe holds.
        let out = child.stdout.take().map(read_thread);
        let err = child.stderr.take().map(read_thread);
        let status = match timeout {
            Some(t) => match wait_timeout::ChildExt::wait_timeout(&mut child, t).map_err(|e| GitErr::Io(e.to_string()))? {
                Some(s) => s,
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(GitErr::Timeout);
                }
            },
            None => child.wait().map_err(|e| GitErr::Io(e.to_string()))?,
        };
        Ok(GitOut { ok: status.success(), stdout: join(out), stderr: join(err) })
    }
}

fn read_thread<R: Read + Send + 'static>(mut r: R) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = r.read_to_string(&mut s);
        s
    })
}

fn join(h: Option<std::thread::JoinHandle<String>>) -> String {
    h.and_then(|h| h.join().ok()).unwrap_or_default()
}

/// Removes `user:password@` from every URL in `text`, so no credential reaches the screen.
pub fn redact(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c == '/' || c.is_whitespace()).unwrap_or(tail.len());
        let authority = &tail[..end];
        out.push_str(match authority.rfind('@') {
            Some(i) => &authority[i + 1..],
            None => authority,
        });
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// The last non-empty line of git's stderr, without credentials. `fatal: …` is the usual one.
pub fn last_line(stderr: &str) -> String {
    let line = stderr.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("unbekannter Fehler");
    redact(line)
}

/// The commit count from `git rev-list --count`.
pub fn parse_count(stdout: &str) -> Option<u32> {
    stdout.trim().parse().ok()
}

/// The first file git refuses to overwrite: its list follows the "would be overwritten by merge"
/// line, one name per line with a tab (tracked and untracked files both).
pub fn refused_file(stderr: &str) -> Option<String> {
    let mut lines = stderr.lines();
    lines.find(|l| l.contains("would be overwritten by merge"))?;
    lines.find(|l| l.starts_with('\t')).map(|l| l.trim().to_string())
}

/// The German sentence for a pull git refused: names the file when git named one.
pub fn pull_refusal(stderr: &str) -> String {
    match refused_file(stderr) {
        Some(f) => format!("Holen nicht möglich: lokale Änderungen in {f} – erst in VS Code sichern/committen"),
        None => format!("Holen nicht möglich: {}", last_line(stderr)),
    }
}

/// What the screen says when a clone did not work.
pub fn clone_error(err: &GitErr, stderr: &str) -> String {
    match err {
        GitErr::Missing => GIT_MISSING.into(),
        GitErr::Timeout => "Klonen abgebrochen (Zeitüberschreitung)".into(),
        GitErr::Io(e) if !e.trim().is_empty() => redact(e.trim()),
        GitErr::Io(_) => last_line(stderr),
    }
}

/// `git clone <url> <dir>`. Credentials are git's own business: none are read or passed here.
pub fn clone(git: &dyn Git, url: &str, dir: &Path) -> Result<(), String> {
    let target = dir.to_string_lossy().into_owned();
    match git.run(None, &["clone", url, &target], None) {
        Ok(out) if out.ok => Ok(()),
        Ok(out) => Err(last_line(&out.stderr)),
        Err(e) => Err(clone_error(&e, "")),
    }
}

/// How many commits the upstream has that HEAD lacks. `None` when there is no origin, the
/// fetch failed (offline, slow) or git did not answer; the caller then says nothing.
pub fn news(git: &dyn Git, root: &Path) -> Option<u32> {
    let origin = git.run(Some(root), &["remote", "get-url", "origin"], None).ok()?;
    if !origin.ok {
        return None;
    }
    let fetched = git.run(Some(root), &["fetch", "--quiet", "origin"], Some(FETCH_TIMEOUT)).ok()?;
    if !fetched.ok {
        return None;
    }
    let count = git.run(Some(root), &["rev-list", "--count", "HEAD..@{u}"], None).ok()?;
    if !count.ok {
        return None;
    }
    parse_count(&count.stdout).filter(|&n| n > 0)
}

/// What a pull did, for the header message.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PullReport {
    /// Upstream commits taken in.
    pub commits: u32,
    /// (file, copy) for each local version that was overlapped by upstream and moved to `copy`.
    pub kept: Vec<(String, String)>,
}

impl PullReport {
    pub fn message(&self) -> String {
        if self.kept.is_empty() {
            return format!("Neue Beispiele geholt ({})", self.commits);
        }
        format!("Neue Beispiele geholt · {}", self.kept_note())
    }

    /// Where his own versions went, e.g. `deine Fassung von a/p.c liegt in a/p.c.meins`.
    pub fn kept_note(&self) -> String {
        let files: Vec<&str> = self.kept.iter().map(|(f, _)| f.as_str()).collect();
        let copies: Vec<&str> = self.kept.iter().map(|(_, m)| m.as_str()).collect();
        format!("deine Fassung von {} liegt in {}", files.join(", "), copies.join(", "))
    }
}

/// Fetch, then `git merge --ff-only --autostash @{u}` (a fast-forward only, never a merge commit),
/// after moving his versions of files upstream changes or adds to `<file>.meins`. Never resets
/// or pushes. His own commits are rebased onto the course when they touch other files, else refused.
pub fn pull(git: &dyn Git, root: &Path) -> Result<(), String> {
    pull_report(git, root).map(|_| ())
}

/// The same pull, reporting what it did. See [`pull`].
pub fn pull_report(git: &dyn Git, root: &Path) -> Result<PullReport, String> {
    // The checks below read `@{u}`, so they need a fresh fetch.
    git_ok(git, root, &["fetch", "--quiet", "origin"], Some(FETCH_TIMEOUT))?;
    let own = parse_count(&git_ok(git, root, &["rev-list", "--count", "@{u}..HEAD"], None)?);
    let own_commits = own != Some(0);
    if own_commits {
        // His own commits (an older pp told him to commit). They are replayed on top of the new
        // examples, but only when upstream did not touch the same files: then nothing can conflict.
        let mine = split_z(&git_ok(git, root, &["diff", "--name-only", "--no-renames", "-z", "@{u}...HEAD"], None)?);
        let theirs = split_z(&git_ok(git, root, &["diff", "--name-only", "--no-renames", "-z", "HEAD...@{u}"], None)?);
        if let Some(file) = overlap(&mine, &theirs).first() {
            return Err(format!("Holen nicht möglich: {file} ist bei dir committet und im Kurs geändert"));
        }
    }
    let commits = parse_count(&git_ok(git, root, &["rev-list", "--count", "HEAD..@{u}"], None)?).unwrap_or(0);
    let status = git_ok(git, root, &["status", "--porcelain=v1", "-z", "--untracked-files=no"], None)?;
    // `--no-renames`: a file upstream renamed is listed under its old name too, so an edit to it counts.
    let incoming = split_z(&git_ok(git, root, &["diff", "--name-only", "--no-renames", "-z", "HEAD...@{u}"], None)?);
    let changed = changed_files(&status);
    let mut kept = Vec::new();
    for file in overlap(&changed, &incoming) {
        if root.join(&file).is_file() {
            let copy = meins_name(&file, |c| root.join(c).exists());
            std::fs::copy(root.join(&file), root.join(&copy)).map_err(|e| format!("Holen nicht möglich: {e}"))?;
            kept.push((file.clone(), copy));
        }
        git_ok(git, root, &["checkout", "HEAD", "--", file.as_str()], None)?;
    }
    // A file of his own (untracked or ignored) where upstream adds one would make git refuse: move it aside.
    let others = split_z(&git_ok(git, root, &["ls-files", "-z", "--others"], None)?);
    for file in overlap(&others, &incoming) {
        let copy = meins_name(&file, |c| root.join(c).exists());
        std::fs::rename(root.join(&file), root.join(&copy)).map_err(|e| format!("Holen nicht möglich: {e}"))?;
        kept.push((file, copy));
    }
    // Merge exactly what was checked above (no second fetch that could bring unchecked commits).
    let step: &[&str] = if own_commits { &["rebase", "--autostash", "@{u}"] } else { &["merge", "--ff-only", "--autostash", "@{u}"] };
    if let Err(e) = git_ok(git, root, step, Some(PULL_TIMEOUT)) {
        if own_commits {
            let _ = git.run(Some(root), &["rebase", "--abort"], None);
        }
        let report = PullReport { commits: 0, kept: kept.clone() };
        return Err(if kept.is_empty() { e } else { format!("{e} · {}", report.kept_note()) });
    }
    Ok(PullReport { commits, kept })
}

/// Runs one git command; any failure becomes the German "Holen nicht möglich" sentence.
fn git_ok(git: &dyn Git, root: &Path, args: &[&str], timeout: Option<Duration>) -> Result<String, String> {
    match git.run(Some(root), args, timeout) {
        Ok(out) if out.ok => Ok(out.stdout),
        Ok(out) => Err(pull_refusal(&out.stderr)),
        Err(GitErr::Missing) => Err(GIT_MISSING.into()),
        Err(GitErr::Timeout) => Err("Holen nicht möglich: Zeitüberschreitung".into()),
        Err(GitErr::Io(e)) => Err(format!("Holen nicht möglich: {}", redact(&e))),
    }
}

/// Paths from a `-z` listing: NUL-terminated and never quoted.
pub fn split_z(out: &str) -> Vec<String> {
    out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect()
}

/// Tracked files with local changes, from `git status --porcelain=v1 -z`. A rename or copy is
/// followed by its old name as a second entry, which is skipped.
pub fn changed_files(status: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut entries = status.split('\0').filter(|e| !e.is_empty());
    while let Some(entry) = entries.next() {
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else { continue };
        if code.contains('R') || code.contains('C') {
            entries.next();
        }
        out.push(path.to_string());
    }
    out
}

/// Files both changed locally and changed upstream: the only ones a pull would have to refuse.
pub fn overlap(changed: &[String], incoming: &[String]) -> Vec<String> {
    changed.iter().filter(|f| incoming.contains(f)).cloned().collect()
}

/// Where a local copy goes: `<file>.meins`, then `<file>.meins.2` and so on, so an older copy is
/// never overwritten. `taken` tells whether a relative name already exists.
pub fn meins_name(file: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{file}.meins");
    if !taken(&first) {
        return first;
    }
    (2..).map(|n| format!("{file}.meins.{n}")).find(|c| !taken(c)).expect("an unused number exists")
}

/// What the course header knows about the repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repo {
    /// New upstream commits (examples) waiting to be pulled (menu `h` or a click on the notice).
    pub news: u32,
    /// The upstream was asked and answered (`news` is a fact, not "unknown").
    pub checked: bool,
    /// The last pull that git refused, in German; cleared by the next good pull.
    pub message: Option<String>,
    /// What the last good pull did, shown for the visit it happened in.
    pub done: Option<String>,
}

/// Results from the background threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoMsg {
    News(Option<u32>),
    Pulled(Result<PullReport, String>),
    /// `pp-import` finished: its last line, as a success or a failure.
    Imported(Result<String, String>),
}

#[cfg(test)]
#[path = "course_git_test.rs"]
mod git_test;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_programmierpraktikum_folder_under_home() {
        assert_eq!(default_under(Path::new("C:/Users/x")), Path::new("C:/Users/x").join("Programmierpraktikum"));
    }

    #[test]
    fn credentials_never_show() {
        assert_eq!(redact("fatal: unable to access 'https://anna:s3cret@gitlab.lrz.de/ctpr/2026-27.git/': denied"), "fatal: unable to access 'https://gitlab.lrz.de/ctpr/2026-27.git/': denied");
        assert_eq!(redact("https://gitlab.lrz.de/x"), "https://gitlab.lrz.de/x", "no @ means nothing to remove");
        assert_eq!(redact("nothing here"), "nothing here");
    }

    #[test]
    fn the_last_line_is_the_error() {
        let err = "Cloning into 'x'...\nremote: Repository not found.\nfatal: repository 'https://a:b@h/x' not found\n";
        assert_eq!(last_line(err), "fatal: repository 'https://h/x' not found");
        assert_eq!(last_line(""), "unbekannter Fehler");
    }

    #[test]
    fn counts_parse() {
        assert_eq!(parse_count("3\n"), Some(3));
        assert_eq!(parse_count("nope"), None);
    }

    #[test]
    fn a_refused_pull_names_the_local_file() {
        let err = "error: Your local changes to the following files would be overwritten by merge:\n\tnotes.c\nPlease commit your changes or stash them before you merge.\nAborting\n";
        assert_eq!(refused_file(err).as_deref(), Some("notes.c"));
        assert_eq!(pull_refusal(err), "Holen nicht möglich: lokale Änderungen in notes.c – erst in VS Code sichern/committen");
        let untracked = "error: The following untracked working tree files would be overwritten by merge:\n\tnew.c\nAborting";
        assert_eq!(refused_file(untracked).as_deref(), Some("new.c"));
    }

    #[test]
    fn other_pull_failures_show_git_s_last_line() {
        assert_eq!(pull_refusal("fatal: Not possible to fast-forward, aborting.\n"), "Holen nicht möglich: fatal: Not possible to fast-forward, aborting.");
    }

    #[test]
    fn a_missing_git_is_said_in_german() {
        assert_eq!(clone_error(&GitErr::Missing, ""), "git nicht gefunden – Git installieren");
        assert_eq!(clone_error(&GitErr::Io("boom".into()), "fatal: x"), "boom");
        assert_eq!(clone_error(&GitErr::Io(String::new()), "fatal: x"), "fatal: x");
    }

    /// A scripted git: answers by the first argument pair, records every call.
    #[derive(Default)]
    struct Fake {
        answers: Vec<(&'static str, Result<GitOut, GitErr>)>,
        calls: std::cell::RefCell<Vec<String>>,
    }

    impl Git for Fake {
        fn run(&self, _dir: Option<&Path>, args: &[&str], _t: Option<Duration>) -> Result<GitOut, GitErr> {
            let key = args.join(" ");
            self.calls.borrow_mut().push(key.clone());
            let (_, r) = self.answers.iter().find(|(k, _)| key.starts_with(k)).expect("unscripted git call");
            r.clone()
        }
    }

    fn ok(stdout: &str) -> Result<GitOut, GitErr> {
        Ok(GitOut { ok: true, stdout: stdout.into(), stderr: String::new() })
    }

    #[test]
    fn news_counts_only_after_a_successful_fetch() {
        let root = Path::new("/course");
        let git = Fake {
            answers: vec![("remote", ok("https://x\n")), ("fetch", ok("")), ("rev-list", ok("2\n"))],
            ..Fake::default()
        };
        assert_eq!(news(&git, root), Some(2));
        assert_eq!(git.calls.borrow().last().map(String::as_str), Some("rev-list --count HEAD..@{u}"));

        let offline = Fake {
            answers: vec![("remote", ok("x")), ("fetch", Err(GitErr::Timeout))],
            ..Fake::default()
        };
        assert_eq!(news(&offline, root), None, "offline is silent");
        let none = Fake { answers: vec![("remote", ok("0\n")), ("fetch", ok("")), ("rev-list", ok("0\n"))], ..Fake::default() };
        assert_eq!(news(&none, root), None, "nothing new is no message");
    }

    #[test]
    fn no_origin_means_no_fetch() {
        let git = Fake {
            answers: vec![(
                "remote",
                Ok(GitOut { ok: false, stdout: String::new(), stderr: "error: No such remote".into() }),
            )],
            ..Fake::default()
        };
        assert_eq!(news(&git, Path::new("/x")), None);
        assert_eq!(git.calls.borrow().len(), 1, "fetch never runs");
    }

    fn refused(stderr: &str) -> Result<GitOut, GitErr> {
        Ok(GitOut { ok: false, stdout: String::new(), stderr: stderr.into() })
    }

    #[test]
    fn a_pull_refused_by_git_reports_the_file() {
        let git = Fake {
            answers: vec![
                ("fetch", ok("")),
                ("rev-list --count @{u}..HEAD", ok("0\n")),
                ("rev-list --count HEAD..@{u}", ok("1\n")),
                ("status", ok("")),
                ("diff", ok("")),
                ("ls-files", ok("")),
                ("merge", refused("error: Your local changes to the following files would be overwritten by merge:\n\ta.c\n")),
            ],
            ..Fake::default()
        };
        assert_eq!(pull(&git, Path::new("/x")), Err("Holen nicht möglich: lokale Änderungen in a.c – erst in VS Code sichern/committen".into()));
        assert_eq!(git.calls.borrow().last().map(String::as_str), Some("merge --ff-only --autostash @{u}"));
    }

    #[test]
    fn own_commits_refuse_before_anything_changes() {
        let git = Fake {
            answers: vec![
                ("fetch", ok("")),
                ("rev-list --count @{u}..HEAD", ok("2\n")),
                ("diff --name-only --no-renames -z @{u}...HEAD", ok("a/p.c\0")),
                ("diff --name-only --no-renames -z HEAD...@{u}", ok("a/p.c\0b/p.c\0")),
            ],
            ..Fake::default()
        };
        assert_eq!(
            pull_report(&git, Path::new("/x")),
            Err("Holen nicht möglich: a/p.c ist bei dir committet und im Kurs geändert".into())
        );
        assert_eq!(git.calls.borrow().len(), 4, "only reads: no status, no checkout, no rebase");
    }

    #[test]
    fn changed_files_skip_the_old_name_of_a_rename() {
        assert_eq!(changed_files(" M a.c\0M  b.c\0R  new.c\0old.c\0"), vec!["a.c", "b.c", "new.c"]);
    }

    #[test]
    fn a_listing_is_split_without_quotes() {
        assert_eq!(split_z("04.05a_x/p.c\0 weird name.c\0"), vec!["04.05a_x/p.c", " weird name.c"]);
        assert!(split_z("").is_empty());
    }

    #[test]
    fn only_files_changed_on_both_sides_overlap() {
        let changed = vec!["a.c".to_string(), "b.c".to_string()];
        let incoming = vec!["b.c".to_string(), "c.c".to_string()];
        assert_eq!(overlap(&changed, &incoming), vec!["b.c"]);
    }

    #[test]
    fn a_copy_never_overwrites_an_older_copy() {
        assert_eq!(meins_name("p.c", |_| false), "p.c.meins");
        assert_eq!(meins_name("p.c", |c| c == "p.c.meins"), "p.c.meins.2");
        assert_eq!(meins_name("p.c", |c| c == "p.c.meins" || c == "p.c.meins.2"), "p.c.meins.3");
    }

    #[test]
    fn the_message_names_the_copy_or_counts_the_examples() {
        let plain = PullReport { commits: 3, kept: vec![] };
        assert_eq!(plain.message(), "Neue Beispiele geholt (3)");
        let kept = PullReport { commits: 1, kept: vec![("04.05a_x/p.c".into(), "04.05a_x/p.c.meins".into())] };
        assert_eq!(kept.message(), "Neue Beispiele geholt · deine Fassung von 04.05a_x/p.c liegt in 04.05a_x/p.c.meins");
    }

    #[test]
    fn clone_passes_url_and_dir_and_reports_missing_git() {
        let git = Fake { answers: vec![("clone", Err(GitErr::Missing))], ..Fake::default() };
        assert_eq!(clone(&git, COURSE_URL, Path::new("/d")), Err(GIT_MISSING.into()));
        assert_eq!(git.calls.borrow()[0], format!("clone {COURSE_URL} /d"));
    }
}
