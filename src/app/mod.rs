//! The trainer's state machine: keys and file changes in, effects out. No terminal, no threads.

use crate::catalog::{self, Example, Source};
use crate::compare::{Comparison, compare};
use crate::content::{Content, ContentSource};
use crate::exec::Outcome;
use crate::input::LineInput;
use crate::schedule;
use crate::session::{self, Marker, MarkerSink};
use crate::state::{State, Store};
use crate::write_task;
use chrono::NaiveDate;
use std::cell::RefCell;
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
    /// Scroll the right panel by a line (↑ ↓, wheel over the panel).
    Up,
    Down,
    /// Scroll the right panel by a page (Shift+↑ ↓).
    PanelPageUp,
    PanelPageDown,
    /// Scroll the code (Alt+↑ ↓, wheel over the code).
    CodeUp,
    CodeDown,
    /// Scroll the task in the result phase, when the output pane has the arrow keys (the wheel
    /// over the task panel).
    TaskUp,
    TaskDown,
    /// Previous and next example.
    PageUp,
    PageDown,
    Tab,
    BackTab,
    /// Ctrl+U.
    ClearLine,
    /// Ctrl+L (or `l` in the menu): the list of all examples.
    List,
    /// Menu `h` or a click on the header notice: pull the new examples of the course repository.
    Pull,
    /// Menu `e` or a click on the path: open the file in the editor.
    Open,
    /// Ctrl+R: a write task back to the course version ("von vorn").
    Restart,
    /// Ctrl+Z: take back the last "von vorn".
    Undo,
    /// Menu `a`: jump to the next figure of the task.
    Figure,
    /// Menu `b`: open the current figure in full size.
    OpenFigure,
    /// Menu `t` or a click on `Tipp n von m ›`: the next stage of the Tipp (write tasks).
    Tip,
    /// Menu `s`: read the script full screen.
    Script,
    /// Shift+Enter: the previous match in the reader's search (Enter elsewhere).
    ShiftEnter,
    /// One row up or down in the reader (the wheel).
    ScrollUp,
    ScrollDown,
    /// Esc: closes the list or the menu, or opens the menu.
    Menu,
    /// Ctrl+C (and the menu's `q`): quit at once.
    Quit,
}

/// What the pointer is on: a button (acts like its key), a row of the open list, or nothing of
/// the trainer's while the menu or the list is open (a click there closes it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hover {
    Key(Key),
    Row(usize),
    Outside,
    /// The line between the code and the task: drag it to resize.
    Divider,
    /// The top border of the output pane: drag it to resize the pane.
    OutputDivider,
    /// A clickable row of the task text (see `Metrics::actions`): index of the row in the last frame.
    Action(usize),
    /// The reader's scrollbar.
    Scrollbar,
    /// A number literal in the code (index into `Metrics::numbers`): drag it.
    Number(usize),
}

/// Work for the shell around the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Run(Job),
    /// Compile in the background, never run: the file is on screen or next.
    Prebuild(Job),
    /// Run the example with `code` instead of its file, in a copy of its folder (a "what if").
    RunVariant { job: Job, code: String },
    /// Run the official solution `code` for the example, in a copy of its folder.
    RunSolution { job: Job, code: String },
    /// Open a source file in the editor at a line (1-based).
    Edit { path: PathBuf, line: usize },
    /// Open a figure in the system's viewer.
    Open(PathBuf),
    /// `git pull --ff-only` in the course repository, in the background.
    Pull,
    /// "Neu anfangen": the file goes back to the course version (the shell keeps a backup).
    Restore { path: PathBuf, example: String },
    /// Strg+Z: the backup goes back into the file.
    Undo { file: PathBuf, backup: PathBuf },
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Every run gets its own number; an outcome counts only while its number is pending.
    /// Prebuilds carry 0.
    pub id: u64,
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
    /// Nothing new and nothing open.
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

/// A run that has not answered yet. The prediction is taken when the run starts, so what he
/// typed afterwards (or the next example) cannot change what this result is compared to.
#[derive(Debug, Clone)]
struct Pending {
    job: Job,
    from_save: bool,
    prediction: String,
}

pub struct App {
    pub examples: Vec<Example>,
    pub state: State,
    pub idx: usize,
    /// Index into the current example's files.
    pub file: usize,
    pub code: String,
    /// The course version of the file: whether it is a write task does not change as he types.
    pub course_code: Option<String>,
    pub input: LineInput,
    pub phase: Phase,
    /// Results for the current example, by file name.
    pub results: BTreeMap<String, FileResult>,
    /// First visible code line.
    pub scroll: usize,
    /// Task area: lines scrolled up from the bottom; `None` shows the end of the task text.
    pub task_off: Option<usize>,
    /// Tipp stages revealed for this visit (not saved).
    pub tips_shown: usize,
    /// The stage to scroll the task to once the next frame has measured it.
    pub tip_jump: Option<usize>,
    /// The panel already scrolled to the script's explanation after a run of this example.
    pub explained: bool,
    /// Result panel: lines scrolled down from the top.
    pub result_off: usize,
    pub metrics: RefCell<Metrics>,
    /// The Esc menu is open.
    pub menu: bool,
    /// Green, in the title: "p.c gespeichert". Gone with the next key.
    pub notice: Option<String>,
    /// Dim, in the footer: "Anfang", "keine Abbildung". Gone with the next key.
    pub hint: Option<String>,
    /// Red, in the question block: the worker died.
    pub error: Option<String>,
    /// Example folders that appeared while he was working and that he has not been shown.
    pub pending_new: Vec<String>,
    /// A content file of the current example that does not parse.
    pub content_error: Option<String>,
    /// The terminal draws images (Sixel, Kitty or iTerm2).
    pub graphics: bool,
    /// Pixels of one terminal cell (figures are sized in cells).
    pub cell: (u16, u16),
    /// Pixel sizes of figure files already looked at.
    fig_px: RefCell<std::collections::HashMap<PathBuf, Option<(u32, u32)>>>,
    pub today: NaiveDate,
    pub marker: Marker,
    /// Course material for the current example, if there is any.
    pub content: Option<Content>,
    /// Runs waiting for their result.
    pending: Vec<Pending>,
    /// The official solution's run and his grade of a written answer, for this visit.
    sol: solution::Solution,
    next_id: u64,
    /// "weiter" pressed while the run was still going; applied when its result arrives.
    queued: bool,
    /// The figure the menu jumped to last.
    figure_cur: Option<usize>,
    /// Figures opened externally so far for this example (the menu cycles without graphics).
    figure_next: usize,
    /// Files to compile ahead; handed out with the next effects.
    prebuilds: Vec<Job>,
    /// Run inside VS Code's terminal: entering a write task opens its file (see `goto`).
    pub vscode: bool,
    /// Whether the `code` command works: `None` while the probe still runs. Set by the shell.
    pub code_probe: Option<bool>,
    /// The file of a write task is to be opened on this visit; taken once it can be.
    auto_edit: bool,
    /// The example list (Strg+L) while it is open.
    pub list: Option<crate::list::Overlay>,
    /// "von vorn" is offered: the write task's file differs from the course version.
    pub can_restore: bool,
    /// The file was put back on this visit: its file and backup, until Strg+Z or the next example.
    pub restored: Option<(PathBuf, PathBuf)>,
    /// The example whose place is kept when he leaves it (none before the first is shown).
    on_screen: Option<String>,
    /// The restore check must run again (a visit, or a change of the file).
    restore_check: bool,
    /// What the pointer is on (see [`Hover`]).
    pub hover: Option<Hover>,
    /// The divider is held down and follows the pointer.
    pub dragging: bool,
    /// The output pane's top border is held down and follows the pointer.
    pub dragging_output: bool,
    /// A number of the code dragged to another value, and what that run says (see `variant`).
    pub variant: Option<Variant>,
    /// The "wartet" dot is bright (every 600 ms; the shell sets it).
    pub blink: bool,
    /// No animation and no colour: the dot stays still (`NO_COLOR`, `TERM=dumb`, reduced motion).
    pub still: bool,
    /// What the course repository says: new examples, a refused pull.
    pub repo: crate::course::Repo,
    /// `script.md`, parsed once (the reader and the `davor im Skript` line exist only with it).
    pub script: Option<crate::reader::Script>,
    /// The full-screen script reader while it is open.
    pub reader: Option<crate::reader::Reader>,
    clipboard: Box<dyn crate::clipboard::Clipboard>,
    /// The footer's answer to a copy, and when it was given.
    toast: Option<(String, std::time::Instant)>,
    /// The command the last copy was for: its row answers in place while the toast is fresh.
    copied: Option<String>,
    src: Box<dyn Source>,
    content_src: Box<dyn ContentSource>,
    store: Box<dyn Store>,
    sink: Box<dyn MarkerSink>,
}

impl App {
    pub fn new(
        src: Box<dyn Source>,
        content_src: Box<dyn ContentSource>,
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
        let script = content_src.script().map(|(text, dir)| crate::reader::Script { items: crate::markup::parse(&text), dir });
        let mut app = App {
            examples,
            state,
            idx: 0,
            file: 0,
            code: String::new(),
            course_code: None,
            input: LineInput::default(),
            phase: Phase::Done,
            results: BTreeMap::new(),
            scroll: 0,
            task_off: None,
            tips_shown: 0,
            tip_jump: None,
            explained: false,
            result_off: 0,
            metrics: RefCell::new(Metrics::default()),
            menu: false,
            notice: None,
            hint: None,
            error: None,
            pending_new: Vec::new(),
            sol: solution::Solution::default(),
            content_error: None,
            graphics: false,
            cell: crate::term::DEFAULT_CELL,
            fig_px: RefCell::new(std::collections::HashMap::new()),
            today,
            marker,
            content: None,
            pending: Vec::new(),
            next_id: 0,
            queued: false,
            figure_cur: None,
            figure_next: 0,
            prebuilds: Vec::new(),
            vscode: false,
            code_probe: None,
            auto_edit: false,
            list: None,
            can_restore: false,
            restored: None,
            on_screen: None,
            restore_check: false,
            hover: None,
            dragging: false,
            dragging_output: false,
            variant: None,
            blink: true,
            still: false,
            repo: crate::course::Repo::default(),
            script,
            reader: None,
            clipboard: Box::new(crate::clipboard::NoClipboard),
            toast: None,
            copied: None,
            src,
            content_src,
            store,
            sink,
        };
        let current = app.state.current.as_ref().and_then(|c| app.position(c));
        // Back where he was; a fresh home starts at the first new example in course order.
        match current.or_else(|| schedule::next(&app.examples, &app.state.cards, None)) {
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

    /// He writes code here (gap, `soll:` or a task that asks for code) instead of predicting.
    pub fn is_write(&self) -> bool {
        write_task::is_write_task(self.course_code.as_deref().unwrap_or(&self.code), self.content.as_ref().map_or("", |c| c.task.as_str()))
    }

    /// What the output of the current file must be: what the material says, else what the
    /// official solution printed.
    pub fn reference(&self) -> Option<String> {
        self.material_reference().or_else(|| self.solution_output().map(str::to_string))
    }

    fn material_reference(&self) -> Option<String> {
        let file = self.file_name()?;
        let expected = self.content.as_ref().and_then(|c| c.expected.get(file)).map(String::as_str);
        write_task::reference(&self.code, expected)
    }

    /// The course folder's file for the example on screen.
    pub fn current_path(&self) -> Option<PathBuf> {
        Some(self.src.path(&self.current()?.name, self.file_name()?))
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.examples.iter().position(|e| e.name == name)
    }

    /// Shows example `i` from the start.
    pub fn goto(&mut self, i: usize) {
        if self.examples.is_empty() {
            return self.finish();
        }
        self.remember_place();
        self.idx = i.min(self.examples.len() - 1);
        self.file = 0;
        self.results.clear();
        self.input.clear();
        // Runs still going belong to what he left: their outcomes are dropped.
        self.pending.clear();
        self.queued = false;
        self.tips_shown = 0;
        self.explained = false;
        self.sol = solution::Solution::default();
        self.error = None;
        self.reset_scroll();
        let name = self.examples[self.idx].name.clone();
        self.pending_new.retain(|n| *n != name);
        self.phase = Phase::Predict;
        self.load_code();
        self.load_content();
        self.restored = None;
        self.repo.done = None;
        self.restore_check = true;
        self.restore_place(&name);
        self.state.current = Some(name);
        let _ = self.store.save(&self.state);
        self.touch();
        self.queue_prebuild(self.idx, 0);
        if let Some(n) = schedule::next(&self.examples, &self.state.cards, Some(self.idx)) {
            self.queue_prebuild(n, 0);
        }
        // Each visit to a write task opens its file once (VS Code only).
        self.auto_edit = self.vscode && self.is_write();
    }

    /// Tells the app it runs in VS Code's terminal (or not). Entering a write task then opens
    /// the file at the edit line; the visit that is on screen counts as entered.
    pub fn set_vscode(&mut self, on: bool) {
        self.vscode = on;
        self.auto_edit = on && self.phase != Phase::Done && self.is_write();
    }

    /// Opens the example list (Strg+L), with the cursor on the example on screen.
    pub fn open_list(&mut self) {
        if self.examples.is_empty() {
            return;
        }
        let items = self
            .examples
            .iter()
            .enumerate()
            .map(|(idx, e)| {
                let code = e.files.first().map(|f| self.src.read(&e.name, f).unwrap_or_default()).unwrap_or_default();
                let task = self.content_src.get(&e.name).map(|c| c.task).unwrap_or_default();
                crate::list::Item {
                    idx,
                    chapter: e.chapter,
                    name: e.label.clone(),
                    label: e.topic.clone(), // number, then the folder's topic
                    state: schedule::state_word(self.state.cards.get(&e.name)).into(),
                    mode: crate::list::mode_word(crate::write_task::is_write_task(&code, &task)),
                }
            })
            .collect();
        self.list = Some(crate::list::Overlay::new(items, self.idx));
    }

    /// Effects the shell must run now: prebuilds, and the file of a write task once VS Code's
    /// `code` command is known to work. Waits (keeps the visit) while the probe runs.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        let mut fx = self.take_prebuilds();
        fx.extend(self.solution_run());
        if self.auto_edit && self.code_probe.is_some() {
            self.auto_edit = false;
            if self.code_probe == Some(true)
                && let Some(path) = self.current_path()
            {
                fx.push(Effect::Edit { path, line: write_task::edit_line(&self.code) });
            }
        }
        fx
    }

    fn queue_prebuild(&mut self, example: usize, file: usize) {
        let Some(e) = self.examples.get(example) else { return };
        let Some(f) = e.files.get(file) else { return };
        let job = Job { id: 0, example: e.name.clone(), file: f.clone(), path: self.src.path(&e.name, f) };
        if !self.prebuilds.contains(&job) {
            self.prebuilds.push(job);
        }
    }

    /// The prebuild jobs queued since the last call, as effects.
    pub fn take_prebuilds(&mut self) -> Vec<Effect> {
        self.prebuilds.drain(..).map(Effect::Prebuild).collect()
    }

    fn finish(&mut self) {
        self.remember_place();
        self.phase = Phase::Done;
        self.state.current = None;
        let _ = self.store.save(&self.state);
        self.touch();
    }

    fn load_code(&mut self) {
        self.scroll = 0;
        // The file is read again: what a dragged number changed is gone.
        self.variant = None;
        self.code = match (self.current(), self.file_name()) {
            (Some(e), Some(f)) => self.src.read(&e.name, f).unwrap_or_default(),
            _ => String::new(),
        };
        self.course_code = self.current().zip(self.file_name()).and_then(|(e, f)| self.src.course(&e.name, f));
    }

    fn load_content(&mut self) {
        self.figure_next = 0;
        self.figure_cur = None;
        let id = self.current().map(|e| e.name.clone());
        self.content = id.as_deref().and_then(|id| self.content_src.get(id));
        self.content_error = id.as_deref().and_then(|id| self.content_src.error(id));
    }

    fn select_file(&mut self, f: usize) {
        self.file = f;
        self.restore_check = true;
        self.load_code();
        self.reset_scroll();
        self.queue_prebuild(self.idx, f);
        self.phase = if self.result().is_some() { Phase::Result } else { Phase::Predict };
        // The prediction of the file he just left is not a prediction for this one.
        if self.phase == Phase::Predict {
            self.input.clear();
        }
    }

    /// Rewrites the session marker.
    fn touch(&mut self) {
        self.marker.updated = session::now();
        self.marker.example = (self.phase != Phase::Done).then(|| self.current().map(|e| e.name.clone())).flatten();
        let _ = self.sink.write(&self.marker);
    }

    /// Clean quit: the marker says the session ended.
    pub fn shutdown(&mut self) {
        self.remember_reader();
        self.remember_place();
        let _ = self.store.save(&self.state);
        self.marker.active = false;
        self.touch();
    }
}

mod divider;
mod keys;
mod metrics;
pub use metrics::Metrics;
pub mod variant;
pub use variant::{NumberSpot, Variant};
mod menu;
pub use menu::MenuItem;
mod nav;
mod place;
mod pointer;
mod read_mark;
mod reader;
mod restart;
mod run;
mod solution;
mod tip;
mod view;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ux;
#[cfg(test)]
mod tests_list;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_variant;
#[cfg(test)]
mod tests_menu;
#[cfg(test)]
pub(crate) mod tests_reader;
#[cfg(test)]
mod tests_reader_keys;
#[cfg(test)]
mod tests_read_mark;
#[cfg(test)]
mod tests_solution;
