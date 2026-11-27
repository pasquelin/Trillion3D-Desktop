//! The settings of the world that the merged code reads (docs/design/ecs.md §9, amendment 25
//! points 1, 4, 5 and 7): the chunks, the table of the entities, the application of the
//! deferred changes, the structure log, the archetypes, the events, the authority and the
//! depth of the walk for references, a build setting. Each is declared once, here, its
//! default and its bounds in its attributes: `EcsRules` is made from these sets
//! (`EcsRules::from_settings`), never from a number of its own.
//!
//! A name of setting is the domain of its set followed by the name of its field: one set per
//! domain, gathered in `EcsSettings`.
//!
//! Three defaults are rules on the machine (DEC-105), written once in `registry::rules` and
//! run here on the facts and the settings they declare: the target size of a chunk, the bound
//! of the structure log and the steps it keeps.

use t3dd_base::{BuildSetting, build_setting};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, FactView, SettingSetDecl, SettingSetValue, SettingValue, Settings,
};

use crate::deferred::AuthorityCheck;
use crate::registry::rules::{
    ENTITY_MAX_MAX, chunk_target_bytes_rule, log_max_bytes_rule, log_retained_ticks_rule,
};

// ----- the build setting of the walk for references ----------------------------------------

/// Setting default (ecs.deferred.reference_depth): the deepest a description is walked for a
/// reference to an entity when the build says nothing.
pub const REFERENCE_DEPTH_DEFAULT: u64 = 16;

/// Setting bound (ecs.deferred.reference_depth): the shallowest walk, one level.
pub const REFERENCE_DEPTH_LEAST: u64 = 1;

/// Setting bound (ecs.deferred.reference_depth): the deepest walk.
pub const REFERENCE_DEPTH_MOST: u64 = 256;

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

// ----- the facts and the settings the rules read --------------------------------------------

/// The levels of cores, from the fastest.
const LEVELS: &str = "cpu.levels";
/// The memory page of the machine.
const PAGE: &str = "memory.page_bytes";
/// The memory allowed to the process.
const ALLOWED: &str = "memory.allowed_bytes";
/// The share of the first-level cache a chunk aims at.
const L1_FRACTION: &str = "ecs.chunk.l1_fraction";
/// The first-level cache taken when it is not read.
const UNREAD_L1D: &str = "ecs.chunk.unread_l1d_bytes";
/// The share of the memory allowed that the structure log may hold.
const MEMORY_FRACTION: &str = "ecs.log.memory_fraction";
/// The floor of the rule of the bound of the log.
const DERIVED_FLOOR: &str = "ecs.log.derived_floor_bytes";
/// The cap of the rule of the bound of the log.
const DERIVED_CAP: &str = "ecs.log.derived_cap_bytes";
/// The factor of the rule of the steps the log keeps.
const BACKLOG_FACTOR: &str = "ecs.log.retained_backlog_factor";
/// The backlog of a batch of steps.
const BACKLOG: &str = "frame.sim.max_backlog_ticks";

/// The value of the unsigned setting `name` the view reads, if it fits a `u32`.
fn setting_u32(view: &FactView<'_>, name: &str) -> Option<u32> {
    view.setting(name)
        .and_then(SettingValue::as_unsigned)
        .and_then(|value| u32::try_from(value).ok())
}

/// The first-level data cache of the level that carries the frame workers: the fastest level
/// in use (`cpu.levels` lists them from the fastest, and where only the names of the levels
/// are known the scheduler puts its frame workers on the fastest level in use alone,
/// docs/design/ordonnanceur.md §3.3); `None` when the system does not say it.
fn frame_level_l1d(view: &FactView<'_>) -> Option<u32> {
    view.levels(LEVELS)
        .iter()
        .find(|level| level.available.min(level.max) > 0)
        .and_then(|level| u32::try_from(level.l1d_bytes).ok())
        .filter(|bytes| *bytes > 0)
}

/// `ecs.chunk.target_bytes`: the rule of §3.5 on the facts and the two settings it reads.
fn chunk_target_bytes_setting_rule(view: &FactView<'_>) -> SettingValue {
    let fraction = view
        .setting(L1_FRACTION)
        .and_then(SettingValue::as_float)
        .unwrap_or(EcsChunkSettings::L1_FRACTION_DEFAULT);
    let unread =
        setting_u32(view, UNREAD_L1D).unwrap_or(EcsChunkSettings::UNREAD_L1D_BYTES_DEFAULT);
    // A page the system does not say: the smallest page of the systems aimed at, the lower
    // bound of the setting.
    let page = view
        .unsigned(PAGE)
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
    let unsigned = |name: &str, default: u64| {
        view.setting(name)
            .and_then(SettingValue::as_unsigned)
            .unwrap_or(default)
    };
    let fraction = view
        .setting(MEMORY_FRACTION)
        .and_then(SettingValue::as_float)
        .unwrap_or(EcsLogSettings::MEMORY_FRACTION_DEFAULT);
    SettingValue::Unsigned(log_max_bytes_rule(
        view.unsigned(ALLOWED).unwrap_or(0),
        fraction,
        unsigned(DERIVED_FLOOR, EcsLogSettings::DERIVED_FLOOR_BYTES_DEFAULT),
        unsigned(DERIVED_CAP, EcsLogSettings::DERIVED_CAP_BYTES_DEFAULT),
    ))
}

/// `ecs.log.retained_ticks` = `auto`: a factor times `frame.sim.max_backlog_ticks`.
fn log_retained_ticks_setting_rule(view: &FactView<'_>) -> SettingValue {
    let factor = setting_u32(view, BACKLOG_FACTOR)
        .unwrap_or(EcsLogSettings::RETAINED_BACKLOG_FACTOR_DEFAULT);
    SettingValue::Unsigned(u64::from(log_retained_ticks_rule(
        setting_u32(view, BACKLOG).unwrap_or(0),
        factor,
    )))
}

// ----- the sets ----------------------------------------------------------------------------

/// The settings of the domain `ecs.chunk`: the chunks of the columns of the archetypes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.chunk_settings", version = 1, default)]
#[settings(domain = "ecs.chunk", group = none)]
pub struct EcsChunkSettings {
    /// The target size of a chunk: the greatest power of two at or below `l1_fraction` times
    /// the first-level data cache of the level of the frame workers, between one page and
    /// 1 MiB. 64 KiB on a cache of 128 KiB, 16 KiB on one of 32 or 48 KiB.
    #[reflect(range(t3dd_alloc::FALLBACK_PAGE_BYTES..=1_048_576), unit = "bytes")]
    #[setting(default = derived(chunk_target_bytes_setting_rule,
                                reads = ["cpu.levels", "memory.page_bytes", "ecs.chunk.l1_fraction", "ecs.chunk.unread_l1d_bytes"]),
              origin = "fact: cpu.levels, memory.page_bytes",
              sources = "project, platform", writer = author)]
    pub target_bytes: u32,

    /// The share of the first-level data cache a chunk aims at: a share of the cache, not a
    /// size, which leaves room in that cache for the other columns and the stack of the system.
    #[reflect(range(0.125..=4.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "to_measure: second round of prep-ecs, B1 (no gap out of the noise between 1/8 and 2 in the first round, bench/resultats/P1/prep-ecs.json)",
              sources = "project", writer = author)]
    pub l1_fraction: f64,

    /// The fewest rows of a chunk: at least one whole 64-bit word of switch bits, which the
    /// walk of the enabled runs reads at once; its header then weighs about 2 % of a chunk of
    /// 32-byte rows.
    #[reflect(range(1..=65_536), unit = "count(rows)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a ratio of sizes of a format, one word of switch bits per chunk",
              sources = "project", writer = author)]
    pub min_rows: u32,

    /// The most rows of a chunk: past it, a chunk of an archetype of tiny components becomes a
    /// unit of work too big to share.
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
              origin = "measure: prep-ecs A4 and A5 (bench/resultats/P1/prep-ecs.json): the witness that gave every emptied chunk back at once allocated at every pass",
              sources = "project", writer = author)]
    pub spare_per_column: u32,

    /// The first-level data cache the rule of the target size takes when the system does not
    /// say it: the most common size on x86-64 and Arm cores, and no more than half that of
    /// Apple chips. A wrong guess costs speed only, never a result.
    #[reflect(range(4_096..=1_048_576), unit = "bytes")]
    #[setting(default = 32_768, machine = none,
              origin = "reasoning: the most common first-level data cache of the cores aimed at, the former fallback of the rule (§9)",
              sources = "project, platform", writer = author)]
    pub unread_l1d_bytes: u32,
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
              origin = "to_measure: with scene.md, a share of the step",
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
    #[reflect(range(1_048_576..=4_294_967_296), unit = "bytes")]
    #[setting(default = derived(log_max_bytes_setting_rule,
                                reads = ["memory.allowed_bytes", "ecs.log.memory_fraction", "ecs.log.derived_floor_bytes", "ecs.log.derived_cap_bytes"]),
              origin = "fact: memory.allowed_bytes",
              sources = "project", writer = author)]
    pub max_bytes: u64,

    /// The steps the structure log keeps: a factor times `frame.sim.max_backlog_ticks`, so
    /// that a reader out of the step that passes once per batch never misses a step, even
    /// one batch late. Bounded by `ecs.log.max_bytes`.
    #[reflect(range(2..=65_536), unit = "count(steps)")]
    #[setting(default = derived(log_retained_ticks_setting_rule,
                                reads = ["frame.sim.max_backlog_ticks", "ecs.log.retained_backlog_factor"]),
              machine = none,
              origin = "reasoning: a count of steps drawn from a setting of the frame, not from the machine",
              sources = "project", writer = author)]
    pub retained_ticks: u32,

    /// The share of the memory allowed to the process the rule of `ecs.log.max_bytes` gives
    /// the log: what a history may take without weighing on the game.
    #[reflect(range(0.0000152587890625..=0.0625), unit = "ratio")]
    #[setting(default = 0.0009765625, machine = none,
              origin = "reasoning: 1/1 024, enough to keep five steps of bench/ecs-structure on a machine of 16 GiB",
              sources = "project", writer = author)]
    pub memory_fraction: f64,

    /// The least bound the rule of `ecs.log.max_bytes` gives.
    #[reflect(range(65_536..=268_435_456), unit = "bytes")]
    #[setting(default = 1_048_576, machine = none,
              origin = "reasoning: a small machine still keeps a few steps of changes",
              sources = "project", writer = author)]
    pub derived_floor_bytes: u64,

    /// The greatest bound the rule of `ecs.log.max_bytes` gives; refused under the floor.
    #[reflect(range(1_048_576..=4_294_967_296), unit = "bytes")]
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
    let floor = set
        .read(EcsLogSettings::DERIVED_FLOOR_BYTES.field)
        .as_unsigned();
    let cap = set
        .read(EcsLogSettings::DERIVED_CAP_BYTES.field)
        .as_unsigned();
    match (floor, cap) {
        (Some(floor), Some(cap)) if cap < floor => Err(CombinationError {
            settings: &[DERIVED_CAP, DERIVED_FLOOR],
            reason: "the cap of the rule of the bound of the log stays at or above its floor",
        }),
        _ => Ok(()),
    }
}

/// The settings of the domain `ecs.archetype`: the archetypes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.archetype_settings", version = 1, default)]
#[settings(domain = "ecs.archetype", group = none)]
pub struct EcsArchetypeSettings {
    /// The share of the memory of the chunks past which the empty rows of the last chunks of
    /// the archetypes are said in the journal: the fragmentation then costs as much as that
    /// much more memory to walk.
    #[reflect(range(0.05..=1.0), unit = "ratio")]
    #[setting(default = 0.25, machine = none,
              origin = "reasoning: a ratio of memories, a quarter more to walk",
              sources = "project", writer = author)]
    pub warn_tail_fraction: f64,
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
    /// Whether the world refuses what aims at an entity whose authority is on another
    /// machine: off for a world that is the authority; the network sets it on a world whose
    /// authority is elsewhere (`World::set_authority_check`).
    #[setting(default = AuthorityCheck::Off, machine = none,
              origin = "reasoning: a world that is the authority has nothing to refuse",
              scope = track, sources = "session", writer = author,
              takes_effect = reload(resource("step_graph"), reason = "the systems of the authority leave or enter the graph"))]
    pub check: AuthorityCheck,
}

/// The settings of the domain `ecs.deferred`: the deferred changes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.deferred_settings", version = 1, default)]
#[settings(domain = "ecs.deferred", group = none)]
pub struct EcsDeferredSettings {
    /// The deepest a description is walked for a reference to an entity: deeper, a type is
    /// said to hold one and its values are walked, never a wrong answer, only a walk more.
    #[reflect(range(REFERENCE_DEPTH_LEAST..=REFERENCE_DEPTH_MOST), unit = "count(levels)")]
    #[setting(default = REFERENCE_DEPTH_DEFAULT, machine = none,
              origin = "reasoning: the descriptions of the components nest a few levels; past 16, the cost is one walk of the values more",
              writer = author,
              takes_effect = build(reason = "the walk of the descriptions reads the depth compiled in, never a setting of a world"))]
    pub reference_depth: u64,
}

// ----- the whole -------------------------------------------------------------------------

/// Every setting of the world the merged code reads: one set per domain. The world is made of
/// them (`EcsRules::from_settings`); a world without a registry takes their `Default`.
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
}

impl EcsSettings {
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
    ];
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::{TrimReport, TrimScope};
    use t3dd_base::{HostKind, HostProfile, KIB, MIB, ModuleName, NameKey};
    use t3dd_settings::{
        Address, CpuLevel, FactSet, FactValue, Lookup, SettingsBuilder, SettingsError,
        SettingsRegistry,
    };

    use super::*;
    use crate::{
        Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, ReflectedValues,
        TypeRegistry, World,
    };

    type Outcome = Result<(), Box<dyn std::error::Error>>;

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
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        for set in EcsSettings::SETS {
            builder.add_set(ModuleName("ecs"), set)?;
        }
        builder.add_facts(facts);
        builder.freeze().map(|(registry, _)| registry)
    }

    /// The effective common value of `name`.
    fn value(registry: &SettingsRegistry, name: &str) -> Option<SettingValue> {
        let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
            return None;
        };
        registry.effective(key, Address::Common).cloned()
    }

    /// A level of cores of `available` units and a first-level cache of `l1d_bytes`.
    fn level(
        name: &str,
        available: u32,
        l1d_bytes: u64,
    ) -> Result<CpuLevel, Box<dyn std::error::Error>> {
        Ok(CpuLevel {
            name: NameKey::new(name)?,
            available,
            max: 8,
            l1d_bytes,
            l2_bytes: 16 * MIB,
            cores_per_l2: 4,
        })
    }

    #[test]
    fn every_set_freezes_and_resolves_to_its_defaults() -> Outcome {
        let registry = registry(FactSet::new())?;
        let defaults = EcsSettings::default();
        let unsigned = [
            (
                "ecs.chunk.target_bytes",
                u64::from(defaults.chunk.target_bytes),
            ),
            ("ecs.chunk.min_rows", u64::from(defaults.chunk.min_rows)),
            ("ecs.chunk.max_rows", u64::from(defaults.chunk.max_rows)),
            (
                "ecs.chunk.spare_per_column",
                u64::from(defaults.chunk.spare_per_column),
            ),
            (
                "ecs.chunk.unread_l1d_bytes",
                u64::from(defaults.chunk.unread_l1d_bytes),
            ),
            ("ecs.entity.max", u64::from(defaults.entity.max)),
            (
                "ecs.entity.block_entries",
                u64::from(defaults.entity.block_entries),
            ),
            (
                "ecs.apply.world_batch_rows_per_step",
                u64::from(defaults.apply.world_batch_rows_per_step),
            ),
            (
                "ecs.apply.world_batch_bytes_per_step",
                defaults.apply.world_batch_bytes_per_step,
            ),
            ("ecs.log.max_bytes", defaults.log.max_bytes),
            (
                "ecs.log.retained_ticks",
                u64::from(defaults.log.retained_ticks),
            ),
            (
                "ecs.log.derived_floor_bytes",
                defaults.log.derived_floor_bytes,
            ),
            ("ecs.log.derived_cap_bytes", defaults.log.derived_cap_bytes),
            (
                "ecs.log.retained_backlog_factor",
                u64::from(defaults.log.retained_backlog_factor),
            ),
            (
                "ecs.events.retention_steps",
                u64::from(defaults.events.retention_steps),
            ),
            ("ecs.deferred.reference_depth", REFERENCE_DEPTH_DEFAULT),
        ];
        for (name, default) in unsigned {
            assert_eq!(
                value(&registry, name),
                Some(SettingValue::Unsigned(default)),
                "{name}"
            );
        }
        let reals = [
            ("ecs.chunk.l1_fraction", defaults.chunk.l1_fraction),
            (
                "ecs.apply.batch_budget_fraction",
                defaults.apply.batch_budget_fraction,
            ),
            ("ecs.log.memory_fraction", defaults.log.memory_fraction),
            (
                "ecs.archetype.warn_tail_fraction",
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
        assert!(value(&registry, "ecs.authority.check").is_some());
        // On a machine that tells nothing: the least page, the cache unread, the floor of the
        // log, the fewest steps kept.
        assert_eq!(defaults.chunk.target_bytes, 16 * 1024);
        assert_eq!(defaults.log.max_bytes, MIB);
        assert_eq!(defaults.log.retained_ticks, 2);
        assert_eq!(defaults.authority.check, AuthorityCheck::Off);
        // The key the build names in its refusal is the name the derivation gives.
        assert_eq!(
            EcsDeferredSettings::REFERENCE_DEPTH
                .decl()
                .map(|setting| setting.name),
            Some(REFERENCE_DEPTH_SETTING.key())
        );
        Ok(())
    }

    #[test]
    fn the_rules_of_the_machine_follow_the_facts() -> Outcome {
        let facts = FactSet::new()
            .with(
                "cpu.levels",
                FactValue::Levels(Box::new([
                    level("performance", 8, 128 * KIB)?,
                    level("efficiency", 4, 64 * KIB)?,
                ])),
            )
            .with("memory.page_bytes", FactValue::Unsigned(16 * KIB))
            .with("memory.allowed_bytes", FactValue::Unsigned(16 << 30));
        let machine = registry(facts)?;
        // One half of the cache of the fastest level; 1/1 024 of 16 GiB.
        assert_eq!(
            value(&machine, "ecs.chunk.target_bytes"),
            Some(SettingValue::Unsigned(64 * KIB))
        );
        assert_eq!(
            value(&machine, "ecs.log.max_bytes"),
            Some(SettingValue::Unsigned(16 * MIB))
        );
        // The fastest level has no unit in use: the frame workers are on the next one.
        let facts = FactSet::new().with(
            "cpu.levels",
            FactValue::Levels(Box::new([
                level("performance", 0, 128 * KIB)?,
                level("efficiency", 4, 64 * KIB)?,
            ])),
        );
        assert_eq!(
            value(&registry(facts)?, "ecs.chunk.target_bytes"),
            Some(SettingValue::Unsigned(32 * KIB))
        );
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
            Err(&[DERIVED_CAP, DERIVED_FLOOR][..])
        );
    }

    #[test]
    fn the_depth_of_the_walk_is_the_build_setting() {
        assert_eq!(
            REFERENCE_DEPTH_SETTING.bounds(),
            (REFERENCE_DEPTH_LEAST, REFERENCE_DEPTH_MOST)
        );
        assert_eq!(u64::from(REFERENCE_DEPTH), REFERENCE_DEPTH_SETTING.value());
        if option_env!("T3DD_ECS_DEFERRED_REFERENCE_DEPTH").is_none() {
            assert_eq!(REFERENCE_DEPTH_SETTING.value(), REFERENCE_DEPTH_DEFAULT);
        }
    }

    /// The facts of a machine of a cache of 128 KiB, of pages of 4 KiB.
    fn facts() -> EcsFacts {
        EcsFacts {
            l1d_bytes: Some(128 * 1024),
            page_bytes: 4 * 1024,
            allowed_bytes: 16 << 30,
            returns_to_system: true,
            memory_budget_bytes: 8 << 30,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
        }
    }

    /// A world of the module `glow`, made of `settings`.
    fn world_of(settings: &EcsSettings) -> Result<World, EcsError> {
        let mut types = TypeRegistry::new();
        types.declare(&GLOW_TYPES);
        World::new(
            &types.freeze()?,
            &EcsRules::from_settings(settings, facts()),
        )
    }

    /// A world made of its settings follows them: the size of its chunks, the most entities
    /// it holds.
    #[test]
    fn a_world_follows_its_settings() -> Outcome {
        let mut settings = EcsSettings::default();
        settings.chunk.target_bytes = 32 * 1024;
        assert_eq!(world_of(&settings)?.status()?.chunk_target_bytes, 32 * 1024);
        settings.chunk.target_bytes = 8 * 1024;
        assert_eq!(world_of(&settings)?.status()?.chunk_target_bytes, 8 * 1024);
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
        settings.chunk.target_bytes = 4 * 1024;
        settings.chunk.min_rows = 64;
        settings.chunk.spare_per_column = 0;
        let none_kept = bytes_kept_by_trim(&settings)?;
        settings.chunk.spare_per_column = 4;
        let four_kept = bytes_kept_by_trim(&settings)?;
        assert!(four_kept > none_kept, "{four_kept} > {none_kept}");
        Ok(())
    }
}
