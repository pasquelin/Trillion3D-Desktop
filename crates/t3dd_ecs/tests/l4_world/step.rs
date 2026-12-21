//! The step of a world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, §3.9, §12): opened by node 1, closed by the
//! node that reads the step's write summary or left after a fault; no share taken inside it,
//! none opened while a binding lives; "did the step write?" without a shared counter; the
//! boundary between two steps keeps a version of its own; the structure log keeps its window
//! and never loses a record in silence.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_ecs::change::{LogReaderId, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{EcsError, EntityHandle, World};
use t3dd_tasks::NodeRank;

use crate::support::{
    Bundle, Holds, Position, STRIDE, changed, executed, in_node, nodes, share_of, step_versions,
    world,
};

#[test]
fn storage_binding_refused_in_step() -> Outcome {
    let mut world = world(4096)?;
    world.open_step(nodes(10), crate::track::next(&world))?;
    assert!(matches!(
        world.storage_binding(),
        Err(EcsError::ShareInStep)
    ));
    assert_eq!(world.step(), Some(nodes(10)));
    // The write summary closes the step: a binding is taken again.
    world.written_in(nodes(10), &executed(&[]));
    assert_eq!(world.step(), None);
    assert_eq!(world.version(), WorldVersion(14));
    drop(world.storage_binding()?);
    Ok(())
}

#[test]
fn step_refused_while_binding_open() -> Outcome {
    let mut world = world(4096)?;
    let binding = world.storage_binding()?;
    // The step is neither played nor opened: nothing to close.
    assert_eq!(
        world.open_step(nodes(10), crate::track::next(&world)),
        Err(EcsError::BindingOpen)
    );
    assert_eq!(world.step(), None);
    drop(binding);
    world.open_step(nodes(10), crate::track::next(&world))?;
    // A step does not open twice.
    assert_eq!(
        world.open_step(nodes(15), crate::track::next(&world)),
        Err(EcsError::StepOpen)
    );
    Ok(())
}

#[test]
fn abandoned_step_leaves_step_state() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    world.declare_node_writes(NodeRank(2), &[position])?;
    // Out of a step, nothing changes.
    world.abandon_step();
    assert_eq!(world.version(), WorldVersion(0));
    in_node(&mut world, 10, 2)?;
    world.create_now(&mut Bundle::at(1.0))?;
    // A run that fails: the step is left without its write summary.
    world.abandon_step();
    assert_eq!(world.step(), None);
    assert_eq!(world.version(), WorldVersion(14));
    drop(world.storage_binding()?);
    // The next step starts after the boundary of the abandoned one, never before.
    assert_eq!(
        world.open_step(nodes(12), crate::track::next(&world)),
        Err(EcsError::VersionOutOfStep)
    );
    assert_eq!(
        world.open_step(nodes(14), crate::track::next(&world)),
        Err(EcsError::VersionOutOfStep)
    );
    world.open_step(nodes(15), crate::track::next(&world))?;
    // What the abandoned step wrote is not the next step's.
    assert!(!world.written_in(nodes(15), &executed(&[2, 3])));
    Ok(())
}

#[test]
fn versions_never_go_back() -> Outcome {
    let mut world = world(4096)?;
    // Out of a step, no node is entered.
    assert_eq!(
        world.enter_node(WorldVersion(12)),
        Err(EcsError::VersionOutOfStep)
    );
    assert_eq!(world.version(), WorldVersion(0));
    // A step holds one version at least, after the boundary.
    assert_eq!(
        world.open_step(step_versions(10, 0), crate::track::next(&world)),
        Err(EcsError::VersionOutOfStep)
    );
    assert_eq!(
        world.open_step(nodes(0), crate::track::next(&world)),
        Err(EcsError::VersionOutOfStep)
    );
    in_node(&mut world, 10, 2)?;
    assert_eq!(
        world.enter_node(WorldVersion(11)),
        Err(EcsError::VersionOutOfStep)
    );
    assert_eq!(
        world.enter_node(WorldVersion(14)),
        Err(EcsError::VersionOutOfStep)
    );
    assert_eq!(
        world.declare_node_writes(NodeRank(1), &[]),
        Err(EcsError::StepOpen)
    );
    Ok(())
}

/// A world where node 3 of the step of base 10 created one entity, the step then written.
fn written_at_ten() -> Outcome<World> {
    let mut world = world(4096)?;
    in_node(&mut world, 10, 3)?;
    world.create_now(&mut Bundle::at(0.0))?;
    world.written_in(nodes(10), &executed(&[3]));
    Ok(world)
}

#[test]
fn the_boundary_keeps_its_own_version() -> Outcome {
    let mut world = written_at_ten()?;
    // Out of a step, the version is the end of the last one: a change of the boundary is
    // marked at it, and no step holds it.
    assert_eq!(world.version(), WorldVersion(14));
    world.create_now(&mut Bundle::at(1.0))?;
    assert_eq!(
        world.open_step(nodes(14), crate::track::next(&world)),
        Err(EcsError::VersionOutOfStep)
    );
    in_node(&mut world, 15, 1)?;
    world.create_now(&mut Bundle::at(2.0))?;
    world.written_in(nodes(15), &executed(&[1]));
    // A reader at the last node of the first step reads the change of the boundary.
    let mut seen = Vec::new();
    let read = world.log_since(WorldVersion(13), &mut |version, _| seen.push(version))?;
    assert_eq!(seen, [WorldVersion(14), WorldVersion(16)]);
    assert_eq!(read.gap, None);
    // Past the window, the segment of the boundary goes: a gap that covers it, never a
    // silence.
    let mut base = 20;
    for _ in 0..40 {
        world.open_step(nodes(base), crate::track::next(&world))?;
        world.written_in(nodes(base), &executed(&[]));
        base += STRIDE;
    }
    let read = world.log_since(WorldVersion(13), &mut |_, _| {})?;
    assert_eq!(read.records, 0);
    let gap = read.gap.ok_or("no gap")?;
    assert!(gap.contains(WorldVersion(14)) && gap.contains(WorldVersion(16)));
    Ok(())
}

#[test]
fn a_reader_at_the_boundary_misses_nothing() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let body = world.create_now(&mut Bundle::at(0.0))?;
    let mut cursor = world.version();
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut base = 10;
    for round in 0..3_u64 {
        in_node(&mut world, base, 2)?;
        world
            .query(&mut writer, WorldVersion(0))?
            .for_each(|mut row| row.x += 1.0)?;
        world.create_now(&mut Bundle::at(1.0))?;
        world.written_in(nodes(base), &executed(&[2]));
        // Two commands of the boundary: one creates, one gives the first body a new position
        // (a value replaced, no record); then the reader, which keeps the current version.
        let boundary = world.version();
        world.create_now(&mut Bundle::at(2.0))?;
        world.insert_now(
            body,
            Position {
                x: -1.0,
                y: 0.0,
                z: 0.0,
            },
        )?;
        let mut records = Vec::new();
        world.log_since(cursor, &mut |version, _| records.push(version))?;
        let rows = changed(&world, position, cursor)?;
        // The creation of the step and the creation of the boundary, each once, at their
        // versions.
        assert_eq!(records, [WorldVersion(base + 2), boundary], "round {round}");
        // Before the step, one entity and two per round before: the step writes them all and
        // creates one, the boundary creates one and writes the first body again; each row
        // counted once.
        assert_eq!(rows, 3 + 2 * round, "round {round}");
        assert_eq!(world.version(), boundary);
        cursor = boundary;
        // The next step never holds the version of the boundary, which the reader keeps.
        assert_eq!(
            world.open_step(nodes(cursor.0), crate::track::next(&world)),
            Err(EcsError::VersionOutOfStep)
        );
        base = cursor.0 + 1;
    }
    Ok(())
}

/// A world of chunks of 4 KiB and 100 entities, placed at their ranks.
fn hundred_placed() -> Result<World, EcsError> {
    let mut world = world(4096)?;
    for rank in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    Ok(world)
}

#[test]
fn written_in_cases() -> Outcome {
    let mut world = hundred_placed()?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    world.declare_node_writes(NodeRank(2), &[position])?;
    // A second declaration of a rank replaces the first.
    world.declare_node_writes(NodeRank(3), &[position])?;
    world.declare_node_writes(NodeRank(3), &[])?;
    let share = share_of(&world)?;
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut base = 10;

    // Nothing runs: no.
    world.open_step(nodes(base), crate::track::next(&world))?;
    assert!(!world.written_in(nodes(base), &executed(&[])));
    base += STRIDE;

    // The rank 3 runs and writes a position it no longer declares: no, since its second
    // declaration replaced the first.
    in_node(&mut world, base, 3)?;
    let mut first = true;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                row.y += 1.0;
                first = false;
            }
        })?;
    assert!(!world.written_in(nodes(base), &executed(&[3])));
    base += STRIDE;

    // A system writes the same values back by a tracked slice: no.
    in_node(&mut world, base, 2)?;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each_chunk(|view| view.split().write_tracked(|row| *row))?;
    assert!(!world.written_in(nodes(base), &executed(&[2])));
    base += STRIDE;

    // One system writes one row: yes.
    in_node(&mut world, base, 2)?;
    let mut first = true;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                row.x += 1.0;
                first = false;
            }
        })?;
    assert!(world.written_in(nodes(base), &executed(&[2])));
    base += STRIDE;

    // Only a point of application changes the structure: yes.
    in_node(&mut world, base, 3)?;
    world.create_now(&mut Bundle::at(-1.0))?;
    assert!(world.written_in(nodes(base), &executed(&[3])));
    let created = base + 3;
    base += STRIDE;

    // A change of structure the log could not take, read elsewhere at that moment: yes.
    in_node(&mut world, base, 3)?;
    let mut made = Ok(EntityHandle::DANGLING);
    share.log_since(WorldVersion(created - 1), &mut |_, _| {
        made = world.create_now(&mut Bundle::at(-2.0));
    })?;
    made?;
    assert!(world.written_in(nodes(base), &executed(&[3])));
    base += STRIDE;

    // A step of many changes of structure, then a step without any: no.
    in_node(&mut world, base, 3)?;
    for _ in 0..1000 {
        let entity = world.create_now(&mut Bundle::at(0.0))?;
        world.destroy_now(entity)?;
    }
    assert!(world.written_in(nodes(base), &executed(&[3])));
    base += STRIDE;

    // Nothing again: no; the writes of the steps before are not this step's.
    world.open_step(nodes(base), crate::track::next(&world))?;
    assert!(!world.written_in(nodes(base), &executed(&[2, 3])));
    Ok(())
}

#[test]
fn clear_node_writes_forgets_the_declared_writers() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    world.create_now(&mut Bundle::at(0.0))?;
    world.declare_node_writes(NodeRank(2), &[position])?;
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut base = 10;

    // Inside a step, the declarations are not forgotten: refused, and the rank 2 still
    // writes in that very step.
    in_node(&mut world, base, 2)?;
    assert_eq!(world.clear_node_writes(), Err(EcsError::StepOpen));
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| row.x += 1.0)?;
    assert!(world.written_in(nodes(base), &executed(&[2])));
    base += STRIDE;

    // The rank 2 runs and writes the position, no change of structure.
    let mut write_one = |world: &mut World, base: u64| -> Result<bool, EcsError> {
        in_node(world, base, 2)?;
        world
            .query(&mut writer, WorldVersion(0))?
            .for_each(|mut row| row.x += 1.0)?;
        Ok(world.written_in(nodes(base), &executed(&[2])))
    };

    // Out of a step, forgotten: the same write no longer counts.
    world.clear_node_writes()?;
    assert!(!write_one(&mut world, base)?);
    base += STRIDE;

    // A new graph bound after the clear: the rank 2 declared again counts again.
    world.declare_node_writes(NodeRank(2), &[position])?;
    assert!(write_one(&mut world, base)?);
    Ok(())
}

#[test]
fn written_in_allocates_nothing() -> Outcome {
    let mut world = hundred_placed()?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    world.declare_node_writes(NodeRank(2), &[position])?;
    let ran = executed(&[1, 2, 3]);
    let mut base = 10_u64;
    // Warm up past the window of the structure log: its segments come and go.
    for _ in 0..100 {
        in_node(&mut world, base, 3)?;
        let entity = world.create_now(&mut Bundle::at(0.0))?;
        world.destroy_now(entity)?;
        world.written_in(nodes(base), &ran);
        base += STRIDE;
    }
    let mut outcome: Result<bool, EcsError> = Ok(false);
    let time = crate::track::next(&world);
    let allocations = allocations_of!(|| {
        outcome = world
            .open_step(nodes(base), time)
            .map(|()| world.written_in(nodes(base), &ran));
    });
    assert!(!outcome?);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn a_stepping_world_changes_its_structure_without_allocating() -> Outcome {
    let mut world = hundred_placed()?;
    let ran = executed(&[3]);
    let mut made = [EntityHandle::DANGLING; 16];
    // Each step creates and destroys entities at once, without a reserve of the log.
    let mut frame = |world: &mut World, base: u64| -> Result<bool, EcsError> {
        in_node(world, base, 3)?;
        for slot in &mut made {
            *slot = world.create_now(&mut Bundle::at(1.0).velocity(1.0))?;
        }
        for &entity in &made {
            world.destroy_now(entity)?;
        }
        Ok(world.written_in(nodes(base), &ran))
    };
    let mut base = 10_u64;
    // Once the window of the log is full, its ring keeps its room.
    for _ in 0..40 {
        frame(&mut world, base)?;
        base += STRIDE;
    }
    let mut outcome = Ok(false);
    let allocations = allocations_of!(|| outcome = frame(&mut world, base));
    assert!(outcome?);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn log_readers_see_every_record_of_their_window() -> Outcome {
    let mut world = world(4096)?;
    let mut base = 10_u64;
    for _ in 0..8 {
        in_node(&mut world, base, 3)?;
        world.create_now(&mut Bundle::at(0.0))?;
        world.written_in(nodes(base), &executed(&[3]));
        base += STRIDE;
    }
    // A reader of the last step reads its record, at the version of its node.
    let last = base - STRIDE;
    let mut seen = Vec::new();
    let read = world.log_since(WorldVersion(last - 2), &mut |version, _| seen.push(version))?;
    assert_eq!(seen, [WorldVersion(last + 3)]);
    assert_eq!(read.gap, None);
    // A reader that asks for a longer window keeps more steps.
    world.require_log_window(LogReaderId("test.replay"), 1_000)?;
    for _ in 0..40 {
        in_node(&mut world, base, 3)?;
        world.create_now(&mut Bundle::at(0.0))?;
        world.written_in(nodes(base), &executed(&[3]));
        base += STRIDE;
    }
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert_eq!(read.gap, None);
    assert_eq!(read.records, 48);
    // Without the request, the window of the rule only: an older reader receives a gap,
    // counted.
    world.require_log_window(LogReaderId("test.replay"), 0)?;
    world.open_step(nodes(base), crate::track::next(&world))?;
    world.written_in(nodes(base), &executed(&[]));
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert!(read.gap.is_some());
    assert_eq!(world.status()?.log_gaps, 1);
    Ok(())
}

#[test]
fn the_window_counts_the_steps_finished() -> Outcome {
    let mut rules = crate::support::rules(4096);
    // The shortest window of the rule: two steps.
    rules.log_retained_ticks = Some(2);
    let mut world = World::new(&crate::support::types()?, &rules)?;
    let mut base = 10_u64;
    for _ in 0..2 {
        in_node(&mut world, base, 3)?;
        world.create_now(&mut Bundle::at(0.0))?;
        world.written_in(nodes(base), &executed(&[3]));
        base += STRIDE;
    }
    // The step under way does not count: the two steps finished are kept whole.
    world.open_step(nodes(base), crate::track::next(&world))?;
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert_eq!(read.gap, None);
    assert_eq!(read.records, 2);
    // A third step finished: the oldest goes, a reader of it receives a gap; the two last
    // stay whole.
    world.written_in(nodes(base), &executed(&[]));
    base += STRIDE;
    world.open_step(nodes(base), crate::track::next(&world))?;
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert!(read.gap.is_some_and(|gap| gap.contains(WorldVersion(13))));
    assert_eq!(read.records, 1);
    Ok(())
}

#[test]
fn a_record_the_log_could_not_take_is_a_gap() -> Outcome {
    let mut world = written_at_ten()?;
    let share = share_of(&world)?;
    // At the boundary, a command creates while a service reads the log on its share.
    let mut made = Ok(EntityHandle::DANGLING);
    share.log_since(WorldVersion(12), &mut |_, _| {
        made = world.create_now(&mut Bundle::at(1.0));
    })?;
    made?;
    // A reader older than that creation is told the version it may miss, counted: the
    // service that was reading, and this one.
    let read = world.log_since(WorldVersion(12), &mut |_, _| {})?;
    let gap = read.gap.ok_or("no gap")?;
    assert!(gap.contains(WorldVersion(14)));
    assert_eq!(world.status()?.log_gaps, 2);
    // A reader of the version after it has nothing to miss.
    assert_eq!(world.log_since(WorldVersion(14), &mut |_, _| {})?.gap, None);
    Ok(())
}

#[test]
fn trim_leaves_a_log_read_elsewhere_and_counts_what_it_gives() -> Outcome {
    let mut world = world(4096)?;
    let mut base = 10_u64;
    for _ in 0..40 {
        in_node(&mut world, base, 3)?;
        for _ in 0..200 {
            let entity = world.create_now(&mut Bundle::at(0.0))?;
            world.destroy_now(entity)?;
        }
        world.written_in(nodes(base), &executed(&[3]));
        base += STRIDE;
    }
    // A creation at the boundary, the version past the last step: a record to read.
    let boundary = world.version();
    world.create_now(&mut Bundle::at(0.0))?;
    let share = share_of(&world)?;
    // A trim while a service reads the log: the log is left as it is, the rest is given.
    let mut trimmed = Vec::new();
    let mut report = TrimReport::new();
    share.log_since(WorldVersion(boundary.0 - 1), &mut |_, _| {
        trimmed.push(world.trim(TrimScope::All, &mut report));
    })?;
    // Whether a trim gave back room of the log, in its own account.
    let log_given = |report: &TrimReport| {
        report
            .given_back()
            .iter()
            .any(|(owner, bytes)| *owner == "ecs.log" && *bytes > 0)
    };
    assert_eq!(trimmed, [Ok(())]);
    assert!(!log_given(&report));
    // Alone, the log gives back the room of the steps gone, counted in its own account.
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert!(log_given(&report), "{:?}", report.given_back());
    Ok(())
}

/// A world of the modules of the tests whose structure log holds the smallest bound of its
/// rule, 1 MiB: some 65 000 records.
fn small_log_world() -> Result<World, EcsError> {
    let mut rules = crate::support::rules(4096);
    rules.log_max_bytes = 1 << 20;
    World::new(&crate::support::types()?, &rules)
}

#[test]
fn a_step_past_the_bound_is_counted_and_read_at_the_boundary() -> Outcome {
    let mut world = small_log_world()?;
    // A step of 80 000 records, past the bound alone.
    in_node(&mut world, 10, 3)?;
    for _ in 0..40_000 {
        let entity = world.create_now(&mut Bundle::at(0.0))?;
        world.destroy_now(entity)?;
    }
    world.written_in(nodes(10), &executed(&[3]));
    // Counted when it ends.
    assert_eq!(world.status()?.log_oversized_steps, 1);
    // A command of the boundary: the oldest records of the step are cut, its newest kept; a
    // reader of the boundary reads them, and the change of the boundary, after a gap.
    let boundary = world.version();
    world.create_now(&mut Bundle::at(1.0))?;
    let mut last = None;
    let read = world.log_since(WorldVersion(9), &mut |version, _| last = Some(version))?;
    assert!(read.gap.is_some());
    // The two rings of the log share `ecs.log.max_bytes`, each destruction written in both
    // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md amendment 31 point 45): of the 65 536 records the bound holds, some
    // two thirds are left to the ring of every record.
    assert!(read.records > 40_000, "{} records", read.records);
    assert_eq!(last, Some(boundary));
    // Counted once: the next step does not count it again.
    world.open_step(nodes(15), crate::track::next(&world))?;
    world.written_in(nodes(15), &executed(&[]));
    assert_eq!(world.status()?.log_oversized_steps, 1);
    Ok(())
}

#[test]
fn reserve_rows_reserves_nothing_while_the_log_is_read() -> Outcome {
    let mut world = written_at_ten()?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let chunks = world.status()?.chunks;
    let share = share_of(&world)?;
    // A loader reserves while a service reads the log: refused, and nothing reserved, so that
    // the loader that tries again reserves once.
    let mut reserved = Vec::new();
    share.log_since(WorldVersion(12), &mut |_, _| {
        reserved.push(world.reserve_rows(&[position], 4096, None));
    })?;
    assert_eq!(reserved, [Err(EcsError::Busy)]);
    assert_eq!(world.status()?.chunks, chunks);
    drop(share);
    world.reserve_rows(&[position], 4096, None)?;
    assert!(world.status()?.chunks > chunks);
    Ok(())
}

#[test]
fn the_reserve_of_the_log_stays_under_its_bound() -> Outcome {
    let mut world = small_log_world()?;
    let before = world.status()?.resident_bytes;
    // Ten million records asked, 160 MB: the log never keeps more than its bound. The
    // resident bytes count the room of the ring to the byte (its capacity times a record),
    // so the bound holds to the records and the table of the segments.
    world.reserve_log(10_000_000)?;
    let grown = world.status()?.resident_bytes - before;
    assert!(
        grown <= (1 << 20) + 4096,
        "{grown} bytes for a bound of 1 MiB"
    );
    Ok(())
}

#[test]
fn a_change_past_the_bound_out_of_a_step_never_grows_the_log_past_it() -> Outcome {
    let mut world = small_log_world()?;
    let holds = world.types().key_of::<Holds>().ok_or("holds")?;
    // A step gone: the boundary is at 14, and a reader of the last node reads from 13.
    world.open_step(nodes(10), crate::track::next(&world))?;
    world.written_in(nodes(10), &executed(&[]));
    let since = WorldVersion(13);
    // A target held by 33 000 sources: its destruction undoes 33 000 links at once, 66 001
    // records in one application, past the 65 536 the bound holds.
    let target = world.create_now(&mut Bundle::at(0.0))?;
    for _ in 0..33_000 {
        let source = world.create_now(&mut Bundle::at(1.0))?;
        world.relate_now(holds, source, target, &Holds)?;
    }
    let before = world.status()?.resident_bytes;
    world.destroy_now(target)?;
    // The ring only takes the end the bound keeps: it does not grow past it.
    let grown = world.status()?.resident_bytes.saturating_sub(before);
    assert!(grown <= 4096, "{grown} bytes grown past the bound");
    // A reader older than the change receives a gap, counted, and the newest records.
    let read = world.log_since(since, &mut |_, _| {})?;
    assert!(read.gap.is_some());
    assert!(read.records > 60_000, "{} records", read.records);
    assert_eq!(world.status()?.log_gaps, 1);
    Ok(())
}

#[test]
fn reserve_rows_refused_on_its_chunks_promises_the_log_once() -> Outcome {
    // Two worlds made the same way: one reserves once, the other is refused on its chunks
    // (a task holds the layouts), then tries again.
    let made = || -> Result<World, EcsError> {
        let mut world = world(4096)?;
        world.create_now(&mut Bundle::at(0.0))?;
        Ok(world)
    };
    let mut once = made()?;
    let mut again = made()?;
    let position = once.types().key_of::<Position>().ok_or("position")?;
    once.reserve_rows(&[position], 4096, None)?;
    let share = share_of(&again)?;
    let layouts = share.layouts()?;
    assert_eq!(
        again.reserve_rows(&[position], 4096, None),
        Err(EcsError::Busy)
    );
    drop(layouts);
    drop(share);
    again.reserve_rows(&[position], 4096, None)?;
    // The same room: the records of the refused reserve were never promised twice.
    assert_eq!(
        again.status()?.resident_bytes,
        once.status()?.resident_bytes
    );
    Ok(())
}

#[test]
fn a_gap_said_at_the_boundary_is_never_withdrawn() -> Outcome {
    let mut world = small_log_world()?;
    let holds = world.types().key_of::<Holds>().ok_or("holds")?;
    // A target held by 33 000 sources, made before any step.
    let target = world.create_now(&mut Bundle::at(0.0))?;
    for _ in 0..33_000 {
        let source = world.create_now(&mut Bundle::at(1.0))?;
        world.relate_now(holds, source, target, &Holds)?;
    }
    // A step that writes a record, at 13; the boundary at 14.
    in_node(&mut world, 10, 3)?;
    world.create_now(&mut Bundle::at(2.0))?;
    world.written_in(nodes(10), &executed(&[3]));
    // At the boundary, a destruction of 66 001 records, past the bound: the oldest of them
    // are lost; then the next step opens, and the older segments go.
    world.destroy_now(target)?;
    world.open_step(nodes(15), crate::track::next(&world))?;
    // A reader of the last node of the step before is told it lost versions, counted: the
    // gap the boundary said is never withdrawn by a segment that goes later.
    let read = world.log_since(WorldVersion(13), &mut |_, _| {})?;
    let gap = read.gap.ok_or("no gap")?;
    assert!(gap.contains(WorldVersion(14)), "{gap:?}");
    assert_eq!(world.status()?.log_gaps, 1);
    Ok(())
}
