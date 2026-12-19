//! What an agent did in its latest run. Kept in memory only.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::watch;
use ts_rs::TS;

use crate::domain::session::Activity;

/// Enough for a very long run. The result is stored, so nothing important is lost after that.
const MAX_STEPS: usize = 5_000;
const BATCH_INTERVAL: Duration = Duration::from_millis(100);

/// New steps of a run, for one viewer.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityBatch {
    pub run_id: String,
    /// These are the first steps of the run, so older ones that are shown belong to another run.
    pub reset: bool,
    pub steps: Vec<Activity>,
}

pub struct ActivityLog {
    run: Mutex<Run>,
    changed: watch::Sender<()>,
}

#[derive(Default)]
struct Run {
    id: String,
    steps: Vec<Activity>,
}

impl ActivityLog {
    pub fn new() -> Self {
        Self {
            run: Mutex::default(),
            changed: watch::Sender::new(()),
        }
    }

    /// Forgets the previous run.
    pub fn begin(&self, run_id: &str) {
        *self.run() = Run {
            id: run_id.to_owned(),
            steps: Vec::new(),
        };
        self.changed.send_replace(());
    }

    pub fn add(&self, step: Activity) {
        let mut run = self.run();
        if run.steps.len() > MAX_STEPS {
            return;
        }
        let is_last = run.steps.len() == MAX_STEPS;
        run.steps.push(if is_last {
            Activity::Notice {
                text: "The run has more steps than AgentDesk shows.".to_owned(),
            }
        } else {
            step
        });
        drop(run);
        self.changed.send_replace(());
    }

    /// Passes the steps of the latest run to `send`, and then new ones as they arrive, until the
    /// task is aborted.
    pub async fn follow(&self, send: impl Fn(ActivityBatch)) {
        let mut changed = self.changed.subscribe();
        let mut seen = (String::new(), 0);
        loop {
            changed.mark_unchanged();
            if let Some(batch) = self.read(&mut seen) {
                send(batch);
                tokio::time::sleep(BATCH_INTERVAL).await;
            } else if changed.changed().await.is_err() {
                return;
            }
        }
    }

    /// `seen` is the run that the viewer knows, and the number of its steps.
    fn read(&self, seen: &mut (String, usize)) -> Option<ActivityBatch> {
        let run = self.run();
        let reset = run.id != seen.0;
        if reset {
            *seen = (run.id.clone(), 0);
        }
        let steps = run.steps[seen.1..].to_vec();
        seen.1 = run.steps.len();
        (reset || !steps.is_empty()).then(|| ActivityBatch {
            run_id: run.id.clone(),
            reset,
            steps,
        })
    }

    fn run(&self) -> MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> Activity {
        Activity::Notice { text: text.into() }
    }

    #[test]
    fn viewers_get_each_step_once_and_notice_a_new_run() {
        let log = ActivityLog::new();
        let mut seen = Default::default();
        assert!(log.read(&mut seen).is_none());

        log.begin("1");
        log.add(note("a"));
        let batch = log.read(&mut seen).unwrap();
        assert!(batch.reset);
        assert_eq!(batch.steps, [note("a")]);
        assert!(log.read(&mut seen).is_none());

        log.add(note("b"));
        let batch = log.read(&mut seen).unwrap();
        assert!(!batch.reset);
        assert_eq!(batch.steps, [note("b")]);

        log.begin("2");
        let batch = log.read(&mut seen).unwrap();
        assert_eq!((batch.run_id.as_str(), batch.reset), ("2", true));
        assert!(batch.steps.is_empty());
    }

    #[test]
    fn a_very_long_run_does_not_fill_the_memory() {
        let log = ActivityLog::new();
        log.begin("1");
        for _ in 0..MAX_STEPS + 10 {
            log.add(note("a"));
        }
        let steps = log.read(&mut Default::default()).unwrap().steps;
        assert_eq!(steps.len(), MAX_STEPS + 1);
        assert_ne!(steps.last(), Some(&note("a")));
    }
}
