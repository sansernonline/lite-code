//! Every command an agent runs passes here: refused while the emergency stop holds, counted
//! against the rate limits, re-checked by the policy and the sandbox in `Launcher`, and ended with
//! its whole process tree by its stop button or the emergency stop.
use super::approvals::SpentApprovals;
use super::limits::{Limit, RateLimits, Usage};
use super::messages;
use super::stop::Stop;
use crate::policy::{Action, FileOp};
use crate::sandbox::{CommandSpec, Job, Launcher, Refusal, Run};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// NFR-REL-06.
const STOP_WITHIN: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum ExecError {
    /// The emergency stop holds: nothing ran (EXEC-010-E6).
    Halted,
    /// Stopped before the command began (API-SPEC `cancelled`).
    Cancelled,
    /// The command began and was not seen to its end: stopped (`None`), or it failed on the way.
    CutShort(Option<Refusal>),
    RateLimited(Limit),
    Refused(Refusal),
}

impl ExecError {
    pub fn message(&self) -> Option<String> {
        match self {
            Self::Halted => Some(messages::STOPPED_REQUEST.into()),
            Self::RateLimited(limit) => Some(limit.message()),
            Self::Cancelled | Self::CutShort(_) | Self::Refused(_) => None,
        }
    }
}

/// One running command, as the process list shows it (FR-EXEC-01).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub run_id: u64,
    pub job_id: String,
    pub command: String,
    pub pid: Option<u32>,
}

/// API-SPEC `emergency_stop` and `emergency-stop:done`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopReport {
    pub stopped_runs: usize,
    pub killed_processes: usize,
    pub elapsed_ms: u64,
    /// Commands not yet ended after 2 seconds (EXEC-040-E1); 0 when all stopped in time.
    pub still_running: usize,
}

struct Active {
    job_id: String,
    command: String,
    stop: Stop,
}

#[derive(Default)]
struct State {
    halted: bool,
    next_run_id: u64,
    active: HashMap<u64, Active>,
    usage: Usage,
    spent_approvals: SpentApprovals,
    stopped_jobs: Vec<String>,
}

pub struct Runner {
    limits: RateLimits,
    state: Mutex<State>,
    ended: Condvar,
}

impl Runner {
    pub fn new(limits: RateLimits) -> Self {
        Self {
            limits,
            state: Mutex::default(),
            ended: Condvar::new(),
        }
    }

    /// Runs `command` for `job_id` (the agent run it belongs to) until it ends, times out or is
    /// stopped.
    pub fn run_command(
        &self,
        launcher: &mut Launcher,
        job: Job,
        command: &CommandSpec,
        job_id: &str,
    ) -> Result<Run, ExecError> {
        let (run_id, stop, job) = self.admit_command(job, job_id)?;
        let result = launcher.run_stoppable(&job, command, &stop);
        self.finish(run_id);
        let is_started = stop.pid().is_some();
        if stop.is_fired() {
            return Err(match is_started {
                true => ExecError::CutShort(None),
                false => ExecError::Cancelled,
            });
        }
        result.map_err(|e| match is_started {
            true => ExecError::CutShort(Some(e)),
            false => ExecError::Refused(e),
        })
    }

    /// Lite Code's own file tool: counted against the per-run caps, then written whole.
    pub fn write_file(
        &self,
        launcher: &mut Launcher,
        job: Job,
        text: &str,
        job_id: &str,
    ) -> Result<(), ExecError> {
        let Action::File(FileOp::Write(path)) = job.request.action() else {
            return Err(ExecError::Refused(Refusal::NotAFileWrite));
        };
        let job = {
            let mut state = self.state.lock().unwrap();
            if state.halted {
                claim_approval(job, &mut state);
                return Err(ExecError::Halted);
            }
            let bytes = text.len() as u64;
            state
                .usage
                .admit_write(&self.limits, job_id, Path::new(path), bytes)
                .map_err(ExecError::RateLimited)?;
            claim_approval(job, &mut state)
        };
        launcher.write_file(&job, text).map_err(ExecError::Refused)
    }

    /// Holds new work at once, before the waiting part of `emergency_stop`.
    pub fn halt(&self) {
        self.state.lock().unwrap().halted = true;
    }

    /// The emergency stop holds until `resume_all`; tools that run nothing here ask this too.
    pub fn is_halted(&self) -> bool {
        self.state.lock().unwrap().halted
    }

    /// The stop button of one command (FR-EXEC-10); `false` when it already ended.
    pub fn stop(&self, run_id: u64) -> bool {
        let state = self.state.lock().unwrap();
        let active = state.active.get(&run_id);
        active.inspect(|a| a.stop.fire()).is_some()
    }

    /// "หยุดทุกงาน" (FR-EXEC-16): ends every command and its process tree, holds every new one
    /// until `resume_all`, and waits up to 2 seconds for all of them to end.
    pub fn emergency_stop(&self) -> StopReport {
        let started = Instant::now();
        let mut state = self.state.lock().unwrap();
        state.halted = true;
        let stops: Vec<Stop> = state.active.values().map(|a| a.stop.clone()).collect();
        let jobs: Vec<String> = state.active.values().map(|a| a.job_id.clone()).collect();
        for job_id in jobs {
            if !state.stopped_jobs.contains(&job_id) {
                state.stopped_jobs.push(job_id);
            }
        }
        stops.iter().for_each(Stop::fire);
        let (state, _) = self
            .ended
            .wait_timeout_while(state, STOP_WITHIN, |s| !s.active.is_empty())
            .unwrap();
        StopReport {
            stopped_runs: stops.len(),
            killed_processes: stops.iter().map(Stop::killed).sum(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            still_running: state.active.len(),
        }
    }

    /// "ทำต่อทุกงาน": lifts the stop and returns the jobs it ended, for the job queue to resume
    /// each from its last checkpoint (API-SPEC `resume_all`, `job_resume`).
    pub fn resume_all(&self) -> Vec<String> {
        let mut state = self.state.lock().unwrap();
        state.halted = false;
        std::mem::take(&mut state.stopped_jobs)
    }

    /// Lite Code's own running commands; other programs on the machine are not listed.
    pub fn processes(&self) -> Vec<ProcessInfo> {
        let state = self.state.lock().unwrap();
        let mut list: Vec<ProcessInfo> = state
            .active
            .iter()
            .map(|(run_id, a)| ProcessInfo {
                run_id: *run_id,
                job_id: a.job_id.clone(),
                command: a.command.clone(),
                pid: a.stop.pid(),
            })
            .collect();
        list.sort_by_key(|p| p.run_id);
        list
    }

    fn admit_command(&self, job: Job, job_id: &str) -> Result<(u64, Stop, Job), ExecError> {
        let mut state = self.state.lock().unwrap();
        if state.halted {
            claim_approval(job, &mut state);
            return Err(ExecError::Halted);
        }
        state
            .usage
            .admit_command(&self.limits, Instant::now())
            .map_err(ExecError::RateLimited)?;
        let job = claim_approval(job, &mut state);
        state.next_run_id += 1;
        let run_id = state.next_run_id;
        let stop = Stop::new();
        let active = Active {
            job_id: job_id.to_string(),
            command: job.request.action().describe(),
            stop: stop.clone(),
        };
        state.active.insert(run_id, active);
        Ok((run_id, stop, job))
    }

    fn finish(&self, run_id: u64) {
        self.state.lock().unwrap().active.remove(&run_id);
        self.ended.notify_all();
    }
}

/// Spends the approval as the call is let in, under the same lock, so two calls racing on one
/// approval get it once; the other counts as unapproved and the gate asks again. A call refused
/// by the emergency stop spends it too: that request is cancelled (EXEC-010-E6).
fn claim_approval(job: Job, state: &mut State) -> Job {
    let approval = job
        .approval
        .filter(|a| state.spent_approvals.spend(a.pending_id()));
    Job { approval, ..job }
}
