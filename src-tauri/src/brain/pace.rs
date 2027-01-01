//! Whether this computer answers within the wait time. When it does not, the message goes at once and
//! the step is timed beside the send now and then (D179). In memory only.
use super::Settings;
use serde::Serialize;
use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const KEPT: usize = 5;
const TIMEOUTS_TO_PAUSE: usize = 3;
const IN_TIME_TO_RESUME: usize = 2;
/// One turn in five of a pause is measured.
const TURNS_BETWEEN: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub connection_id: String,
    pub model: String,
}

/// A step whose request reached the model and ended by an answer or a timeout.
pub struct Timed {
    pub choice: Choice,
    pub started: Instant,
    /// For a timeout at least the wait time, as nobody knows how much longer it would have taken.
    pub ms: u64,
    pub is_answer: bool,
    pub is_in_time: bool,
}

struct Loaded {
    since: Instant,
    seen: Instant,
}

struct Pause {
    /// Until the next measurement.
    turns_left: u32,
    in_time_in_a_row: usize,
    /// The last measurement timed a load, so the next turn's is made at once.
    is_repeat: bool,
    measuring: Option<CancellationToken>,
}

/// What the page says of a pause: of the times that led to it and those measured since.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paused {
    pub median_ms: u64,
    pub in_time_count: usize,
    pub count: usize,
}

/// The wait time, connection and model, and whether the step that is timed is on.
type Key = (u64, Option<String>, Option<String>, bool);

#[derive(Default)]
pub struct Pace {
    /// The settings that everything below is about, and the model used under them.
    of: Option<Key>,
    choice: Option<Choice>,
    loaded: Option<Loaded>,
    counted: VecDeque<(u64, bool)>,
    last_counted: Option<Instant>,
    pause: Option<Pause>,
}

pub fn idle_of(config: &Settings) -> Duration {
    Duration::from_secs(config.idle_unload_min * 60)
}

fn key_of(config: &Settings) -> Key {
    let (connection, model) = (config.connection_id.clone(), config.model.clone());
    (
        config.timeout_ms,
        connection,
        model,
        config.functions.intent,
    )
}

impl Pace {
    /// Starts fresh when one of the settings it is about has changed.
    pub fn follow(&mut self, config: &Settings) {
        let of = Some(key_of(config));
        if self.of != of {
            self.start_fresh();
            self.of = of;
        }
    }

    /// What is known of the model stays: it is as loaded as before.
    pub fn start_fresh(&mut self) {
        self.stop_measuring();
        *self = Self {
            of: self.of.take(),
            choice: self.choice.take(),
            loaded: self.loaded.take(),
            ..Self::default()
        };
    }

    pub fn saw_loaded(&mut self, choice: Choice, idle: Duration) {
        if self.choice.as_ref() != Some(&choice) {
            self.start_fresh();
            self.lost();
            self.choice = Some(choice);
        }
        let now = Instant::now();
        let kept = self.loaded.as_ref().filter(|l| now < l.seen + idle);
        self.loaded = Some(Loaded {
            since: kept.map_or(now, |l| l.since),
            seen: now,
        });
    }

    /// The runtime does not have the model in memory, or cannot be asked.
    pub fn lost(&mut self) {
        self.loaded = None;
    }

    fn was_loaded_for(&self, step: &Timed, idle: Duration) -> bool {
        let is_same = self.choice.as_ref() == Some(&step.choice);
        self.loaded
            .as_ref()
            .is_some_and(|l| is_same && step.started >= l.since && step.started < l.seen + idle)
    }

    fn keep(&mut self, step: &Timed) {
        if self.counted.len() == KEPT {
            self.counted.pop_front();
        }
        self.counted.push_back((step.ms, step.is_in_time));
    }

    /// Of a step the send waited for. `true` when it is the one that starts the pause.
    pub fn count(&mut self, config: &Settings, step: Timed) -> bool {
        let is_stale = self.of != Some(key_of(config));
        if is_stale || self.pause.is_some() {
            return false;
        }
        let idle = idle_of(config);
        // Turns that ran side by side say one thing, once (D171).
        let is_beside_another = self.last_counted.is_some_and(|ended| step.started < ended);
        if self.was_loaded_for(&step, idle) && !is_beside_another {
            self.last_counted = Some(Instant::now());
            self.keep(&step);
        }
        if step.is_answer {
            self.saw_loaded(step.choice, idle);
        }
        let timeouts = self.counted.iter().filter(|(_, is_in_time)| !is_in_time);
        if timeouts.count() < TIMEOUTS_TO_PAUSE {
            return false;
        }
        self.pause = Some(Pause {
            turns_left: 0,
            in_time_in_a_row: 0,
            is_repeat: false,
            measuring: None,
        });
        true
    }

    pub fn paused_choice(&self) -> Option<Choice> {
        self.pause.as_ref().and(self.choice.clone())
    }

    /// At each paused turn; `None` when this one is not to be measured.
    pub fn begin_measuring(&mut self) -> Option<CancellationToken> {
        let pause = self.pause.as_mut()?;
        if pause.turns_left > 0 || pause.measuring.is_some() {
            pause.turns_left = pause.turns_left.saturating_sub(1);
            return None;
        }
        pause.turns_left = TURNS_BETWEEN;
        Some(pause.measuring.insert(CancellationToken::new()).clone())
    }

    pub fn stop_measuring(&mut self) {
        let measuring = self.pause.as_mut().and_then(|p| p.measuring.take());
        if let Some(cancel) = measuring {
            cancel.cancel();
        }
    }

    /// `None` when the runtime is in real trouble: the next turn takes the ordinary step, which tells
    /// the user.
    pub fn measured(&mut self, step: Option<Timed>, idle: Duration) {
        let Some(step) = step else {
            return self.start_fresh();
        };
        let was_loaded = self.was_loaded_for(&step, idle);
        if was_loaded {
            self.keep(&step);
        }
        let Some(pause) = self.pause.as_mut() else {
            return;
        };
        pause.measuring = None;
        let is_repeat = std::mem::take(&mut pause.is_repeat);
        if !was_loaded {
            if is_repeat && !step.is_answer && self.loaded.is_none() {
                // Nobody has seen the model since: no sign of a slow computer.
                return self.start_fresh();
            }
            if !is_repeat {
                // It timed the load. The model is there for the next turn, and may not be in five.
                pause.is_repeat = true;
                pause.turns_left = 0;
            }
        } else if step.is_in_time {
            pause.in_time_in_a_row += 1;
        } else {
            pause.in_time_in_a_row = 0;
        }
        if pause.in_time_in_a_row == IN_TIME_TO_RESUME {
            self.start_fresh();
        }
        if step.is_answer {
            self.saw_loaded(step.choice, idle);
        }
    }

    /// `None` when there is no pause.
    pub fn paused(&self) -> Option<Paused> {
        self.pause.as_ref()?;
        let mut times: Vec<u64> = self.counted.iter().map(|(ms, _)| *ms).collect();
        times.sort_unstable();
        let count = times.len();
        let middle = (times.get(count.checked_sub(1)? / 2)?, times.get(count / 2)?);
        Some(Paused {
            median_ms: (middle.0 + middle.1) / 2,
            in_time_count: self.counted.iter().filter(|(_, is_ok)| *is_ok).count(),
            count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::settings::Functions;
    use super::*;

    const IDLE: Duration = Duration::from_secs(300);

    fn config() -> Settings {
        Settings {
            enabled: true,
            timeout_ms: 800,
            idle_unload_min: 5,
            answer_min: 0.95,
            connection_id: None,
            model: None,
            functions: Functions {
                intent: true,
                rewrite: true,
                route: true,
                memory: true,
                risk: true,
                context: false,
            },
        }
    }

    fn choice(model: &str) -> Choice {
        Choice {
            connection_id: "c".into(),
            model: model.into(),
        }
    }

    fn step(started: Instant, ms: u64, is_in_time: bool) -> Timed {
        Timed {
            choice: choice("m"),
            started,
            ms,
            is_answer: is_in_time,
            is_in_time,
        }
    }

    /// The model is loaded, and nothing has been counted.
    fn ready() -> Pace {
        let mut pace = Pace::default();
        pace.follow(&config());
        pace.saw_loaded(choice("m"), IDLE);
        pace
    }

    fn paused() -> Pace {
        let mut pace = ready();
        assert_eq!([(); 3].map(|_| times_out(&mut pace)), [false, false, true]);
        pace
    }

    fn times_out(pace: &mut Pace) -> bool {
        pace.count(&config(), step(Instant::now(), 800, false))
    }

    #[test]
    fn fr_brain_08_15f_three_timeouts_among_the_last_five_steps_are_a_pause() {
        let run = |steps: &str| {
            let mut pace = ready();
            let steps = steps.chars().map(|c| c == '+');
            let ends: Vec<bool> = steps
                .map(|is_ok| pace.count(&config(), step(Instant::now(), 9, is_ok)))
                .collect();
            ends.iter().position(|is_pausing| *is_pausing)
        };

        let paused_at = ["---", "-+-+-", "-++-+-", "--+++--"].map(run);

        assert_eq!(paused_at, [Some(2), Some(4), None, None]);
    }

    #[test]
    fn fr_brain_03_08_a_step_that_ends_after_the_intent_was_switched_off_starts_no_pause() {
        let mut pace = ready();
        times_out(&mut pace);
        times_out(&mut pace);
        let mut off = config();
        off.functions.intent = false;
        pace.follow(&off);

        assert_eq!((times_out(&mut pace), pace.paused()), (false, None));
    }

    #[test]
    fn fr_brain_08_15f_turns_side_by_side_count_once() {
        let mut pace = ready();
        let started = Instant::now();

        let together = [(); 4].map(|_| pace.count(&config(), step(started, 800, false)));
        let later = [times_out(&mut pace), times_out(&mut pace)];

        assert_eq!((together, later), ([false; 4], [false, true]));
    }

    #[test]
    fn fr_brain_08_15f_a_step_after_the_model_was_unloaded_does_not_count() {
        let mut pace = ready();
        times_out(&mut pace);
        times_out(&mut pace);

        let after_idle = pace.count(&config(), step(Instant::now() + IDLE, 800, false));

        assert_eq!((after_idle, times_out(&mut pace)), (false, true));
    }

    #[test]
    fn fr_brain_08_15f_another_model_starts_fresh() {
        let mut pace = ready();
        times_out(&mut pace);
        times_out(&mut pace);
        pace.saw_loaded(choice("other"), IDLE);
        pace.saw_loaded(choice("m"), IDLE);

        let ends = [(); 3].map(|_| times_out(&mut pace));

        assert_eq!(ends, [false, false, true]);
    }

    #[test]
    fn fr_brain_08_15f_a_measurement_that_timed_the_load_is_made_again_by_the_next_turn() {
        let mut pace = paused();
        pace.begin_measuring().unwrap();
        pace.measured(Some(step(Instant::now() + IDLE, 9, true)), IDLE);

        assert!(pace.begin_measuring().is_some());
        assert_eq!(pace.paused().unwrap().median_ms, 800);
    }

    /// The next `turns` turns, each further from the last than the idle unload; `true` where measured.
    fn far_apart(pace: &mut Pace, turns: usize, is_answer: bool) -> Vec<bool> {
        let measured = (0..turns).map(|_| {
            let is_measured = pace.begin_measuring().is_some();
            if is_measured {
                let load = step(Instant::now() + IDLE, 9_000, is_answer);
                pace.measured(Some(load), IDLE);
            }
            is_measured
        });
        measured.collect()
    }

    #[test]
    fn fr_brain_08_15f_turns_further_apart_than_the_idle_unload_are_not_all_measured() {
        let mut pace = paused();

        let measured = far_apart(&mut pace, 9, true);

        let (yes, no) = (true, false);
        assert_eq!(measured, [yes, yes, no, no, no, no, yes, yes, no]);
        assert!(pace.paused().is_some());
    }

    #[test]
    fn fr_brain_09_15f_a_model_that_is_never_seen_again_ends_the_pause() {
        let mut pace = paused();
        pace.lost();

        let measured = far_apart(&mut pace, 3, false);

        assert_eq!((measured, pace.paused()), (vec![true, true, false], None));
    }

    #[test]
    fn fr_brain_08_15f_a_runtime_lost_from_sight_for_a_moment_does_not_end_the_pause() {
        let mut pace = paused();

        pace.lost();
        pace.saw_loaded(choice("m"), IDLE);

        assert!(pace.paused_choice().is_some());
    }

    #[test]
    fn fr_brain_08_15f_only_two_in_a_row_in_time_end_the_pause() {
        let mut pace = paused();

        let is_paused = [true, false, true, true].map(|is_ok| {
            pace.measured(Some(step(Instant::now(), 9, is_ok)), IDLE);
            pace.paused_choice().is_some()
        });

        assert_eq!(is_paused, [true, true, true, false]);
    }
}
