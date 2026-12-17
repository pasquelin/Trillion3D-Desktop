//! The bench of the tests of the going back: a world of a few types `predicted` and not, its
//! window opened by the setting a track writes, and steps played as a track plays them, each
//! closed by the photo.

use core::cell::Cell;

use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_base::{HostKind, Rate, RateAnchor, TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_ecs::change::{NodeSet, VersionRange};
use t3dd_ecs::rollback::{EcsRollbackSettings, RollbackScope};
use t3dd_ecs::{
    BatchOrigin, CellKey, Component, ComponentFilter, CreationBatch, EcsError, EntityHandle,
    ExtractMode, ExtractSelection, IdentityKeys, Resource, ResourceSet, StepTime, SystemId,
    TypeRegistry, World, WriterId, component_set,
};
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::registry_of_sets;
use t3dd_settings::{FactSet, SettingValue};
use t3dd_tasks::NodeRank;

/// A speed, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.speed")]
#[component(predicted)]
pub struct Speed(pub i64);

/// A load of four words, predicted: rows wider than a speed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.load")]
#[component(predicted)]
pub struct Load(pub [i64; 4]);

/// A tag, not predicted: it comes back with its entity, never by a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.tag")]
pub struct Tag(pub u32);

/// A badge, keyed by entity: what a destruction takes out of the archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.badge")]
#[component(storage = "keyed")]
pub struct Badge(pub u32);

/// The types of the tests.
pub static REWIND: t3dd_ecs::ComponentSet = component_set!(rewind: Speed, Load, Tag, Badge);

/// The cursor of a family, in a resource of its module, predicted as the family is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "rewind.family_cursor")]
#[resource(predicted)]
pub struct FamilyCursor(pub u64);

/// The resources of the tests.
pub static REWIND_RESOURCES: ResourceSet = ResourceSet {
    module: "rewind",
    resources: &[FamilyCursor::DECL],
    events: &[],
};

/// Fixed (test): the rate of the steps of the tests.
const RATE: Rate = Rate::whole(120);

/// Fixed (test): the versions of a step: its nodes.
const NODES: u64 = 4;

/// A world of the types of the tests, and of the module `spatial`.
pub fn rewind_world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&REWIND);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&REWIND_RESOURCES);
    t3dd_ecs::test_support::test_world(types)
}

/// Opens the window of `world` at `window` steps in `scope`: the setting written as a track
/// that turns predicting writes it, then the scope set.
pub fn open_window(world: &mut World, window: u64, scope: RollbackScope) -> Outcome {
    let mut registry = registry_of_sets(
        HostKind::Game,
        &[("ecs", EcsRollbackSettings::DECL)],
        FactSet::new(),
        Some(&[(
            EcsRollbackSettings::WINDOW_TICKS_NAME,
            SettingValue::Unsigned(window),
        )]),
    )?;
    let copies = registry.track_born(TrackId::MAIN, None, None);
    world.install_settings(copies, registry.decl_index())?;
    world.set_rollback_scope(scope)?;
    assert_eq!(u64::from(world.rollback_window()), window);
    Ok(())
}

thread_local! {
    /// The allocations of the last photo `step` made on this thread.
    static LAST_PHOTO_ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

/// The allocations of the photo of the last step played by `step`, on this thread.
pub fn last_photo_allocations() -> u64 {
    LAST_PHOTO_ALLOCATIONS.with(Cell::get)
}

/// Plays the step `tick` in `world`: opened, `play` run in its first node, its deferred changes
/// applied, its photo taken, then closed.
pub fn step(
    world: &mut World,
    tick: u64,
    play: impl FnOnce(&mut World) -> Result<(), EcsError>,
) -> Outcome {
    let range = VersionRange::after(world.version(), NODES);
    world.open_step(
        range,
        StepTime {
            tick: TickIndex(tick),
            anchor: RateAnchor::at_birth(RATE),
            variable_step: false,
        },
    )?;
    world.enter_node(range.start.next())?;
    play(world)?;
    world.write_queued_now()?;
    let mut captured = Ok(());
    let allocations = allocations_of!(|| captured = world.capture_now());
    captured?;
    LAST_PHOTO_ALLOCATIONS.with(|last| last.set(allocations));
    let open = world.step().ok_or("no step open")?;
    world.written_in(open, &NodeSet::with_capacity(1));
    Ok(())
}

/// The component `T` of `entity`, if it has one.
pub fn read<T: Component + Copy>(world: &World, entity: EntityHandle) -> Outcome<Option<T>> {
    let key = world.types().key_of::<T>().ok_or("a type of the tests")?;
    if !world.contains(entity) || !world.has(entity, key)? {
        return Ok(None);
    }
    let value = world.read_reflected(entity, key)?;
    Ok(t3dd_reflect::value_as::<T>(&*value).copied())
}

/// The speed of each of `entities`, none for one not in the world.
pub fn speeds(world: &World, entities: &[EntityHandle]) -> Outcome<Vec<Option<Speed>>> {
    entities
        .iter()
        .map(|entity| read::<Speed>(world, *entity))
        .collect()
}

/// The fingerprint of the speeds and the loads of the world, by the index of each entity.
pub fn fingerprint_of_speeds(world: &World) -> Outcome<Vec<(&'static str, ContentHash)>> {
    let mut out = [("", ContentHash::of(b"")); 2];
    let named = ["rewind.speed", "rewind.load"];
    let written = world.fingerprint_components(
        &ComponentFilter::Named(&named),
        IdentityKeys::Layout,
        &mut out,
    )?;
    Ok(out
        .get(..written.written)
        .map(<[_]>::to_vec)
        .unwrap_or_default())
}

/// The three paths of a destruction.
#[derive(Clone, Copy, Debug)]
pub enum Path {
    /// A deferred destruction, applied at the point of application of the step.
    Deferred,
    /// A destruction at once, in an exclusive node of the step.
    Immediate,
    /// A destruction at once at the boundary, before the step opens: what the command
    /// `entity.destroy` does at node 1.
    Command,
}

/// The writer of the deferred changes of the tests: one system of rank 1.
pub fn deferred_writer(world: &mut World) -> Result<WriterId, EcsError> {
    world.add_writer(SystemId(NodeRank(1)))
}

/// Destroys `entity` in the step `tick` by `path`, the deferred one by `writer`.
pub fn destroy_by(
    world: &mut World,
    path: Path,
    tick: u64,
    entity: EntityHandle,
    writer: WriterId,
) -> Outcome {
    match path {
        Path::Deferred => step(world, tick, |world| {
            world.begin_writes(writer, 1)?;
            world.write_deferred(writer, 0, 0, &mut |deferred| deferred.destroy(entity))
        }),
        Path::Immediate => step(world, tick, |world| world.destroy_now(entity)),
        Path::Command => {
            world.destroy_now(entity)?;
            step(world, tick, |_| Ok(()))
        }
    }
}

/// Moves `entity` out of `world` into `other`, as a passage does.
pub fn move_out(
    world: &mut World,
    other: &mut World,
    entity: EntityHandle,
) -> Result<(), EcsError> {
    let mut batch = CreationBatch::new(other.types());
    world.extract(
        &ExtractSelection::entities(&[entity], &[]),
        ExtractMode::Move,
        &mut batch,
    )?;
    other.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    Ok(())
}

/// The origin of a batch of the content of a cell.
pub fn cell_origin() -> BatchOrigin {
    BatchOrigin::Cell {
        cell: CellKey::new(2, 3, 4, 5).unwrap_or_default(),
        version: ContentHash::of(b"cell"),
    }
}

/// Applies a batch of `rows` entities of a speed, of the origin `origin`.
pub fn apply_batch(world: &mut World, origin: BatchOrigin, rows: u32) -> Result<(), EcsError> {
    let speed = world
        .types()
        .key_of::<Speed>()
        .ok_or(EcsError::UnknownType)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[speed])?;
    for row in 0..rows {
        batch
            .column(section, speed)?
            .push_reflected(&Speed(i64::from(row)))?;
    }
    batch.group(&[(section, 0, rows)])?;
    world.apply_creation_batch(&mut batch, origin)?;
    Ok(())
}

/// A wave of 1 000 entities, as an exclusive system predicted makes it at the step 50.
pub fn wave(world: &mut World) -> Result<(), EcsError> {
    apply_batch(world, BatchOrigin::World, 1_000)
}
