//! The preparation of a module as a job of the background (`docs/design/core.md` §3.7): it
//! reads what was moved into it, gives back its own prepared value through a queue of fixed
//! capacity — one place per module present, and a module has one preparation at most in
//! flight — and wakes whoever waits: node S3, and the facade at the start of the host.

use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::{EngineError, MonotonicClock, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_command::JobStep;
use t3dd_tasks::{SteppedJob, TaskContext};

use super::board::ModuleBoard;
use crate::contract::{PreparedModule, PresentModule};
use crate::prepare::{PrepareContext, PrepareInputs};

/// What one preparation gave back.
pub(crate) struct Outcome {
    /// The place of the module in the order of the start.
    pub(crate) place: usize,
    /// Its prepared value, or why it failed.
    pub(crate) prepared: Result<Box<dyn PreparedModule>, EngineError>,
    /// How long it took.
    pub(crate) took: NanoDuration,
}

/// What the preparations of a host share with it.
pub(crate) struct Outcomes {
    /// The outcomes not taken yet.
    pub(crate) results: BoundedQueue<Outcome>,
    /// The thread that waits for the preparations of the start, woken at each outcome.
    pub(crate) waiter: OnceLock<Thread>,
    /// The board, told that node S3 has work.
    pub(crate) board: Arc<ModuleBoard>,
}

/// The preparation of one module, posted as a job of one step.
pub(crate) struct PrepareJob {
    pub(crate) place: usize,
    pub(crate) present: &'static PresentModule,
    pub(crate) inputs: PrepareInputs,
    pub(crate) outcomes: Arc<Outcomes>,
    pub(crate) clock: MonotonicClock,
}

impl SteppedJob for PrepareJob {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        let started = self.clock.now();
        let mut context = PrepareContext::new(self.present.name, &self.inputs);
        let prepared = self.present.module.prepare(&mut context);
        let took = self.clock.now().saturating_since(started);
        let outcome = Outcome {
            place: self.place,
            prepared,
            took,
        };
        // One place per module present, one preparation at most in flight per module: the
        // queue is never full. Were it so, the outcome is said and dropped, and the module
        // stays in its preparation until it is asked again.
        if self.outcomes.results.push(outcome).is_err() {
            t3dd_journal::journal!(
                error,
                "module",
                "the preparation of the module {} found no place for its outcome",
                self.present.name.0
            );
        }
        self.outcomes.board.wake();
        if let Some(waiter) = self.outcomes.waiter.get() {
            waiter.unpark();
        }
        JobStep::Done
    }

    fn name(&self) -> &'static str {
        self.present.name.0
    }
}
