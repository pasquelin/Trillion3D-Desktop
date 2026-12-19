//! The values of the foundation put in force: at the start, then after each pass that changes a
//! set, the facade hands the crates their plain values: `apply_memory_settings`,
//! `apply_journal_settings`, `apply_name_settings`, `Registry::apply_settings`, `Scheduler::apply`.
//! Only what a changed set feeds is applied; nothing is computed again for a set that did not
//! change.

use std::path::Path;

use t3dd_alloc::{MemoryRuleFacts, MemorySettingsValues, PressureWatcher, apply_memory_settings};
use t3dd_command::{CommandSettingsValues, Registry};
use t3dd_journal::JournalLevel;
use t3dd_settings::{SettingSetDecl, SettingsRegistry};
use t3dd_tasks::Scheduler;
use t3dd_topology::CpuTopology;

use crate::settings::command::{
    COMMAND_SETS, CommandEnvelopeSettings, CommandPlaySettings, CommandSettings, JobSettings,
};
use crate::settings::foundation::{
    EngineSettings, JournalSettings, NameSettings, ServiceOnlySettings, StopSettings,
    apply_channel_levels,
};
use crate::settings::memory::{
    MEMORY_SETS, MemoryArenaSettings, MemoryPressureSettings, MemorySets,
};
use crate::settings::{command_sets, is_one_of, memory_sets, resolved};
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
    /// A set the configuration of the scheduler reads: `task.*`, `memory.arena.*` (the policy
    /// of its arenas), `job.*` (its places for the jobs of the commands).
    pub scheduler: bool,
    /// A set the service loop reads itself: `engine.service_only.*`, `command.*` and
    /// `command.play.*` (the budget of a lot and of its boundary, the bounds of its main
    /// track).
    pub service_loop: bool,
    /// `memory.pressure.*`: when the loop reads the pressure.
    pub pressure: bool,
    /// `engine.*`: the delay after which work the scheduler refused is posted again
    /// (`engine.post_retry_us`), which both hosts read.
    pub post_retry: bool,
    /// `engine.stop.*`: the limit of the waits of the stop, which a host with a conductor reads
    /// once its settings are let go.
    pub stop: bool,
}

impl ChangedParts {
    /// Every part: what the start applies.
    pub const ALL: Self = Self {
        memory: true,
        journal: true,
        name: true,
        command: true,
        scheduler: true,
        service_loop: true,
        pressure: true,
        post_retry: true,
        stop: true,
    };

    /// Marks the parts `set` feeds.
    pub fn mark(&mut self, set: &'static SettingSetDecl) {
        let is = |held: &'static SettingSetDecl| core::ptr::eq(held, set);
        if is_one_of(set, MEMORY_SETS) {
            self.memory = true;
            self.scheduler |= is(MemoryArenaSettings::DECL);
            self.pressure |= is(MemoryPressureSettings::DECL);
        } else if is(JournalSettings::DECL) {
            self.journal = true;
        } else if is(NameSettings::DECL) {
            self.name = true;
        } else if is(ServiceOnlySettings::DECL) {
            self.service_loop = true;
        } else if is(EngineSettings::DECL) {
            // The loop without a track reads the delay again with its own settings.
            self.post_retry = true;
            self.service_loop = true;
        } else if is(StopSettings::DECL) {
            self.stop = true;
        } else if is_one_of(set, COMMAND_SETS) {
            // `command.play.*` feeds the boundary alone, `command.envelope.*` is fixed by the
            // build: neither feeds the values of the registry of commands.
            self.command |= !is(CommandPlaySettings::DECL) && !is(CommandEnvelopeSettings::DECL);
            self.scheduler |= is(JobSettings::DECL);
            self.service_loop |= is(CommandSettings::DECL) || is(CommandPlaySettings::DECL);
        } else if is_one_of(set, t3dd_tasks::TASK_SETS) {
            self.scheduler = true;
        }
    }

    /// Whether a part the foundation puts in force changed: the memory, the journal, the
    /// names, the commands, the scheduler; the loop's own settings and the reading of the
    /// pressure are the loop's.
    pub fn foundation_changed(self) -> bool {
        self.memory || self.journal || self.name || self.command || self.scheduler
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
pub struct FoundationInForce {
    /// The facts the memory rules read.
    pub memory_facts: MemoryRuleFacts,
    /// The values of `t3dd_command` in force.
    pub commands: CommandSettingsValues,
    /// The file of the journal in force.
    journal_file: String,
    /// The levels of the channels of the journal in force, by the order of their keys.
    channel_levels: Vec<JournalLevel>,
}

/// What a pass put in force of the memory: its values, for the watcher of the pressure and the
/// interval of its reading.
pub type MemoryInForce = Option<MemorySettingsValues>;

/// What putting in force the sets a pass changed did.
pub struct Applied {
    /// The values of the memory put in force, when a set `memory.*` changed: given whatever the
    /// scheduler said of its configuration.
    pub memory: MemoryInForce,
    /// What the scheduler said of its configuration; `Ok` when no set it reads changed. Refused,
    /// it kept the configuration and the topology it had.
    pub scheduler: Result<(), t3dd_tasks::TaskError>,
}

impl FoundationInForce {
    /// The values the registry resolved, before any is in force: `commands`, the values of
    /// `t3dd_command` the start computed already.
    pub fn resolved(memory_facts: MemoryRuleFacts, commands: CommandSettingsValues) -> Self {
        Self {
            memory_facts,
            commands,
            journal_file: String::new(),
            channel_levels: Vec::new(),
        }
    }

    /// Whether the host asked the journal for a file (`journal.file`), which its stop closes.
    pub fn holds_journal_file(&self) -> bool {
        !self.journal_file.is_empty()
    }

    /// Puts in force the values of the memory the sets `memory` give: a crate of layer 0, before
    /// the scheduler and the commands are made. Returns them.
    pub fn apply_memory(&self, memory: &MemorySets) -> MemorySettingsValues {
        let values = memory.values(&self.memory_facts);
        apply_memory_settings(&values);
        values
    }

    /// Puts in force the journal and the names, when `parts` says they changed: the other
    /// crates of layer 0.
    pub fn apply_journal_and_names(&mut self, registry: &SettingsRegistry, parts: ChangedParts) {
        if parts.journal {
            let journal = resolved::<JournalSettings>(registry, JournalSettings::DECL);
            t3dd_journal::apply_journal_settings(&journal.values());
            // The levels of the channels only when one changed: a change of the file alone
            // looks no channel up.
            if journal.level.as_slice() != self.channel_levels.as_slice() {
                apply_channel_levels(&journal);
                self.channel_levels = journal.level.as_slice().to_vec();
            }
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
        let changed = t3dd_command::CommandSettingsChanged::between(&self.commands, &values);
        if changed != t3dd_command::CommandSettingsChanged::NONE {
            let _kept = commands.apply_settings(&values, &changed);
            self.commands = values;
        }
    }

    /// Puts in force what `parts` changed, the scheduler and the watcher of the pressure
    /// included: the values of the memory put in force are returned whatever the scheduler
    /// said, with what it said. The sets of the memory are resolved once.
    pub fn apply_changed(
        &mut self,
        registry: &SettingsRegistry,
        targets: Targets<'_>,
        parts: ChangedParts,
    ) -> Applied {
        let sets = (parts.memory || parts.scheduler).then(|| memory_sets(registry));
        let memory = sets
            .as_ref()
            .filter(|_| parts.memory)
            .map(|sets| self.apply_memory(sets));
        self.apply_journal_and_names(registry, parts);
        if let Some(values) = &memory
            && let Err(refused) = targets.pressure.apply_settings(values)
        {
            // The registry refuses at the write what the watcher refuses: should one still come,
            // the watcher keeps the values it had, and the journal says it.
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the watcher of the pressure kept its values: {}",
                refused.to_string()
            );
        }
        if parts.command {
            self.apply_commands(registry, targets.commands);
        }
        let scheduler = match &sets {
            Some(sets) if parts.scheduler => {
                let config = scheduler_config(registry, sets, targets.resolution_ns);
                targets.scheduler.apply(&config, targets.topology).map(drop)
            }
            _ => Ok(()),
        };
        Applied { memory, scheduler }
    }
}
