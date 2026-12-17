//! FR-EXEC-11: commands per minute, files changed per run and bytes written per run.
use super::messages;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimits {
    pub commands_per_minute: usize,
    pub files_per_run: usize,
    pub bytes_per_run: u64,
}

impl Default for RateLimits {
    /// (รอยืนยัน · ผู้ใช้: ค่าเริ่มต้น rate limit · OQ-07) The SRS sets no numbers. Commands and
    /// files take the values of TC-EXEC-015; the 50 MB byte cap is a placeholder.
    fn default() -> Self {
        Self {
            commands_per_minute: 30,
            files_per_run: 200,
            bytes_per_run: 50 * 1024 * 1024,
        }
    }
}

/// The cap that stopped the work (API-SPEC `rate_limit_exceeded`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    CommandsPerMinute(usize),
    FilesPerRun(usize),
    BytesPerRun(u64),
}

impl Limit {
    pub fn message(self) -> String {
        messages::rate_limited(self)
    }
}

#[derive(Default)]
pub(super) struct Usage {
    recent_commands: VecDeque<Instant>,
    runs: HashMap<String, RunUsage>,
}

#[derive(Default)]
struct RunUsage {
    files: HashSet<PathBuf>,
    bytes: u64,
}

impl Usage {
    pub fn admit_command(&mut self, limits: &RateLimits, now: Instant) -> Result<(), Limit> {
        while self
            .recent_commands
            .front()
            .is_some_and(|at| now.duration_since(*at) >= MINUTE)
        {
            self.recent_commands.pop_front();
        }
        if self.recent_commands.len() >= limits.commands_per_minute {
            return Err(Limit::CommandsPerMinute(limits.commands_per_minute));
        }
        self.recent_commands.push_back(now);
        Ok(())
    }

    /// Counted before the write: a write the policy then refuses still used its place.
    pub fn admit_write(
        &mut self,
        limits: &RateLimits,
        job_id: &str,
        path: &Path,
        bytes: u64,
    ) -> Result<(), Limit> {
        let run = self.runs.entry(job_id.to_string()).or_default();
        if !run.files.contains(path) && run.files.len() >= limits.files_per_run {
            return Err(Limit::FilesPerRun(limits.files_per_run));
        }
        if run.bytes + bytes > limits.bytes_per_run {
            return Err(Limit::BytesPerRun(limits.bytes_per_run));
        }
        run.files.insert(path.to_path_buf());
        run.bytes += bytes;
        Ok(())
    }
}
