//! What survives a restart: the cards and where he was. Stored outside the course repo,
//! in `%USERPROFILE%\.pp-trainer\state.json` (or `PP_TRAINER_HOME`).

use crate::schedule::Cards;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub version: u32,
    /// The course repo he last used, so `pp` works from any folder.
    pub root: Option<PathBuf>,
    /// Folder name of the example on screen when he quit.
    pub current: Option<String>,
    pub cards: Cards,
    /// The "start pp in VS Code's terminal" tip was shown once.
    pub vscode_tip: bool,
    /// Width of the code pane he dragged the divider to; `None` is the automatic width.
    pub code_width: Option<u16>,
    /// Rows of the output pane (border included) he dragged its top border to; `None` is the
    /// automatic height.
    pub output_rows: Option<u16>,
    /// The script line (0-based) at the top of the reader when he last closed it.
    pub script_at: Option<usize>,
    /// The furthest script line (0-based) he has had on screen in the reader.
    pub script_read: Option<usize>,
    /// Where he was in each example he left: it opens there again.
    pub places: std::collections::BTreeMap<String, Place>,
    /// The last input he gave each example's program (see `Content::stdin`).
    pub inputs: std::collections::BTreeMap<String, String>,
    /// The setup screen was shown once; it comes back only without a course.
    pub setup_seen: bool,
    /// The link to his course's `content.zip` (pasted in the setup), checked once a day. It is a
    /// secret: it stays in this file and is never shown or logged.
    pub content_link: Option<String>,
}

/// Where he was in one example.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// The task panel's scroll position (lines hidden below; `None` is the top).
    pub task_off: Option<usize>,
    /// First visible code line.
    pub scroll: usize,
    /// A prediction he had begun to type.
    pub input: String,
}

pub trait Store {
    fn load(&self) -> State;
    fn save(&self, state: &State) -> io::Result<()>;
}

/// `<home>/state.json`, written atomically. A broken file is kept as `state.json.broken`
/// and the trainer starts fresh instead of refusing to open.
pub struct JsonStore {
    pub path: PathBuf,
}

impl JsonStore {
    pub fn in_home(home: &Path) -> Self {
        Self { path: home.join("state.json") }
    }
}

impl Store for JsonStore {
    fn load(&self) -> State {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return State::default() };
        match serde_json::from_str(&text) {
            Ok(s) => s,
            Err(_) => {
                let _ = std::fs::rename(&self.path, self.path.with_extension("json.broken"));
                State::default()
            }
        }
    }

    fn save(&self, state: &State) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let mut s = state.clone();
        s.version = 1;
        std::fs::write(&tmp, serde_json::to_string_pretty(&s).map_err(io::Error::other)?)?;
        std::fs::rename(&tmp, &self.path)
    }
}

/// `PP_TRAINER_HOME`, else `%USERPROFILE%\.pp-trainer`.
pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("PP_TRAINER_HOME") {
        // Absolute: the compiler runs inside the example's folder, a relative exe path would
        // land there.
        let h = PathBuf::from(h);
        return std::path::absolute(&h).unwrap_or(h);
    }
    let user = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_else(|| ".".into());
    PathBuf::from(user).join(".pp-trainer")
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default, Clone)]
    pub struct MemStore {
        pub saved: Rc<RefCell<Option<State>>>,
        pub saves: Rc<RefCell<usize>>,
    }

    impl Store for MemStore {
        fn load(&self) -> State {
            self.saved.borrow().clone().unwrap_or_default()
        }
        fn save(&self, state: &State) -> io::Result<()> {
            *self.saved.borrow_mut() = Some(state.clone());
            *self.saves.borrow_mut() += 1;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{Card, Mark, record};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-trainer-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn round_trips_through_json() {
        let dir = tmp("rt");
        let store = JsonStore::in_home(&dir);
        assert_eq!(store.load(), State::default(), "missing file is a fresh start");
        let mut s = State { current: Some("04.06i_x".into()), ..State::default() };
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        s.cards.insert("04.06i_x".into(), record(&Card::default(), Mark::Open, today));
        store.save(&s).unwrap();
        let back = store.load();
        assert_eq!(back.cards, s.cards);
        assert_eq!(back.version, 1);
        let text = std::fs::read_to_string(&store.path).unwrap();
        assert!(text.contains("\"open\"") && text.contains("2026-12-05") && !text.contains("due"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_file_is_kept_aside() {
        let dir = tmp("broken");
        std::fs::create_dir_all(&dir).unwrap();
        let store = JsonStore::in_home(&dir);
        std::fs::write(&store.path, "{ not json").unwrap();
        assert_eq!(store.load(), State::default());
        assert!(dir.join("state.json.broken").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
