//! The bench of the tests of the going back: a world of a few types `predicted` and not, its
//! window opened by the setting a track writes, and steps played as a track plays them, each
//! closed by the photo.

use t3dd_base::test_support::Outcome;
use t3dd_collections::ContentHash;
use t3dd_ecs::{
    BatchOrigin, CellKey, Component, ComponentFilter, CreationBatch, EcsError, EntityHandle,
    ExtractMode, ExtractSelection, IdentityKeys, Resource, ResourceSet, SystemId, TypeRegistry,
    World, WriterId, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

pub use crate::rewind::{
    last_photo_allocations, open_window, open_window_on, open_window_with, read, step,
    step_by_system,
};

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

/// A marker without a column: only in the archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.flag")]
pub struct Flag;

/// A value without a starting value: the reflection cannot make one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "rewind.raw")]
pub struct Raw(pub u32);

/// A link that destroys its source with its target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.tied")]
#[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
pub struct Tied;

/// The types of the tests.
pub static REWIND: t3dd_ecs::ComponentSet =
    component_set!(rewind: Speed, Load, Tag, Badge, Flag, Raw, Tied);

/// The cursor of a family, in a resource of its module, predicted as the family is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "rewind.family_cursor")]
#[resource(predicted)]
pub struct FamilyCursor(pub u64);

/// The entity an exclusive system of the tests destroys, when one is named.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "rewind.doomed")]
pub struct Doomed(pub Option<EntityHandle>);

/// The resources of the tests.
pub static REWIND_RESOURCES: ResourceSet = ResourceSet {
    module: "rewind",
    resources: &[FamilyCursor::DECL, Doomed::DECL],
    events: &[],
};

/// Destroys at once the entity named by `Doomed`: an exclusive system predicted, which says
/// what the entities it destroys carry.
#[system(
    module = "rewind",
    exclusive,
    predicted,
    touches(Speed),
    destroys_with(Speed)
)]
pub fn cull(world: &mut World) -> Result<(), EcsError> {
    let doomed = world.resource::<Doomed>()?.0;
    if let Some(entity) = doomed {
        world.destroy_now(entity)?;
    }
    Ok(())
}

/// Makes a wave of 1 000 entities of a speed by a batch `World`: an exclusive system predicted.
#[system(module = "rewind", exclusive, predicted, touches(Speed))]
pub fn wave(world: &mut World) -> Result<(), EcsError> {
    apply_batch(world, BatchOrigin::World, 1_000)
}

/// A world of the types of the tests, and of the module `spatial`.
pub fn rewind_world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&REWIND);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&REWIND_RESOURCES);
    t3dd_ecs::test_support::test_world(types)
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
    /// A destruction at once, by an exclusive system predicted (`cull`).
    Immediate,
    /// The command `entity.destroy` of the boundary, through the registry.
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
        Path::Immediate => {
            world.insert_resource(Doomed(Some(entity)))?;
            step_by_system(world, tick, &CULL)?;
            world.insert_resource(Doomed(None))?;
            Ok(())
        }
        Path::Command => {
            let args = format!(r#"{{"entities":["{entity}"]}}"#);
            let envelope = crate::commands::call_by_the_registry(world, "entity.destroy", &args)?;
            if envelope.status != t3dd_command::Status::Done {
                return Err(format!("entity.destroy: {:?}", envelope.error).into());
            }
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
