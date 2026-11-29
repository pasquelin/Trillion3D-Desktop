//! The preparation of a module as a job of the background (`docs/design/core.md` §3.7): it
//! reads what was moved into it, gives back its own prepared value through a queue of fixed
//! capacity — one place per module present, and a module has one preparation at most in
//! flight — and wakes whoever waits: node S3, and the facade at the start of the host.
//!
//! A preparation always gives an outcome: the job holds it until it is given, and a job
//! dropped before — dropped without running, or its scheduler stopped — gives the outcome
//! « interrupted » as it drops (`module.prepare_interrupted`).

use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::{EngineError, ModuleName, MonotonicClock, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_command::JobStep;
use t3dd_tasks::{SteppedJob, TaskContext};

use super::board::ModuleBoard;
use crate::codes;
use crate::contract::{PreparedModule, PresentModule};
use crate::facts::FactOutbox;
use crate::opener::ModuleOpener;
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

impl Outcomes {
    /// Gives `outcome` of the module `name` and wakes whoever waits.
    fn give(&self, name: ModuleName, outcome: Outcome) {
        // One place per module present, one preparation at most in flight per module: the
        // queue is never full. Were it so, the outcome is said and dropped, and the module
        // stays in its preparation until it is asked again.
        if self.results.push(outcome).is_err() {
            t3dd_journal::journal!(
                error,
                "module",
                "the preparation of the module {} found no place for its outcome",
                name.0
            );
        }
        self.board.wake();
        if let Some(waiter) = self.waiter.get() {
            waiter.unpark();
        }
    }
}

/// The preparation of one module, posted as a job of one step.
pub(crate) struct PrepareJob {
    place: usize,
    present: &'static PresentModule,
    inputs: PrepareInputs,
    opener: ModuleOpener,
    facts_out: FactOutbox,
    outcomes: Arc<Outcomes>,
    clock: MonotonicClock,
    /// Whether its outcome was given: a job dropped without it gives « interrupted ».
    given: bool,
}

impl PrepareJob {
    /// The preparation of the module `present`, at `place`, on `inputs`, opening and
    /// publishing through `handles`, giving its outcome to `shared` and timing it by its clock.
    pub(crate) fn new(
        place: usize,
        present: &'static PresentModule,
        inputs: PrepareInputs,
        handles: (ModuleOpener, FactOutbox),
        shared: (Arc<Outcomes>, MonotonicClock),
    ) -> Self {
        let (opener, facts_out) = handles;
        let (outcomes, clock) = shared;
        Self {
            place,
            present,
            inputs,
            opener,
            facts_out,
            outcomes,
            clock,
            given: false,
        }
    }
}

impl SteppedJob for PrepareJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        let started = self.clock.now();
        let mut context = PrepareContext::new(
            self.present.name,
            &self.inputs,
            (&self.opener, &self.facts_out),
            ctx,
        );
        let prepared = self.present.module.prepare(&mut context);
        let took = self.clock.now().saturating_since(started);
        self.given = true;
        self.outcomes.give(
            self.present.name,
            Outcome {
                place: self.place,
                prepared,
                took,
            },
        );
        JobStep::Done
    }

    fn name(&self) -> &'static str {
        self.present.name.0
    }
}

impl Drop for PrepareJob {
    fn drop(&mut self) {
        if self.given {
            return;
        }
        let name = self.present.name;
        let interrupted = EngineError::new(
            codes::PREPARE_INTERRUPTED,
            t3dd_base::message!(
                "the preparation of the module {module} ended without its outcome: it was dropped, or its scheduler stopped",
                module = name.0
            ),
        );
        self.outcomes.give(
            name,
            Outcome {
                place: self.place,
                prepared: Err(interrupted),
                took: NanoDuration(0),
            },
        );
    }
}
