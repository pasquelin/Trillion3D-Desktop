//! The bodies of the commands that write the world: at node 1 of the boundary, on the world
//! itself, one after the other, out of a step. Each says in its result what it replaced, so
//! that calling it again with that puts the world back (docs/design/ecs.md amendment 32).

use t3dd_command::{CommandError, Registry, published};
use t3dd_math::{Affine, Vec3, Vec3A, WorldPosition};
use t3dd_reflect::value_as;

use crate::commands::forms::{
    EntityDestroyArgs, EntityDestroyResult, RandomSetArgs, RandomSetResult, RelationArgs,
    RelationResult, SetParentArgs, SetParentResult, SwitchArgs, SwitchResult, TypesReloadResult,
};
use crate::commands::observe::{children_of, destroyed_and_detached, rank_of};
use crate::commands::reach::{entity_of, entity_text, invalid, refused, type_of};
use crate::commands::reads::Side;
use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::identity::WorldSeed;
use crate::registry::decl::RelationTargets;
use crate::registry::error::EcsError;
use crate::registry::frozen::TypeRegistry;
use crate::spatial::{ChildPlace, GlobalPlacement, Placement};

/// `entity.destroy`: the children it detaches keep their place in the world, then every
/// entity goes, in the order given, trees depth first.
pub(crate) fn entity_destroy(
    world: &mut World,
    args: &EntityDestroyArgs,
) -> Result<EntityDestroyResult, CommandError> {
    let (destroyed, detached) = destroyed_and_detached(&world.cells, args)?;
    for &child in &detached {
        detach_keeping_place(world, child)?;
    }
    let mut gone = Vec::with_capacity(destroyed.len());
    for entity in destroyed {
        // An entity a cascade of links took already is gone with it.
        if world.contains(entity) {
            world.destroy_now(entity).map_err(refused)?;
            gone.push(entity_text(entity));
        }
    }
    Ok(EntityDestroyResult {
        destroyed: gone,
        detached: detached.into_iter().map(entity_text).collect(),
    })
}

/// Takes `child` out of its parent, its placement set to its place in the world.
fn detach_keeping_place(world: &mut World, child: EntityHandle) -> Result<(), CommandError> {
    let local = local_keeping_place(world, child, None)?;
    world
        .set_parent_now(child, None, ChildPlace::Last)
        .map_err(refused)?;
    if let Some((local, _)) = local {
        world.insert_now(child, local).map_err(refused)?;
    }
    Ok(())
}

/// The global placement of `entity`, when it has one.
fn global_of(world: &World, entity: EntityHandle) -> Result<Option<GlobalPlacement>, CommandError> {
    let Some(key) = world.types().key_of::<GlobalPlacement>() else {
        return Ok(None);
    };
    match world.read_reflected(entity, key) {
        Ok(value) => Ok(value_as::<GlobalPlacement>(&*value).copied()),
        Err(EcsError::NoComponent) => Ok(None),
        Err(error) => Err(refused(error)),
    }
}

/// The placement local to `parent` (to the world for none) that keeps `child` where it is in
/// the world, and whether only near (the parent shears it: the nearest rotation and scale);
/// `None` when `child` has no place in the world. A parent whose linear part cannot be
/// inverted (a scale of zero) cannot hold it: refused.
fn local_keeping_place(
    world: &World,
    child: EntityHandle,
    parent: Option<EntityHandle>,
) -> Result<Option<(Placement, bool)>, CommandError> {
    let Some(global) = global_of(world, child)? else {
        return Ok(None);
    };
    let tolerance = world.spatial_rules().map_err(refused)?.shear_tolerance;
    let parent_global = match parent {
        Some(parent) => global_of(world, parent)?,
        None => None,
    };
    let (linear, position) = match parent_global {
        Some(frame) => {
            let inverse = Affine::from_mat3_translation(frame.linear, Vec3::ZERO)
                .try_inverse()
                .ok_or_else(|| {
                    invalid("the new parent is scaled to nothing: a child cannot keep its place under it")
                })?;
            let [x, y, z] = global.position.relative_to(frame.position).to_array();
            let [x, y, z] = inverse
                .transform_vector(Vec3A::new(x, y, z))
                .store()
                .to_array();
            (
                inverse.linear().mul_mat3(global.linear),
                WorldPosition::from_array([f64::from(x), f64::from(y), f64::from(z)]),
            )
        }
        None => (global.linear, global.position),
    };
    let parts = linear.to_scale_rotation(tolerance);
    Ok(Some((
        Placement {
            position,
            rotation: parts.rotation,
            scale: parts.scale,
        },
        parts.sheared,
    )))
}

/// The place among the children of `parent` at rank `position` (the last when none or past the
/// last), `child` left out.
fn place_at(
    world: &World,
    parent: EntityHandle,
    child: EntityHandle,
    position: Option<u32>,
) -> Result<ChildPlace, CommandError> {
    let siblings = children_of(&world.cells, parent, child)?;
    let rank = position.map_or(usize::MAX, |rank| {
        usize::try_from(rank).unwrap_or(usize::MAX)
    });
    Ok(match siblings.get(rank) {
        Some(_) if rank == 0 => ChildPlace::First,
        Some(&next) => ChildPlace::Before(next),
        None => ChildPlace::Last,
    })
}

/// `entity.set_parent`.
pub(crate) fn entity_set_parent(
    world: &mut World,
    args: &SetParentArgs,
) -> Result<SetParentResult, CommandError> {
    let child = entity_of(&world.cells, &args.entity)?;
    let parent = args
        .parent
        .as_deref()
        .map(|parent| entity_of(&world.cells, parent))
        .transpose()?;
    let parent_before = world.cells.parent_of(child).map_err(refused)?;
    let position_before = rank_of(&world.cells, child)?;
    let place = match parent {
        Some(parent) => place_at(world, parent, child, args.position)?,
        None => ChildPlace::Last,
    };
    let local = if args.keep_global {
        local_keeping_place(world, child, parent)?
    } else {
        None
    };
    world
        .set_parent_now(child, parent, place)
        .map_err(refused)?;
    let mut sheared = false;
    if let Some((local, near)) = local {
        world.insert_now(child, local).map_err(refused)?;
        sheared = near;
    }
    let position = rank_of(&world.cells, child)?;
    Ok(SetParentResult {
        parent: parent.map(entity_text),
        position,
        parent_before: parent_before.map(entity_text),
        position_before,
        changed: parent != parent_before || position != position_before,
        sheared,
    })
}

/// The type of link `args` names, its source and its target.
fn pair_of(
    world: &World,
    args: &RelationArgs,
) -> Result<(crate::registry::ComponentKey, EntityHandle, EntityHandle), CommandError> {
    let key = type_of(&world.cells, &args.r#type)?;
    if world.types().decl(key).map_err(refused)?.relation.is_none() {
        return Err(refused(EcsError::NotRelation));
    }
    Ok((
        key,
        entity_of(&world.cells, &args.source)?,
        entity_of(&world.cells, &args.target)?,
    ))
}

/// `entity.relation.add`: the pair made with the starting value of its payload.
pub(crate) fn relation_add(
    world: &mut World,
    args: &RelationArgs,
) -> Result<RelationResult, CommandError> {
    let (key, source, target) = pair_of(world, args)?;
    let decl = world.types().decl(key).map_err(refused)?;
    let one_target = decl
        .relation
        .is_some_and(|link| link.targets == RelationTargets::One);
    let made = decl
        .desc
        .default_value
        .ok_or_else(|| refused(EcsError::NotCopyable))?;
    let mut targets = Vec::new();
    world
        .cells
        .pairs_of(key, source, Side::Source, &mut |other| targets.push(other))
        .map_err(refused)?;
    if targets.contains(&target) {
        return Ok(RelationResult::default());
    }
    let replaced = if one_target {
        targets.first().copied()
    } else {
        None
    };
    world
        .relate_now(key, source, target, &*made())
        .map_err(refused)?;
    Ok(RelationResult {
        changed: true,
        replaced_target: replaced.map(entity_text),
    })
}

/// `entity.relation.remove`.
pub(crate) fn relation_remove(
    world: &mut World,
    args: &RelationArgs,
) -> Result<RelationResult, CommandError> {
    let (key, source, target) = pair_of(world, args)?;
    Ok(RelationResult {
        changed: world.unrelate_now(key, source, target).map_err(refused)?,
        replaced_target: None,
    })
}

/// `component.enable` (`on`) and `component.disable`.
pub(crate) fn switch(
    world: &mut World,
    args: &SwitchArgs,
    on: bool,
) -> Result<SwitchResult, CommandError> {
    let entity = entity_of(&world.cells, &args.entity)?;
    let key = type_of(&world.cells, &args.r#type)?;
    let changed = world.set_enabled_now(entity, key, on).map_err(refused)?;
    Ok(SwitchResult {
        switched: u32::from(changed),
    })
}

/// The seed `text` gives, 128 bits in hexadecimal.
pub(crate) fn seed_of(text: &str) -> Result<WorldSeed, CommandError> {
    let bits = u128::from_str_radix(text, 16)
        .map_err(|_| invalid("a seed is 128 bits in hexadecimal, at most 32 digits"))?;
    // The halves of 128 bits: each cast keeps its 64 bits.
    Ok(WorldSeed([bits as u64, (bits >> u64::BITS) as u64]))
}

/// The text of `seed`, as `world.random.set` reads it back.
pub(crate) fn seed_text(seed: WorldSeed) -> String {
    format!("{:x}", seed.bits())
}

/// `world.random.set`.
pub(crate) fn random_set(
    world: &mut World,
    args: &RandomSetArgs,
) -> Result<RandomSetResult, CommandError> {
    let seed = seed_of(&args.seed)?;
    let before = world.cells.seed_now();
    world.set_world_seed(seed).map_err(refused)?;
    Ok(RandomSetResult {
        seed: seed_text(seed),
        seed_before: before.map(seed_text).unwrap_or_default(),
    })
}

/// The types the modules of the host declared, which the host publishes with the registry of
/// the commands: what a reload freezes again.
pub(crate) fn declared_types(registry: &Registry) -> Result<&TypeRegistry, CommandError> {
    published::<TypeRegistry>(registry).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_base::message!("this host publishes no declarations of types to freeze again"; hint_command = "module.list"),
        )
    })
}

/// `world.types.reload`.
pub(crate) fn types_reload(
    world: &mut World,
    declared: &TypeRegistry,
) -> Result<TypesReloadResult, CommandError> {
    let frozen = declared.freeze().map_err(refused)?;
    let report = world.rekey(&frozen).map_err(refused)?;
    Ok(TypesReloadResult {
        rekeyed: report.archetypes > 0 || report.types_kept > 0,
        types: report.types_kept.saturating_add(report.types_added),
        archetypes: report.archetypes,
        log_records: report.log_records,
    })
}
