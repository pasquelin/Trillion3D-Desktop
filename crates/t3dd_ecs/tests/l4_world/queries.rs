//! The queries (docs/design/ecs.md §3.7, §3.19, §3.22.3, §12): incremental matching, what they
//! declare, filters, the ranges of the tasks, the versions of a run, the reads by handle, the
//! groups, the rows changed; and the walks of a frame allocate nothing.

use std::collections::BTreeMap;
use std::ops::Range;

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{
    AccessMode, AnyRowsChanged, Enabled, QueryRun, QueryState, RowAccess, RowFilter, RowsChanged,
    With, Without,
};
use t3dd_ecs::{ComponentKey, EcsError, EntityHandle, StorageShare, World};
use t3dd_tasks::WorkPlan;

use crate::support::{
    Bundle, Cell, Frozen, Gauge0, Gauge1, Gauge2, Gauge3, Gauge4, Gauge5, Gauge6, Gauge7, Gauge8,
    Heading, Mood, Moving, Outcome, Position, STRIDE, Velocity, executed, in_node, nodes, share_of,
    types, world,
};

/// Eight reads of a position: a tuple of the most a tuple holds.
type EightReads<'a> = (
    &'a Position,
    &'a Position,
    &'a Position,
    &'a Position,
    &'a Position,
    &'a Position,
    &'a Position,
    &'a Position,
);

/// What `state` declares it borrows, in order.
fn declared<D: RowAccess, F: RowFilter>(
    state: &QueryState<D, F>,
) -> Vec<(ComponentKey, AccessMode)> {
    let mut out = Vec::new();
    state.accesses(&mut |key, mode| out.push((key, mode)));
    out
}

/// Whether `outcome` is the refusal of a query.
fn refused<T>(outcome: Result<T, EcsError>) -> bool {
    matches!(
        outcome,
        Err(EcsError::QueryRefused { .. }
            | EcsError::QueryTooManyData { .. }
            | EcsError::QueryTooManyFiltered { .. })
    )
}

#[test]
fn matching_follows_the_new_archetypes() -> Outcome {
    let mut world = world(4096)?;
    let mut still = QueryState::<&Position, Without<Velocity>>::new(world.types())?;
    let mut frozen = QueryState::<(&Position, &Velocity), With<Frozen>>::new(world.types())?;
    let lone = world.create_now(&mut Bundle::at(1.0))?;
    assert_eq!(still.plan_world(&world)?.blocks, 1);
    assert_eq!(frozen.plan_world(&world)?.blocks, 0);
    // Archetypes made after the first plan are matched at the next, with their own numbers,
    // in their order of creation: one of each query (the first made since is one of them),
    // and those of neither between them.
    let celled = world.create_now(&mut Bundle::at(4.0).cell(1))?;
    let held = world.create_now(&mut Bundle::at(2.0).velocity(1.0).frozen())?;
    world.create_now(&mut Bundle::at(3.0).velocity(1.0))?;
    assert_eq!(still.plan_world(&world)?.blocks, 2);
    let plan = frozen.plan_world(&world)?;
    assert_eq!(plan.blocks, 1);
    assert_eq!(plan.rows, Some(1));
    let archetype_of = |entity| world.place(entity).map(|place| place.archetype);
    assert_eq!(
        still.matched_archetypes().collect::<Vec<_>>(),
        [archetype_of(lone)?, archetype_of(celled)?]
    );
    assert_eq!(
        frozen.matched_archetypes().collect::<Vec<_>>(),
        [archetype_of(held)?]
    );
    // A plan with no archetype made since keeps them as they are.
    assert_eq!(still.plan_world(&world)?.blocks, 2);
    assert_eq!(still.matched_archetypes().count(), 2);
    Ok(())
}

/// The plan of `state` on `world` after a change of its rows: what a query that never planned
/// before plans, and not `last`, the plan before the change.
fn plan_follows(
    state: &mut QueryState<&'static Position>,
    world: &World,
    last: WorkPlan,
) -> Result<WorkPlan, Box<dyn std::error::Error>> {
    let plan = state.plan_world(world)?;
    assert_eq!(
        plan,
        QueryState::<&Position>::new(world.types())?.plan_world(world)?
    );
    assert_ne!(plan, last);
    Ok(plan)
}

#[test]
fn a_plan_follows_each_change_of_the_rows() -> Outcome {
    let mut world = world(4096)?;
    let mut state = QueryState::<&Position>::new(world.types())?;
    let mut bodies = Vec::new();
    for rank in 0..300_u16 {
        bodies.push(world.create_now(&mut Bundle::at(f32::from(rank)))?);
    }
    let mut last = state.plan_world(&world)?;
    assert!(last.blocks > 1, "{last:?}");
    // A row made, a row gone, then a chunk freed, then an archetype matched made.
    bodies.push(world.create_now(&mut Bundle::at(1.0))?);
    last = plan_follows(&mut state, &world, last)?;
    world.destroy_now(bodies.pop().ok_or("a body")?)?;
    last = plan_follows(&mut state, &world, last)?;
    let blocks = last.blocks;
    while last.blocks == blocks {
        world.destroy_now(bodies.pop().ok_or("a body")?)?;
        last = plan_follows(&mut state, &world, last)?;
    }
    world.create_now(&mut Bundle::at(1.0).velocity(1.0))?;
    plan_follows(&mut state, &world, last)?;
    Ok(())
}

#[test]
fn a_query_declares_what_it_borrows() -> Outcome {
    let types = types()?;
    let key = |name| types.type_by_name(name);
    // A filter by presence borrows no store: it declares nothing.
    let frozen = QueryState::<(&Position, &Velocity), With<Frozen>>::new(&types)?;
    assert_eq!(
        declared(&frozen),
        [
            (key("move.position")?, AccessMode::Read),
            (key("move.velocity")?, AccessMode::Read),
        ]
    );
    // A type read twice, or read by a filter that tests its rows, is declared once.
    let twice = QueryState::<
        (&Position, &Position),
        (RowsChanged<Velocity>, RowsChanged<Position>, Without<Cell>),
    >::new(&types)?;
    assert_eq!(
        declared(&twice),
        [
            (key("move.position")?, AccessMode::Read),
            (key("move.velocity")?, AccessMode::Read),
        ]
    );
    let written = QueryState::<&mut Position, Enabled<Moving>>::new(&types)?;
    assert_eq!(
        declared(&written),
        [
            (key("move.position")?, AccessMode::Write),
            (key("move.moving")?, AccessMode::Read),
        ]
    );
    Ok(())
}

#[test]
fn a_query_that_cannot_run_is_refused() -> Outcome {
    let types = types()?;
    assert!(refused(QueryState::<(&mut Position, &Position)>::new(
        &types
    )));
    assert!(refused(QueryState::<&Frozen>::new(&types)));
    assert!(refused(QueryState::<&Position, Enabled<Velocity>>::new(
        &types
    )));
    // A keyed type is read by a query, never written (lot L6a).
    assert!(refused(QueryState::<&mut Mood>::new(&types)));
    // Sixty-four reads or writes at most, the same type counted at each place.
    QueryState::<(
        EightReads<'_>,
        EightReads<'_>,
        EightReads<'_>,
        EightReads<'_>,
        EightReads<'_>,
        EightReads<'_>,
        EightReads<'_>,
        EightReads<'_>,
    )>::new(&types)?;
    let too_many = QueryState::<(
        (
            EightReads<'_>,
            EightReads<'_>,
            EightReads<'_>,
            EightReads<'_>,
            EightReads<'_>,
            EightReads<'_>,
            EightReads<'_>,
            EightReads<'_>,
        ),
        &Position,
    )>::new(&types)
    .map(drop);
    // The query as a whole is refused: no empty name in the message, which says the limit and
    // what to change.
    let message = too_many.as_ref().err().ok_or("refused")?.to_string();
    assert!(refused(too_many));
    assert!(!message.contains("``"), "{message}");
    assert!(
        message.contains("64") && message.contains("split"),
        "{message}"
    );
    // Eight types at most tested by a filter and not read.
    QueryState::<
        &Position,
        (
            RowsChanged<Gauge0>,
            RowsChanged<Gauge1>,
            RowsChanged<Gauge2>,
            RowsChanged<Gauge3>,
            RowsChanged<Gauge4>,
            RowsChanged<Gauge5>,
            RowsChanged<Gauge6>,
            RowsChanged<Gauge7>,
        ),
    >::new(&types)?;
    assert!(refused(QueryState::<
        &Position,
        (
            (
                RowsChanged<Gauge0>,
                RowsChanged<Gauge1>,
                RowsChanged<Gauge2>,
                RowsChanged<Gauge3>,
                RowsChanged<Gauge4>,
                RowsChanged<Gauge5>,
                RowsChanged<Gauge6>,
                RowsChanged<Gauge7>,
            ),
            RowsChanged<Gauge8>,
        ),
    >::new(&types)));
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

/// The entities of each chunk `state` walks in the range `blocks`, chunk by chunk: a walk
/// without a filter gives each chunk whole, in one run.
fn chunks_walked(
    share: &StorageShare,
    state: &QueryState<&'static Position>,
    version: WorldVersion,
    blocks: Range<u32>,
) -> Result<Vec<Vec<EntityHandle>>, EcsError> {
    let mut chunks = Vec::new();
    share
        .query(
            state,
            QueryRun {
                version,
                since: WorldVersion(0),
                blocks,
            },
        )?
        .for_each_chunk(|view| chunks.push(view.entities().to_vec()))?;
    Ok(chunks)
}

/// Each range of chunks a scheduler could cut, and those past the last chunk, walked by
/// `state`: the chunks of `whole` at the same ranks, in the same order, and nothing else.
fn every_range_walks_its_chunks(
    share: &StorageShare,
    state: &QueryState<&'static Position>,
    version: WorldVersion,
    whole: &[Vec<EntityHandle>],
) -> Outcome {
    let blocks = u32::try_from(whole.len())?;
    for start in 0..=blocks + 1 {
        for end in start..=blocks + 1 {
            let kept = usize::try_from(start.min(blocks))?..usize::try_from(end.min(blocks))?;
            let walked = chunks_walked(share, state, version, start..end)?;
            assert_eq!(
                walked.as_slice(),
                whole.get(kept).unwrap_or_default(),
                "{start}..{end}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_ranges_of_the_tasks_cover_the_query_once() -> Outcome {
    let mut world = world(4096)?;
    // The archetypes of the query, in their order of creation: one of many chunks, one left
    // empty, one of a single chunk, one of many chunks.
    let mut moving = Vec::new();
    for rank in 0..2000_u16 {
        moving.push(world.create_now(&mut Bundle::at(f32::from(rank)).velocity(1.0))?);
    }
    let gone = world.create_now(&mut Bundle::at(0.0).frozen())?;
    world.destroy_now(gone)?;
    let mut still = vec![world.create_now(&mut Bundle::at(1.0))?];
    let mut headed = Vec::new();
    for rank in 0..1500_u16 {
        headed.push(world.create_now(&mut Bundle::at(f32::from(rank)).heading(0.0))?);
    }
    let version = world.version();
    let mut state = QueryState::<&Position>::new(world.types())?;
    let share = share_of(&world)?;
    let blocks = state.plan(&share)?.blocks;
    let whole = chunks_walked(&share, &state, version, 0..blocks)?;
    assert_eq!(whole.len(), usize::try_from(blocks)?);
    // The chunks of each archetype matched: none, one and many among them.
    let mut chunks_of = Vec::new();
    for archetype in state.matched_archetypes() {
        let mut count = 0;
        for chunk in &whole {
            if world
                .place(*chunk.first().ok_or("an empty chunk")?)?
                .archetype
                == archetype
            {
                count += 1;
            }
        }
        chunks_of.push(count);
    }
    assert!(
        chunks_of.contains(&0) && chunks_of.contains(&1) && chunks_of.iter().any(|&c| c > 2),
        "{chunks_of:?}"
    );
    // The whole range: every entity created, each once.
    let mut every: Vec<EntityHandle> = whole.concat();
    every.sort_unstable();
    let mut created: Vec<EntityHandle> = [moving.as_slice(), &still, &headed].concat();
    created.sort_unstable();
    assert_eq!(every, created);
    every_range_walks_its_chunks(&share, &state, version, &whole)?;
    // The layouts change after the plan, no archetype made: a walk of the plan before them
    // walks what a plan after them walks.
    for rank in 0..700_u16 {
        still.push(world.create_now(&mut Bundle::at(f32::from(rank)))?);
    }
    for entity in moving.drain(..1200) {
        world.destroy_now(entity)?;
    }
    let version = world.version();
    let mut after = QueryState::<&Position>::new(world.types())?;
    let planned = blocks;
    let blocks = after.plan(&share)?.blocks;
    let whole = chunks_walked(&share, &after, version, 0..blocks)?;
    assert_ne!(blocks, planned);
    every_range_walks_its_chunks(&share, &state, version, &whole)?;
    // An archetype made between two plans, and the chunks of the others changed: the walks of
    // the second plan.
    for rank in 0..900_u32 {
        world.create_now(&mut Bundle::at(0.0).cell(rank % 3))?;
    }
    for entity in headed.drain(..1000) {
        world.destroy_now(entity)?;
    }
    for rank in 0..500_u16 {
        moving.push(world.create_now(&mut Bundle::at(f32::from(rank)).velocity(1.0))?);
    }
    let version = world.version();
    state.plan(&share)?;
    let mut fresh = QueryState::<&Position>::new(world.types())?;
    let blocks = fresh.plan(&share)?.blocks;
    let whole = chunks_walked(&share, &fresh, version, 0..blocks)?;
    every_range_walks_its_chunks(&share, &state, version, &whole)?;
    Ok(())
}

#[test]
fn groups_are_walked_once_across_the_ranges() -> Outcome {
    let mut world = world(4096)?;
    // Forty groups of two chunks each, and a chunk of rows without a group.
    for rank in 0..12_000_u32 {
        world.create_now(&mut Bundle::at(0.0).cell(rank % 40))?;
    }
    for _ in 0..100 {
        world.create_now(&mut Bundle::at(1.0))?;
    }
    let version = world.version();
    let mut state = QueryState::<&Position>::new(world.types())?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let blocks = state.plan(&share)?.blocks;
    assert!(blocks >= 80, "{blocks} chunks");
    let run = |blocks| QueryRun {
        version,
        since: WorldVersion(0),
        blocks,
    };
    let mut whole = Vec::new();
    share
        .query(&state, run(0..blocks))?
        .for_each_chunk(|view| whole.extend_from_slice(view.entities()))?;
    assert_eq!(whole.len(), 12_100);
    // Tasks of three chunks: each chunk once, in order.
    let ranges: Vec<_> = (0..blocks)
        .step_by(3)
        .map(|start| start..(start + 3).min(blocks))
        .collect();
    let mut seen = Vec::new();
    for range in &ranges {
        share
            .query(&state, run(range.clone()))?
            .for_each_chunk(|view| seen.extend_from_slice(view.entities()))?;
    }
    assert_eq!(seen, whole);
    // One group, walked by the same tasks: its chunks once, nothing outside it.
    for key in [0, 17, 39] {
        let mut group = Vec::new();
        share
            .query(&state, run(0..blocks))?
            .group(key)
            .ok_or("group")?
            .for_each_chunk(|view| group.extend_from_slice(view.entities()))?;
        assert_eq!(group.len(), 300);
        let mut by_tasks = Vec::new();
        for range in &ranges {
            let mut query = share.query(&state, run(range.clone()))?;
            if let Some(mut view) = query.group(key) {
                view.for_each_chunk(|view| by_tasks.extend_from_slice(view.entities()))?;
            }
        }
        assert_eq!(by_tasks, group);
    }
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
    for rank in 0..500_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)).velocity(0.0))?;
    }
    in_node(&mut world, 10, 2)?;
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
    // A reader of the node after sees none.
    count = 0;
    world
        .query(&mut changed, WorldVersion(12))?
        .for_each(|_| count += 1)?;
    assert_eq!(count, 0);
    Ok(())
}

#[test]
fn a_filter_of_changes_and_the_walk_of_changes_both_hold() -> Outcome {
    let mut world = world(4096)?;
    for rank in 0..600_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)).heading(0.0))?;
    }
    in_node(&mut world, 10, 2)?;
    // Positions written one row in two, headings one row in three.
    let mut writer = QueryState::<(&mut Position, &mut Heading)>::new(world.types())?;
    let mut rank = 0;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|(mut position, mut heading)| {
            if rank % 2 == 0 {
                position.y = -1.0;
            }
            if rank % 3 == 0 {
                heading.angle = 1.0;
            }
            rank += 1;
        })?;
    // The rows whose heading changed, among those whose position changed: one in six.
    let mut state = QueryState::<&Position, RowsChanged<Heading>>::new(world.types())?;
    let mut count = 0;
    world
        .query(&mut state, WorldVersion(11))?
        .for_each_changed(WorldVersion(11), |_| count += 1)?;
    assert_eq!(count, 100);
    Ok(())
}

#[test]
fn any_rows_changed_needs_one_of_its_types() -> Outcome {
    let mut world = world(4096)?;
    for rank in 0..100_u16 {
        // Velocity and position; velocity and heading; velocity alone.
        world.create_now(&mut Bundle::default().velocity(f32::from(rank)).heading(0.0))?;
        world.create_now(&mut Bundle::at(0.0).velocity(f32::from(rank)))?;
        world.create_now(&mut Bundle::default().velocity(f32::from(rank)))?;
    }
    let mut state =
        QueryState::<&Velocity, AnyRowsChanged<(Position, Heading)>>::new(world.types())?;
    // The archetype of a velocity alone has neither type: it does not match.
    let plan = state.plan_world(&world)?;
    assert_eq!(state.matched_archetypes().count(), 2);
    assert_eq!(plan.rows, Some(200));
    in_node(&mut world, 10, 2)?;
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut rank = 0;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if rank % 4 == 0 {
                row.x = 1.0;
            }
            rank += 1;
        })?;
    // The changed rows of the type an archetype has: the positions written, nothing else.
    let mut count = 0;
    world
        .query(&mut state, WorldVersion(11))?
        .for_each(|_| count += 1)?;
    assert_eq!(count, 25);
    Ok(())
}

#[test]
fn a_run_out_of_its_step_is_refused() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let first = world.create_now(&mut Bundle::at(0.0))?;
    let place = world.place(first)?;
    let mut state = QueryState::<&mut Position>::new(world.types())?;
    let share = share_of(&world)?;
    let blocks = state.plan(&share)?.blocks;
    let run = |version, since| QueryRun {
        version: WorldVersion(version),
        since: WorldVersion(since),
        blocks: 0..blocks,
    };
    let out_of_step =
        |outcome: Result<(), EcsError>| matches!(outcome, Err(EcsError::VersionOutOfStep));
    // Out of a step, the version of the boundary only.
    share.query(&state, run(0, 0))?;
    assert!(out_of_step(share.query(&state, run(1, 0)).map(drop)));
    in_node(&mut world, 10, 2)?;
    share.query(&state, run(12, 11))?;
    share.query(&state, run(10, 0))?;
    assert!(out_of_step(share.query(&state, run(14, 0)).map(drop)));
    assert!(out_of_step(share.query(&state, run(9, 0)).map(drop)));
    // A last run after the version of the run sees nothing it should.
    assert!(out_of_step(share.query(&state, run(12, 13)).map(drop)));
    // A raw slice is marked at a version of the step too.
    let store = share.read_store(position)?;
    assert!(out_of_step(
        store
            .block_mut::<Position>(place.archetype, place.block, WorldVersion(14))
            .map(drop)
    ));
    drop(store.block_mut::<Position>(place.archetype, place.block, WorldVersion(12))?);
    Ok(())
}

#[test]
fn changed_rows_reads_nothing_when_unchanged() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..10_000_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let chunks = u64::from(writer.plan_world(&world)?.blocks);
    assert!(chunks > 1, "{chunks} chunks");
    in_node(&mut world, 10, 2)?;
    // Nothing changed since the creations: not a chunk, not a row read.
    let report = world
        .changed_rows(position, WorldVersion(0))
        .for_each(&mut |_, _| {})?;
    assert_eq!((report.chunks_read, report.rows_read), (0, 0));
    // One row in a hundred written: those hundred read, nothing else given; the marks of
    // each chunk of the column read once.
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
    assert_eq!((report.chunks_read, report.rows_read), (chunks, 100));
    assert_eq!(values, 100);
    // A reader after the last write: nothing read.
    let report = world
        .changed_rows(position, WorldVersion(12))
        .for_each(&mut |_, _| {})?;
    assert_eq!((report.chunks_read, report.rows_read), (0, 0));
    world.written_in(nodes(10), &executed(&[2]));
    // One row of one chunk written: that row given.
    in_node(&mut world, 10 + STRIDE, 2)?;
    let mut first = true;
    world
        .query(&mut writer, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                row.z = -2.0;
                first = false;
            }
        })?;
    let report = world
        .changed_rows(position, WorldVersion(12))
        .for_each(&mut |_, _| {})?;
    assert_eq!((report.chunks_read, report.rows_read), (chunks, 1));
    Ok(())
}

/// The rows of each group, walked by the group and by a filter on the key, in a world of
/// chunks of `target_bytes`: the same, each row once. Hundreds of small groups, one chunk per
/// archetype, and three of 3 000 rows, on several chunks.
fn groups_match_the_filter(target_bytes: u32) -> Outcome {
    let mut world = world(target_bytes)?;
    for rank in 0..6000_u32 {
        let mut bundle = Bundle::at(0.0).cell(rank % 307 * 3);
        if rank % 4 == 0 {
            bundle = bundle.velocity(1.0);
        }
        world.create_now(&mut bundle)?;
    }
    for rank in 0..9000_u32 {
        let mut bundle = Bundle::at(0.0).cell(5000 + rank % 3);
        if rank % 4 == 0 {
            bundle = bundle.velocity(1.0);
        }
        world.create_now(&mut bundle)?;
    }
    let mut state = QueryState::<(&Cell, &Position)>::new(world.types())?;
    let mut query = world.query(&mut state, WorldVersion(0))?;
    let groups: Vec<(u128, u32)> = query
        .groups()
        .map(|group| (group.key, group.rows))
        .collect();
    assert_eq!(groups.len(), 310);
    assert!(groups.is_sorted_by(|before, after| before.0 < after.0));
    assert_eq!(groups.iter().map(|(_, rows)| rows).sum::<u32>(), 15_000);
    // The rows of each key, by a filter on the key, in one walk.
    let mut by_filter: BTreeMap<u128, Vec<EntityHandle>> = BTreeMap::new();
    query.for_each_chunk(|view| {
        let entities = view.entities();
        let (cells, _) = view.split();
        for (entity, cell) in entities.iter().zip(cells) {
            by_filter
                .entry(u128::from(cell.0))
                .or_default()
                .push(*entity);
        }
    })?;
    for (key, rows) in groups {
        let mut by_group = Vec::new();
        let mut chunks = 0;
        query.group(key).ok_or("group")?.for_each_chunk(|view| {
            chunks += 1;
            by_group.extend_from_slice(view.entities());
        })?;
        // Every row once: no row given twice by the group.
        assert_eq!(by_group.len(), usize::try_from(rows)?);
        // The three large groups lie on several chunks.
        if rows >= 3000 {
            assert!(chunks > 1, "group {key}: {chunks} chunks");
        }
        by_group.sort_unstable();
        let filtered = by_filter.get_mut(&key).ok_or("key")?;
        filtered.sort_unstable();
        assert_eq!(&by_group, filtered);
    }
    assert!(query.group(1).is_none());
    Ok(())
}

#[test]
fn group_iteration_matches_filter() -> Outcome {
    groups_match_the_filter(4096)?;
    groups_match_the_filter(16 * 1024)
}

#[test]
fn a_second_walk_sees_the_writes_of_the_first() -> Outcome {
    let mut world = world(4096)?;
    for rank in 0..300_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    let mut writer = QueryState::<&mut Position>::new(world.types())?;
    let mut reader = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let share = share_of(&world)?;
    let blocks = writer.plan(&share)?.blocks;
    reader.plan(&share)?;
    in_node(&mut world, 10, 2)?;
    let run = |blocks| QueryRun {
        version: WorldVersion(12),
        since: WorldVersion(11),
        blocks,
    };
    // One task of the node writes a row in three, then walks the rows changed again.
    let mut query = share.query(&writer, run(0..blocks))?;
    let mut rank = 0;
    query.for_each(|mut row| {
        if rank % 3 == 0 {
            row.x = -1.0;
        }
        rank += 1;
    })?;
    let mut seen = 0;
    query.for_each_changed(WorldVersion(11), |_| seen += 1)?;
    assert_eq!(seen, 100);
    // Another query of the node, the first still alive, sees them too.
    let mut count = 0;
    share
        .query(&reader, run(0..blocks))?
        .for_each(|_| count += 1)?;
    assert_eq!(count, 100);
    drop(query);
    Ok(())
}

#[test]
fn the_walks_of_a_frame_allocate_nothing() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let mut bodies: Vec<EntityHandle> = Vec::new();
    // Three archetypes every query walks, one of them grouped in three cells.
    for rank in 0..2000_u16 {
        bodies.push(world.create_now(&mut Bundle::at(f32::from(rank)).velocity(1.0).moving())?);
    }
    for rank in 0..600_u16 {
        let moving = Bundle::at(f32::from(rank)).velocity(1.0).moving();
        world.create_now(&mut moving.heading(0.0))?;
    }
    for rank in 0..300_u32 {
        let moving = Bundle::at(1.0).velocity(1.0).moving();
        world.create_now(&mut moving.cell(rank % 3))?;
    }
    let rows = 2900_u64;
    bodies.truncate(100);
    let mut integrate = QueryState::<(&mut Position, &Velocity)>::new(world.types())?;
    let mut changed = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let mut enabled = QueryState::<&mut Velocity, Enabled<Moving>>::new(world.types())?;
    let mut reader = QueryState::<(&Position, &Velocity)>::new(world.types())?;
    let mut cells = QueryState::<(&Cell, &Position)>::new(world.types())?;
    let ran = executed(&[1, 2]);
    let mut base = 10_u64;
    let mut frame = |world: &mut World, base: u64| -> Result<u64, EcsError> {
        in_node(world, base, 1)?;
        world
            .query(&mut integrate, WorldVersion(base - STRIDE))?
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
        // Rows read by their handles: the table of the entities borrowed once; then the rows
        // whose types changed since the node before.
        {
            let mut query = world.query(&mut reader, WorldVersion(base))?;
            for &body in &bodies {
                let (row, _) = query.get(body)?;
                seen += u64::from(row.x >= 0.0);
            }
            query.for_each_changed(WorldVersion(base), |_| seen += 1)?;
        }
        // The groups, then the chunks of one of them.
        {
            let mut query = world.query(&mut cells, WorldVersion(base))?;
            for group in query.groups() {
                seen += u64::from(group.rows);
            }
            if let Some(mut group) = query.group(1) {
                group.for_each_chunk(|view| seen += u64::try_from(view.len()).unwrap_or(0))?;
            }
        }
        world.written_in(nodes(base), &ran);
        Ok(seen)
    };
    // Frames each followed by a point of application, as in the loop of a game: the room of
    // the first application is taken there.
    for _ in 0..40 {
        frame(&mut world, base)?;
        world.write_queued_now()?;
        base += STRIDE;
    }
    // An archetype none of the queries matches, made between two frames: the plans of the
    // frame after it test it, and keep nothing.
    world.create_now(&mut Bundle::default().heading(0.0))?;
    // The counter counts: an allocation made on purpose is seen.
    let witness =
        allocation_counter::measure(|| drop(std::hint::black_box(Vec::<u8>::with_capacity(1))))
            .count_total;
    assert_eq!(witness, 1);
    // The frame after it, whose plans sum the chunks again, then a point of application with
    // nothing waiting, then the next frame, whose plans give the sums they kept.
    let (mut outcome, mut applied, mut next) = (Ok(0), Ok(()), Ok(0));
    let allocations = allocation_counter::measure(|| {
        outcome = frame(&mut world, base);
        applied = world.write_queued_now().map(drop);
        next = frame(&mut world, base + STRIDE);
    })
    .count_total;
    applied?;
    // The rows changed, three times (by the filter, by their marks, by the walk of changes),
    // the rows read by handle, the rows of the groups, then those of the cell 1.
    assert_eq!(outcome?, 3 * rows + 100 + 300 + 100);
    assert_eq!(next?, 3 * rows + 100 + 300 + 100);
    assert_eq!(allocations, 0);
    Ok(())
}
