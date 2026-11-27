//! The tests of the lot L8a of `docs/design/ecs.md` (amendment 28 point 3): the version at
//! which a copy of the settings of the world last changed, read by one atomic load, follows
//! the copies installed and the versions of the settings applied, and stays when nothing
//! changes.

#[path = "common/machine.rs"]
mod machine;

use t3dd_base::{HostKind, HostProfile, ModuleName, TrackId};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{TypeRegistry, World};
use t3dd_settings::{
    Address, EntryValue, FieldIndex, PublishTarget, SettingRef, SettingTarget, SettingValue,
    Settings, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsPublisher, Source, TrackName,
    VersionOut, WriteRequest,
};

/// The result of a test that may fail on an error.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The settings of the module `game`, changed by the test.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.settings", version = 1, default)]
#[settings(domain = "game", group = none)]
struct GameSettings {
    /// A count of lanes.
    #[reflect(range(1..=8), unit = "count(lanes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    lanes: u8,
}

/// Other settings of the module `game`, never changed by the test.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.view_settings", version = 1, default)]
#[settings(domain = "game", group = none)]
struct ViewSettings {
    /// A width.
    #[reflect(range(1..=8), unit = "count(columns)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    width: u8,
}

/// The count of lanes the test writes.
const LANES: u64 = 6;

/// The count of versions of a step: its nodes.
const STEP_VERSIONS: u64 = 4;

/// The nodes of the steps whose writes the summary reads: none.
const DECLARED_NODES: u32 = 0;

/// The versions of the step of base `base`.
fn step(base: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(base),
        end: WorldVersion(base + STEP_VERSIONS),
    }
}

/// A world without types, its chunks of one page.
fn empty_world() -> Result<World, Box<dyn std::error::Error>> {
    let rules = machine::rules_with_chunk(
        machine::facts(None).page_bytes,
        machine::rules().chunk_min_rows,
    );
    Ok(World::new(&TypeRegistry::new().freeze()?, &rules)?)
}

/// Opens the step that follows the version of `world` and enters its first node: its
/// version.
fn enter_next_step(world: &mut World) -> Result<WorldVersion, Box<dyn std::error::Error>> {
    let base = world.version().0 + 1;
    world.open_step(step(base))?;
    world.enter_node(WorldVersion(base + 1))?;
    Ok(world.version())
}

/// Closes the step open in `world`.
fn close_step(world: &mut World) -> Result<(), Box<dyn std::error::Error>> {
    let open = world.step().ok_or("no step open")?;
    world.written_in(open, &NodeSet::with_capacity(DECLARED_NODES));
    Ok(())
}

#[test]
fn settings_changed_at_follows_applied_and_installed_copies() -> Outcome {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("game"), GameSettings::DECL)?;
    builder.add_set(ModuleName("game"), ViewSettings::DECL)?;
    let (mut registry, _) = builder.freeze()?;
    let track = TrackId::from_raw(0);
    let mut world = empty_world()?;
    let born = world.settings_changed_at();
    // The copies installed after a step: their version is the version of the boundary.
    enter_next_step(&mut world)?;
    close_step(&mut world)?;
    let installed = world.version();
    assert!(installed > born);
    world.install_settings(registry.track_born(track, None, None))?;
    assert_eq!(world.settings_changed_at(), installed);
    // A version of the settings applied at a node: the version of that node, for every set
    // together, while the copy of the set unchanged keeps its version.
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    batch.push(
        1,
        SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Ref(
                SettingRef {
                    set: GameSettings::DECL,
                    field: FieldIndex(0),
                },
                Address::Track(TrackName::Id(track)),
            ),
            value: EntryValue::Value(SettingValue::Unsigned(LANES)),
            source: Source::Session,
            dry_run: false,
        }),
    );
    let mut version = registry
        .apply_batch(&mut batch, &mut out)
        .ok_or("no version")?;
    let mut delta = version
        .take_delta(PublishTarget::Track(track))
        .ok_or("no delta")?;
    let applied = enter_next_step(&mut world)?;
    world.apply_delta(&mut delta);
    assert_eq!(world.settings_changed_at(), applied);
    assert_eq!(world.settings_version(GameSettings::DECL)?, Some(applied));
    assert_eq!(world.settings_version(ViewSettings::DECL)?, Some(installed));
    close_step(&mut world)?;
    // A step that changes no copy: the version stays.
    enter_next_step(&mut world)?;
    close_step(&mut world)?;
    assert!(world.version() > applied);
    assert_eq!(world.settings_changed_at(), applied);
    Ok(())
}
