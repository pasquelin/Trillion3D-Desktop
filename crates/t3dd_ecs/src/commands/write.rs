//! The bodies of the commands that write the world: at node 1 of the boundary, on the world
//! itself, one after the other, out of a step. Each checks everything it can refuse before its
//! first write, so that a refusal leaves the world as it was, and says in its result what it
//! replaced, so that calling it again with that puts the world back (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 32).

use std::borrow::Cow;

use t3dd_command::grammar::cited_below;
use t3dd_command::{CommandError, InvocationId, Registry, published};
use t3dd_math::{Affine, Vec3A, WorldPosition};

use crate::commands::forms::{
    EntityDestroyArgs, EntityDestroyResult, RandomSetArgs, RandomSetResult, RelationAddArgs,
    RelationArgs, RelationResult, SetParentArgs, SetParentResult, SwitchArgs, SwitchResult,
    TypesReloadResult,
};
use crate::commands::observe::{
    LinkState, chain_place, destruction, link_made, link_state, pair_of, parent_move,
};
use crate::commands::reach::{entity_of, entity_text, invalid, refused, type_of};
use crate::entity::EntityHandle;
use crate::entity::world::{World, WorldCells};
use crate::identity::WorldSeed;
use crate::registry::frozen::{FrozenTypes, TypeRegistry};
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
        // The place of a parent, read once for its children, which lie side by side.
        let mut parent_place: Option<(EntityHandle, Option<GlobalPlacement>)> = None;
        for &(child, parent) in &decided.detached {
            let frame = match parent_place {
                Some((held, frame)) if held == parent => frame,
                _ => {
                    let frame = chain_place(&world.cells, parent)?;
                    parent_place = Some((parent, frame));
                    frame
                }
            };
            places.push(match world.cells.placement_of(child).map_err(refused)? {
                Some(local) => {
                    let global = match frame {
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

/// `entity.relation.add`: the pair made with the payload given, or with the starting value of
/// its type; a pair made already takes the payload given, and is left as it is without one.
pub(crate) fn relation_add(
    world: &mut World,
    args: &RelationAddArgs,
) -> Result<RelationResult, CommandError> {
    let decided = link_made(&world.cells, args)?;
    let LinkState { held, replaced } = decided.state;
    let Some(made) = decided.payload else {
        return Ok(RelationResult {
            payload: held,
            ..RelationResult::default()
        });
    };
    let (key, source, target) = (decided.key, decided.source, decided.target);
    world
        .relate_now(key, source, target, &*made)
        .map_err(refused)?;
    let now = link_state(&world.cells, key, decided.link, source, target)?.held;
    let (replaced_target, replaced_payload) = replaced.unzip();
    Ok(RelationResult {
        changed: true,
        replaced_target: replaced_target.map(entity_text),
        payload: now,
        payload_before: held.or(replaced_payload),
    })
}

/// `entity.relation.remove`.
pub(crate) fn relation_remove(
    world: &mut World,
    args: &RelationArgs,
) -> Result<RelationResult, CommandError> {
    let (key, link, source, target) =
        pair_of(&world.cells, &args.r#type, &args.source, &args.target)?;
    let payload_before = link_state(&world.cells, key, link, source, target)?.held;
    Ok(RelationResult {
        changed: world.unrelate_now(key, source, target).map_err(refused)?,
        payload_before,
        ..RelationResult::default()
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

/// The freeze a reload gives the world: the one the host publishes with its declarations,
/// made once out of the frame, when it publishes one, borrowed; else the declarations frozen
/// now.
pub(crate) fn declared_freeze(registry: &Registry) -> Result<Cow<'_, FrozenTypes>, CommandError> {
    if let Some(frozen) = published::<FrozenTypes>(registry) {
        return Ok(Cow::Borrowed(frozen));
    }
    let frozen = declared_types(registry)?.freeze().map_err(refused)?;
    Ok(Cow::Owned(frozen))
}

/// The types the modules of the host declared, which the host publishes with the registry of
/// the commands: what a reload freezes again.
pub(crate) fn declared_types(registry: &Registry) -> Result<&TypeRegistry, CommandError> {
    published::<TypeRegistry>(registry).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_base::message!("this host publishes no declarations of types to freeze again"; hint_command = cited_below::MODULE_LIST),
        )
    })
}

/// `world.types.reload`: a freeze that holds, rank by rank, the very declarations of the world
/// changes nothing and renumbers nothing. A world that carries the mark of a running pair
/// refuses it (`world.pair_running`). One whose storage a graph holds (a running host) keeps the
/// asking of the call `invocation` (`World::ask_rekey`) for the point of service of its track,
/// which gives the new keys out of the frame (`World::prepare_rekey`, `World::apply_rekey`): the
/// result then says `scheduled`, the outcome is kept and said by `world.types_reloaded`
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 10 (c), precision 79 point 4).
pub(crate) fn types_reload(
    world: &mut World,
    frozen: &FrozenTypes,
    invocation: InvocationId,
) -> Result<TypesReloadResult, CommandError> {
    // The same declarations and descriptions at every rank, none added, none forgotten: every
    // key and everything a type says are the world's already, nothing to renumber. Any other
    // freeze goes to `rekey`, which renumbers (a type renamed, a range changed) or refuses (a
    // declaration changed at the same shape: `DeclarationChanged`).
    if world.types().same_declarations(frozen) {
        return Ok(TypesReloadResult {
            rekeyed: false,
            types: t3dd_base::saturated_u32(world.types().len()),
            ..TypesReloadResult::default()
        });
    }
    if world.pair_running() {
        return Err(refused(crate::EcsError::PairRunning));
    }
    if world.storage_held() {
        world.ask_rekey(invocation.number()).map_err(refused)?;
        return Ok(TypesReloadResult {
            scheduled: true,
            types: t3dd_base::saturated_u32(world.types().len()),
            ..TypesReloadResult::default()
        });
    }
    let report = world.rekey(frozen).map_err(refused)?;
    Ok(TypesReloadResult {
        rekeyed: true,
        types: report.types_kept.saturating_add(report.types_added),
        archetypes: report.archetypes,
        log_records: report.log_records,
        scheduled: false,
    })
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_reflect::{FieldDesc, NumericRange, Reflect, Reflected, TypeDesc};

    use crate::registry::decl::{Component, ComponentDecl, ComponentSet};
    use crate::registry::frozen::TypeRegistry;
    use crate::resource::{Resource, ResourceDecl, ResourceSet};

    use crate::ReflectedValues;

    /// The reload of `world` to `frozen` by a call of the tests.
    fn reload(
        world: &mut crate::World,
        frozen: &crate::FrozenTypes,
    ) -> Result<super::TypesReloadResult, t3dd_command::CommandError> {
        super::types_reload(world, frozen, t3dd_command::InvocationId::NONE)
    }

    /// A count of life.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "test.health")]
    struct Health(u32);

    /// A gauge, its level bounded.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "test.gauge")]
    struct Gauge {
        #[reflect(range(0..=100))]
        level: u32,
    }

    /// The module of the tests, its gauge as written.
    static GAUGED: ComponentSet = ComponentSet {
        module: "test",
        components: &[Gauge::DECL],
    };

    /// The field of the gauge, its range widened: the same shape, another description.
    static WIDER_FIELDS: [FieldDesc; 1] = [FieldDesc {
        range: Some(NumericRange::Unsigned { min: 0, max: 200 }),
        ..<Gauge as Reflected>::TYPE_DESC.fields[0]
    }];

    /// The gauge, its range widened.
    static WIDER_DESC: TypeDesc = TypeDesc {
        fields: &WIDER_FIELDS,
        ..*<Gauge as Reflected>::TYPE_DESC
    };

    /// The declaration of the gauge widened.
    static WIDER_DECL: ComponentDecl = Gauge::DECL.described_as(&WIDER_DESC);

    /// The module of the tests, its gauge widened.
    static WIDER: ComponentSet = ComponentSet {
        module: "test",
        components: &[&WIDER_DECL],
    };

    /// A range changed at the same name and the same shape is no reload of nothing: the world
    /// takes the new freeze, and its description says the new range.
    #[test]
    fn a_range_changed_is_a_reload_of_something() -> Outcome {
        let mut before = TypeRegistry::new();
        before.declare(&GAUGED);
        let mut world = crate::test_support::test_world(before)?;
        world.create_now(&mut ReflectedValues(&[(Gauge::DECL, &Gauge { level: 50 })]))?;
        let mut after = TypeRegistry::new();
        after.declare(&WIDER);
        let reloaded = reload(&mut world, &after.freeze()?)?;
        assert!(
            reloaded.rekeyed,
            "never `rekeyed: false` for a range changed"
        );
        let key = world.types().type_by_name("test.gauge")?;
        let described = crate::commands::observe::component_describe(&world.cells, key)
            .map_err(|refused| refused.to_string())?;
        assert_eq!(described.fields[0].range, "0..=200");
        Ok(())
    }

    /// The module of the tests, its type under its first name.
    static NAMED: ComponentSet = ComponentSet {
        module: "test",
        components: &[Health::DECL],
    };

    /// The same type of Rust, renamed `test.hp`, its first name kept as a former one: the same
    /// rank, the same shape, the same declaration.
    static RENAMED_DESC: TypeDesc = TypeDesc {
        stable_name: "test.hp",
        aliases: &["test.health"],
        ..*<Health as Reflected>::TYPE_DESC
    };

    /// The declaration of the type renamed.
    static RENAMED_DECL: ComponentDecl = Health::DECL.described_as(&RENAMED_DESC);

    /// The module of the tests, its type renamed.
    static RENAMED: ComponentSet = ComponentSet {
        module: "test",
        components: &[&RENAMED_DECL],
    };

    /// A type renamed keeps its rank and its declaration: the key map of the new freeze is the
    /// identity, yet the world takes the new freeze, and knows the new name.
    #[test]
    fn a_type_renamed_is_a_reload_of_something() -> Outcome {
        let mut before = TypeRegistry::new();
        before.declare(&NAMED);
        let mut world = crate::test_support::test_world(before)?;
        world.create_now(&mut ReflectedValues(&[(Health::DECL, &Health(3))]))?;
        let mut after = TypeRegistry::new();
        after.declare(&RENAMED);
        let reloaded = reload(&mut world, &after.freeze()?)?;
        assert!(
            reloaded.rekeyed,
            "never `rekeyed: false` for a type renamed"
        );
        let key = world.types().type_by_name("test.hp")?;
        assert_eq!(world.types().name_of(key), "test.hp");
        // The same declarations once more: nothing to change now.
        assert!(!reload(&mut world, &after.freeze()?)?.rekeyed);
        Ok(())
    }

    /// A level of the tests, placed as a resource.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, crate::Resource)]
    #[reflect(name = "test.tank")]
    struct Tank(u32);

    /// The module of the tests, its resource under its first name.
    static TANKS: ResourceSet = ResourceSet {
        module: "test",
        resources: &[Tank::DECL],
        events: &[],
    };

    /// The same type of Rust renamed `test.cistern`, its first name kept as a former one.
    static CISTERN_DESC: TypeDesc = TypeDesc {
        stable_name: "test.cistern",
        aliases: &["test.tank"],
        ..*<Tank as Reflected>::TYPE_DESC
    };

    /// The same type of Rust renamed `test.vat`, its first name lost.
    static VAT_DESC: TypeDesc = TypeDesc {
        stable_name: "test.vat",
        aliases: &[],
        ..*<Tank as Reflected>::TYPE_DESC
    };

    /// The declaration of the resource renamed, its first name kept.
    static CISTERN: ResourceDecl = ResourceDecl::opaque::<Tank>(&CISTERN_DESC);

    /// The declaration of the resource renamed, its first name lost.
    static VAT: ResourceDecl = ResourceDecl::opaque::<Tank>(&VAT_DESC);

    /// The module of the tests, its resource renamed under its first name kept.
    static CISTERNS: ResourceSet = ResourceSet {
        module: "test",
        resources: &[&CISTERN],
        events: &[],
    };

    /// The module of the tests, its resource renamed without its first name.
    static VATS: ResourceSet = ResourceSet {
        module: "test",
        resources: &[&VAT],
        events: &[],
    };

    /// The types of `set`, frozen.
    fn tanks(set: &'static ResourceSet) -> Result<crate::FrozenTypes, crate::EcsError> {
        let mut types = TypeRegistry::new();
        types.declare_resources(set);
        types.freeze()
    }

    /// A resource is judged forgotten by its names, as the reload finds it, never by its type of
    /// Rust: renamed under its first name kept, the dry run and the reload keep it; renamed
    /// without it, both refuse the resource placed. Fault caught: a dry run that judged the
    /// resources by their type of Rust, saying « types kept » where the reload refuses.
    #[test]
    fn a_resource_renamed_is_judged_by_its_names() -> Outcome {
        let mut world = crate::World::new(&tanks(&TANKS)?, &crate::test_support::test_rules())?;
        world.insert_resource(Tank(4))?;
        let lost = tanks(&VATS)?;
        let gone = crate::entity::world::ReloadOutlook::Refused {
            ty: Some("test.tank"),
            reason: crate::RekeyRefusal::TypeGone,
        };
        assert_eq!(world.cells.reload_outlook(&lost)?, gone);
        assert!(reload(&mut world, &lost).is_err());
        let kept = tanks(&CISTERNS)?;
        assert!(matches!(
            world.cells.reload_outlook(&kept)?,
            crate::entity::world::ReloadOutlook::Rekeys { .. }
        ));
        assert!(reload(&mut world, &kept)?.rekeyed);
        assert_eq!(*world.resource::<Tank>()?, Tank(4), "the resource kept");
        Ok(())
    }

    /// The module of the tests, its two types.
    static BOTH: ComponentSet = ComponentSet {
        module: "test",
        components: &[Health::DECL, Gauge::DECL],
    };

    /// `test.health`, claiming `test.gauge` as a former name.
    static CLAIMING_DESC: TypeDesc = TypeDesc {
        aliases: &["test.gauge"],
        ..*<Health as Reflected>::TYPE_DESC
    };

    /// The declaration of `test.health` that claims the name of the gauge.
    static CLAIMING_DECL: ComponentDecl = Health::DECL.described_as(&CLAIMING_DESC);

    /// The module of the tests, its gauge gone, its health claiming its name.
    static CLAIMING: ComponentSet = ComponentSet {
        module: "test",
        components: &[&CLAIMING_DECL],
    };

    /// A new type that takes the former name of another type of the world, while it keeps its
    /// own: the reload gives it to the type of its own name, and the other is forgotten. The dry
    /// run judges the same way, the gauge held refused by both. Fault caught: a dry run that
    /// found the gauge by the former name, saying « types kept » (or comparing it with the
    /// health) where the reload refuses it.
    #[test]
    fn a_former_name_taken_by_a_type_kept_forgets_the_other() -> Outcome {
        let mut before = TypeRegistry::new();
        before.declare(&BOTH);
        let mut world = crate::test_support::test_world(before)?;
        world.create_now(&mut ReflectedValues(&[(Gauge::DECL, &Gauge { level: 1 })]))?;
        let mut after = TypeRegistry::new();
        after.declare(&CLAIMING);
        let claiming = after.freeze()?;
        let gone = crate::entity::world::ReloadOutlook::Refused {
            ty: Some("test.gauge"),
            reason: crate::RekeyRefusal::TypeGone,
        };
        assert_eq!(world.cells.reload_outlook(&claiming)?, gone);
        assert_eq!(
            world.rekey(&claiming),
            Err(crate::EcsError::RekeyRefused {
                ty: Some("test.gauge"),
                reason: crate::RekeyRefusal::TypeGone,
            })
        );
        Ok(())
    }
}
