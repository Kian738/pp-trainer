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
        cmd.args(args).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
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

/// `git pull --ff-only`: never stashes, resets or merges. The German message on refusal.
pub fn pull(git: &dyn Git, root: &Path) -> Result<(), String> {
    match git.run(Some(root), &["pull", "--ff-only"], Some(PULL_TIMEOUT)) {
        Ok(out) if out.ok => Ok(()),
        Ok(out) => Err(pull_refusal(&out.stderr)),
        Err(GitErr::Missing) => Err(GIT_MISSING.into()),
        Err(GitErr::Timeout) => Err("Holen nicht möglich: Zeitüberschreitung".into()),
        Err(GitErr::Io(e)) => Err(format!("Holen nicht möglich: {}", redact(&e))),
    }
}

/// What the course header knows about the repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repo {
    /// New upstream commits (examples) waiting for Strg+G.
    pub news: u32,
    /// The last pull that git refused, in German; cleared by the next good pull.
    pub message: Option<String>,
}

/// Results from the background threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoMsg {
    News(Option<u32>),
    Pulled(Result<(), String>),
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
        assert_eq!(redact("fatal: unable to access 'https://user:s3cret@gitlab.lrz.de/ctpr/2026-27.git/': denied"), "fatal: unable to access 'https://gitlab.lrz.de/ctpr/2026-27.git/': denied");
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

    #[test]
    fn pull_is_ff_only_and_reports_a_refusal() {
        let git = Fake {
            answers: vec![(
                "pull",
                Ok(GitOut { ok: false, stdout: String::new(), stderr: "error: Your local changes to the following files would be overwritten by merge:\n\ta.c\n".into() }),
            )],
            ..Fake::default()
        };
        assert_eq!(pull(&git, Path::new("/x")), Err("Holen nicht möglich: lokale Änderungen in a.c – erst in VS Code sichern/committen".into()));
        assert_eq!(git.calls.borrow()[0], "pull --ff-only");
    }

    #[test]
    fn clone_passes_url_and_dir_and_reports_missing_git() {
        let git = Fake { answers: vec![("clone", Err(GitErr::Missing))], ..Fake::default() };
        assert_eq!(clone(&git, COURSE_URL, Path::new("/d")), Err(GIT_MISSING.into()));
        assert_eq!(git.calls.borrow()[0], format!("clone {COURSE_URL} /d"));
    }
}
