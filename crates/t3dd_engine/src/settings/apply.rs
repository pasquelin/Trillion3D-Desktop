//! The values of the foundation put in force (docs/design/core.md amendment 25 point 6): at
//! the start, then after each pass that changes a set, the facade hands the crates their plain
//! values: `apply_memory_settings`, `apply_journal_settings`, `apply_name_settings`,
//! `Registry::apply_settings`, `Scheduler::apply`. Only what a changed set feeds is applied;
//! nothing is computed again for a set that did not change.

use std::path::Path;

use t3dd_alloc::{MemoryRuleFacts, MemorySettingsValues, PressureWatcher, apply_memory_settings};
use t3dd_command::{CommandSettingsValues, Registry};
use t3dd_settings::{SettingSetDecl, SettingsRegistry};
use t3dd_tasks::Scheduler;
use t3dd_topology::CpuTopology;

use crate::settings::command::changed_fields;
use crate::settings::foundation::{JournalSettings, NameSettings, apply_channel_levels};
use crate::settings::memory::MEMORY_SETS;
use crate::settings::{
    command_core_sets, command_sets, foundation, is_one_of, memory_sets, resolved,
};
use crate::tasks::scheduler_config;

/// Which parts of the foundation a pass changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChangedParts {
    /// A set `memory.*`.
    pub memory: bool,
    /// `journal.*`.
    pub journal: bool,
    /// `name.*`.
    pub name: bool,
    /// A set of `t3dd_command`.
    pub command: bool,
    /// A set `task.*`.
    pub task: bool,
}

impl ChangedParts {
    /// Every part: what the start applies.
    pub const ALL: Self = Self {
        memory: true,
        journal: true,
        name: true,
        command: true,
        task: true,
    };

    /// Marks the part `set` feeds.
    pub fn mark(&mut self, set: &'static SettingSetDecl) {
        if is_one_of(set, MEMORY_SETS) {
            self.memory = true;
        } else if core::ptr::eq(set, JournalSettings::DECL) {
            self.journal = true;
        } else if core::ptr::eq(set, NameSettings::DECL) {
            self.name = true;
        } else if command_core_sets().any(|held| core::ptr::eq(held, set)) {
            self.command = true;
        } else if set.domain == t3dd_tasks::TASK_MODULE.0 || set.domain.starts_with("task.") {
            self.task = true;
        }
    }

    /// Whether a part changed.
    pub fn any(self) -> bool {
        self.memory || self.journal || self.name || self.command || self.task
    }
}

/// What the values of a version are put in force on, past the crates of layer 0.
pub struct Targets<'a> {
    /// The registry of commands.
    pub commands: &'a Registry,
    /// The scheduler.
    pub scheduler: &'a Scheduler,
    /// The topology the scheduler runs on.
    pub topology: &'a CpuTopology,
    /// The watcher of the pressure.
    pub pressure: &'a mut PressureWatcher,
    /// The fact `clock.resolution_ns`.
    pub resolution_ns: u64,
}

/// What the facade put in force last, to tell what a new version changes.
pub struct SocleInForce {
    /// The facts the memory rules read.
    pub memory_facts: MemoryRuleFacts,
    /// The values of `t3dd_command` in force.
    pub commands: CommandSettingsValues,
    /// The file of the journal in force.
    journal_file: String,
}

impl SocleInForce {
    /// The values the registry resolved, before any is in force.
    pub fn resolved(registry: &SettingsRegistry, memory_facts: MemoryRuleFacts) -> Self {
        Self {
            memory_facts,
            commands: command_sets(registry).values(),
            journal_file: String::new(),
        }
    }

    /// The plain values of the memory, on the facts in force.
    pub fn memory_values(&self, registry: &SettingsRegistry) -> MemorySettingsValues {
        memory_sets(registry).values(&self.memory_facts)
    }

    /// Puts in force the memory, the journal and the names: the crates of layer 0, before the
    /// scheduler and the commands are made.
    pub fn apply_layer_zero(&mut self, registry: &SettingsRegistry, parts: ChangedParts) {
        if parts.memory {
            apply_memory_settings(&self.memory_values(registry));
        }
        if parts.journal {
            let journal = foundation(registry).journal;
            t3dd_journal::apply_journal_settings(&journal.values());
            apply_channel_levels(&journal);
            if journal.file != self.journal_file {
                t3dd_journal::set_journal_file(
                    (!journal.file.is_empty()).then(|| Path::new(&journal.file)),
                );
                self.journal_file = journal.file;
            }
        }
        if parts.name {
            let names = resolved::<NameSettings>(registry, NameSettings::DECL);
            // The shards the table took: they change at the next start of the host only.
            let _shards = t3dd_collections::apply_name_settings(&names.values());
        }
    }

    /// Puts in force the values of the commands that changed.
    pub fn apply_commands(&mut self, registry: &SettingsRegistry, commands: &Registry) {
        let values = command_sets(registry).values();
        let changed = changed_fields(&self.commands, &values);
        if changed != t3dd_command::CommandSettingsChanged::default() {
            let _kept = commands.apply_settings(&values, &changed);
            self.commands = values;
        }
    }

    /// Puts in force what `parts` changed, the scheduler and the watcher of the pressure
    /// included; the errors of the scheduler are returned, nothing else applied by it.
    pub fn apply_changed(
        &mut self,
        registry: &SettingsRegistry,
        targets: Targets<'_>,
        parts: ChangedParts,
    ) -> Result<(), t3dd_tasks::TaskError> {
        self.apply_layer_zero(registry, parts);
        if parts.memory {
            // A value refused keeps the watcher on the values it had: the registry checked
            // them already, a refusal here is the watcher's own bound.
            let _kept = targets
                .pressure
                .apply_settings(&self.memory_values(registry));
        }
        if parts.command {
            self.apply_commands(registry, targets.commands);
        }
        if parts.task || parts.memory || parts.command {
            let memory = memory_sets(registry);
            let config = scheduler_config(
                registry,
                &memory,
                &command_sets(registry),
                targets.resolution_ns,
            );
            targets.scheduler.apply(&config, targets.topology)?;
        }
        Ok(())
    }
}
