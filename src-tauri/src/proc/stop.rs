//! The signal that ends one running command: its stop button (FR-EXEC-10) or the emergency stop
//! (FR-EXEC-16) fires it from another thread, and the command's runner wakes at once.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Clone, Default)]
pub struct Stop(Arc<Inner>);

#[derive(Default)]
struct Inner {
    fired: Mutex<bool>,
    woken: Condvar,
    /// 0 until the command has started.
    pid: AtomicU32,
    killed: AtomicUsize,
}

impl Stop {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fire(&self) {
        *self.0.fired.lock().unwrap() = true;
        self.0.woken.notify_all();
    }

    pub fn is_fired(&self) -> bool {
        *self.0.fired.lock().unwrap()
    }

    /// Sleeps up to `timeout` and wakes early when fired; `true` once fired.
    pub fn wait(&self, timeout: Duration) -> bool {
        let fired = self.0.fired.lock().unwrap();
        let (fired, _) = self
            .0
            .woken
            .wait_timeout_while(fired, timeout, |fired| !*fired)
            .unwrap();
        *fired
    }

    pub fn pid(&self) -> Option<u32> {
        Some(self.0.pid.load(Ordering::Relaxed)).filter(|pid| *pid != 0)
    }

    /// Processes of this command's tree that were still alive when it was ended.
    pub fn killed(&self) -> usize {
        self.0.killed.load(Ordering::Relaxed)
    }

    pub(crate) fn note_started(&self, pid: u32) {
        self.0.pid.store(pid, Ordering::Relaxed);
    }

    pub(crate) fn note_killed(&self, count: usize) {
        self.0.killed.fetch_add(count, Ordering::Relaxed);
    }
}
