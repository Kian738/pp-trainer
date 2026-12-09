//! Keys.

use super::*;

impl App {
    pub fn on_key(&mut self, key: Key) -> Vec<Effect> {
        let mut effects = self.handle_key(key);
        effects.extend(self.take_effects());
        effects
    }

    pub(super) fn handle_key(&mut self, key: Key) -> Vec<Effect> {
        self.notice = None;
        self.hint = None;
        self.settle_tip();
        if self.stdin_ask.is_some() {
            return self.on_ask_key(key);
        }
        if self.reader.is_some() {
            return self.on_reader_key(key);
        }
        if let Some(effects) = self.on_number_key(key) {
            return effects;
        }
        // A dragged number goes back with Strg+Z and with every key but the ones that only look.
        if self.variant.is_some() && (key == Key::Undo || !Self::keeps_variant(key)) {
            self.drop_variant();
            if key == Key::Undo {
                return vec![];
            }
        }
        // Shift+Enter means Enter everywhere but in the reader's search and the prediction field.
        let field = self.phase == Phase::Predict && !self.is_write() && !self.menu && self.list.is_none();
        let key = if key == Key::ShiftEnter && !field { Key::Enter } else { key };
        if self.menu {
            return self.on_menu_key(key);
        }
        if self.list.is_some() {
            return self.on_list_key(key);
        }
        match key {
            Key::Quit => return self.quit(),
            // A window too small to show a menu opens none (Strg+C still quits).
            Key::Menu | Key::List if self.metrics.borrow().too_small => {}
            Key::Menu => self.menu = true,
            Key::List if !self.examples.is_empty() => self.open_list(),
            Key::Pull => return vec![Effect::Pull],
            Key::Import => return self.start_import(),
            Key::Script if self.script.is_some() => self.open_reader(None),
            Key::Section if self.script.is_some() => {
                if let Some(num) = self.section_refs().into_iter().next() {
                    self.open_section(&num);
                }
            }
            Key::Tip if self.tip_available() => self.on_tip(),
            Key::Restart if self.restart_offered() => return self.restart(),
            Key::Restart if self.resets_prediction() => {
                self.goto(self.idx);
                self.set_hint("von vorn");
            }
            Key::Undo if self.restored.is_some() => return self.undo_restart(),
            Key::PageDown if !self.examples.is_empty() => {
                if self.idx + 1 < self.examples.len() {
                    self.goto(self.idx + 1);
                } else {
                    self.set_hint("Ende");
                }
            }
            Key::PageUp if !self.examples.is_empty() => self.previous(),
            Key::Figure if self.phase != Phase::Done => return self.on_figure(),
            Key::OpenFigure if self.phase != Phase::Done => return self.on_open_figure(),
            Key::Up => self.scroll_panel(true, 1),
            Key::Down => self.scroll_panel(false, 1),
            Key::PanelPageUp => self.scroll_panel(true, self.page()),
            Key::PanelPageDown => self.scroll_panel(false, self.page()),
            Key::TaskUp => self.scroll_task(true, 1),
            Key::TaskDown => self.scroll_task(false, 1),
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
            Key::Run if self.enter_edits() => return self.run(false),
            _ => return self.on_phase_key(key),
        }
        vec![]
    }

    /// While the list is open it takes every key: typing filters, Enter goes to the example,
    /// Esc empties the filter and then closes, Strg+L closes. Ctrl+C still quits.
    fn on_list_key(&mut self, key: Key) -> Vec<Effect> {
        let Some(list) = self.list.as_mut() else { return vec![] };
        let typed = |list: &mut crate::list::Overlay, f: &dyn Fn(&mut String)| {
            let mut s = list.filter.clone();
            f(&mut s);
            list.set_filter(s);
        };
        match key {
            Key::Quit => return self.quit(),
            Key::Menu if !list.filter.is_empty() => list.set_filter(String::new()),
            Key::Menu | Key::List => self.list = None,
            Key::Char(c) => typed(list, &|s| s.push(c)),
            Key::Backspace => typed(list, &|s| {
                s.pop();
            }),
            Key::DeleteWord => typed(list, &|s| {
                let keep = s.trim_end().rfind(' ').map_or(0, |i| i + 1);
                s.truncate(keep);
            }),
            Key::ClearLine => list.set_filter(String::new()),
            Key::Enter => {
                let Some(idx) = list.chosen() else { return vec![] };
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
    /// The editor at `line` of the current file (1-based). The hint answers before it comes up.
    pub(crate) fn edit_at(&mut self, line: usize) -> Vec<Effect> {
        self.auto_edit = false;
        match self.current_path() {
            Some(path) => {
                let file = self.file_name().unwrap_or("p.c").to_string();
                self.set_hint(&format!("öffnet {file} in VS Code …"));
                vec![Effect::Edit { path, line }]
            }
            None => vec![],
        }
    }

    /// The line of the first compiler error of the shown result, when it did not compile.
    pub fn first_error_line(&self) -> Option<usize> {
        // A build that must fail (05.04g): the error is the answer, not a place to go.
        if self.phase != Phase::Result || self.kind() == crate::kind::Kind::CompileError {
            return None;
        }
        let d = crate::ui::result::first_error(&self.result()?.outcome)?;
        // An error in a header (pp.h:9) is not a line of the file in the editor.
        let here = self.file_name().unwrap_or("p.c");
        (d.file.is_empty() || d.file == here).then_some(d.line)
    }

    fn edit(&mut self) -> Vec<Effect> {
        // This visit's automatic open must not follow: Enter before the probe answered opened twice.
        self.auto_edit = false;
        match self.current_path() {
            Some(path) => {
                // Enter must answer at once: the editor takes a moment to come up.
                let file = self.file_name().unwrap_or("p.c").to_string();
                self.set_hint(&format!("öffnet {file} in VS Code …"));
                vec![Effect::Edit { path, line: write_task::edit_line(&self.code) }]
            }
            None => vec![],
        }
    }

    /// Is Enter on this screen "open the editor" (a write task) rather than "run"?
    pub fn enter_edits(&self) -> bool {
        self.phase == Phase::Predict && self.is_write()
    }

    /// The example before this one in course order (← and Bild↑); nothing is recorded.
    pub(super) fn previous(&mut self) {
        if self.idx > 0 {
            self.goto(self.idx - 1);
        } else {
            self.set_hint("Anfang");
        }
    }

    /// Strg+R on a prediction: the visit starts over (his guess and the runs go).
    pub fn resets_prediction(&self) -> bool {
        !self.is_write()
            && matches!(self.phase, Phase::Predict | Phase::Result)
            && (!self.input.text.is_empty() || !self.results.is_empty())
    }

    /// The prediction field: how many lines the output has (its slots), at least one.
    pub fn slots(&self) -> usize {
        if self.is_write() {
            return 1;
        }
        self.reference().map_or(1, |r| r.lines().count().max(1))
    }

    /// Enter in the field goes to the next slot instead of running: the line he is on is the
    /// last one, it has text, and the output has more lines than he wrote.
    pub fn enter_breaks_line(&self) -> bool {
        let text = &self.input.text;
        let before: String = text.chars().take(self.input.cursor).collect();
        let on_last = !text.chars().skip(self.input.cursor).any(|c| c == '\n');
        let line = before.rsplit('\n').next().unwrap_or("");
        on_last && !line.trim().is_empty() && text.split('\n').count() < self.slots()
    }

    /// One key table: Enter is the phase's main action, → the next example (a skip when
    /// nothing was checked), ← the one before; in the prediction field the arrows move the
    /// cursor while there is text.
    fn on_phase_key(&mut self, key: Key) -> Vec<Effect> {
        let typing = self.phase == Phase::Predict && !self.is_write() && !self.input.text.is_empty();
        match key {
            Key::Right if !typing && matches!(self.phase, Phase::Predict) => return self.go_on(),
            Key::Left if !typing && matches!(self.phase, Phase::Predict | Phase::Result) => {
                self.previous();
                return vec![];
            }
            _ => {}
        }
        match self.phase {
            Phase::Done => {}
            Phase::Result => match key {
                // A written answer: he says whether he had it, and that moves on.
                Key::Enter if self.self_grades() => self.grade(crate::schedule::Mark::Done),
                Key::Right if self.self_grades() => self.grade(crate::schedule::Mark::Open),
                // A build that did not compile: Enter goes to the error; → still moves on.
                Key::Enter => match self.first_error_line() {
                    Some(line) => return self.edit_at(line),
                    None => self.weiter(),
                },
                Key::Right => self.weiter(),
                // Typing again starts a new prediction for an experiment (not for a write task).
                Key::Char(c) if !self.is_write() => {
                    self.drop_result();
                    self.input.clear();
                    self.input.insert(c);
                    self.phase = Phase::Predict;
                }
                Key::Backspace | Key::DeleteWord if !self.is_write() => {
                    self.drop_result();
                    self.phase = Phase::Predict;
                    self.input.end();
                }
                _ => {}
            },
            // The run is going: typing would change nothing it is compared to. "weiter" is kept
            // and applied the moment the result is in; "nochmal" waits for the result.
            Phase::Running => {
                // Only → is kept: a second Enter (double tap) must not skip the result he has
                // not seen yet.
                if key == Key::Right {
                    self.queued = true;
                }
            }
            Phase::Predict => match key {
                Key::Enter if self.enter_edits() => return self.edit(),
                Key::Enter | Key::ShiftEnter if self.is_write() => {}
                Key::Enter if self.enter_breaks_line() => self.input.insert('\n'),
                Key::ShiftEnter => self.input.insert('\n'),
                Key::Enter if self.kind() == crate::kind::Kind::Chain => return self.run_chain(),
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

    /// A new guess was started: the result of the old one no longer counts for this visit.
    fn drop_result(&mut self) {
        if self.kind() == crate::kind::Kind::Chain {
            self.results.clear();
        } else if let Some(f) = self.file_name().map(str::to_string) {
            self.results.remove(&f);
        }
    }

    /// → before a result: on to the next example; what was not checked counts as skipped.
    fn go_on(&mut self) -> Vec<Effect> {
        self.advance();
        vec![]
    }

    pub(super) fn quit(&mut self) -> Vec<Effect> {
        self.shutdown();
        vec![Effect::Quit]
    }
}
