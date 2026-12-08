//! The bodies of the commands that write the world: at node 1 of the boundary, on the world
//! itself, one after the other, out of a step. Each checks everything before its first write,
//! so that a refusal leaves the world as it was, and says in its result what it replaced, so
//! that calling it again with that puts the world back (docs/design/ecs.md amendment 32).

use t3dd_command::{CommandError, Registry, published};
use t3dd_math::{Affine, Vec3A, WorldPosition};

use crate::commands::forms::{
    EntityDestroyArgs, EntityDestroyResult, RandomSetArgs, RandomSetResult, RelationArgs,
    RelationResult, SetParentArgs, SetParentResult, SwitchArgs, SwitchResult, TypesReloadResult,
};
use crate::commands::observe::{
    chain_place, destruction, link_state, pair_of, parent_move, payload_of,
};
use crate::commands::reach::{entity_of, entity_text, invalid, refused, type_of};
use crate::entity::EntityHandle;
use crate::entity::world::{World, WorldCells};
use crate::identity::WorldSeed;
use crate::registry::frozen::TypeRegistry;
use crate::spatial::{ChildPlace, GlobalPlacement, Placement};

/// `entity.destroy`: everything decided and checked first (`destruction`), then the children
/// detached, each given its place in the world, then the entities destroyed, deepest first. The
/// result counts what went, those a link took with them included, and lists at most `limit` of
/// each.
pub(crate) fn entity_destroy(
    world: &mut World,
    args: &EntityDestroyArgs,
    limit: usize,
) -> Result<EntityDestroyResult, CommandError> {
    let decided = destruction(&world.cells, args)?;
    let mut places = Vec::with_capacity(decided.detached.len());
    if !decided.detached.is_empty() {
        let tolerance = world.spatial_rules().map_err(refused)?.shear_tolerance;
        for &(child, parent) in &decided.detached {
            places.push(match world.cells.placement_of(child).map_err(refused)? {
                Some(local) => {
                    let global = match parent {
                        Some(frame) => frame.then_local(&local),
                        None => GlobalPlacement::of_root(&local),
                    };
                    Some(placement_keeping(global, None, tolerance).0)
                }
                None => None,
            });
        }
    }
    for (&(child, _), place) in decided.detached.iter().zip(places) {
        world
            .set_parent_now(child, None, ChildPlace::Last)
            .map_err(refused)?;
        if let Some(local) = place {
            world.insert_now(child, local).map_err(refused)?;
        }
    }
    let live = |world: &World| -> Result<u32, CommandError> {
        Ok(world.cells.entities().map_err(refused)?.live())
    };
    let before = live(world)?;
    let mut gone = Vec::new();
    for &entity in &decided.destroyed {
        // An entity a cascade of links took already is gone with it.
        if world.contains(entity) {
            world.destroy_now(entity).map_err(refused)?;
            if gone.len() < limit {
                gone.push(entity_text(entity));
            }
        }
    }
    let count = u64::from(before.saturating_sub(live(world)?));
    let detached_count = u64::try_from(decided.detached.len()).unwrap_or(u64::MAX);
    Ok(EntityDestroyResult {
        destroyed_count: count,
        more: u64::try_from(gone.len()).unwrap_or(u64::MAX) < count
            || decided.detached.len() > limit,
        destroyed: gone,
        detached_count,
        detached: decided
            .detached
            .iter()
            .take(limit)
            .map(|&(child, _)| entity_text(child))
            .collect(),
    })
}

/// The placement local to the parent of frame `frame` (its place in the world and the inverse
/// of its linear part; the world for none) that puts a child at `global` in the world, and
/// whether only near (the parent shears it: the nearest rotation and scale).
fn placement_keeping(
    global: GlobalPlacement,
    frame: Option<(GlobalPlacement, Affine)>,
    tolerance: f64,
) -> (Placement, bool) {
    let (linear, position) = match frame {
        Some((frame, inverse)) => {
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
    (
        Placement {
            position,
            rotation: parts.rotation,
            scale: parts.scale,
        },
        parts.sheared,
    )
}

/// The placement local to the parent of frame `frame` (its place in the world and the inverse
/// of its linear part, `ParentMove::frame`; the world for none) that keeps `child` where it is
/// in the world, and whether only near (the parent shears it: the nearest rotation and scale);
/// `None` when `child` has no placement of its own. Its place comes from its chain of
/// placements: right after a creation too, before the first propagation.
fn local_keeping_place(
    cells: &WorldCells,
    child: EntityHandle,
    frame: Option<(GlobalPlacement, Affine)>,
    tolerance: f64,
) -> Result<Option<(Placement, bool)>, CommandError> {
    if cells.placement_of(child).map_err(refused)?.is_none() {
        return Ok(None);
    }
    let Some(global) = chain_place(cells, child)? else {
        return Ok(None);
    };
    Ok(Some(placement_keeping(global, frame, tolerance)))
}

/// `entity.set_parent`: decided and checked first; a child at its own place already changes
/// nothing and writes nothing.
pub(crate) fn entity_set_parent(
    world: &mut World,
    args: &SetParentArgs,
) -> Result<SetParentResult, CommandError> {
    let decided = parent_move(&world.cells, args)?;
    let result = |changed: bool, sheared: bool| SetParentResult {
        parent: decided.parent.map(entity_text),
        position: decided.position,
        parent_before: decided.parent_before.map(entity_text),
        position_before: decided.position_before,
        changed,
        sheared,
    };
    if decided.unchanged {
        return Ok(result(false, false));
    }
    let local = if args.keep_global {
        let tolerance = world.spatial_rules().map_err(refused)?.shear_tolerance;
        local_keeping_place(&world.cells, decided.child, decided.frame, tolerance)?
    } else {
        None
    };
    world
        .set_parent_now(decided.child, decided.parent, decided.place)
        .map_err(refused)?;
    let mut sheared = false;
    if let Some((local, near)) = local {
        world.insert_now(decided.child, local).map_err(refused)?;
        sheared = near;
    }
    Ok(result(true, sheared))
}

/// `entity.relation.add`: the pair made with the starting value of its payload.
pub(crate) fn relation_add(
    world: &mut World,
    args: &RelationArgs,
) -> Result<RelationResult, CommandError> {
    let (key, link, source, target) = pair_of(&world.cells, args)?;
    let made = payload_of(&world.cells, key)?;
    let (linked, replaced) = link_state(&world.cells, key, link, source, target)?;
    if linked {
        return Ok(RelationResult::default());
    }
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
    let (key, _, source, target) = pair_of(&world.cells, args)?;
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
    let before = world.cells.seed_now().map_err(refused)?;
    world.set_world_seed(seed).map_err(refused)?;
    Ok(RandomSetResult {
        seed: seed_text(seed),
        seed_before: seed_text(before),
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

/// `world.types.reload`: a freeze of the declarations that gives every type of the world its
/// key again, with the same declaration, changes nothing and renumbers nothing.
pub(crate) fn types_reload(
    world: &mut World,
    declared: &TypeRegistry,
) -> Result<TypesReloadResult, CommandError> {
    let frozen = declared.freeze().map_err(refused)?;
    // A freeze in which every type keeps its key, none added, none forgotten, and no
    // declaration refused: nothing to renumber. Any other goes to `rekey`, which renumbers or
    // refuses (a declaration changed at the same shape: `DeclarationChanged`).
    if world
        .types()
        .key_map_to(&frozen)
        .is_ok_and(|map| map.is_identity())
    {
        return Ok(TypesReloadResult {
            rekeyed: false,
            types: u32::try_from(world.types().len()).unwrap_or(u32::MAX),
            archetypes: 0,
            log_records: 0,
        });
    }
    let report = world.rekey(&frozen).map_err(refused)?;
    Ok(TypesReloadResult {
        rekeyed: true,
        types: report.types_kept.saturating_add(report.types_added),
        archetypes: report.archetypes,
        log_records: report.log_records,
    })
}
