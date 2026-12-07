//! Running a file, its outcome and moving on (weiter / nochmal).

use super::*;
use crate::schedule::Mark;

impl App {
    pub(super) fn run(&mut self, from_save: bool) -> Vec<Effect> {
        let (Some(e), Some(f)) = (self.current(), self.file_name()) else { return vec![] };
        let id = self.next_id + 1;
        let job = Job { id, example: e.name.clone(), file: f.to_string(), path: self.src.path(&e.name, f) };
        self.next_id = id;
        self.notice = from_save.then(|| format!("{} gespeichert", job.file));
        self.error = None;
        let prediction = self.input.text.trim().to_string();
        self.pending.push(Pending { job: job.clone(), from_save, prediction });
        self.phase = Phase::Running;
        vec![Effect::Run(job)]
    }

    /// A run finished. Counts only while its job is pending: leaving the example drops all
    /// pending runs, and a newer run of the same file replaces older ones.
    pub fn on_outcome(&mut self, job: &Job, outcome: Outcome) {
        // A "what if" run only shows; it is never a result (no grade, no card, no run count).
        if self.variant.as_ref().is_some_and(|v| v.is_pending(job.id)) {
            self.on_variant_outcome(outcome);
            return;
        }
        let Some(outcome) = self.take_solution_outcome(job, outcome) else { return };
        let Some(at) = self.pending.iter().position(|p| p.job.id == job.id) else { return };
        let done = self.pending[at].clone();
        self.pending.retain(|p| !(p.job.file == job.file && p.job.id <= job.id));
        let comparison = match &outcome.run {
            Some(r) if !done.prediction.is_empty() => Some(compare(&done.prediction, &r.stdout)),
            _ => None,
        };
        self.note_exit(&outcome);
        let chain = self.kind() == crate::kind::Kind::Chain;
        let mut shown = self.file_name() == Some(job.file.as_str());
        self.results.insert(
            job.file.clone(),
            FileResult { outcome, prediction: done.prediction, comparison, from_save: done.from_save },
        );
        self.marker.runs += 1;
        // A chain shows its result once it ended, whichever program ended it.
        if chain {
            shown = self.chain_settle();
        }
        if shown {
            self.result_off = 0;
            if self.phase != Phase::Done && !self.pending.iter().any(|p| p.job.file == job.file) {
                self.phase = Phase::Result;
                self.show_explanation();
            }
        }
        self.touch();
        if self.phase == Phase::Result && self.queued {
            self.queued = false;
            self.weiter();
        }
    }

    /// The worker or the prebuilder died: nothing pending will ever answer.
    pub fn on_worker_lost(&mut self) {
        self.pending.clear();
        self.queued = false;
        self.error = Some("Fehler: Ausführung abgebrochen – Enter versucht es erneut".into());
        if self.phase == Phase::Running {
            self.phase = Phase::Predict;
        }
    }

    /// How the result ends the example: done unless his typed prediction was off; skipped
    /// when nothing was checked (no run, no answer). His code equal to the solution is done.
    pub fn suggested(&self) -> Mark {
        if let Some(own) = self.own_grade() {
            return own;
        }
        if self.is_write() && self.code_is_solution() {
            return Mark::Done;
        }
        if self.result().is_none() {
            return Mark::Skipped;
        }
        if let Some(mark) = self.kind_suggested() {
            return mark;
        }
        if self.is_write() {
            return self.write_suggested();
        }
        match self.result().and_then(|r| r.comparison.as_ref()) {
            Some(c) if !c.exact() => Mark::Open,
            _ => Mark::Done,
        }
    }

    /// Write task: done when the output matches the reference (or there is none to check
    /// against); open when it differs or does not compile.
    fn write_suggested(&self) -> Mark {
        let Some(r) = self.result() else { return Mark::Skipped };
        let Some(run) = r.outcome.run.as_ref().filter(|_| r.outcome.compiled()) else { return Mark::Open };
        match write_task::check(self.reference().as_deref(), &run.stdout) {
            write_task::Check::Differs { .. } => Mark::Open,
            _ => Mark::Done,
        }
    }

    /// Does the result on screen match (the green "weiter")?
    pub fn matched(&self) -> bool {
        self.suggested() == Mark::Done
    }

    /// The next file of a multi-file example that has not run yet.
    pub fn next_unrun(&self) -> Option<usize> {
        let e = self.current()?;
        let n = e.files.len();
        (1..n).map(|k| (self.file + k) % n).find(|&f| !self.results.contains_key(&e.files[f]))
    }

    /// "weiter": the next file that has not run yet, else the example is recorded and the next
    /// one comes.
    pub fn weiter(&mut self) {
        // A chain ran what `&&` runs: the programs after the one that failed never run.
        if self.chain_result().is_some() {
            return self.advance();
        }
        match self.next_unrun() {
            Some(f) => self.select_file(f),
            None => self.advance(),
        }
    }

    /// Records the example (done or open, by the result) and goes to the next one.
    pub fn advance(&mut self) {
        let Some(name) = self.current().map(|e| e.name.clone()) else { return };
        let card = self.state.cards.get(&name).cloned().unwrap_or_default();
        self.state.cards.insert(name, schedule::record(&card, self.suggested(), self.today));
        self.marker.graded += 1;
        match schedule::next(&self.examples, &self.state.cards, Some(self.idx)) {
            Some(i) => self.goto(i),
            None => self.finish(),
        }
    }

    /// "nochmal" (predict tasks): back to the question of the same example, the prediction
    /// cleared. The result stays until the new run replaces it.
    pub fn nochmal(&mut self) {
        if self.is_write() {
            return;
        }
        self.input.clear();
        self.phase = Phase::Predict;
        // The output leaves the panel: show the task like a fresh visit (its end, the question).
        self.reset_scroll();
    }
}
