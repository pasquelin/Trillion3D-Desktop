//! The step of a world (docs/design/ecs.md §3.6, §3.9, §12): opened by node 1, closed by the
//! bilan or left after a fault; no share taken inside it, none opened while a binding lives;
//! « did the step write? » without a shared counter.

use t3dd_ecs::EcsError;
use t3dd_ecs::change::{LogReaderId, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_tasks::NodeRank;

use crate::support::{Bundle, Outcome, Position, executed, step, world};

/// The nodes of the steps of these tests: node 2 writes positions, node 3 changes the
/// structure at once.
const NODES: u32 = 4;

#[test]
fn storage_binding_refused_in_step() -> Outcome {
    let mut world = world(4096)?;
    world.open_step(step(10, 4))?;
    assert!(matches!(
        world.storage_binding(),
        Err(EcsError::ShareInStep)
    ));
    assert_eq!(world.step(), Some(step(10, 4)));
    // The bilan closes the step: a binding is taken again.
    world.written_in(step(10, 4), &executed(NODES, &[]));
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
    assert_eq!(world.open_step(step(10, 4)), Err(EcsError::BindingOpen));
    assert_eq!(world.step(), None);
    drop(binding);
    world.open_step(step(10, 4))?;
    // A step does not open twice.
    assert_eq!(world.open_step(step(14, 4)), Err(EcsError::StepOpen));
    Ok(())
}

#[test]
fn abandoned_step_leaves_step_state() -> Outcome {
    let mut world = world(4096)?;
    // Out of a step, nothing changes.
    world.abandon_step();
    assert_eq!(world.version(), WorldVersion(0));
    world.open_step(step(10, 4))?;
    world.enter_node(WorldVersion(12))?;
    world.create_now(&mut Bundle::at(1.0))?;
    // A run that fails: the step is left without its bilan.
    world.abandon_step();
    assert_eq!(world.step(), None);
    assert_eq!(world.version(), WorldVersion(14));
    drop(world.storage_binding()?);
    // The next step starts where the abandoned one ended, never before.
    assert_eq!(
        world.open_step(step(12, 4)),
        Err(EcsError::VersionOutOfStep)
    );
    world.open_step(step(14, 4))?;
    Ok(())
}

#[test]
fn versions_never_go_back() -> Outcome {
    let mut world = world(4096)?;
    world.open_step(step(10, 4))?;
    world.enter_node(WorldVersion(12))?;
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
fn written_in_cases() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..100_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    world.declare_node_writes(NodeRank(2), &[position])?;
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut base = 10;

    // Nothing runs: no.
    world.open_step(step(base, 4))?;
    assert!(!world.written_in(step(base, 4), &executed(NODES, &[])));
    base += 4;

    // A system writes the same values back by a tracked slice: no.
    world.open_step(step(base, 4))?;
    world.enter_node(WorldVersion(base + 2))?;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each_chunk(|view| view.split().write_tracked(|row| *row))?;
    assert!(!world.written_in(step(base, 4), &executed(NODES, &[2])));
    base += 4;

    // One system writes one row: yes.
    world.open_step(step(base, 4))?;
    world.enter_node(WorldVersion(base + 2))?;
    let mut first = true;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                row.x += 1.0;
                first = false;
            }
        })?;
    assert!(world.written_in(step(base, 4), &executed(NODES, &[2])));
    base += 4;

    // Only a point of application changes the structure: yes.
    world.open_step(step(base, 4))?;
    world.enter_node(WorldVersion(base + 3))?;
    world.create_now(&mut Bundle::at(-1.0))?;
    assert!(world.written_in(step(base, 4), &executed(NODES, &[3])));
    base += 4;

    // Nothing again: no; the writes of the steps before are not this step's.
    world.open_step(step(base, 4))?;
    assert!(!world.written_in(step(base, 4), &executed(NODES, &[2, 3])));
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
    let ran = executed(NODES, &[1, 2, 3]);
    let mut base = 10_u64;
    // Warm up past the window of the structure log: its segments come and go.
    for _ in 0..100 {
        world.open_step(step(base, 4))?;
        world.enter_node(WorldVersion(base + 3))?;
        let entity = world.create_now(&mut Bundle::at(0.0))?;
        world.destroy_now(entity)?;
        world.written_in(step(base, 4), &ran);
        base += 4;
    }
    let mut outcome: Result<bool, EcsError> = Ok(false);
    let allocations = allocation_counter::measure(|| {
        outcome = world
            .open_step(step(base, 4))
            .map(|()| world.written_in(step(base, 4), &ran));
    })
    .count_total;
    assert!(!outcome?);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn log_readers_see_every_record_of_their_window() -> Outcome {
    let mut world = world(4096)?;
    let mut base = 10_u64;
    for _ in 0..8 {
        world.open_step(step(base, 4))?;
        world.enter_node(WorldVersion(base + 3))?;
        world.create_now(&mut Bundle::at(0.0))?;
        world.written_in(step(base, 4), &executed(NODES, &[3]));
        base += 4;
    }
    // A reader of the last step reads its record, at the version of its node.
    let mut seen = Vec::new();
    let read = world.log_since(WorldVersion(base - 5), &mut |version, _| seen.push(version))?;
    assert_eq!(seen, [WorldVersion(base - 1)]);
    assert_eq!(read.gap, None);
    // A reader that asks for a longer window keeps more steps.
    world.require_log_window(LogReaderId("test.replay"), 1_000)?;
    for _ in 0..40 {
        world.open_step(step(base, 4))?;
        world.enter_node(WorldVersion(base + 3))?;
        world.create_now(&mut Bundle::at(0.0))?;
        world.written_in(step(base, 4), &executed(NODES, &[3]));
        base += 4;
    }
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert_eq!(read.gap, None);
    assert_eq!(read.records, 48);
    // Without the request, the window of the rule only: an older reader receives a gap,
    // counted.
    world.require_log_window(LogReaderId("test.replay"), 0)?;
    world.open_step(step(base, 4))?;
    world.written_in(step(base, 4), &executed(NODES, &[]));
    let read = world.log_since(WorldVersion(9), &mut |_, _| {})?;
    assert!(read.gap.is_some());
    assert_eq!(world.status()?.log_gaps, 1);
    Ok(())
}
