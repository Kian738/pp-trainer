//! Keys.

use super::*;

impl App {
    pub fn on_key(&mut self, key: Key) -> Vec<Effect> {
        let mut effects = self.handle_key(key);
        effects.extend(self.take_effects());
        effects
    }

    fn handle_key(&mut self, key: Key) -> Vec<Effect> {
        self.notice = None;
        self.hint = None;
        if self.help {
            // Any key closes it, Esc included; only the next Esc quits.
            self.help = false;
            return vec![];
        }
        if self.list.is_some() {
            return self.on_list_key(key);
        }
        match key {
            Key::Quit => return self.quit(),
            Key::Help => self.help = true,
            Key::List if !self.examples.is_empty() => self.open_list(),
            Key::Pull => return vec![Effect::Pull],
            Key::Restart if self.restart_offered() => return self.restart(),
            Key::Undo if self.restored.is_some() => return self.undo_restart(),
            Key::PageDown if !self.examples.is_empty() => {
                if self.idx + 1 < self.examples.len() {
                    self.goto(self.idx + 1);
                } else {
                    self.set_hint("Ende");
                }
            }
            Key::PageUp if !self.examples.is_empty() => {
                if self.idx > 0 {
                    self.goto(self.idx - 1);
                } else {
                    self.set_hint("Anfang");
                }
            }
            Key::Figure if self.phase != Phase::Done => return self.on_figure(),
            Key::OpenFigure if self.phase != Phase::Done => return self.on_open_figure(),
            Key::Up => self.scroll_panel(true, 1),
            Key::Down => self.scroll_panel(false, 1),
            Key::PanelPageUp => self.scroll_panel(true, self.page()),
            Key::PanelPageDown => self.scroll_panel(false, self.page()),
            Key::CodeUp => self.scroll_code(true),
            Key::CodeDown => self.scroll_code(false),
            Key::Tab | Key::BackTab if self.phase != Phase::Done => {
                let n = self.current().map_or(1, |e| e.files.len());
                if n > 1 {
                    let f = if key == Key::Tab { (self.file + 1) % n } else { (self.file + n - 1) % n };
                    self.select_file(f);
                }
            }
            Key::Open if self.phase != Phase::Done => return self.edit(),
            _ => return self.on_phase_key(key),
        }
        vec![]
    }

    /// While the list is open it takes every key: Enter goes to the example, Esc or Strg+L
    /// closes it (Esc does not quit from there).
    fn on_list_key(&mut self, key: Key) -> Vec<Effect> {
        let Some(list) = self.list.as_mut() else { return vec![] };
        match key {
            Key::Quit | Key::List => self.list = None,
            Key::Enter => {
                let idx = list.selected();
                self.list = None;
                self.goto(idx);
                return self.take_effects();
            }
            Key::Up => list.step(-1),
            Key::Down => list.step(1),
            Key::PageUp => list.page(-1),
            Key::PageDown => list.page(1),
            Key::Home => list.edge(false),
            Key::End => list.edge(true),
            _ => {}
        }
        vec![]
    }

    /// The file in the editor, at the gap if it has one.
    fn edit(&self) -> Vec<Effect> {
        match self.current_path() {
            Some(path) => vec![Effect::Edit { path, line: write_task::edit_line(&self.code) }],
            None => vec![],
        }
    }

    /// Is Enter on this screen "open the editor" (a write task) rather than "run"?
    pub fn enter_edits(&self) -> bool {
        self.phase == Phase::Predict && self.is_write()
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
                Key::Char('l') => self.open_list(),
                // Typing again starts a new prediction for an experiment (not for a write task).
                Key::Char(c) if !self.is_write() => {
                    self.input.clear();
                    self.input.insert(c);
                    self.phase = Phase::Predict;
                }
                Key::Backspace | Key::DeleteWord if !self.is_write() => {
                    self.phase = Phase::Predict;
                    self.input.end();
                }
                _ => {}
            },
            // The run is going: typing would change nothing it is compared to. A grade key is
            // kept and applied the moment the result is in.
            Phase::Running => match key {
                Key::Char('g') | Key::Right => self.queued = Some(Grade::Gewusst),
                Key::Char('n') | Key::Left => self.queued = Some(Grade::Nochmal),
                _ => {}
            },
            Phase::Predict => match key {
                Key::Enter if self.enter_edits() => return self.edit(),
                Key::Enter => return self.run(false),
                // A write task has no prediction field: he writes in the editor.
                _ if self.is_write() => {}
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
}
