//! "Neu anfangen" (Strg+R) on a write task and Strg+Z to take it back. The file work is the
//! shell's (see `crate::restore`); here only the offer and the state of the visit.

use super::*;

impl App {
    /// "von vorn" is shown and works: a write task whose file differs from the course version.
    pub fn restart_offered(&self) -> bool {
        self.can_restore && self.is_write() && matches!(self.phase, Phase::Predict | Phase::Result)
    }

    /// The "wartet" dot is on screen and pulses: only then does the clock cause a redraw.
    pub fn pulses(&self) -> bool {
        !self.still && self.phase == Phase::Predict && self.is_write()
    }

    /// Strg+R: the shell puts the course version back (no confirm: Strg+Z is the undo).
    pub(super) fn restart(&mut self) -> Vec<Effect> {
        let (Some(path), Some(e)) = (self.current_path(), self.current()) else { return vec![] };
        vec![Effect::Restore { path, example: e.name.clone() }]
    }

    /// The shell's answer to [`Effect::Restore`]: on success the visit says so until Strg+Z.
    pub fn on_restored(&mut self, res: Result<PathBuf, String>, file: PathBuf) {
        match res {
            Ok(backup) => {
                self.restored = Some((file, backup));
                self.can_restore = false;
            }
            Err(e) => {
                self.set_hint(&format!("Zurücksetzen nicht möglich: {e}"));
                self.restore_check = true;
            }
        }
    }

    /// Strg+Z after "von vorn": the backup goes back into the file.
    pub(super) fn undo_restart(&mut self) -> Vec<Effect> {
        match self.restored.clone() {
            Some((file, backup)) => vec![Effect::Undo { file, backup }],
            None => vec![],
        }
    }

    /// The shell's answer to [`Effect::Undo`].
    pub fn on_undone(&mut self, res: Result<(), String>) {
        match res {
            Ok(()) => {
                self.restored = None;
                self.restore_check = true;
            }
            Err(e) => self.set_hint(&format!("Zurückholen nicht möglich: {e}")),
        }
    }

    /// The file whose "von vorn" must be checked now (a visit or a change of the file, on a write
    /// task). The shell asks git and answers with [`App::set_can_restore`]. Not an effect: the
    /// check is a read, and the effects stay what the keys asked for.
    pub fn take_restore_check(&mut self) -> Option<PathBuf> {
        if !std::mem::take(&mut self.restore_check) {
            return None;
        }
        match self.current_path() {
            Some(path) if self.is_write() => Some(path),
            _ => {
                self.can_restore = false;
                None
            }
        }
    }

    /// Whether "von vorn" is offered for the file the shell last checked.
    pub fn set_can_restore(&mut self, offered: bool) {
        self.can_restore = offered;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::fake::FakeSource;
    use crate::content::fake::MemContent;
    use crate::session::fake::MemMarker;
    use crate::state::fake::MemStore;

    /// The effects without the background compiles that come with every visit.
    fn not_prebuild(v: Vec<Effect>) -> Vec<Effect> {
        v.into_iter().filter(|e| !matches!(e, Effect::Prebuild(_))).collect()
    }

    /// A write task: its `// soll:` comment asks for the output.
    const WRITE: &str = "#include <stdio.h>\nint main(void)\n{\n\tprintf(\"x\n\"); // soll: x\n}\n";

    fn app() -> App {
        let src = FakeSource::with(&[("04.06i_write", "p.c", WRITE)]);
        let day = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        App::new(Box::new(src), Box::new(MemContent::default()), Box::new(MemStore::default()), Box::new(MemMarker::default()), day).unwrap()
    }

    #[test]
    fn von_vorn_is_offered_only_when_the_shell_says_the_file_differs() {
        let mut app = app();
        let path = app.current_path().unwrap();
        assert_eq!(app.take_restore_check(), Some(path.clone()), "a visit asks git once");
        assert_eq!(app.take_restore_check(), None, "and not again until the file changes");
        assert!(!app.restart_offered(), "not known yet");
        app.set_can_restore(true);
        assert!(app.restart_offered());
        assert_eq!(not_prebuild(app.on_key(Key::Restart)), vec![Effect::Restore { path: path.clone(), example: "04.06i_write".into() }]);
    }

    #[test]
    fn after_von_vorn_strg_z_gives_the_text_back_and_the_visit_says_so() {
        let mut app = app();
        app.take_effects();
        let path = app.current_path().unwrap();
        app.set_can_restore(true);
        app.on_restored(Ok(PathBuf::from("/home/backup/p.c.1")), path.clone());
        assert!(app.restored.is_some(), "the footer shows zurückgesetzt");
        assert!(!app.restart_offered(), "the file is the course version now");
        assert_eq!(app.on_key(Key::Undo), vec![Effect::Undo { file: path, backup: PathBuf::from("/home/backup/p.c.1") }]);
        app.on_undone(Ok(()));
        assert!(app.restored.is_none());
    }

    #[test]
    fn a_failed_restore_says_why_and_changes_nothing() {
        let mut app = app();
        app.take_effects();
        app.set_can_restore(true);
        app.on_restored(Err("keine Kursfassung in git".into()), PathBuf::from("p.c"));
        assert!(app.restored.is_none());
        assert_eq!(app.hint.as_deref(), Some("Zurücksetzen nicht möglich: keine Kursfassung in git"));
    }

    #[test]
    fn a_new_visit_forgets_the_restore() {
        let mut app = app();
        app.take_effects();
        app.set_can_restore(true);
        app.on_restored(Ok(PathBuf::from("b")), PathBuf::from("p.c"));
        app.goto(0);
        assert!(app.restored.is_none());
    }
}
