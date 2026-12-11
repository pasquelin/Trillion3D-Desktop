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
//! the scheduler refuses as the host hands it over gives it too, and wakes whoever waits as any
//! outcome does: it is not the outcome of the preparation under way, and the pass it asks drops
//! it without a word.
//!
//! What a preparation hands the host (`PrepareContext::keep_for_host`) is written at once in a
//! cell of its module that the host holds until its end: a panic, a failure or an abandon drops
//! the context, never the cell.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError};
use std::thread::Thread;

use t3dd_base::{EngineError, ModuleName, MonotonicClock, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_command::JobStep;
use t3dd_settings::FactSet;
use t3dd_tasks::{SteppedJob, TaskContext};

use super::board::ModuleBoard;
use super::serve::drop_caught;
use crate::codes;
use crate::contract::{PreparedModule, PresentModule};
use crate::facts::FactOutbox;
use crate::offer::OfferPlace;
use crate::opener::ModuleOpener;
use crate::prepare::{Blocked, HostShare, KeptCell, PrepareContext, PrepareInputs};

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
    /// The thread that waits for the preparations of the start, set once at the launch and
    /// never emptied: woken by an outcome only while `launching` says so.
    pub(crate) waiter: OnceLock<Thread>,
    /// Whether the launch waits for its preparations: raised as it begins, before its thread is
    /// set, lowered at each of its ends. Out of it, an outcome wakes only the conductor, by the
    /// board, never its thread a second time.
    pub(crate) launching: AtomicBool,
    /// The board, told that node S3 has work.
    pub(crate) board: Arc<ModuleBoard>,
    /// What each module present shares with its preparations for the life of the host, at its
    /// place: made when the host is born.
    pub(crate) shelves: Box<[ModuleShelf]>,
}

/// The launch waiting for its preparations: raises `Outcomes::launching` when made, lowers it
/// when dropped, at whatever end of the launch.
pub(crate) struct Launching(Arc<Outcomes>);

impl Launching {
    /// The launch begins: an outcome wakes its thread from now on.
    pub(crate) fn begin(outcomes: Arc<Outcomes>) -> Self {
        outcomes.launching.store(true, Ordering::SeqCst);
        Self(outcomes)
    }
}

impl Drop for Launching {
    fn drop(&mut self) {
        self.0.launching.store(false, Ordering::SeqCst);
    }
}

/// What one module present shares with its preparations for the life of the host.
pub(crate) struct ModuleShelf {
    /// The cell of the value the module keeps for the host, a clone of which each preparation
    /// holds: what it writes there outlives the preparation, whatever its outcome.
    pub(crate) kept: KeptCell,
    /// The topics the sets of commands of the module declare: those it may emit.
    pub(crate) topics: Box<[&'static str]>,
}

impl Drop for Outcomes {
    /// The outcomes not taken — what the modules prepared, offered or kept — drop caught, on
    /// whichever thread lets the queue go last; then a value a preparation handed the host after
    /// the host ended.
    fn drop(&mut self) {
        while let Some(outcome) = self.results.pop() {
            drop_caught(&self.board.counts, self.name_at(outcome.place), outcome);
        }
        self.drop_kept();
    }
}

impl Outcomes {
    /// The name of the module at `place`; empty for a place no module holds.
    fn name_at(&self, place: usize) -> ModuleName {
        self.board
            .entries
            .get(place)
            .map_or(ModuleName(""), |entry| entry.name)
    }

    /// Empties the cell of the value each module kept for the host, in the reverse order of the
    /// sort, as the outcomes drop: a value a preparation handed after the end of the host.
    fn drop_kept(&self) {
        for place in (0..self.shelves.len()).rev() {
            self.drop_kept_at(place);
        }
    }

    /// Empties the cell of the value the module at `place` kept for the host: the value leaves
    /// under the lock of its cell and drops caught once that lock is let go. At the end of the
    /// host, with its module, and as the outcomes drop; nothing for a place no module holds.
    pub(super) fn drop_kept_at(&self, place: usize) {
        let Some(shelf) = self.shelves.get(place) else {
            return;
        };
        let kept = shelf
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop_caught(&self.board.counts, self.name_at(place), kept);
    }

    /// Gives `outcome` of the module `name`, then wakes whoever waits: the board, always, and
    /// the thread of the launch while it waits for its preparations. The push comes before the
    /// wake, so the pass or the start it wakes sees the outcome.
    fn give(&self, name: ModuleName, outcome: Outcome) {
        // One place per module present, one preparation at most in flight per module: the
        // queue is never full. Were it so, the outcome is said and dropped, and the module
        // stays in its preparation until it is asked again.
        if let Err(lost) = self.results.push(outcome) {
            // What the module made drops caught.
            drop_caught(&self.board.counts, name, lost);
            t3dd_journal::journal!(
                error,
                "module",
                "the preparation of the module {} found no place for its outcome",
                name.0
            );
        }
        self.board.wake();
        if self.launching.load(Ordering::SeqCst)
            && let Some(waiter) = self.waiter.get()
        {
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
        // One shelf per module present, at its place: the place of a job is always one. The
        // context holds a clone of the cell of the value kept for the host, which outlives it
        // whatever the outcome — a panic, a failure, an abandon.
        let shelf = &self.outcomes.shelves[self.place];
        let share = HostShare {
            kept: Arc::clone(&shelf.kept),
            topics: &shelf.topics,
        };
        let mut context = PrepareContext::new(
            self.present.name,
            &self.inputs,
            (&self.opener, &self.facts_out),
            ctx,
            kept,
            share,
        );
        let module = self.present.module;
        // A fact it needs missing from the copy it reads, the module waits blocked, its code not
        // run: what it kept stays kept for the preparation the fact brings.
        let prepared = if let Some(fact) = missing_need(self.present, self.inputs.facts()) {
            let kept = context.take_kept();
            Err(context.blocked(fact, fact_missing(self.present.name, fact), kept))
        } else {
            // What the panic left half built is dropped with the unwinding; nothing of it is
            // read.
            catch_unwind(AssertUnwindSafe(|| module.prepare(&mut context))).unwrap_or_else(|_| {
                t3dd_journal::journal!(
                    error,
                    "module",
                    "the preparation of the module {} panicked (panicked: yes): it is interrupted",
                    self.present.name.0
                );
                Err(interrupted(self.present.name))
            })
        };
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
        drop_caught(&self.outcomes.board.counts, self.present.name, context);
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
        drop_caught(
            &self.outcomes.board.counts,
            self.present.name,
            self.inputs.take_module_values(),
        );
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

/// The first fact `module` needs to run that `facts` does not give; none when it gives them
/// all. A walk of its needs, at a preparation or a change of the facts only.
pub(super) fn missing_need(module: &PresentModule, facts: &FactSet) -> Option<&'static str> {
    module
        .needs
        .iter()
        .copied()
        .find(|fact| !facts.get(fact).is_present())
}

/// Why `module` waits blocked: the fact `fact`, which it needs to run, is absent on this
/// machine.
fn fact_missing(module: ModuleName, fact: &'static str) -> t3dd_base::ErrorMessage {
    t3dd_base::message!(
        "the module {module} needs the fact {fact}, which this machine does not give",
        module = module.0,
        fact = fact;
        hint = "it starts by itself once the fact comes, while it is asked on"
    )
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
