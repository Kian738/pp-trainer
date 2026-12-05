//! The trainer's state machine: keys and file changes in, effects out. No terminal, no threads.

use crate::catalog::{self, Example, Source};
use crate::compare::{Comparison, compare};
use crate::exec::Outcome;
use crate::input::LineInput;
use crate::schedule::{self, Grade};
use crate::session::{self, Marker, MarkerSink};
use crate::state::{State, Store};
use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Keys after the terminal layer mapped them (see `main.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    /// Ctrl+Backspace or Ctrl+W.
    DeleteWord,
    Delete,
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    Up,
    Down,
    PageUp,
    PageDown,
    Tab,
    BackTab,
    /// Ctrl+U.
    ClearLine,
    /// Ctrl+E: open the file in VS Code.
    Open,
    /// F1.
    Help,
    /// Esc or Ctrl+C.
    Quit,
}

/// Work for the shell around the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Run(Job),
    Open(PathBuf),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub example: String,
    pub file: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// "Was gibt es aus?" with the prediction field.
    Predict,
    Running,
    Result,
    /// Nothing new and nothing due.
    Done,
}

/// A saved `.c` file, as the watcher reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub dir: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileResult {
    pub outcome: Outcome,
    pub prediction: String,
    pub comparison: Option<Comparison>,
    /// Started by saving the file, not by Enter.
    pub from_save: bool,
}

pub struct App {
    pub examples: Vec<Example>,
    pub state: State,
    pub idx: usize,
    /// Index into the current example's files.
    pub file: usize,
    pub code: String,
    pub input: LineInput,
    pub phase: Phase,
    /// Results for the current example, by file name.
    pub results: BTreeMap<String, FileResult>,
    pub scroll: usize,
    pub help: bool,
    pub notice: Option<String>,
    pub today: NaiveDate,
    pub marker: Marker,
    /// A run is waiting for its result, and whether a save started it.
    pending: Option<(Job, bool)>,
    src: Box<dyn Source>,
    store: Box<dyn Store>,
    sink: Box<dyn MarkerSink>,
}

impl App {
    pub fn new(
        src: Box<dyn Source>,
        store: Box<dyn Store>,
        sink: Box<dyn MarkerSink>,
        today: NaiveDate,
    ) -> std::io::Result<Self> {
        let examples = catalog::scan(src.as_ref())?;
        let state = store.load();
        let now = session::now();
        let marker = Marker {
            app: "pp",
            active: true,
            started: now.clone(),
            updated: now,
            example: None,
            graded: 0,
            runs: 0,
        };
        let mut app = App {
            examples,
            state,
            idx: 0,
            file: 0,
            code: String::new(),
            input: LineInput::default(),
            phase: Phase::Done,
            results: BTreeMap::new(),
            scroll: 0,
            help: false,
            notice: None,
            today,
            marker,
            pending: None,
            src,
            store,
            sink,
        };
        let current = app.state.current.as_ref().and_then(|c| app.position(c));
        let due = schedule::next(&app.examples, &app.state.cards, today, None)
            .filter(|&i| app.card_due(i));
        match due.or(current).or_else(|| schedule::next(&app.examples, &app.state.cards, today, None)) {
            Some(i) => app.goto(i),
            None => app.finish(),
        }
        Ok(app)
    }

    pub fn current(&self) -> Option<&Example> {
        self.examples.get(self.idx)
    }

    pub fn file_name(&self) -> Option<&str> {
        self.current().and_then(|e| e.files.get(self.file)).map(String::as_str)
    }

    pub fn result(&self) -> Option<&FileResult> {
        self.file_name().and_then(|f| self.results.get(f))
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.examples.iter().position(|e| e.name == name)
    }

    fn card_due(&self, i: usize) -> bool {
        self.state.cards.get(&self.examples[i].name).is_some_and(|c| c.is_due(self.today))
    }

    /// Shows example `i` from the start.
    pub fn goto(&mut self, i: usize) {
        if self.examples.is_empty() {
            return self.finish();
        }
        self.idx = i.min(self.examples.len() - 1);
        self.file = 0;
        self.results.clear();
        self.input.clear();
        self.pending = None;
        self.phase = Phase::Predict;
        self.load_code();
        self.state.current = Some(self.examples[self.idx].name.clone());
        let _ = self.store.save(&self.state);
        self.touch();
    }

    fn finish(&mut self) {
        self.phase = Phase::Done;
        self.state.current = None;
        let _ = self.store.save(&self.state);
        self.touch();
    }

    fn load_code(&mut self) {
        self.scroll = 0;
        self.code = match (self.current(), self.file_name()) {
            (Some(e), Some(f)) => self.src.read(&e.name, f).unwrap_or_default(),
            _ => String::new(),
        };
    }

    fn select_file(&mut self, f: usize) {
        self.file = f;
        self.load_code();
        self.phase = if self.result().is_some() { Phase::Result } else { Phase::Predict };
    }

    /// Rewrites the session marker for a companion app.
    fn touch(&mut self) {
        self.marker.updated = session::now();
        self.marker.example = (self.phase != Phase::Done).then(|| self.current().map(|e| e.name.clone())).flatten();
        let _ = self.sink.write(&self.marker);
    }

    /// Clean quit: the marker says the session ended.
    pub fn shutdown(&mut self) {
        let _ = self.store.save(&self.state);
        self.marker.active = false;
        self.touch();
    }

    fn run(&mut self, from_save: bool) -> Vec<Effect> {
        let (Some(e), Some(f)) = (self.current(), self.file_name()) else { return vec![] };
        let job = Job { example: e.name.clone(), file: f.to_string(), path: self.src.path(&e.name, f) };
        self.notice = from_save.then(|| format!("{} gespeichert", job.file));
        self.pending = Some((job.clone(), from_save));
        self.phase = Phase::Running;
        vec![Effect::Run(job)]
    }

    /// A run finished. Results for an example he already left are dropped.
    pub fn on_outcome(&mut self, job: &Job, outcome: Outcome) {
        if self.current().is_none_or(|e| e.name != job.example) {
            return;
        }
        let prediction = self.input.text.trim().to_string();
        let comparison = match &outcome.run {
            Some(r) if !prediction.is_empty() => Some(compare(&prediction, &r.stdout)),
            _ => None,
        };
        let from_save = self.pending.as_ref().is_some_and(|(j, s)| j == job && *s);
        self.results.insert(job.file.clone(), FileResult { outcome, prediction, comparison, from_save });
        if self.pending.as_ref().is_some_and(|(j, _)| j == job) {
            self.pending = None;
        }
        if self.file_name() == Some(job.file.as_str()) && self.phase != Phase::Done {
            self.phase = Phase::Result;
        }
        self.marker.runs += 1;
        self.touch();
    }

    /// What Enter does on the result: gewusst unless his typed prediction was off.
    pub fn suggested(&self) -> Grade {
        match self.result().and_then(|r| r.comparison.as_ref()) {
            Some(c) if !c.exact() => Grade::Nochmal,
            _ => Grade::Gewusst,
        }
    }

    /// The next file of a multi-file example that has not run yet.
    pub fn next_unrun(&self) -> Option<usize> {
        let e = self.current()?;
        let n = e.files.len();
        (1..n).map(|k| (self.file + k) % n).find(|&f| !self.results.contains_key(&e.files[f]))
    }

    pub fn grade(&mut self, g: Grade) {
        let Some(name) = self.current().map(|e| e.name.clone()) else { return };
        let card = self.state.cards.get(&name).cloned().unwrap_or_default();
        self.state.cards.insert(name, schedule::grade(&card, g, self.today));
        self.marker.graded += 1;
        match schedule::next(&self.examples, &self.state.cards, self.today, Some(self.idx)) {
            Some(i) => self.goto(i),
            None => self.finish(),
        }
    }

    pub fn on_key(&mut self, key: Key) -> Vec<Effect> {
        self.notice = None;
        if self.help {
            // Any key closes it, Esc included; only the next Esc quits.
            self.help = false;
            return vec![];
        }
        match key {
            Key::Quit => return self.quit(),
            Key::Help => self.help = true,
            Key::PageDown if !self.examples.is_empty() => self.goto((self.idx + 1) % self.examples.len()),
            Key::PageUp if !self.examples.is_empty() => {
                self.goto((self.idx + self.examples.len() - 1) % self.examples.len())
            }
            Key::Up => self.scroll = self.scroll.saturating_sub(1),
            Key::Down => self.scroll = (self.scroll + 1).min(self.code.lines().count().saturating_sub(1)),
            Key::Tab | Key::BackTab if self.phase != Phase::Done => {
                let n = self.current().map_or(1, |e| e.files.len());
                if n > 1 {
                    let f = if key == Key::Tab { (self.file + 1) % n } else { (self.file + n - 1) % n };
                    self.select_file(f);
                }
            }
            Key::Open if self.phase != Phase::Done => {
                if let (Some(e), Some(f)) = (self.current(), self.file_name()) {
                    return vec![Effect::Open(self.src.path(&e.name, f))];
                }
            }
            _ => return self.on_phase_key(key),
        }
        vec![]
    }

    fn on_phase_key(&mut self, key: Key) -> Vec<Effect> {
        match self.phase {
            Phase::Done => {}
            Phase::Result => match key {
                Key::Char('g') | Key::Right => self.grade(Grade::Gewusst),
                Key::Char('n') | Key::Left => self.grade(Grade::Nochmal),
                Key::Enter => match self.next_unrun() {
                    Some(f) => self.select_file(f),
                    None => self.grade(self.suggested()),
                },
                // Typing again starts a new prediction for an experiment.
                Key::Char(c) => {
                    self.input.clear();
                    self.input.insert(c);
                    self.phase = Phase::Predict;
                }
                Key::Backspace | Key::DeleteWord => {
                    self.phase = Phase::Predict;
                    self.input.end();
                }
                _ => {}
            },
            Phase::Predict | Phase::Running => match key {
                Key::Enter if self.phase == Phase::Predict => return self.run(false),
                Key::Char(c) => self.input.insert(c),
                Key::Backspace => self.input.backspace(),
                Key::DeleteWord => self.input.delete_word(),
                Key::Delete => self.input.delete(),
                Key::Left => self.input.left(),
                Key::Right => self.input.right(),
                Key::WordLeft => self.input.word_left(),
                Key::WordRight => self.input.word_right(),
                Key::Home => self.input.home(),
                Key::End => self.input.end(),
                Key::ClearLine => self.input.clear(),
                _ => {}
            },
        }
        vec![]
    }

    fn quit(&mut self) -> Vec<Effect> {
        self.shutdown();
        vec![Effect::Quit]
    }

    /// Saved or new files from the watcher, already batched. A save in the example on screen
    /// reruns it; a save in another example jumps there (he is working in VS Code);
    /// many files at once (git pull) only reload the list.
    pub fn on_changes(&mut self, changes: &[Change], structure: bool) -> Vec<Effect> {
        let mut distinct: Vec<&Change> = Vec::new();
        for c in changes {
            if !distinct.contains(&c) {
                distinct.push(c);
            }
        }
        if structure || distinct.len() > 3 {
            self.rescan();
        }
        let [c] = distinct.as_slice() else { return vec![] };
        if self.current().is_none_or(|e| e.name != c.dir) {
            match self.position(&c.dir) {
                Some(i) => self.goto(i),
                None => {
                    self.rescan();
                    let Some(i) = self.position(&c.dir) else { return vec![] };
                    self.goto(i);
                }
            }
        }
        let Some(f) = self.current().and_then(|e| e.files.iter().position(|x| *x == c.file)) else {
            self.rescan();
            return vec![];
        };
        self.file = f;
        self.load_code();
        self.run(true)
    }

    /// Reloads the example list (after `git pull`), keeping the example on screen.
    pub fn rescan(&mut self) {
        let Ok(list) = catalog::scan(self.src.as_ref()) else { return };
        let before = self.examples.len();
        let name = (self.phase != Phase::Done).then(|| self.current().map(|e| e.name.clone())).flatten();
        let file = self.file_name().map(str::to_string);
        self.examples = list;
        if self.examples.len() > before {
            self.notice = Some(format!("{} neue Beispiele", self.examples.len() - before));
        }
        match name.and_then(|n| self.position(&n)) {
            Some(i) => {
                self.idx = i;
                self.file = file.and_then(|f| self.examples[i].files.iter().position(|x| *x == f)).unwrap_or(0);
                self.load_code();
            }
            None if self.phase == Phase::Done => {
                if let Some(i) = schedule::next(&self.examples, &self.state.cards, self.today, None) {
                    self.goto(i);
                }
            }
            None => self.goto(self.idx),
        }
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
