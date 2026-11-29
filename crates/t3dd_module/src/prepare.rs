//! What a module's `prepare` is given (`docs/design/core.md` §3.7, §4): reads of the frozen
//! registry of the commands, of the facts and of its own settings; the handle that opens its
//! threads and timers, and the outbox of its facts; and, of the task it runs in, only its
//! cancel, its yield, its progress and its scratch arena. Never the world.
//!
//! The preparation runs as a task of the background, which outlives any borrow of the caller:
//! what it reads is moved into it once, when it is posted (`PrepareInputs`).

use std::sync::Arc;

use t3dd_alloc::TaskScratch;
use t3dd_base::{ModuleName, MonotonicClock};
use t3dd_command::Registry;
use t3dd_settings::{FactSet, SettingSetDecl, SettingSetValue};
use t3dd_tasks::TaskContext;

use crate::facts::FactOutbox;
use crate::opener::ModuleOpener;

/// What a preparation reads, moved into its task when it is posted: the frozen registry of
/// the commands, the facts as they were, and the values of the module's settings as they were
/// resolved (a copy of each of its sets).
pub struct PrepareInputs {
    commands: Arc<Registry>,
    facts: FactSet,
    settings: Vec<Box<dyn SettingSetValue>>,
    /// The clock of the engine, which the host poses; until then, the clock of the job.
    clock: Option<MonotonicClock>,
}

impl PrepareInputs {
    /// The inputs of a preparation: the frozen registry of the commands and the facts.
    pub fn new(commands: Arc<Registry>, facts: FactSet) -> Self {
        Self {
            commands,
            facts,
            settings: Vec::new(),
            clock: None,
        }
    }

    /// Poses the clock of the engine, the one the facade starts and gives the scheduler: the
    /// instants a module reads compare with those of the frame, of the journal, of the events.
    #[must_use]
    pub fn with_clock(mut self, clock: MonotonicClock) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Adds the copy of one of the module's sets of settings.
    #[must_use]
    pub fn with_settings(mut self, copy: Box<dyn SettingSetValue>) -> Self {
        self.settings.push(copy);
        self
    }
}

impl core::fmt::Debug for PrepareInputs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PrepareInputs")
            .field("facts", &self.facts)
            .field("settings", &self.settings.len())
            .finish_non_exhaustive()
    }
}

/// What `prepare` receives: what it may read, what it opens and publishes through, and the
/// little of its task it may use.
pub struct PrepareContext<'a> {
    module: ModuleName,
    inputs: &'a PrepareInputs,
    opener: &'a ModuleOpener,
    facts_out: &'a FactOutbox,
    task: &'a TaskContext<'a>,
    clock: MonotonicClock,
}

impl<'a> PrepareContext<'a> {
    /// The context of the preparation of `module`, from `inputs`, opening through `opener`,
    /// publishing through `facts_out`, in the task `task`; `clock`, when `inputs` poses none.
    pub(crate) fn new(
        module: ModuleName,
        inputs: &'a PrepareInputs,
        handles: (&'a ModuleOpener, &'a FactOutbox),
        task: &'a TaskContext<'a>,
        clock: MonotonicClock,
    ) -> Self {
        let (opener, facts_out) = handles;
        Self {
            module,
            inputs,
            opener,
            facts_out,
            task,
            clock: inputs.clock.unwrap_or(clock),
        }
    }

    /// The clock of the engine: a copy the module keeps — in its prepared value, its running
    /// state, one of its threads — and reads where it needs an instant that compares with
    /// those of the frame. Nothing for a module that does not read it; a read of the clock of
    /// the system per read.
    pub fn clock(&self) -> MonotonicClock {
        self.clock
    }

    /// The module prepared.
    pub fn module(&self) -> ModuleName {
        self.module
    }

    /// The frozen registry of the commands.
    pub fn commands(&self) -> &Registry {
        &self.inputs.commands
    }

    /// The facts, as they were when the preparation was posted.
    pub fn facts(&self) -> &FactSet {
        &self.inputs.facts
    }

    /// The values of the module's set `set`, as they were resolved when the preparation was
    /// posted; `None` for a set it was not given.
    pub fn settings(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue> {
        self.inputs
            .settings
            .iter()
            .find(|copy| core::ptr::eq(copy.decl(), set))
            .map(|copy| &**copy)
    }

    /// What opens the module's threads, timers and lanes, under its name: clone it to keep it.
    pub fn opener(&self) -> &ModuleOpener {
        self.opener
    }

    /// What publishes the facts the module gives: clone it to keep it.
    pub fn facts_out(&self) -> &FactOutbox {
        self.facts_out
    }

    /// Whether the preparation was cancelled: it returns soon after, with an error.
    pub fn is_cancelled(&self) -> bool {
        self.task.is_cancelled()
    }

    /// Whether the preparation should give its worker back soon: work of the frame waits.
    pub fn should_yield(&self) -> bool {
        self.task.should_yield()
    }

    /// Says how far the preparation went (`ratio`, from 0 to 1) and at which stage.
    pub fn publish_progress(&self, ratio: f32, stage: &'static str) {
        self.task.publish_progress(ratio, stage);
    }

    /// The arena of the worker, lent for the time the preparation runs: what is allocated
    /// there cannot outlive it.
    pub fn scratch(&self) -> &TaskScratch<'a> {
        self.task.scratch()
    }
}
