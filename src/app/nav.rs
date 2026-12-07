//! Watcher changes and list reloads.

use super::*;

impl App {
    /// Saved or new files from the watcher, already batched. A save in the example on screen
    /// reruns it; a save in another example jumps there (he is working in VS Code);
    /// many files at once (git pull) only reload the list.
    pub fn on_changes(&mut self, changes: &[Change], structure: bool) -> Vec<Effect> {
        let mut effects = self.handle_changes(changes, structure);
        effects.extend(self.take_effects());
        effects
    }

    /// A result of the background git work (see `crate::course`). A good pull clears the
    /// "neue Beispiele" count and reloads the list; a refused one stays in the header.
    pub fn on_repo(&mut self, msg: crate::course::RepoMsg) {
        use crate::course::RepoMsg;
        match msg {
            RepoMsg::News(n) => {
                self.repo.news = n.unwrap_or(0);
                self.repo.checked = n.is_some();
            }
            RepoMsg::Pulled(Ok(report)) => {
                self.repo.news = 0;
                self.repo.checked = true;
                self.repo.message = None;
                self.rescan();
                // After the rescan: a jump to another example would clear it again.
                self.repo.done = Some(report.message());
            }
            RepoMsg::Pulled(Err(m)) => self.repo.message = Some(m),
            RepoMsg::Imported(res) => self.on_imported(res),
        }
    }

    fn handle_changes(&mut self, changes: &[Change], structure: bool) -> Vec<Effect> {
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
        self.restore_check = true;
        self.load_code();
        self.load_content();
        self.run(true)
    }

    /// Reloads the example list (after `git pull`), keeping the example on screen.
    pub fn rescan(&mut self) {
        let Ok(list) = catalog::scan(self.src.as_ref()) else { return };
        let known: Vec<String> = self.examples.iter().map(|e| e.name.clone()).collect();
        let name = (self.phase != Phase::Done).then(|| self.current().map(|e| e.name.clone())).flatten();
        let file = self.file_name().map(str::to_string);
        self.examples = list;
        // New folders are announced in the header until he pages to them.
        for e in &self.examples {
            if !known.contains(&e.name) && name.as_deref() != Some(e.name.as_str()) && !self.pending_new.contains(&e.name) {
                self.pending_new.push(e.name.clone());
            }
        }
        let names: Vec<String> = self.examples.iter().map(|e| e.name.clone()).collect();
        self.pending_new.retain(|n| names.contains(n));
        match name.as_deref().and_then(|n| self.position(n)) {
            Some(i) => {
                self.idx = i;
                self.file = file.and_then(|f| self.examples[i].files.iter().position(|x| *x == f)).unwrap_or(0);
                self.load_code();
                self.load_content();
            }
            None if self.phase == Phase::Done => {
                if let Some(i) = schedule::next(&self.examples, &self.state.cards, None) {
                    self.goto(i);
                }
            }
            None => {
                self.goto(self.idx);
                self.set_hint("Beispiel entfernt");
            }
        }
    }
}
