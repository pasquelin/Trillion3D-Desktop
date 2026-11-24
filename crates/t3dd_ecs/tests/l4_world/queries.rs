//! The queries (docs/design/ecs.md §3.7, §3.19, §3.22.3, §12): incremental matching, filters,
//! the ranges of the tasks, the reads by handle, the groups, the rows changed; and the walks
//! of a frame allocate nothing.

use std::collections::BTreeSet;

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{
    AccessMode, AnyRowsChanged, QueryRun, QueryState, RowsChanged, With, Without,
};
use t3dd_ecs::{EcsError, EntityHandle};

use crate::support::{Bundle, Cell, Frozen, Moving, Outcome, Position, Velocity, step, world};

#[test]
fn matching_follows_the_new_archetypes() -> Outcome {
    let mut world = world(4096)?;
    let mut still = QueryState::<&Position, Without<Velocity>>::new(world.types())?;
    let mut frozen = QueryState::<(&Position, &Velocity), With<Frozen>>::new(world.types())?;
    world.create_now(&mut Bundle::at(1.0))?;
    assert_eq!(still.plan_world(&world)?.blocks, 1);
    assert_eq!(frozen.plan_world(&world)?.blocks, 0);
    // Archetypes made after the first plan are matched at the next.
    world.create_now(&mut Bundle::at(2.0).velocity(1.0).frozen())?;
    world.create_now(&mut Bundle::at(3.0).velocity(1.0))?;
    assert_eq!(still.plan_world(&world)?.blocks, 1);
    let plan = frozen.plan_world(&world)?;
    assert_eq!(plan.blocks, 1);
    assert_eq!(plan.rows, Some(1));
    assert_eq!(frozen.matched_archetypes().count(), 1);
    let mut accesses = Vec::new();
    frozen.accesses(&mut |key, mode| accesses.push((key, mode)));
    let types = world.types();
    let key = |name| types.type_by_name(name);
    assert_eq!(
        accesses,
        [
            (key("move.position")?, AccessMode::Read),
            (key("move.velocity")?, AccessMode::Read),
            (key("move.frozen")?, AccessMode::Read),
        ]
    );
    Ok(())
}

#[test]
fn a_query_that_cannot_run_is_refused() -> Outcome {
    let types = crate::support::types()?;
    let refused =
        |outcome: Result<(), EcsError>| matches!(outcome, Err(EcsError::QueryRefused { .. }));
    assert!(refused(
        QueryState::<(&mut Position, &Position)>::new(&types).map(drop)
    ));
    assert!(refused(QueryState::<&Frozen>::new(&types).map(drop)));
    assert!(refused(
        QueryState::<&Position, t3dd_ecs::query::Enabled<Velocity>>::new(&types).map(drop)
    ));
    // Two reads of one type are no conflict.
    QueryState::<(&Position, &Position)>::new(&types)?;
    Ok(())
}

#[test]
fn an_option_reads_the_type_where_it_is() -> Outcome {
    let mut world = world(4096)?;
    world.create_now(&mut Bundle::at(1.0))?;
    world.create_now(&mut Bundle::at(2.0).velocity(5.0))?;
    let mut state = QueryState::<(&Position, Option<&Velocity>)>::new(world.types())?;
    let mut seen = Vec::new();
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|(position, velocity)| seen.push((position.x, velocity.map(|v| v.x))))?;
    assert_eq!(seen, [(1.0, None), (2.0, Some(5.0))]);
    Ok(())
}

#[test]
fn the_ranges_of_the_tasks_cover_the_query_once() -> Outcome {
    let mut world = world(1024)?;
    let mut all = Vec::new();
    for rank in 0..2000_u16 {
        let bundle = Bundle::at(f32::from(rank));
        let bundle = if rank % 3 == 0 {
            bundle.velocity(1.0)
        } else {
            bundle
        };
        all.push(world.create_now(&mut if rank % 5 == 0 {
            bundle.frozen()
        } else {
            bundle
        })?);
    }
    let mut state = QueryState::<&Position>::new(world.types())?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let blocks = state.plan(&share)?.blocks;
    assert!(blocks > 8, "{blocks} chunks");
    // Three tasks, cut where the scheduler would cut: every row once, in the order of the
    // query.
    let mut seen = Vec::new();
    for range in [0..3, 3..blocks / 2, blocks / 2..blocks] {
        let run = QueryRun {
            version: WorldVersion(1),
            since: WorldVersion(0),
            blocks: range,
        };
        share
            .query(&state, run)?
            .for_each_chunk(|view| seen.extend_from_slice(view.entities()))?;
    }
    let walked: BTreeSet<EntityHandle> = seen.iter().copied().collect();
    assert_eq!(seen.len(), all.len());
    assert_eq!(walked, all.iter().copied().collect());
    Ok(())
}

#[test]
fn a_row_is_read_by_its_handle() -> Outcome {
    let mut world = world(4096)?;
    let body = world.create_now(&mut Bundle::at(4.0).velocity(2.0))?;
    let lone = world.create_now(&mut Bundle::at(7.0))?;
    let mut state = QueryState::<(&Position, &Velocity)>::new(world.types())?;
    {
        let query = world.query(&mut state, WorldVersion(0))?;
        let (position, velocity) = query.get(body)?;
        assert_eq!((position.x, velocity.x), (4.0, 2.0));
        assert!(matches!(query.get(lone), Err(EcsError::NoComponent)));
    }
    world.destroy_now(body)?;
    let query = world.query(&mut state, WorldVersion(0))?;
    assert!(matches!(query.get(body), Err(EcsError::Stale)));
    Ok(())
}

#[test]
fn changed_rows_are_found_by_their_marks() -> Outcome {
    let mut world = world(4096)?;
    let mut bodies = Vec::new();
    for rank in 0..500_u16 {
        bodies.push(world.create_now(&mut Bundle::at(f32::from(rank)).velocity(0.0))?);
    }
    world.open_step(step(10, 4))?;
    world.enter_node(WorldVersion(12))?;
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut rank = 0;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if rank % 50 == 0 {
                row.y = -1.0;
            }
            rank += 1;
        })?;
    // `RowsChanged`, `AnyRowsChanged` and `for_each_changed` see the ten rows written.
    let mut changed = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let mut count = 0;
    world
        .query(&mut changed, WorldVersion(11))?
        .for_each(|_| count += 1)?;
    assert_eq!(count, 10);
    let mut any = QueryState::<&Velocity, AnyRowsChanged<(Position, Moving)>>::new(world.types())?;
    count = 0;
    world
        .query(&mut any, WorldVersion(11))?
        .for_each(|_| count += 1)?;
    assert_eq!(count, 10);
    let mut read = QueryState::<(&Position, &Velocity)>::new(world.types())?;
    count = 0;
    world
        .query(&mut read, WorldVersion(0))?
        .for_each_changed(WorldVersion(11), |_| count += 1)?;
    assert_eq!(count, 10);
    // A reader of the step after sees none.
    count = 0;
    world
        .query(&mut changed, WorldVersion(12))?
        .for_each(|_| count += 1)?;
    assert_eq!(count, 0);
    Ok(())
}

#[test]
fn changed_rows_reads_nothing_when_unchanged() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..10_000_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    world.open_step(step(10, 4))?;
    world.enter_node(WorldVersion(12))?;
    // Nothing changed since the creations: not a chunk, not a row read.
    let report = world
        .changed_rows(position, WorldVersion(0))
        .for_each(&mut |_, _| {})?;
    assert_eq!((report.chunks_read, report.rows_read), (0, 0));
    // One row in a hundred written: those hundred read, nothing else given.
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut rank = 0;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if rank % 100 == 0 {
                row.z = -1.0;
            }
            rank += 1;
        })?;
    let mut values = 0;
    let report = world
        .changed_rows(position, WorldVersion(11))
        .for_each(&mut |_, value| {
            if t3dd_reflect::value_as::<Position>(value).is_some_and(|row| row.z < 0.0) {
                values += 1;
            }
        })?;
    assert_eq!(report.rows_read, 100);
    assert_eq!(values, 100);
    Ok(())
}

#[test]
fn group_iteration_matches_filter() -> Outcome {
    let mut world = world(4096)?;
    for rank in 0..3000_u32 {
        let bundle = Bundle::at(0.0).cell(rank % 7 * 3);
        world.create_now(&mut if rank % 4 == 0 {
            bundle.velocity(1.0)
        } else {
            bundle
        })?;
    }
    let mut state = QueryState::<(&Cell, &Position)>::new(world.types())?;
    let mut query = world.query(&mut state, WorldVersion(0))?;
    let groups: Vec<(u128, u32)> = query
        .groups()
        .map(|group| (group.key, group.rows))
        .collect();
    let keys: Vec<u128> = groups.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, [0, 3, 6, 9, 12, 15, 18]);
    assert_eq!(groups.iter().map(|(_, rows)| rows).sum::<u32>(), 3000);
    // The rows of each group, by the group and by a filter on the key: the same.
    for (key, rows) in groups {
        let mut by_filter = BTreeSet::new();
        query.for_each_chunk(|view| {
            let entities = view.entities();
            let (cells, _) = view.split();
            for (entity, cell) in entities.iter().zip(cells) {
                if u128::from(cell.0) == key {
                    by_filter.insert(*entity);
                }
            }
        })?;
        let mut by_group = BTreeSet::new();
        query
            .group(key)
            .ok_or("group")?
            .for_each_chunk(|view| by_group.extend(view.entities().iter().copied()))?;
        assert_eq!(by_group, by_filter);
        assert_eq!(by_group.len(), usize::try_from(rows)?);
    }
    assert!(query.group(1).is_none());
    Ok(())
}

#[test]
fn the_walks_of_a_frame_allocate_nothing() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..2000_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)).velocity(1.0).moving())?;
    }
    let mut integrate = QueryState::<(&mut Position, &Velocity)>::new(world.types())?;
    let mut changed = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let mut enabled =
        QueryState::<&mut Velocity, t3dd_ecs::query::Enabled<Moving>>::new(world.types())?;
    let ran = crate::support::executed(4, &[1, 2]);
    let mut base = 10_u64;
    let mut frame = |world: &mut t3dd_ecs::World, base: u64| -> Result<u64, EcsError> {
        world.open_step(step(base, 4))?;
        world.enter_node(WorldVersion(base + 1))?;
        world
            .query(&mut integrate, WorldVersion(base - 4))?
            .for_each_chunk(|view| {
                let (mut positions, velocities) = view.split();
                positions.write_tracked_with(velocities, |position, velocity| Position {
                    x: position.x + velocity.x,
                    ..*position
                });
            })?;
        world.enter_node(WorldVersion(base + 2))?;
        let mut seen = 0_u64;
        world
            .query(&mut changed, WorldVersion(base))?
            .for_each(|_| seen += 1)?;
        world
            .query(&mut enabled, WorldVersion(base))?
            .for_each_run(|view| view.split().write_tracked(|row| *row))?;
        world
            .changed_rows(position, WorldVersion(base))
            .for_each(&mut |_, _| seen += 1)?;
        world.log_since(WorldVersion(base), &mut |_, _| seen += 1)?;
        world.written_in(step(base, 4), &ran);
        Ok(seen)
    };
    for _ in 0..40 {
        frame(&mut world, base)?;
        base += 4;
    }
    let mut outcome = Ok(0);
    let allocations = allocation_counter::measure(|| outcome = frame(&mut world, base)).count_total;
    assert_eq!(outcome?, 4000);
    assert_eq!(allocations, 0);
    Ok(())
}
