//! The operations in bulk (docs/design/ecs.md §3.19): one record per operation, unfolded at
//! the node of plan in the order a query walks its rows; the same world as the operations one
//! by one, a whole archetype emptied without a move, a marker given to a whole archetype by
//! relabelling its columns.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::{Component, ComponentKey, EcsError, EntityHandle, QueryFilter, World, WriterId};

use crate::apply::{Shape, deferred_world, write_step};
use crate::script::{Census, Keys, Mix};
use crate::support::{
    Bundle, CHUNK_SIZES, Frozen, Health, Heavy, Holds, MOODY, Mood, Position, Velocity,
    WARM_ROUNDS, reflected, steady_allocations, type_key,
};
use t3dd_ecs::FingerprintForm;

/// Moving, not frozen.
static MOVING: QueryFilter = QueryFilter::new(&[Velocity::DECL], &[Frozen::DECL]);
/// The sources of a link `Holds`.
static HOLDERS: QueryFilter = QueryFilter::new(&[Holds::DECL], &[]);
/// Still and plain.
static STILL: QueryFilter = QueryFilter::new(&[Position::DECL], &[Velocity::DECL, Heavy::DECL]);
/// Heavy.
static HEAVY: QueryFilter = QueryFilter::new(&[Heavy::DECL], &[]);
/// Frozen.
static FROZEN: QueryFilter = QueryFilter::new(&[Frozen::DECL], &[]);
/// With a count of life.
static HEALTHY: QueryFilter = QueryFilter::new(&[Health::DECL], &[]);
/// Heavy, without a mood.
static CALM_HEAVY: QueryFilter = QueryFilter::new(&[Heavy::DECL], &[Mood::DECL]);
/// Heavy, holding nothing.
static EMPTY_HANDED: QueryFilter = QueryFilter::new(&[Heavy::DECL], &[Holds::DECL]);

/// An operation in bulk.
#[derive(Clone, Copy)]
enum Bulk {
    Destroy(&'static QueryFilter),
    Health(&'static QueryFilter, u32),
    Freeze(&'static QueryFilter),
    Remove(&'static QueryFilter, ComponentKey),
}

impl Bulk {
    /// The filter of the entities it aims at.
    fn filter(self) -> &'static QueryFilter {
        match self {
            Self::Destroy(filter)
            | Self::Health(filter, _)
            | Self::Freeze(filter)
            | Self::Remove(filter, _) => filter,
        }
    }
}

/// The keys of the types of `filter`.
fn keys_of(world: &World, decls: &[&'static t3dd_ecs::ComponentDecl]) -> Vec<ComponentKey> {
    decls
        .iter()
        .filter_map(|decl| world.types().key_of_decl(decl))
        .collect()
}

/// The entities of `filter` in `world`, in the order a query walks them: archetypes in their
/// order of creation, rows in order.
fn matching(
    world: &World,
    census: &Census,
    filter: &QueryFilter,
) -> Result<Vec<EntityHandle>, EcsError> {
    let with = keys_of(world, filter.with);
    let without = keys_of(world, filter.without);
    let mut found = Vec::new();
    for entity in census.live() {
        let mut keep = true;
        for &key in &with {
            keep &= world.has(entity, key)?;
        }
        for &key in &without {
            keep &= !world.has(entity, key)?;
        }
        if keep {
            let place = world.place(entity)?;
            found.push(((place.archetype, place.rank), entity));
        }
    }
    found.sort_unstable_by_key(|(order, _)| *order);
    Ok(found.into_iter().map(|(_, entity)| entity).collect())
}

/// Records `bulk` as one record.
fn record_bulk(world: &mut World, writer: WriterId, bulk: Bulk) -> Result<(), EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| match bulk {
        Bulk::Destroy(filter) => deferred.destroy_matching(filter),
        Bulk::Health(filter, value) => deferred.insert_matching(filter, Health(value)),
        Bulk::Freeze(filter) => deferred.insert_matching(filter, Frozen),
        Bulk::Remove(filter, key) => deferred.remove_matching(filter, key),
    })
}

/// Records `bulk` entity by entity, in the order of `matching`.
fn record_each(
    world: &mut World,
    writer: WriterId,
    census: &Census,
    bulk: Bulk,
) -> Result<(), EcsError> {
    let entities = matching(world, census, bulk.filter())?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        for &entity in &entities {
            match bulk {
                Bulk::Destroy(_) => deferred.destroy(entity),
                Bulk::Health(_, value) => deferred.insert(entity, Health(value)),
                Bulk::Freeze(_) => deferred.insert(entity, Frozen),
                Bulk::Remove(_, key) => deferred.remove(entity, key),
            }
        }
    })
}

/// A world of every kind of entity, made by the script, with its census and its writer.
fn populated(chunk: u32) -> Outcome<(World, Census, WriterId)> {
    let (mut world, census, writers) = deferred_world(chunk, 1, 1)?;
    let keys = Keys::of(&world)?;
    let shape = Shape {
        mix: Mix::All,
        items: 300,
        rows: 16,
        lanes: 1,
        backwards: false,
    };
    for step in 0..12 {
        let known = census.live();
        write_step(&mut world, &keys, &writers, step, shape, &known)?;
        world.write_queued_now()?;
    }
    Ok((world, census, writers[0]))
}

#[test]
fn bulk_matches_per_entity() -> Outcome {
    for chunk in CHUNK_SIZES {
        let (mut bulk_world, _, bulk_writer) = populated(chunk)?;
        let (mut each_world, census, each_writer) = populated(chunk)?;
        assert_eq!(
            bulk_world.fingerprint(FingerprintForm::Layout)?,
            each_world.fingerprint(FingerprintForm::Layout)?
        );
        let velocity = type_key::<Velocity>(&bulk_world)?;
        let mood = type_key::<Mood>(&bulk_world)?;
        let operations = [
            Bulk::Health(&STILL, 3),
            Bulk::Freeze(&MOVING),
            Bulk::Remove(&MOODY, velocity),
            Bulk::Health(&HOLDERS, 5),
            Bulk::Remove(&HEALTHY, mood),
            Bulk::Destroy(&HOLDERS),
            Bulk::Destroy(&MOVING),
            Bulk::Remove(&FROZEN, type_key::<Frozen>(&bulk_world)?),
            Bulk::Destroy(&HEAVY),
        ];
        for (rank, bulk) in operations.into_iter().enumerate() {
            record_bulk(&mut bulk_world, bulk_writer, bulk)?;
            let report = bulk_world.write_queued_now()?;
            record_each(&mut each_world, each_writer, &census, bulk)?;
            let each = each_world.write_queued_now()?;
            assert_eq!(report.records, each.records, "operation {rank}");
            assert_eq!(report.destroyed, each.destroyed, "operation {rank}");
            assert_eq!(
                bulk_world.fingerprint(FingerprintForm::Layout)?,
                each_world.fingerprint(FingerprintForm::Layout)?,
                "operation {rank}"
            );
        }
        assert!(bulk_world.status()?.entities > 0);
    }
    Ok(())
}

/// A world of `heavy` heavy entities in one archetype, and `light` light ones.
fn heavy_and_light(heavy: u32, light: u32) -> Result<(World, Census, WriterId), EcsError> {
    let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    for at in 0..heavy {
        world.create_now(&mut Bundle {
            heavy: Some(Heavy::default()),
            ..Bundle::at(at as f32)
        })?;
    }
    for at in 0..light {
        world.create_now(&mut Bundle::at(at as f32))?;
    }
    Ok((world, census, writers[0]))
}

#[test]
fn bulk_destroy_whole_archetype_moves_no_row() -> Outcome {
    let (mut world, census, writer) = heavy_and_light(1_000, 10)?;
    record_bulk(&mut world, writer, Bulk::Destroy(&HEAVY))?;
    let report = world.write_queued_now()?;
    assert_eq!(report.destroyed, 1_000);
    assert_eq!(report.cleared_archetypes, 1);
    assert_eq!(report.row_moves, 0);
    assert_eq!(world.status()?.entities, 10);
    assert_eq!(census.live().len(), 10);
    for entity in census.live() {
        world.place(entity)?;
    }
    // One by one, in the order of creation, the same destruction moves rows: the last row
    // fills each hole.
    let (mut each, each_census, each_writer) = heavy_and_light(1_000, 10)?;
    let entities = each_census.live();
    each.begin_writes(each_writer, 1)?;
    each.write_deferred(each_writer, 0, 0, &mut |deferred| {
        for &entity in entities.iter().take(1_000) {
            deferred.destroy(entity);
        }
    })?;
    let one_by_one = each.write_queued_now()?;
    assert_eq!(one_by_one.destroyed, 1_000);
    assert!(one_by_one.row_moves > 0);
    assert_eq!(
        each.fingerprint(FingerprintForm::Layout)?,
        world.fingerprint(FingerprintForm::Layout)?
    );
    Ok(())
}

/// Four heavy entities — plain, with a mood, holding a light one, both — and the light one,
/// with the writer of the world.
fn heavy_four() -> Result<(World, [EntityHandle; 5], WriterId), EcsError> {
    let (mut world, _, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let heavy = |world: &mut World, mood: bool| {
        world.create_now(&mut Bundle {
            heavy: Some(Heavy::default()),
            mood: mood.then_some(Mood { level: 1.0 }),
            ..Bundle::at(0.0)
        })
    };
    let plain = heavy(&mut world, false)?;
    let moody = heavy(&mut world, true)?;
    let holding = heavy(&mut world, false)?;
    let both = heavy(&mut world, true)?;
    let light = world.create_now(&mut Bundle::at(1.0))?;
    world.begin_writes(writers[0], 1)?;
    world.write_deferred(writers[0], 0, 0, &mut |deferred| {
        deferred.relate(holding, light, Holds);
        deferred.relate(both, light, Holds);
    })?;
    world.write_queued_now()?;
    Ok((world, [plain, moody, holding, both, light], writers[0]))
}

#[test]
fn bulk_filter_reads_every_term_outside_the_archetypes() -> Outcome {
    // Each filter, on a world of its own: the entities it destroys, of the five.
    let cases: [(&'static QueryFilter, [bool; 5]); 4] = [
        (&CALM_HEAVY, [true, false, true, false, false]),
        (&MOODY, [false, true, false, true, false]),
        (&HOLDERS, [false, false, true, true, false]),
        (&EMPTY_HANDED, [true, true, false, false, false]),
    ];
    for (rank, (filter, destroyed)) in cases.into_iter().enumerate() {
        let (mut world, entities, writer) = heavy_four()?;
        record_bulk(&mut world, writer, Bulk::Destroy(filter))?;
        world.write_queued_now()?;
        let gone = entities.map(|entity| !world.contains(entity));
        assert_eq!(gone, destroyed, "filter {rank}");
    }
    Ok(())
}

#[test]
fn bulk_destroy_neither_takes_nor_empties_an_archetype_without_rows() -> Outcome {
    let (mut world, census, writer) = heavy_and_light(10, 10)?;
    // A heavy archetype left without a row: the filter matches it, but it is not taken, so
    // that only the archetype that holds the heavy rows is emptied at once.
    let frozen = world.create_now(&mut Bundle {
        heavy: Some(Heavy::default()),
        frozen: Some(Frozen),
        ..Bundle::at(0.0)
    })?;
    world.destroy_now(frozen)?;
    record_bulk(&mut world, writer, Bulk::Destroy(&HEAVY))?;
    let report = world.write_queued_now()?;
    assert_eq!(report.destroyed, 10);
    assert_eq!(report.cleared_archetypes, 1);
    assert_eq!(census.live().len(), 10);
    Ok(())
}

#[test]
fn bulk_marker_relabels_columns() -> Outcome {
    let (mut world, census, writers) = deferred_world(CHUNK_SIZES[0], 1, 1)?;
    let writer = writers[0];
    for at in 0..500_u16 {
        world.create_now(&mut Bundle {
            velocity: Some(Velocity { x: f32::from(at) }),
            ..Bundle::at(f32::from(at))
        })?;
    }
    let first = census.live()[7];
    let frozen = type_key::<Frozen>(&world)?;
    record_bulk(&mut world, writer, Bulk::Freeze(&MOVING))?;
    let report = world.write_queued_now()?;
    assert_eq!(report.relabeled_archetypes, 1);
    assert_eq!(report.row_moves, 0);
    assert_eq!(report.records, 500);
    for entity in census.live() {
        assert!(world.has(entity, frozen)?);
    }
    assert_eq!(reflected::<Velocity>(&world, first)?, Velocity { x: 7.0 });
    assert_eq!(reflected::<Position>(&world, first)?.x, 7.0);
    // And back.
    record_bulk(&mut world, writer, Bulk::Remove(&FROZEN, frozen))?;
    let report = world.write_queued_now()?;
    assert_eq!(report.relabeled_archetypes, 1);
    assert_eq!(report.row_moves, 0);
    assert!(!world.has(first, frozen)?);
    assert_eq!(reflected::<Velocity>(&world, first)?, Velocity { x: 7.0 });
    // An archetype of arrival that holds rows already: the rows move one by one.
    world.create_now(&mut Bundle {
        velocity: Some(Velocity { x: 1.0 }),
        frozen: Some(Frozen),
        ..Bundle::at(1.0)
    })?;
    record_bulk(&mut world, writer, Bulk::Freeze(&MOVING))?;
    let report = world.write_queued_now()?;
    assert_eq!(report.relabeled_archetypes, 0);
    assert_eq!(report.row_moves, 500);
    Ok(())
}

#[test]
fn bulk_allocates_nothing() -> Outcome {
    let (mut world, census, writer) = heavy_and_light(0, 300)?;
    let heavy = type_key::<Heavy>(&world)?;
    let frozen = type_key::<Frozen>(&world)?;
    // A round: heavy entities created in one record, frozen, thawed, destroyed in bulk.
    let mut round = |world: &mut World| -> Result<(), EcsError> {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.create_n(
                &mut Bundle {
                    heavy: Some(Heavy::default()),
                    ..Bundle::at(1.0)
                },
                200,
            );
        })?;
        world.write_queued_now()?;
        for bulk in [
            Bulk::Freeze(&HEAVY),
            Bulk::Health(&STILL, 1),
            Bulk::Remove(&FROZEN, frozen),
            Bulk::Remove(&HEALTHY, type_key::<Health>(world)?),
            Bulk::Destroy(&HEAVY),
        ] {
            record_bulk(world, writer, bulk)?;
            world.write_queued_now()?;
        }
        Ok(())
    };
    assert_eq!(steady_allocations(&mut world, &mut round)?, 0);
    assert_eq!(census.live().len(), 300);
    assert!(!world.has(census.live()[0], heavy)?);
    Ok(())
}

#[test]
fn bulk_by_types_outside_the_archetypes_allocates_nothing() -> Outcome {
    let (mut world, census, writer) = heavy_and_light(0, 300)?;
    // A round: calm and moody heavy entities created, the calm ones destroyed by a filter
    // without a keyed type, then the others by a filter without a link.
    let mut destroyed = [0_u32; 2];
    let mut round = |world: &mut World| -> Result<(), EcsError> {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for mood in [None, Some(Mood { level: 1.0 })] {
                deferred.create_n(
                    &mut Bundle {
                        heavy: Some(Heavy::default()),
                        mood,
                        ..Bundle::at(1.0)
                    },
                    100,
                );
            }
        })?;
        world.write_queued_now()?;
        for (count, filter) in destroyed.iter_mut().zip([&CALM_HEAVY, &EMPTY_HANDED]) {
            record_bulk(world, writer, Bulk::Destroy(filter))?;
            *count += world.write_queued_now()?.destroyed;
        }
        Ok(())
    };
    assert_eq!(steady_allocations(&mut world, &mut round)?, 0);
    // Each filter destroyed its hundred, every round.
    assert_eq!(destroyed, [100 * (WARM_ROUNDS + 1); 2]);
    assert_eq!(census.live().len(), 300);
    assert_eq!(world.status()?.keyed_values, 0);
    Ok(())
}
