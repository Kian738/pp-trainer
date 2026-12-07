//! The Tipp of a write task: one more stage per request (see `tips`). The state lives for one
//! visit; a new example starts without any.

use super::*;
use crate::tips::{self, Stage};

impl App {
    /// The stages that exist for the example on screen; none for a task that is predicted.
    pub fn tip_stages(&self) -> Vec<Stage> {
        if !self.is_write() {
            return Vec::new();
        }
        let expected = self.file_name().and_then(|f| self.content.as_ref()?.expected.get(f)).map(String::as_str);
        tips::stages(&self.code, expected, self.content.as_ref().map_or("", |c| c.explain.as_str()))
    }

    /// The stages already revealed, in order.
    /// After a run the script's explanation is shown too, as the last stage, whether he asked
    /// for a Tipp or not: it belongs next to the task, not under the output.
    pub fn tips_revealed(&self) -> Vec<Stage> {
        let mut v = self.tip_stages();
        v.truncate(self.tips_shown);
        if self.phase == Phase::Result
            && !v.iter().any(|s| matches!(s, Stage::Script(_)))
            && let Some(c) = self.content.as_ref().filter(|c| !c.explain.trim().is_empty())
        {
            v.push(Stage::Script(c.explain.clone()));
        }
        // The official answer comes after his own attempt, below the script's explanation.
        if self.phase == Phase::Result
            && let Some(c) = self.content.as_ref().filter(|c| !c.answer.trim().is_empty())
        {
            v.push(Stage::Answer(c.answer.trim_end().to_string()));
        }
        v
    }

    /// `Tipp 1 von 2 ›` while a stage remains.
    pub fn tip_row(&self) -> Option<String> {
        if self.phase == Phase::Result {
            return None;
        }
        tips::row_text(self.tips_shown, self.tip_stages().len())
    }

    /// A stage remains and the task is on screen: the key, the click and the menu entry act.
    pub fn tip_available(&self) -> bool {
        matches!(self.phase, Phase::Predict | Phase::Running) && self.tip_row().is_some()
    }

    /// Reveals the next stage and has the panel scroll to its top.
    pub(super) fn on_tip(&mut self) {
        if !self.tip_available() {
            return;
        }
        self.tip_jump = Some(self.tips_shown);
        self.metrics.borrow_mut().tip_off = None;
        self.tips_shown += 1;
    }

    /// The first result of an example scrolls the panel to the script's explanation, once: later
    /// runs leave the panel where he has it.
    pub(super) fn show_explanation(&mut self) {
        if self.explained || self.phase != Phase::Result {
            return;
        }
        let stages = self.tips_revealed();
        // The first of what the result revealed (the explanation, else the answer); an
        // explanation he already opened as a Tipp is shown again when nothing new came.
        let fresh = (self.tips_shown..stages.len()).find(|&i| matches!(stages[i], Stage::Script(_) | Stage::Answer(_)));
        let again = matches!(stages.last(), Some(Stage::Script(_))).then(|| stages.len() - 1);
        if let Some(at) = fresh.or(again) {
            self.explained = true;
            self.tip_jump = Some(at);
            self.metrics.borrow_mut().tip_off = None;
        }
    }

    /// The frame that showed the new stage measured where the panel must scroll to; from the
    /// next event on that is the scroll position like any other.
    pub(super) fn settle_tip(&mut self) {
        if self.tip_jump.take().is_some()
            && let Some(off) = self.metrics.borrow_mut().tip_off.take()
        {
            self.task_off = Some(off);
        }
    }
}
