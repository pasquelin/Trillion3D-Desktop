//! The preparation of a module as a job of the background (`docs/design/core.md` §3.7): it
//! reads what was moved into it, gives back its own prepared value through a queue of fixed
//! capacity — one place per module present, and a module has one preparation at most in
//! flight — and wakes whoever waits: node S3, and the facade at the start of the host.
//!
//! A preparation always gives an outcome. One that panics is caught by the job that runs it,
//! through the safe interface of the standard library, on a cold path (once per switch-on): it
//! gives the outcome « interrupted » (`module.prepare_interrupted`), and the worker goes back
//! to its loop. The job holds its outcome until it is given, and a job dropped before —
//! dropped without running, or its scheduler stopped — gives « interrupted » as it drops. A job
//! the scheduler refuses as the host hands it over gives it too, but wakes nobody: the switch-on
//! failed already, and the outcome drops with the next work.

use core::sync::atomic::{AtomicU32, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::{EngineError, ModuleName, MonotonicClock, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_command::JobStep;
use t3dd_tasks::{SteppedJob, TaskContext};

use super::board::ModuleBoard;
use super::serve::drop_caught;
use crate::codes;
use crate::contract::{PreparedModule, PresentModule};
use crate::facts::FactOutbox;
use crate::offer::OfferPlace;
use crate::opener::ModuleOpener;
use crate::prepare::{Blocked, PrepareContext, PrepareInputs};

/// What one preparation gave back.
pub(crate) struct Outcome {
    /// The place of the module in the order of the start, and the number of the life the
    /// preparation was posted for.
    pub(crate) place: usize,
    pub(crate) instance: u32,
    /// Its prepared value, or why it failed.
    pub(crate) prepared: Result<Box<dyn PreparedModule>, EngineError>,
    /// How long it took.
    pub(crate) took: NanoDuration,
    /// The offers it made, each in its place.
    pub(crate) offered: Vec<(&'static str, Arc<OfferPlace>)>,
    /// What it handed the host as it said itself blocked.
    pub(crate) blocked: Option<Blocked>,
}

/// What the preparations of a host share with it.
pub(crate) struct Outcomes {
    /// The outcomes not taken yet.
    pub(crate) results: BoundedQueue<Outcome>,
    /// The thread that waits for the preparations of the start, woken at each outcome.
    pub(crate) waiter: OnceLock<Thread>,
    /// The board, told that node S3 has work.
    pub(crate) board: Arc<ModuleBoard>,
    /// The life whose preparation the host is handing the scheduler, 0 when none: a job of
    /// that life dropped meanwhile was refused, and its « interrupted » wakes nobody — the
    /// switch-on failed already, in the same pass.
    pub(crate) handing: AtomicU32,
}

impl Drop for Outcomes {
    /// The outcomes not taken — what the modules prepared, offered or kept — drop caught, on
    /// whichever thread lets the queue go last.
    fn drop(&mut self) {
        while let Some(outcome) = self.results.pop() {
            drop_caught(outcome);
        }
    }
}

impl Outcomes {
    /// Gives `outcome` of the module `name` and wakes whoever waits, unless it is the
    /// « interrupted » of a job the scheduler refused as the host handed it over.
    fn give(&self, name: ModuleName, outcome: Outcome) {
        let refused =
            outcome.prepared.is_err() && outcome.instance == self.handing.load(Ordering::Relaxed);
        // One place per module present, one preparation at most in flight per module: the
        // queue is never full. Were it so, the outcome is said and dropped, and the module
        // stays in its preparation until it is asked again.
        if let Err(lost) = self.results.push(outcome) {
            // What the module made drops caught.
            drop_caught(lost);
            t3dd_journal::journal!(
                error,
                "module",
                "the preparation of the module {} found no place for its outcome",
                name.0
            );
        }
        if refused {
            return;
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
    instance: u32,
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
    /// The preparation of the module `present`, at `place`, for its life `instance`, on
    /// `inputs`, opening and publishing through `handles`, giving its outcome to `shared` and
    /// timing it by its clock.
    pub(crate) fn new(
        (place, instance): (usize, u32),
        present: &'static PresentModule,
        inputs: PrepareInputs,
        handles: (ModuleOpener, FactOutbox),
        shared: (Arc<Outcomes>, MonotonicClock),
    ) -> Self {
        let (opener, facts_out) = handles;
        let (outcomes, clock) = shared;
        Self {
            place,
            instance,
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
        let kept = self.inputs.kept.take();
        let mut context = PrepareContext::new(
            self.present.name,
            &self.inputs,
            (&self.opener, &self.facts_out),
            ctx,
            kept,
        );
        let module = self.present.module;
        // What the panic left half built is dropped with the unwinding; nothing of it is read.
        let prepared = catch_unwind(AssertUnwindSafe(|| module.prepare(&mut context)))
            .unwrap_or_else(|_| {
                t3dd_journal::journal!(
                    error,
                    "module",
                    "the preparation of the module {} panicked (panicked: yes): it is interrupted",
                    self.present.name.0
                );
                Err(interrupted(self.present.name))
            });
        let took = self.clock.now().saturating_since(started);
        // What a preparation that failed offered falls here, with its context.
        let offered = if prepared.is_ok() {
            core::mem::take(&mut context.made)
        } else {
            Vec::new()
        };
        // Only an error the preparation got from `blocked` blocks it.
        let blocked = match &prepared {
            Err(error) if error.code == codes::BLOCKED => context.blocked.take(),
            _ => None,
        };
        // What the module kept and did not take, or offered and failed, drops caught.
        drop_caught(context);
        self.given = true;
        self.outcomes.give(
            self.present.name,
            Outcome {
                place: self.place,
                instance: self.instance,
                prepared,
                took,
                offered,
                blocked,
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
        // What the module made among the inputs — what a blocked life kept, the places of the
        // offers it may take — drops caught, run or refused.
        drop_caught(self.inputs.take_module_values());
        if self.given {
            return;
        }
        let name = self.present.name;
        self.outcomes.give(
            name,
            Outcome {
                place: self.place,
                instance: self.instance,
                prepared: Err(interrupted(name)),
                took: NanoDuration(0),
                offered: Vec::new(),
                blocked: None,
            },
        );
    }
}

/// The outcome of a preparation of `module` that ended without its own: it panicked, was
/// dropped, or its scheduler stopped.
fn interrupted(module: ModuleName) -> EngineError {
    EngineError::new(
        codes::PREPARE_INTERRUPTED,
        t3dd_base::message!(
            "the preparation of the module {module} ended without its outcome: it panicked, was dropped, or its scheduler stopped",
            module = module.0
        ),
    )
}
