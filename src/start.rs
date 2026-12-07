//! The setup screen at first start: two rows, each with its status.
//!
//! - Kursordner: Enter clones the course into the default folder, or he drops his own folder.
//! - Skript: he drops the folder with the script PDFs; `pp-import` turns them into the script.
//!
//! A folder dropped onto Windows Terminal arrives as typed characters in one burst (crossterm on
//! Windows reports no paste events), so a burst that names a folder is taken on its own; a path
//! typed by hand waits for Enter. The state machine is pure; `setup_screen` drives it.

use crate::app::Key;
use crate::catalog::FsSource;
use crate::course;
use crate::keys;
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
    Open(PathBuf),
}

/// The folder in a dropped or typed path: trimmed, quotes Windows Terminal puts around a path
/// with spaces removed.
pub fn path_of(text: &str) -> PathBuf {
    let t = text.trim();
    let t = t.strip_prefix("& ").unwrap_or(t).trim();
    PathBuf::from(t.trim_matches(|c| c == '"' || c == '\''))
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
        Start { dir, course, script, typed: String::new(), note: None, burst: false, last: None }
    }

    fn busy(&self) -> bool {
        self.course == Course::Cloning || self.script == Script::Importing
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
            Key::DeleteWord | Key::Menu => {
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
                Course::Ready(dir) if self.script != Script::Importing => Step::Open(dir.clone()),
                _ => Step::Stay,
            },
            _ => Step::Stay,
        }
    }

    /// Time passed: a drop that has gone quiet is taken.
    pub fn tick(&mut self, now: Instant) -> Step {
        let quiet = self.last.is_some_and(|t| now.duration_since(t) >= SETTLE);
        if !(self.burst && quiet && self.typed.chars().count() >= BURST_MIN) || classify(&path_of(&self.typed)) == Kind::NoDir {
            return Step::Stay;
        }
        let text = std::mem::take(&mut self.typed);
        self.dropped(&text)
    }

    /// A folder arrived (dropped, pasted or typed and confirmed).
    pub fn dropped(&mut self, text: &str) -> Step {
        self.burst = false;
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

/// Shows the setup until the trainer can open (its course folder is returned) or he quits.
pub fn setup_screen(st: Start, importer: Importer) -> io::Result<Option<PathBuf>> {
    let mut term = init();
    let result = screen_loop(&mut term, st, importer);
    restore();
    result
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

/// Clones in the plain terminal, so git can ask for the GitLab login (LRZ asks for user name and
/// password or token) and the system's credential store (Keychain, Credential Manager) keeps it
/// for the updates later. In the background, with its prompt off, the clone failed on every
/// machine without a stored login (user report, macOS).
fn clone_here(dir: &Path) -> Result<(), String> {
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
}

fn screen_loop(term: &mut ratatui::DefaultTerminal, mut st: Start, importer: Importer) -> io::Result<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel::<Done>();
    loop {
        term.draw(|f| ui::start::draw(f, &st))?;
        if let Ok(done) = rx.try_recv() {
            let Done::Imported(r) = done;
            let open = st.imported(r);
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
        }
    }
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
