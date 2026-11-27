//! The values a world is made with (`EcsRules`, `EcsFacts`), drawn from the settings of the
//! world (`crate::settings`, docs/design/ecs.md §9 and amendment 25), and the rules of those
//! whose default depends on the machine: pure functions of the facts read at start
//! (DEC-105), written once here, which the declarations run on the facts of the registry.
//!
//! No default and no bound is written here: each is read from the declaration of its setting
//! (its associated constants), never copied.

use core::ops::RangeInclusive;

use crate::deferred::AuthorityCheck;
use crate::settings::{
    EcsApplySettings, EcsArchetypeSettings, EcsChunkSettings, EcsEntitySettings, EcsEventsSettings,
    EcsLogSettings, EcsSettings,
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

/// The values a world is made with: the settings `ecs.*` of §9 that are plain values, and the
/// facts their rules read (`EcsRules::from_settings`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EcsRules {
    /// `ecs.chunk.target_bytes`: the target size of a chunk, in bytes, where it comes from
    /// said by its form: `None` leaves it to the rule, which the world runs on its facts, on
    /// `chunk_l1_fraction` and on the first-level cache read or, unread, on
    /// `chunk_unread_l1d_bytes` (`with_rules`, `bounded`): what a host gives when the registry
    /// says the value it resolved is the rule's (its provenance), so that a fallback is said as
    /// one; `Some` a size given, an author's (`from_settings`).
    pub chunk_target_bytes: Option<u32>,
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
    /// `ecs.log.retained_ticks`: the steps the log keeps, the value written or the rule
    /// `auto` applied on the backlog of the facts.
    pub log_retained_ticks: u32,
    /// `ecs.log.retained_ticks` as written; `None`: the rule `auto`, which the world applies
    /// again on the facts of its step.
    pub log_retained_ticks_written: Option<u32>,
    /// `ecs.log.retained_backlog_factor`: the factor of the rule `auto` of the steps kept.
    pub log_retained_backlog_factor: u32,
    /// `ecs.archetype.warn_tail_fraction`.
    pub archetype_warn_tail_fraction: f64,
    /// `ecs.events.retention_steps`.
    pub events_retention_steps: u32,
    /// `ecs.authority.check`: the mode of authority the world is made in.
    pub authority_check: AuthorityCheck,
    /// The facts the rules read.
    pub facts: EcsFacts,
}

impl EcsRules {
    /// The values of `values`, the settings of the world as the registry resolved them, the
    /// value of a rule of the machine like an author's (docs/design/ecs.md amendment 25 point
    /// 20). The facts are kept for the world (its page, its step, its memory) and give the
    /// rule `auto` of the steps the log keeps when `ecs.log.retained_ticks` is empty.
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
            log_retained_ticks: log.retained_ticks.unwrap_or_else(|| {
                log_retained_ticks_rule(facts.max_backlog_ticks, log.retained_backlog_factor)
            }),
            log_retained_ticks_written: log.retained_ticks,
            log_retained_backlog_factor: log.retained_backlog_factor,
            archetype_warn_tail_fraction: archetype.warn_tail_fraction,
            events_retention_steps: events.retention_steps,
            authority_check: authority.check,
            facts,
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

    /// The target size of a chunk: the value set, or the rule on `chunk_l1_fraction` and the
    /// first-level cache read, never under the page read. Within its bounds once `bounded`.
    pub fn chunk_target(&self) -> u32 {
        self.chunk_target_bytes.unwrap_or_else(|| {
            chunk_target_bytes_rule(
                self.chunk_l1_fraction,
                self.facts.l1d_bytes,
                self.chunk_unread_l1d_bytes,
                self.facts.page_bytes,
            )
        })
    }

    /// The values held within the bounds of each setting, read from its declaration, the
    /// target size of a chunk derived when it is not set: what a world is made with, so that a
    /// value written out of its bounds never reaches the storage. A fraction that is not a
    /// number takes its default. The page bounds the rule only: a size given under the page
    /// read, within the bounds of its setting, is taken as it is (a chunk smaller than a page
    /// costs room only, docs/design/ecs.md amendment 25 point 26 (d)).
    pub fn bounded(mut self) -> Self {
        self.chunk_l1_fraction = bounded_real(
            self.chunk_l1_fraction,
            &EcsChunkSettings::L1_FRACTION_RANGE,
            EcsChunkSettings::L1_FRACTION_DEFAULT,
        );
        self.chunk_unread_l1d_bytes = within(
            self.chunk_unread_l1d_bytes,
            &EcsChunkSettings::UNREAD_L1D_BYTES_RANGE,
        );
        self.chunk_target_bytes = Some(within(
            self.chunk_target(),
            &EcsChunkSettings::TARGET_BYTES_RANGE,
        ));
        self.chunk_min_rows = within(self.chunk_min_rows, &EcsChunkSettings::MIN_ROWS_RANGE);
        self.chunk_max_rows = within(self.chunk_max_rows, &EcsChunkSettings::MAX_ROWS_RANGE);
        self.chunk_spare_per_column = within(
            self.chunk_spare_per_column,
            &EcsChunkSettings::SPARE_PER_COLUMN_RANGE,
        );
        self.entity_max = within(self.entity_max, &EcsEntitySettings::MAX_RANGE);
        self.entity_block_entries = within(
            self.entity_block_entries,
            &EcsEntitySettings::BLOCK_ENTRIES_RANGE,
        );
        self.apply_batch_budget_fraction = bounded_real(
            self.apply_batch_budget_fraction,
            &EcsApplySettings::BATCH_BUDGET_FRACTION_RANGE,
            EcsApplySettings::BATCH_BUDGET_FRACTION_DEFAULT,
        );
        self.world_batch_rows_per_step = within(
            self.world_batch_rows_per_step,
            &EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP_RANGE,
        );
        self.world_batch_bytes_per_step = within(
            self.world_batch_bytes_per_step,
            &EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP_RANGE,
        );
        self.log_max_bytes = within(self.log_max_bytes, &EcsLogSettings::MAX_BYTES_RANGE);
        self.log_retained_ticks = within(
            self.log_retained_ticks,
            &EcsLogSettings::RETAINED_TICKS_RANGE,
        );
        self.log_retained_backlog_factor = within(
            self.log_retained_backlog_factor,
            &EcsLogSettings::RETAINED_BACKLOG_FACTOR_RANGE,
        );
        self.archetype_warn_tail_fraction = bounded_real(
            self.archetype_warn_tail_fraction,
            &EcsArchetypeSettings::WARN_TAIL_FRACTION_RANGE,
            EcsArchetypeSettings::WARN_TAIL_FRACTION_DEFAULT,
        );
        self.events_retention_steps = within(
            self.events_retention_steps,
            &EcsEventsSettings::RETENTION_STEPS_RANGE,
        );
        self
    }
}

/// `value` within the bounds `range` declares.
fn within<T: Ord + Copy>(value: T, range: &RangeInclusive<T>) -> T {
    value.clamp(*range.start(), *range.end())
}

/// `value` within the bounds `range` declares; `default` when it is not a number.
fn bounded_real(value: f64, range: &RangeInclusive<f64>, default: f64) -> f64 {
    if value.is_nan() {
        default
    } else {
        value.clamp(*range.start(), *range.end())
    }
}

/// `ecs.chunk.target_bytes`: the greatest power of two at or below `l1_fraction` × the
/// first-level data cache of the frame workers (`unread_l1d_bytes` when the fact is
/// missing), between one page and the upper bound of the setting. 64 KiB for a cache of
/// 128 KiB at one half, 16 KiB for one of 32 or 48 KiB.
pub(crate) fn chunk_target_bytes_rule(
    l1_fraction: f64,
    l1d_bytes: Option<u32>,
    unread_l1d_bytes: u32,
    page_bytes: u32,
) -> u32 {
    let most = *EcsChunkSettings::TARGET_BYTES_RANGE.end();
    let wanted = f64::from(l1d_bytes.unwrap_or(unread_l1d_bytes)) * l1_fraction;
    // Halve from the greatest size down to the first that fits: exact powers of two, no cast.
    let mut size = most;
    while size > 1 && f64::from(size) > wanted {
        size >>= 1;
    }
    size.max(page_bytes.min(most).next_power_of_two().min(most))
}

/// The rows of a chunk of an archetype whose dense row weighs `row_bytes`: the greatest power
/// of two whose rows fit in `target_bytes`, between `min_rows` and `max_rows` (each rounded
/// down to a power of two, at least one). A power of two, so that the chunk and the row are
/// drawn from a row of the archetype by a shift and a mask; an archetype of markers only takes
/// `max_rows`.
pub(crate) fn rows_per_chunk_rule(
    target_bytes: u32,
    row_bytes: usize,
    min_rows: u32,
    max_rows: u32,
) -> u32 {
    let floor = power_of_two_at_or_below(min_rows.max(1));
    let ceiling = power_of_two_at_or_below(max_rows.max(floor));
    let fitting = match u32::try_from(row_bytes) {
        Ok(0) => ceiling,
        Ok(bytes) => power_of_two_at_or_below((target_bytes / bytes).max(1)),
        // A row larger than any chunk: the fewest rows.
        Err(_) => floor,
    };
    fitting.clamp(floor, ceiling)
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
    share_of_bytes(allowed_bytes, memory_fraction)
        .min(cap_bytes)
        .max(floor_bytes)
}

/// The share `fraction` of `bytes`, rounded down to a whole byte and saturated: under zero, or
/// not a number, gives 0; past `u64::MAX`, `u64::MAX`. `bytes` is read as a real exactly up to
/// 2⁵³, rounded to the nearest real past it (`t3dd_base::noise::real`): a share of a power of
/// two, such as the default 1/1 024, is then exact to the byte.
fn share_of_bytes(bytes: u64, fraction: f64) -> u64 {
    let share = t3dd_base::noise::real(bytes) * fraction;
    // The conversion of a real to an integer rounds toward zero and saturates, as said above.
    share as u64
}

/// `ecs.log.retained_ticks` = `auto`: `factor` times `frame.sim.max_backlog_ticks`, within the
/// bounds its declaration gives (32 at 120 steps per second, whose backlog is 16).
pub(crate) fn log_retained_ticks_rule(max_backlog_ticks: u32, factor: u32) -> u32 {
    within(
        max_backlog_ticks.saturating_mul(factor),
        &EcsLogSettings::RETAINED_TICKS_RANGE,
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
    /// `ecs.log.retained_ticks`, the steps kept.
    LogRetainedTicks,
    /// `ecs.log.retained_ticks` as written, or the rule `auto`.
    LogRetainedTicksWritten,
    /// `ecs.log.retained_backlog_factor`.
    LogRetainedBacklogFactor,
    /// `ecs.archetype.warn_tail_fraction`.
    ArchetypeWarnTailFraction,
    /// `ecs.events.retention_steps`.
    EventsRetentionSteps,
    /// `ecs.authority.check`.
    AuthorityCheck,
    /// The facts the rules read.
    Facts,
}

/// When a new value of a field takes effect in a world that runs (amendment 25 point 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Moment {
    /// At the step that follows the boundary that applied it.
    Now,
    /// At the next step (`next_boundary`).
    NextStep,
    /// For the archetypes created after it.
    NewArchetypes,
    /// At the reload of the world, a new world, or of the graph of its steps (`ecs.authority.check`):
    /// kept and said pending until then.
    AtReload,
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
        Self::LogRetainedTicksWritten,
        Self::LogRetainedBacklogFactor,
        Self::ArchetypeWarnTailFraction,
        Self::EventsRetentionSteps,
        Self::AuthorityCheck,
        Self::Facts,
    ];

    /// Its bit in a `RuleFields`.
    const fn bit(self) -> u32 {
        1 << self as u32
    }

    /// When a new value of the field takes effect.
    const fn moment(self) -> Moment {
        match self {
            Self::ChunkSparePerColumn
            | Self::ApplyBatchBudgetFraction
            | Self::LogMaxBytes
            | Self::LogRetainedTicks
            | Self::LogRetainedTicksWritten
            | Self::LogRetainedBacklogFactor
            | Self::ArchetypeWarnTailFraction
            | Self::Facts => Moment::Now,
            Self::WorldBatchRowsPerStep | Self::WorldBatchBytesPerStep => Moment::NextStep,
            Self::ChunkTargetBytes
            | Self::ChunkL1Fraction
            | Self::ChunkMinRows
            | Self::ChunkMaxRows
            | Self::ChunkUnreadL1dBytes => Moment::NewArchetypes,
            // The mode of authority is taken when the graph of the steps is prepared again: the
            // systems of the authority leave or enter it.
            Self::EntityMax
            | Self::EntityBlockEntries
            | Self::EventsRetentionSteps
            | Self::AuthorityCheck => Moment::AtReload,
        }
    }

    /// Whether the field differs between `old` and `new`; a real compared by its bits.
    fn differs(self, old: &EcsRules, new: &EcsRules) -> bool {
        let real = |a: f64, b: f64| a.to_bits() != b.to_bits();
        match self {
            Self::ChunkTargetBytes => old.chunk_target_bytes != new.chunk_target_bytes,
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
            Self::LogRetainedTicksWritten => {
                old.log_retained_ticks_written != new.log_retained_ticks_written
            }
            Self::LogRetainedBacklogFactor => {
                old.log_retained_backlog_factor != new.log_retained_backlog_factor
            }
            Self::ArchetypeWarnTailFraction => real(
                old.archetype_warn_tail_fraction,
                new.archetype_warn_tail_fraction,
            ),
            Self::EventsRetentionSteps => old.events_retention_steps != new.events_retention_steps,
            Self::AuthorityCheck => old.authority_check != new.authority_check,
            Self::Facts => old.facts != new.facts,
        }
    }
}

/// One bit per field of `EcsRules` (`RuleField`): the fields a change of the rules touched.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RuleFields(u32);

impl RuleFields {
    /// No field.
    pub const NONE: Self = Self(0);

    /// These fields and `field`.
    #[must_use]
    pub const fn with(self, field: RuleField) -> Self {
        Self(self.0 | field.bit())
    }

    /// Whether `field` is among these.
    pub const fn contains(self, field: RuleField) -> bool {
        self.0 & field.bit() != 0
    }

    /// Whether no field is.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// What a new version of the rules of a world changes, by the moment each change takes
/// effect (docs/design/ecs.md amendment 25 point 2): plain bits, recopied in place, nothing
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
            };
            *moment = moment.with(field);
        }
        applied
    }

    /// Whether nothing changed.
    pub const fn is_empty(&self) -> bool {
        self.now.is_empty()
            && self.next_step.is_empty()
            && self.new_archetypes.is_empty()
            && self.at_reload.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{GIB, MIB};

    use t3dd_settings::{SettingRef, TakesEffect};

    use super::*;
    use crate::settings::{EcsAuthoritySettings, EcsDeferredSettings};

    /// The unit of the foundation in the width of the sizes of a chunk.
    const KIB: u32 = {
        let kib = t3dd_base::KIB;
        assert!(kib <= u32::MAX as u64);
        kib as u32
    };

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

    /// The bound of `ecs.entity.max` the design writes (amendment 23 point 13): 2³² − 1 − 2¹⁶,
    /// under the local references of a creation batch.
    #[test]
    fn the_entity_bound_leaves_the_local_references_free() {
        assert_eq!(ENTITY_MAX_MAX, 4_294_901_759);
        assert_eq!(*EcsEntitySettings::MAX_RANGE.end(), ENTITY_MAX_MAX);
        let mut rules = EcsRules::with_rules(unread_cache_facts());
        rules.entity_max = u32::MAX;
        assert_eq!(rules.bounded().entity_max, 4_294_901_759);
    }

    /// A machine whose cache is not read, of pages of 16 KiB.
    fn unread_cache_facts() -> EcsFacts {
        EcsFacts {
            l1d_bytes: None,
            page_bytes: 16 * KIB,
            allowed_bytes: 1 << 34,
            returns_to_system: true,
            memory_budget_bytes: 1 << 33,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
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
        assert_eq!(rules.log_retained_ticks, 32);
        assert_eq!(rules.log_retained_backlog_factor, 2);
        assert_eq!(rules.archetype_warn_tail_fraction, 0.25);
        assert_eq!(rules.events_retention_steps, 2);
        assert_eq!(rules.authority_check, AuthorityCheck::Off);
        assert_eq!(EcsChunkSettings::UNREAD_L1D_BYTES_DEFAULT, 32 * KIB);
        assert_eq!(EcsLogSettings::RETAINED_TICKS_RANGE, 2..=65_536);
        assert_eq!(EcsDeferredSettings::default().reference_depth, 16);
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

    #[test]
    fn bounded_keeps_every_value_in_its_bounds() {
        let mut rules = EcsRules::with_rules(unread_cache_facts());
        assert!(!rules.chunk_rule_read_the_cache());
        rules.chunk_target_bytes = Some(1);
        rules.entity_max = 3;
        rules.chunk_min_rows = 0;
        rules.chunk_l1_fraction = 100.0;
        rules.apply_batch_budget_fraction = f64::NAN;
        rules.world_batch_rows_per_step = 0;
        rules.world_batch_bytes_per_step = u64::MAX;
        rules.log_max_bytes = 0;
        rules.log_retained_ticks = 1;
        rules.archetype_warn_tail_fraction = 0.0;
        rules.events_retention_steps = 99;
        let bounded = rules.bounded();
        assert_eq!(
            bounded.chunk_target_bytes,
            Some(*EcsChunkSettings::TARGET_BYTES_RANGE.start())
        );
        assert_eq!(bounded.entity_max, 1024);
        assert_eq!(bounded.chunk_min_rows, 1);
        assert_eq!(bounded.chunk_l1_fraction, 4.0);
        assert_eq!(bounded.apply_batch_budget_fraction, 0.125);
        assert_eq!(bounded.world_batch_rows_per_step, 1);
        assert_eq!(bounded.world_batch_bytes_per_step, 1 << 30);
        assert_eq!(bounded.log_max_bytes, 1 << 20);
        assert_eq!(bounded.log_retained_ticks, 2);
        assert_eq!(bounded.archetype_warn_tail_fraction, 0.05);
        assert_eq!(bounded.events_retention_steps, 16);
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
        assert_eq!(rules.bounded().chunk_target_bytes, Some(64 * KIB));
        // A quarter of the cache: a smaller chunk, with no value set.
        rules.chunk_l1_fraction = 0.25;
        assert_eq!(rules.bounded().chunk_target_bytes, Some(32 * KIB));
        // A value set wins over the fraction.
        rules.chunk_target_bytes = Some(8 * KIB);
        assert_eq!(rules.bounded().chunk_target_bytes, Some(8 * KIB));
        // Under the page read (16 KiB), within its bounds: taken as it is, never raised to the
        // page (amendment 25 point 26 (d)); the rule itself never goes under the page.
        let mut paged = EcsRules::with_rules(EcsFacts {
            l1d_bytes: Some(32 * KIB),
            ..unread_cache_facts()
        });
        assert_eq!(paged.bounded().chunk_target_bytes, Some(16 * KIB));
        paged.chunk_target_bytes = Some(8 * KIB);
        assert_eq!(paged.bounded().chunk_target_bytes, Some(8 * KIB));
        // The cache unread: the setting that stands for it moves the target.
        let mut unread = EcsRules::with_rules(unread_cache_facts());
        unread.chunk_unread_l1d_bytes = 128 * KIB;
        assert_eq!(unread.bounded().chunk_target_bytes, Some(64 * KIB));
    }

    /// Each setting of the world reaches its field of the rules: a value other than its
    /// default changes the field, and nothing else.
    #[test]
    fn each_setting_reaches_its_rule() {
        let facts = unread_cache_facts();
        let base = EcsRules::from_settings(&EcsSettings::default(), facts);
        type Change = fn(&mut EcsSettings);
        let changes: [(Change, &[RuleField]); 17] = [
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
                &[
                    RuleField::LogRetainedTicks,
                    RuleField::LogRetainedTicksWritten,
                ],
            ),
            (
                |s| s.log.retained_backlog_factor = 3,
                &[
                    RuleField::LogRetainedTicks,
                    RuleField::LogRetainedBacklogFactor,
                ],
            ),
            (
                |s| s.archetype.warn_tail_fraction = 0.5,
                &[RuleField::ArchetypeWarnTailFraction],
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
                    ]
                    .iter()
                    .any(|fields| fields.contains(any))
                })
                .copied()
                .collect::<Vec<_>>();
            assert_eq!(touched, fields, "{fields:?}");
        }
        // Every field of the rules but the facts and the window as written has its setting
        // above.
        assert_eq!(RuleField::ALL.len(), changes.len() + 2);
    }

    /// `ecs.log.retained_ticks` empty takes the rule `auto` on the backlog of the facts; a value
    /// written is taken as it is (amendment 25 point 20).
    #[test]
    fn the_window_of_the_log_is_the_rule_unless_written() {
        let facts = unread_cache_facts();
        let mut settings = EcsSettings::default();
        assert_eq!(settings.log.retained_ticks, None);
        let rule = EcsRules::from_settings(&settings, facts);
        assert_eq!(rule.log_retained_ticks_written, None);
        assert_eq!(
            rule.log_retained_ticks,
            facts.max_backlog_ticks * settings.log.retained_backlog_factor
        );
        settings.log.retained_ticks = Some(100);
        let written = EcsRules::from_settings(&settings, facts);
        assert_eq!(written.log_retained_ticks, 100);
        assert_eq!(written.log_retained_ticks_written, Some(100));
        // The factor of the rule moves the window only while it is empty.
        settings.log.retained_backlog_factor = 5;
        assert_eq!(
            EcsRules::from_settings(&settings, facts).log_retained_ticks,
            100
        );
        settings.log.retained_ticks = None;
        assert_eq!(
            EcsRules::from_settings(&settings, facts).log_retained_ticks,
            80
        );
    }

    /// The bound of the log, rewritten as « the cap, then the floor » with a named conversion,
    /// gives what its first form gave in every case, a floor above the cap included.
    #[test]
    fn the_rule_of_the_log_gives_what_its_first_form_gave() {
        let first_form = |allowed: u64, fraction: f64, floor: u64, cap: u64| {
            let share = (allowed as f64 * fraction) as u64;
            share.max(floor).min(cap.max(floor))
        };
        let bytes = [
            0,
            1,
            2,
            1_023,
            1_024,
            MIB - 1,
            MIB,
            MIB + 1,
            16 * GIB,
            (1 << 53) - 1,
            1 << 53,
            (1 << 53) + 1,
            (1 << 63) + 12_345,
            u64::MAX - 1,
            u64::MAX,
        ];
        let fractions = [
            0.0,
            EcsLogSettings::MEMORY_FRACTION_DEFAULT,
            0.3,
            1.0,
            2.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
        ];
        for allowed in bytes {
            for fraction in fractions {
                for floor in bytes {
                    for cap in bytes {
                        assert_eq!(
                            log_max_bytes_rule(allowed, fraction, floor, cap),
                            first_form(allowed, fraction, floor, cap),
                            "{allowed} × {fraction}, floor {floor}, cap {cap}"
                        );
                    }
                }
            }
        }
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
            F::LogRetainedTicks => Some(F::LogRetainedTicksWritten),
            F::LogRetainedTicksWritten => Some(F::LogRetainedBacklogFactor),
            F::LogRetainedBacklogFactor => Some(F::ArchetypeWarnTailFraction),
            F::ArchetypeWarnTailFraction => Some(F::EventsRetentionSteps),
            F::EventsRetentionSteps => Some(F::AuthorityCheck),
            F::AuthorityCheck => Some(F::Facts),
            F::Facts => None,
        }
    }

    /// The setting a field is drawn from; `None` for the facts. A `match` without a default
    /// arm, as `next_field`.
    const fn setting_of(field: RuleField) -> Option<SettingRef> {
        use RuleField as F;
        Some(match field {
            F::ChunkTargetBytes => EcsChunkSettings::TARGET_BYTES,
            F::ChunkL1Fraction => EcsChunkSettings::L1_FRACTION,
            F::ChunkMinRows => EcsChunkSettings::MIN_ROWS,
            F::ChunkMaxRows => EcsChunkSettings::MAX_ROWS,
            F::ChunkSparePerColumn => EcsChunkSettings::SPARE_PER_COLUMN,
            F::ChunkUnreadL1dBytes => EcsChunkSettings::UNREAD_L1D_BYTES,
            F::EntityMax => EcsEntitySettings::MAX,
            F::EntityBlockEntries => EcsEntitySettings::BLOCK_ENTRIES,
            F::ApplyBatchBudgetFraction => EcsApplySettings::BATCH_BUDGET_FRACTION,
            F::WorldBatchRowsPerStep => EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP,
            F::WorldBatchBytesPerStep => EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP,
            F::LogMaxBytes => EcsLogSettings::MAX_BYTES,
            F::LogRetainedTicks | F::LogRetainedTicksWritten => EcsLogSettings::RETAINED_TICKS,
            F::LogRetainedBacklogFactor => EcsLogSettings::RETAINED_BACKLOG_FACTOR,
            F::ArchetypeWarnTailFraction => EcsArchetypeSettings::WARN_TAIL_FRACTION,
            F::EventsRetentionSteps => EcsEventsSettings::RETENTION_STEPS,
            F::AuthorityCheck => EcsAuthoritySettings::CHECK,
            F::Facts => return None,
        })
    }

    /// `RuleField::ALL` holds every field once, in the order of `EcsRules`, and each has its
    /// bit in the mask of a `RuleFields`.
    #[test]
    fn every_field_of_the_rules_is_listed_in_order() {
        // `EcsRules` unpacked whole, without `..`, in the order of `next_field`: a field added
        // to the rules stops the compilation here until its variant is written.
        let EcsRules {
            chunk_target_bytes: _,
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
            log_retained_ticks_written: _,
            log_retained_backlog_factor: _,
            archetype_warn_tail_fraction: _,
            events_retention_steps: _,
            authority_check: _,
            facts: _,
        } = EcsRules::with_rules(unread_cache_facts());
        let mut chain = vec![RuleField::ChunkTargetBytes];
        while let Some(next) = chain.last().copied().and_then(next_field) {
            chain.push(next);
        }
        assert_eq!(RuleField::ALL, &chain[..]);
        for (rank, field) in RuleField::ALL.iter().enumerate() {
            assert_eq!(*field as usize, rank, "{field:?}");
        }
        assert!(u32::try_from(RuleField::ALL.len()).is_ok_and(|count| count <= u32::BITS));
        let mut mask = 0_u32;
        for field in RuleField::ALL {
            assert_eq!(mask & field.bit(), 0, "{field:?}");
            mask |= field.bit();
        }
        assert_eq!(mask.count_ones() as usize, RuleField::ALL.len());
    }

    /// The fields taken « at the reload » are those whose setting is declared `reload`.
    #[test]
    fn the_fields_taken_at_the_reload_are_those_declared_so() -> Result<(), &'static str> {
        for field in RuleField::ALL {
            let Some(setting) = setting_of(*field) else {
                continue;
            };
            let decl = setting.decl().ok_or("a setting of the rules is declared")?;
            assert_eq!(
                matches!(decl.takes_effect, TakesEffect::Reload { .. }),
                field.moment() == Moment::AtReload,
                "{field:?}, {}",
                decl.name
            );
        }
        Ok(())
    }

    /// Each change lands at the moment the design promises (amendment 25 point 2).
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
    fn rules_applied_allocate_nothing() {
        let facts = unread_cache_facts();
        let old = EcsRules::from_settings(&EcsSettings::default(), facts);
        let mut new = old;
        new.log_max_bytes = 1 << 30;
        let mut applied = RulesApplied::default();
        let allocations =
            allocation_counter::measure(|| applied = RulesApplied::between(&old, &new)).count_total;
        assert_eq!(allocations, 0);
        assert!(applied.now.contains(RuleField::LogMaxBytes));
    }
}
