//! The setup screen at first start: two rows, each with its status.
//!
//! - Kursordner: Enter clones the course into the default folder, or he drops his own folder.
//! - Skript: he drops the folder with the script PDFs; `pp-import` turns them into the script,
//!   or he pastes the link to a `content.zip` (see `remote`), which is downloaded and unpacked.
//!
//! A folder dropped onto Windows Terminal arrives as typed characters in one burst (crossterm on
//! Windows reports no paste events), so a burst that names a folder is taken on its own; a path
//! typed by hand waits for Enter. The state machine is pure; `setup_screen` drives it.

use crate::app::Key;
use crate::catalog::FsSource;
use crate::course;
use crate::keys;
use crate::remote;
use crate::ui;
use ratatui::crossterm::event::{self, Event};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Characters closer together than this belong to one drop.
const BURST_GAP: Duration = Duration::from_millis(40);
/// Quiet time after a burst before it is taken.
const SETTLE: Duration = Duration::from_millis(150);
/// A drop is a whole path; a burst shorter than this is him typing ("/" alone is the root on a
/// Mac, which was taken as a dropped folder: user report, he had to type a blank first).
const BURST_MIN: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Course {
    Missing,
    Cloning,
    Ready(PathBuf),
    /// The message in German; Enter tries again.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Script {
    /// The importer is not next to pp: the row says the script comes from Moodle.
    NoImporter,
    Missing,
    Present,
    Importing,
    /// The content zip behind a pasted link is downloading.
    Fetching,
    /// The importer's last line.
    Done(String),
    Failed(String),
}

/// What a folder is to the setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Course,
    /// Folder with this many script PDFs (directly or one level down).
    Pdfs(usize),
    /// A folder with neither.
    Other,
    /// Not a folder (yet).
    NoDir,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// Where Enter clones the course.
    pub dir: PathBuf,
    pub course: Course,
    pub script: Script,
    /// A path being typed or dropped.
    pub typed: String,
    /// Says why the last dropped folder was not taken.
    pub note: Option<String>,
    /// The pasted content link: being downloaded, or downloaded (then pp keeps it).
    pub link: Option<String>,
    burst: bool,
    last: Option<Instant>,
}

/// What the loop does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Stay,
    Quit,
    Clone,
    Import(PathBuf),
    /// Download the content zip behind this link.
    Fetch(String),
    Open(PathBuf),
}

/// The folder in a dropped or typed path: trimmed, quotes Windows Terminal puts around a path
/// with spaces removed.
pub fn path_of(text: &str) -> PathBuf {
    path_in(text, crate::cli::user_home().as_deref())
}

/// `path_of` with the home folder given. A leading `~` is the home folder; a Mac terminal pastes
/// a dropped path with backslashes before spaces and quotes (`My\ Kurs`), which are removed when
/// the path only exists without them.
pub fn path_in(text: &str, home: Option<&Path>) -> PathBuf {
    let t = text.trim();
    let t = t.strip_prefix("& ").unwrap_or(t).trim();
    let t = t.trim_matches(|c| c == '"' || c == '\'');
    let p = crate::cli::expand_tilde(t, home);
    if p.exists() {
        return p;
    }
    let plain = unescape(t);
    if plain != t {
        let q = crate::cli::expand_tilde(&plain, home);
        if q.exists() {
            return q;
        }
    }
    p
}

/// Removes the backslash in front of a space, quote or bracket (shell escapes).
fn unescape(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match it.peek() {
            Some(n) if c == '\\' && " '\"()[]{}&;!#$,".contains(*n) => {}
            _ => out.push(c),
        }
    }
    out
}

/// Ctrl+Backspace on a typed path: the last segment (back to the previous `/` or `\`), or the
/// last word when there is no separator. A trailing separator goes with the segment before it.
fn delete_segment(typed: &mut String) {
    let is_sep = |c: char| c == '/' || c == '\\';
    let end = typed.trim_end().len();
    typed.truncate(end);
    while typed.ends_with(is_sep) {
        typed.pop();
    }
    let cut = match typed.rfind(is_sep) {
        Some(i) => i + 1,
        None => typed.rfind(char::is_whitespace).map_or(0, |i| i + 1),
    };
    typed.truncate(cut);
}

pub fn classify(p: &Path) -> Kind {
    if p.as_os_str().is_empty() || !p.is_dir() {
        return Kind::NoDir;
    }
    if FsSource::looks_like_course(p) {
        return Kind::Course;
    }
    match pdfs(p, 1) {
        0 => Kind::Other,
        n => Kind::Pdfs(n),
    }
}

fn pdfs(dir: &Path, depth: u8) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 { pdfs(&p, depth - 1) } else { 0 }
            } else {
                usize::from(p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
            }
        })
        .sum()
}

impl Start {
    /// `course`: the folder pp found, if any. `script`: what the content folder has.
    pub fn new(dir: PathBuf, course: Option<PathBuf>, script: Script) -> Self {
        let course = course.map_or(Course::Missing, Course::Ready);
        Start { dir, course, script, typed: String::new(), note: None, link: None, burst: false, last: None }
    }

    fn busy(&self) -> bool {
        self.course == Course::Cloning || matches!(self.script, Script::Importing | Script::Fetching)
    }

    /// Both rows are as done as they get without him: the trainer can open by itself.
    fn complete(&self) -> Option<PathBuf> {
        let Course::Ready(dir) = &self.course else { return None };
        matches!(self.script, Script::Present | Script::Done(_) | Script::NoImporter).then(|| dir.clone())
    }

    pub fn on_key(&mut self, key: Key, now: Instant) -> Step {
        match key {
            Key::Char(c) => {
                self.burst = match self.last {
                    _ if self.typed.is_empty() => true,
                    Some(t) => self.burst && now.duration_since(t) <= BURST_GAP,
                    None => false,
                };
                self.typed.push(c);
                self.last = Some(now);
                self.note = None;
                Step::Stay
            }
            Key::Backspace => {
                self.typed.pop();
                self.burst = false;
                Step::Stay
            }
            Key::DeleteWord => {
                delete_segment(&mut self.typed);
                self.burst = false;
                self.note = None;
                Step::Stay
            }
            Key::Menu => {
                self.typed.clear();
                self.note = None;
                Step::Stay
            }
            // A clone or an import is not cut off halfway: Ctrl+C waits for it.
            Key::Quit if self.busy() => Step::Stay,
            Key::Quit => Step::Quit,
            Key::Enter if !self.typed.is_empty() => {
                let text = std::mem::take(&mut self.typed);
                self.dropped(&text)
            }
            Key::Enter => match &self.course {
                Course::Missing | Course::Failed(_) => {
                    self.course = Course::Cloning;
                    Step::Clone
                }
                Course::Ready(dir) if !matches!(self.script, Script::Importing | Script::Fetching) => Step::Open(dir.clone()),
                _ => Step::Stay,
            },
            _ => Step::Stay,
        }
    }

    /// Time passed: a drop that has gone quiet is taken.
    pub fn tick(&mut self, now: Instant) -> Step {
        let quiet = self.last.is_some_and(|t| now.duration_since(t) >= SETTLE);
        let whole = remote::is_link(&self.typed) || classify(&path_of(&self.typed)) != Kind::NoDir;
        if !(self.burst && quiet && self.typed.chars().count() >= BURST_MIN) || !whole {
            return Step::Stay;
        }
        let text = std::mem::take(&mut self.typed);
        self.dropped(&text)
    }

    /// A folder or a link arrived (dropped, pasted or typed and confirmed).
    pub fn dropped(&mut self, text: &str) -> Step {
        self.burst = false;
        // What he typed before is replaced, or the next Enter would take the stale text.
        self.typed.clear();
        if remote::is_link(text) {
            if matches!(self.script, Script::Importing | Script::Fetching) {
                return Step::Stay;
            }
            let url = remote::clean(text);
            self.script = Script::Fetching;
            self.link = Some(url.clone());
            return Step::Fetch(url);
        }
        let p = path_of(text);
        match classify(&p) {
            Kind::Course if self.course == Course::Cloning => {
                self.note = Some("Erst das Klonen abwarten".into());
                Step::Stay
            }
            Kind::Course => {
                self.course = Course::Ready(p);
                self.complete().map_or(Step::Stay, Step::Open)
            }
            Kind::Pdfs(_) if self.script == Script::NoImporter => {
                self.note = Some("Skript-PDFs erkannt, aber der PDF-Import fehlt (eigener Download, neben pp legen)".into());
                Step::Stay
            }
            Kind::Pdfs(_) if self.script == Script::Importing => Step::Stay,
            Kind::Pdfs(_) => {
                self.script = Script::Importing;
                Step::Import(p)
            }
            Kind::Other => {
                self.note = Some(format!("Weder Beispiele noch Skript-PDFs in {}", p.display()));
                Step::Stay
            }
            Kind::NoDir => {
                self.note = Some(format!("Kein Ordner: {}", p.display()));
                Step::Stay
            }
        }
    }

    /// The clone finished. `Some(dir)` when the trainer can open.
    pub fn cloned(&mut self, result: Result<(), String>) -> Option<PathBuf> {
        self.course = match result {
            Ok(()) if FsSource::looks_like_course(&self.dir) => Course::Ready(self.dir.clone()),
            Ok(()) => Course::Failed("Geklont, aber keine Beispiele gefunden".into()),
            Err(msg) => Course::Failed(msg),
        };
        self.complete()
    }

    /// The download finished: `Some(tasks)` new task texts, `None` unchanged since last time.
    pub fn fetched(&mut self, result: Result<Option<usize>, String>) -> Option<PathBuf> {
        let host = self.link.as_deref().map_or("Link", remote::host).to_string();
        self.script = match result {
            Ok(Some(tasks)) => Script::Done(format!("{tasks} Aufgabentexte von {host} geladen")),
            Ok(None) => Script::Done(format!("aktuell ({host})")),
            Err(msg) => {
                self.link = None;
                Script::Failed(msg)
            }
        };
        self.complete()
    }

    /// The import finished. `Some(dir)` when the trainer can open.
    pub fn imported(&mut self, result: Result<String, String>) -> Option<PathBuf> {
        self.script = match result {
            Ok(line) => Script::Done(line),
            Err(msg) => Script::Failed(msg),
        };
        self.complete()
    }
}

/// The importer and where it writes; `None` without one.
pub type Importer = Option<(PathBuf, PathBuf)>;

/// What the setup ended with: the course folder (`None`: he quit) and the content link that
/// worked, which pp keeps for the daily check.
#[derive(Debug, Default)]
pub struct Chosen {
    pub root: Option<PathBuf>,
    pub link: Option<String>,
}

/// Shows the setup until the trainer can open or he quits. `content`: the folder a downloaded
/// content zip goes to.
pub fn setup_screen(st: Start, importer: Importer, content: Option<PathBuf>) -> io::Result<Chosen> {
    let mut term = init();
    let mut link = None;
    let result = screen_loop(&mut term, st, importer, content, &mut link);
    restore();
    Ok(Chosen { root: result?, link })
}

/// The screen, with bracketed paste: a folder dropped onto a Mac or Linux terminal arrives as one
/// paste. (Windows Terminal sends typed characters; the burst catches those.)
fn init() -> ratatui::DefaultTerminal {
    let term = ratatui::init();
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::EnableBracketedPaste);
    term
}

fn restore() {
    let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::event::DisableBracketedPaste);
    ratatui::restore();
}

/// git refuses a folder that has files in it; that is not a login problem, so say so up front.
fn clone_blocker(dir: &Path) -> Option<String> {
    let has_files = std::fs::read_dir(dir).is_ok_and(|mut rd| rd.next().is_some());
    has_files.then(|| format!("Ordner nicht leer: {} · leeren oder einen anderen Ordner hineinziehen", dir.display()))
}

/// Clones in the plain terminal, so git can ask for the GitLab login (LRZ asks for user name and
/// password or token) and the system's credential store (Keychain, Credential Manager) keeps it
/// for the updates later. In the background, with its prompt off, the clone failed on every
/// machine without a stored login (user report, macOS).
fn clone_here(dir: &Path) -> Result<(), String> {
    if let Some(msg) = clone_blocker(dir) {
        return Err(msg);
    }
    println!("
Kurs klonen nach {}", dir.display());
    println!("gitlab.lrz.de fragt nach Benutzername und Passwort (oder Access-Token); das System merkt sie sich.
");
    let status = std::process::Command::new("git").args(["clone", course::COURSE_URL]).arg(dir).status();
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err("Klonen fehlgeschlagen (Anmeldung?) · Enter versucht es nochmal".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(course::GIT_MISSING.into()),
        Err(e) => Err(e.to_string()),
    }
}

enum Done {
    Imported(Result<String, String>),
    Fetched(Result<Option<usize>, String>),
}

fn screen_loop(
    term: &mut ratatui::DefaultTerminal,
    mut st: Start,
    importer: Importer,
    content: Option<PathBuf>,
    link: &mut Option<String>,
) -> io::Result<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel::<Done>();
    loop {
        term.draw(|f| ui::start::draw(f, &st))?;
        if let Ok(done) = rx.try_recv() {
            let open = match done {
                Done::Imported(r) => st.imported(r),
                Done::Fetched(r) => st.fetched(r),
            };
            if matches!(st.script, Script::Done(_)) && st.link.is_some() {
                link.clone_from(&st.link);
            }
            if open.is_some() {
                return Ok(open);
            }
        }
        let step = if event::poll(Duration::from_millis(30))? {
            match event::read()? {
                Event::Key(k) => keys::map(k).map_or(Step::Stay, |key| st.on_key(key, Instant::now())),
                Event::Paste(text) => st.dropped(&text),
                _ => Step::Stay,
            }
        } else {
            st.tick(Instant::now())
        };
        match step {
            Step::Stay => {}
            Step::Quit => return Ok(None),
            Step::Open(dir) => return Ok(Some(dir)),
            Step::Clone => {
                restore();
                let result = clone_here(&st.dir);
                *term = init();
                term.clear()?;
                if let Some(dir) = st.cloned(result) {
                    return Ok(Some(dir));
                }
            }
            Step::Import(pdfs) => {
                let Some((exe, out)) = importer.clone() else { continue };
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Done::Imported(crate::import::run(&exe, &out, Some(&pdfs))));
                });
            }
            Step::Fetch(url) => {
                let tx = tx.clone();
                let dest = content.clone();
                std::thread::spawn(move || {
                    let r = match dest {
                        Some(dest) => remote::refresh(&remote::HttpLink::new(), &url, &dest),
                        None => Err("Kein Ordner für die Aufgabentexte".into()),
                    };
                    let _ = tx.send(Done::Fetched(r));
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
