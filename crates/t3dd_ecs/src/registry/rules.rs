//! The values a world is made with (`EcsRules`, `EcsFacts`), drawn from the settings of the
//! world (`crate::settings`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9 and `003-architecture-crates-identites-et-stockage.md` precision 25), and the rules of those
//! whose default depends on the machine: pure functions of the facts read at start
//! (DEC-105), written once here, which the declarations run on the facts of the registry.
//!
//! No default and no bound is written here: each is read from the declaration of its setting
//! (its associated constants), never copied.

use core::ops::RangeInclusive;

use t3dd_settings::SettingRef;

use crate::deferred::AuthorityCheck;
use crate::registry::error::{BoundValue, EcsError};
use crate::settings::{
    EcsApplySettings, EcsArchetypeSettings, EcsAuthoritySettings, EcsChunkSettings,
    EcsEntitySettings, EcsEventsSettings, EcsLogSettings, EcsSettings,
};

/// Fixed (format): the upper bound of `ecs.entity.max`, 2³² − 1 − 2¹⁶, under the indexes the
/// table never hands out: `u32::MAX` (`EntityHandle::DANGLING` and the pending entities of
/// the lanes) and the 2¹⁶ indexes just under it (the local references of a creation batch,
/// one per section, `MOST_SECTIONS`); the highest index handed out, `ENTITY_MAX_MAX - 1`, is
/// the one below them. The declaration of the setting reads it.
pub(crate) const ENTITY_MAX_MAX: u32 = u32::MAX - crate::deferred::lanes::MOST_SECTIONS;

/// What the rules of the world read of the machine and of the other designs, at start.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EcsFacts {
    /// The smallest first-level data cache among the levels of cores that carry frame
    /// workers (`cpu.levels`), when the system says it.
    pub l1d_bytes: Option<u32>,
    /// The memory page of the machine (`memory.page_bytes`).
    pub page_bytes: u32,
    /// The memory allowed to the process (`memory.allowed_bytes`).
    pub allowed_bytes: u64,
    /// Whether memory given back returns to the system (`memory.returns_to_system`): false in
    /// WebAssembly, whose memory never shrinks.
    pub returns_to_system: bool,
    /// The memory budget of the engine (`memory.budget_bytes`), under which the reserves of
    /// the world are kept.
    pub memory_budget_bytes: u64,
    /// The backlog of a batch of steps (`frame.sim.max_backlog_ticks`).
    pub max_backlog_ticks: u32,
    /// The nominal duration of a step, in nanoseconds (`frame.sim.rate_hz`): what the budget
    /// of a creation batch of a service is a fraction of (`ecs.apply.batch_budget_fraction`).
    pub step_nanos: u64,
}

impl EcsFacts {
    /// Fixed (structure): the fewest nanoseconds of a step. A step that lasts nothing would give
    /// the batches of a service no budget.
    const LEAST_STEP_NANOS: u64 = 1;

    /// Refuses (`RulesOutOfRange`) a step that lasts nothing; the other facts are taken as read.
    pub(crate) fn check(&self) -> Result<(), EcsError> {
        if self.step_nanos >= Self::LEAST_STEP_NANOS {
            return Ok(());
        }
        Err(EcsError::RulesOutOfRange {
            setting: "step_nanos",
            value: BoundValue::Whole(self.step_nanos),
            min: BoundValue::Whole(Self::LEAST_STEP_NANOS),
            max: BoundValue::Whole(u64::MAX),
        })
    }
}

/// The values a world is made with: the settings `ecs.*` of §9 that are plain values, and the
/// facts their rules read (`EcsRules::from_settings`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EcsRules {
    /// `ecs.chunk.target_bytes`: the target size of a chunk, in bytes, where it comes from
    /// said by its form: `None` leaves it to the rule, which the world runs on its facts, on
    /// `chunk_l1_fraction` and on the first-level cache read or, unread, on
    /// `chunk_unread_l1d_bytes` (`with_rules`, `chunk_target`), unless the registry ran it
    /// already (`chunk_ruled_bytes`): what a host gives when the registry says the value it
    /// resolved is the rule's (its provenance), so that a fallback is said as one; `Some` a size
    /// given, an author's (`from_settings`), even when the rule gives the same.
    pub chunk_target_bytes: Option<u32>,
    /// The size the registry resolved by the rule of `ecs.chunk.target_bytes`, the limits of the
    /// platform applied: read only while `chunk_target_bytes` is left to the rule, and `None`
    /// when the world runs the rule itself (`chunk_size_by_rule`).
    pub chunk_ruled_bytes: Option<u32>,
    /// `ecs.chunk.l1_fraction`: the share of the first-level cache a chunk aims at.
    pub chunk_l1_fraction: f64,
    /// `ecs.chunk.min_rows`.
    pub chunk_min_rows: u32,
    /// `ecs.chunk.max_rows`.
    pub chunk_max_rows: u32,
    /// `ecs.chunk.spare_per_column`: the emptied chunks each column keeps at `trim`.
    pub chunk_spare_per_column: u32,
    /// `ecs.chunk.unread_l1d_bytes`: the first-level cache the chunk rule takes when the
    /// fact is missing.
    pub chunk_unread_l1d_bytes: u32,
    /// `ecs.entity.max`: the most entities the table holds.
    pub entity_max: u32,
    /// `ecs.entity.block_entries`: the entries of a block of the table of entities.
    pub entity_block_entries: u32,
    /// `ecs.apply.batch_budget_fraction`.
    pub apply_batch_budget_fraction: f64,
    /// `ecs.apply.world_batch_rows_per_step`.
    pub world_batch_rows_per_step: u32,
    /// `ecs.apply.world_batch_bytes_per_step`.
    pub world_batch_bytes_per_step: u64,
    /// `ecs.log.max_bytes`.
    pub log_max_bytes: u64,
    /// `ecs.log.retained_ticks` as written; `None`: the rule `auto`, which the world applies
    /// on the facts of its step (`log_window`). The window applied is a state of the world.
    pub log_retained_ticks: Option<u32>,
    /// `ecs.log.retained_backlog_factor`: the factor of the rule `auto` of the steps kept.
    pub log_retained_backlog_factor: u32,
    /// `ecs.archetype.warn_tail_fraction`.
    pub archetype_warn_tail_fraction: f64,
    /// `ecs.archetype.warn_tail_min_bytes`: the fewest bytes left empty that warn.
    pub archetype_warn_tail_min_bytes: u64,
    /// `ecs.events.retention_steps`.
    pub events_retention_steps: u32,
    /// `ecs.authority.check`: the mode of authority the world is made in.
    pub authority_check: AuthorityCheck,
    /// The facts the rules read.
    pub facts: EcsFacts,
}

impl EcsRules {
    /// The values of `values`, the settings of the world as the registry resolved them, the
    /// value of a rule of the machine like an author's (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 point
    /// 20). The facts are kept for the world (its page, its step, its memory) and give the
    /// rule `auto` of the steps the log keeps when `ecs.log.retained_ticks` is empty
    /// (`log_window`).
    pub fn from_settings(values: &EcsSettings, facts: EcsFacts) -> Self {
        let EcsSettings {
            chunk,
            entity,
            apply,
            log,
            archetype,
            events,
            authority,
            ..
        } = values;
        Self {
            chunk_target_bytes: Some(chunk.target_bytes),
            chunk_ruled_bytes: None,
            chunk_l1_fraction: chunk.l1_fraction,
            chunk_min_rows: chunk.min_rows,
            chunk_max_rows: chunk.max_rows,
            chunk_spare_per_column: chunk.spare_per_column,
            chunk_unread_l1d_bytes: chunk.unread_l1d_bytes,
            entity_max: entity.max,
            entity_block_entries: entity.block_entries,
            apply_batch_budget_fraction: apply.batch_budget_fraction,
            world_batch_rows_per_step: apply.world_batch_rows_per_step,
            world_batch_bytes_per_step: apply.world_batch_bytes_per_step,
            log_max_bytes: log.max_bytes,
            log_retained_ticks: log.retained_ticks,
            log_retained_backlog_factor: log.retained_backlog_factor,
            archetype_warn_tail_fraction: archetype.warn_tail_fraction,
            archetype_warn_tail_min_bytes: archetype.warn_tail_min_bytes,
            events_retention_steps: events.retention_steps,
            authority_check: authority.check,
            facts,
        }
    }

    /// These rules, the size of a chunk they give said to come from its rule: what a host calls
    /// on the values of a registry that says so (`SettingsRegistry::running_by_rule`,
    /// `PublishedCopies::by_rule`). The size stays the one resolved.
    #[must_use]
    pub fn chunk_size_by_rule(self) -> Self {
        Self {
            chunk_target_bytes: None,
            chunk_ruled_bytes: self.chunk_size_resolved(),
            ..self
        }
    }

    /// The size of a chunk these rules hold, given or resolved by the registry; `None` when the
    /// world runs the rule.
    const fn chunk_size_resolved(&self) -> Option<u32> {
        match self.chunk_target_bytes {
            Some(given) => Some(given),
            None => self.chunk_ruled_bytes,
        }
    }

    /// The values of a world without a registry: every default of the declarations, and the
    /// two rules of the machine run on `facts` by the functions the declarations name (the
    /// target size of a chunk, left to `chunk_target_bytes_rule`, and the bound of the log,
    /// `log_max_bytes_rule`); the steps the log keeps take the rule `auto`, as an empty
    /// `ecs.log.retained_ticks` does. The `Default` of the settings alone would give the
    /// values of a machine that tells nothing.
    pub fn with_rules(facts: EcsFacts) -> Self {
        let settings = EcsSettings::default();
        let log = &settings.log;
        Self {
            chunk_target_bytes: None,
            log_max_bytes: log_max_bytes_rule(
                facts.allowed_bytes,
                log.memory_fraction,
                log.derived_floor_bytes,
                log.derived_cap_bytes,
            ),
            ..Self::from_settings(&settings, facts)
        }
    }

    /// Whether the chunk rule read the first-level cache, or took `chunk_unread_l1d_bytes`.
    pub const fn chunk_rule_read_the_cache(&self) -> bool {
        self.facts.l1d_bytes.is_some()
    }

    /// The steps the structure log keeps: the value written, or the rule `auto` on the backlog
    /// of the facts (`ecs.log.retained_backlog_factor` times `frame.sim.max_backlog_ticks`).
    pub fn log_window(&self) -> u32 {
        self.log_retained_ticks.unwrap_or_else(|| {
            log_retained_ticks_rule(
                self.facts.max_backlog_ticks,
                self.log_retained_backlog_factor,
            )
        })
    }

    /// The target size of a chunk: the value set or resolved by the registry, taken as it is,
    /// or the rule on
    /// `chunk_l1_fraction` and the first-level cache read, which never goes under the page read.
    pub fn chunk_target(&self) -> u32 {
        self.chunk_size_resolved().unwrap_or_else(|| {
            chunk_target_bytes_rule(
                self.chunk_l1_fraction,
                self.facts.l1d_bytes,
                self.chunk_unread_l1d_bytes,
                self.facts.page_bytes,
            )
        })
    }

    /// Judges the rules by the declarations of their settings
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
    /// precision 25 point 21 (a),
    /// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
    /// `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 14): the first value
    /// out of the range its setting declares is refused with that range (`ecs.rules_out_of_range`),
    /// a real that is not a number too, and so is a least count of rows above the most (REG-6).
    /// What a world is made with and what `World::apply_rules` takes: never brought back within its
    /// bounds in silence. A target size of a chunk under the page read, within its range, is taken
    /// as it is.
    pub fn check(&self) -> Result<(), EcsError> {
        // Every field named, so that a field added to the rules stops the compilation until it
        // is judged here: the mode of authority is a choice without a range.
        let Self {
            chunk_target_bytes: _,
            chunk_ruled_bytes: _,
            chunk_l1_fraction,
            chunk_min_rows,
            chunk_max_rows,
            chunk_spare_per_column,
            chunk_unread_l1d_bytes,
            entity_max,
            entity_block_entries,
            apply_batch_budget_fraction,
            world_batch_rows_per_step,
            world_batch_bytes_per_step,
            log_max_bytes,
            log_retained_ticks,
            log_retained_backlog_factor,
            archetype_warn_tail_fraction,
            archetype_warn_tail_min_bytes,
            events_retention_steps,
            authority_check: _,
            facts,
        } = *self;
        facts.check()?;
        if let Some(target) = self.chunk_size_resolved() {
            narrow(
                EcsChunkSettings::TARGET_BYTES,
                target,
                &EcsChunkSettings::TARGET_BYTES_RANGE,
            )?;
        }
        real(
            EcsChunkSettings::L1_FRACTION,
            chunk_l1_fraction,
            &EcsChunkSettings::L1_FRACTION_RANGE,
        )?;
        narrow(
            EcsChunkSettings::MIN_ROWS,
            chunk_min_rows,
            &EcsChunkSettings::MIN_ROWS_RANGE,
        )?;
        narrow(
            EcsChunkSettings::MAX_ROWS,
            chunk_max_rows,
            &EcsChunkSettings::MAX_ROWS_RANGE,
        )?;
        // The fewest rows stay at or under the most: refused with the range that leaves them.
        narrow(
            EcsChunkSettings::MIN_ROWS,
            chunk_min_rows,
            &(*EcsChunkSettings::MIN_ROWS_RANGE.start()..=chunk_max_rows),
        )?;
        narrow(
            EcsChunkSettings::SPARE_PER_COLUMN,
            chunk_spare_per_column,
            &EcsChunkSettings::SPARE_PER_COLUMN_RANGE,
        )?;
        narrow(
            EcsChunkSettings::UNREAD_L1D_BYTES,
            chunk_unread_l1d_bytes,
            &EcsChunkSettings::UNREAD_L1D_BYTES_RANGE,
        )?;
        narrow(
            EcsEntitySettings::MAX,
            entity_max,
            &EcsEntitySettings::MAX_RANGE,
        )?;
        narrow(
            EcsEntitySettings::BLOCK_ENTRIES,
            entity_block_entries,
            &EcsEntitySettings::BLOCK_ENTRIES_RANGE,
        )?;
        real(
            EcsApplySettings::BATCH_BUDGET_FRACTION,
            apply_batch_budget_fraction,
            &EcsApplySettings::BATCH_BUDGET_FRACTION_RANGE,
        )?;
        narrow(
            EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP,
            world_batch_rows_per_step,
            &EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP_RANGE,
        )?;
        whole(
            EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP,
            world_batch_bytes_per_step,
            &EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP_RANGE,
        )?;
        whole(
            EcsLogSettings::MAX_BYTES,
            log_max_bytes,
            &EcsLogSettings::MAX_BYTES_RANGE,
        )?;
        if let Some(ticks) = log_retained_ticks {
            narrow(
                EcsLogSettings::RETAINED_TICKS,
                ticks,
                &EcsLogSettings::RETAINED_TICKS_RANGE,
            )?;
        }
        narrow(
            EcsLogSettings::RETAINED_BACKLOG_FACTOR,
            log_retained_backlog_factor,
            &EcsLogSettings::RETAINED_BACKLOG_FACTOR_RANGE,
        )?;
        real(
            EcsArchetypeSettings::WARN_TAIL_FRACTION,
            archetype_warn_tail_fraction,
            &EcsArchetypeSettings::WARN_TAIL_FRACTION_RANGE,
        )?;
        whole(
            EcsArchetypeSettings::WARN_TAIL_MIN_BYTES,
            archetype_warn_tail_min_bytes,
            &EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_RANGE,
        )?;
        narrow(
            EcsEventsSettings::RETENTION_STEPS,
            events_retention_steps,
            &EcsEventsSettings::RETENTION_STEPS_RANGE,
        )
    }
}

/// The refusal of `value` of `setting`, out of the range from `min` to `max`: the setting, as
/// its declaration names it, the value and the range, formed on the refusal only.
fn refusal<T: Copy>(
    setting: SettingRef,
    value: T,
    range: &RangeInclusive<T>,
    bound: impl Fn(T) -> BoundValue,
) -> EcsError {
    EcsError::RulesOutOfRange {
        setting: setting.name(),
        value: bound(value),
        min: bound(*range.start()),
        max: bound(*range.end()),
    }
}

/// Refuses a whole `value` of `setting` out of `range`, with that range.
fn whole(setting: SettingRef, value: u64, range: &RangeInclusive<u64>) -> Result<(), EcsError> {
    if range.contains(&value) {
        Ok(())
    } else {
        Err(refusal(setting, value, range, BoundValue::Whole))
    }
}

/// `whole`, for a setting of 32 bits.
fn narrow(setting: SettingRef, value: u32, range: &RangeInclusive<u32>) -> Result<(), EcsError> {
    whole(
        setting,
        u64::from(value),
        &(u64::from(*range.start())..=u64::from(*range.end())),
    )
}

/// Refuses a real `value` of `setting` out of `range`, or that is not a number, with that range.
fn real(setting: SettingRef, value: f64, range: &RangeInclusive<f64>) -> Result<(), EcsError> {
    if range.contains(&value) {
        Ok(())
    } else {
        Err(refusal(setting, value, range, BoundValue::Real))
    }
}

/// `ecs.chunk.target_bytes`: the greatest power of two at or below `l1_fraction` × the
/// first-level data cache of the frame workers (`unread_l1d_bytes` when the fact is
/// missing), between one page and the upper bound of the setting, and never under the start
/// of its range. 64 KiB for a cache of 128 KiB at one half, 16 KiB for one of 32 or 48 KiB.
/// The share is made whole by `fraction_of`, with its tolerance.
pub(crate) fn chunk_target_bytes_rule(
    l1_fraction: f64,
    l1d_bytes: Option<u32>,
    unread_l1d_bytes: u32,
    page_bytes: u32,
) -> u32 {
    let least = *EcsChunkSettings::TARGET_BYTES_RANGE.start();
    let most = *EcsChunkSettings::TARGET_BYTES_RANGE.end();
    let wanted = fraction_of(
        u64::from(l1d_bytes.unwrap_or(unread_l1d_bytes)),
        l1_fraction,
    );
    let size = power_of_two_at_or_below(u32::try_from(wanted).unwrap_or(most).min(most));
    size.max(page_bytes.min(most).next_power_of_two().min(most))
        .max(least)
}

/// The rows of a chunk of an archetype whose dense row weighs `row_bytes`: the greatest power
/// of two whose rows fit in `target_bytes`, between `min_rows` and `max_rows` (each rounded
/// down to a power of two, at least one: `power_of_two_at_or_below`), judged by the world
/// (`EcsRules::check`: at least one, the fewest at most the most). A power of two, so that the
/// chunk and the row are drawn from a row of the archetype by a shift and a mask; an archetype
/// of markers only takes `max_rows`.
pub(crate) fn rows_per_chunk_rule(
    target_bytes: u32,
    row_bytes: usize,
    min_rows: u32,
    max_rows: u32,
) -> u32 {
    let floor = power_of_two_at_or_below(min_rows);
    let ceiling = power_of_two_at_or_below(max_rows);
    let fitting = match u32::try_from(row_bytes) {
        Ok(0) => ceiling,
        Ok(bytes) => power_of_two_at_or_below(target_bytes / bytes),
        // A row larger than any chunk: the fewest rows.
        Err(_) => floor,
    };
    // The floor first, then the ceiling: never a panic, whatever a caller passes.
    fitting.max(floor).min(ceiling)
}

/// The greatest power of two at or below `value` (at least one).
const fn power_of_two_at_or_below(value: u32) -> u32 {
    if value == 0 {
        1
    } else {
        1 << (u32::BITS - 1 - value.leading_zeros())
    }
}

/// `ecs.log.max_bytes`: `memory_fraction` of the memory allowed to the process, between
/// `floor_bytes` and `cap_bytes` (16 MiB for 16 GiB allowed, at the defaults).
pub(crate) fn log_max_bytes_rule(
    allowed_bytes: u64,
    memory_fraction: f64,
    floor_bytes: u64,
    cap_bytes: u64,
) -> u64 {
    // The floor last: it wins over a cap under it, which the declaration refuses.
    fraction_of(allowed_bytes, memory_fraction)
        .min(cap_bytes)
        .max(floor_bytes)
}

/// The share `fraction` of a whole `count` (bytes, nanoseconds), the one writing of a share of
/// the rules of the ECS: rounded down to a whole unit after the tolerance of
/// `t3dd_base::noise::whole_of` (5 × 10⁻¹⁰ in absolute: a product a hair under a whole number
/// gives that number only below about 2²², where the error of a product stays under it; above,
/// the product is rounded down as it falls) and saturated: under zero, or not a number, gives
/// 0; past `u64::MAX`, `u64::MAX`. `count` is read as a real exactly up to 2⁵³, rounded to the
/// nearest real past it (`t3dd_base::noise::real`): a share of a power of two, such as the
/// default 1/1 024 of the log, is then exact to the unit.
pub(crate) fn fraction_of(count: u64, fraction: f64) -> u64 {
    t3dd_base::noise::whole_of(t3dd_base::noise::real(count) * fraction)
}

/// `ecs.log.retained_ticks` = `auto`: `factor` times `frame.sim.max_backlog_ticks`, within the
/// bounds its declaration gives (32 at 120 steps per second, whose backlog is 16).
pub(crate) fn log_retained_ticks_rule(max_backlog_ticks: u32, factor: u32) -> u32 {
    max_backlog_ticks.saturating_mul(factor).clamp(
        *EcsLogSettings::RETAINED_TICKS_RANGE.start(),
        *EcsLogSettings::RETAINED_TICKS_RANGE.end(),
    )
}

/// A field of `EcsRules`, the facts counted as one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RuleField {
    /// `ecs.chunk.target_bytes`.
    ChunkTargetBytes,
    /// `ecs.chunk.l1_fraction`.
    ChunkL1Fraction,
    /// `ecs.chunk.min_rows`.
    ChunkMinRows,
    /// `ecs.chunk.max_rows`.
    ChunkMaxRows,
    /// `ecs.chunk.spare_per_column`.
    ChunkSparePerColumn,
    /// `ecs.chunk.unread_l1d_bytes`.
    ChunkUnreadL1dBytes,
    /// `ecs.entity.max`.
    EntityMax,
    /// `ecs.entity.block_entries`.
    EntityBlockEntries,
    /// `ecs.apply.batch_budget_fraction`.
    ApplyBatchBudgetFraction,
    /// `ecs.apply.world_batch_rows_per_step`.
    WorldBatchRowsPerStep,
    /// `ecs.apply.world_batch_bytes_per_step`.
    WorldBatchBytesPerStep,
    /// `ecs.log.max_bytes`.
    LogMaxBytes,
    /// `ecs.log.retained_ticks` as written, or the rule `auto`.
    LogRetainedTicks,
    /// `ecs.log.retained_backlog_factor`.
    LogRetainedBacklogFactor,
    /// `ecs.archetype.warn_tail_fraction`.
    ArchetypeWarnTailFraction,
    /// `ecs.archetype.warn_tail_min_bytes`.
    ArchetypeWarnTailMinBytes,
    /// `ecs.events.retention_steps`.
    EventsRetentionSteps,
    /// `ecs.authority.check`.
    AuthorityCheck,
    /// The facts the rules read.
    Facts,
}

/// When a new value of a field takes effect in a world that runs (`013-surface-de-commande.md` precision 25 point 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Moment {
    /// At the step that follows the boundary that applied it.
    Now,
    /// At the next step (`next_boundary`).
    NextStep,
    /// For the archetypes created after it.
    NewArchetypes,
    /// At the reload of the world, a new world: kept and said pending until then.
    AtReload,
    /// At the reload of the graph of its steps (`ecs.authority.check`): kept and said pending
    /// while a graph is bound, taken as soon as none is.
    AtGraphReload,
}

impl RuleField {
    /// Every field, in the order of `EcsRules`.
    pub const ALL: &'static [Self] = &[
        Self::ChunkTargetBytes,
        Self::ChunkL1Fraction,
        Self::ChunkMinRows,
        Self::ChunkMaxRows,
        Self::ChunkSparePerColumn,
        Self::ChunkUnreadL1dBytes,
        Self::EntityMax,
        Self::EntityBlockEntries,
        Self::ApplyBatchBudgetFraction,
        Self::WorldBatchRowsPerStep,
        Self::WorldBatchBytesPerStep,
        Self::LogMaxBytes,
        Self::LogRetainedTicks,
        Self::LogRetainedBacklogFactor,
        Self::ArchetypeWarnTailFraction,
        Self::ArchetypeWarnTailMinBytes,
        Self::EventsRetentionSteps,
        Self::AuthorityCheck,
        Self::Facts,
    ];

    /// The setting the field is drawn from; `None` for the facts: what `world.status` names a
    /// field that waits by. A `match` without a default arm, so that a variant added stops the
    /// compilation here until its setting is said.
    pub(crate) const fn setting(self) -> Option<SettingRef> {
        Some(match self {
            Self::ChunkTargetBytes => EcsChunkSettings::TARGET_BYTES,
            Self::ChunkL1Fraction => EcsChunkSettings::L1_FRACTION,
            Self::ChunkMinRows => EcsChunkSettings::MIN_ROWS,
            Self::ChunkMaxRows => EcsChunkSettings::MAX_ROWS,
            Self::ChunkSparePerColumn => EcsChunkSettings::SPARE_PER_COLUMN,
            Self::ChunkUnreadL1dBytes => EcsChunkSettings::UNREAD_L1D_BYTES,
            Self::EntityMax => EcsEntitySettings::MAX,
            Self::EntityBlockEntries => EcsEntitySettings::BLOCK_ENTRIES,
            Self::ApplyBatchBudgetFraction => EcsApplySettings::BATCH_BUDGET_FRACTION,
            Self::WorldBatchRowsPerStep => EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP,
            Self::WorldBatchBytesPerStep => EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP,
            Self::LogMaxBytes => EcsLogSettings::MAX_BYTES,
            Self::LogRetainedTicks => EcsLogSettings::RETAINED_TICKS,
            Self::LogRetainedBacklogFactor => EcsLogSettings::RETAINED_BACKLOG_FACTOR,
            Self::ArchetypeWarnTailFraction => EcsArchetypeSettings::WARN_TAIL_FRACTION,
            Self::ArchetypeWarnTailMinBytes => EcsArchetypeSettings::WARN_TAIL_MIN_BYTES,
            Self::EventsRetentionSteps => EcsEventsSettings::RETENTION_STEPS,
            Self::AuthorityCheck => EcsAuthoritySettings::CHECK,
            Self::Facts => return None,
        })
    }

    /// When a new value of the field takes effect.
    const fn moment(self) -> Moment {
        match self {
            Self::ChunkSparePerColumn
            | Self::ApplyBatchBudgetFraction
            | Self::LogMaxBytes
            | Self::LogRetainedTicks
            | Self::LogRetainedBacklogFactor
            | Self::ArchetypeWarnTailFraction
            | Self::ArchetypeWarnTailMinBytes
            | Self::Facts => Moment::Now,
            Self::WorldBatchRowsPerStep | Self::WorldBatchBytesPerStep => Moment::NextStep,
            Self::ChunkTargetBytes
            | Self::ChunkL1Fraction
            | Self::ChunkMinRows
            | Self::ChunkMaxRows
            | Self::ChunkUnreadL1dBytes => Moment::NewArchetypes,
            Self::EntityMax | Self::EntityBlockEntries | Self::EventsRetentionSteps => {
                Moment::AtReload
            }
            // Taken when no graph is bound: the systems of the authority leave or enter it.
            Self::AuthorityCheck => Moment::AtGraphReload,
        }
    }

    /// Whether the field differs between `old` and `new`; a real compared by its bits.
    fn differs(self, old: &EcsRules, new: &EcsRules) -> bool {
        let real = |a: f64, b: f64| a.to_bits() != b.to_bits();
        match self {
            // The size, never where it comes from: the same size, given now or left to the rule,
            // moves nothing. Two sizes the world rules itself move by the inputs of the rule,
            // each a field of its own.
            Self::ChunkTargetBytes => {
                (old.chunk_size_resolved().is_some() || new.chunk_size_resolved().is_some())
                    && old.chunk_target() != new.chunk_target()
            }
            Self::ChunkL1Fraction => real(old.chunk_l1_fraction, new.chunk_l1_fraction),
            Self::ChunkMinRows => old.chunk_min_rows != new.chunk_min_rows,
            Self::ChunkMaxRows => old.chunk_max_rows != new.chunk_max_rows,
            Self::ChunkSparePerColumn => old.chunk_spare_per_column != new.chunk_spare_per_column,
            Self::ChunkUnreadL1dBytes => old.chunk_unread_l1d_bytes != new.chunk_unread_l1d_bytes,
            Self::EntityMax => old.entity_max != new.entity_max,
            Self::EntityBlockEntries => old.entity_block_entries != new.entity_block_entries,
            Self::ApplyBatchBudgetFraction => real(
                old.apply_batch_budget_fraction,
                new.apply_batch_budget_fraction,
            ),
            Self::WorldBatchRowsPerStep => {
                old.world_batch_rows_per_step != new.world_batch_rows_per_step
            }
            Self::WorldBatchBytesPerStep => {
                old.world_batch_bytes_per_step != new.world_batch_bytes_per_step
            }
            Self::LogMaxBytes => old.log_max_bytes != new.log_max_bytes,
            Self::LogRetainedTicks => old.log_retained_ticks != new.log_retained_ticks,
            Self::LogRetainedBacklogFactor => {
                old.log_retained_backlog_factor != new.log_retained_backlog_factor
            }
            Self::ArchetypeWarnTailFraction => real(
                old.archetype_warn_tail_fraction,
                new.archetype_warn_tail_fraction,
            ),
            Self::ArchetypeWarnTailMinBytes => {
                old.archetype_warn_tail_min_bytes != new.archetype_warn_tail_min_bytes
            }
            Self::EventsRetentionSteps => old.events_retention_steps != new.events_retention_steps,
            Self::AuthorityCheck => old.authority_check != new.authority_check,
            Self::Facts => old.facts != new.facts,
        }
    }
}

t3dd_base::define_flags! {
    /// One bit per field of `EcsRules` (`RuleField`): the fields a change of the rules touched.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct RuleFields(u32) of RuleField;
}

/// What a new version of the rules of a world changes, by the moment each change takes
/// effect (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 point 2): plain bits, recopied in place, nothing
/// allocated.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RulesApplied {
    /// The fields that take effect at the step that follows the boundary.
    pub now: RuleFields,
    /// The fields that take effect at the next step.
    pub next_step: RuleFields,
    /// The fields the archetypes created from now on follow; the others keep theirs.
    pub new_archetypes: RuleFields,
    /// The fields kept and said pending until the world is reloaded.
    pub at_reload: RuleFields,
    /// The fields kept and said pending while a graph is bound, taken as soon as none is: the
    /// mode of authority (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 point 31 (c)).
    pub at_graph_reload: RuleFields,
}

impl RulesApplied {
    /// The fields that differ from `old` to `new`, each at the moment it takes effect.
    pub fn between(old: &EcsRules, new: &EcsRules) -> Self {
        let mut applied = Self::default();
        for &field in RuleField::ALL {
            if !field.differs(old, new) {
                continue;
            }
            let moment = match field.moment() {
                Moment::Now => &mut applied.now,
                Moment::NextStep => &mut applied.next_step,
                Moment::NewArchetypes => &mut applied.new_archetypes,
                Moment::AtReload => &mut applied.at_reload,
                Moment::AtGraphReload => &mut applied.at_graph_reload,
            };
            *moment = moment.with(field);
        }
        applied
    }

    /// Whether nothing changed: what the tests read.
    #[cfg(test)]
    pub(crate) const fn is_empty(&self) -> bool {
        self.now.is_empty()
            && self.next_step.is_empty()
            && self.new_archetypes.is_empty()
            && self.at_reload.is_empty()
            && self.at_graph_reload.is_empty()
    }

    /// Every field these say, whatever its moment.
    pub const fn fields(&self) -> RuleFields {
        RuleFields(
            self.now.0
                | self.next_step.0
                | self.new_archetypes.0
                | self.at_reload.0
                | self.at_graph_reload.0,
        )
    }
}

#[cfg(test)]
pub(crate) use crate::test_support::test_facts;

/// A smaller machine of the tests: a first-level cache of 32 KiB, pages of 4 KiB, 1 GiB allowed
/// and a budget of 512 MiB, a step of 1/120 s.
#[cfg(test)]
pub(crate) fn small_test_facts() -> EcsFacts {
    EcsFacts {
        l1d_bytes: Some(32 * 1024),
        allowed_bytes: 1 << 30,
        memory_budget_bytes: 1 << 29,
        ..test_facts()
    }
}

/// The rules of the tests on the smaller machine, their chunks of a page, the least a world
/// takes, from one row: so that a few entities fill several chunks.
#[cfg(test)]
pub(crate) fn small_page_rules() -> EcsRules {
    let mut rules = EcsRules::with_rules(small_test_facts());
    rules.chunk_target_bytes = Some(rules.facts.page_bytes);
    rules.chunk_min_rows = 1;
    rules
}

#[cfg(test)]
mod tests {
    use t3dd_base::{GIB, MIB};

    use t3dd_settings::TakesEffect;

    use super::*;

    /// The unit of the foundation in the width of the sizes of a chunk.
    use t3dd_base::KIB_U32 as KIB;

    /// The rule of the chunks at the declared defaults of its settings.
    fn chunk_rule(fraction: f64, l1d: Option<u32>, page: u32) -> u32 {
        chunk_target_bytes_rule(
            fraction,
            l1d,
            EcsChunkSettings::UNREAD_L1D_BYTES_DEFAULT,
            page,
        )
    }

    #[test]
    fn chunk_target_follows_the_cache() {
        // The table of §3.5: one half of the cache of the frame workers.
        assert_eq!(chunk_rule(0.5, Some(32 * KIB), 4 * KIB), 16 * KIB);
        assert_eq!(chunk_rule(0.5, Some(48 * KIB), 4 * KIB), 16 * KIB);
        assert_eq!(chunk_rule(0.5, Some(128 * KIB), 16 * KIB), 64 * KIB);
        assert_eq!(chunk_rule(0.5, Some(64 * KIB), 4 * KIB), 32 * KIB);
        // The fact missing: the cache `ecs.chunk.unread_l1d_bytes` gives.
        assert_eq!(chunk_rule(0.5, None, 4 * KIB), 16 * KIB);
        assert_eq!(
            chunk_target_bytes_rule(0.5, None, 128 * KIB, 4 * KIB),
            64 * KIB
        );
        // Never under a page, never above 1 MiB.
        assert_eq!(chunk_rule(0.125, Some(32 * KIB), 64 * KIB), 64 * KIB);
        assert_eq!(chunk_rule(4.0, Some(1024 * KIB), 4 * KIB), 1024 * KIB);
    }

    /// A page read as 0 or under the least size the setting admits, with a small share of a
    /// small cache: the rule still gives at least the start of the range of
    /// `ecs.chunk.target_bytes`, never a size the declaration refuses.
    #[test]
    fn chunk_target_never_leaves_the_range_of_its_setting() {
        let least = *EcsChunkSettings::TARGET_BYTES_RANGE.start();
        for page in [0, 1024] {
            assert_eq!(chunk_rule(0.01, Some(32 * KIB), page), least);
            assert_eq!(chunk_rule(0.0, Some(32 * KIB), page), least);
            assert_eq!(chunk_rule(0.5, Some(0), page), least);
        }
        // Above the least size, the rule is the greatest power of two at or below the share.
        assert_eq!(chunk_rule(0.3, Some(100 * KIB), 0), 16 * KIB);
        assert_eq!(chunk_rule(1.0, Some(32 * KIB - 1), 0), 16 * KIB);
    }

    #[test]
    fn rows_per_chunk_is_a_power_of_two_within_bounds() {
        assert_eq!(rows_per_chunk_rule(64 * KIB, 12, 64, 16_384), 4096);
        assert_eq!(rows_per_chunk_rule(16 * KIB, 12, 64, 16_384), 1024);
        assert_eq!(rows_per_chunk_rule(64 * KIB, 4096, 64, 16_384), 64);
        assert_eq!(rows_per_chunk_rule(64 * KIB, 1, 64, 16_384), 16_384);
        assert_eq!(rows_per_chunk_rule(64 * KIB, 0, 64, 16_384), 16_384);
        assert_eq!(rows_per_chunk_rule(64 * KIB, 12, 100, 1000), 512);
    }

    /// The rule of the log at the declared defaults of its factors.
    fn log_rule(allowed: u64) -> u64 {
        let log = EcsLogSettings::default();
        log_max_bytes_rule(
            allowed,
            log.memory_fraction,
            log.derived_floor_bytes,
            log.derived_cap_bytes,
        )
    }

    #[test]
    fn log_rules() {
        let (gib, mib) = (GIB, MIB);
        assert_eq!(log_rule(16 * gib), 16 * mib);
        assert_eq!(log_rule(0), mib);
        assert_eq!(log_rule(u64::MAX), 256 * mib);
        // The share to the byte, as the integer rule it replaces gave it.
        for allowed in [3 * gib + 12_345, 100 * gib - 1, 2 * gib + 1023] {
            assert_eq!(log_rule(allowed), allowed / t3dd_base::KIB);
        }
        assert_eq!(log_retained_ticks_rule(16, 2), 32);
        let (fewest, most) = (
            *EcsLogSettings::RETAINED_TICKS_RANGE.start(),
            *EcsLogSettings::RETAINED_TICKS_RANGE.end(),
        );
        assert_eq!(log_retained_ticks_rule(0, 2), fewest);
        assert_eq!(log_retained_ticks_rule(u32::MAX, 2), most);
    }

    /// Each factor of the rules of the log changes what the rule gives.
    #[test]
    fn the_factors_of_the_log_rules_change_them() {
        let (gib, mib) = (GIB, MIB);
        // A sixteenth of 16 GiB, under a cap raised to 4 GiB.
        assert_eq!(log_max_bytes_rule(16 * gib, 0.0625, mib, 4 * gib), gib);
        // The floor raised: a small machine keeps more.
        assert_eq!(
            log_max_bytes_rule(gib, 0.0009765625, 8 * mib, 256 * mib),
            8 * mib
        );
        // The cap lowered: a large machine keeps less.
        assert_eq!(
            log_max_bytes_rule(1024 * gib, 0.0009765625, mib, 64 * mib),
            64 * mib
        );
        // The factor of the steps kept.
        assert_eq!(log_retained_ticks_rule(16, 5), 80);
        assert_eq!(log_retained_ticks_rule(16, 1), 16);
    }

    /// The bound of `ecs.entity.max` the design writes (`003-architecture-crates-identites-et-stockage.md` precision 23 point 13): 2³² − 1 − 2¹⁶,
    /// under the local references of a creation batch.
    #[test]
    fn the_entity_bound_leaves_the_local_references_free() {
        assert_eq!(ENTITY_MAX_MAX, 4_294_901_759);
        assert_eq!(*EcsEntitySettings::MAX_RANGE.end(), ENTITY_MAX_MAX);
        let mut rules = EcsRules::with_rules(unread_cache_facts());
        rules.entity_max = ENTITY_MAX_MAX;
        assert_eq!(rules.check(), Ok(()));
        rules.entity_max = u32::MAX;
        assert!(matches!(
            rules.check(),
            Err(EcsError::RulesOutOfRange {
                setting: EcsEntitySettings::MAX_NAME,
                ..
            })
        ));
    }

    /// A machine whose cache is not read, of pages of 16 KiB.
    fn unread_cache_facts() -> EcsFacts {
        EcsFacts {
            l1d_bytes: None,
            page_bytes: 16 * KIB,
            ..crate::test_support::test_facts()
        }
    }

    /// The values the world ran with before its settings were declared: nothing changes at
    /// the defaults.
    #[test]
    fn defaults_are_those_the_world_ran_with() {
        let rules = EcsRules::with_rules(unread_cache_facts());
        assert_eq!(rules.chunk_target_bytes, None);
        assert_eq!(rules.chunk_l1_fraction, 0.5);
        assert_eq!(rules.chunk_min_rows, 64);
        assert_eq!(rules.chunk_max_rows, 16_384);
        assert_eq!(rules.chunk_spare_per_column, 1);
        assert_eq!(rules.chunk_unread_l1d_bytes, 32 * KIB);
        assert_eq!(rules.entity_max, 1 << 24);
        assert_eq!(rules.entity_block_entries, 16_384);
        assert_eq!(rules.apply_batch_budget_fraction, 0.125);
        assert_eq!(rules.world_batch_rows_per_step, 16_384);
        assert_eq!(rules.world_batch_bytes_per_step, 2 * MIB);
        assert_eq!(rules.log_max_bytes, 16 * MIB);
        assert_eq!(rules.log_retained_ticks, None);
        assert_eq!(rules.log_window(), 32);
        assert_eq!(rules.log_retained_backlog_factor, 2);
        assert_eq!(rules.archetype_warn_tail_fraction, 0.25);
        assert_eq!(rules.archetype_warn_tail_min_bytes, MIB);
        assert_eq!(rules.events_retention_steps, 2);
        assert_eq!(rules.authority_check, AuthorityCheck::Off);
        assert_eq!(EcsChunkSettings::UNREAD_L1D_BYTES_DEFAULT, 32 * KIB);
        assert_eq!(EcsLogSettings::RETAINED_TICKS_RANGE, 2..=65_536);
        // The bounds the world held its values within.
        let bounds = |range: &RangeInclusive<u32>| (*range.start(), *range.end());
        assert_eq!(
            bounds(&EcsChunkSettings::TARGET_BYTES_RANGE),
            (4 * KIB, 1024 * KIB)
        );
        assert_eq!(bounds(&EcsChunkSettings::MIN_ROWS_RANGE), (1, 65_536));
        assert_eq!(bounds(&EcsChunkSettings::MAX_ROWS_RANGE), (64, 1 << 20));
        assert_eq!(bounds(&EcsChunkSettings::SPARE_PER_COLUMN_RANGE), (0, 64));
        assert_eq!(
            bounds(&EcsEntitySettings::MAX_RANGE),
            (1024, ENTITY_MAX_MAX)
        );
        assert_eq!(
            bounds(&EcsEntitySettings::BLOCK_ENTRIES_RANGE),
            (1024, 1 << 20)
        );
        assert_eq!(
            bounds(&EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP_RANGE),
            (1, 1 << 20)
        );
        assert_eq!(bounds(&EcsEventsSettings::RETENTION_STEPS_RANGE), (1, 16));
        assert_eq!(
            EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP_RANGE,
            4 * t3dd_base::KIB..=GIB
        );
        assert_eq!(EcsLogSettings::MAX_BYTES_RANGE, MIB..=4 * GIB);
        assert_eq!(EcsChunkSettings::L1_FRACTION_RANGE, 0.125..=4.0);
        assert_eq!(EcsApplySettings::BATCH_BUDGET_FRACTION_RANGE, 0.01..=1.0);
        assert_eq!(EcsArchetypeSettings::WARN_TAIL_FRACTION_RANGE, 0.05..=1.0);
    }

    /// Every value out of the range of its setting is refused with that range, never brought
    /// back within it; a least count of rows above the most too (`013-surface-de-commande.md` precision 25 point 21 (a)).
    #[test]
    fn rules_out_of_their_range_are_refused() {
        let base = EcsRules::with_rules(unread_cache_facts());
        assert!(!base.chunk_rule_read_the_cache());
        assert_eq!(base.check(), Ok(()));
        let refused = |change: fn(&mut EcsRules)| {
            let mut rules = base;
            change(&mut rules);
            match rules.check() {
                Err(EcsError::RulesOutOfRange {
                    setting,
                    value,
                    min,
                    max,
                }) => Some((setting, value, min, max)),
                _ => None,
            }
        };
        let page = f64::from(*EcsChunkSettings::TARGET_BYTES_RANGE.start());
        /// A change of the rules, and the setting, the value received and the range of its
        /// refusal.
        type Case = (fn(&mut EcsRules), (&'static str, f64, f64, f64));
        let cases: [Case; 18] = [
            (
                |r| r.chunk_target_bytes = Some(1),
                (
                    EcsChunkSettings::TARGET_BYTES_NAME,
                    1.0,
                    page,
                    f64::from(1024 * KIB),
                ),
            ),
            (
                |r| r.entity_max = 3,
                (EcsEntitySettings::MAX_NAME, 3.0, 1024.0, 4_294_901_759.0),
            ),
            (
                |r| r.chunk_min_rows = 0,
                (EcsChunkSettings::MIN_ROWS_NAME, 0.0, 1.0, 65_536.0),
            ),
            (
                |r| r.chunk_l1_fraction = 100.0,
                (EcsChunkSettings::L1_FRACTION_NAME, 100.0, 0.125, 4.0),
            ),
            (
                |r| r.apply_batch_budget_fraction = f64::NAN,
                (
                    EcsApplySettings::BATCH_BUDGET_FRACTION_NAME,
                    f64::NAN,
                    0.01,
                    1.0,
                ),
            ),
            (
                |r| r.world_batch_rows_per_step = 0,
                (
                    EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP_NAME,
                    0.0,
                    1.0,
                    1_048_576.0,
                ),
            ),
            (
                |r| r.world_batch_bytes_per_step = u64::MAX,
                (
                    EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP_NAME,
                    t3dd_base::noise::real(u64::MAX),
                    4096.0,
                    1_073_741_824.0,
                ),
            ),
            (
                |r| r.log_max_bytes = 0,
                (
                    EcsLogSettings::MAX_BYTES_NAME,
                    0.0,
                    1_048_576.0,
                    4_294_967_296.0,
                ),
            ),
            (
                |r| r.log_retained_ticks = Some(1),
                (EcsLogSettings::RETAINED_TICKS_NAME, 1.0, 2.0, 65_536.0),
            ),
            (
                |r| r.archetype_warn_tail_fraction = 0.0,
                (
                    EcsArchetypeSettings::WARN_TAIL_FRACTION_NAME,
                    0.0,
                    0.05,
                    1.0,
                ),
            ),
            (
                |r| r.events_retention_steps = 99,
                (EcsEventsSettings::RETENTION_STEPS_NAME, 99.0, 1.0, 16.0),
            ),
            // The fewest rows above the most: refused with the range the most leaves them.
            (
                |r| {
                    r.chunk_min_rows = 4096;
                    r.chunk_max_rows = 1024;
                },
                (EcsChunkSettings::MIN_ROWS_NAME, 4096.0, 1.0, 1024.0),
            ),
            // The six fields left, each past its range: a line taken out of `check` fails here.
            (
                |r| r.chunk_max_rows = u32::MAX,
                (
                    EcsChunkSettings::MAX_ROWS_NAME,
                    f64::from(u32::MAX),
                    f64::from(*EcsChunkSettings::MAX_ROWS_RANGE.start()),
                    f64::from(*EcsChunkSettings::MAX_ROWS_RANGE.end()),
                ),
            ),
            (
                |r| r.chunk_spare_per_column = u32::MAX,
                (
                    EcsChunkSettings::SPARE_PER_COLUMN_NAME,
                    f64::from(u32::MAX),
                    f64::from(*EcsChunkSettings::SPARE_PER_COLUMN_RANGE.start()),
                    f64::from(*EcsChunkSettings::SPARE_PER_COLUMN_RANGE.end()),
                ),
            ),
            (
                |r| r.chunk_unread_l1d_bytes = u32::MIN,
                (
                    EcsChunkSettings::UNREAD_L1D_BYTES_NAME,
                    f64::from(u32::MIN),
                    f64::from(*EcsChunkSettings::UNREAD_L1D_BYTES_RANGE.start()),
                    f64::from(*EcsChunkSettings::UNREAD_L1D_BYTES_RANGE.end()),
                ),
            ),
            (
                |r| r.entity_block_entries = u32::MIN,
                (
                    EcsEntitySettings::BLOCK_ENTRIES_NAME,
                    f64::from(u32::MIN),
                    f64::from(*EcsEntitySettings::BLOCK_ENTRIES_RANGE.start()),
                    f64::from(*EcsEntitySettings::BLOCK_ENTRIES_RANGE.end()),
                ),
            ),
            (
                |r| r.log_retained_backlog_factor = u32::MAX,
                (
                    EcsLogSettings::RETAINED_BACKLOG_FACTOR_NAME,
                    f64::from(u32::MAX),
                    f64::from(*EcsLogSettings::RETAINED_BACKLOG_FACTOR_RANGE.start()),
                    f64::from(*EcsLogSettings::RETAINED_BACKLOG_FACTOR_RANGE.end()),
                ),
            ),
            (
                |r| {
                    r.archetype_warn_tail_min_bytes =
                        EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_RANGE
                            .end()
                            .saturating_add(1);
                },
                (
                    EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_NAME,
                    t3dd_base::noise::real(
                        EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_RANGE
                            .end()
                            .saturating_add(1),
                    ),
                    t3dd_base::noise::real(
                        *EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_RANGE.start(),
                    ),
                    t3dd_base::noise::real(*EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_RANGE.end()),
                ),
            ),
        ];
        for (change, (setting, value, min, max)) in cases {
            let real = |bound| match bound {
                BoundValue::Whole(whole) => BoundValue::Real(t3dd_base::noise::real(whole)),
                BoundValue::Real(_) => bound,
            };
            let said =
                refused(change).map(|(s, v, least, most)| (s, real(v), real(least), real(most)));
            let expected = (
                setting,
                real(BoundValue::Real(value)),
                BoundValue::Real(min),
                BoundValue::Real(max),
            );
            assert_eq!(said, Some(expected), "{expected:?}");
        }
        // A whole value is said as it was given, past the whole numbers a real holds (2^53).
        let mut huge = base;
        huge.world_batch_bytes_per_step = u64::MAX - 1;
        let said = huge
            .check()
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(said.contains("18446744073709551614"), "{said}");
        // The bounds themselves are taken, and a size under the page read within its range.
        let mut edges = base;
        edges.chunk_target_bytes = Some(*EcsChunkSettings::TARGET_BYTES_RANGE.start());
        edges.chunk_min_rows = edges.chunk_max_rows;
        edges.log_retained_ticks = Some(*EcsLogSettings::RETAINED_TICKS_RANGE.end());
        edges.archetype_warn_tail_min_bytes = 0;
        assert_eq!(edges.check(), Ok(()));
    }

    #[test]
    fn chunk_target_derived_from_the_fraction_unless_set() {
        let facts = EcsFacts {
            l1d_bytes: Some(128 * KIB),
            page_bytes: 4 * KIB,
            ..unread_cache_facts()
        };
        let mut rules = EcsRules::with_rules(facts);
        // The default is not set: derived at one half of the cache.
        assert_eq!(rules.chunk_target_bytes, None);
        assert_eq!(rules.chunk_target(), 64 * KIB);
        // A quarter of the cache: a smaller chunk, with no value set.
        rules.chunk_l1_fraction = 0.25;
        assert_eq!(rules.chunk_target(), 32 * KIB);
        // A value set wins over the fraction.
        rules.chunk_target_bytes = Some(8 * KIB);
        assert_eq!(rules.chunk_target(), 8 * KIB);
        // Under the page read (16 KiB), within its bounds: taken as it is, never raised to the
        // page (`013-surface-de-commande.md` precision 25 point 26 (d)); the rule itself never goes under the page.
        let mut paged = EcsRules::with_rules(EcsFacts {
            l1d_bytes: Some(32 * KIB),
            ..unread_cache_facts()
        });
        assert_eq!(paged.chunk_target(), 16 * KIB);
        paged.chunk_target_bytes = Some(8 * KIB);
        assert_eq!((paged.check(), paged.chunk_target()), (Ok(()), 8 * KIB));
        // The cache unread: the setting that stands for it moves the target.
        let mut unread = EcsRules::with_rules(unread_cache_facts());
        unread.chunk_unread_l1d_bytes = 128 * KIB;
        assert_eq!(unread.chunk_target(), 64 * KIB);
    }

    /// Each setting of the world reaches its field of the rules: a value other than its
    /// default changes the field, and nothing else.
    #[test]
    fn each_setting_reaches_its_rule() {
        let facts = unread_cache_facts();
        let base = EcsRules::from_settings(&EcsSettings::default(), facts);
        type Change = fn(&mut EcsSettings);
        let changes: [(Change, &[RuleField]); 18] = [
            (
                |s| s.chunk.target_bytes = 8 * KIB,
                &[RuleField::ChunkTargetBytes],
            ),
            (|s| s.chunk.l1_fraction = 1.0, &[RuleField::ChunkL1Fraction]),
            (|s| s.chunk.min_rows = 128, &[RuleField::ChunkMinRows]),
            (|s| s.chunk.max_rows = 4096, &[RuleField::ChunkMaxRows]),
            (
                |s| s.chunk.spare_per_column = 4,
                &[RuleField::ChunkSparePerColumn],
            ),
            (
                |s| s.chunk.unread_l1d_bytes = 48 * KIB,
                &[RuleField::ChunkUnreadL1dBytes],
            ),
            (|s| s.entity.max = 1 << 20, &[RuleField::EntityMax]),
            (
                |s| s.entity.block_entries = 4096,
                &[RuleField::EntityBlockEntries],
            ),
            (
                |s| s.apply.batch_budget_fraction = 0.5,
                &[RuleField::ApplyBatchBudgetFraction],
            ),
            (
                |s| s.apply.world_batch_rows_per_step = 64,
                &[RuleField::WorldBatchRowsPerStep],
            ),
            (
                |s| s.apply.world_batch_bytes_per_step = 1 << 20,
                &[RuleField::WorldBatchBytesPerStep],
            ),
            (|s| s.log.max_bytes = 1 << 30, &[RuleField::LogMaxBytes]),
            (
                |s| s.log.retained_ticks = Some(100),
                &[RuleField::LogRetainedTicks],
            ),
            (
                |s| s.log.retained_backlog_factor = 3,
                &[RuleField::LogRetainedBacklogFactor],
            ),
            (
                |s| s.archetype.warn_tail_fraction = 0.5,
                &[RuleField::ArchetypeWarnTailFraction],
            ),
            (
                |s| s.archetype.warn_tail_min_bytes = 0,
                &[RuleField::ArchetypeWarnTailMinBytes],
            ),
            (
                |s| s.events.retention_steps = 4,
                &[RuleField::EventsRetentionSteps],
            ),
            (
                |s| s.authority.check = AuthorityCheck::Remote,
                &[RuleField::AuthorityCheck],
            ),
        ];
        for (change, fields) in changes {
            let mut settings = EcsSettings::default();
            change(&mut settings);
            let rules = EcsRules::from_settings(&settings, facts);
            let applied = RulesApplied::between(&base, &rules);
            let touched = RuleField::ALL
                .iter()
                .filter(|&&any| {
                    [
                        applied.now,
                        applied.next_step,
                        applied.new_archetypes,
                        applied.at_reload,
                        applied.at_graph_reload,
                    ]
                    .iter()
                    .any(|fields| fields.contains(any))
                })
                .copied()
                .collect::<Vec<_>>();
            assert_eq!(touched, fields, "{fields:?}");
        }
        // Every field of the rules but the facts has its setting above.
        assert_eq!(RuleField::ALL.len(), changes.len() + 1);
    }

    /// `ecs.log.retained_ticks` empty takes the rule `auto` on the backlog of the facts; a value
    /// written is taken as it is (`013-surface-de-commande.md` precision 25 point 20).
    #[test]
    fn the_window_of_the_log_is_the_rule_unless_written() {
        let facts = unread_cache_facts();
        let mut settings = EcsSettings::default();
        assert_eq!(settings.log.retained_ticks, None);
        let rule = EcsRules::from_settings(&settings, facts);
        assert_eq!(rule.log_retained_ticks, None);
        assert_eq!(
            rule.log_window(),
            facts.max_backlog_ticks * settings.log.retained_backlog_factor
        );
        settings.log.retained_ticks = Some(100);
        let written = EcsRules::from_settings(&settings, facts);
        assert_eq!(written.log_retained_ticks, Some(100));
        assert_eq!(written.log_window(), 100);
        // The factor of the rule moves the window only while it is empty.
        settings.log.retained_backlog_factor = 5;
        assert_eq!(EcsRules::from_settings(&settings, facts).log_window(), 100);
        settings.log.retained_ticks = None;
        assert_eq!(EcsRules::from_settings(&settings, facts).log_window(), 80);
    }

    /// The bound of the log: the share of the memory allowed, rounded down after the tolerance
    /// of `whole_of`, then the cap, then the floor (which wins over a cap under it); a share
    /// under zero or not a number gives 0, one past what a count holds `u64::MAX`.
    #[test]
    fn the_rule_of_the_log_takes_the_share_then_the_cap_then_the_floor() {
        let fraction = EcsLogSettings::MEMORY_FRACTION_DEFAULT;
        // The default share of a power of two is exact to the byte.
        assert_eq!(
            log_max_bytes_rule(16 * GIB, fraction, 0, u64::MAX),
            16 * MIB
        );
        // A product a hair under a whole number gives that number: 100 × 0.29 is 28.999…
        assert_eq!(fraction_of(100, 0.29), 29);
        assert_eq!(fraction_of(10_000, 0.57), 5_700);
        // The cap, then the floor.
        assert_eq!(
            log_max_bytes_rule(16 * GIB, fraction, MIB, 4 * MIB),
            4 * MIB
        );
        assert_eq!(
            log_max_bytes_rule(16 * GIB, fraction, 32 * MIB, u64::MAX),
            32 * MIB
        );
        assert_eq!(
            log_max_bytes_rule(16 * GIB, fraction, 8 * MIB, MIB),
            8 * MIB
        );
        // Saturated at both ends.
        assert_eq!(fraction_of(u64::MAX, -1.0), 0);
        assert_eq!(fraction_of(u64::MAX, f64::NAN), 0);
        assert_eq!(fraction_of(u64::MAX, 2.0), u64::MAX);
        assert_eq!(fraction_of(1, f64::INFINITY), u64::MAX);
        // The ends of the range of a share: none, and the whole.
        assert_eq!(fraction_of(100, 0.0), 0);
        assert_eq!(fraction_of(100, 1.0), 100);
    }

    /// The bound of the log at the limits of a count: past 2⁵³ a size is read as the nearest
    /// real, `u64::MAX` − 1 saturates, and a floor or a cap at either end holds. The loop
    /// checks the order of the floor and the cap only: the reference takes the share by the
    /// same formula, then the floor over a cap raised to it, for every floor and cap of the
    /// limits; the values of the share itself are said once below.
    #[test]
    fn the_rule_of_the_log_holds_at_the_limits_of_a_count() {
        let reference = |allowed: u64, fraction: f64, floor: u64, cap: u64| {
            fraction_of(allowed, fraction)
                .max(floor)
                .min(cap.max(floor))
        };
        let limits = [
            0,
            1,
            MIB,
            (1 << 53) - 1,
            (1 << 53) + 1,
            (1 << 63) + 12_345,
            u64::MAX - 1,
            u64::MAX,
        ];
        let fractions = [
            0.0,
            EcsLogSettings::MEMORY_FRACTION_DEFAULT,
            0.29,
            1.0,
            2.0,
            -1.0,
            f64::NAN,
        ];
        for allowed in limits {
            for fraction in fractions {
                for floor in limits {
                    for cap in limits {
                        assert_eq!(
                            log_max_bytes_rule(allowed, fraction, floor, cap),
                            reference(allowed, fraction, floor, cap),
                            "{allowed} × {fraction}, floor {floor}, cap {cap}"
                        );
                    }
                }
            }
        }
        // What the reference gives there, said once: the nearest real past 2⁵³, a share past
        // a count saturated, the floor at the top over a cap at the bottom.
        assert_eq!(log_max_bytes_rule((1 << 53) + 1, 1.0, 0, u64::MAX), 1 << 53);
        assert_eq!(
            // The reals there are 2 048 apart: 12 345 is read as 6 × 2 048.
            log_max_bytes_rule((1 << 63) + 12_345, 1.0, 0, u64::MAX),
            (1 << 63) + 12_288
        );
        assert_eq!(log_max_bytes_rule(u64::MAX - 1, 1.0, 0, u64::MAX), u64::MAX);
        assert_eq!(log_max_bytes_rule(u64::MAX - 1, 1.0, 0, 0), 0);
        assert_eq!(log_max_bytes_rule(0, 1.0, u64::MAX, 0), u64::MAX);
        assert_eq!(
            log_max_bytes_rule(u64::MAX, 2.0, 1, u64::MAX - 1),
            u64::MAX - 1
        );
    }

    /// The field after `field`, in the order the fields of `EcsRules` are written: a `match`
    /// without a default arm, so that a variant added stops the compilation here until its
    /// place is said.
    const fn next_field(field: RuleField) -> Option<RuleField> {
        use RuleField as F;
        match field {
            F::ChunkTargetBytes => Some(F::ChunkL1Fraction),
            F::ChunkL1Fraction => Some(F::ChunkMinRows),
            F::ChunkMinRows => Some(F::ChunkMaxRows),
            F::ChunkMaxRows => Some(F::ChunkSparePerColumn),
            F::ChunkSparePerColumn => Some(F::ChunkUnreadL1dBytes),
            F::ChunkUnreadL1dBytes => Some(F::EntityMax),
            F::EntityMax => Some(F::EntityBlockEntries),
            F::EntityBlockEntries => Some(F::ApplyBatchBudgetFraction),
            F::ApplyBatchBudgetFraction => Some(F::WorldBatchRowsPerStep),
            F::WorldBatchRowsPerStep => Some(F::WorldBatchBytesPerStep),
            F::WorldBatchBytesPerStep => Some(F::LogMaxBytes),
            F::LogMaxBytes => Some(F::LogRetainedTicks),
            F::LogRetainedTicks => Some(F::LogRetainedBacklogFactor),
            F::LogRetainedBacklogFactor => Some(F::ArchetypeWarnTailFraction),
            F::ArchetypeWarnTailFraction => Some(F::ArchetypeWarnTailMinBytes),
            F::ArchetypeWarnTailMinBytes => Some(F::EventsRetentionSteps),
            F::EventsRetentionSteps => Some(F::AuthorityCheck),
            F::AuthorityCheck => Some(F::Facts),
            F::Facts => None,
        }
    }

    /// `RuleField::ALL` holds every field once, in the order of `EcsRules`.
    #[test]
    fn every_field_of_the_rules_is_listed_in_order() {
        // `EcsRules` unpacked whole, without `..`, in the order of `next_field`: a field added
        // to the rules stops the compilation here until its variant is written.
        let EcsRules {
            chunk_target_bytes: _,
            chunk_ruled_bytes: _,
            chunk_l1_fraction: _,
            chunk_min_rows: _,
            chunk_max_rows: _,
            chunk_spare_per_column: _,
            chunk_unread_l1d_bytes: _,
            entity_max: _,
            entity_block_entries: _,
            apply_batch_budget_fraction: _,
            world_batch_rows_per_step: _,
            world_batch_bytes_per_step: _,
            log_max_bytes: _,
            log_retained_ticks: _,
            log_retained_backlog_factor: _,
            archetype_warn_tail_fraction: _,
            archetype_warn_tail_min_bytes: _,
            events_retention_steps: _,
            authority_check: _,
            facts: _,
        } = EcsRules::with_rules(unread_cache_facts());
        // The rank of each field and its bit in a `RuleFields` are checked by the compilation
        // (`define_flags!`): the chain checks the list is whole.
        t3dd_base::test_support::lists_every_variant(
            RuleField::ChunkTargetBytes,
            RuleField::ALL,
            next_field,
        );
    }

    /// The fields taken « at the reload » are those whose setting is declared `reload`: of
    /// the world, or of the graph of its steps (the mode of authority).
    #[test]
    fn the_fields_taken_at_the_reload_are_those_declared_so() -> Result<(), &'static str> {
        for field in RuleField::ALL {
            let Some(setting) = field.setting() else {
                continue;
            };
            let decl = setting.decl().ok_or("a setting of the rules is declared")?;
            let reloaded = match decl.takes_effect {
                TakesEffect::Reload {
                    target: crate::STEP_GRAPH_RELOAD,
                    ..
                } => Some(Moment::AtGraphReload),
                TakesEffect::Reload { .. } => Some(Moment::AtReload),
                _ => None,
            };
            let moment = field.moment();
            let at_a_reload = matches!(moment, Moment::AtReload | Moment::AtGraphReload);
            assert_eq!(
                reloaded,
                at_a_reload.then_some(moment),
                "{field:?}, {}",
                decl.name
            );
        }
        Ok(())
    }

    /// Each change lands at the moment the design promises (`013-surface-de-commande.md` precision 25 point 2).
    #[test]
    fn rules_applied_by_moment() {
        let facts = unread_cache_facts();
        let old = EcsRules::from_settings(&EcsSettings::default(), facts);
        assert!(RulesApplied::between(&old, &old).is_empty());
        let mut new = old;
        new.chunk_spare_per_column = 2;
        new.world_batch_rows_per_step = 1;
        new.chunk_min_rows = 1;
        new.entity_max = 1024;
        new.facts.step_nanos = 1;
        let applied = RulesApplied::between(&old, &new);
        let now = RuleFields::NONE
            .with(RuleField::ChunkSparePerColumn)
            .with(RuleField::Facts);
        assert_eq!(applied.now, now);
        assert_eq!(
            applied.next_step,
            RuleFields::NONE.with(RuleField::WorldBatchRowsPerStep)
        );
        assert_eq!(
            applied.new_archetypes,
            RuleFields::NONE.with(RuleField::ChunkMinRows)
        );
        assert_eq!(
            applied.at_reload,
            RuleFields::NONE.with(RuleField::EntityMax)
        );
        // A real compared by its bits: the same value is no change, NaN included.
        let mut same = old;
        same.archetype_warn_tail_fraction = f64::NAN;
        let mut again = old;
        again.archetype_warn_tail_fraction = f64::NAN;
        assert!(RulesApplied::between(&same, &again).is_empty());
    }

    #[test]
    fn between_allocates_nothing() {
        let facts = unread_cache_facts();
        let old = EcsRules::from_settings(&EcsSettings::default(), facts);
        let mut new = old;
        new.log_max_bytes = 1 << 30;
        let mut applied = RulesApplied::default();
        let allocations = t3dd_base::test_support::allocations_of!(
            || applied = RulesApplied::between(&old, &new)
        );
        assert_eq!(allocations, 0);
        assert!(applied.now.contains(RuleField::LogMaxBytes));
    }
}
