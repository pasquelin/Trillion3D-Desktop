//! The tests of the lot ecs-L7c of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md` (precisions 27, 29 and 31): the
//! placement in every world; `Placement` switched off at birth, with its companion; the link
//! to a parent recorded at each replacement, which moves the subtree; the jump read as the
//! declaration says; the setting of the passes taken at a reload; the rules of `ecs.spatial.*`
//! taken from the copies of the settings.

#[path = "common/passes_refused.rs"]
mod passes_refused;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use t3dd_base::{HostKind, HostProfile, TrackId};
use t3dd_ecs::query::{QueryState, With};
use t3dd_ecs::settings::EcsSpatialSettings;
use t3dd_ecs::spatial::{ChildPlace, GlobalPlacement, PROPAGATE, ParentLink, Placement};
use t3dd_ecs::test_support::{placement_from_root, test_rules, type_key};
use t3dd_ecs::{
    AppliedFrom, Component, ComponentSet, DeferredWriter, EcsError, EntityHandle, Query,
    ReflectedValues, SameBits, StructureKind, StructureObserver, StructureRecord, TestWorld,
    TypeRegistry, World, component_set, system,
};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::{project_swap, registry_of_sets};
use t3dd_settings::{
    FactSet, PublishTarget, SettingValue, SettingsBatch, SettingsBuilder, VersionOut,
};

use passes_refused::assert_passes_refused;
use t3dd_base::test_support::Outcome;

/// A placement at `x` on the first axis, turned by `turn` radians.
fn at(x: f64, turn: f32) -> Placement {
    Placement {
        position: WorldPosition::from_array([x, 1.0, -2.0]),
        rotation: Quat::from_axis_angle(Vec3::new(0.3, 0.8, 0.5).normalize(), turn),
        scale: Vec3::new(1.0, 1.5, 0.5),
    }
}

/// An entity placed `local`, under `parent` if any: its global placement comes with it.
fn spawn(
    world: &mut World,
    local: Placement,
    parent: Option<EntityHandle>,
) -> Result<EntityHandle, EcsError> {
    match parent {
        Some(parent) => world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &local),
            (ParentLink::DECL, &ParentLink { parent }),
        ])),
        None => world.create_now(&mut ReflectedValues(&[(Placement::DECL, &local)])),
    }
}

/// The component `T` of `entity`.
fn read<T: Component + Copy>(world: &mut World, entity: EntityHandle) -> Result<T, EcsError> {
    let mut state = QueryState::<&T>::new(world.types())?;
    Ok(*world
        .query(&mut state, t3dd_ecs::change::WorldVersion(0))?
        .get(entity)?)
}

/// Every entity of `entities` holds the global placement of the recursive computation, to the
/// bit.
fn all_exact(world: &mut World, entities: &[EntityHandle]) -> Outcome {
    for &entity in entities {
        let held = read::<GlobalPlacement>(world, entity)?;
        assert!(
            held.same_bits(&placement_from_root(world, entity)?),
            "{entity:?}"
        );
    }
    Ok(())
}

/// A world of no module of its own, and of `components`.
fn world_of(components: &[&'static ComponentSet]) -> Result<TestWorld, EcsError> {
    TestWorld::new(components, &[], &test_rules())
}

/// A registry of no module freezes the types of the placement, and every world made of them
/// keeps its hierarchy: a parent given, the table follows, the propagation computes the place
/// of each node (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 6).
#[test]
fn every_world_keeps_its_hierarchy() -> Outcome {
    let types = TypeRegistry::new().freeze()?;
    assert!(types.key_of::<Placement>().is_some());
    assert!(types.key_of::<ParentLink>().is_some());
    let mut world = world_of(&[])?;
    let root = spawn(&mut world, at(1.0, 0.1), None)?;
    let child = spawn(&mut world, at(2.0, 0.2), Some(root))?;
    let grandchild = spawn(&mut world, at(3.0, 0.3), Some(child))?;
    assert_eq!(world.parent_of(grandchild)?, Some(child));
    world.run(&PROPAGATE)?;
    all_exact(&mut world, &[root, child, grandchild])?;
    let status = world.hierarchy_status()?;
    assert_eq!(status.links_refused, 0);
    assert!(status.nodes_computed >= 3);
    Ok(())
}

/// An entity born with its placement alone receives its global placement in the same move
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 15).
#[test]
fn a_placed_birth_gets_its_global_placement() -> Outcome {
    let mut world = world_of(&[])?;
    let global = type_key::<GlobalPlacement>(&world)?;
    let alone = world.create_now(&mut ReflectedValues(&[(Placement::DECL, &at(4.0, 0.5))]))?;
    assert!(world.has(alone, global)?);
    world.run(&PROPAGATE)?;
    all_exact(&mut world, &[alone])?;
    Ok(())
}

/// A child born under a parent placed at x = 100 is in its place from its birth: its global
/// placement is the one of its parent composed with its own, before any propagation; so is the
/// parent's (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 4).
#[test]
fn a_child_born_under_a_parent_is_in_its_place_at_once() -> Outcome {
    let mut world = world_of(&[])?;
    let parent = spawn(&mut world, at(100.0, 0.0), None)?;
    let child = spawn(&mut world, at(5.0, 0.0), Some(parent))?;
    let held = read::<GlobalPlacement>(&mut world, child)?;
    assert_eq!(held.position.to_array()[0], 105.0);
    all_exact(&mut world, &[parent, child])?;
    Ok(())
}

/// What an observer saw: the applications it was called for, and the records of the link to
/// a parent of kind `Replace`.
#[derive(Default)]
struct Seen {
    applications: AtomicU32,
    replaced: AtomicU32,
}

/// An observer that counts what it sees.
struct Counting(Arc<Seen>);

impl StructureObserver for Counting {
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        self.0.applications.fetch_add(1, Ordering::Relaxed);
        let parent = world.types().key_of::<ParentLink>();
        let replaced = records
            .iter()
            .filter(|record| record.kind() == StructureKind::Replace && record.key() == parent)
            .count();
        self.0
            .replaced
            .fetch_add(u32::try_from(replaced).unwrap_or(0), Ordering::Relaxed);
    }
}

/// Two trees, a subtree of the first moved under the second by a link replaced at once: one
/// application, the record `Replace`; the table and the propagation follow, in series and by
/// depths; `set_parent_now` to another parent is one application too (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 27 points 11 and 20).
#[test]
fn parent_replaced_now_moves_the_subtree() -> Outcome {
    for costs in [series(), by_depths()] {
        let mut world = world_of(&[])?;
        world.set_propagation_costs(costs)?;
        let seen = Arc::new(Seen::default());
        world.add_structure_observer(Box::new(Counting(Arc::clone(&seen))));
        let first = spawn(&mut world, at(1.0, 0.1), None)?;
        let second = spawn(&mut world, at(-5.0, 0.7), None)?;
        let moved = spawn(&mut world, at(2.0, 0.2), Some(first))?;
        let below = spawn(&mut world, at(3.0, 0.3), Some(moved))?;
        world.run(&PROPAGATE)?;
        let applications = seen.applications.load(Ordering::Relaxed);
        world.insert_now(moved, ParentLink { parent: second })?;
        assert_eq!(seen.applications.load(Ordering::Relaxed), applications + 1);
        assert_eq!(seen.replaced.load(Ordering::Relaxed), 1);
        assert_eq!(world.parent_of(moved)?, Some(second));
        let mut children = Vec::new();
        world.for_each_child(second, &mut |child, _| children.push(child))?;
        assert_eq!(children, [moved]);
        world.run(&PROPAGATE)?;
        all_exact(&mut world, &[first, second, moved, below])?;
        // Back under the first, first among its children: one application.
        world.set_parent_now(moved, Some(first), ChildPlace::First)?;
        assert_eq!(seen.applications.load(Ordering::Relaxed), applications + 2);
        assert_eq!(seen.replaced.load(Ordering::Relaxed), 2);
        world.run(&PROPAGATE)?;
        all_exact(&mut world, &[first, second, moved, below])?;
    }
    Ok(())
}

/// The parent an entity is to take, by the system `adopt`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "adoption.parent", default)]
struct Adopt(EntityHandle);

impl Default for Adopt {
    fn default() -> Self {
        Self(EntityHandle::DANGLING)
    }
}

/// The types of the adoptions.
static ADOPTIONS: ComponentSet = component_set!(adoption: Adopt);

/// Gives each entity with an adoption the parent it names, by the deferred writer.
#[system(module = "adoption", always)]
fn adopt(
    mut adoptions: Query<'_, &Adopt>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    adoptions.for_each_chunk(|view| {
        for ((_, entity), adopted) in view.rows().zip(view.split()) {
            deferred.insert(entity, ParentLink { parent: adopted.0 });
        }
    })
}

/// A subtree moved under another tree by a link replaced by the deferred writer, applied at the
/// point of application: the keeper reads `Replace` as an attachment, the propagation follows,
/// in series and by depths (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 11).
#[test]
fn parent_replaced_by_the_writer_moves_the_subtree() -> Outcome {
    for costs in [series(), by_depths()] {
        let mut world = world_of(&[&ADOPTIONS])?;
        world.set_propagation_costs(costs)?;
        let first = spawn(&mut world, at(1.0, 0.1), None)?;
        let second = spawn(&mut world, at(-5.0, 0.7), None)?;
        let moved = spawn(&mut world, at(2.0, 0.2), Some(first))?;
        let below = spawn(&mut world, at(3.0, 0.3), Some(moved))?;
        world.run(&PROPAGATE)?;
        world.insert_now(moved, Adopt(second))?;
        world.run(&ADOPT)?;
        assert_eq!(world.parent_of(moved)?, Some(second));
        let mut children = Vec::new();
        world.for_each_child(first, &mut |child, _| children.push(child))?;
        assert!(children.is_empty());
        world.run(&PROPAGATE)?;
        all_exact(&mut world, &[first, second, moved, below])?;
    }
    Ok(())
}

/// The costs that make the propagation go in series whatever moves.
fn series() -> t3dd_ecs::spatial::PropagationCosts {
    t3dd_ecs::spatial::PropagationCosts {
        dirty_trees_ns: 1.0,
        levels_ns: 1.0e12,
        workers: 1,
        wake_ns: 0.0,
    }
}

/// The costs that make the propagation go by depths whatever moves.
fn by_depths() -> t3dd_ecs::spatial::PropagationCosts {
    t3dd_ecs::spatial::PropagationCosts {
        dirty_trees_ns: 1.0e12,
        levels_ns: 1.0,
        workers: 1,
        wake_ns: 0.0,
    }
}

/// The sense of the bit of the jump is the one the declaration of `Placement` says: off at
/// birth, so that the rows that jumped are the ones switched on (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 21).
#[test]
fn the_jump_reads_as_the_declaration_says() -> Outcome {
    let mut world = world_of(&[])?;
    let key = type_key::<Placement>(&world)?;
    let entity = spawn(&mut world, at(0.0, 0.0), None)?;
    let jumped = Placement::DECL.switched_off_at_birth;
    assert!(jumped, "the switch of the jump is off at birth");
    assert_eq!(world.is_enabled(entity, key)?, !jumped);
    assert!(!world.jumped(entity)?);
    assert!(world.mark_jump_now(entity)?);
    assert_eq!(world.is_enabled(entity, key)?, jumped);
    assert!(world.jumped(entity)?);
    assert!(world.clear_jump_now(entity)?);
    assert_eq!(world.is_enabled(entity, key)?, !jumped);
    Ok(())
}

/// The mark of the entities that leap.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "leaping.leaper", default)]
struct Leaper(u8);

/// The types of the leaps.
static LEAPERS: ComponentSet = component_set!(leaping: Leaper);

/// Marks the jump of every entity that leaps, from a system, row by row.
#[system(module = "leaping", always)]
fn leap(mut placed: Query<'_, &mut Placement, With<Leaper>>) -> Result<(), EcsError> {
    placed.for_each(|mut row| {
        row.mark_jump();
    })
}

/// A system marks a jump through its row (`TrackedMut::mark_jump`): the world reads it, and the
/// propagation marks the global placement of the row, its value unchanged (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 27 point 7).
#[test]
fn a_system_marks_a_jump() -> Outcome {
    let mut world = world_of(&[&LEAPERS])?;
    let leaper = spawn(&mut world, at(1.0, 0.1), None)?;
    world.insert_now(leaper, Leaper(1))?;
    let still = spawn(&mut world, at(2.0, 0.2), None)?;
    world.run(&PROPAGATE)?;
    let before = read::<GlobalPlacement>(&mut world, leaper)?;
    world.run(&LEAP)?;
    assert!(world.jumped(leaper)?);
    assert!(!world.jumped(still)?);
    let global = type_key::<GlobalPlacement>(&world)?;
    let since = world.version();
    world.run(&PROPAGATE)?;
    let mut marked = Vec::new();
    world
        .changed_rows(global, since)
        .for_each(&mut |entity, _| marked.push(entity))?;
    assert_eq!(marked, [leaper]);
    assert!(read::<GlobalPlacement>(&mut world, leaper)?.same_bits(&before));
    Ok(())
}

/// A system compiled in passes whose setting is taken at the next boundary.
#[system(module = "leaping", passes = "ecs.chunk.spare_per_column")]
fn spread_at_the_boundary(_placed: Query<'_, &Placement>) {}

/// A system compiled in the passes of the propagation.
#[system(module = "leaping", passes = "ecs.spatial.depth_passes")]
fn spread_at_a_reload(_placed: Query<'_, &Placement>) {}

/// The count of passes is read when the graph is compiled: a setting taken at the next boundary
/// is refused, said why; `ecs.spatial.depth_passes`, taken at a reload of the graph of the
/// step, is its key (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 15).
#[test]
fn a_passes_setting_takes_effect_at_a_reload() -> Outcome {
    let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
    for set in t3dd_ecs::settings::EcsSettings::SETS {
        builder.add_set(t3dd_ecs::MODULE_NAME, set)?;
    }
    builder.add_set(t3dd_ecs::MODULE_NAME, EcsSpatialSettings::DECL)?;
    let index = builder.decl_index();
    let refused = SPREAD_AT_THE_BOUNDARY
        .passes_setting(index)
        .err()
        .ok_or("refused")?;
    assert_passes_refused(&refused, "takes effect at a reload");
    assert!(SPREAD_AT_A_RELOAD.passes_setting(index)?.is_some());
    Ok(())
}

/// Ten trees of ten nodes, two of them moved at their root: 20 dirty nodes of 100, a node four
/// times cheaper by depths. The margin of `ecs.spatial.level_pass_margin` set in the copies of
/// the settings, then changed by a version of the settings, changes the form at the next run,
/// without a call of `World::apply_spatial_rules` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 8).
#[test]
fn spatial_rules_follow_a_settings_version() -> Outcome {
    let mut registry = registry_of_sets(
        HostKind::Game,
        &[(t3dd_ecs::MODULE_NAME.0, EcsSpatialSettings::DECL)],
        FactSet::new(),
        None,
    )?;
    let track = TrackId::MAIN;
    let mut world = world_of(&[])?;
    world.set_propagation_costs(t3dd_ecs::spatial::PropagationCosts {
        dirty_trees_ns: 4.0,
        levels_ns: 1.0,
        workers: 1,
        wake_ns: 0.0,
    })?;
    world.install_settings(
        registry.track_born(track, None, None),
        registry.decl_index(),
    )?;
    let mut roots = Vec::new();
    for tree in 0..10 {
        let root = spawn(&mut world, at(f64::from(tree), 0.0), None)?;
        for node in 0..9 {
            spawn(&mut world, at(f64::from(node), 0.1), Some(root))?;
        }
        roots.push(root);
    }
    world.run(&PROPAGATE)?;
    let form = |world: &mut TestWorld, turn: f64| -> Result<(u64, u64), EcsError> {
        let before = world.hierarchy_status()?;
        for &root in &roots[..2] {
            world.insert_now(root, at(turn, 0.2))?;
        }
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        Ok((
            after.dirty_tree_runs - before.dirty_tree_runs,
            after.level_runs - before.level_runs,
        ))
    };
    // The default margin, 1: in series (100 < 80 is false).
    assert_eq!(form(&mut world, 7.0)?, (1, 0));
    // A margin of 2 in the file of the project, swapped in: a version of the settings, whose
    // delta the world applies at its boundary. By depths (100 < 160).
    let mut batch = SettingsBatch::new();
    batch.push(
        1,
        project_swap(
            registry.decl_index(),
            &[(
                EcsSpatialSettings::LEVEL_PASS_MARGIN_NAME,
                SettingValue::Float(2.0),
            )],
            1,
        ),
    );
    let mut out = VersionOut::new();
    let mut version = registry
        .apply_batch(&mut batch, &mut out)
        .ok_or_else(|| format!("a version: {:?}", out.replies))?;
    let mut delta = version
        .take_delta(PublishTarget::Track(track))
        .ok_or("a delta")?;
    world.apply_settings_delta(&mut delta)?;
    assert_eq!(world.spatial_rules()?.level_pass_margin, 2.0);
    assert_eq!(form(&mut world, 9.0)?, (0, 1));
    all_exact(&mut world, &roots)?;
    Ok(())
}
