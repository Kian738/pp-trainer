//! The flows that depend on the example's kind (see `crate::kind`): exit codes seen, the `&&`
//! chain run program by program, a build that must fail, values for Moodle.

use super::*;
use crate::exec::Ran;
use crate::kind::{self, Kind};
use crate::schedule::Mark;

/// Per visit: what the kind's check has seen so far.
#[derive(Debug, Default)]
pub struct Visit {
    /// Exit codes of his runs, in the order they came, without repeats.
    pub exits: Vec<i32>,
    /// The whole chain's result, once it ended: shown and graded in place of one file's.
    pub chain: Option<FileResult>,
    /// The `Compiler` section shows every warning, not only the first.
    pub compiler_open: bool,
}

impl App {
    /// What the example on screen asks him to do.
    pub fn kind(&self) -> Kind {
        let code = self.course_code.as_deref().unwrap_or(&self.code);
        let files = self.current().map_or(1, |e| e.files.len());
        kind::kind(code, files, self.content.as_ref())
    }

    /// The `Compiler` section of the result shows every warning.
    pub fn compiler_open(&self) -> bool {
        self.visit.compiler_open
    }

    /// A click on the `Compiler` row: all warnings, or the first only.
    pub fn toggle_compiler(&mut self) {
        self.visit.compiler_open = !self.visit.compiler_open;
    }

    /// The exit codes he has seen this visit.
    pub fn exits_seen(&self) -> &[i32] {
        &self.visit.exits
    }

    /// How the kinds with their own check end the example; `None` for the others.
    pub(super) fn kind_suggested(&self) -> Option<Mark> {
        let r = self.result()?;
        let mark = |ok: bool| if ok { Mark::Done } else { Mark::Open };
        match self.kind() {
            Kind::ExitCode(want) => {
                let seen = &self.visit.exits;
                Some(mark(if want.is_empty() { !seen.is_empty() } else { want.iter().all(|c| seen.contains(c)) }))
            }
            Kind::CompileError => Some(mark(!r.outcome.compiled() && r.outcome.problem.is_none())),
            Kind::Measure => Some(mark(r.outcome.compiled() && r.outcome.run.is_some())),
            _ => None,
        }
    }

    /// Notes the exit code of a run of his.
    pub(super) fn note_exit(&mut self, outcome: &Outcome) {
        if let Some(c) = outcome.run.as_ref().filter(|_| outcome.compiled()).and_then(|r| r.code)
            && !self.visit.exits.contains(&c)
        {
            self.visit.exits.push(c);
        }
    }

    /// `./p1 && ./p2 && …`: the first program runs now, each next one once the one before
    /// ended with 0 (see `chain_next`). The worker stops a program when another job waits, so
    /// they never run at the same time.
    pub(super) fn run_chain(&mut self) -> Vec<Effect> {
        self.results.clear();
        self.visit.chain = None;
        self.error = None;
        self.notice = None;
        let prediction = self.input.text.trim().to_string();
        let fx = self.chain_job(0, prediction);
        if !fx.is_empty() {
            self.phase = Phase::Running;
        }
        fx
    }

    fn chain_job(&mut self, file: usize, prediction: String) -> Vec<Effect> {
        let Some(e) = self.current() else { return vec![] };
        let Some(f) = e.files.get(file) else { return vec![] };
        let job = Job { id: self.next_id + 1, example: e.name.clone(), file: f.clone(), path: self.src.path(&e.name, f), stdin: None, args: vec![] };
        self.next_id = job.id;
        self.pending.push(Pending { job: job.clone(), from_save: false, prediction });
        vec![Effect::Run(job)]
    }

    /// The next program of a running chain, once the one before ended with 0.
    pub(super) fn chain_next(&mut self) -> Vec<Effect> {
        if self.phase != Phase::Running || !self.pending.is_empty() || self.visit.chain.is_some() || self.kind() != Kind::Chain {
            return vec![];
        }
        let Some(e) = self.current() else { return vec![] };
        let Some(next) = e.files.iter().position(|f| !self.results.contains_key(f)) else { return vec![] };
        let prediction = e.files.first().and_then(|f| self.results.get(f)).map(|r| r.prediction.clone()).unwrap_or_default();
        self.chain_job(next, prediction)
    }

    /// After a program of the chain: when the chain has ended (a program failed, did not build,
    /// or all ran), its result is put together and true is returned.
    pub(super) fn chain_settle(&mut self) -> bool {
        let Some(e) = self.current() else { return false };
        let mut out = String::new();
        let (mut code, mut millis, mut diags) = (Some(0), 0, Vec::new());
        let mut prediction = String::new();
        for (i, f) in e.files.iter().enumerate() {
            let Some(r) = self.results.get(f) else { return false };
            if i == 0 {
                prediction = r.prediction.clone();
            }
            if !r.outcome.compiled() {
                self.visit.chain = Some(r.clone());
                return true;
            }
            diags.extend(r.outcome.diags.iter().cloned());
            let Some(run) = &r.outcome.run else { break };
            out.push_str(&run.stdout);
            millis += run.millis;
            code = run.code;
            if code != Some(0) {
                break;
            }
        }
        let comparison = (!prediction.is_empty()).then(|| compare(&prediction, &out));
        let run = Ran { stdout: out, stderr: String::new(), code, millis, omitted: 0 };
        let outcome = Outcome { diags, run: Some(run), ..Outcome::default() };
        self.visit.chain = Some(FileResult { outcome, prediction, comparison, from_save: false, stdin: None, args: vec![] });
        true
    }

    /// The chain's result, when this is a chain that has ended.
    pub(super) fn chain_result(&self) -> Option<&FileResult> {
        self.visit.chain.as_ref()
    }

    /// The shell line the chain stands for: `./p1 && ./p2 && …`.
    pub fn chain_line(&self) -> String {
        let Some(e) = self.current() else { return String::new() };
        e.files.iter().map(|f| format!("./{}", f.trim_end_matches(".c"))).collect::<Vec<_>>().join(" && ")
    }

    /// The program a chain ran last: the one that ended it.
    pub fn chain_stop(&self) -> Option<String> {
        let e = self.current()?;
        let ran = e.files.iter().filter(|f| self.results.contains_key(*f)).count();
        (ran < e.files.len()).then(|| e.files[ran - 1].trim_end_matches(".c").to_string()).filter(|_| ran > 0)
    }

    /// No program of a chain is "the" file: the material's output per file is not the chain's.
    pub fn kind_has_reference(&self) -> bool {
        matches!(self.kind(), Kind::Write | Kind::Predict | Kind::Run | Kind::Answer)
    }
}

