//! The official solution, after his own attempt. A write task's solution runs once per visit
//! (in a copy of the folder) and its output becomes the reference where the script printed
//! none; a written answer is graded by himself with two keys ("hatte ich" / "nicht ganz").

use super::*;
use crate::schedule::Mark;

/// Per visit: the solution's run and his own grade of a written answer.
#[derive(Debug, Default)]
pub struct Solution {
    pending: Option<u64>,
    outcome: Option<Outcome>,
    /// Runs started this visit: a run stopped before its end (a newer run of his was queued)
    /// is tried once more, a program that never ends is not.
    tries: u8,
    grade: Option<Mark>,
}

impl App {
    /// The solution's program for the file on screen. Only for examples of one file: the
    /// script's solution listing is that file.
    pub fn solution_code(&self) -> Option<&str> {
        let one_file = self.current().is_some_and(|e| e.files.len() == 1);
        self.content.as_ref()?.solution.as_deref().filter(|s| one_file && !s.trim().is_empty())
    }

    /// His code is the solution's, apart from whitespace (he typed it or copied it).
    pub fn code_is_solution(&self) -> bool {
        let squeeze = |s: &str| s.split_whitespace().collect::<String>();
        self.solution_code().is_some_and(|s| squeeze(s) == squeeze(&self.code))
    }

    /// What the solution printed, once it built and ran to its end.
    pub fn solution_output(&self) -> Option<&str> {
        let o = self.sol.outcome.as_ref().filter(|o| o.compiled())?;
        o.run.as_ref().filter(|r| r.code.is_some()).map(|r| r.stdout.as_str())
    }

    /// The solution is running for the reference: the verdict comes when it is done.
    pub fn solution_pending(&self) -> bool {
        self.sol.pending.is_some()
    }

    /// Is the reference on screen the solution's output (not a `soll:` comment or the script's)?
    pub fn reference_is_solution(&self) -> bool {
        self.material_reference().is_none() && self.solution_output().is_some()
    }

    /// After his first result of a write task: run the solution, when nothing else says what
    /// the output must be. Only once nothing of his is queued: the worker stops a running
    /// program as soon as another job waits. Again only if it was stopped before its end.
    pub(super) fn solution_run(&mut self) -> Vec<Effect> {
        let finished = self.sol.tries >= 2 || self.sol.outcome.as_ref().is_some_and(|o| !o.compiled() || o.run.as_ref().is_some_and(|r| r.code.is_some()));
        if self.phase != Phase::Result
            || !self.pending.is_empty()
            || self.variant.as_ref().is_some_and(|v| v.running())
            || self.sol.pending.is_some()
            || finished
            || self.kind() != crate::kind::Kind::Write
            || self.material_reference().is_some()
        {
            return vec![];
        }
        let (Some(e), Some(f), Some(code)) = (self.current(), self.file_name(), self.solution_code()) else { return vec![] };
        let id = self.next_id + 1;
        let job = Job { id, example: e.name.clone(), file: f.to_string(), path: self.src.path(&e.name, f), stdin: self.input_for(&e.name), args: self.args_for() };
        let code = code.to_string();
        self.next_id = id;
        self.sol.pending = Some(id);
        self.sol.tries += 1;
        vec![Effect::RunSolution { job, code }]
    }

    /// Takes the outcome if it is the solution's run (never a result of his); else gives it back.
    pub(super) fn take_solution_outcome(&mut self, job: &Job, outcome: Outcome) -> Option<Outcome> {
        if self.sol.pending != Some(job.id) {
            return Some(outcome);
        }
        self.sol.pending = None;
        self.sol.outcome = Some(outcome);
        None
    }

    /// A question with a written answer, after his attempt: he says whether he had it.
    pub fn self_grades(&self) -> bool {
        self.phase == Phase::Result
            && !self.is_write()
            && self.first_error_line().is_none()
            && self.content.as_ref().is_some_and(|c| !c.answer.trim().is_empty())
    }

    /// His own grade, if he gave one this visit.
    pub(super) fn own_grade(&self) -> Option<Mark> {
        self.sol.grade
    }

    /// "hatte ich" (done) or "nicht ganz" (open), then on to the next.
    pub(super) fn grade(&mut self, mark: Mark) {
        self.sol.grade = Some(mark);
        self.weiter();
    }
}
