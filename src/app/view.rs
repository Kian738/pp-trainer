//! What is on screen but not in the data: scroll positions, figures, the dim hints.

use super::*;

pub const VSCODE_TIP: &str = "Tipp: pp im VS-Code-Terminal starten";

impl App {
    pub(super) fn reset_scroll(&mut self) {
        self.task_off = None;
        self.result_off = 0;
        self.tip_jump = None;
        self.figure_cur = None;
    }

    pub(super) fn set_hint(&mut self, text: &str) {
        self.hint = Some(text.to_string());
    }

    /// ↑ ↓ and the wheel over the output pane: a line (or `page`) at a time. In the result phase
    /// the arrow keys scroll the output pane; before it, the task.
    pub(super) fn scroll_panel(&mut self, up: bool, lines: usize) {
        match self.phase {
            Phase::Result => {
                let max = self.metrics.borrow().result_max;
                // The pane may have grown since the offset was set: start from what is on screen.
                let at = self.result_off.min(max);
                self.result_off = if up { at.saturating_sub(lines) } else { (at + lines).min(max) };
            }
            Phase::Predict | Phase::Running => self.scroll_task(up, lines),
            Phase::Done => {}
        }
    }

    /// The task scrolls; its offset counts lines hidden below, so "up" raises it. Opens at its top.
    pub(super) fn scroll_task(&mut self, up: bool, lines: usize) {
        let m = self.metrics.borrow().clone();
        let at = self.task_off.unwrap_or(m.task_max).min(m.task_max.max(m.text_end_off));
        let to = if up { (at + lines).min(m.task_max.max(m.text_end_off)) } else { at.saturating_sub(lines) };
        self.task_off = Some(to);
    }

    /// Rows of the pane the arrow keys scroll.
    pub(super) fn page(&self) -> usize {
        let m = self.metrics.borrow();
        (if self.phase == Phase::Result { m.result_page } else { m.page }).max(1)
    }

    /// Alt+↑ ↓ and the wheel over the code.
    pub(super) fn scroll_code(&mut self, up: bool) {
        let last = self.metrics.borrow().code_max.unwrap_or_else(|| self.code.lines().count().saturating_sub(1));
        self.scroll = if up { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(last) };
    }

    /// The figures of the text on screen, in order: the `@fig` lines of the task and of the
    /// revealed Tipp stages. The `figures` list of the content file does not count; where the
    /// script puts a figure is where it is shown.
    pub fn figure_files(&self) -> Vec<String> {
        let Some(c) = &self.content else { return vec![] };
        let figs = |text: &str| -> Vec<String> {
            crate::markup::parse(text).into_iter().filter_map(|i| if let crate::markup::Block::Fig { file, .. } = i.block { Some(file) } else { None }).collect()
        };
        let mut out = figs(&c.task);
        for stage in self.tips_revealed() {
            if let crate::tips::Stage::Script(text) | crate::tips::Stage::Answer(text) = stage {
                out.extend(figs(&text));
            }
        }
        out
    }

    pub(super) fn figure_count(&self) -> usize {
        self.figure_files().len()
    }

    /// The folder the example's figure files are in.
    pub fn figure_dir(&self) -> Option<PathBuf> {
        self.content.as_ref()?;
        self.content_src.dir_of(&self.current()?.name)
    }

    pub fn figure_path(&self, i: usize) -> Option<PathBuf> {
        Some(self.figure_dir()?.join(self.figure_files().get(i)?))
    }

    /// Columns and rows a figure file takes within `max` (columns, rows); `None` without a
    /// graphics protocol, with no room, or when the file cannot be read.
    pub fn figure_size(&self, path: &std::path::Path, max: (u16, u16)) -> Option<(u16, u16)> {
        if !self.graphics || max.0 == 0 || max.1 == 0 {
            return None;
        }
        let px = (*self.fig_px.borrow_mut().entry(path.to_path_buf()).or_insert_with(|| crate::figures::image_px(path)))?;
        Some(crate::figures::fit_cells(px, self.cell, max))
    }

    /// Menu `a`. With a graphics protocol the figures are in the task: it scrolls to the next one
    /// and once more after the last opens it in the viewer. Without, it opens them in turn.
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

    /// Menu `b`: the figure `a` is at (the first one) in full size.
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
