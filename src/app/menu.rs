//! The Esc menu: everything rare in one place. Letters work only while it is open (no text
//! field is focused there); every row is also a button, so a click does what its letter does.

use super::*;

/// One row of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub letter: char,
    pub text: &'static str,
    /// What the row does: the same key the rest of the app already handles.
    pub key: Key,
    /// Dim, after the text: "3 neue", "keine neuen".
    pub status: Option<String>,
}

impl App {
    /// The actions that make sense right now, in the order they are shown.
    pub fn menu_items(&self) -> Vec<MenuItem> {
        let live = self.phase != Phase::Done;
        let figures = if live { self.figure_count() } else { 0 };
        let mut v = Vec::new();
        let mut add = |letter, text, key, status| v.push(MenuItem { letter, text, key, status });
        if !self.examples.is_empty() {
            add('l', "Liste aller Beispiele", Key::List, None);
        }
        if self.script.is_some() {
            add('s', "Skript lesen", Key::Script, None);
        }
        if let Some(num) = self.script.as_ref().and(self.section_refs().into_iter().next()) {
            add('g', "Abschnitt im Skript", Key::Section, Some(num));
        }
        if live && self.current_path().is_some() {
            add('e', "Datei in VS Code öffnen", Key::Open, None);
        }
        // A file that is already complete (or that he wants to try as it is): no save needed.
        if self.enter_edits() {
            add('x', "Datei so ausführen", Key::Run, None);
        }
        if self.tip_available() {
            add('t', "Tipp", Key::Tip, None);
        }
        if figures > 0 {
            add('b', "Abbildung öffnen", Key::OpenFigure, None);
        }
        if figures > 1 {
            add('a', "nächste Abbildung", Key::Figure, None);
        }
        let news = match (self.repo.news, self.repo.checked) {
            (0, true) => Some("keine neuen".to_string()),
            (0, false) => None,
            (n, _) => Some(format!("{n} neue")),
        };
        add('h', "Neue Beispiele holen", Key::Pull, news);
        if self.import.available {
            add('i', "Skript importieren", Key::Import, self.import.running.then(|| "läuft".to_string()));
        }
        if self.restart_offered() {
            add('r', "Von vorn", Key::Restart, None);
        }
        if self.restored.is_some() {
            add('z', "Zurückholen", Key::Undo, None);
        }
        add('q', "Beenden", Key::Quit, None);
        v
    }

    /// A key while the menu is open: Esc closes it, a letter or a click on a row does its
    /// action (and closes the menu), everything else is ignored.
    pub(super) fn on_menu_key(&mut self, key: Key) -> Vec<Effect> {
        let items = self.menu_items();
        let action = match key {
            Key::Menu => {
                self.menu = false;
                return vec![];
            }
            Key::Quit => Some(Key::Quit),
            Key::Char(c) => items.iter().find(|i| i.letter == c.to_ascii_lowercase()).map(|i| i.key),
            k => items.iter().find(|i| i.key == k).map(|i| i.key),
        };
        let Some(action) = action else { return vec![] };
        self.menu = false;
        self.handle_key(action)
    }
}
