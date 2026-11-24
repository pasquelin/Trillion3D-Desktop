//! The step of a world (docs/design/ecs.md §3.6, §3.9, §12): opened by node 1, closed by the
//! node that reads the step's write summary or left after a fault; no share taken inside it,
//! none opened while a binding lives; "did the step write?" without a shared counter; the
//! boundary between two steps keeps a version of its own; the structure log keeps its window
//! and never loses a record in silence.

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_ecs::change::{LogReaderId, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{EcsError, EntityHandle, World};
use t3dd_tasks::NodeRank;

use crate::support::{Bundle, NODES, Outcome, Position, STRIDE, executed, in_node, step, world};

/// The versions of the step of base `base`, of `NODES` nodes.
fn nodes(base: u64) -> VersionRange {
    step(base, u64::from(NODES))
}

#[test]
fn storage_binding_refused_in_step() -> Outcome {
    let mut world = world(4096)?;
    world.open_step(nodes(10))?;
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
    assert_eq!(world.open_step(nodes(10)), Err(EcsError::BindingOpen));
    assert_eq!(world.step(), None);
    drop(binding);
    world.open_step(nodes(10))?;
    // A step does not open twice.
    assert_eq!(world.open_step(nodes(15)), Err(EcsError::StepOpen));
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
    assert_eq!(world.open_step(nodes(12)), Err(EcsError::VersionOutOfStep));
    assert_eq!(world.open_step(nodes(14)), Err(EcsError::VersionOutOfStep));
    world.open_step(nodes(15))?;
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
        world.open_step(step(10, 0)),
        Err(EcsError::VersionOutOfStep)
    );
    assert_eq!(world.open_step(step(0, 4)), Err(EcsError::VersionOutOfStep));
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

#[test]
fn the_boundary_keeps_its_own_version() -> Outcome {
    let mut world = world(4096)?;
    in_node(&mut world, 10, 3)?;
    world.create_now(&mut Bundle::at(0.0))?;
    world.written_in(nodes(10), &executed(&[3]));
    // Out of a step, the version is the end of the last one: a change of the boundary is
    // marked at it, and no step holds it.
    assert_eq!(world.version(), WorldVersion(14));
    world.create_now(&mut Bundle::at(1.0))?;
    assert_eq!(world.open_step(nodes(14)), Err(EcsError::VersionOutOfStep));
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
        world.open_step(nodes(base))?;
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
    for round in 0..3_u32 {
        in_node(&mut world, base, 2)?;
        world
            .query(&mut writer, WorldVersion(0))?
            .for_each(|mut row| row.x += 1.0)?;
        world.create_now(&mut Bundle::at(1.0))?;
        world.written_in(nodes(base), &executed(&[2]));
        // A command of the boundary, then the reader, which keeps the current version.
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
        let rows = world
            .changed_rows(position, cursor)
            .for_each(&mut |_, _| {})?
            .rows_read;
        let boundary = world.version();
        // The creation of the step, once; no record twice.
        assert_eq!(records, [WorldVersion(base + 2)], "round {round}");
        // Every row of the step and the row written at the boundary, each once.
        assert_eq!(rows, u64::from(round) + 2, "round {round}");
        cursor = boundary;
        // The next step never holds the version of the boundary, which the reader keeps.
        assert_eq!(
            world.open_step(nodes(cursor.0)),
            Err(EcsError::VersionOutOfStep)
        );
        base = cursor.0 + 1;
    }
    Ok(())
}

#[test]
fn written_in_cases() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    world.declare_node_writes(NodeRank(2), &[position])?;
    // A second declaration of a rank replaces the first.
    world.declare_node_writes(NodeRank(3), &[position])?;
    world.declare_node_writes(NodeRank(3), &[])?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    drop(binding);
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut base = 10;

    // Nothing runs: no.
    world.open_step(nodes(base))?;
    assert!(!world.written_in(nodes(base), &executed(&[])));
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
    world.open_step(nodes(base))?;
    assert!(!world.written_in(nodes(base), &executed(&[2, 3])));
    Ok(())
}

#[test]
fn written_in_allocates_nothing() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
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
    let allocations = allocation_counter::measure(|| {
        outcome = world
            .open_step(nodes(base))
            .map(|()| world.written_in(nodes(base), &ran));
    })
    .count_total;
    assert!(!outcome?);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn a_stepping_world_changes_its_structure_without_allocating() -> Outcome {
    let mut world = world(4096)?;
    for rank in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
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
    let allocations = allocation_counter::measure(|| outcome = frame(&mut world, base)).count_total;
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
    world.open_step(nodes(base))?;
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
    rules.log_retained_ticks = 2;
    let mut world = World::new(&crate::support::types()?, &rules)?;
    let mut base = 10_u64;
    for _ in 0..2 {
        in_node(&mut world, base, 3)?;
        world.create_now(&mut Bundle::at(0.0))?;
        world.written_in(nodes(base), &executed(&[3]));
        base += STRIDE;
    }
    // The step under way does not count: the two steps finished are kept whole.
    world.open_step(nodes(base))?;
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert_eq!(read.gap, None);
    assert_eq!(read.records, 2);
    Ok(())
}

#[test]
fn a_record_the_log_could_not_take_is_a_gap() -> Outcome {
    let mut world = world(4096)?;
    in_node(&mut world, 10, 3)?;
    world.create_now(&mut Bundle::at(0.0))?;
    world.written_in(nodes(10), &executed(&[3]));
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    drop(binding);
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
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    drop(binding);
    // A trim while a service reads the log: the log is left as it is, the rest is given.
    let mut trimmed = Vec::new();
    let mut report = TrimReport::new();
    share.log_since(WorldVersion(boundary.0 - 1), &mut |_, _| {
        trimmed.push(world.trim(TrimScope::All, &mut report));
    })?;
    assert_eq!(trimmed, [Ok(())]);
    assert!(
        !report
            .given_back()
            .iter()
            .any(|(owner, bytes)| *owner == "ecs.log" && *bytes > 0)
    );
    // Alone, the log gives back the room of the steps gone, counted in its own account.
    let mut report = TrimReport::new();
    world.trim(TrimScope::All, &mut report)?;
    assert!(
        report
            .given_back()
            .iter()
            .any(|(owner, bytes)| *owner == "ecs.log" && *bytes > 0),
        "{:?}",
        report.given_back()
    );
    Ok(())
}
