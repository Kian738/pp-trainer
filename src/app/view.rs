//! What is on screen but not in the data: scroll positions, figures, the dim hints.

use super::*;

pub const VSCODE_TIP: &str = "Tipp: pp im Terminal von VS Code starten – dann bleibt alles in einem Fenster.";

impl App {
    pub(super) fn reset_scroll(&mut self) {
        self.task_off = None;
        self.result_off = 0;
        self.figure_cur = None;
    }

    pub(super) fn set_hint(&mut self, text: &str) {
        self.hint = Some(text.to_string());
    }

    /// ↑ ↓ and the wheel over the panel: a line (or `page`) at a time. The result is anchored at
    /// its top, the task at its bottom, so "up" means the opposite for the two.
    pub(super) fn scroll_panel(&mut self, up: bool, lines: usize) {
        let m = self.metrics.borrow().clone();
        match self.phase {
            Phase::Result => {
                self.result_off =
                    if up { self.result_off.saturating_sub(lines) } else { (self.result_off + lines).min(m.result_max) };
            }
            Phase::Predict | Phase::Running => {
                let at = self.task_off.unwrap_or(m.text_end_off).min(m.task_max.max(m.text_end_off));
                let to = if up { (at + lines).min(m.task_max.max(m.text_end_off)) } else { at.saturating_sub(lines) };
                self.task_off = Some(to);
            }
            Phase::Done => {}
        }
    }

    pub(super) fn page(&self) -> usize {
        self.metrics.borrow().page.max(1)
    }

    /// Alt+↑ ↓ and the wheel over the code.
    pub(super) fn scroll_code(&mut self, up: bool) {
        let last = self.metrics.borrow().code_max.unwrap_or_else(|| self.code.lines().count().saturating_sub(1));
        self.scroll = if up { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(last) };
    }

    fn figure_count(&self) -> usize {
        self.content.as_ref().map_or(0, |c| c.figures.len())
    }

    pub fn figure_path(&self, i: usize) -> Option<PathBuf> {
        let c = self.content.as_ref()?;
        let dir = self.content_src.dir_of(&self.current()?.name)?;
        Some(dir.join(&c.figures.get(i)?.file))
    }

    /// F2. With a graphics protocol the figures are in the task: F2 scrolls to the next one and
    /// a further F2 after the last opens it in the viewer. Without, F2 opens them in turn.
    pub(super) fn on_figure(&mut self) -> Vec<Effect> {
        let n = self.figure_count();
        if n == 0 {
            self.set_hint("keine Abbildung");
            return vec![];
        }
        if self.graphics && matches!(self.phase, Phase::Predict | Phase::Running) {
            let next = self.figure_cur.map_or(0, |c| c + 1);
            if next >= n {
                return self.open_figure(n - 1);
            }
            self.figure_cur = Some(next);
            self.task_off = Some(self.metrics.borrow().figures.get(next).copied().unwrap_or(0));
            return vec![];
        }
        let i = self.figure_next % n;
        self.figure_next = i + 1;
        self.open_figure(i)
    }

    /// Shift+F2: the figure F2 is at (the first one) in full size.
    pub(super) fn on_open_figure(&mut self) -> Vec<Effect> {
        let n = self.figure_count();
        if n == 0 {
            self.set_hint("keine Abbildung");
            return vec![];
        }
        let i = self.figure_cur.unwrap_or(0).min(n - 1);
        self.open_figure(i)
    }

    fn open_figure(&self, i: usize) -> Vec<Effect> {
        self.figure_path(i).map(Effect::Open).into_iter().collect()
    }

    /// Once the `code` probe is done: tell him once that VS Code's terminal keeps pp and the
    /// editor in one window.
    pub fn offer_vscode_tip(&mut self, in_vscode: bool, code_found: bool) {
        if in_vscode || !code_found || self.state.vscode_tip {
            return;
        }
        self.state.vscode_tip = true;
        let _ = self.store.save(&self.state);
        self.set_hint(VSCODE_TIP);
    }
}
