//! The settings of the world that the merged code reads (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, `013-surface-de-commande.md` precision 25
//! points 1, 4, 5 and 7): the chunks, the table of the entities, the application of the
//! deferred changes, the structure log, the archetypes, the events, the authority, and three
//! build settings: the depth of the walk for references, the room of the verdicts kept by
//! a judgment (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 11) and the size of the cache of the
//! deferred writer (precision 34 point 6). Each is declared once, here, its
//! default and its bounds in its attributes: `EcsRules` is made from these sets
//! (`EcsRules::from_settings`), never from a number of its own.
//!
//! A name of setting is the domain of its set followed by the name of its field: one set per
//! domain, gathered in `EcsSettings`.
//!
//! Two defaults are rules on the machine (DEC-105), written once in `registry::rules` and run
//! here by the registry on the facts and the settings they declare: the target size of a chunk
//! and the bound of the structure log. The rule `auto` of the steps the log keeps is applied
//! by the rules of the world (`EcsRules::log_window`), on the backlog of its track.

use t3dd_base::{BuildSetting, build_setting};
use t3dd_reflect::{Reflect, ReflectError};
use t3dd_settings::fact_names::{CPU_LEVELS, MEMORY_ALLOWED_BYTES, MEMORY_PAGE_BYTES};
use t3dd_settings::{
    CombinationError, CpuLevel, FactView, FieldBits, FieldIndex, KindMismatch, SettingSetDecl,
    SettingSetValue, SettingValue, Settings,
};

use crate::deferred::AuthorityCheck;
use crate::registry::decl::Tracking;
use crate::registry::error::EcsError;
use crate::registry::rules::{
    ENTITY_MAX_MAX, EcsFacts, EcsRules, chunk_target_bytes_rule, log_max_bytes_rule,
};

// ----- the build setting of the walk for references ----------------------------------------

/// Setting default (ecs.deferred.reference_depth): the bound of the walks of the references to
/// entities when the build says nothing.
pub const REFERENCE_DEPTH_DEFAULT: u64 = 16;

/// Setting bound (ecs.deferred.reference_depth): the shallowest bound, one level.
pub const REFERENCE_DEPTH_LEAST: u64 = 1;

/// Setting bound (ecs.deferred.reference_depth): the deepest bound. The depth bounds three
/// things of the walks of the references (the table of a freeze, made at its end, is exact and
/// bounded by nothing but its types: docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 12): in a walk out
/// of a step (a document, a composition), the composites a judgment enters and the chain of
/// containers it follows, past which a part « may hold one », a walk more, never a wrong
/// answer (`013-surface-de-commande.md` precision 25 points 23 and 27, precision 34 point 10); and, in every walk, the
/// values entered one inside the other, at most `FIELD_PATH_BYTES` × (1 + the depth), past
/// which the value is refused, never a stack worn out (precision 34 point 13).
pub const REFERENCE_DEPTH_MOST: u64 = 32;

/// The build setting `ecs.deferred.reference_depth`, read once, at compile time.
const REFERENCE_DEPTH_SETTING: BuildSetting = build_setting!(
    "ecs.deferred.reference_depth",
    "T3DD_ECS_DEFERRED_REFERENCE_DEPTH",
    REFERENCE_DEPTH_DEFAULT,
    REFERENCE_DEPTH_LEAST,
    REFERENCE_DEPTH_MOST
);

/// The depth this build was compiled with: the build setting `ecs.deferred.reference_depth`,
/// a count of levels, read as a `u32` (a most value past it would stop the compilation).
pub const REFERENCE_DEPTH: u32 = REFERENCE_DEPTH_SETTING.value_u32();

// ----- the build setting of the room of the verdicts of a judgment ------------------------

/// Setting default (ecs.deferred.judged_room): how many verdicts a judgment of a value keeps
/// when the build says nothing.
pub const JUDGED_ROOM_DEFAULT: u64 = 16;

/// Setting bound (ecs.deferred.judged_room): the smallest room, one verdict.
pub const JUDGED_ROOM_LEAST: u64 = 1;

/// Setting bound (ecs.deferred.judged_room): the largest room. The identity of each verdict
/// kept (16 bytes) is looked at for each description judged, and each verdict holds 24 bytes
/// of the stack: 1.5 KiB at this bound.
pub const JUDGED_ROOM_MOST: u64 = 64;

/// The build setting `ecs.deferred.judged_room`, read once, at compile time: the walks of the
/// references out of a step size the verdicts they keep by it (`deferred::values::JUDGED_ROOM`).
pub(crate) const JUDGED_ROOM_SETTING: BuildSetting = build_setting!(
    "ecs.deferred.judged_room",
    "T3DD_ECS_DEFERRED_JUDGED_ROOM",
    JUDGED_ROOM_DEFAULT,
    JUDGED_ROOM_LEAST,
    JUDGED_ROOM_MOST
);

// ----- the build setting of the cache of the deferred writer -------------------------------

/// Setting default (ecs.deferred.cached_types): how many types of value a deferred writer
/// keeps at hand when the build says nothing.
pub const CACHED_TYPES_DEFAULT: u64 = 8;

/// Setting bound (ecs.deferred.cached_types): the smallest cache, one type.
pub const CACHED_TYPES_LEAST: u64 = 1;

/// Setting bound (ecs.deferred.cached_types): the largest cache. Each record compares every
/// entry before a hashed search; past this, the comparisons cost more than the search.
pub const CACHED_TYPES_MOST: u64 = 32;

/// The build setting `ecs.deferred.cached_types`, read once, at compile time: the deferred
/// writer sizes its cache by it (`deferred::writer::CACHED_TYPES`).
pub(crate) const CACHED_TYPES_SETTING: BuildSetting = build_setting!(
    "ecs.deferred.cached_types",
    "T3DD_ECS_DEFERRED_CACHED_TYPES",
    CACHED_TYPES_DEFAULT,
    CACHED_TYPES_LEAST,
    CACHED_TYPES_MOST
);

// ----- the facts and the settings the rules read --------------------------------------------

/// The first-level data cache a chunk is sized for: the smallest of the levels that carry frame
/// workers (`CpuLevel::frame_workers` > 0, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 8), since a
/// chunk is read by a worker of any of them; when no level says its frame workers (before the
/// facade fills them, or a fact given by hand without them), the fastest level in use
/// (`cpu.levels` lists them from the fastest, and the scheduler puts its frame workers there
/// first, docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md §3.3). `None` when the system does not say the cache.
fn frame_level_l1d(view: &FactView<'_>) -> Option<u32> {
    let levels = view.levels(CPU_LEVELS);
    let cache = |level: &CpuLevel| {
        u32::try_from(level.l1d_bytes)
            .ok()
            .filter(|bytes| *bytes > 0)
    };
    let mut carrying = levels
        .iter()
        .filter(|level| level.frame_workers > 0)
        .peekable();
    if carrying.peek().is_some() {
        return carrying.filter_map(cache).min();
    }
    levels
        .iter()
        .find(|level| level.units_in_use() > 0)
        .and_then(cache)
}

/// `ecs.chunk.target_bytes`: the rule of §3.5 on the facts and the two settings it reads.
fn chunk_target_bytes_setting_rule(view: &FactView<'_>) -> SettingValue {
    let fraction = view
        .setting_float(EcsChunkSettings::L1_FRACTION_NAME)
        .unwrap_or(EcsChunkSettings::L1_FRACTION_DEFAULT);
    let unread = view.setting_u32_or(
        EcsChunkSettings::UNREAD_L1D_BYTES_NAME,
        EcsChunkSettings::UNREAD_L1D_BYTES_DEFAULT,
    );
    // A page the system does not say: the smallest page of the systems aimed at, the lower
    // bound of the setting.
    let page = view
        .unsigned(MEMORY_PAGE_BYTES)
        .and_then(|bytes| u32::try_from(bytes).ok())
        .unwrap_or(*EcsChunkSettings::TARGET_BYTES_RANGE.start());
    SettingValue::Unsigned(u64::from(chunk_target_bytes_rule(
        fraction,
        frame_level_l1d(view),
        unread,
        page,
    )))
}

/// `ecs.log.max_bytes`: a share of the memory allowed to the process, between a floor and a
/// cap, each a setting.
fn log_max_bytes_setting_rule(view: &FactView<'_>) -> SettingValue {
    let fraction = view
        .setting_float(EcsLogSettings::MEMORY_FRACTION_NAME)
        .unwrap_or(EcsLogSettings::MEMORY_FRACTION_DEFAULT);
    SettingValue::Unsigned(log_max_bytes_rule(
        view.unsigned(MEMORY_ALLOWED_BYTES).unwrap_or(0),
        fraction,
        view.setting_unsigned(EcsLogSettings::DERIVED_FLOOR_BYTES_NAME)
            .unwrap_or(EcsLogSettings::DERIVED_FLOOR_BYTES_DEFAULT),
        view.setting_unsigned(EcsLogSettings::DERIVED_CAP_BYTES_NAME)
            .unwrap_or(EcsLogSettings::DERIVED_CAP_BYTES_DEFAULT),
    ))
}

// ----- the bounds of the log ------------------------------------------------------------------

/// Setting bound (ecs.log.max_bytes): the least bytes the structure log keeps; the floor and
/// the cap of its rule (`ecs.log.derived_floor_bytes`, `ecs.log.derived_cap_bytes`) take the
/// same bounds, so that the rule never leaves those of what it rules.
pub const LOG_BYTES_LEAST: u64 = 1_048_576;

/// Setting bound (ecs.log.max_bytes): the most bytes the structure log keeps; the bound of
/// the floor and of the cap of its rule too.
pub const LOG_BYTES_MOST: u64 = 4_294_967_296;

// ----- the sets ----------------------------------------------------------------------------

/// The settings of the domain `ecs.chunk`: the chunks of the columns of the archetypes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.chunk_settings", version = 1, default)]
#[settings(domain = "ecs.chunk", group = none, check = chunk_settings_valid)]
pub struct EcsChunkSettings {
    /// The target size of a chunk: the greatest power of two at or below `l1_fraction` times
    /// the first-level data cache of the level of the frame workers, between one page and
    /// the upper bound of the setting, and never under the start of its range. 64 KiB on a
    /// cache of 128 KiB, 16 KiB on one of 32 or 48 KiB. Taken by the archetypes created after
    /// it changes; the others keep their chunks.
    #[reflect(range(t3dd_alloc::FALLBACK_PAGE_BYTES..=1_048_576), unit = "bytes")]
    #[setting(default = derived(chunk_target_bytes_setting_rule,
                                reads = [CPU_LEVELS, MEMORY_PAGE_BYTES, EcsChunkSettings::L1_FRACTION_NAME, EcsChunkSettings::UNREAD_L1D_BYTES_NAME]),
              origin = "fact: cpu.levels, memory.page_bytes",
              sources = "project, platform", writer = author)]
    pub target_bytes: u32,

    /// The share of the first-level data cache a chunk aims at: a share of the cache, not a
    /// size, which leaves room in that cache for the other columns and the stack of the system.
    /// Taken by the archetypes created after it changes.
    #[reflect(range(0.125..=4.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "to_measure: second round of the preparatory bench of the world (no gap out of the noise between 1/8 and 2 in the first round, results not published)",
              sources = "project", writer = author)]
    pub l1_fraction: f64,

    /// The fewest rows of a chunk: at least one whole 64-bit word of switch bits, which the
    /// walk of the enabled runs reads at once; its header then weighs about 2 % of a chunk of
    /// 32-byte rows. Taken by the archetypes created after it changes.
    #[reflect(range(1..=65_536), unit = "count(rows)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a ratio of sizes of a format, one word of switch bits per chunk",
              sources = "project", writer = author)]
    pub min_rows: u32,

    /// The most rows of a chunk: past it, a chunk of an archetype of tiny components becomes a
    /// unit of work too big to share. Taken by the archetypes created after it changes.
    #[reflect(range(64..=1_048_576), unit = "count(rows)")]
    #[setting(default = 16_384, machine = none,
              origin = "reasoning: a bound in rows, which the rule in bytes rarely reaches",
              sources = "project", writer = author)]
    pub max_rows: u32,

    /// The emptied chunks each column keeps in reserve: a population that oscillates around
    /// the edge of a chunk allocates nothing; the chunks emptied past it go back at the step
    /// `trim` only.
    #[reflect(range(0..=64), unit = "count(chunks)")]
    #[setting(default = 1, machine = none,
              origin = "measure: preparatory bench of the world, results not published: the witness that gave every emptied chunk back at once allocated at every pass",
              sources = "project", writer = author)]
    pub spare_per_column: u32,

    /// The first-level data cache the rule of the target size takes when the system does not
    /// say it: the most common size on x86-64 and Arm cores, and no more than half that of
    /// Apple chips. A wrong guess costs speed only, never a result. Taken by the archetypes
    /// created after it changes.
    #[reflect(range(4_096..=1_048_576), unit = "bytes")]
    #[setting(default = 32_768, machine = none,
              origin = "reasoning: the most common first-level data cache of the cores aimed at, the former fallback of the rule (§9)",
              sources = "project, platform", writer = author)]
    pub unread_l1d_bytes: u32,
}

/// The fewest rows of a chunk stay at or under the most (REG-6): the rule of the rows would
/// otherwise keep the fewest without a word.
fn chunk_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            EcsChunkSettings::MIN_ROWS.field,
            EcsChunkSettings::MAX_ROWS.field,
        ),
        CombinationError {
            settings: &[
                EcsChunkSettings::MAX_ROWS_NAME,
                EcsChunkSettings::MIN_ROWS_NAME,
            ],
            reason: "the fewest rows of a chunk stay at or under the most",
        },
    )
}

/// The settings of the domain `ecs.entity`: the table of the entities.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.entity_settings", version = 1, default)]
#[settings(domain = "ecs.entity", group = none)]
pub struct EcsEntitySettings {
    /// The most entities the table of the world holds: it reserves the table of the blocks of
    /// entities, eight bytes per block, not the entities. The upper bound leaves free the
    /// indexes the table never hands out.
    #[reflect(range(1_024..=ENTITY_MAX_MAX), unit = "count(entities)")]
    #[setting(default = 16_777_216, machine = none,
              origin = "reasoning: a choice of the project, 2^24 entities for a table of blocks of 8 KiB",
              sources = "project", writer = author,
              takes_effect = reload(resource("world"), reason = "the table of the entities is reserved when the world is made"))]
    pub max: u32,

    /// The entries of a block of the table of the entities, 12 bytes each: 192 KiB per block,
    /// small beside the components of the entities it serves.
    #[reflect(range(1_024..=1_048_576), unit = "count(entries)")]
    #[setting(default = 16_384, machine = none,
              origin = "reasoning: a grain of allocation, without a link to a cache",
              sources = "project", writer = author,
              takes_effect = reload(resource("world"), reason = "the blocks of the table of the entities are sized when the world is made"))]
    pub block_entries: u32,
}

/// The settings of the domain `ecs.apply`: the application of the creation batches.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.apply_settings", version = 1, default)]
#[settings(domain = "ecs.apply", group = none)]
pub struct EcsApplySettings {
    /// The share of the nominal step a creation batch of origin `Service` may take at one
    /// boundary: about 1 ms at 120 steps per second.
    #[reflect(range(0.01..=1.0), unit = "ratio")]
    #[setting(default = 0.125, machine = none,
              origin = "to_measure: with docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md, a share of the step",
              scope = track, sources = "project, scene", writer = author)]
    pub batch_budget_fraction: f64,

    /// The most rows a batch of the game moves at one boundary, with its neighbour in bytes
    /// (the smaller applies), so that a batch is cut at the same steps on every machine.
    #[reflect(range(1..=1_048_576), unit = "count(rows)")]
    #[setting(default = 16_384, machine = none,
              origin = "to_measure: bench/ecs-structure; a property of the game, never of the machine",
              scope = track, simulation, sources = "project, scene", writer = author)]
    pub world_batch_rows_per_step: u32,

    /// The most bytes a batch of the game copies at one boundary: the count of rows does not
    /// bound a step when the rows are heavy.
    #[reflect(range(4_096..=1_073_741_824), unit = "bytes")]
    #[setting(default = 2_097_152, machine = none,
              origin = "to_measure: bench/ecs-structure; a property of the game, never of the machine",
              scope = track, simulation, sources = "project, scene", writer = author)]
    pub world_batch_bytes_per_step: u64,
}

/// The settings of the domain `ecs.log`: the structure log.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.log_settings", version = 1, default)]
#[settings(domain = "ecs.log", group = none, check = log_settings_valid)]
pub struct EcsLogSettings {
    /// The most bytes the structure log keeps: a share of the memory allowed to the process,
    /// between a floor and a cap (16 MiB for 16 GiB allowed); the step under way is never cut.
    #[reflect(range(LOG_BYTES_LEAST..=LOG_BYTES_MOST), unit = "bytes")]
    #[setting(default = derived(log_max_bytes_setting_rule,
                                reads = [MEMORY_ALLOWED_BYTES, EcsLogSettings::MEMORY_FRACTION_NAME, EcsLogSettings::DERIVED_FLOOR_BYTES_NAME, EcsLogSettings::DERIVED_CAP_BYTES_NAME]),
              origin = "fact: memory.allowed_bytes",
              sources = "project, platform", writer = author)]
    pub max_bytes: u64,

    /// The steps the structure log keeps; empty, the rule `auto`, which the world applies on
    /// the backlog of its track: `ecs.log.retained_backlog_factor` times
    /// `frame.sim.max_backlog_ticks`, so that a reader out of the step that passes once per
    /// batch never misses a step, even one batch late. Bounded by `ecs.log.max_bytes`.
    #[reflect(range(2..=65_536), unit = "count(steps)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: a count of steps drawn from the backlog of the track, not from the machine",
              sources = "project", writer = author)]
    pub retained_ticks: Option<u32>,

    /// The share of the memory allowed to the process the rule of `ecs.log.max_bytes` gives
    /// the log: what a history may take without weighing on the game.
    #[reflect(range(0.0000152587890625..=0.0625), unit = "ratio")]
    #[setting(default = 0.0009765625, machine = none,
              origin = "reasoning: 1/1 024, enough to keep five steps of bench/ecs-structure on a machine of 16 GiB",
              sources = "project", writer = author)]
    pub memory_fraction: f64,

    /// The least bound the rule of `ecs.log.max_bytes` gives.
    #[reflect(range(LOG_BYTES_LEAST..=LOG_BYTES_MOST), unit = "bytes")]
    #[setting(default = LOG_BYTES_LEAST, machine = none,
              origin = "reasoning: a small machine still keeps a few steps of changes",
              sources = "project", writer = author)]
    pub derived_floor_bytes: u64,

    /// The greatest bound the rule of `ecs.log.max_bytes` gives; refused under the floor.
    #[reflect(range(LOG_BYTES_LEAST..=LOG_BYTES_MOST), unit = "bytes")]
    #[setting(default = 268_435_456, machine = none,
              origin = "reasoning: a large machine does not give the history more than a quarter of a GiB",
              sources = "project", writer = author)]
    pub derived_cap_bytes: u64,

    /// The factor of the rule `auto` of `ecs.log.retained_ticks`, in times
    /// `frame.sim.max_backlog_ticks`: twice covers a batch one batch late.
    #[reflect(range(1..=16), unit = "ratio")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: a reader out of the step passes once per batch, and the margin of two covers a late batch",
              sources = "project", writer = author)]
    pub retained_backlog_factor: u32,
}

/// The cap of the rule of the bound of the log stays at or above its floor (REG-6).
fn log_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            EcsLogSettings::DERIVED_FLOOR_BYTES.field,
            EcsLogSettings::DERIVED_CAP_BYTES.field,
        ),
        CombinationError {
            settings: &[
                EcsLogSettings::DERIVED_CAP_BYTES_NAME,
                EcsLogSettings::DERIVED_FLOOR_BYTES_NAME,
            ],
            reason: "the cap of the rule of the bound of the log stays at or above its floor",
        },
    )
}

/// The settings of the domain `ecs.archetype`: the archetypes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.archetype_settings", version = 1, default)]
#[settings(domain = "ecs.archetype", group = none)]
pub struct EcsArchetypeSettings {
    /// The threshold of the fragmentation of the archetypes: the share of the bytes of the
    /// chunks that hold rows that the rows left empty in their last chunks may take. Past it,
    /// and with at least `ecs.archetype.warn_tail_min_bytes` left empty, at the close of a step,
    /// the journal says it once per crossing upward (`ecs.archetype_tail_fragmented`), in one
    /// line: the fragmentation then costs as much as that share of memory more to walk.
    #[reflect(range(0.05..=1.0), unit = "ratio")]
    #[setting(default = 0.25, machine = none,
              origin = "reasoning: a ratio of memories, a quarter more to walk",
              sources = "project", writer = author)]
    pub warn_tail_fraction: f64,

    /// The fewest bytes left empty in the last chunks of the archetypes for the fragmentation
    /// to be said: under it, the world holds in the caches of one core of the machines aimed
    /// at, and its fragmentation costs neither memory that counts nor misses of the cache. 0:
    /// the share alone judges.
    #[reflect(range(0..=1_073_741_824), unit = "bytes")]
    #[setting(default = 1_048_576, machine = none,
              origin = "reasoning: under a mebibyte of empty rows the world holds in the caches of one core of the machines aimed at, and the share alone would warn any world of a few entities",
              sources = "project", writer = author)]
    pub warn_tail_min_bytes: u64,
}

/// The settings of the domain `ecs.events`: the queues of the events.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.events_settings", version = 1, default)]
#[settings(domain = "ecs.events", group = none)]
pub struct EcsEventsSettings {
    /// The steps an event is kept: the step of its emission and the next one.
    #[reflect(range(1..=16), unit = "count(steps)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: a reader of the next step still reads it (Q-7)",
              sources = "project", writer = author,
              takes_effect = reload(resource("world"), reason = "the rings of the queues of events are made when the world is made"))]
    pub retention_steps: u32,
}

/// The settings of the domain `ecs.authority`: the authority of a world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.authority_settings", version = 1, default)]
#[settings(domain = "ecs.authority", group = none)]
pub struct EcsAuthoritySettings {
    /// The mode of authority a world is made in: `off` for a world that is the authority,
    /// `remote` for a world whose authority is on another machine, which refuses the changes
    /// of the entities of the other machines.
    #[setting(default = AuthorityCheck::Off, machine = none,
              origin = "reasoning: a world that is the authority has nothing to refuse",
              scope = track, sources = "session", writer = author,
              takes_effect = reload(resource("step_graph"), reason = "the systems of the authority leave or enter the graph"))]
    pub check: AuthorityCheck,
}

/// The marks of a type that does not say its own, in this build: the build setting
/// `ecs.change.default_tracking`, a choice of the build (the option `row-tracking-default` of
/// the crate gives `Rows`; without it, the default its declaration writes, `Chunks`). Every
/// declaration starts from it (`ComponentDecl::of`), so that `#[derive(Component)]` takes it
/// too; the role of a type or a built option still sets `Rows` where it imposes it.
pub const DEFAULT_TRACKING: Tracking = if cfg!(feature = "row-tracking-default") {
    Tracking::Rows
} else {
    EcsChangeSettings::DEFAULT_TRACKING_DEFAULT
};

/// The settings of the domain `ecs.change`: the detection of the changes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.change_settings", version = 1, default)]
#[settings(domain = "ecs.change", group = none)]
pub struct EcsChangeSettings {
    /// The marks of a type of component that does not say its own: per chunk (`chunks`), or
    /// per row too (`rows`). Without effect on a type `replicated` or `authored`, nor on the
    /// spatial types, marked row by row whatever it says. A choice of the build: the option
    /// `row-tracking-default` of `t3dd_ecs` gives `rows`; the declaration of a type reads it
    /// (`DEFAULT_TRACKING`).
    #[setting(default = Tracking::Chunks, machine = none,
              origin = "measure: preparatory bench of the world, results not published (Q-ECS3, part 2: writing row by row costs 3.11 times writing without marks at 10 % of rows changed)",
              writer = author,
              takes_effect = build(value = DEFAULT_TRACKING,
                                   reason = "the declaration of a type reads the marks compiled in"))]
    pub default_tracking: Tracking,
}

/// The settings of the domain `ecs.deferred`: the deferred changes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.deferred_settings", version = 1, default)]
#[settings(domain = "ecs.deferred", group = none)]
pub struct EcsDeferredSettings {
    /// The bound of the walks of the references to entities: in a walk out of a step (a
    /// document, a composition), the most composites a judgment enters and the longest chain
    /// of containers it follows, past which a part is said to hold one and is walked (never a
    /// wrong answer, only a walk more); in every walk, the values entered one inside the other,
    /// at most the bytes a path holds × (1 + this depth), past which the value is refused. The
    /// table of a freeze, which the plan, a creation batch and an extraction read, is exact
    /// whatever the depth.
    #[reflect(range(REFERENCE_DEPTH_LEAST..=REFERENCE_DEPTH_MOST), unit = "count(levels)")]
    #[setting(default = REFERENCE_DEPTH_DEFAULT, machine = none,
              origin = "reasoning: the descriptions of the components nest a few levels; past 16, the cost is one walk of the values more; a walk of the references refuses a value past 31 × (1 + this depth) values nested, 527 at 16",
              writer = author,
              takes_effect = build(value = REFERENCE_DEPTH_SETTING.value(),
                                   reason = "the walks of the references read the depth compiled in, never a setting of a world"))]
    pub reference_depth: u64,
    /// How many verdicts a judgment of a value keeps, in a walk of the references out of a
    /// step, for the descriptions it already judged: too small, a judgment more, never a wrong
    /// answer.
    #[reflect(range(JUDGED_ROOM_LEAST..=JUDGED_ROOM_MOST), unit = "count(verdicts)")]
    #[setting(default = JUDGED_ROOM_DEFAULT, machine = none,
              origin = "to_measure: bench/ecs-structure (the case of wide fields, on the walks out of a step: the references of 10^5 values of a type of 10, 20 and 40 fields of which one handle, read by each_entity_reference, a room of 4, 16 and 64, in ns per value); the room of today at the default of ecs.deferred.reference_depth, so nothing changes at the default; it holds the tests of 10 and 11 fields; the judgment left the step for the table of the freeze and stays for the walks out of a step",
              writer = author,
              takes_effect = build(value = JUDGED_ROOM_SETTING.value(),
                                   reason = "the room is an array of a fixed size on the stack of the replacement; a size read at run time would put it on the heap or at the most bound, a cost at each value"))]
    pub judged_room: u64,
    /// How many types of value a deferred writer keeps at hand, their keys for the task and
    /// their queues for the block: past them, a type is searched again, never a wrong answer,
    /// only a search more.
    #[reflect(range(CACHED_TYPES_LEAST..=CACHED_TYPES_MOST), unit = "count(types)")]
    #[setting(default = CACHED_TYPES_DEFAULT, machine = none,
              origin = "to_measure: bench/ecs-structure (the case of a mixed bundle: bundles of 3, 8, 9 and 17 types made again and again, caches of 4, 8 and 16 entries against the hashed search alone); eight types hold a usual bundle of creation (a placement, a shape, a few values of its own); past them, a record compares more type identities than a hashed search costs",
              writer = author,
              takes_effect = build(value = CACHED_TYPES_SETTING.value(),
                                   reason = "the entries are two arrays of a fixed size on the stack of the task; a size read at run time would put them on the heap or at the most bound, a cost at each record"))]
    pub cached_types: u64,
}

// ----- the whole -------------------------------------------------------------------------

/// The settings of the world: one set per domain. A world is made of them as the registry
/// resolved them (`EcsRules::from_settings`); a world without a registry is made by
/// `EcsRules::with_rules`, which runs the rules of the machine on its facts.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EcsSettings {
    /// `ecs.chunk.*`.
    pub chunk: EcsChunkSettings,
    /// `ecs.entity.*`.
    pub entity: EcsEntitySettings,
    /// `ecs.apply.*`.
    pub apply: EcsApplySettings,
    /// `ecs.log.*`.
    pub log: EcsLogSettings,
    /// `ecs.archetype.*`.
    pub archetype: EcsArchetypeSettings,
    /// `ecs.events.*`.
    pub events: EcsEventsSettings,
    /// `ecs.authority.*`.
    pub authority: EcsAuthoritySettings,
    /// `ecs.deferred.*`.
    pub deferred: EcsDeferredSettings,
    /// `ecs.change.*`.
    pub change: EcsChangeSettings,
}

impl EcsSettings {
    /// The settings `rules` were made of, as far as they say them: what a world reads for a set
    /// whose copy it does not hold (`World::apply_delta`). The factors of the rules of the
    /// registry, which the world never reads, take their defaults.
    pub(crate) fn of_rules(rules: &EcsRules) -> Self {
        let defaults = Self::default();
        Self {
            chunk: EcsChunkSettings {
                target_bytes: rules.chunk_target(),
                l1_fraction: rules.chunk_l1_fraction,
                min_rows: rules.chunk_min_rows,
                max_rows: rules.chunk_max_rows,
                spare_per_column: rules.chunk_spare_per_column,
                unread_l1d_bytes: rules.chunk_unread_l1d_bytes,
            },
            entity: EcsEntitySettings {
                max: rules.entity_max,
                block_entries: rules.entity_block_entries,
            },
            apply: EcsApplySettings {
                batch_budget_fraction: rules.apply_batch_budget_fraction,
                world_batch_rows_per_step: rules.world_batch_rows_per_step,
                world_batch_bytes_per_step: rules.world_batch_bytes_per_step,
            },
            log: EcsLogSettings {
                max_bytes: rules.log_max_bytes,
                retained_ticks: rules.log_retained_ticks,
                retained_backlog_factor: rules.log_retained_backlog_factor,
                ..defaults.log
            },
            archetype: EcsArchetypeSettings {
                warn_tail_fraction: rules.archetype_warn_tail_fraction,
                warn_tail_min_bytes: rules.archetype_warn_tail_min_bytes,
            },
            events: EcsEventsSettings {
                retention_steps: rules.events_retention_steps,
            },
            authority: EcsAuthoritySettings {
                check: rules.authority_check,
            },
            deferred: defaults.deferred,
            change: defaults.change,
        }
    }

    /// The set of the world `decl` declares, to write; `None` for a set of another domain.
    fn set_mut(&mut self, decl: &'static SettingSetDecl) -> Option<&mut dyn SettingSetValue> {
        let is = |own: &'static SettingSetDecl| core::ptr::eq(decl, own);
        if is(EcsChunkSettings::DECL) {
            Some(&mut self.chunk)
        } else if is(EcsEntitySettings::DECL) {
            Some(&mut self.entity)
        } else if is(EcsApplySettings::DECL) {
            Some(&mut self.apply)
        } else if is(EcsLogSettings::DECL) {
            Some(&mut self.log)
        } else if is(EcsArchetypeSettings::DECL) {
            Some(&mut self.archetype)
        } else if is(EcsEventsSettings::DECL) {
            Some(&mut self.events)
        } else if is(EcsAuthoritySettings::DECL) {
            Some(&mut self.authority)
        } else if is(EcsDeferredSettings::DECL) {
            Some(&mut self.deferred)
        } else if is(EcsChangeSettings::DECL) {
            Some(&mut self.change)
        } else {
            None
        }
    }

    /// Writes the published copy `copy` of a set into its own set here, field by field,
    /// without allocating: `false` for the copy of a set of another domain. A field past the
    /// indices of a set is `ecs.reflect_no_such_field`, a value of another kind
    /// `ecs.reflect_type_mismatch`: neither comes from a copy of the same declaration.
    pub(crate) fn take_copy(&mut self, copy: &dyn SettingSetValue) -> Result<bool, EcsError> {
        let decl = copy.decl();
        let Some(own) = self.set_mut(decl) else {
            return Ok(false);
        };
        for at in 0..decl.settings.len() {
            let field = FieldIndex(
                u16::try_from(at).map_err(|_| EcsError::Reflect(ReflectError::NoSuchField))?,
            );
            own.write(field, &copy.read(field))
                .map_err(|KindMismatch| EcsError::Reflect(ReflectError::TypeMismatch))?;
        }
        Ok(true)
    }

    /// The rules of the world drawn from the published copies `copies` of its sets, each with
    /// its fields given by the rule of their setting (`PublishedCopies::sets_with_origin`), over the
    /// rules `given` for a set it holds no copy of, on its `facts` (`World::apply_settings_delta`).
    /// The size of a chunk comes from the rule when its copy says so, never because the rule
    /// gives the same: a size written that equals it is given (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 25
    /// point 34 (d)). Nothing allocated.
    pub(crate) fn rules_of_copies<'c>(
        given: &EcsRules,
        facts: EcsFacts,
        copies: impl Iterator<Item = (&'c dyn SettingSetValue, &'c FieldBits)>,
    ) -> Result<EcsRules, EcsError> {
        let mut values = Self::of_rules(given);
        let mut chunk_by_rule = None;
        for (copy, by_rule) in copies {
            let own = values.take_copy(copy)?;
            if own && core::ptr::eq(copy.decl(), EcsChunkSettings::DECL) {
                chunk_by_rule = Some(by_rule.contains(EcsChunkSettings::TARGET_BYTES.field));
            }
        }
        let rules = EcsRules::from_settings(&values, facts);
        Ok(match chunk_by_rule {
            Some(true) => rules.chunk_size_by_rule(),
            Some(false) => rules,
            None => EcsRules {
                chunk_target_bytes: given.chunk_target_bytes,
                chunk_ruled_bytes: given.chunk_ruled_bytes,
                ..rules
            },
        })
    }

    /// The declarations of the sets, in the order of the fields.
    pub const SETS: &'static [&'static SettingSetDecl] = &[
        EcsChunkSettings::DECL,
        EcsEntitySettings::DECL,
        EcsApplySettings::DECL,
        EcsLogSettings::DECL,
        EcsArchetypeSettings::DECL,
        EcsEventsSettings::DECL,
        EcsAuthoritySettings::DECL,
        EcsDeferredSettings::DECL,
        EcsChangeSettings::DECL,
    ];
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;
    use t3dd_alloc::{TrimReport, TrimScope};
    use t3dd_base::{GIB, HostKind, KIB, MIB, NameKey, TrackId};
    use t3dd_collections::ContentHash;
    use t3dd_settings::test_support::{
        common_value as value, file_origin, file_with_values, registry_of_sets,
    };
    use t3dd_settings::{
        CpuLevel, DefaultRule, FactSet, FactValue, FileLayer, FileOrigin, PROJECT_FILE,
        PublishTarget, SettingRef, SettingsBatch, SettingsEntry, SettingsError, SettingsPublisher,
        SettingsRegistry, SourceSnapshot, TrackDelta, VersionOut, prepare_source,
    };

    use t3dd_base::NanoDuration;
    use t3dd_tasks::NodeRank;

    use super::*;
    use crate::change::VersionRange;
    use crate::change::step::next_test_time;
    use crate::deferred::SystemId;
    use crate::entity::EntityHandle;
    use crate::entity::world::StorageBinding;
    use crate::registry::error::BorrowNow;
    use crate::registry::rules::{RuleField, RulesApplied, rows_per_chunk_rule, test_facts};
    use crate::storage::Tail;
    use crate::{
        Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, GroupKey,
        ReflectedValues, World,
    };

    use t3dd_base::test_support::Outcome;

    /// The unit of the foundation in the width of the sizes of a chunk.
    use t3dd_base::KIB_U32 as KIB_32;

    /// A spark: one float, a row of four bytes.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "glow.spark")]
    struct Spark {
        heat: f32,
    }

    impl Component for Spark {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Spark>();
    }

    static GLOW_TYPES: ComponentSet = ComponentSet {
        module: "glow",
        components: &[Spark::DECL],
    };

    /// A registry of the sets of the world, on the facts `facts`.
    fn registry(facts: FactSet) -> Result<SettingsRegistry, SettingsError> {
        registry_with(facts, &[])
    }

    /// A registry of the sets of the world, on the facts `facts`, the project file giving
    /// `values`.
    fn registry_with(
        facts: FactSet,
        values: &[(&str, SettingValue)],
    ) -> Result<SettingsRegistry, SettingsError> {
        let sets: Vec<_> = EcsSettings::SETS
            .iter()
            .map(|set| (crate::MODULE_NAME.0, *set))
            .collect();
        registry_of_sets(HostKind::Tool, &sets, facts, Some(values))
    }

    /// A level of cores of `available` units and a first-level cache of `l1d_bytes`.
    fn level(name: &str, available: u32, l1d_bytes: u64) -> Outcome<CpuLevel> {
        Ok(CpuLevel {
            name: NameKey::new(name)?,
            available,
            max: 8,
            l1d_bytes,
            l2_bytes: 16 * MIB,
            cores_per_l2: 4,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        })
    }

    #[test]
    fn every_set_freezes_and_resolves_to_its_defaults() -> Outcome {
        let registry = registry(FactSet::new())?;
        let defaults = EcsSettings::default();
        let unsigned = [
            (
                EcsChunkSettings::TARGET_BYTES_NAME,
                u64::from(defaults.chunk.target_bytes),
            ),
            (
                EcsChunkSettings::MIN_ROWS_NAME,
                u64::from(defaults.chunk.min_rows),
            ),
            (
                EcsChunkSettings::MAX_ROWS_NAME,
                u64::from(defaults.chunk.max_rows),
            ),
            (
                EcsChunkSettings::SPARE_PER_COLUMN_NAME,
                u64::from(defaults.chunk.spare_per_column),
            ),
            (
                EcsChunkSettings::UNREAD_L1D_BYTES_NAME,
                u64::from(defaults.chunk.unread_l1d_bytes),
            ),
            (EcsEntitySettings::MAX_NAME, u64::from(defaults.entity.max)),
            (
                EcsEntitySettings::BLOCK_ENTRIES_NAME,
                u64::from(defaults.entity.block_entries),
            ),
            (
                EcsApplySettings::WORLD_BATCH_ROWS_PER_STEP_NAME,
                u64::from(defaults.apply.world_batch_rows_per_step),
            ),
            (
                EcsApplySettings::WORLD_BATCH_BYTES_PER_STEP_NAME,
                defaults.apply.world_batch_bytes_per_step,
            ),
            (EcsLogSettings::MAX_BYTES_NAME, defaults.log.max_bytes),
            (
                EcsLogSettings::DERIVED_FLOOR_BYTES_NAME,
                defaults.log.derived_floor_bytes,
            ),
            (
                EcsLogSettings::DERIVED_CAP_BYTES_NAME,
                defaults.log.derived_cap_bytes,
            ),
            (
                EcsLogSettings::RETAINED_BACKLOG_FACTOR_NAME,
                u64::from(defaults.log.retained_backlog_factor),
            ),
            (
                EcsEventsSettings::RETENTION_STEPS_NAME,
                u64::from(defaults.events.retention_steps),
            ),
            (
                EcsDeferredSettings::REFERENCE_DEPTH_NAME,
                u64::from(REFERENCE_DEPTH),
            ),
            // Fixed by the build: the registry says the values compiled, whatever the defaults.
            // Fault seen failing: it said the defaults of another build.
            (
                EcsDeferredSettings::JUDGED_ROOM_NAME,
                JUDGED_ROOM_SETTING.value(),
            ),
            (
                EcsDeferredSettings::CACHED_TYPES_NAME,
                CACHED_TYPES_SETTING.value(),
            ),
        ];
        // The defaults the build had when it chose nothing.
        assert_eq!(
            [
                REFERENCE_DEPTH_DEFAULT,
                JUDGED_ROOM_DEFAULT,
                CACHED_TYPES_DEFAULT,
            ],
            [16, 16, 8]
        );
        for (name, default) in unsigned {
            assert_eq!(
                value(&registry, name),
                Some(SettingValue::Unsigned(default)),
                "{name}"
            );
        }
        let reals = [
            (
                EcsChunkSettings::L1_FRACTION_NAME,
                defaults.chunk.l1_fraction,
            ),
            (
                EcsApplySettings::BATCH_BUDGET_FRACTION_NAME,
                defaults.apply.batch_budget_fraction,
            ),
            (
                EcsLogSettings::MEMORY_FRACTION_NAME,
                defaults.log.memory_fraction,
            ),
            (
                EcsArchetypeSettings::WARN_TAIL_FRACTION_NAME,
                defaults.archetype.warn_tail_fraction,
            ),
        ];
        for (name, default) in reals {
            assert_eq!(
                value(&registry, name).and_then(|value| value.as_float()),
                Some(default),
                "{name}"
            );
        }
        assert!(value(&registry, EcsAuthoritySettings::CHECK_NAME).is_some());
        assert!(matches!(
            value(&registry, EcsLogSettings::RETAINED_TICKS_NAME),
            Some(SettingValue::Empty)
        ));
        // On a machine that tells nothing: the least page, the cache unread, the floor of the
        // log, the fewest steps kept.
        assert_eq!(defaults.chunk.target_bytes, 16 * KIB_32);
        assert_eq!(defaults.log.max_bytes, MIB);
        assert_eq!(defaults.log.retained_ticks, None);
        assert_eq!(defaults.authority.check, AuthorityCheck::Off);
        assert_eq!(defaults.change.default_tracking, DEFAULT_TRACKING);
        assert!(value(&registry, EcsChangeSettings::DEFAULT_TRACKING_NAME).is_some());
        // The key the build names in its refusal is the name the derivation gives.
        assert_eq!(
            EcsDeferredSettings::REFERENCE_DEPTH
                .decl()
                .map(|setting| setting.name),
            Some(REFERENCE_DEPTH_SETTING.key())
        );
        assert_eq!(
            EcsDeferredSettings::JUDGED_ROOM
                .decl()
                .map(|setting| setting.name),
            Some(JUDGED_ROOM_SETTING.key())
        );
        assert_eq!(
            EcsDeferredSettings::CACHED_TYPES
                .decl()
                .map(|setting| setting.name),
            Some(CACHED_TYPES_SETTING.key())
        );
        Ok(())
    }

    #[test]
    fn the_rules_of_the_machine_follow_the_facts() -> Outcome {
        let facts = FactSet::new()
            .with(
                CPU_LEVELS,
                FactValue::Levels(Box::new([
                    level("performance", 8, 128 * KIB)?,
                    level("efficiency", 4, 64 * KIB)?,
                ])),
            )
            .with(MEMORY_PAGE_BYTES, FactValue::Unsigned(16 * KIB))
            .with(MEMORY_ALLOWED_BYTES, FactValue::Unsigned(16 * GIB));
        let machine = registry(facts)?;
        // One half of the cache of the fastest level; 1/1 024 of 16 GiB.
        assert_eq!(
            value(&machine, EcsChunkSettings::TARGET_BYTES_NAME),
            Some(SettingValue::Unsigned(64 * KIB))
        );
        assert_eq!(
            value(&machine, EcsLogSettings::MAX_BYTES_NAME),
            Some(SettingValue::Unsigned(16 * MIB))
        );
        // The fastest level has no unit in use: the frame workers are on the next one.
        let facts = FactSet::new().with(
            CPU_LEVELS,
            FactValue::Levels(Box::new([
                level("performance", 0, 128 * KIB)?,
                level("efficiency", 4, 64 * KIB)?,
            ])),
        );
        assert_eq!(
            value(&registry(facts)?, EcsChunkSettings::TARGET_BYTES_NAME),
            Some(SettingValue::Unsigned(32 * KIB))
        );
        Ok(())
    }

    /// The chunk rule takes the smallest first-level cache of the levels that carry frame
    /// workers; with none said, the fastest level in use (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52
    /// point 8).
    #[test]
    fn chunk_rule_takes_the_smallest_cache_of_the_frame_levels() -> Outcome {
        let target = |fast: u32, slow: u32| -> Outcome<Option<SettingValue>> {
            let mut performance = level("performance", 8, 128 * KIB)?;
            performance.frame_workers = fast;
            let mut efficiency = level("efficiency", 4, 64 * KIB)?;
            efficiency.frame_workers = slow;
            let facts = FactSet::new().with(
                CPU_LEVELS,
                FactValue::Levels(Box::new([performance, efficiency])),
            );
            Ok(value(
                &registry(facts)?,
                EcsChunkSettings::TARGET_BYTES_NAME,
            ))
        };
        // Workers on both levels: half of the smaller cache.
        assert_eq!(target(6, 2)?, Some(SettingValue::Unsigned(32 * KIB)));
        // On the fast level alone: half of its cache.
        assert_eq!(target(6, 0)?, Some(SettingValue::Unsigned(64 * KIB)));
        // On the slow level alone: half of its cache, though the fast one is in use.
        assert_eq!(target(0, 2)?, Some(SettingValue::Unsigned(32 * KIB)));
        // On none: the rule of before, the fastest level in use.
        assert_eq!(target(0, 0)?, Some(SettingValue::Unsigned(64 * KIB)));
        Ok(())
    }

    /// The machine of `the_rules_of_the_machine_follow_the_facts`, of a cache of 128 KiB.
    fn machine_facts() -> Outcome<FactSet> {
        Ok(FactSet::new()
            .with(
                CPU_LEVELS,
                FactValue::Levels(Box::new([level("performance", 8, 128 * KIB)?])),
            )
            .with(MEMORY_PAGE_BYTES, FactValue::Unsigned(16 * KIB)))
    }

    /// The rules of a world made with the target size of a chunk `registry` resolved.
    fn resolved(registry: &SettingsRegistry) -> Outcome<EcsRules> {
        let mut settings = EcsSettings::default();
        let target =
            value(registry, EcsChunkSettings::TARGET_BYTES_NAME).ok_or("the target size")?;
        settings
            .chunk
            .write(EcsChunkSettings::TARGET_BYTES.field, &target)?;
        Ok(EcsRules::from_settings(&settings, test_facts()))
    }

    /// A set resolved where an author wrote `ecs.chunk.target_bytes` gives that value to the
    /// world, as it gives the rule's otherwise: `from_settings` takes what the registry
    /// resolved (`013-surface-de-commande.md` precision 25 point 20).
    #[test]
    fn a_target_size_an_author_wrote_reaches_the_world() -> Outcome {
        let by_rule = resolved(&registry(machine_facts()?)?)?;
        assert_eq!(by_rule.chunk_target(), 64 * KIB_32);
        let written = registry_with(
            machine_facts()?,
            &[(
                EcsChunkSettings::TARGET_BYTES_NAME,
                SettingValue::Unsigned(8 * KIB),
            )],
        )?;
        assert_eq!(resolved(&written)?.chunk_target(), 8 * KIB_32);
        Ok(())
    }

    /// Each setting that only a rule of the machine reads, set in a source, moves what the
    /// registry derives (`013-surface-de-commande.md` precision 25 point 25).
    #[test]
    fn the_settings_the_rules_read_move_what_the_registry_derives() -> Outcome {
        let derived = |facts: FactSet, line: (&str, SettingValue), name: &str| {
            registry_with(facts, &[line]).map(|registry| value(&registry, name))
        };
        let target = EcsChunkSettings::TARGET_BYTES_NAME;
        // A quarter of the cache of 128 KiB, instead of one half.
        assert_eq!(
            derived(
                machine_facts()?,
                (
                    EcsChunkSettings::L1_FRACTION_NAME,
                    SettingValue::Float(0.25)
                ),
                target
            )?,
            Some(SettingValue::Unsigned(32 * KIB))
        );
        // The cache unread taken at 128 KiB, instead of 32 KiB.
        assert_eq!(
            derived(
                FactSet::new(),
                (
                    EcsChunkSettings::UNREAD_L1D_BYTES_NAME,
                    SettingValue::Unsigned(128 * KIB)
                ),
                target
            )?,
            Some(SettingValue::Unsigned(64 * KIB))
        );
        // 16 GiB allowed: 16 MiB at the defaults; each factor set moves it.
        let allowed = || FactSet::new().with(MEMORY_ALLOWED_BYTES, FactValue::Unsigned(16 * GIB));
        let log = EcsLogSettings::MAX_BYTES_NAME;
        assert_eq!(
            value(&registry(allowed())?, log),
            Some(SettingValue::Unsigned(16 * MIB))
        );
        for (line, bytes) in [
            (
                (
                    EcsLogSettings::MEMORY_FRACTION_NAME,
                    SettingValue::Float(0.001953125),
                ),
                32 * MIB,
            ),
            (
                (
                    EcsLogSettings::DERIVED_FLOOR_BYTES_NAME,
                    SettingValue::Unsigned(64 * MIB),
                ),
                64 * MIB,
            ),
            (
                (
                    EcsLogSettings::DERIVED_CAP_BYTES_NAME,
                    SettingValue::Unsigned(8 * MIB),
                ),
                8 * MIB,
            ),
        ] {
            let set = line.0;
            assert_eq!(
                derived(allowed(), line, log)?,
                Some(SettingValue::Unsigned(bytes)),
                "{set}"
            );
        }
        Ok(())
    }

    /// Each name the two rules read is in the list the derived setting says it reads: a name
    /// left out of the list would bring the rule back to its default without a sound.
    #[test]
    fn the_rules_read_what_their_declarations_list() {
        let reads = |setting: SettingRef| match setting.decl().map(|decl| &decl.default) {
            Some(DefaultRule::Derived { reads, .. }) => *reads,
            _ => &[],
        };
        let target = reads(EcsChunkSettings::TARGET_BYTES);
        let log = reads(EcsLogSettings::MAX_BYTES);
        for (read, list) in [
            (EcsChunkSettings::L1_FRACTION_NAME, target),
            (EcsChunkSettings::UNREAD_L1D_BYTES_NAME, target),
            (EcsLogSettings::MEMORY_FRACTION_NAME, log),
            (EcsLogSettings::DERIVED_FLOOR_BYTES_NAME, log),
            (EcsLogSettings::DERIVED_CAP_BYTES_NAME, log),
        ] {
            assert!(list.contains(&read), "{read}");
        }
        assert!(target.contains(&CPU_LEVELS) && target.contains(&MEMORY_PAGE_BYTES));
        assert!(log.contains(&MEMORY_ALLOWED_BYTES));
        // Nothing listed that the rules do not read.
        assert_eq!((target.len(), log.len()), (4, 4));
    }

    /// The fewest rows of a chunk above the most is refused, naming both keys; equal, admitted
    /// (`013-surface-de-commande.md` precision 25 point 29 (b)).
    #[test]
    fn the_fewest_rows_stay_at_or_under_the_most() -> Outcome {
        let mut chunk = EcsChunkSettings::default();
        assert!(chunk_settings_valid(&chunk).is_ok());
        chunk.min_rows = 1024;
        chunk.max_rows = 1024;
        assert!(chunk_settings_valid(&chunk).is_ok());
        chunk.min_rows = 4096;
        assert_eq!(
            chunk_settings_valid(&chunk).map_err(|error| error.settings),
            Err(&[
                EcsChunkSettings::MAX_ROWS_NAME,
                EcsChunkSettings::MIN_ROWS_NAME
            ][..])
        );
        // The rows the registry keeps when the two lines are written.
        let rows = |most: u64, fewest: u64| -> Result<(Option<u64>, Option<u64>), SettingsError> {
            let registry = registry_with(
                FactSet::new(),
                &[
                    (
                        EcsChunkSettings::MAX_ROWS_NAME,
                        SettingValue::Unsigned(most),
                    ),
                    (
                        EcsChunkSettings::MIN_ROWS_NAME,
                        SettingValue::Unsigned(fewest),
                    ),
                ],
            )?;
            let read = |name| value(&registry, name).and_then(|value| value.as_unsigned());
            Ok((
                read(EcsChunkSettings::MAX_ROWS_NAME),
                read(EcsChunkSettings::MIN_ROWS_NAME),
            ))
        };
        // The registry takes back a line that breaks it: the two values never hold together.
        let (most, fewest) = rows(1024, 4096)?;
        assert_ne!((most, fewest), (Some(1024), Some(4096)));
        assert!(
            fewest <= most,
            "{fewest:?} rows at the fewest, {most:?} at the most"
        );
        // Equal, both are kept.
        assert_eq!(rows(1024, 1024)?, (Some(1024), Some(1024)));
        Ok(())
    }

    #[test]
    fn the_cap_of_the_log_stays_above_its_floor() {
        let mut log = EcsLogSettings::default();
        assert!(log_settings_valid(&log).is_ok());
        log.derived_floor_bytes = 64 * MIB;
        log.derived_cap_bytes = 32 * MIB;
        assert_eq!(
            log_settings_valid(&log).map_err(|error| error.settings),
            Err(&[
                EcsLogSettings::DERIVED_CAP_BYTES_NAME,
                EcsLogSettings::DERIVED_FLOOR_BYTES_NAME
            ][..])
        );
    }

    /// The rule of `ecs.log.max_bytes` never leaves the bounds of what it rules, for any floor,
    /// cap and share the declarations admit that the check of the set lets through.
    #[test]
    fn the_rule_of_the_log_stays_within_the_bounds_of_the_log() {
        let bounds = EcsLogSettings::MAX_BYTES_RANGE;
        let ends = |range: &core::ops::RangeInclusive<u64>| [*range.start(), *range.end()];
        let fractions = EcsLogSettings::MEMORY_FRACTION_RANGE;
        for floor in ends(&EcsLogSettings::DERIVED_FLOOR_BYTES_RANGE) {
            for cap in ends(&EcsLogSettings::DERIVED_CAP_BYTES_RANGE) {
                if cap < floor {
                    continue;
                }
                for fraction in [*fractions.start(), *fractions.end()] {
                    for allowed in [0, MIB, 1 << 40, u64::MAX] {
                        let bytes = log_max_bytes_rule(allowed, fraction, floor, cap);
                        assert!(
                            bounds.contains(&bytes),
                            "{bytes} for {allowed} at {fraction}, between {floor} and {cap}"
                        );
                    }
                }
            }
        }
    }

    /// The value a build given `given` for the variable of `setting` must have, by the one
    /// reading of a build setting: worked out apart from what the setting resolved.
    #[track_caller]
    fn build_value(setting: &BuildSetting, given: Option<&str>) -> u64 {
        match BuildSetting::declare(
            setting.key(),
            setting.variable(),
            given,
            setting.default(),
            setting.bounds(),
        ) {
            Ok(declared) => declared.value(),
            Err(refusal) => panic!("{}", refusal.message().as_str()),
        }
    }

    /// The depth of the walk is the build setting `ecs.deferred.reference_depth`: the value a
    /// build given the variable must have is worked out apart from what the setting resolved,
    /// from the text the test reads itself, with the default and the bounds the crate
    /// declares (checked first), by the one reading of a build setting (the default when
    /// nothing is given, a bound for its word, else the number).
    #[test]
    fn the_depth_of_the_walk_is_the_build_setting() {
        let setting = REFERENCE_DEPTH_SETTING;
        assert_eq!(setting.key(), EcsDeferredSettings::REFERENCE_DEPTH_NAME);
        assert_eq!(setting.variable(), "T3DD_ECS_DEFERRED_REFERENCE_DEPTH");
        assert_eq!(setting.default(), REFERENCE_DEPTH_DEFAULT);
        assert_eq!(
            setting.bounds(),
            (REFERENCE_DEPTH_LEAST, REFERENCE_DEPTH_MOST)
        );
        let expected = build_value(&setting, option_env!("T3DD_ECS_DEFERRED_REFERENCE_DEPTH"));
        assert_eq!(u64::from(REFERENCE_DEPTH), expected);
    }

    /// The room of the verdicts of a judgment is the build setting `ecs.deferred.judged_room`,
    /// worked out as the depth of the walk is (above).
    #[test]
    fn the_judged_room_is_the_build_setting() {
        let setting = JUDGED_ROOM_SETTING;
        assert_eq!(setting.key(), EcsDeferredSettings::JUDGED_ROOM_NAME);
        assert_eq!(setting.variable(), "T3DD_ECS_DEFERRED_JUDGED_ROOM");
        assert_eq!(setting.default(), JUDGED_ROOM_DEFAULT);
        assert_eq!(setting.bounds(), (JUDGED_ROOM_LEAST, JUDGED_ROOM_MOST));
        let expected = build_value(&setting, option_env!("T3DD_ECS_DEFERRED_JUDGED_ROOM"));
        assert_eq!(
            u64::try_from(crate::deferred::values::JUDGED_ROOM).ok(),
            Some(expected)
        );
    }

    /// The size of the cache of the deferred writer is the build setting
    /// `ecs.deferred.cached_types`, worked out as the depth of the walk is (above).
    #[test]
    fn the_cache_size_is_the_build_setting() {
        let setting = CACHED_TYPES_SETTING;
        assert_eq!(setting.key(), EcsDeferredSettings::CACHED_TYPES_NAME);
        assert_eq!(setting.variable(), "T3DD_ECS_DEFERRED_CACHED_TYPES");
        assert_eq!(setting.default(), CACHED_TYPES_DEFAULT);
        assert_eq!(setting.bounds(), (CACHED_TYPES_LEAST, CACHED_TYPES_MOST));
        let expected = build_value(&setting, option_env!("T3DD_ECS_DEFERRED_CACHED_TYPES"));
        assert_eq!(
            u64::try_from(crate::deferred::CACHED_TYPES).ok(),
            Some(expected)
        );
    }

    /// A world of the module `glow`, made of `settings`.
    fn world_of(settings: &EcsSettings) -> Result<World, EcsError> {
        World::new(
            &crate::test_support::types_of(&[&GLOW_TYPES])?,
            &EcsRules::from_settings(settings, test_facts()),
        )
    }

    /// A world made of its settings follows them: the size of its chunks, the most entities
    /// it holds.
    #[test]
    fn a_world_follows_its_settings() -> Outcome {
        let mut settings = EcsSettings::default();
        settings.chunk.target_bytes = 32 * KIB_32;
        assert_eq!(
            world_of(&settings)?.status()?.chunk_target_bytes,
            32 * KIB_32
        );
        settings.chunk.target_bytes = 8 * KIB_32;
        assert_eq!(
            world_of(&settings)?.status()?.chunk_target_bytes,
            8 * KIB_32
        );
        settings.entity.max = *EcsEntitySettings::MAX_RANGE.start();
        let mut world = world_of(&settings)?;
        for _ in 0..settings.entity.max {
            world.create_now(&mut ReflectedValues(&[]))?;
        }
        assert_eq!(
            world.create_now(&mut ReflectedValues(&[])),
            Err(EcsError::Full)
        );
        Ok(())
    }

    /// `ecs.authority.check` makes a world in its mode (`013-surface-de-commande.md` precision 25 point 26 (c)): a world of
    /// the default is the authority, a world of `remote` refuses what aims at another machine.
    #[test]
    fn a_world_is_made_in_the_mode_of_its_settings() -> Outcome {
        let mut settings = EcsSettings::default();
        assert_eq!(world_of(&settings)?.authority_check(), AuthorityCheck::Off);
        settings.authority.check = AuthorityCheck::Remote;
        assert_eq!(
            world_of(&settings)?.authority_check(),
            AuthorityCheck::Remote
        );
        Ok(())
    }

    /// A target size an author wrote under the page the machine reads is taken as it is, never
    /// raised to the page (`013-surface-de-commande.md` precision 25 point 26 (d)): a chunk smaller than a page costs room
    /// only.
    #[test]
    fn a_target_under_the_page_is_taken_as_it_is() -> Outcome {
        let mut settings = EcsSettings::default();
        settings.chunk.target_bytes = *EcsChunkSettings::TARGET_BYTES_RANGE.start();
        let facts = EcsFacts {
            page_bytes: 16 * KIB_32,
            ..test_facts()
        };
        let world = World::new(
            &crate::test_support::types_of(&[&GLOW_TYPES])?,
            &EcsRules::from_settings(&settings, facts),
        )?;
        assert_eq!(
            world.status()?.chunk_target_bytes,
            settings.chunk.target_bytes
        );
        Ok(())
    }

    /// A ring: the key of the groups of the rows of the sparks that carry it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "glow.ring")]
    struct Ring {
        at: u32,
    }

    impl GroupKey for Ring {
        fn group_value(&self) -> u128 {
            u128::from(self.at)
        }
    }

    impl Component for Ring {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Ring>().with_group_key::<Ring>();
    }

    static RING_TYPES: ComponentSet = ComponentSet {
        module: "glow",
        components: &[Spark::DECL, Ring::DECL],
    };

    /// A world of the sparks and the rings, made of `settings`.
    fn ring_world(settings: &EcsSettings) -> Result<World, EcsError> {
        ring_world_of(&EcsRules::from_settings(settings, test_facts()))
    }

    /// A world of the sparks and the rings made with `rules`.
    fn ring_world_of(rules: &EcsRules) -> Result<World, EcsError> {
        World::new(&crate::test_support::types_of(&[&RING_TYPES])?, rules)
    }

    /// The rows per chunk of the archetype of a spark and a ring of `world`, made with one
    /// entity, which stays.
    fn ringed_rows(world: &mut World) -> Result<u32, EcsError> {
        let ringed = world.create_now(&mut ReflectedValues(&[
            (Spark::DECL, &Spark { heat: 1.0 }),
            (Ring::DECL, &Ring { at: 1 }),
        ]))?;
        let archetype = world.place(ringed)?.archetype;
        Ok(world.cells.archetypes()?.get(archetype)?.rows_per_chunk())
    }

    /// Closes a step of `world`: where the rows left empty are compared.
    fn close_a_step(world: &mut World) -> Result<(), EcsError> {
        open_a_step(world)?;
        world.abandon_step();
        Ok(())
    }

    /// The sums the world keeps are those a count made again, archetype by archetype, gives;
    /// returns them.
    fn kept_tails(world: &World) -> Result<Tail, EcsError> {
        let mut counted = Tail::default();
        for (id, _) in world.cells.archetypes()?.iter() {
            let own = world.cells.stores.tail_of(id)?;
            counted.used += own.used;
            counted.live += own.live;
        }
        let status = world.status()?;
        assert_eq!(
            (status.chunk_used_bytes, status.tail_empty_bytes),
            (counted.used, counted.empty())
        );
        assert_eq!(world.cells.stores.tail_bytes(), counted);
        Ok(counted)
    }

    /// The rows of a chunk of an archetype of rows of `row_bytes` bytes, at `settings`.
    fn rows_of(settings: &EcsSettings, row_bytes: usize) -> u32 {
        rows_per_chunk_rule(
            settings.chunk.target_bytes,
            row_bytes,
            settings.chunk.min_rows,
            settings.chunk.max_rows,
        )
    }

    /// The warnings of a world of sparks, at the close of steps: one spark, three steps more,
    /// its chunk filled, then a second chunk of one row; at the share `fraction` and the floor
    /// `least`.
    fn warnings_of(fraction: f64, least: u64) -> Outcome<Vec<u64>> {
        let mut settings = EcsSettings::default();
        settings.archetype.warn_tail_fraction = fraction;
        settings.archetype.warn_tail_min_bytes = least;
        let mut world = ring_world(&settings)?;
        let spark = Spark { heat: 1.0 };
        let rows = rows_of(&settings, size_of::<Spark>());
        let mut said = Vec::new();
        // One spark: its chunk nearly empty.
        world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
        close_a_step(&mut world)?;
        said.push(world.status()?.tail_fragmented_warnings);
        // Still past it, step after step: said once.
        for _ in 0..3 {
            close_a_step(&mut world)?;
        }
        said.push(world.status()?.tail_fragmented_warnings);
        // The chunk filled: no row left empty.
        for _ in 1..rows {
            world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
        }
        assert_eq!(kept_tails(&world)?.empty(), 0);
        close_a_step(&mut world)?;
        said.push(world.status()?.tail_fragmented_warnings);
        // One more: a second chunk, all its rows but one empty, nearly half the bytes.
        world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
        let tail = kept_tails(&world)?;
        let bytes = u64::try_from(size_of::<Spark>())?;
        assert_eq!(tail.used, 2 * u64::from(rows) * bytes);
        assert_eq!(tail.empty(), (u64::from(rows) - 1) * bytes);
        close_a_step(&mut world)?;
        said.push(world.status()?.tail_fragmented_warnings);
        Ok(said)
    }

    /// `ecs.archetype.warn_tail_fraction` is read (`013-surface-de-commande.md` precision 25 point 3): past it, at the close
    /// of a step, the world says it once, and again only once it fell under it and passed it
    /// again; the setting alone moves where. At a floor of 0, the share alone judges.
    #[test]
    fn fragmented_world_warns_once() -> Outcome {
        let fraction = EcsArchetypeSettings::WARN_TAIL_FRACTION_DEFAULT;
        assert_eq!(warnings_of(fraction, 0)?, [1, 1, 1, 2]);
        // At one half, the second chunk does not pass it.
        assert_eq!(warnings_of(0.5, 0)?, [1, 1, 1, 1]);
        Ok(())
    }

    /// `ecs.archetype.warn_tail_min_bytes` is read (`013-surface-de-commande.md` precision 25 point 31 (g)): a world of a few
    /// entities, its chunks nearly empty but their empty rows under a mebibyte, says nothing.
    #[test]
    fn a_small_world_does_not_warn() -> Outcome {
        let fraction = EcsArchetypeSettings::WARN_TAIL_FRACTION_DEFAULT;
        let least = EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_DEFAULT;
        assert_eq!(warnings_of(fraction, least)?, [0, 0, 0, 0]);
        Ok(())
    }

    /// A world whose rows left empty pass the floor and the share, the warning said at the close
    /// of a step, without allocating: the thread that closes the steps has its ring of the
    /// journal, as a host gives its threads (`013-surface-de-commande.md` precision 25 point 31 (j)).
    #[test]
    fn a_crossing_allocates_nothing() -> Outcome {
        t3dd_journal::register_current_thread()?;
        let mut settings = EcsSettings::default();
        // Out of reach first, so that the steps that warm up say nothing.
        settings.archetype.warn_tail_min_bytes =
            *EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_RANGE.end();
        let mut world = ring_world(&settings)?;
        let spark = Spark { heat: 1.0 };
        let row = size_of::<Spark>() + size_of::<Ring>();
        let left = u64::from(rows_of(&settings, row) - 1) * u64::try_from(row)?;
        // One row in a chunk of its own per group: enough groups to pass the default floor.
        let groups = EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_DEFAULT / left + 1;
        for at in 0..groups {
            world.create_now(&mut ReflectedValues(&[
                (Spark::DECL, &spark),
                (
                    Ring::DECL,
                    &Ring {
                        at: u32::try_from(at)?,
                    },
                ),
            ]))?;
        }
        for _ in 0..3 {
            close_a_step(&mut world)?;
        }
        assert_eq!(world.status()?.tail_fragmented_warnings, 0);
        settings.archetype.warn_tail_min_bytes = EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_DEFAULT;
        world.apply_rules(&EcsRules::from_settings(&settings, test_facts()))?;
        assert!(kept_tails(&world)?.empty() >= settings.archetype.warn_tail_min_bytes);
        let mut closed = Ok(());
        let allocations =
            t3dd_base::test_support::allocations_of!(|| closed = close_a_step(&mut world));
        closed?;
        assert_eq!(world.status()?.tail_fragmented_warnings, 1);
        assert_eq!(allocations, 0);
        Ok(())
    }

    /// The rows left empty are those of the last chunk of each group, kept up to date by each
    /// change of structure, never counted again: what a count made again gives.
    #[test]
    fn the_rows_left_empty_follow_every_change() -> Outcome {
        let settings = EcsSettings::default();
        let mut world = ring_world(&settings)?;
        let spark = Spark { heat: 1.0 };
        // Three groups of one row each: three chunks, each with one row.
        let mut ringed = Vec::new();
        for at in 0..3 {
            ringed.push(world.create_now(&mut ReflectedValues(&[
                (Spark::DECL, &spark),
                (Ring::DECL, &Ring { at }),
            ]))?);
        }
        let row = size_of::<Spark>() + size_of::<Ring>();
        let rows = u64::from(rows_of(&settings, row));
        let bytes = u64::try_from(row)?;
        assert_eq!(
            kept_tails(&world)?,
            Tail {
                used: 3 * rows * bytes,
                live: 3 * bytes,
            }
        );
        // A row that moves from an archetype to another, then back.
        let plain = world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
        kept_tails(&world)?;
        world.insert_now(plain, Ring { at: 1 })?;
        kept_tails(&world)?;
        let ring = world.type_by_name("glow.ring")?;
        world.remove_now(plain, ring)?;
        kept_tails(&world)?;
        // The same changes deferred, applied by the node of plan.
        let writer = world.add_writer(SystemId(NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        let (first, second) = (ringed[0], ringed[1]);
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.create(&mut ReflectedValues(&[
                (Spark::DECL, &spark),
                (Ring::DECL, &Ring { at: 7 }),
            ]));
            deferred.insert(plain, Ring { at: 2 });
            deferred.remove(first, ring);
            deferred.destroy(second);
        })?;
        let applied = world.write_queued_now()?;
        assert_eq!((applied.created, applied.destroyed), (1, 1));
        kept_tails(&world)?;
        ringed.retain(|entity| *entity != second);
        // Everything destroyed but the spark the deferred changes made: one chunk, one row.
        for entity in ringed.into_iter().chain([plain]) {
            world.destroy_now(entity)?;
        }
        assert_eq!(
            kept_tails(&world)?,
            Tail {
                used: rows * bytes,
                live: bytes,
            }
        );
        Ok(())
    }

    /// The bytes a world of `settings` holds once one entity is made.
    fn bytes_with_one_entity(settings: &EcsSettings) -> Result<u64, EcsError> {
        let mut world = world_of(settings)?;
        world.create_now(&mut ReflectedValues(&[]))?;
        Ok(world.status()?.resident_bytes)
    }

    /// The bytes a world of `settings` still holds after a trim, its 1 024 sparks made, then
    /// destroyed.
    fn bytes_kept_by_trim(settings: &EcsSettings) -> Result<u64, EcsError> {
        let mut world = world_of(settings)?;
        let spark = Spark { heat: 1.0 };
        let mut made = Vec::new();
        for _ in 0..1024 {
            made.push(world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?);
        }
        for entity in made {
            world.destroy_now(entity)?;
        }
        world.trim(TrimScope::All, &mut TrimReport::new())?;
        Ok(world.status()?.resident_bytes)
    }

    /// The entries of a block of the table of the entities, and the chunks a column keeps
    /// past a trim, change what a world holds.
    #[test]
    fn the_memory_of_a_world_follows_its_settings() -> Outcome {
        let mut settings = EcsSettings::default();
        settings.entity.block_entries = *EcsEntitySettings::BLOCK_ENTRIES_RANGE.start();
        let small_blocks = bytes_with_one_entity(&settings)?;
        settings.entity.block_entries *= 4;
        let large_blocks = bytes_with_one_entity(&settings)?;
        // For as many entities at most, smaller blocks ask for a longer table of the blocks,
        // reserved whole, which weighs more here than the one block taken.
        assert!(
            small_blocks > large_blocks,
            "{small_blocks} > {large_blocks}"
        );
        let mut settings = EcsSettings::default();
        settings.chunk.target_bytes = 4 * KIB_32;
        settings.chunk.min_rows = 64;
        settings.chunk.spare_per_column = 0;
        let none_kept = bytes_kept_by_trim(&settings)?;
        settings.chunk.spare_per_column = 4;
        let four_kept = bytes_kept_by_trim(&settings)?;
        assert!(four_kept > none_kept, "{four_kept} > {none_kept}");
        Ok(())
    }

    /// The bytes a world made of `made` still holds after a trim, its 1 024 sparks made then
    /// destroyed, once `running` was applied to it while it ran.
    fn kept_once_applied(made: &EcsSettings, running: &EcsSettings) -> Result<u64, EcsError> {
        let mut world = world_of(made)?;
        world.apply_rules(&EcsRules::from_settings(running, test_facts()))?;
        let spark = Spark { heat: 1.0 };
        let mut sparks = Vec::new();
        for _ in 0..1024 {
            sparks.push(world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?);
        }
        for entity in sparks {
            world.destroy_now(entity)?;
        }
        world.trim(TrimScope::All, &mut TrimReport::new())?;
        Ok(world.status()?.resident_bytes)
    }

    /// The rows per chunk of the archetype of the sparks of `world`, made if it is not.
    fn spark_rows(world: &mut World) -> Result<u32, EcsError> {
        let made =
            world.create_now(&mut ReflectedValues(&[(Spark::DECL, &Spark { heat: 1.0 })]))?;
        let archetype = world.place(made)?.archetype;
        let rows = world.cells.archetypes()?.get(archetype)?.rows_per_chunk();
        world.destroy_now(made)?;
        Ok(rows)
    }

    /// A world that runs takes its rules when they change, each at the moment its declaration
    /// says (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 points 2 and 31): at once, at the next step, for
    /// the archetypes made from then on, or kept waiting for a new world or for its graph
    /// released; and a refusal leaves it whole.
    #[test]
    fn world_rules_change_while_running() -> Outcome {
        let made = EcsSettings::default();
        let mut world = ring_world(&made)?;
        let before = *world.rules();
        let rows_before = spark_rows(&mut world)?;
        // Every setting of the world, each to another value of its range.
        let mut running = made.clone();
        running.chunk.target_bytes *= 4;
        running.chunk.l1_fraction = 0.25;
        running.chunk.min_rows = 32;
        running.chunk.max_rows = 8_192;
        running.chunk.spare_per_column = 4;
        running.chunk.unread_l1d_bytes *= 2;
        running.apply.batch_budget_fraction = 0.5;
        running.apply.world_batch_rows_per_step = 64;
        running.apply.world_batch_bytes_per_step /= 2;
        running.log.max_bytes *= 2;
        running.log.retained_ticks = Some(100);
        running.log.retained_backlog_factor = 3;
        running.archetype.warn_tail_fraction = 0.5;
        running.archetype.warn_tail_min_bytes = 0;
        running.entity.max = *EcsEntitySettings::MAX_RANGE.start();
        running.entity.block_entries = *EcsEntitySettings::BLOCK_ENTRIES_RANGE.start();
        running.events.retention_steps = 4;
        running.authority.check = AuthorityCheck::Remote;
        let applied = world.apply_rules(&EcsRules::from_settings(&running, test_facts()))?;
        // At once: the reserve of the columns (read in parallel by the nodes of `trim`), the
        // budget of a batch of a service, the log and its window, the threshold, the mode (no
        // graph is bound).
        let rules = *world.rules();
        assert_eq!(world.cells.spare_per_column.load(Ordering::Relaxed), 4);
        assert_eq!(rules.apply_batch_budget_fraction, 0.5);
        assert_eq!(rules.log_max_bytes, running.log.max_bytes);
        assert_eq!(world.log_window, 100);
        assert_eq!(rules.archetype_warn_tail_fraction, 0.5);
        assert_eq!(rules.archetype_warn_tail_min_bytes, 0);
        assert_eq!(rules.log_retained_backlog_factor, 3);
        assert!(applied.now.contains(RuleField::LogRetainedBacklogFactor));
        assert_eq!(world.authority_check(), AuthorityCheck::Remote);
        assert!(applied.now.contains(RuleField::AuthorityCheck));
        assert!(applied.now.contains(RuleField::ChunkSparePerColumn));
        // At the next step: the bounds of the batches of the game.
        for field in [
            RuleField::WorldBatchRowsPerStep,
            RuleField::WorldBatchBytesPerStep,
        ] {
            assert!(applied.next_step.contains(field), "{field:?}");
        }
        assert_eq!(
            (
                rules.world_batch_rows_per_step,
                rules.world_batch_bytes_per_step
            ),
            (
                before.world_batch_rows_per_step,
                before.world_batch_bytes_per_step
            )
        );
        assert!(
            world
                .status()?
                .rules_waiting
                .contains(RuleField::WorldBatchRowsPerStep)
        );
        close_a_step(&mut world)?;
        assert_eq!(world.rules().world_batch_rows_per_step, 64);
        assert_eq!(
            world.rules().world_batch_bytes_per_step,
            running.apply.world_batch_bytes_per_step
        );
        // For the archetypes made from now on: the sparks keep their chunks; a new archetype
        // takes the new size, from the new target and the new bounds of its rows.
        for field in [
            RuleField::ChunkTargetBytes,
            RuleField::ChunkL1Fraction,
            RuleField::ChunkMinRows,
            RuleField::ChunkMaxRows,
            RuleField::ChunkUnreadL1dBytes,
        ] {
            assert!(applied.new_archetypes.contains(field), "{field:?}");
        }
        let rules = *world.rules();
        assert_eq!(
            (
                rules.chunk_l1_fraction,
                rules.chunk_min_rows,
                rules.chunk_max_rows,
                rules.chunk_unread_l1d_bytes
            ),
            (
                running.chunk.l1_fraction,
                running.chunk.min_rows,
                running.chunk.max_rows,
                running.chunk.unread_l1d_bytes
            )
        );
        assert_eq!(spark_rows(&mut world)?, rows_before);
        assert_eq!(
            world.status()?.chunk_target_bytes,
            running.chunk.target_bytes
        );
        let rows = ringed_rows(&mut world)?;
        let row = size_of::<Spark>() + size_of::<Ring>();
        assert_eq!(rows, rows_of(&running, row));
        assert_ne!(rows, rows_of(&made, row));
        // Kept waiting for a new world, said so.
        for field in [
            RuleField::EntityMax,
            RuleField::EntityBlockEntries,
            RuleField::EventsRetentionSteps,
        ] {
            assert!(applied.at_reload.contains(field), "{field:?}");
            assert!(world.status()?.rules_waiting.contains(field), "{field:?}");
        }
        assert_eq!(world.rules().entity_max, before.entity_max);
        assert_eq!(
            world.rules().entity_block_entries,
            before.entity_block_entries
        );
        assert_eq!(
            world.rules().events_retention_steps,
            before.events_retention_steps
        );
        // A refusal leaves the world whole.
        let mut wrong = EcsRules::from_settings(&running, test_facts());
        wrong.chunk_min_rows = 0;
        let whole = *world.rules();
        assert!(matches!(
            world.apply_rules(&wrong),
            Err(EcsError::RulesOutOfRange {
                setting: EcsChunkSettings::MIN_ROWS_NAME,
                ..
            })
        ));
        assert_eq!(*world.rules(), whole);
        // The reserve of the columns, taken while the world ran, moves what a trim keeps.
        let mut fewer = made.clone();
        fewer.chunk.target_bytes = 4 * KIB_32;
        fewer.chunk.spare_per_column = 0;
        let mut more = fewer.clone();
        more.chunk.spare_per_column = 4;
        assert!(kept_once_applied(&fewer, &more)? > kept_once_applied(&fewer, &fewer)?);
        Ok(())
    }

    /// A mode of authority given while a graph is bound waits, said so; the other rules are
    /// taken; the world takes the mode at the next call made when no graph is bound
    /// (`013-surface-de-commande.md` precision 25 point 31 (c)).
    #[test]
    fn a_mode_given_while_bound_waits() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        let mut running = made.clone();
        running.authority.check = AuthorityCheck::Remote;
        running.chunk.spare_per_column = 3;
        let rules = EcsRules::from_settings(&running, test_facts());
        let share = world.storage_binding()?.share();
        let applied = world.apply_rules(&rules)?;
        assert!(applied.at_graph_reload.contains(RuleField::AuthorityCheck));
        assert_eq!(world.authority_check(), AuthorityCheck::Off);
        assert!(
            world
                .status()?
                .rules_waiting
                .contains(RuleField::AuthorityCheck)
        );
        assert_eq!(world.rules().chunk_spare_per_column, 3);
        drop(share);
        let applied = world.apply_rules(&rules)?;
        assert!(applied.now.contains(RuleField::AuthorityCheck));
        assert_eq!(world.authority_check(), AuthorityCheck::Remote);
        assert!(world.status()?.rules_waiting.is_empty());
        Ok(())
    }

    /// The mode of authority set at once is refused while a graph is bound to the world, the
    /// world left in its mode; once the graph is let go, it is taken (`006-systemes-ressources-et-couts.md` precision 24 point 42 (c),
    /// `013-surface-de-commande.md` precision 25 point 32 (b)).
    #[test]
    fn the_mode_set_while_bound_is_refused() -> Outcome {
        let mut world = world_of(&EcsSettings::default())?;
        let share = world.storage_binding()?.share();
        assert_eq!(
            world.set_authority_check(AuthorityCheck::Remote),
            Err(EcsError::AuthorityWhileBound)
        );
        assert_eq!(world.authority_check(), AuthorityCheck::Off);
        drop(share);
        world.set_authority_check(AuthorityCheck::Remote)?;
        assert_eq!(world.authority_check(), AuthorityCheck::Remote);
        assert_eq!(world.rules().authority_check, AuthorityCheck::Remote);
        assert!(world.status()?.rules_waiting.is_empty());
        Ok(())
    }

    /// The rules of `made` with the authority checked remotely.
    fn remote_rules(made: &EcsSettings) -> EcsRules {
        let mut running = made.clone();
        running.authority.check = AuthorityCheck::Remote;
        EcsRules::from_settings(&running, test_facts())
    }

    /// A graph built for the mode that waits, bound before the world took it, is refused by the
    /// comparison of the binding, which says the two modes; once the graph bound before is let
    /// go and the rules applied again, it binds (`013-surface-de-commande.md` precision 25 point 32 (a)).
    #[test]
    fn a_graph_of_the_waiting_mode_is_refused_until_taken() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        let rules = remote_rules(&made);
        let bound = world.storage_binding()?.share();
        world.apply_rules(&rules)?;
        assert!(
            world
                .status()?
                .rules_waiting
                .contains(RuleField::AuthorityCheck)
        );
        let mut binding = world.storage_binding()?;
        let refused = StorageBinding::bind_exclusive(
            &mut binding,
            world.id(),
            AuthorityCheck::Remote,
            world.types().stamp(),
        )
        .err()
        .map(|error| error.code);
        assert_eq!(refused, Some(crate::codes::BIND_WRONG_VALUE));
        // The comparison says both modes.
        assert_eq!(
            binding.refuse_other(world.id(), AuthorityCheck::Remote, world.types().stamp()),
            Err(EcsError::AuthorityMismatch {
                graph: AuthorityCheck::Remote,
                world: AuthorityCheck::Off,
            })
        );
        drop((binding, bound));
        world.apply_rules(&rules)?;
        assert!(world.status()?.rules_waiting.is_empty());
        let mut binding = world.storage_binding()?;
        assert!(
            StorageBinding::bind_exclusive(
                &mut binding,
                world.id(),
                AuthorityCheck::Remote,
                world.types().stamp(),
            )
            .is_ok()
        );
        Ok(())
    }

    /// A size of a chunk left to the rule is resolved again when an input of the rule moves:
    /// `ecs.chunk.l1_fraction`, `ecs.chunk.unread_l1d_bytes` (the cache unknown), and the facts
    /// of the machine; a new archetype takes it (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (e)).
    #[test]
    fn a_chunk_size_left_to_the_rule_follows_the_inputs_of_the_rule() -> Outcome {
        let check = |world: &mut World, rules: &EcsRules| -> Outcome {
            let before = world.status()?.chunk_target_bytes;
            let applied = world.apply_rules(rules)?;
            assert!(!applied.is_empty());
            let target = rules.chunk_target();
            assert_ne!(target, before);
            assert_eq!(world.status()?.chunk_target_bytes, target);
            assert_eq!(
                ringed_rows(world)?,
                rows_per_chunk_rule(
                    target,
                    size_of::<Spark>() + size_of::<Ring>(),
                    rules.chunk_min_rows,
                    rules.chunk_max_rows
                )
            );
            Ok(())
        };
        // The cache read: the share of it a chunk aims at.
        let by_rule = crate::test_support::test_rules();
        let mut world = ring_world_of(&by_rule)?;
        let mut quarter = by_rule;
        quarter.chunk_l1_fraction /= 2.0;
        check(&mut world, &quarter)?;
        // The facts of the machine: another first-level cache.
        let mut world = ring_world_of(&by_rule)?;
        let mut smaller = by_rule;
        smaller.facts.l1d_bytes = by_rule.facts.l1d_bytes.map(|bytes| bytes / 4);
        check(&mut world, &smaller)?;
        // The cache unknown: the size that stands for it.
        let unknown = EcsRules::with_rules(EcsFacts {
            l1d_bytes: None,
            ..test_facts()
        });
        let mut world = ring_world_of(&unknown)?;
        let mut wider = unknown;
        wider.chunk_unread_l1d_bytes *= 2;
        check(&mut world, &wider)?;
        Ok(())
    }

    /// Opens a step of `world`.
    fn open_a_step(world: &mut World) -> Result<(), EcsError> {
        world.open_step(
            VersionRange::after(world.version(), 1),
            next_test_time(world),
        )
    }

    /// The mode that waits, read directly and read in the state of the world, says the same in
    /// each case: nothing waits, a mode waits, the mode taken, a mode replaced by a direct call
    /// (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (c)).
    #[test]
    fn the_waiting_mode_reads_the_same_directly_and_in_the_status() -> Outcome {
        let both = |world: &World, expected: Option<AuthorityCheck>| -> Outcome {
            assert_eq!(world.authority_check_waiting(), expected);
            assert_eq!(world.status()?.authority_check_waiting, expected);
            Ok(())
        };
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        both(&world, None)?;
        let rules = remote_rules(&made);
        // A mode received while a graph is bound waits.
        let bound = world.storage_binding()?.share();
        world.apply_rules(&rules)?;
        both(&world, Some(AuthorityCheck::Remote))?;
        // Taken at the next application made with no graph bound.
        drop(bound);
        world.apply_rules(&rules)?;
        both(&world, None)?;
        assert_eq!(world.authority_check(), AuthorityCheck::Remote);
        // Waiting again, then replaced by a direct call.
        let bound = world.storage_binding()?.share();
        world.apply_rules(&EcsRules::from_settings(&made, test_facts()))?;
        both(&world, Some(AuthorityCheck::Off))?;
        drop(bound);
        world.set_authority_check(AuthorityCheck::Remote)?;
        both(&world, None)?;
        Ok(())
    }

    /// A reader asking a window of the log inside a step is refused, its window unchanged: a
    /// call of the boundary (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (a)).
    #[test]
    fn a_log_window_asked_inside_a_step_is_refused() -> Outcome {
        let mut world = world_of(&EcsSettings::default())?;
        let held = world.cells.log.shared()?.held();
        open_a_step(&mut world)?;
        let wide = world.log_window.saturating_mul(8);
        assert_eq!(
            world
                .require_log_window(crate::change::LogReaderId("test.inside"), wide)
                .err(),
            Some(EcsError::StepOpen)
        );
        world.abandon_step();
        assert_eq!(world.cells.log.shared()?.held(), held);
        Ok(())
    }

    /// Room for records of the log asked inside a step is refused, nothing reserved: a call of
    /// the boundary (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (a)).
    #[test]
    fn room_of_the_log_asked_inside_a_step_is_refused() -> Outcome {
        let mut world = world_of(&EcsSettings::default())?;
        let held = world.cells.log.shared()?.held();
        open_a_step(&mut world)?;
        let records = world.log_window.saturating_mul(8);
        assert_eq!(world.reserve_log(records).err(), Some(EcsError::StepOpen));
        world.abandon_step();
        assert_eq!(world.cells.log.shared()?.held(), held);
        Ok(())
    }

    /// Rules and facts given inside a step are refused, and change nothing: they are calls of
    /// the boundary, and the room of the log never grows in a step (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (a)).
    #[test]
    fn rules_given_inside_a_step_are_refused() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        let before = *world.rules();
        let window = world.log_window;
        let mut running = made.clone();
        running.log.retained_ticks = Some(window.saturating_mul(2));
        let rules = EcsRules::from_settings(&running, test_facts());
        open_a_step(&mut world)?;
        assert_eq!(world.apply_rules(&rules).err(), Some(EcsError::StepOpen));
        let backlog = before.facts.max_backlog_ticks.saturating_mul(2);
        let step = NanoDuration(before.facts.step_nanos);
        assert_eq!(
            world.apply_step_facts(step, backlog).err(),
            Some(EcsError::StepOpen)
        );
        world.abandon_step();
        assert_eq!(*world.rules(), before);
        assert_eq!(world.log_window, window);
        Ok(())
    }

    /// The last call wins: a mode set directly, with no graph bound, replaces the mode received
    /// through the rules that waited, and nothing waits any more; while it waits, the state of
    /// the world gives that mode (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (c)).
    #[test]
    fn a_mode_set_directly_replaces_the_one_that_waits() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        let bound = world.storage_binding()?.share();
        world.apply_rules(&remote_rules(&made))?;
        assert_eq!(
            world.status()?.authority_check_waiting,
            Some(AuthorityCheck::Remote)
        );
        drop(bound);
        world.set_authority_check(AuthorityCheck::Off)?;
        let status = world.status()?;
        assert_eq!(status.authority_check_waiting, None);
        assert!(status.rules_waiting.is_empty());
        assert_eq!(world.authority_check(), AuthorityCheck::Off);
        Ok(())
    }

    /// Rules refused because the graph of the archetypes is borrowed elsewhere leave the world
    /// whole, the room of its log included: the graph is borrowed before the room moves.
    #[test]
    fn a_refusal_leaves_the_room_of_the_log_as_it_was() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        let held = world.cells.log.shared()?.held();
        let before = *world.rules();
        let mut running = made.clone();
        running.chunk.target_bytes *= 2;
        running.log.retained_ticks = Some(world.log_window.saturating_mul(8));
        let rules = EcsRules::from_settings(&running, test_facts());
        let cells = world.cells.clone();
        let borrowed = cells.archetypes()?;
        assert_eq!(world.apply_rules(&rules).err(), Some(EcsError::Busy));
        drop(borrowed);
        assert_eq!(*world.rules(), before);
        assert_eq!(world.cells.log.shared()?.held(), held);
        Ok(())
    }

    /// `ecs.log.retained_backlog_factor` alone, while the world runs: the window `auto` of the
    /// log follows it at once (`013-surface-de-commande.md` precision 25 point 2).
    #[test]
    fn the_backlog_factor_alone_moves_the_window_while_running() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        assert_eq!(world.rules().log_retained_ticks, None);
        let before = world.log_window;
        let mut running = made.clone();
        running.log.retained_backlog_factor = made.log.retained_backlog_factor.saturating_add(1);
        let rules = EcsRules::from_settings(&running, test_facts());
        let applied = world.apply_rules(&rules)?;
        assert!(applied.now.contains(RuleField::LogRetainedBacklogFactor));
        let window = rules
            .facts
            .max_backlog_ticks
            .saturating_mul(running.log.retained_backlog_factor);
        assert_eq!(world.log_window, window);
        assert_ne!(world.log_window, before);
        Ok(())
    }

    /// The delta of a project file of `values` swapped into `registry`, for `track`; `held` the
    /// source the registry holds, the new one after.
    fn swapped_delta(
        registry: &mut SettingsRegistry,
        held: &mut SourceSnapshot,
        track: TrackId,
        values: &[(&str, SettingValue)],
    ) -> Outcome<TrackDelta> {
        let origin = FileOrigin {
            content: ContentHash::of(format!("{values:?}").as_bytes()),
            ..file_origin(FileLayer::Project, PROJECT_FILE)
        };
        let parsed = file_with_values(registry.decl_index(), origin, values);
        let prepared = prepare_source(held, parsed);
        *held = prepared.snapshot.clone();
        let mut batch = SettingsBatch::new();
        batch.push(1, SettingsEntry::SwapSource(Box::new(prepared)));
        let mut out = VersionOut::new();
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or_else(|| format!("no version: {:?}", out.replies))?;
        Ok(version
            .take_delta(PublishTarget::Track(track))
            .ok_or("no delta")?)
    }

    /// A change of the settings given while a task reads the copies is refused, `Busy`: nothing
    /// is taken, and the same delta is applied once the reader lets go.
    #[test]
    fn a_change_of_settings_met_by_a_reader_is_refused() -> Outcome {
        let mut registry = registry(FactSet::new())?;
        let track = TrackId::MAIN;
        let mut world = world_of(&EcsSettings::default())?;
        world.install_settings(
            registry.track_born(track, None, None),
            registry.decl_index(),
        )?;
        let mut held = SourceSnapshot::default();
        let spare = [(
            EcsChunkSettings::SPARE_PER_COLUMN_NAME,
            SettingValue::Unsigned(7),
        )];
        let mut delta = swapped_delta(&mut registry, &mut held, track, &spare)?;
        let cells = std::sync::Arc::clone(&world.cells);
        let reading = cells.settings.shared()?;
        let refused = world.apply_settings_delta(&mut delta).err();
        assert_eq!(refused, Some(crate::EcsError::Busy));
        assert_ne!(world.rules().chunk_spare_per_column, 7);
        drop(reading);
        world.apply_settings_delta(&mut delta)?;
        assert_eq!(world.rules().chunk_spare_per_column, 7);
        Ok(())
    }

    /// A change of a set `ecs.*` from the registry to the world, whole, through `apply_delta`:
    /// the copies written, the rules drawn from them and applied. A delta that does not grow
    /// the window of the log allocates nothing, the first as the others (`013-surface-de-commande.md` precision 25 points 2
    /// and 34).
    #[test]
    fn a_delta_of_the_settings_of_the_world_allocates_nothing() -> Outcome {
        let mut registry = registry(FactSet::new())?;
        let track = TrackId::MAIN;
        let mut world = world_of(&EcsSettings::default())?;
        world.install_settings(
            registry.track_born(track, None, None),
            registry.decl_index(),
        )?;
        let mut held = SourceSnapshot::default();
        let spare = |count: u32| {
            [(
                EcsChunkSettings::SPARE_PER_COLUMN_NAME,
                SettingValue::Unsigned(u64::from(count)),
            )]
        };
        let counts = [2_u32, 3, 2, 3, 2];
        let mut deltas = Vec::new();
        for count in counts {
            deltas.push((
                count,
                swapped_delta(&mut registry, &mut held, track, &spare(count))?,
            ));
        }
        let mut allocations = Vec::new();
        for (count, mut delta) in deltas {
            let counted =
                t3dd_base::test_support::allocations_of!(|| world.apply_delta(&mut delta));
            allocations.push(counted);
            // The delta reached the rules: nothing allocated is not nothing done.
            assert_eq!(world.rules().chunk_spare_per_column, count);
        }
        // Every delta, the first included: none grows the window of the log, the registry
        // giving the world the window it runs with.
        assert!(
            allocations.iter().all(|count| *count == 0),
            "{allocations:?}"
        );
        Ok(())
    }

    /// Applying rules to a world that runs allocates nothing, when the window of its log does
    /// not grow (`013-surface-de-commande.md` precision 25 points 2 and 33 (a)): here it narrows, by the rules then by the
    /// facts.
    #[test]
    fn rules_applied_allocate_nothing() -> Outcome {
        let made = EcsSettings::default();
        let mut world = world_of(&made)?;
        let mut running = made.clone();
        running.chunk.spare_per_column = 2;
        running.log.retained_ticks = Some(*EcsLogSettings::RETAINED_TICKS_RANGE.start());
        let rules = EcsRules::from_settings(&running, test_facts());
        assert!(rules.log_window() < world.log_window);
        let mut applied = Ok(RulesApplied::default());
        let allocations =
            t3dd_base::test_support::allocations_of!(|| applied = world.apply_rules(&rules));
        assert!(applied?.now.contains(RuleField::ChunkSparePerColumn));
        let mut auto = world_of(&made)?;
        let fewer = auto.rules().facts.max_backlog_ticks / 2;
        let mut stepped = Ok(RulesApplied::default());
        let steps = t3dd_base::test_support::allocations_of!(|| {
            stepped = auto.apply_step_facts(NanoDuration(1), fewer);
        });
        assert!(stepped?.now.contains(RuleField::Facts));
        assert_eq!((allocations, steps), (0, 0));
        Ok(())
    }

    /// The allocations of `steps` steps of `world`, measured: before each, a spark destroyed
    /// and another made at the boundary (a segment of the boundary, then that of the step, in
    /// the structure log); the records made room for first, as a loader does. Returns the spark
    /// left.
    fn allocations_of_steps(
        world: &mut World,
        mut spark: EntityHandle,
        steps: u32,
    ) -> Result<(u64, EntityHandle), EcsError> {
        let per_step = 2;
        world.reserve_log(steps.saturating_mul(per_step))?;
        let mut done = Ok(());
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..steps {
                if done.is_ok() {
                    done = world.destroy_now(spark).and_then(|()| {
                        spark = world.create_now(&mut ReflectedValues(&[(
                            Spark::DECL,
                            &Spark { heat: 1.0 },
                        )]))?;
                        close_a_step(world)
                    });
                }
            }
        });
        done.map(|()| (allocations, spark))
    }

    /// A window of the log grown while the world runs, by its rules then by the facts of the
    /// track, has its room made at the boundary where it is taken: two whole windows of steps
    /// open after it without one allocation (`013-surface-de-commande.md` precision 25 point 33 (a)).
    #[test]
    fn a_window_grown_while_running_opens_its_steps_without_allocating() -> Outcome {
        let made = EcsSettings::default();
        let spark = |world: &mut World| {
            world.create_now(&mut ReflectedValues(&[(Spark::DECL, &Spark { heat: 1.0 })]))
        };
        // By the rules: the window written, twice the one the world runs with.
        let mut world = world_of(&made)?;
        let first = world.log_window;
        let made_spark = spark(&mut world)?;
        let (_, kept) = allocations_of_steps(&mut world, made_spark, first.saturating_mul(2))?;
        let mut running = made.clone();
        running.log.retained_ticks = Some(first.saturating_mul(2));
        world.apply_rules(&EcsRules::from_settings(&running, test_facts()))?;
        let grown = world.log_window;
        assert_eq!(grown, first.saturating_mul(2));
        let (allocations, _) = allocations_of_steps(&mut world, kept, grown.saturating_mul(2))?;
        assert_eq!(allocations, 0);
        // By the facts: the window `auto`, on a backlog doubled.
        let mut auto = world_of(&made)?;
        let made_spark = spark(&mut auto)?;
        let (_, kept) = allocations_of_steps(&mut auto, made_spark, first.saturating_mul(2))?;
        let step = NanoDuration(auto.rules().facts.step_nanos);
        let backlog = auto.rules().facts.max_backlog_ticks.saturating_mul(2);
        auto.apply_step_facts(step, backlog)?;
        let grown = auto.log_window;
        assert_eq!(grown, first.saturating_mul(2));
        let (allocations, _) = allocations_of_steps(&mut auto, kept, grown.saturating_mul(2))?;
        assert_eq!(allocations, 0);
        Ok(())
    }

    /// The size of a chunk, resolved once when the world is made, is what the rule gave at
    /// each creation of an archetype before: a size given, a size by the rule on the cache
    /// read, a size by the rule on the cache unknown (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (e)).
    #[test]
    fn the_chunk_size_resolved_once_is_the_one_the_rule_gives() -> Outcome {
        let given = EcsRules::from_settings(&EcsSettings::default(), test_facts());
        let by_rule = crate::test_support::test_rules();
        let unknown = EcsRules::with_rules(EcsFacts {
            l1d_bytes: None,
            ..test_facts()
        });
        assert!(!unknown.chunk_rule_read_the_cache());
        for rules in [given, by_rule, unknown] {
            let mut world = ring_world_of(&rules)?;
            let target = rules.chunk_target();
            assert_eq!(world.status()?.chunk_target_bytes, target);
            let rows = ringed_rows(&mut world)?;
            let row = size_of::<Spark>() + size_of::<Ring>();
            assert_eq!(
                rows,
                rows_per_chunk_rule(target, row, rules.chunk_min_rows, rules.chunk_max_rows)
            );
        }
        Ok(())
    }

    /// A size of a chunk left to the rule stays so when another set of the world changes: the
    /// copy of the chunks says the rule gave it, the rules drawn keep it to the rule, and
    /// `RulesApplied` does not name it; a size written is given, though the rule gives the same
    /// (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (d)).
    #[test]
    fn a_chunk_size_left_to_the_rule_stays_so() -> Outcome {
        let by_rule = crate::test_support::test_rules();
        assert_eq!(by_rule.chunk_target_bytes, None);
        let mut world = ring_world_of(&by_rule)?;
        // The copies the registry publishes: the chunks as the rule resolves them, the events
        // changed.
        let chunk = EcsSettings::of_rules(&by_rule).chunk;
        let events = EcsEventsSettings { retention_steps: 4 };
        let none = FieldBits::for_fields(EcsChunkSettings::DECL.settings.len());
        let mut ruled = none.clone();
        ruled.mark(EcsChunkSettings::TARGET_BYTES.field);
        let copies: [(&dyn SettingSetValue, &FieldBits); 2] = [(&chunk, &ruled), (&events, &none)];
        let drawn = EcsSettings::rules_of_copies(&by_rule, test_facts(), copies.into_iter())?;
        assert_eq!(drawn.chunk_target_bytes, None);
        let applied = world.apply_rules(&drawn)?;
        assert!(!applied.fields().contains(RuleField::ChunkTargetBytes));
        assert!(applied.at_reload.contains(RuleField::EventsRetentionSteps));
        assert_eq!(world.rules().chunk_target_bytes, None);
        // The same size written: given, whatever the world ran with, and no field moves.
        let written: [(&dyn SettingSetValue, &FieldBits); 2] = [(&chunk, &none), (&events, &none)];
        let given = EcsSettings::rules_of_copies(&by_rule, test_facts(), written.into_iter())?;
        assert_eq!(given.chunk_target_bytes, Some(by_rule.chunk_target()));
        assert!(RulesApplied::between(&drawn, &given).fields().is_empty());
        // And back to the rule.
        let back = EcsSettings::rules_of_copies(&given, test_facts(), copies.into_iter())?;
        assert_eq!(back, drawn);
        // The rule of the registry gives another size: taken, still the rule's.
        let mut other = chunk.clone();
        other.target_bytes = by_rule.chunk_target().saturating_mul(2);
        let moved = EcsSettings::rules_of_copies(
            &by_rule,
            test_facts(),
            [(&other as &dyn SettingSetValue, &ruled)].into_iter(),
        )?;
        assert_eq!(moved.chunk_target_bytes, None);
        assert_eq!(moved.chunk_target(), other.target_bytes);
        assert!(
            RulesApplied::between(&drawn, &moved)
                .fields()
                .contains(RuleField::ChunkTargetBytes)
        );
        // A copy that gives another size gives it.
        let drawn = EcsSettings::rules_of_copies(
            &by_rule,
            test_facts(),
            [(&other as &dyn SettingSetValue, &none)].into_iter(),
        )?;
        assert_eq!(drawn.chunk_target_bytes, Some(other.target_bytes));
        Ok(())
    }

    /// A size of a chunk written to what the rule gives, then left to the rule again, through
    /// the registry: the world says it given, then the rule's, at the same size; no field, no
    /// version of the copies and no changed bit moves, and nothing is allocated. Then the rule
    /// gives another size: a value that moved, still the rule's.
    #[test]
    fn the_origin_of_a_chunk_size_reaches_the_world_without_a_change_of_value() -> Outcome {
        let mut registry = registry(machine_facts()?)?;
        let track = TrackId::MAIN;
        let copies = registry.track_born(track, None, None);
        let chunk_by_rule = |copies: &t3dd_settings::PublishedCopies| {
            copies
                .by_rule(EcsChunkSettings::DECL)
                .map(|bits| bits.contains(EcsChunkSettings::TARGET_BYTES.field))
        };
        assert_eq!(chunk_by_rule(&copies), Some(true));
        let made = resolved(&registry)?.chunk_size_by_rule();
        let size = made.chunk_target();
        let mut world = ring_world_of(&made)?;
        world.install_settings(copies, registry.decl_index())?;
        let version = world.settings_version(EcsChunkSettings::DECL)?;
        let mut held = SourceSnapshot::default();
        let written = [(
            EcsChunkSettings::TARGET_BYTES_NAME,
            SettingValue::Unsigned(u64::from(size)),
        )];
        for (values, given) in [
            (&written[..], Some(size)),
            (&[], None),
            (&written[..], Some(size)),
            (&[], None),
        ] {
            let mut delta = swapped_delta(&mut registry, &mut held, track, values)?;
            close_a_step(&mut world)?;
            let mut applied = Ok(None);
            let allocations = t3dd_base::test_support::allocations_of!(|| {
                applied = world.apply_settings_delta(&mut delta);
            });
            assert_eq!(allocations, 0);
            assert_eq!(applied?, Some(RulesApplied::default()));
            assert_eq!(world.rules().chunk_target_bytes, given);
            assert_eq!(world.rules().chunk_target(), size);
            assert_eq!(world.settings_version(EcsChunkSettings::DECL)?, version);
            let mut clear = None;
            world.with_settings(EcsChunkSettings::DECL, &mut |_, bits| {
                clear = Some(bits.is_clear())
            })?;
            assert_eq!(clear, Some(true));
        }
        let halved = [(
            EcsChunkSettings::L1_FRACTION_NAME,
            SettingValue::Float(0.25),
        )];
        let mut delta = swapped_delta(&mut registry, &mut held, track, &halved)?;
        let applied = world
            .apply_settings_delta(&mut delta)?
            .ok_or("rules applied")?;
        assert!(applied.new_archetypes.contains(RuleField::ChunkTargetBytes));
        assert_eq!(world.rules().chunk_target_bytes, None);
        assert_eq!(world.status()?.chunk_target_bytes, size / 2);
        Ok(())
    }

    /// The rules the world draws from the copies of its sets when a delta changed one of them
    /// (`World::apply_settings_delta`): a set read back from the rules then overwritten by its
    /// copy gives the rules of the copies, field by field (`013-surface-de-commande.md` precision 25 point 31 (b)).
    #[test]
    fn the_rules_drawn_from_the_copies_are_those_given() -> Outcome {
        let mut running = EcsSettings::default();
        running.chunk.target_bytes *= 2;
        running.chunk.spare_per_column = 3;
        running.entity.max = *EcsEntitySettings::MAX_RANGE.start();
        running.apply.world_batch_rows_per_step = 64;
        running.log.retained_ticks = Some(100);
        running.archetype.warn_tail_min_bytes = 0;
        running.events.retention_steps = 4;
        running.authority.check = AuthorityCheck::Remote;
        let rules = EcsRules::from_settings(&running, test_facts());
        // Read back from the rules alone: the same rules.
        let back = EcsSettings::of_rules(&rules);
        assert_eq!(EcsRules::from_settings(&back, test_facts()), rules);
        // A copy of a set written over them: its fields, and only them, move.
        let mut values = EcsSettings::of_rules(&rules);
        let mut chunk = running.chunk.clone();
        chunk.spare_per_column = 5;
        assert!(values.take_copy(&chunk)?);
        let drawn = EcsRules::from_settings(&values, test_facts());
        assert_eq!(drawn.chunk_spare_per_column, 5);
        assert_eq!(
            EcsRules {
                chunk_spare_per_column: 3,
                ..drawn
            },
            rules
        );
        Ok(())
    }

    /// A new rate of the track moves the step the budget of the batches of a service is drawn
    /// from (the budget itself is checked by `the_budget_of_a_batch_follows_the_step_taken`),
    /// and the window `auto` of the log (`013-surface-de-commande.md` precision 25 point 2,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A11.46).
    #[test]
    fn step_rate_change_moves_the_step_and_the_window() -> Outcome {
        let mut world = world_of(&EcsSettings::default())?;
        let before = *world.rules();
        assert_eq!(
            world.log_window,
            before.facts.max_backlog_ticks * before.log_retained_backlog_factor
        );
        let half = before.facts.step_nanos / 2;
        let backlog = before.facts.max_backlog_ticks * 2;
        let applied = world.apply_step_facts(NanoDuration(half), backlog)?;
        assert!(applied.now.contains(RuleField::Facts));
        assert_eq!(world.rules().facts.step_nanos, half);
        assert_eq!(
            world.log_window,
            backlog * before.log_retained_backlog_factor
        );
        assert_eq!(world.rules().facts.max_backlog_ticks, backlog);
        Ok(())
    }
}
