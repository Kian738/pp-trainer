//! Session marker: `<home>/session.json`, rewritten on start, on every grade and run,
//! and on quit. Other tools (a study timer, a status bar) can read it to know pp is running (and treat `updated` older
//! than ~15 min with `active: true` as a session that ended without a clean quit).

use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Marker {
    pub app: &'static str,
    pub active: bool,
    /// RFC 3339, local time with offset.
    pub started: String,
    pub updated: String,
    /// Folder name of the example on screen.
    pub example: Option<String>,
    /// Examples graded since start.
    pub graded: u32,
    /// Programs compiled and run since start.
    pub runs: u32,
}

pub trait MarkerSink {
    fn write(&self, marker: &Marker) -> io::Result<()>;
}

pub struct FileMarker {
    pub path: PathBuf,
}

impl FileMarker {
    pub fn in_home(home: &Path) -> Self {
        Self { path: home.join("session.json") }
    }
}

impl MarkerSink for FileMarker {
    fn write(&self, marker: &Marker) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(marker).map_err(io::Error::other)?)?;
        std::fs::rename(&tmp, &self.path)
    }
}

pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default, Clone)]
    pub struct MemMarker {
        pub last: Rc<RefCell<Option<Marker>>>,
    }

    impl MarkerSink for MemMarker {
        fn write(&self, marker: &Marker) -> io::Result<()> {
            *self.last.borrow_mut() = Some(marker.clone());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_json_other_tools_can_read() {
        let dir = std::env::temp_dir().join(format!("pp-trainer-marker-{}", std::process::id()));
        let sink = FileMarker::in_home(&dir);
        let m = Marker {
            app: "pp",
            active: true,
            started: now(),
            updated: now(),
            example: Some("04.06i_integer_promotion".into()),
            graded: 2,
            runs: 5,
        };
        sink.write(&m).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&sink.path).unwrap()).unwrap();
        assert_eq!(v["active"], true);
        assert_eq!(v["example"], "04.06i_integer_promotion");
        assert!(chrono::DateTime::parse_from_rfc3339(v["started"].as_str().unwrap()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
