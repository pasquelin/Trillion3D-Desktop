//! What a module's `prepare` is given (`docs/design/core.md` §3.7): reads of the frozen
//! registries, the facts, and the task it runs in, for its own tasks; never the world.
//!
//! The preparation runs as a task of the background, which outlives any borrow of the caller:
//! what it reads is moved into it once, when it is posted (`PrepareInputs`).

use std::sync::Arc;

use t3dd_base::ModuleName;
use t3dd_command::Registry;
use t3dd_settings::{FactSet, SettingSetDecl, SettingSetValue};
use t3dd_tasks::TaskContext;

/// What a preparation reads, moved into its task when it is posted: the frozen registry of
/// the commands, the facts as they were, and the values of the module's settings as they were
/// resolved (a copy of each of its sets).
pub struct PrepareInputs {
    commands: Arc<Registry>,
    facts: FactSet,
    settings: Vec<Box<dyn SettingSetValue>>,
}

impl PrepareInputs {
    /// The inputs of a preparation: the frozen registry of the commands and the facts.
    pub fn new(commands: Arc<Registry>, facts: FactSet) -> Self {
        Self {
            commands,
            facts,
            settings: Vec::new(),
        }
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

/// What `prepare` receives: what it may read, and the task it runs in.
pub struct PrepareContext<'a> {
    module: ModuleName,
    inputs: &'a PrepareInputs,
    tasks: &'a TaskContext<'a>,
}

impl<'a> PrepareContext<'a> {
    /// The context of the preparation of `module`, from `inputs`, in the task `tasks`.
    pub(crate) fn new(
        module: ModuleName,
        inputs: &'a PrepareInputs,
        tasks: &'a TaskContext<'a>,
    ) -> Self {
        Self {
            module,
            inputs,
            tasks,
        }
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

    /// The task the preparation runs in: for its own tasks and timers.
    pub fn tasks(&self) -> &TaskContext<'a> {
        self.tasks
    }
}
