//! Menu `i`: the script import. The shell runs `pp-import`; its answer reloads the script and the
//! task text without a restart.

use super::*;

impl App {
    /// Starts the import unless one is running (a second press only says so).
    pub(super) fn start_import(&mut self) -> Vec<Effect> {
        if !self.import.available {
            return vec![];
        }
        if self.import.running {
            self.set_hint("Import läuft schon");
            return vec![];
        }
        self.import.running = true;
        self.import.answer = None;
        vec![Effect::Import]
    }

    /// The importer's answer. A good import reads the script and the current task again.
    pub(super) fn on_imported(&mut self, res: Result<String, String>) {
        self.import.running = false;
        if res.is_ok() {
            // The reader keeps its own positions in the script it opened with; it gets the new
            // one when it is opened next.
            if self.reader.is_none() {
                self.script = self.content_src.script().map(|(text, dir)| crate::reader::Script { items: crate::markup::parse(&text), dir });
            }
            if self.phase != Phase::Done {
                self.load_content();
            }
        }
        self.import.answer = Some(res);
    }

    /// The shell found `pp-import`: the menu offers it.
    pub fn set_importer(&mut self, found: bool) {
        self.import.available = found;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::course::RepoMsg;

    #[test]
    fn the_menu_offers_the_import_only_when_the_importer_is_there() {
        let mut r = rig();
        assert!(!r.app.menu_items().iter().any(|i| i.key == Key::Import));
        r.app.set_importer(true);
        let row = r.app.menu_items().into_iter().find(|i| i.key == Key::Import).unwrap();
        assert_eq!((row.letter, row.status), ('i', None));
    }

    #[test]
    fn i_starts_one_import_and_the_row_says_it_runs() {
        let mut r = rig();
        r.app.set_importer(true);
        r.app.on_key(Key::Menu);
        assert!(r.app.on_key(Key::Char('i')).contains(&Effect::Import));
        assert!(!r.app.menu);
        let row = r.app.menu_items().into_iter().find(|i| i.key == Key::Import).unwrap();
        assert_eq!(row.status.as_deref(), Some("läuft"));
        assert!(!r.app.on_key(Key::Import).contains(&Effect::Import), "no second run while one is going");
    }

    #[test]
    fn a_good_import_loads_the_script_without_a_restart() {
        let mut r = rig();
        r.app.set_importer(true);
        assert!(r.app.script.is_none());
        r.app.on_key(Key::Import);
        r.content.put_script("# 4 Kapitel");
        r.app.on_repo(RepoMsg::Imported(Ok("Skript importiert: 87 Aufgaben aus PP-Skripte.".into())));
        assert!(r.app.script.is_some() && !r.app.import.running);
        assert_eq!(r.app.import.answer, Some(Ok("Skript importiert: 87 Aufgaben aus PP-Skripte.".into())));
    }

    #[test]
    fn a_failed_import_changes_nothing_and_says_why() {
        let mut r = rig();
        r.app.set_importer(true);
        r.app.on_key(Key::Import);
        r.content.put_script("# 4 Kapitel");
        r.app.on_repo(RepoMsg::Imported(Err("Keine Skript-PDFs gefunden".into())));
        assert!(r.app.script.is_none(), "a failed import leaves what was there");
        assert_eq!(r.app.import.answer, Some(Err("Keine Skript-PDFs gefunden".into())));
        assert!(!r.app.import.running, "it can be tried again");
    }

    #[test]
    fn the_answer_is_gone_with_the_next_example() {
        let mut r = rig();
        r.app.set_importer(true);
        r.app.on_key(Key::Import);
        r.app.on_repo(RepoMsg::Imported(Ok("Skript importiert".into())));
        r.app.on_key(Key::PageDown);
        assert_eq!(r.app.import.answer, None);
    }
}
