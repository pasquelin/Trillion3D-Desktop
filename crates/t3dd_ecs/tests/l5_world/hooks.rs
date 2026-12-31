//! The generic points of hold of the node of plan (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1): the mode of
//! authority, the check of the records, the sink of the removed rows and the index it holds;
//! and the structure log of a step that alone passes its bound.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use t3dd_base::test_support::Outcome;

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::deferred::{DeferredRecord, IndexFate, RecordCheck, RecordKind, RecordVerdict};
use t3dd_ecs::{
    Authority, AuthorityCheck, Component, DetachedColumn, EntityHandle, MachineId, Predicted,
    ReflectedValues, RemovedRowSink, SystemId, World, WriterId,
};
use t3dd_reflect::Reflect;

use crate::apply::deferred_world;
use crate::script::Keys;
use crate::support::{Aims, Bundle, CHUNK_SIZES, Holds, PartOf, Position, Velocity, type_key};
use t3dd_ecs::FingerprintForm;

/// An entity of the machine `owner`, predicted here or not, with aims.
fn owned(
    world: &mut World,
    owner: u32,
    predicted: Option<bool>,
) -> Result<EntityHandle, t3dd_ecs::EcsError> {
    let position = Position { x: 1.0, y: 1.0 };
    let authority = Authority {
        owner: MachineId(owner),
    };
    let aims = Aims::default();
    let mut values: Vec<(&'static t3dd_ecs::ComponentDecl, &dyn Reflect)> = vec![
        (Position::DECL, &position),
        (Aims::DECL, &aims),
        (Authority::DECL, &authority),
    ];
    if predicted.is_some() {
        values.push((Predicted::DECL, &Predicted));
    }
    let entity = world.create_now(&mut ReflectedValues(&values))?;
    if let Some(on) = predicted {
        world.set_enabled_now(entity, type_key::<Predicted>(world)?, on)?;
    }
    Ok(entity)
}

/// Every kind of change aimed at `entity`, then its destruction.
fn every_change(
    world: &mut World,
    writer: WriterId,
    keys: &Keys,
    entity: EntityHandle,
    other: EntityHandle,
) -> Result<t3dd_ecs::ApplyReport, t3dd_ecs::EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(entity, Velocity { x: 1.0 });
        let made = deferred.create(&mut Bundle::at(0.0));
        deferred.set_ref(entity, keys.aims, keys.target, made);
        deferred.relate(entity, other, Holds);
        deferred.remove(entity, keys.aims);
    })?;
    let first = world.write_queued_now()?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| deferred.destroy(entity))?;
    let second = world.write_queued_now()?;
    Ok(t3dd_ecs::ApplyReport {
        refused: first.refused + second.refused,
        destroyed: second.destroyed,
        ..first
    })
}

#[test]
fn remote_world_refuses_foreign_structure() -> Outcome {
    for mode in [AuthorityCheck::Remote, AuthorityCheck::Off] {
        let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
        let keys = Keys::of(&world)?;
        world.set_local_machine(MachineId(1))?;
        world.set_authority_check(mode)?;
        let other = world.create_now(&mut Bundle::at(9.0))?;
        // Another machine's, not predicted here: refused in `remote`.
        let foreign = owned(&mut world, 2, None)?;
        let report = every_change(&mut world, writers[0], &keys, foreign, other)?;
        let velocity = type_key::<Velocity>(&world)?;
        if mode == AuthorityCheck::Remote {
            // The insertion, the removal, the link, the reference and the destruction.
            assert_eq!(report.refused, 5);
            assert_eq!(report.destroyed, 0);
            assert!(world.contains(foreign));
            assert!(!world.has(foreign, velocity)?);
            assert_eq!(world.status()?.authority_refused, 5);
        } else {
            assert_eq!(report.refused, 0);
            assert_eq!(report.destroyed, 1);
        }
        // Another machine's, predicted here: changed. Its switch off: refused again.
        let predicted = owned(&mut world, 2, Some(true))?;
        let report = every_change(&mut world, writers[0], &keys, predicted, other)?;
        assert_eq!((report.refused, report.destroyed), (0, 1));
        let unswitched = owned(&mut world, 2, Some(false))?;
        let report = every_change(&mut world, writers[0], &keys, unswitched, other)?;
        let refused = if mode == AuthorityCheck::Remote { 5 } else { 0 };
        assert_eq!(report.refused, refused);
        // This machine's, and an entity without authority: changed.
        for entity in [
            owned(&mut world, 1, None)?,
            world.create_now(&mut Bundle {
                aims: Some(Aims::default()),
                ..Bundle::at(0.0)
            })?,
        ] {
            let report = every_change(&mut world, writers[0], &keys, entity, other)?;
            assert_eq!((report.refused, report.destroyed), (0, 1));
        }
        bulk_and_cascade(mode)?;
    }
    Ok(())
}

/// Aims at every entity.
static AIMING: t3dd_ecs::QueryFilter = t3dd_ecs::QueryFilter::new(&[Aims::DECL], &[]);

/// The operations in bulk and the cascade of a world in `mode`: an entity of another machine
/// is left as it is in `remote`, each change of it refused and counted (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md `003-architecture-crates-identites-et-stockage.md` precision 23
/// point 2).
fn bulk_and_cascade(mode: AuthorityCheck) -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    world.set_local_machine(MachineId(1))?;
    world.set_authority_check(mode)?;
    let mine = owned(&mut world, 1, None)?;
    let foreign = owned(&mut world, 2, None)?;
    let health = type_key::<crate::support::Health>(&world)?;
    let remote = mode == AuthorityCheck::Remote;
    let apply = |world: &mut World,
                 f: &mut dyn FnMut(&mut t3dd_ecs::DeferredWriter<'_>)|
     -> Result<t3dd_ecs::ApplyReport, t3dd_ecs::EcsError> {
        world.begin_writes(writers[0], 1)?;
        world.write_deferred(writers[0], 0, 0, f)?;
        world.write_queued_now()
    };
    let report = apply(&mut world, &mut |deferred| {
        deferred.insert_matching(&AIMING, crate::support::Health(3));
    })?;
    assert_eq!(report.refused, u32::from(remote));
    assert!(world.has(mine, health)?);
    assert_eq!(world.has(foreign, health)?, !remote);
    let report = apply(&mut world, &mut |deferred| {
        deferred.remove_matching(&AIMING, health);
    })?;
    // Aimed at, as a single removal would be: refused even without the type.
    assert_eq!(report.refused, u32::from(remote));
    assert!(!world.has(mine, health)? && !world.has(foreign, health)?);
    // A foreign part of an entity of this machine: the cascade leaves it in `remote`.
    world.relate_now(type_key::<PartOf>(&world)?, foreign, mine, &PartOf)?;
    let report = apply(&mut world, &mut |deferred| deferred.destroy(mine))?;
    assert_eq!(report.refused, u32::from(remote));
    assert_eq!(world.contains(foreign), remote);
    if remote {
        let report = apply(&mut world, &mut |deferred| {
            deferred.destroy_matching(&AIMING)
        })?;
        assert_eq!((report.destroyed, report.refused), (0, 1));
        assert!(world.contains(foreign));
        assert_eq!(world.status()?.authority_refused, 4);
    }
    Ok(())
}

/// A check of the records that counts what it sees and refuses the kinds of `refuse`.
#[derive(Clone, Default)]
struct Counting {
    seen: Arc<AtomicU64>,
    systems: Arc<RwLock<Vec<SystemId>>>,
    refuse: Option<RecordKind>,
}

impl RecordCheck for Counting {
    fn check(&mut self, system: SystemId, record: &DeferredRecord) -> RecordVerdict {
        self.seen.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut systems) = self.systems.write()
            && systems.last() != Some(&system)
        {
            systems.push(system);
        }
        if Some(record.kind) == self.refuse {
            RecordVerdict::Refuse
        } else {
            RecordVerdict::Keep
        }
    }
}

#[test]
fn plan_node_without_check_costs_the_same() -> Outcome {
    let shape = crate::apply::Shape {
        mix: crate::script::Mix::All,
        items: 100,
        rows: 10,
        lanes: 2,
        backwards: true,
    };
    let play = |check: Option<Counting>| -> Outcome<_> {
        let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 2, 2)?;
        let keys = Keys::of(&world)?;
        world.set_record_check(check.map(|check| Box::new(check) as Box<dyn RecordCheck>));
        for step in 0..10 {
            let known = census.live();
            crate::apply::write_step(&mut world, &keys, &writers, step, shape, &known)?;
            world.write_queued_now()?;
        }
        Ok((
            world.fingerprint(FingerprintForm::Layout)?,
            world.status()?.deferred_refused,
        ))
    };
    // Without a check, and with one that keeps everything: the same world.
    let keeping = Counting::default();
    let without = play(None)?;
    assert_eq!(play(Some(keeping.clone()))?, without);
    // The check saw every record, from the two systems in their order.
    assert!(keeping.seen.load(Ordering::Acquire) > 1_000);
    let systems = keeping
        .systems
        .read()
        .map(|systems| systems.clone())
        .unwrap_or_default();
    assert_eq!(
        systems.get(..2).ok_or("two systems")?,
        [
            SystemId(t3dd_tasks::NodeRank(1)),
            SystemId(t3dd_tasks::NodeRank(2))
        ]
    );
    // One that refuses the destructions: refused and counted, another world.
    let refusing = Counting {
        refuse: Some(RecordKind::Destroy),
        ..Counting::default()
    };
    let (refused_world, refused) = play(Some(refusing))?;
    assert!(refused > without.1);
    assert_ne!(refused_world, without.0);
    Ok(())
}

/// A check of the records that keeps everything, counting what it sees without allocating.
#[derive(Clone, Default)]
struct KeepAll(Arc<AtomicU64>);

impl RecordCheck for KeepAll {
    fn check(&mut self, _system: SystemId, _record: &DeferredRecord) -> RecordVerdict {
        self.0.fetch_add(1, Ordering::Relaxed);
        RecordVerdict::Keep
    }
}

#[test]
fn plan_node_with_a_check_allocates_nothing() -> Outcome {
    // Without a check, `apply::apply_plan_allocates_nothing` proves it (design §12, "en off,
    // aucune allocation"). With a check that keeps everything: the same application of
    // creations, destructions and moves, nothing allocated either.
    let keeping = KeepAll::default();
    let (allocations, report) = crate::apply::warm_application(Some(Box::new(keeping.clone())))?;
    assert_eq!(allocations, 0);
    assert!(report.created > 0 && report.destroyed > 0 && report.row_moves > 0);
    assert!(keeping.0.load(Ordering::Acquire) > 0);
    Ok(())
}

/// A sink that keeps the rows it receives and holds every index.
#[derive(Clone, Default)]
struct Grave {
    rows: Arc<RwLock<Vec<(EntityHandle, f32)>>>,
}

impl RemovedRowSink for Grave {
    fn take_row(&mut self, entity: EntityHandle, row: &mut dyn DetachedColumn, at: u32) {
        let x = row
            .row(at)
            .and_then(t3dd_reflect::value_as::<Position>)
            .map_or(f32::NAN, |position| position.x);
        if let Ok(mut rows) = self.rows.write() {
            rows.push((entity, x));
        }
    }

    fn on_destroy(&mut self, _entity: EntityHandle) -> IndexFate {
        IndexFate::Hold
    }
}

#[test]
fn removed_rows_reach_their_sink_and_indexes_are_held() -> Outcome {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let grave = Grave::default();
    let position = type_key::<Position>(&world)?;
    world.set_removed_row_sink(position, Some(Box::new(grave.clone())))?;
    let made: Vec<EntityHandle> = (0..4_u16)
        .map(|at| world.create_now(&mut Bundle::at(f32::from(at))))
        .collect::<Result<_, _>>()?;
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.destroy(made[1]);
        deferred.remove(made[2], position);
        // A move keeps its row: nothing for the sink.
        deferred.insert(made[3], Velocity { x: 1.0 });
    })?;
    world.write_queued_now()?;
    let rows = grave
        .rows
        .read()
        .map(|rows| rows.clone())
        .unwrap_or_default();
    assert_eq!(rows, [(made[1], 1.0), (made[2], 2.0)]);
    // The index of the destroyed entity is held: a creation takes another one.
    let index = made[1].raw().index();
    let next = world.create_now(&mut Bundle::at(5.0))?;
    assert_ne!(next.raw().index(), index);
    world.release_index(index)?;
    // A destruction at once hands its row to the sink too, which holds its index
    // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 4 (2)): given back as well.
    world.destroy_now(next)?;
    let last = grave
        .rows
        .read()
        .map(|rows| rows.last().copied())
        .ok()
        .flatten();
    assert_eq!(last, Some((next, 5.0)));
    world.release_index(next.raw().index())?;
    // Given back: the free list hands it out again, a new generation.
    let reused: Vec<u32> = (0..3_u16)
        .map(|at| world.create_now(&mut Bundle::at(f32::from(at))))
        .map(|made| made.map(|made| made.raw().index()))
        .collect::<Result<_, _>>()?;
    assert!(reused.contains(&index));
    // A store the plan replays at once takes a sink too (`020-decoupage-en-lots.md` precision 75 point 4 (1)).
    let stable = type_key::<t3dd_ecs::StableIdentity>(&world)?;
    world.set_removed_row_sink(stable, Some(Box::new(Grave::default())))?;
    world.set_removed_row_sink(stable, None)?;
    // Unplugged, the last sink gives the fast path back: a whole archetype emptied at once.
    world.set_removed_row_sink(position, None)?;
    static ALL: t3dd_ecs::QueryFilter = t3dd_ecs::QueryFilter::new(&[Position::DECL], &[]);
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.destroy_matching(&ALL)
    })?;
    let report = world.write_queued_now()?;
    assert!(report.cleared_archetypes > 0, "{report:?}");
    Ok(())
}

#[test]
fn log_overflow_keeps_step_readers_exact() -> Outcome {
    let mut rules = crate::machine::rules_with_chunk(CHUNK_SIZES[1], 64);
    // Under the smallest bound of the log: refused, never brought back to it.
    rules.log_max_bytes = 0;
    assert!(matches!(
        World::new(&crate::support::types()?, &rules),
        Err(t3dd_ecs::EcsError::RulesOutOfRange {
            setting: t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_NAME,
            ..
        })
    ));
    // The smallest bound of the log: 1 MiB, 65 536 records.
    rules.log_max_bytes = *t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_RANGE.start();
    let mut world = World::new(&crate::support::types()?, &rules)?;
    let (census, observer) = crate::script::Census::new();
    world.add_structure_observer(observer);
    let writer = world.add_writer(SystemId(t3dd_tasks::NodeRank(1)))?;
    world.set_lanes(1)?;
    let old_reader = world.status()?.version;
    let step = |base: u64| t3dd_ecs::test_support::step_versions(base, 4);
    world.open_step(step(10), crate::track::next(&world))?;
    world.enter_node(WorldVersion(11))?;
    // 10⁵ creations, then their 10⁵ destructions: 200 000 records, three times the bound.
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create_n(&mut Bundle::at(1.0), 100_000);
    })?;
    world.write_queued_now()?;
    world.enter_node(WorldVersion(12))?;
    let made = census.live();
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        for &entity in &made {
            deferred.destroy(entity);
        }
    })?;
    world.write_queued_now()?;
    // The reactions of the step see every record of it.
    let (mut created, mut destroyed) = (0_u64, 0_u64);
    let read = world.log_since(WorldVersion(10), &mut |_, record| match record.kind() {
        t3dd_ecs::StructureKind::Create => created += 1,
        t3dd_ecs::StructureKind::Destroy => destroyed += 1,
        _ => {}
    })?;
    assert_eq!((created, destroyed), (100_000, 100_000));
    assert_eq!(read.gap, None);
    world.written_in(step(10), &t3dd_ecs::change::NodeSet::with_capacity(4));
    assert_eq!(world.status()?.log_oversized_steps, 1);
    // A step later, a reader of an older step receives a gap, counted.
    world.open_step(step(15), crate::track::next(&world))?;
    let read = world.log_since(old_reader, &mut |_, _| {})?;
    assert!(read.gap.is_some());
    assert!(world.status()?.log_gaps >= 1);
    // The segment too big of the step 10 left as soon as the step 15 opened: a reader of the
    // step 10 itself finds a gap and none of its records.
    let mut kept = 0_u64;
    let read = world.log_since(WorldVersion(10), &mut |_, _| kept += 1)?;
    assert!(read.gap.is_some());
    assert_eq!(kept, 0);
    world.written_in(step(15), &t3dd_ecs::change::NodeSet::with_capacity(4));
    // Its room goes back at the next trim, counted in the account of the log: more than the
    // bound of the log, which the segment passed three times.
    let mut report = t3dd_alloc::TrimReport::new();
    world.trim(t3dd_alloc::TrimScope::All, &mut report)?;
    let log_given = report
        .given_back()
        .iter()
        .find(|(owner, _)| *owner == "ecs.log")
        .map_or(0, |(_, bytes)| *bytes);
    assert!(log_given > 1 << 20, "{:?}", report.given_back());
    Ok(())
}
