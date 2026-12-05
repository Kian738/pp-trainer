//! Running a file, its outcome and grading.

use super::*;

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
        let Some(at) = self.pending.iter().position(|p| p.job.id == job.id) else { return };
        let done = self.pending[at].clone();
        self.pending.retain(|p| !(p.job.file == job.file && p.job.id <= job.id));
        let comparison = match &outcome.run {
            Some(r) if !done.prediction.is_empty() => Some(compare(&done.prediction, &r.stdout)),
            _ => None,
        };
        let shown = self.file_name() == Some(job.file.as_str());
        self.results.insert(
            job.file.clone(),
            FileResult { outcome, prediction: done.prediction, comparison, from_save: done.from_save },
        );
        self.marker.runs += 1;
        if shown {
            self.result_off = 0;
            if self.phase != Phase::Done && !self.pending.iter().any(|p| p.job.file == job.file) {
                self.phase = Phase::Result;
            }
        }
        self.touch();
        if self.phase == Phase::Result
            && let Some(g) = self.queued.take()
        {
            self.grade(g);
        }
    }

    /// The worker or the prebuilder died: nothing pending will ever answer.
    pub fn on_worker_lost(&mut self) {
        self.pending.clear();
        self.queued = None;
        self.error = Some("Fehler: Ausführung abgebrochen – Enter versucht es erneut".into());
        if self.phase == Phase::Running {
            self.phase = Phase::Predict;
        }
    }

    /// What Enter does on the result: gewusst unless his typed prediction was off.
    pub fn suggested(&self) -> Grade {
        if self.is_write() {
            return self.write_suggested();
        }
        match self.result().and_then(|r| r.comparison.as_ref()) {
            Some(c) if !c.exact() => Grade::Nochmal,
            _ => Grade::Gewusst,
        }
    }

    /// Write task: gewusst when the output matches the reference (or there is none to check
    /// against); nochmal when it differs or does not compile.
    fn write_suggested(&self) -> Grade {
        let Some(r) = self.result() else { return Grade::Gewusst };
        let Some(run) = r.outcome.run.as_ref().filter(|_| r.outcome.compiled()) else { return Grade::Nochmal };
        match write_task::check(self.reference().as_deref(), &run.stdout) {
            write_task::Check::Differs { .. } => Grade::Nochmal,
            _ => Grade::Gewusst,
        }
    }

    /// The next file of a multi-file example that has not run yet.
    pub fn next_unrun(&self) -> Option<usize> {
        let e = self.current()?;
        let n = e.files.len();
        (1..n).map(|k| (self.file + k) % n).find(|&f| !self.results.contains_key(&e.files[f]))
    }

    pub fn grade(&mut self, g: Grade) {
        let Some(name) = self.current().map(|e| e.name.clone()) else { return };
        let card = self.state.cards.get(&name).cloned().unwrap_or_default();
        self.state.cards.insert(name, schedule::grade(&card, g, self.today));
        self.marker.graded += 1;
        match schedule::next(&self.examples, &self.state.cards, self.today, Some(self.idx)) {
            Some(i) => self.goto(i),
            None => self.finish(),
        }
    }
}
