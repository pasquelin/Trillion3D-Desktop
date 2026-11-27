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
//! Two defaults are rules on the machine (DEC-105), written once in `registry::rules` and run
//! here by the registry on the facts and the settings they declare: the target size of a chunk
//! and the bound of the structure log. The rule `auto` of the steps the log keeps is applied
//! by the rules of the world (`EcsRules::from_settings`), on the backlog of its track.

use t3dd_base::{BuildSetting, build_setting};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, FactView, SettingSetDecl, SettingSetValue, SettingValue, Settings,
};

use crate::deferred::AuthorityCheck;
use crate::registry::rules::{ENTITY_MAX_MAX, chunk_target_bytes_rule, log_max_bytes_rule};

// ----- the build setting of the walk for references ----------------------------------------

/// Setting default (ecs.deferred.reference_depth): the deepest a description is walked for a
/// reference to an entity when the build says nothing.
pub const REFERENCE_DEPTH_DEFAULT: u64 = 16;

/// Setting bound (ecs.deferred.reference_depth): the shallowest walk, one level.
pub const REFERENCE_DEPTH_LEAST: u64 = 1;

/// Setting bound (ecs.deferred.reference_depth): the deepest walk. The walk answers each
/// description once, so its cost grows with the count of distinct types; this depth bounds
/// its stack only (docs/design/ecs.md amendment 25 points 23 and 27).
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
/// The fewest rows of a chunk.
const MIN_ROWS: &str = "ecs.chunk.min_rows";
/// The most rows of a chunk.
const MAX_ROWS: &str = "ecs.chunk.max_rows";

/// The value of the unsigned setting `name` the view reads.
fn setting_unsigned(view: &FactView<'_>, name: &str) -> Option<u64> {
    view.setting(name).and_then(SettingValue::as_unsigned)
}

/// The value of the real setting `name` the view reads.
fn setting_float(view: &FactView<'_>, name: &str) -> Option<f64> {
    view.setting(name).and_then(SettingValue::as_float)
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
    let fraction =
        setting_float(view, L1_FRACTION).unwrap_or(EcsChunkSettings::L1_FRACTION_DEFAULT);
    let unread = setting_unsigned(view, UNREAD_L1D)
        .and_then(|bytes| u32::try_from(bytes).ok())
        .unwrap_or(EcsChunkSettings::UNREAD_L1D_BYTES_DEFAULT);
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
    let fraction =
        setting_float(view, MEMORY_FRACTION).unwrap_or(EcsLogSettings::MEMORY_FRACTION_DEFAULT);
    SettingValue::Unsigned(log_max_bytes_rule(
        view.unsigned(ALLOWED).unwrap_or(0),
        fraction,
        setting_unsigned(view, DERIVED_FLOOR)
            .unwrap_or(EcsLogSettings::DERIVED_FLOOR_BYTES_DEFAULT),
        setting_unsigned(view, DERIVED_CAP).unwrap_or(EcsLogSettings::DERIVED_CAP_BYTES_DEFAULT),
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
    /// the upper bound of the setting. 64 KiB on a cache of 128 KiB, 16 KiB on one of 32 or 48 KiB. Taken by the
    /// archetypes created after it changes; the others keep their chunks.
    #[reflect(range(t3dd_alloc::FALLBACK_PAGE_BYTES..=1_048_576), unit = "bytes")]
    #[setting(default = derived(chunk_target_bytes_setting_rule,
                                reads = ["cpu.levels", "memory.page_bytes", "ecs.chunk.l1_fraction", "ecs.chunk.unread_l1d_bytes"]),
              origin = "fact: cpu.levels, memory.page_bytes",
              sources = "project, platform", writer = author)]
    pub target_bytes: u32,

    /// The share of the first-level data cache a chunk aims at: a share of the cache, not a
    /// size, which leaves room in that cache for the other columns and the stack of the system.
    /// Taken by the archetypes created after it changes.
    #[reflect(range(0.125..=4.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "to_measure: second round of prep-ecs, B1 (no gap out of the noise between 1/8 and 2 in the first round, bench/resultats/P1/prep-ecs.json)",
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
              origin = "measure: prep-ecs A4 and A5 (bench/resultats/P1/prep-ecs.json): the witness that gave every emptied chunk back at once allocated at every pass",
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
    let fewest = set.read(EcsChunkSettings::MIN_ROWS.field).as_unsigned();
    let most = set.read(EcsChunkSettings::MAX_ROWS.field).as_unsigned();
    match (fewest, most) {
        (Some(fewest), Some(most)) if fewest > most => Err(CombinationError {
            settings: &[MAX_ROWS, MIN_ROWS],
            reason: "the fewest rows of a chunk stay at or under the most",
        }),
        _ => Ok(()),
    }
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
    #[reflect(range(LOG_BYTES_LEAST..=LOG_BYTES_MOST), unit = "bytes")]
    #[setting(default = derived(log_max_bytes_setting_rule,
                                reads = ["memory.allowed_bytes", "ecs.log.memory_fraction", "ecs.log.derived_floor_bytes", "ecs.log.derived_cap_bytes"]),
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
    /// The threshold of the fragmentation of the archetypes: the share of the bytes of the
    /// chunks that hold rows that the rows left empty in their last chunks may take. Past it, at
    /// the close of a step, the journal says it once (`ecs.archetype_tail_fragmented`), with
    /// the archetypes that pass it, their types and the type of the key of their groups: the
    /// fragmentation then costs as much as that share of memory more to walk.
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
    /// The mode of authority a world is made in: `off` for a world that is the authority,
    /// `remote` for a world whose authority is on another machine, which refuses the changes
    /// of the entities of the other machines.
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
    use t3dd_base::{GIB, HostKind, HostProfile, KIB, MIB, ModuleName, NameKey};
    use t3dd_collections::ContentHash;
    use t3dd_settings::{
        Address, CpuLevel, DefaultRule, EntryValue, FactSet, FactValue, FileLayer, FileOrigin,
        FilePosition, Lookup, ParsedSettingsFile, SettingRef, SettingsBuilder, SettingsError,
        SettingsRegistry,
    };
    use t3dd_tasks::NodeRank;

    use super::*;
    use crate::change::{VersionRange, WorldVersion};
    use crate::deferred::SystemId;
    use crate::registry::rules::rows_per_chunk_rule;
    use crate::storage::Tail;
    use crate::{
        Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, GroupKey,
        ReflectedValues, TypeRegistry, World,
    };

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    /// The unit of the foundation in the width of the sizes of a chunk.
    const KIB_32: u32 = {
        assert!(KIB <= u32::MAX as u64);
        KIB as u32
    };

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
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        for set in EcsSettings::SETS {
            builder.add_set(ModuleName("ecs"), set)?;
        }
        builder.add_facts(facts);
        let path = "settings/project.toml";
        let mut parsed = ParsedSettingsFile::new(FileOrigin {
            layer: FileLayer::Project,
            path: Box::from(path),
            content: ContentHash::of(path.as_bytes()),
        });
        for (line, (name, value)) in (1..).zip(values) {
            parsed.push_value(
                builder.decl_index(),
                name,
                EntryValue::Value(value.clone()),
                FilePosition { line, column: 1 },
            );
        }
        builder.add_source_file(parsed);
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
        assert!(matches!(
            value(&registry, "ecs.log.retained_ticks"),
            Some(SettingValue::Empty)
        ));
        // On a machine that tells nothing: the least page, the cache unread, the floor of the
        // log, the fewest steps kept.
        assert_eq!(defaults.chunk.target_bytes, 16 * KIB_32);
        assert_eq!(defaults.log.max_bytes, MIB);
        assert_eq!(defaults.log.retained_ticks, None);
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
            .with("memory.allowed_bytes", FactValue::Unsigned(16 * GIB));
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

    /// The machine of `the_rules_of_the_machine_follow_the_facts`, of a cache of 128 KiB.
    fn machine_facts() -> Result<FactSet, Box<dyn std::error::Error>> {
        Ok(FactSet::new()
            .with(
                "cpu.levels",
                FactValue::Levels(Box::new([level("performance", 8, 128 * KIB)?])),
            )
            .with("memory.page_bytes", FactValue::Unsigned(16 * KIB)))
    }

    /// A set resolved where an author wrote `ecs.chunk.target_bytes` gives that value to the
    /// world, as it gives the rule's otherwise: `from_settings` takes what the registry
    /// resolved (amendment 25 point 20).
    #[test]
    fn a_target_size_an_author_wrote_reaches_the_world() -> Outcome {
        let resolved =
            |registry: &SettingsRegistry| -> Result<EcsRules, Box<dyn std::error::Error>> {
                let mut settings = EcsSettings::default();
                let target = value(registry, "ecs.chunk.target_bytes").ok_or("the target size")?;
                settings
                    .chunk
                    .write(EcsChunkSettings::TARGET_BYTES.field, &target)?;
                Ok(EcsRules::from_settings(&settings, facts()))
            };
        let by_rule = resolved(&registry(machine_facts()?)?)?;
        assert_eq!(by_rule.chunk_target(), 64 * KIB_32);
        let written = registry_with(
            machine_facts()?,
            &[("ecs.chunk.target_bytes", SettingValue::Unsigned(8 * KIB))],
        )?;
        assert_eq!(resolved(&written)?.chunk_target(), 8 * KIB_32);
        Ok(())
    }

    /// Each setting that only a rule of the machine reads, set in a source, moves what the
    /// registry derives (amendment 25 point 25).
    #[test]
    fn the_settings_the_rules_read_move_what_the_registry_derives() -> Outcome {
        let derived = |facts: FactSet, line: (&str, SettingValue), name: &str| {
            registry_with(facts, &[line]).map(|registry| value(&registry, name))
        };
        let target = "ecs.chunk.target_bytes";
        // A quarter of the cache of 128 KiB, instead of one half.
        assert_eq!(
            derived(
                machine_facts()?,
                (L1_FRACTION, SettingValue::Float(0.25)),
                target
            )?,
            Some(SettingValue::Unsigned(32 * KIB))
        );
        // The cache unread taken at 128 KiB, instead of 32 KiB.
        assert_eq!(
            derived(
                FactSet::new(),
                (UNREAD_L1D, SettingValue::Unsigned(128 * KIB)),
                target
            )?,
            Some(SettingValue::Unsigned(64 * KIB))
        );
        // 16 GiB allowed: 16 MiB at the defaults; each factor set moves it.
        let allowed = || FactSet::new().with(ALLOWED, FactValue::Unsigned(16 * GIB));
        let log = "ecs.log.max_bytes";
        assert_eq!(
            value(&registry(allowed())?, log),
            Some(SettingValue::Unsigned(16 * MIB))
        );
        for (line, bytes) in [
            (
                (MEMORY_FRACTION, SettingValue::Float(0.001953125)),
                32 * MIB,
            ),
            ((DERIVED_FLOOR, SettingValue::Unsigned(64 * MIB)), 64 * MIB),
            ((DERIVED_CAP, SettingValue::Unsigned(8 * MIB)), 8 * MIB),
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

    /// The names the two rules read are those their declarations give, and each is in the list
    /// the derived setting says it reads: a name written wrong in one of the two would bring
    /// the rule back to its default without a sound.
    #[test]
    fn the_rules_read_what_their_declarations_list() {
        let name = |setting: SettingRef| setting.decl().map(|decl| decl.name);
        let reads = |setting: SettingRef| match setting.decl().map(|decl| &decl.default) {
            Some(DefaultRule::Derived { reads, .. }) => *reads,
            _ => &[],
        };
        let target = reads(EcsChunkSettings::TARGET_BYTES);
        let log = reads(EcsLogSettings::MAX_BYTES);
        for (read, setting, list) in [
            (L1_FRACTION, EcsChunkSettings::L1_FRACTION, target),
            (UNREAD_L1D, EcsChunkSettings::UNREAD_L1D_BYTES, target),
            (MEMORY_FRACTION, EcsLogSettings::MEMORY_FRACTION, log),
            (DERIVED_FLOOR, EcsLogSettings::DERIVED_FLOOR_BYTES, log),
            (DERIVED_CAP, EcsLogSettings::DERIVED_CAP_BYTES, log),
        ] {
            assert_eq!(name(setting), Some(read));
            assert!(list.contains(&read), "{read}");
        }
        assert!(target.contains(&LEVELS) && target.contains(&PAGE));
        assert!(log.contains(&ALLOWED));
        // Nothing listed that the rules do not read.
        assert_eq!((target.len(), log.len()), (4, 4));
    }

    /// The fewest rows of a chunk above the most is refused, naming both keys; equal, admitted
    /// (amendment 25 point 29 (b)).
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
            Err(&[MAX_ROWS, MIN_ROWS][..])
        );
        let name = |setting: SettingRef| setting.decl().map(|decl| decl.name);
        assert_eq!(name(EcsChunkSettings::MAX_ROWS), Some(MAX_ROWS));
        assert_eq!(name(EcsChunkSettings::MIN_ROWS), Some(MIN_ROWS));
        // The rows the registry keeps when the two lines are written.
        let rows = |most: u64, fewest: u64| -> Result<(Option<u64>, Option<u64>), SettingsError> {
            let registry = registry_with(
                FactSet::new(),
                &[
                    (MAX_ROWS, SettingValue::Unsigned(most)),
                    (MIN_ROWS, SettingValue::Unsigned(fewest)),
                ],
            )?;
            let read = |name| value(&registry, name).and_then(|value| value.as_unsigned());
            Ok((read(MAX_ROWS), read(MIN_ROWS)))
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
            Err(&[DERIVED_CAP, DERIVED_FLOOR][..])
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
            l1d_bytes: Some(128 * KIB_32),
            page_bytes: 4 * KIB_32,
            allowed_bytes: 16 * GIB,
            returns_to_system: true,
            memory_budget_bytes: 8 * GIB,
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

    /// `ecs.authority.check` makes a world in its mode (amendment 25 point 26 (c)): a world of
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
    /// raised to the page (amendment 25 point 26 (d)): a chunk smaller than a page costs room
    /// only.
    #[test]
    fn a_target_under_the_page_is_taken_as_it_is() -> Outcome {
        let mut settings = EcsSettings::default();
        settings.chunk.target_bytes = *EcsChunkSettings::TARGET_BYTES_RANGE.start();
        let facts = EcsFacts {
            page_bytes: 16 * KIB_32,
            ..facts()
        };
        let mut types = TypeRegistry::new();
        types.declare(&GLOW_TYPES);
        let world = World::new(&types.freeze()?, &EcsRules::from_settings(&settings, facts))?;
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
        let mut types = TypeRegistry::new();
        types.declare(&RING_TYPES);
        World::new(
            &types.freeze()?,
            &EcsRules::from_settings(settings, facts()),
        )
    }

    /// Closes a step of `world`: where the rows left empty are compared.
    fn close_a_step(world: &mut World) -> Result<(), EcsError> {
        let start = world.version().0.saturating_add(1);
        world.open_step(VersionRange {
            start: WorldVersion(start),
            end: WorldVersion(start.saturating_add(1)),
        })?;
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
            counted.empty += own.empty;
        }
        let status = world.status()?;
        assert_eq!(
            (status.chunk_used_bytes, status.tail_empty_bytes),
            (counted.used, counted.empty)
        );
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

    /// `ecs.archetype.warn_tail_fraction` is read (amendment 25 point 3): past it, at the close
    /// of a step, the world says it once, and again only once it fell under it and passed it
    /// again; the setting alone moves where.
    #[test]
    fn fragmented_world_warns_once() -> Outcome {
        let warnings = |fraction: f64| -> Result<Vec<u64>, Box<dyn std::error::Error>> {
            let mut settings = EcsSettings::default();
            settings.archetype.warn_tail_fraction = fraction;
            let mut world = ring_world(&settings)?;
            let spark = Spark { heat: 1.0 };
            let rows = rows_of(&settings, size_of::<Spark>());
            let mut said = Vec::new();
            // One spark: its chunk nearly empty.
            world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
            close_a_step(&mut world)?;
            said.push(world.status()?.tail_fragmented);
            // Still past it, step after step: said once.
            for _ in 0..3 {
                close_a_step(&mut world)?;
            }
            said.push(world.status()?.tail_fragmented);
            // The chunk filled: no row left empty.
            for _ in 1..rows {
                world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
            }
            assert_eq!(kept_tails(&world)?.empty, 0);
            close_a_step(&mut world)?;
            said.push(world.status()?.tail_fragmented);
            // One more: a second chunk, all its rows but one empty, nearly half the bytes.
            world.create_now(&mut ReflectedValues(&[(Spark::DECL, &spark)]))?;
            let tail = kept_tails(&world)?;
            assert_eq!(tail.used, 2 * u64::from(rows) * 4);
            assert_eq!(tail.empty, (u64::from(rows) - 1) * 4);
            close_a_step(&mut world)?;
            said.push(world.status()?.tail_fragmented);
            Ok(said)
        };
        assert_eq!(
            warnings(EcsArchetypeSettings::WARN_TAIL_FRACTION_DEFAULT)?,
            [1, 1, 1, 2]
        );
        // At one half, the second chunk does not pass it.
        assert_eq!(warnings(0.5)?, [1, 1, 1, 1]);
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
                empty: 3 * (rows - 1) * bytes,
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
                empty: (rows - 1) * bytes,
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
}
