//! The deferred changes applied without a scheduler (`World::write_queued_now`): against the
//! naive model, the same changes applied at once; the pending entities; the refusals; the
//! lanes a step abandoned; and the application that allocates nothing once warm.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::deferred::SystemId;
use t3dd_ecs::{EcsError, EntityHandle, FingerprintForm, World, WriterId};
use t3dd_tasks::NodeRank;

use crate::script::{Act, Census, Keys, Mix, act, apply_now, creations, drawn, record};
use crate::support::{Aims, Bundle, CHUNK_SIZES, Position, Velocity, reflected, type_key, world};

/// The shape of a step of a script: the kinds of its changes, its items, the rows of a block,
/// the lanes the blocks go to, and whether the odd blocks are written backwards.
#[derive(Clone, Copy)]
pub struct Shape {
    pub mix: Mix,
    pub items: u32,
    pub rows: u32,
    pub lanes: u32,
    pub backwards: bool,
}

/// The items of the system of rank `system`: its own numbers.
pub fn item_of(system: u32, at: u32) -> u32 {
    system * 1_000_000 + at
}

/// Writes the script of the step `step` in the writers `writers` (systems in their order),
/// of the shape `shape`, the entities live at the start of the step `known`.
pub fn write_step(
    world: &mut World,
    keys: &Keys,
    writers: &[WriterId],
    step: u64,
    shape: Shape,
    known: &[EntityHandle],
) -> Result<(), EcsError> {
    let blocks = shape.items.div_ceil(shape.rows);
    for (system, &writer) in (0_u32..).zip(writers) {
        let draws: Vec<u32> = (0..shape.items)
            .map(|at| drawn(&world.random(), step, item_of(system, at)))
            .collect();
        world.begin_writes(writer, blocks)?;
        for block in 0..blocks {
            let start = block * shape.rows;
            let end = (start + shape.rows).min(shape.items);
            let backwards = shape.backwards && block % 2 == 1;
            world.write_deferred(writer, block % shape.lanes, block, &mut |deferred| {
                let mut write = |at: u32| {
                    assert_eq!(deferred.at_row(at - start), Ok(()));
                    let item = item_of(system, at);
                    record(
                        deferred,
                        keys,
                        act(shape.mix, step, item, known, draws[at as usize]),
                    );
                };
                if backwards {
                    (start..end).rev().for_each(&mut write);
                } else {
                    (start..end).for_each(&mut write);
                }
            })?;
        }
    }
    Ok(())
}

/// Applies the script of the step `step` at once, item after item, as the naive model: for
/// each system in order, for each block of `rows` items, the handles of its creations
/// reserved first, then each item.
pub fn naive_step(
    world: &mut World,
    keys: &Keys,
    systems: u32,
    step: u64,
    shape: Shape,
    known: &[EntityHandle],
) -> Result<(), EcsError> {
    let mut acts: Vec<Act> = Vec::new();
    let mut handles: Vec<EntityHandle> = Vec::new();
    for system in 0..systems {
        let mut start = 0;
        while start < shape.items {
            let end = (start + shape.rows).min(shape.items);
            acts.clear();
            acts.extend((start..end).map(|at| {
                let item = item_of(system, at);
                act(
                    shape.mix,
                    step,
                    item,
                    known,
                    drawn(&world.random(), step, item),
                )
            }));
            let made: u32 = acts.iter().map(|act| creations(*act)).sum();
            handles.clear();
            handles.resize(made as usize, EntityHandle::DANGLING);
            world.reserve_entities(&mut handles)?;
            let mut reserved = handles.iter().copied();
            for act in &acts {
                apply_now(world, keys, *act, &mut reserved)?;
            }
            start = end;
        }
    }
    Ok(())
}

/// A world with its census, its writers and its lanes.
pub fn deferred_world(
    chunk: u32,
    systems: u32,
    lanes: u32,
) -> Result<(World, Census, Vec<WriterId>), EcsError> {
    deferred_world_of(&crate::support::types()?, chunk, systems, lanes)
}

/// `deferred_world`, of the types `types`.
pub fn deferred_world_of(
    types: &t3dd_ecs::FrozenTypes,
    chunk: u32,
    systems: u32,
    lanes: u32,
) -> Result<(World, Census, Vec<WriterId>), EcsError> {
    deferred_world_with(types, &crate::support::rules(chunk), systems, lanes)
}

/// `deferred_world`, of the types `types` and the rules `rules`.
pub fn deferred_world_with(
    types: &t3dd_ecs::FrozenTypes,
    rules: &t3dd_ecs::EcsRules,
    systems: u32,
    lanes: u32,
) -> Result<(World, Census, Vec<WriterId>), EcsError> {
    let mut world = World::new(types, rules)?;
    let (census, observer) = Census::new();
    world.add_structure_observer(observer);
    world.set_lanes(lanes)?;
    let writers = (0..systems)
        .map(|system| world.add_writer(SystemId(NodeRank(system + 1))))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((world, census, writers))
}

#[test]
fn deferred_application_matches_the_naive_model() -> Outcome {
    let shapes = [
        Shape {
            mix: Mix::All,
            items: 120,
            rows: 16,
            lanes: 3,
            backwards: true,
        },
        Shape {
            mix: Mix::All,
            items: 120,
            rows: 1,
            lanes: 1,
            backwards: false,
        },
        Shape {
            mix: Mix::Groups,
            items: 100,
            rows: 7,
            lanes: 2,
            backwards: true,
        },
        Shape {
            mix: Mix::Links,
            items: 100,
            rows: 9,
            lanes: 2,
            backwards: true,
        },
    ];
    for chunk in CHUNK_SIZES {
        for shape in shapes {
            let (mut deferred, census, writers) = deferred_world(chunk, 2, shape.lanes)?;
            let keys = Keys::of(&deferred)?;
            let mut naive = world(chunk)?;
            let (naive_census, observer) = Census::new();
            naive.add_structure_observer(observer);
            for step in 0..40 {
                let known = census.live();
                assert_eq!(known, naive_census.live(), "step {step}");
                write_step(&mut deferred, &keys, &writers, step, shape, &known)?;
                deferred.write_queued_now()?;
                naive_step(&mut naive, &keys, 2, step, shape, &known)?;
                assert_eq!(
                    deferred.fingerprint(FingerprintForm::Layout)?,
                    naive.fingerprint(FingerprintForm::Layout)?,
                    "step {step}"
                );
                assert_eq!(
                    deferred.fingerprint(FingerprintForm::Content)?,
                    naive.fingerprint(FingerprintForm::Content)?,
                    "step {step}"
                );
            }
            // The script reached what its mix makes: many entities, links, keyed values.
            let status = deferred.status()?;
            assert!(status.entities > 20, "{status:?}");
            if shape.mix != Mix::Groups {
                assert!(status.links > 0, "{status:?}");
            }
            if shape.mix == Mix::All {
                assert!(
                    status.keyed_values > 0 && status.archetypes > 8,
                    "{status:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_change_is_seen_only_after_its_application() -> Outcome {
    let (mut world, _, writers) = deferred_world(4096, 1, 1)?;
    let writer = writers[0];
    let kept = world.create_now(&mut Bundle::at(1.0))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(kept, Velocity { x: 2.0 });
        deferred.create(&mut Bundle::at(3.0));
    })?;
    // Recorded, not applied: the world is as it was.
    let velocity = type_key::<Velocity>(&world)?;
    assert!(!world.has(kept, velocity)?);
    assert_eq!(world.status()?.entities, 1);
    let report = world.write_queued_now()?;
    assert_eq!(report.created, 1);
    assert_eq!(report.refused, 0);
    assert!(world.has(kept, velocity)?);
    assert_eq!(reflected::<Velocity>(&world, kept)?, Velocity { x: 2.0 });
    assert_eq!(world.status()?.entities, 2);
    // Applied once: a second application has nothing to do.
    assert_eq!(world.write_queued_now()?.created, 0);
    Ok(())
}

#[test]
fn pending_entities_take_their_handles_in_order() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 2)?;
    let writer = writers[0];
    let aimer = world.create_now(&mut Bundle {
        aims: Some(Aims::default()),
        ..Bundle::at(0.0)
    })?;
    let keys = Keys::of(&world)?;
    world.begin_writes(writer, 2)?;
    // The second block is written first, on another lane: the order is the blocks'.
    world.write_deferred(writer, 1, 1, &mut |deferred| {
        deferred.create(&mut Bundle::at(2.0));
    })?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        let first = deferred.create(&mut Bundle::at(1.0));
        // A value given to the entity not created yet, and a reference to it.
        deferred.insert(first, Velocity { x: 5.0 });
        deferred.set_ref(aimer, keys.aims, keys.target, first);
    })?;
    world.write_queued_now()?;
    let live = census.live();
    assert_eq!(live.len(), 3);
    let (first, second) = (live[1], live[2]);
    assert_eq!(reflected::<Position>(&world, first)?.x, 1.0);
    assert_eq!(reflected::<Position>(&world, second)?.x, 2.0);
    assert_eq!(reflected::<Velocity>(&world, first)?, Velocity { x: 5.0 });
    assert_eq!(reflected::<Aims>(&world, aimer)?.target, first);
    Ok(())
}

#[test]
fn a_block_extended_below_its_highest_row_is_sorted_whole() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 1)?;
    let writer = writers[0];
    world.begin_writes(writer, 1)?;
    // The first call goes down (5 then 1), the second stays above its last row but below
    // its highest (3).
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        assert_eq!(deferred.at_row(5), Ok(()));
        deferred.create(&mut Bundle::at(5.0));
        assert_eq!(deferred.at_row(1), Ok(()));
        deferred.create(&mut Bundle::at(1.0));
    })?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        assert_eq!(deferred.at_row(3), Ok(()));
        deferred.create(&mut Bundle::at(3.0));
    })?;
    world.write_queued_now()?;
    let order: Vec<f32> = census
        .live()
        .into_iter()
        .map(|entity| reflected::<Position>(&world, entity).map(|position| position.x))
        .collect::<Result<_, _>>()?;
    assert_eq!(order, [1.0, 3.0, 5.0]);
    Ok(())
}

#[test]
fn a_block_written_in_two_calls_keeps_the_order_of_its_rows() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 1)?;
    let writer = writers[0];
    world.begin_writes(writer, 1)?;
    let mut first = None;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        assert_eq!(deferred.at_row(3), Ok(()));
        first = Some(deferred.create(&mut Bundle::at(3.0)));
    })?;
    let first = first.ok_or("first")?;
    // The same block again, its rows before the first call's: sorted with it, whatever the
    // cut of the calls; and the entity the first call created is of this block.
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        assert_eq!(deferred.at_row(1), Ok(()));
        deferred.create(&mut Bundle::at(1.0));
        assert_eq!(deferred.at_row(2), Ok(()));
        deferred.create(&mut Bundle::at(2.0));
        assert_eq!(deferred.at_row(4), Ok(()));
        deferred.insert(first, Velocity { x: 9.0 });
    })?;
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (3, 0));
    let order: Vec<f32> = census
        .live()
        .into_iter()
        .map(|entity| reflected::<Position>(&world, entity).map(|position| position.x))
        .collect::<Result<_, _>>()?;
    assert_eq!(order, [1.0, 2.0, 3.0]);
    let made = *census.live().last().ok_or("made")?;
    assert_eq!(reflected::<Velocity>(&world, made)?, Velocity { x: 9.0 });
    Ok(())
}

#[test]
fn a_block_refused_leaves_nothing_in_its_lane() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 2)?;
    let writer = writers[0];
    world.begin_writes(writer, 2)?;
    let mut called = 0;
    // A block out of the plan of the round: refused before the task writes anything.
    let past = world.write_deferred(writer, 0, 2, &mut |deferred| {
        called += 1;
        deferred.create(&mut Bundle::at(9.0));
    });
    assert_eq!(past, Err(EcsError::NoSuchRow));
    // The block 0 taken by the lane 1: the lane 0 is refused it.
    world.write_deferred(writer, 1, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(1.0));
    })?;
    let taken = world.write_deferred(writer, 0, 0, &mut |deferred| {
        called += 1;
        deferred.create(&mut Bundle::at(9.0));
    });
    assert_eq!(taken, Err(EcsError::Busy));
    assert_eq!(called, 0);
    // The lane 0 is still free for its own block, written just after: nothing refused was
    // left in it, so its block starts where the lane is.
    world.write_deferred(writer, 0, 1, &mut |deferred| {
        deferred.create(&mut Bundle::at(2.0));
    })?;
    world.write_deferred(writer, 0, 1, &mut |deferred| {
        deferred.create(&mut Bundle::at(3.0));
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.created, 3);
    let mut seen: Vec<f32> = census
        .live()
        .into_iter()
        .map(|entity| reflected::<Position>(&world, entity).map(|position| position.x))
        .collect::<Result<_, _>>()?;
    seen.sort_by(f32::total_cmp);
    assert_eq!(seen, [1.0, 2.0, 3.0]);
    Ok(())
}

#[test]
fn a_pending_entity_of_another_block_is_refused() -> Outcome {
    let (mut world, _, writers) = deferred_world(4096, 1, 1)?;
    let writer = writers[0];
    world.begin_writes(writer, 2)?;
    let mut made = None;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        made = Some(deferred.create(&mut Bundle::at(1.0)));
    })?;
    let made = made.ok_or("made")?;
    world.write_deferred(writer, 0, 1, &mut |deferred| {
        deferred.insert(made, Velocity { x: 1.0 });
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.created, 1);
    assert_eq!(report.refused, 1);
    assert_eq!(world.status()?.deferred_refused, 1);
    Ok(())
}

#[test]
fn a_stale_entity_is_refused_and_counted() -> Outcome {
    let (mut world, _, writers) = deferred_world(4096, 1, 1)?;
    let writer = writers[0];
    let gone = world.create_now(&mut Bundle::at(1.0))?;
    world.destroy_now(gone)?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(gone, Velocity { x: 1.0 });
        // A destruction of an entity already gone does nothing, and is no fault.
        deferred.destroy(gone);
    })?;
    let report = world.write_queued_now()?;
    assert_eq!(report.refused, 1);
    assert_eq!(report.destroyed, 0);
    assert_eq!(world.status()?.deferred_refused, 1);
    Ok(())
}

#[test]
fn a_round_waits_for_its_application() -> Outcome {
    let (mut world, _, writers) = deferred_world(4096, 1, 1)?;
    let writer = writers[0];
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(1.0));
    })?;
    // The next round of the same writer before the application: refused.
    assert_eq!(world.begin_writes(writer, 1), Err(EcsError::Busy));
    world.write_queued_now()?;
    world.begin_writes(writer, 1)?;
    Ok(())
}

#[test]
fn a_round_left_empty_closes_at_the_next_point() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 2, 1)?;
    let (writer, other) = (writers[0], writers[1]);
    // A round begun, its block written with nothing: still open, a second round is refused
    // until a point of application.
    rounds_left_empty(&mut world, &[writer])?;
    assert_eq!(world.begin_writes(writer, 1), Err(EcsError::Busy));
    // The point has nothing to apply; it closes the round, which begins again.
    assert_eq!(world.write_queued_now()?, Default::default());
    world.begin_writes(writer, 1)?;
    // A record after the quiet point waits for the next one, which applies it.
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(1.0));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    assert_eq!(census.live().len(), 1);
    // A refusal alone waits as well (a type of another build): the point counts it.
    world.begin_writes(other, 1)?;
    world.write_deferred(other, 0, 0, &mut |deferred| {
        deferred.unrelate::<crate::support::Tag>(EntityHandle::DANGLING, EntityHandle::DANGLING);
    })?;
    assert_eq!(world.write_queued_now()?.refused, 1);
    Ok(())
}

#[test]
fn abandon_step_empties_the_lanes() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 1, 2)?;
    let writer = writers[0];
    world.open_step(
        t3dd_ecs::test_support::step_versions(10, 4),
        crate::track::next(&world),
    )?;
    world.begin_writes(writer, 2)?;
    for block in 0..2 {
        world.write_deferred(writer, block, block, &mut |deferred| {
            deferred.create(&mut Bundle::at(1.0));
        })?;
    }
    // The run failed: its changes go, the lanes stay ready.
    world.abandon_step();
    let report = world.write_queued_now()?;
    assert_eq!(report.created, 0);
    assert!(census.live().is_empty());
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut Bundle::at(2.0));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    Ok(())
}

/// A writer and a population that cycle: each round creates and destroys as many entities,
/// moves rows between archetypes and groups, makes and undoes links.
fn cycle(
    world: &mut World,
    keys: &Keys,
    writer: WriterId,
    census: &Census,
    known: &mut Vec<EntityHandle>,
    round: u64,
) -> Result<(), EcsError> {
    census.live_into(known);
    world.begin_writes(writer, 4)?;
    for block in 0..4_u32 {
        let known: &[EntityHandle] = known;
        world.write_deferred(writer, block % 2, block, &mut |deferred| {
            for at in 0..16_u32 {
                assert_eq!(deferred.at_row(at), Ok(()));
                let entity = known[((block * 16 + at) as usize + round as usize) % known.len()];
                match at % 8 {
                    0 => {
                        deferred.create(&mut Bundle::at(1.0));
                    }
                    1 => deferred.destroy(entity),
                    2 => deferred.insert(entity, Velocity { x: 1.0 }),
                    3 => deferred.remove(entity, keys.velocity),
                    4 => deferred.insert(entity, crate::support::Cell(at % 3)),
                    5 => deferred.insert(entity, crate::support::Mood { level: 1.0 }),
                    6 => deferred.relate(entity, known[0], crate::support::Holds),
                    _ => deferred.unrelate::<crate::support::Holds>(entity, known[0]),
                }
            }
        })?;
    }
    Ok(())
}

/// The allocations of one application once the world is warm (the lanes, the steps of the
/// stores, the chunks of each archetype at their size), with the check of the records `check`
/// plugged; and what it applied.
pub fn warm_application(
    check: Option<Box<dyn t3dd_ecs::deferred::RecordCheck>>,
) -> Outcome<(u64, t3dd_ecs::ApplyReport)> {
    let (mut world, census, writers) = deferred_world(4096, 1, 2)?;
    world.set_record_check(check);
    let keys = Keys::of(&world)?;
    let writer = writers[0];
    for at in 0..256_u16 {
        world.create_now(&mut Bundle::at(f32::from(at)))?;
    }
    let mut known = Vec::with_capacity(1024);
    for round in 0..200 {
        cycle(&mut world, &keys, writer, &census, &mut known, round)?;
        world.write_queued_now()?;
    }
    let mut outcome = Ok(Default::default());
    cycle(&mut world, &keys, writer, &census, &mut known, 200)?;
    let allocations = allocation_counter::measure(|| {
        outcome = world.write_queued_now();
    })
    .count_total;
    Ok((allocations, outcome?))
}

/// Begins a round of each writer of `writers` and writes one block of each with nothing.
fn rounds_left_empty(world: &mut World, writers: &[WriterId]) -> Result<(), EcsError> {
    for &writer in writers {
        world.begin_writes(writer, 4)?;
        world.write_deferred(writer, 0, 0, &mut |_| {})?;
    }
    Ok(())
}

/// Once the world is warm, nothing allocates: a point of application of three writers on two
/// lanes, a point of two of them whose round the third left empty, a quiet point after rounds
/// begun and left empty, and a quiet point without a round.
#[test]
fn points_of_many_writers_allocate_nothing() -> Outcome {
    let (mut world, census, writers) = deferred_world(4096, 3, 2)?;
    let keys = Keys::of(&world)?;
    for at in 0..256_u16 {
        world.create_now(&mut Bundle::at(f32::from(at)))?;
    }
    let mut known = Vec::with_capacity(1024);
    let (written, left_open) = writers.split_at(2);
    for round in 0..200 {
        for &writer in &writers {
            cycle(&mut world, &keys, writer, &census, &mut known, round)?;
        }
        world.write_queued_now()?;
        for &writer in written {
            cycle(&mut world, &keys, writer, &census, &mut known, round)?;
        }
        rounds_left_empty(&mut world, left_open)?;
        world.write_queued_now()?;
        rounds_left_empty(&mut world, &writers)?;
        world.write_queued_now()?;
        world.write_queued_now()?;
    }
    for &writer in &writers {
        cycle(&mut world, &keys, writer, &census, &mut known, 200)?;
    }
    let mut applied = Ok(Default::default());
    let full = allocation_counter::measure(|| applied = world.write_queued_now()).count_total;
    let applied = applied?;
    assert!(applied.created > 0 && applied.destroyed > 0 && applied.row_moves > 0);
    // A point of two writers written and one whose round is left open: the round closes.
    for &writer in written {
        cycle(&mut world, &keys, writer, &census, &mut known, 200)?;
    }
    rounds_left_empty(&mut world, left_open)?;
    let mut mixed_applied = Ok(Default::default());
    let mixed =
        allocation_counter::measure(|| mixed_applied = world.write_queued_now()).count_total;
    assert!(mixed_applied?.created > 0);
    rounds_left_empty(&mut world, &writers)?;
    let mut closed = Ok(Default::default());
    let left_empty = allocation_counter::measure(|| closed = world.write_queued_now()).count_total;
    assert_eq!(closed?, Default::default());
    let mut bare = Ok(Default::default());
    let quiet = allocation_counter::measure(|| bare = world.write_queued_now()).count_total;
    assert_eq!(bare?, Default::default());
    assert_eq!((full, mixed, left_empty, quiet), (0, 0, 0, 0));
    Ok(())
}

/// One round of `writer` of one block, `write`, then its application.
fn one_round(
    world: &mut World,
    writer: WriterId,
    write: &mut dyn FnMut(&mut t3dd_ecs::DeferredWriter<'_>),
) -> Result<t3dd_ecs::ApplyReport, EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, write)?;
    world.write_queued_now()
}

/// The task of a system writes without allocating once each queue of its lane is made: a
/// block that fills seven queues of values and five of events, made by earlier rounds that
/// filled at most two of each at once, names each in its lane, and its records, its items
/// and its values take the room earlier rounds left. Measured at the first block that names
/// more queues than any before, and more than the four places a first push gives a list: a
/// list of the queues filled, of values or of events, that grew on demand would grow here,
/// whatever the rounds before.
#[test]
fn writes_of_a_system_allocate_nothing_once_its_queues_are_made() -> Outcome {
    use crate::support::{Chirp, Hum, Knock, Ping, Whistle};
    let types = crate::support::types_with_signals()?;
    let (mut world, _, writers) = deferred_world_of(&types, 4096, 1, 1)?;
    let writer = writers[0];
    let _readers = (
        world.add_event_reader::<Ping>("test.ping")?,
        world.add_event_reader::<Chirp>("test.chirp")?,
        world.add_event_reader::<Hum>("test.hum")?,
        world.add_event_reader::<Knock>("test.knock")?,
        world.add_event_reader::<Whistle>("test.whistle")?,
    );
    let mut entities = Vec::with_capacity(16);
    for at in 0..16_u16 {
        entities.push(world.create_now(&mut Bundle::at(f32::from(at)))?);
    }
    // Sixteen records, items and values of each kind written: more than the block measured.
    one_round(&mut world, writer, &mut |deferred| {
        for (row, &entity) in (0_u32..).zip(&entities) {
            assert_eq!(deferred.at_row(row), Ok(()));
            deferred.insert(entity, Velocity { x: 1.0 });
            deferred.emit(crate::support::Ping { value: 1 });
            deferred.create(&mut Bundle::at(1.0));
        }
    })?;
    // Each other queue made by a round of its own.
    let entity = entities[0];
    one_round(&mut world, writer, &mut |deferred| {
        deferred.insert(entity, crate::support::Health(1));
    })?;
    one_round(&mut world, writer, &mut |deferred| {
        deferred.insert(entity, crate::support::Cell(1));
    })?;
    one_round(&mut world, writer, &mut |deferred| {
        deferred.insert(entity, crate::support::Mood { level: 1.0 });
    })?;
    one_round(&mut world, writer, &mut |deferred| {
        deferred.insert(entity, crate::support::Aims { target: entity });
    })?;
    one_round(&mut world, writer, &mut |deferred| {
        deferred.insert(entity, crate::support::Heavy::default());
    })?;
    one_round(&mut world, writer, &mut |deferred| deferred.emit(Chirp(1)))?;
    one_round(&mut world, writer, &mut |deferred| deferred.emit(Hum(1)))?;
    one_round(&mut world, writer, &mut |deferred| deferred.emit(Knock(1)))?;
    one_round(&mut world, writer, &mut |deferred| {
        deferred.emit(Whistle(1))
    })?;
    world.begin_writes(writer, 1)?;
    let mut written = Ok(());
    let allocations = allocation_counter::measure(|| {
        written = world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.insert(entity, Velocity { x: 2.0 });
            deferred.insert(entity, crate::support::Health(2));
            deferred.insert(entity, crate::support::Cell(2));
            deferred.insert(entity, crate::support::Mood { level: 2.0 });
            deferred.insert(entity, crate::support::Aims { target: entity });
            deferred.insert(entity, crate::support::Heavy::default());
            deferred.emit(Ping { value: 2 });
            deferred.emit(Chirp(2));
            deferred.emit(Hum(2));
            deferred.emit(Knock(2));
            deferred.emit(Whistle(2));
            deferred.create(&mut Bundle::at(2.0));
        });
    })
    .count_total;
    written?;
    assert_eq!(allocations, 0);
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (1, 0));
    Ok(())
}

#[test]
fn apply_plan_allocates_nothing() -> Outcome {
    let (allocations, report) = warm_application(None)?;
    assert!(report.created > 0 && report.destroyed > 0 && report.row_moves > 0);
    assert_eq!(allocations, 0);
    Ok(())
}
