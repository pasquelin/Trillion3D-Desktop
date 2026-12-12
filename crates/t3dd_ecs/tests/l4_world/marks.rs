//! The marks of the changes (docs/design/ecs.md §3.6, §12): a read marks nothing, a write that
//! changes nothing marks nothing, a tracked slice marks only the rows that change, rows
//! switched off are neither read nor marked; a chunk written far from its epoch rebases
//! without losing a change; every change of structure raises the versions of its types; a
//! chunk emptied then taken again starts without marks.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{Enabled, QueryState, Without};
use t3dd_ecs::{EcsError, EntityHandle, World};

use crate::support::{
    Bundle, Heading, Holds, Mood, Moving, Position, Velocity, changed, executed, in_node, nodes,
    step_versions, world,
};

/// A world of `count` entities with a position and a velocity, those of an even rank moving
/// at 1, the others still, made out of a step at version 0; then the node 2 of a step opened
/// at 10.
fn moving_world(count: u16) -> Result<World, EcsError> {
    let mut world = world(4096)?;
    for rank in 0..count {
        let speed = if rank % 2 == 0 { 1.0 } else { 0.0 };
        world.create_now(&mut Bundle::at(f32::from(rank)).velocity(speed))?;
    }
    in_node(&mut world, 10, 2)?;
    Ok(world)
}

/// The count of rows of each chunk of the rows of `Position`, in the order of the query.
fn chunk_lengths(world: &mut World) -> Result<Vec<usize>, EcsError> {
    let mut state = QueryState::<&Position>::new(world.types())?;
    let mut lengths = Vec::new();
    world
        .query(&mut state, WorldVersion(0))?
        .for_each_chunk(|view| lengths.push(view.len()))?;
    Ok(lengths)
}

#[test]
fn a_read_marks_nothing() -> Outcome {
    let mut world = moving_world(200)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let before = world.type_version(position)?;
    let mut state = QueryState::<&mut Position>::new(world.types())?;
    let mut sum = 0.0;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|row| sum += row.x)?;
    assert!(sum > 0.0);
    // Equal values written by `set_if_changed`: nothing marked either.
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            let same = *row;
            assert!(!row.set_if_changed(same));
        })?;
    assert_eq!(world.type_version(position)?, before);
    assert_eq!(changed(&world, position, WorldVersion(11))?, 0);
    // A value that differs: its row only, and the version of the type, once.
    let mut first = true;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                let moved = Position { x: -1.0, ..*row };
                assert!(row.set_if_changed(moved));
                first = false;
            }
        })?;
    assert_eq!(changed(&world, position, WorldVersion(11))?, 1);
    assert_eq!(world.type_version(position)?, WorldVersion(12));
    Ok(())
}

#[test]
fn tracked_write_marks_only_changes() -> Outcome {
    let mut world = moving_world(1000)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let mut integrate = QueryState::<(&mut Position, &Velocity)>::new(world.types())?;
    world
        .query(&mut integrate, WorldVersion(0))?
        .for_each_chunk(|view| {
            let (mut positions, velocities) = view.split();
            positions.write_tracked_with(velocities, |position, velocity| Position {
                x: position.x + velocity.x,
                ..*position
            });
        })?;
    // Half the bodies move: half the rows marked, the still ones not.
    assert_eq!(changed(&world, position, WorldVersion(11))?, 500);
    // The same values written back: nothing more, and no version raised.
    let mut still = QueryState::<&mut Velocity>::new(world.types())?;
    let before = world.type_version(velocity)?;
    world
        .query(&mut still, WorldVersion(0))?
        .for_each_chunk(|view| view.split().write_tracked(|row| *row))?;
    assert_eq!(world.type_version(velocity)?, before);
    assert_eq!(changed(&world, velocity, WorldVersion(11))?, 0);
    // A type marked by chunk read row by row through its tracked reference: nothing marked.
    let mut speed = 0.0;
    world
        .query(&mut still, WorldVersion(0))?
        .for_each(|row| speed += row.x)?;
    assert!(speed > 0.0);
    assert_eq!(world.type_version(velocity)?, before);
    assert_eq!(changed(&world, velocity, WorldVersion(11))?, 0);
    // A type marked by chunk: one row that changes marks its chunk, every row of it read as
    // changed by a reader that filters; every chunk holds a moving body here.
    world
        .query(&mut still, WorldVersion(0))?
        .for_each_chunk(|view| {
            view.split().write_tracked(|row| {
                if row.x > 0.5 {
                    Velocity { y: 1.0, ..*row }
                } else {
                    *row
                }
            });
        })?;
    assert_eq!(changed(&world, velocity, WorldVersion(11))?, 1000);
    Ok(())
}

#[test]
fn a_type_authored_alone_is_marked_by_row() -> Outcome {
    let mut world = world(4096)?;
    let heading = world.types().key_of::<Heading>().ok_or("heading")?;
    for rank in 0..300_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)).heading(0.0))?;
    }
    in_node(&mut world, 10, 2)?;
    let mut state = QueryState::<&mut Heading>::new(world.types())?;
    let mut first = true;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                row.angle = 1.0;
                first = false;
            }
        })?;
    // Its role marks it row by row: the row written, not its chunk.
    assert_eq!(changed(&world, heading, WorldVersion(11))?, 1);
    Ok(())
}

#[test]
fn rows_switched_off_are_neither_read_nor_marked() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let moving = world.types().key_of::<Moving>().ok_or("moving")?;
    let stays_on = |rank: usize| !rank.is_multiple_of(3);
    let mut on = Vec::new();
    for rank in 0..300_u16 {
        let entity = world.create_now(&mut Bundle::at(f32::from(rank)).moving())?;
        if stays_on(usize::from(rank)) {
            on.push(entity);
        } else {
            world.set_enabled_now(entity, moving, false)?;
        }
    }
    // The runs expected: one per stretch of rows switched on, cut where a chunk ends.
    let mut expected = 0;
    let mut first = 0;
    for length in chunk_lengths(&mut world)? {
        for rank in first..first + length {
            if stays_on(rank) && (rank == first || !stays_on(rank - 1)) {
                expected += 1;
            }
        }
        first += length;
    }
    assert_eq!(first, 300);
    in_node(&mut world, 10, 2)?;
    // A switch set to the state it has marks nothing.
    let before = world.type_version(moving)?;
    assert!(!world.set_enabled_now(*on.first().ok_or("on")?, moving, true)?);
    assert_eq!(world.type_version(moving)?, before);
    let mut state = QueryState::<&mut Position, Enabled<Moving>>::new(world.types())?;
    let mut seen: Vec<EntityHandle> = Vec::new();
    let mut runs = 0;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each_run(|view| {
            runs += 1;
            seen.extend_from_slice(view.entities());
            for row in view.split().write_all() {
                row.y += 1.0;
            }
        })?;
    assert_eq!(seen, on);
    assert_eq!(runs, expected);
    assert_eq!(changed(&world, position, WorldVersion(11))?, 200);
    Ok(())
}

#[test]
fn a_switch_flipped_marks_its_chunk() -> Outcome {
    let mut world = world(4096)?;
    let moving = world.types().key_of::<Moving>().ok_or("moving")?;
    let mut bodies = Vec::new();
    for rank in 0..10_u16 {
        bodies.push(world.create_now(&mut Bundle::at(f32::from(rank)).moving())?);
    }
    in_node(&mut world, 10, 2)?;
    assert!(world.set_enabled_now(*bodies.first().ok_or("body")?, moving, false)?);
    // The version of the type, and the mark of the chunk of the row (a switch is marked by
    // chunk here): a reader since before sees the whole chunk, a reader since after none.
    assert_eq!(world.type_version(moving)?, WorldVersion(12));
    let report = world
        .changed_rows(moving, WorldVersion(11))
        .for_each(&mut |_, _| {})?;
    assert_eq!((report.chunks_read, report.rows_read), (1, 10));
    assert_eq!(changed(&world, moving, WorldVersion(12))?, 0);
    Ok(())
}

#[test]
fn a_raw_slice_marks_its_whole_chunk() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let mut first = None;
    for rank in 0..300_u16 {
        let entity = world.create_now(&mut Bundle::at(f32::from(rank)))?;
        first.get_or_insert(entity);
    }
    let lengths = chunk_lengths(&mut world)?;
    assert!(lengths.len() > 1, "{lengths:?}");
    // A step gone: the boundary is at 5, the version a share writes at out of a step.
    world.open_step(nodes(1), crate::track::next(&world))?;
    world.written_in(nodes(1), &executed(&[]));
    let place = world.place(first.ok_or("first")?)?;
    let version = world.version();
    {
        let mut binding = world.storage_binding()?;
        let share = binding.share();
        let store = share.read_store(position)?;
        let mut rows = store.block_mut::<Position>(place.archetype, place.block, version)?;
        if let Some(row) = rows.first_mut() {
            row.z = 9.0;
        }
    }
    // Every row of the first chunk, written whole; the other chunks not.
    let whole = u64::try_from(*lengths.first().ok_or("chunk")?)?;
    assert_eq!(changed(&world, position, WorldVersion(4))?, whole);
    assert_eq!(world.type_version(position)?, WorldVersion(5));
    Ok(())
}

#[test]
fn rebase_loses_nothing() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let mut bodies = Vec::new();
    for rank in 0..800_u16 {
        bodies.push(world.create_now(&mut Bundle::at(f32::from(rank)))?);
    }
    let (a, b, d) = (
        *bodies.first().ok_or("a")?,
        *bodies.get(1).ok_or("b")?,
        *bodies.get(2).ok_or("d")?,
    );
    assert_eq!(world.place(a)?.block, world.place(b)?.block);
    assert_eq!(world.place(a)?.block, world.place(d)?.block);
    let lengths = chunk_lengths(&mut world)?;
    let first_chunk = u64::try_from(*lengths.first().ok_or("chunk")?)?;
    assert!(lengths.len() >= 3, "{lengths:?}");
    // Rows of a second archetype, never written: their column is skipped by its version.
    for rank in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)).frozen())?;
    }
    let mut state = QueryState::<&mut Position>::new(world.types())?;
    let mut write_one = |world: &mut World, base: u64, which: EntityHandle| -> Outcome {
        world.open_step(nodes(base), crate::track::next(world))?;
        let mut rank = 0;
        let place = world.place(which)?.row_in_block;
        world
            .query(&mut state, WorldVersion(0))?
            .for_each(|mut row| {
                if rank == place {
                    row.x += 1.0;
                }
                rank += 1;
            })?;
        world.written_in(nodes(base), &executed(&[]));
        Ok(())
    };
    // The row A of the first chunk written below 2³² versions from its epoch, the row B of
    // the same chunk past them: the chunk rebases at B, 2³¹ versions back, and keeps A exact.
    let at_a = 3_u64 << 30;
    let at_b = 9_u64 << 29;
    write_one(&mut world, at_a, a)?;
    write_one(&mut world, at_b, b)?;
    // A reader from before A sees both; a reader from A sees B; a reader from B sees none.
    assert_eq!(changed(&world, position, WorldVersion(at_a - 1))?, 2);
    assert_eq!(changed(&world, position, WorldVersion(at_a))?, 1);
    assert_eq!(changed(&world, position, WorldVersion(at_b))?, 0);
    // D written between the two epochs, then A again 2³² versions past the new epoch: a
    // second rebase, to B's version; D, kept strictly after it, stays exact.
    let at_d = 10_u64 << 29;
    let at_c = 13_u64 << 29;
    write_one(&mut world, at_d, d)?;
    write_one(&mut world, at_c, a)?;
    assert_eq!(changed(&world, position, WorldVersion(at_d - 1))?, 2);
    assert_eq!(changed(&world, position, WorldVersion(at_d))?, 1);
    assert_eq!(changed(&world, position, WorldVersion(at_b))?, 2);
    assert_eq!(changed(&world, position, WorldVersion(at_c))?, 0);
    // The rows of the first chunk never written read as changed at its epoch, the version of
    // B, for an idle reader only; in the chunks never written, none of the rows reads as
    // changed, whatever the reader. Every chunk of the column written has its marks read; the
    // column of the archetype never written, none.
    assert_eq!(
        changed(&world, position, WorldVersion(at_b - 1))?,
        first_chunk
    );
    let report = world
        .changed_rows(position, WorldVersion(1))
        .for_each(&mut |_, _| {})?;
    let chunks = u64::try_from(lengths.len())?;
    assert_eq!(
        (report.chunks_read, report.rows_read),
        (chunks, first_chunk)
    );
    Ok(())
}

#[test]
fn type_versions_follow_the_structure() -> Outcome {
    let mut world = world(4096)?;
    let types = world.types();
    let position = types.key_of::<Position>().ok_or("position")?;
    let velocity = types.key_of::<Velocity>().ok_or("velocity")?;
    let mood = types.key_of::<Mood>().ok_or("mood")?;
    let holds = types.key_of::<Holds>().ok_or("holds")?;
    let holder = world.create_now(&mut Bundle::at(0.0))?;
    let target = world.create_now(&mut Bundle::at(1.0))?;
    // A step of ten nodes: one change per node.
    world.open_step(step_versions(10, 10), crate::track::next(&world))?;
    let at = |world: &mut World, node: u64| world.enter_node(WorldVersion(10 + node));
    at(&mut world, 1)?;
    world.insert_now(holder, Velocity::default())?;
    assert_eq!(world.type_version(velocity)?, WorldVersion(11));
    assert_eq!(world.type_version(position)?, WorldVersion(11));
    at(&mut world, 2)?;
    world.remove_now(holder, velocity)?;
    assert_eq!(world.type_version(velocity)?, WorldVersion(12));
    at(&mut world, 3)?;
    world.relate_now(holds, holder, target, &Holds)?;
    assert_eq!(world.type_version(holds)?, WorldVersion(13));
    at(&mut world, 4)?;
    assert!(world.unrelate_now(holds, holder, target)?);
    assert_eq!(world.type_version(holds)?, WorldVersion(14));
    at(&mut world, 5)?;
    world.insert_now(holder, Mood { level: 1.0 })?;
    assert_eq!(world.type_version(mood)?, WorldVersion(15));
    at(&mut world, 6)?;
    world.remove_now(holder, mood)?;
    assert_eq!(world.type_version(mood)?, WorldVersion(16));
    at(&mut world, 7)?;
    world.destroy_now(target)?;
    assert_eq!(world.type_version(position)?, WorldVersion(17));
    at(&mut world, 8)?;
    world.create_now(&mut Bundle::at(2.0))?;
    assert_eq!(world.type_version(position)?, WorldVersion(18));
    // A change refused changes nothing, and raises nothing.
    at(&mut world, 9)?;
    assert!(world.remove_now(holder, velocity).is_err());
    assert_eq!(world.type_version(velocity)?, WorldVersion(12));
    assert_eq!(world.type_version(position)?, WorldVersion(18));
    Ok(())
}

#[test]
fn a_chunk_emptied_then_taken_again_starts_unmarked() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    // Bodies with a velocity, their positions last changed at 20.
    in_node(&mut world, 20, 0)?;
    let mut movers = Vec::new();
    for rank in 0..50_u16 {
        movers.push(world.create_now(&mut Bundle::at(f32::from(rank)).velocity(1.0))?);
    }
    world.written_in(nodes(20), &executed(&[]));
    // Bodies without one, in one chunk, written whole by a raw slice at 500.
    in_node(&mut world, 30, 1)?;
    let mut still = Vec::new();
    for rank in 0..50_u16 {
        still.push(world.create_now(&mut Bundle::at(f32::from(rank)))?);
    }
    world.written_in(nodes(30), &executed(&[]));
    let mut raw = QueryState::<&mut Position, Without<Velocity>>::new(world.types())?;
    in_node(&mut world, 500, 0)?;
    world
        .query(&mut raw, WorldVersion(0))?
        .for_each_chunk(|view| {
            view.split().write_all();
        })?;
    world.written_in(nodes(500), &executed(&[]));
    // That chunk empties, then the bodies with a velocity lose it and come into it, with
    // the marks of their rows.
    in_node(&mut world, 600, 0)?;
    for &entity in &still {
        world.destroy_now(entity)?;
    }
    for &entity in &movers {
        world.remove_now(entity, velocity)?;
    }
    world.written_in(nodes(600), &executed(&[]));
    // A reader from 100 sees none of them: the write at 500 went with the rows it marked.
    assert_eq!(changed(&world, position, WorldVersion(100))?, 0);
    assert_eq!(changed(&world, position, WorldVersion(19))?, 50);
    Ok(())
}

#[test]
fn an_older_row_moved_into_a_chunk_taken_again_keeps_its_mark() -> Outcome {
    let mut world = world(4096)?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    // A body whose position last changed at 3, in the archetype with a velocity.
    in_node(&mut world, 3, 0)?;
    let old = world.create_now(&mut Bundle::at(0.0).velocity(1.0))?;
    world.written_in(nodes(3), &executed(&[]));
    // A chunk of positions alone, emptied.
    in_node(&mut world, 10, 0)?;
    let gone = world.create_now(&mut Bundle::at(1.0))?;
    world.destroy_now(gone)?;
    world.written_in(nodes(10), &executed(&[]));
    // Taken again by a creation at 100, then by the old body, moved in.
    in_node(&mut world, 100, 0)?;
    world.create_now(&mut Bundle::at(2.0))?;
    world.remove_now(old, velocity)?;
    world.written_in(nodes(100), &executed(&[]));
    // A reader from 50 sees the creation only: the body moved in still dates from 3.
    assert_eq!(changed(&world, position, WorldVersion(50))?, 1);
    assert_eq!(changed(&world, position, WorldVersion(2))?, 2);
    Ok(())
}

#[test]
fn a_chunk_taken_again_keeps_marks_up_to_two_to_the_31_back() -> Outcome {
    let mut world = world(4096)?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    // The same, far past 2³¹ versions: the body at 3 × 2³¹, the chunk taken again 2³⁰
    // versions later. Its epoch starts 2³¹ before the creation, and the body stays exact.
    let old_at = 3_u64 << 31;
    let again_at = old_at + (1 << 30);
    in_node(&mut world, old_at, 0)?;
    let old = world.create_now(&mut Bundle::at(0.0).velocity(1.0))?;
    world.written_in(nodes(old_at), &executed(&[]));
    in_node(&mut world, old_at + 10, 0)?;
    let gone = world.create_now(&mut Bundle::at(1.0))?;
    world.destroy_now(gone)?;
    world.written_in(nodes(old_at + 10), &executed(&[]));
    in_node(&mut world, again_at, 0)?;
    world.create_now(&mut Bundle::at(2.0))?;
    world.remove_now(old, velocity)?;
    world.written_in(nodes(again_at), &executed(&[]));
    assert_eq!(changed(&world, position, WorldVersion(old_at + 1))?, 1);
    assert_eq!(changed(&world, position, WorldVersion(old_at - 1))?, 2);
    Ok(())
}
