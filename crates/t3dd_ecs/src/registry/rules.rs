//! The values of the settings of the world (`ecs.*`, docs/design/ecs.md §9), as plain values,
//! with their defaults, their bounds and the rules of those whose default depends on the
//! machine: pure functions of the facts read at start (DEC-105).
//!
//! The settings themselves are declared by the lot of the settings (`src/settings`), which
//! gives each its name, scope and moment of effect; this module writes once what that
//! declaration needs, inside the crate (the defaults and the bounds), and the values a world
//! is made with (`EcsRules`, `EcsFacts`), the only public part.

/// The size the chunk rule takes for the first-level data cache when the fact
/// `cpu.levels.l1d_bytes` is missing: 32 KiB, the most common size on x86-64 and Arm cores,
/// and no more than half that of Apple chips. A wrong guess costs speed only, never a result;
/// a constant rather than a setting because an author who knows the machine sets
/// `ecs.chunk.target_bytes` directly (§9, constants kept).
pub(crate) const L1D_UNKNOWN_BYTES: u32 = 32 * 1024;

/// The greatest target size of a chunk: 1 MiB, the upper bound of `ecs.chunk.target_bytes`.
pub(crate) const CHUNK_TARGET_BYTES_MAX: u32 = 1024 * 1024;

/// Default of `ecs.chunk.l1_fraction`: one half of the cache, by fallback (`prep-ecs` read
/// no gap out of the noise between 1/8 and 2; to settle by the second round, TM-E2).
pub(crate) const DEFAULT_CHUNK_L1_FRACTION: f64 = 0.5;
/// Lower bound of `ecs.chunk.l1_fraction`.
pub(crate) const CHUNK_L1_FRACTION_MIN: f64 = 0.125;
/// Upper bound of `ecs.chunk.l1_fraction`.
pub(crate) const CHUNK_L1_FRACTION_MAX: f64 = 4.0;

/// Default of `ecs.chunk.min_rows`: a chunk holds at least one whole 64-bit word of switch
/// bits, which the walk of enabled runs reads at once, and its header weighs about 2 % of a
/// chunk of 32-byte rows.
pub(crate) const DEFAULT_CHUNK_MIN_ROWS: u32 = 64;
/// Lower bound of `ecs.chunk.min_rows`.
pub(crate) const CHUNK_MIN_ROWS_MIN: u32 = 1;
/// Upper bound of `ecs.chunk.min_rows`.
pub(crate) const CHUNK_MIN_ROWS_MAX: u32 = 65_536;

/// Default of `ecs.chunk.max_rows`: past it, a chunk of an archetype of tiny components
/// becomes a unit of work too big to share.
pub(crate) const DEFAULT_CHUNK_MAX_ROWS: u32 = 16_384;
/// Lower bound of `ecs.chunk.max_rows`.
pub(crate) const CHUNK_MAX_ROWS_MIN: u32 = 64;
/// Upper bound of `ecs.chunk.max_rows`.
pub(crate) const CHUNK_MAX_ROWS_MAX: u32 = 1_048_576;

/// Default of `ecs.chunk.spare_per_column`: a population that oscillates around the edge of
/// a chunk allocates nothing; the emptied chunks past it go back at the step `trim` only.
pub(crate) const DEFAULT_CHUNK_SPARE_PER_COLUMN: u32 = 1;
/// Upper bound of `ecs.chunk.spare_per_column` (the lower bound is zero).
pub(crate) const CHUNK_SPARE_PER_COLUMN_MAX: u32 = 64;

/// Default of `ecs.entity.max`: 2²⁴; it reserves the table of the blocks of entities (eight
/// bytes per block), not the entities.
pub(crate) const DEFAULT_ENTITY_MAX: u32 = 1 << 24;
/// Lower bound of `ecs.entity.max`.
pub(crate) const ENTITY_MAX_MIN: u32 = 1 << 10;
/// Upper bound of `ecs.entity.max`: under the indexes the table never hands out, `u32::MAX`
/// (`EntityHandle::DANGLING` and the pending entities of the lanes) and the 2¹⁶ indexes just
/// under it (the local references of a creation batch, one per section): the highest index
/// handed out, `ENTITY_MAX_MAX - 1`, is the one below them.
pub(crate) const ENTITY_MAX_MAX: u32 = u32::MAX - crate::deferred::lanes::MOST_SECTIONS;

/// Default of `ecs.entity.block_entries`: 16 384 entries of 12 bytes (192 KiB per block); at
/// 2²⁴ entities, the table of blocks has 1 024 entries.
pub(crate) const DEFAULT_ENTITY_BLOCK_ENTRIES: u32 = 16_384;
/// Lower bound of `ecs.entity.block_entries`.
pub(crate) const ENTITY_BLOCK_ENTRIES_MIN: u32 = 1024;
/// Upper bound of `ecs.entity.block_entries`.
pub(crate) const ENTITY_BLOCK_ENTRIES_MAX: u32 = 1 << 20;

/// Default of `ecs.apply.batch_budget_fraction`: an eighth of the nominal step, for batches
/// of origin `Service` only.
pub(crate) const DEFAULT_APPLY_BATCH_BUDGET_FRACTION: f64 = 0.125;
/// Lower bound of `ecs.apply.batch_budget_fraction`.
pub(crate) const APPLY_BATCH_BUDGET_FRACTION_MIN: f64 = 0.01;
/// Upper bound of `ecs.apply.batch_budget_fraction`.
pub(crate) const APPLY_BATCH_BUDGET_FRACTION_MAX: f64 = 1.0;
/// Default of `ecs.apply.world_batch_rows_per_step`: a property of the game, never of the
/// machine, so that a batch is cut at the same steps everywhere.
pub(crate) const DEFAULT_WORLD_BATCH_ROWS_PER_STEP: u32 = 16_384;
/// Lower bound of `ecs.apply.world_batch_rows_per_step`.
pub(crate) const WORLD_BATCH_ROWS_PER_STEP_MIN: u32 = 1;
/// Upper bound of `ecs.apply.world_batch_rows_per_step`.
pub(crate) const WORLD_BATCH_ROWS_PER_STEP_MAX: u32 = 1_048_576;
/// Default of `ecs.apply.world_batch_bytes_per_step`: 2 MiB copied per step.
pub(crate) const DEFAULT_WORLD_BATCH_BYTES_PER_STEP: u64 = 2 * 1024 * 1024;
/// Lower bound of `ecs.apply.world_batch_bytes_per_step`: 4 KiB.
pub(crate) const WORLD_BATCH_BYTES_PER_STEP_MIN: u64 = 4 * 1024;
/// Upper bound of `ecs.apply.world_batch_bytes_per_step`: 1 GiB.
pub(crate) const WORLD_BATCH_BYTES_PER_STEP_MAX: u64 = 1024 * 1024 * 1024;

/// The share of the memory allowed to the process that the structure log may hold:
/// 1/1024 (`ecs.log.max_bytes`).
pub(crate) const LOG_MAX_BYTES_DIVISOR: u64 = 1024;
/// Lower bound of the rule of `ecs.log.max_bytes`: 1 MiB.
pub(crate) const LOG_MAX_BYTES_RULE_MIN: u64 = 1024 * 1024;
/// Upper bound of the rule of `ecs.log.max_bytes`: 256 MiB.
pub(crate) const LOG_MAX_BYTES_RULE_MAX: u64 = 256 * 1024 * 1024;
/// Lower bound of `ecs.log.max_bytes`: 1 MiB.
pub(crate) const LOG_MAX_BYTES_MIN: u64 = 1024 * 1024;
/// Upper bound of `ecs.log.max_bytes`: 4 GiB.
pub(crate) const LOG_MAX_BYTES_MAX: u64 = 4 * 1024 * 1024 * 1024;
/// The factor of the rule of `ecs.log.retained_ticks`: twice the backlog of a batch of steps
/// (`frame.sim.max_backlog_ticks`), so that a reader out of the step that passes once per
/// batch never misses a step, even one batch late.
pub(crate) const LOG_RETAINED_TICKS_FACTOR: u32 = 2;
/// Lower bound of `ecs.log.retained_ticks`.
pub(crate) const LOG_RETAINED_TICKS_MIN: u32 = 2;
/// Upper bound of `ecs.log.retained_ticks`.
pub(crate) const LOG_RETAINED_TICKS_MAX: u32 = 65_536;

/// Default of `ecs.archetype.warn_tail_fraction`: a warning when the empty rows of the last
/// chunks of archetypes pass a quarter of the memory of the chunks.
pub(crate) const DEFAULT_ARCHETYPE_WARN_TAIL_FRACTION: f64 = 0.25;
/// Lower bound of `ecs.archetype.warn_tail_fraction`.
pub(crate) const ARCHETYPE_WARN_TAIL_FRACTION_MIN: f64 = 0.05;
/// Upper bound of `ecs.archetype.warn_tail_fraction`.
pub(crate) const ARCHETYPE_WARN_TAIL_FRACTION_MAX: f64 = 1.0;
/// Default of `ecs.spatial.level_pass_margin`: the cheapest form predicted, without bias.
pub(crate) const DEFAULT_SPATIAL_LEVEL_PASS_MARGIN: f64 = 1.0;
/// Lower bound of `ecs.spatial.level_pass_margin`.
pub(crate) const SPATIAL_LEVEL_PASS_MARGIN_MIN: f64 = 0.25;
/// Upper bound of `ecs.spatial.level_pass_margin`.
pub(crate) const SPATIAL_LEVEL_PASS_MARGIN_MAX: f64 = 4.0;
/// Default of `ecs.spatial.shear_tolerance`, on the dot product of the normed columns.
pub(crate) const DEFAULT_SPATIAL_SHEAR_TOLERANCE: f64 = 1e-5;
/// Lower bound of `ecs.spatial.shear_tolerance`.
pub(crate) const SPATIAL_SHEAR_TOLERANCE_MIN: f64 = 0.0;
/// Upper bound of `ecs.spatial.shear_tolerance`.
pub(crate) const SPATIAL_SHEAR_TOLERANCE_MAX: f64 = 1e-2;
/// Default of `ecs.events.retention_steps`: the step of the emission and the next one.
pub(crate) const DEFAULT_EVENTS_RETENTION_STEPS: u32 = 2;
/// Lower bound of `ecs.events.retention_steps`.
pub(crate) const EVENTS_RETENTION_STEPS_MIN: u32 = 1;
/// Upper bound of `ecs.events.retention_steps`.
pub(crate) const EVENTS_RETENTION_STEPS_MAX: u32 = 16;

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
/// facts their rules read. Every field has its default (`EcsRules::with_rules`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EcsRules {
    /// `ecs.chunk.target_bytes`: the target size of a chunk, in bytes; `None` (the default)
    /// derives it from `chunk_l1_fraction` and the first-level cache read (`bounded`).
    pub chunk_target_bytes: Option<u32>,
    /// `ecs.chunk.l1_fraction`: the share of the first-level cache a chunk aims at.
    pub chunk_l1_fraction: f64,
    /// `ecs.chunk.min_rows`.
    pub chunk_min_rows: u32,
    /// `ecs.chunk.max_rows`.
    pub chunk_max_rows: u32,
    /// `ecs.chunk.spare_per_column`: the emptied chunks each column keeps at `trim`.
    pub chunk_spare_per_column: u32,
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
    /// `ecs.log.retained_ticks`.
    pub log_retained_ticks: u32,
    /// `ecs.archetype.warn_tail_fraction`.
    pub archetype_warn_tail_fraction: f64,
    /// `ecs.spatial.level_pass_margin`.
    pub spatial_level_pass_margin: f64,
    /// `ecs.spatial.shear_tolerance`.
    pub spatial_shear_tolerance: f64,
    /// `ecs.events.retention_steps`.
    pub events_retention_steps: u32,
    /// The facts the rules read.
    pub facts: EcsFacts,
}

impl EcsRules {
    /// Every default: the fixed ones, and the rules on `facts`.
    pub fn with_rules(facts: EcsFacts) -> Self {
        Self {
            chunk_target_bytes: None,
            chunk_l1_fraction: DEFAULT_CHUNK_L1_FRACTION,
            chunk_min_rows: DEFAULT_CHUNK_MIN_ROWS,
            chunk_max_rows: DEFAULT_CHUNK_MAX_ROWS,
            chunk_spare_per_column: DEFAULT_CHUNK_SPARE_PER_COLUMN,
            entity_max: DEFAULT_ENTITY_MAX,
            entity_block_entries: DEFAULT_ENTITY_BLOCK_ENTRIES,
            apply_batch_budget_fraction: DEFAULT_APPLY_BATCH_BUDGET_FRACTION,
            world_batch_rows_per_step: DEFAULT_WORLD_BATCH_ROWS_PER_STEP,
            world_batch_bytes_per_step: DEFAULT_WORLD_BATCH_BYTES_PER_STEP,
            log_max_bytes: log_max_bytes_rule(facts.allowed_bytes),
            log_retained_ticks: log_retained_ticks_rule(facts.max_backlog_ticks),
            archetype_warn_tail_fraction: DEFAULT_ARCHETYPE_WARN_TAIL_FRACTION,
            spatial_level_pass_margin: DEFAULT_SPATIAL_LEVEL_PASS_MARGIN,
            spatial_shear_tolerance: DEFAULT_SPATIAL_SHEAR_TOLERANCE,
            events_retention_steps: DEFAULT_EVENTS_RETENTION_STEPS,
            facts,
        }
    }

    /// Whether the chunk rule read the first-level cache, or took `L1D_UNKNOWN_BYTES`.
    pub const fn chunk_rule_read_the_cache(&self) -> bool {
        self.facts.l1d_bytes.is_some()
    }

    /// The target size of a chunk: the value set, or the rule on `chunk_l1_fraction` and the
    /// first-level cache read. Within its bounds once `bounded`.
    pub fn chunk_target(&self) -> u32 {
        self.chunk_target_bytes.unwrap_or_else(|| {
            chunk_target_bytes_rule(
                self.chunk_l1_fraction,
                self.facts.l1d_bytes,
                self.facts.page_bytes,
            )
        })
    }

    /// The values held within the bounds of each setting, the target size of a chunk derived
    /// when it is not set: what a world is made with, so that a value written out of its
    /// bounds in a source never reaches the storage. A fraction that is not a number takes
    /// its default.
    pub fn bounded(mut self) -> Self {
        self.chunk_l1_fraction = bounded_real(
            self.chunk_l1_fraction,
            CHUNK_L1_FRACTION_MIN,
            CHUNK_L1_FRACTION_MAX,
            DEFAULT_CHUNK_L1_FRACTION,
        );
        let page = self.facts.page_bytes.clamp(1, CHUNK_TARGET_BYTES_MAX);
        self.chunk_target_bytes = Some(self.chunk_target().clamp(page, CHUNK_TARGET_BYTES_MAX));
        self.chunk_min_rows = self
            .chunk_min_rows
            .clamp(CHUNK_MIN_ROWS_MIN, CHUNK_MIN_ROWS_MAX);
        self.chunk_max_rows = self
            .chunk_max_rows
            .clamp(CHUNK_MAX_ROWS_MIN, CHUNK_MAX_ROWS_MAX);
        self.chunk_spare_per_column = self.chunk_spare_per_column.min(CHUNK_SPARE_PER_COLUMN_MAX);
        self.entity_max = self.entity_max.clamp(ENTITY_MAX_MIN, ENTITY_MAX_MAX);
        self.entity_block_entries = self
            .entity_block_entries
            .clamp(ENTITY_BLOCK_ENTRIES_MIN, ENTITY_BLOCK_ENTRIES_MAX);
        self.apply_batch_budget_fraction = bounded_real(
            self.apply_batch_budget_fraction,
            APPLY_BATCH_BUDGET_FRACTION_MIN,
            APPLY_BATCH_BUDGET_FRACTION_MAX,
            DEFAULT_APPLY_BATCH_BUDGET_FRACTION,
        );
        self.world_batch_rows_per_step = self
            .world_batch_rows_per_step
            .clamp(WORLD_BATCH_ROWS_PER_STEP_MIN, WORLD_BATCH_ROWS_PER_STEP_MAX);
        self.world_batch_bytes_per_step = self.world_batch_bytes_per_step.clamp(
            WORLD_BATCH_BYTES_PER_STEP_MIN,
            WORLD_BATCH_BYTES_PER_STEP_MAX,
        );
        self.log_max_bytes = self
            .log_max_bytes
            .clamp(LOG_MAX_BYTES_MIN, LOG_MAX_BYTES_MAX);
        self.log_retained_ticks = self
            .log_retained_ticks
            .clamp(LOG_RETAINED_TICKS_MIN, LOG_RETAINED_TICKS_MAX);
        self.archetype_warn_tail_fraction = bounded_real(
            self.archetype_warn_tail_fraction,
            ARCHETYPE_WARN_TAIL_FRACTION_MIN,
            ARCHETYPE_WARN_TAIL_FRACTION_MAX,
            DEFAULT_ARCHETYPE_WARN_TAIL_FRACTION,
        );
        self.spatial_level_pass_margin = bounded_real(
            self.spatial_level_pass_margin,
            SPATIAL_LEVEL_PASS_MARGIN_MIN,
            SPATIAL_LEVEL_PASS_MARGIN_MAX,
            DEFAULT_SPATIAL_LEVEL_PASS_MARGIN,
        );
        self.spatial_shear_tolerance = bounded_real(
            self.spatial_shear_tolerance,
            SPATIAL_SHEAR_TOLERANCE_MIN,
            SPATIAL_SHEAR_TOLERANCE_MAX,
            DEFAULT_SPATIAL_SHEAR_TOLERANCE,
        );
        self.events_retention_steps = self
            .events_retention_steps
            .clamp(EVENTS_RETENTION_STEPS_MIN, EVENTS_RETENTION_STEPS_MAX);
        self
    }
}

/// `value` within `min` and `max`; `default` when it is not a number.
fn bounded_real(value: f64, min: f64, max: f64, default: f64) -> f64 {
    if value.is_nan() {
        default
    } else {
        value.clamp(min, max)
    }
}

/// `ecs.chunk.target_bytes`: the greatest power of two at or below `l1_fraction` × the
/// first-level data cache of the frame workers (`L1D_UNKNOWN_BYTES` when the fact is
/// missing), between one page and `CHUNK_TARGET_BYTES_MAX`. 64 KiB for a cache of 128 KiB at
/// one half, 16 KiB for one of 32 or 48 KiB.
pub(crate) fn chunk_target_bytes_rule(
    l1_fraction: f64,
    l1d_bytes: Option<u32>,
    page_bytes: u32,
) -> u32 {
    let cache = f64::from(l1d_bytes.unwrap_or(L1D_UNKNOWN_BYTES));
    let fraction = l1_fraction.clamp(CHUNK_L1_FRACTION_MIN, CHUNK_L1_FRACTION_MAX);
    let wanted = cache * fraction;
    // Halve from the greatest size down to the first that fits: exact powers of two, no cast.
    let mut size = CHUNK_TARGET_BYTES_MAX;
    while size > 1 && f64::from(size) > wanted {
        size /= 2;
    }
    let page = page_bytes.clamp(1, CHUNK_TARGET_BYTES_MAX);
    size.max(page.next_power_of_two().min(CHUNK_TARGET_BYTES_MAX))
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

/// `ecs.log.max_bytes`: 1/1024 of the memory allowed to the process, between 1 MiB and
/// 256 MiB (16 MiB for 16 GiB allowed).
pub(crate) const fn log_max_bytes_rule(allowed_bytes: u64) -> u64 {
    let share = allowed_bytes / LOG_MAX_BYTES_DIVISOR;
    if share < LOG_MAX_BYTES_RULE_MIN {
        LOG_MAX_BYTES_RULE_MIN
    } else if share > LOG_MAX_BYTES_RULE_MAX {
        LOG_MAX_BYTES_RULE_MAX
    } else {
        share
    }
}

/// `ecs.log.retained_ticks` = `auto`: twice `frame.sim.max_backlog_ticks`, within its bounds
/// (32 at 120 steps per second, whose backlog is 16).
pub(crate) const fn log_retained_ticks_rule(max_backlog_ticks: u32) -> u32 {
    let ticks = max_backlog_ticks.saturating_mul(LOG_RETAINED_TICKS_FACTOR);
    if ticks < LOG_RETAINED_TICKS_MIN {
        LOG_RETAINED_TICKS_MIN
    } else if ticks > LOG_RETAINED_TICKS_MAX {
        LOG_RETAINED_TICKS_MAX
    } else {
        ticks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIB: u32 = 1024;

    #[test]
    fn chunk_target_follows_the_cache() {
        // The table of §3.5: one half of the cache of the frame workers.
        assert_eq!(
            chunk_target_bytes_rule(0.5, Some(32 * KIB), 4 * KIB),
            16 * KIB
        );
        assert_eq!(
            chunk_target_bytes_rule(0.5, Some(48 * KIB), 4 * KIB),
            16 * KIB
        );
        assert_eq!(
            chunk_target_bytes_rule(0.5, Some(128 * KIB), 16 * KIB),
            64 * KIB
        );
        assert_eq!(
            chunk_target_bytes_rule(0.5, Some(64 * KIB), 4 * KIB),
            32 * KIB
        );
        // The fact missing: the fallback constant, and the rule says it.
        assert_eq!(chunk_target_bytes_rule(0.5, None, 4 * KIB), 16 * KIB);
        // Never under a page, never above 1 MiB.
        assert_eq!(
            chunk_target_bytes_rule(0.125, Some(32 * KIB), 64 * KIB),
            64 * KIB
        );
        assert_eq!(
            chunk_target_bytes_rule(4.0, Some(1024 * KIB), 4 * KIB),
            1024 * KIB
        );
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

    #[test]
    fn log_rules() {
        let gib = 1024 * 1024 * 1024_u64;
        assert_eq!(log_max_bytes_rule(16 * gib), 16 * 1024 * 1024);
        assert_eq!(log_max_bytes_rule(0), LOG_MAX_BYTES_RULE_MIN);
        assert_eq!(log_max_bytes_rule(u64::MAX), LOG_MAX_BYTES_RULE_MAX);
        assert_eq!(log_retained_ticks_rule(16), 32);
        assert_eq!(log_retained_ticks_rule(0), LOG_RETAINED_TICKS_MIN);
    }

    /// The bound of `ecs.entity.max` the design writes (amendment 23 point 13): 2³² − 1 − 2¹⁶,
    /// under the local references of a creation batch.
    #[test]
    fn the_entity_bound_leaves_the_local_references_free() {
        assert_eq!(ENTITY_MAX_MAX, 4_294_901_759);
        let mut rules = EcsRules::with_rules(EcsFacts {
            l1d_bytes: None,
            page_bytes: 16 * KIB,
            allowed_bytes: 1 << 34,
            returns_to_system: true,
            memory_budget_bytes: 1 << 33,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
        });
        rules.entity_max = u32::MAX;
        assert_eq!(rules.bounded().entity_max, 4_294_901_759);
    }

    #[test]
    fn bounded_keeps_every_value_in_its_bounds() {
        let facts = EcsFacts {
            l1d_bytes: None,
            page_bytes: 16 * KIB,
            allowed_bytes: 1 << 34,
            returns_to_system: true,
            memory_budget_bytes: 1 << 33,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
        };
        let mut rules = EcsRules::with_rules(facts);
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
        rules.spatial_level_pass_margin = 9.0;
        rules.spatial_shear_tolerance = -1.0;
        rules.events_retention_steps = 99;
        let bounded = rules.bounded();
        assert_eq!(bounded.chunk_target_bytes, Some(16 * KIB));
        assert_eq!(bounded.entity_max, ENTITY_MAX_MIN);
        assert_eq!(bounded.chunk_min_rows, CHUNK_MIN_ROWS_MIN);
        assert_eq!(bounded.chunk_l1_fraction, CHUNK_L1_FRACTION_MAX);
        assert_eq!(
            bounded.apply_batch_budget_fraction,
            DEFAULT_APPLY_BATCH_BUDGET_FRACTION
        );
        assert_eq!(
            bounded.world_batch_rows_per_step,
            WORLD_BATCH_ROWS_PER_STEP_MIN
        );
        assert_eq!(
            bounded.world_batch_bytes_per_step,
            WORLD_BATCH_BYTES_PER_STEP_MAX
        );
        assert_eq!(bounded.log_max_bytes, LOG_MAX_BYTES_MIN);
        assert_eq!(bounded.log_retained_ticks, LOG_RETAINED_TICKS_MIN);
        assert_eq!(
            bounded.archetype_warn_tail_fraction,
            ARCHETYPE_WARN_TAIL_FRACTION_MIN
        );
        assert_eq!(
            bounded.spatial_level_pass_margin,
            SPATIAL_LEVEL_PASS_MARGIN_MAX
        );
        assert_eq!(bounded.spatial_shear_tolerance, SPATIAL_SHEAR_TOLERANCE_MIN);
        assert_eq!(bounded.events_retention_steps, EVENTS_RETENTION_STEPS_MAX);
    }

    #[test]
    fn chunk_target_derived_from_the_fraction_unless_set() {
        let facts = EcsFacts {
            l1d_bytes: Some(128 * KIB),
            page_bytes: 4 * KIB,
            allowed_bytes: 1 << 34,
            returns_to_system: true,
            memory_budget_bytes: 1 << 33,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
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
    }
}
