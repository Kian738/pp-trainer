//! The start screen when no course folder is found: Enter clones the course into the default
//! folder, Ctrl+C quits. The state machine is pure; `clone_screen` drives it with the terminal and
//! a background clone.

use crate::app::Key;
use crate::catalog::FsSource;
use crate::course::{self, SystemGit};
use crate::keys;
use crate::ui;
use ratatui::crossterm::event::{self, Event};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Ask,
    Cloning,
    /// The message in German; Enter tries again.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub dir: PathBuf,
    pub stage: Stage,
}

/// What the loop does after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Stay,
    Quit,
    Clone,
}

impl Start {
    pub fn new(dir: PathBuf) -> Self {
        Start { dir, stage: Stage::Ask }
    }

    pub fn on_key(&mut self, key: Key) -> Step {
        match (key, &self.stage) {
            // A clone in progress is not cut off halfway: Ctrl+C waits for it.
            (Key::Quit, Stage::Cloning) | (Key::Enter, Stage::Cloning) => Step::Stay,
            (Key::Quit, _) => Step::Quit,
            (Key::Enter, _) => {
                self.stage = Stage::Cloning;
                Step::Clone
            }
            _ => Step::Stay,
        }
    }

    /// The clone finished. `Some(dir)` when the course is there and can be opened.
    pub fn cloned(&mut self, result: Result<(), String>) -> Option<PathBuf> {
        match result {
            Ok(()) if FsSource::looks_like_course(&self.dir) => Some(self.dir.clone()),
            Ok(()) => {
                self.stage = Stage::Failed("Geklont, aber keine Beispiele gefunden".into());
                None
            }
            Err(msg) => {
                self.stage = Stage::Failed(msg);
                None
            }
        }
    }
}

/// Shows the start screen until the course is cloned (its folder is returned) or he quits.
pub fn clone_screen(dir: PathBuf) -> io::Result<Option<PathBuf>> {
    let mut term = ratatui::init();
    let result = screen_loop(&mut term, Start::new(dir));
    ratatui::restore();
    result
}

fn screen_loop(term: &mut ratatui::DefaultTerminal, mut st: Start) -> io::Result<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    loop {
        term.draw(|f| ui::start::draw(f, &st))?;
        if let Ok(res) = rx.try_recv()
            && let Some(dir) = st.cloned(res)
        {
            return Ok(Some(dir));
        }
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(k) = event::read()?
            && let Some(key) = keys::map(k)
        {
            match st.on_key(key) {
                Step::Quit => return Ok(None),
                Step::Clone => {
                    let (tx, dir) = (tx.clone(), st.dir.clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(course::clone(&SystemGit, course::COURSE_URL, &dir));
                    });
                }
                Step::Stay => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        PathBuf::from("C:/Users/x/Programmierpraktikum")
    }

    #[test]
    fn enter_clones_and_ctrl_c_quits() {
        let mut st = Start::new(dir());
        assert_eq!(st.on_key(Key::Char('x')), Step::Stay);
        assert_eq!(st.on_key(Key::Enter), Step::Clone);
        assert_eq!(st.stage, Stage::Cloning);
        assert_eq!(st.on_key(Key::Enter), Step::Stay, "no second clone while one runs");
        assert_eq!(st.on_key(Key::Quit), Step::Stay, "Ctrl+C waits for the clone");
    }

    #[test]
    fn ctrl_c_quits_when_nothing_runs() {
        let mut st = Start::new(dir());
        assert_eq!(st.on_key(Key::Quit), Step::Quit);
    }

    #[test]
    fn a_failed_clone_offers_enter_again() {
        let mut st = Start::new(dir());
        st.on_key(Key::Enter);
        assert_eq!(st.cloned(Err("fatal: nope".into())), None);
        assert_eq!(st.stage, Stage::Failed("fatal: nope".into()));
        assert_eq!(st.on_key(Key::Enter), Step::Clone, "nochmal");
        st.stage = Stage::Failed("fatal: nope".into());
        assert_eq!(st.on_key(Key::Quit), Step::Quit, "after a failure Ctrl+C quits");
    }

    #[test]
    fn a_clone_without_examples_is_a_failure() {
        let mut st = Start::new(dir());
        st.on_key(Key::Enter);
        assert_eq!(st.cloned(Ok(())), None, "the folder does not exist here");
        assert!(matches!(st.stage, Stage::Failed(_)));
    }
}
