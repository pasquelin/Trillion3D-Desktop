//! The row of each deferred record of a system cut into blocks, said by the views of its query
//! and never by its author (docs/design/ecs.md amendment 35 point 1): the order of application
//! is that of the rows whatever the size of the blocks, so that one world of one block and the
//! same world of three give the same handles and the same values; a record made while no row is
//! said is refused, in every build, and counted; a system never cut keeps the order of its
//! writing.

#[path = "common/machine.rs"]
mod machine;
#[path = "common/page_rules.rs"]
mod page_rules;

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_ecs::query::{Enabled, QueryState};
use t3dd_ecs::{
    ApplyReport, Component, ComponentSet, DeferredWriter, EcsError, EntityHandle, Query,
    ReflectedValues, SystemDecl, TestWorld, World, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error of the world.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The seed of a row: its rank among the rows made, the same in every world of a test.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rows.seed")]
struct Seed(u32);

/// What a creation made: the seed of the row it was recorded at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rows.made")]
struct Made(u32);

/// The one entity every row writes: the last write applied stays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rows.last")]
struct Last(u32);

/// A type no row has: what the query that makes a system one task writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rows.spare")]
struct Spare(u32);

/// A switch every row is born with, on: a row switched off cuts a block into two runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rows.lit")]
#[component(toggle)]
struct Lit(u8);

/// A mark kept by entity, outside the archetypes: a query that reads it is refused a walk by
/// runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rows.tag")]
#[component(storage = "keyed")]
struct Tag(u8);

static ROW_TYPES: ComponentSet = component_set!(rows: Seed, Made, Last, Spare, Lit, Tag);

/// The blocks of the small world: three, so that one task of a system run alone walks several.
const SMALL_BLOCKS: u32 = 3;

/// The bytes of a chunk of the big world: every row of the test in one block.
const BIG_CHUNK_BYTES: u32 = 256 * 1024;

/// The handles a body keeps in its fixed buffer: more than the rows of a block.
const HELD: usize = 4096;

/// The rank every system of these tests runs at.
const RANK: NodeRank = NodeRank(1);

/// The one entity of `Last` in the world the query `tally` walks.
fn target_of(tally: &mut Query<'_, &Last>) -> Result<EntityHandle, EcsError> {
    let mut target = None;
    tally.for_each_chunk(|view| {
        target = target.or_else(|| view.entities().first().copied());
    })?;
    target.ok_or(EcsError::NoSuchRow)
}

/// The two records of a row: a creation, and a write of the one entity of `Last`.
fn record(deferred: &mut DeferredWriter<'_>, target: EntityHandle, seed: u32) {
    deferred.create(&mut ReflectedValues(&[(Made::DECL, &Made(seed))]));
    deferred.insert(target, Last(seed));
}

/// Keeps the handles of the rows of its block in a fixed buffer, and gives those kept. Its walk
/// says each row it gives, the last one last: out of the walk, none is said all the same.
fn hold<'h>(
    seeds: &mut Query<'_, &Seed>,
    held: &'h mut [EntityHandle; HELD],
) -> Result<&'h [EntityHandle], EcsError> {
    let mut count = 0;
    seeds.for_each_chunk(|view| {
        for (_, entity) in view.rows() {
            if let Some(slot) = held.get_mut(count) {
                *slot = entity;
                count += 1;
            }
        }
    })?;
    Ok(held.get(..count).unwrap_or_default())
}

/// Keeps the handles of its block, then, after the walk, reads each by `get_mut`, backwards,
/// and records its two changes: the row said by the read.
#[system(module = "rows", always)]
fn backwards_by_handle(
    mut seeds: Query<'_, &Seed>,
    mut tally: Query<'_, &Last>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let target = target_of(&mut tally)?;
    let mut held = [EntityHandle::DANGLING; HELD];
    for &entity in hold(&mut seeds, &mut held)?.iter().rev() {
        let seed = seeds.get_mut(entity, |seed| seed.0)?;
        record(deferred, target, seed);
    }
    Ok(())
}

/// Walks each run backwards by its rows, and records the two changes of each.
#[system(module = "rows", always)]
fn backwards_by_rows(
    mut seeds: Query<'_, &Seed>,
    mut tally: Query<'_, &Last>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let target = target_of(&mut tally)?;
    seeds.for_each_chunk(|view| {
        let rows = view.rows();
        let seeds = view.split();
        for (at, _) in rows.rev() {
            if let Some(seed) = seeds.get(at) {
                record(deferred, target, seed.0);
            }
        }
    })
}

/// Records in its runs without saying a row.
#[system(module = "rows", always)]
fn unsaid_in_a_run(
    mut seeds: Query<'_, &Seed>,
    mut tally: Query<'_, &Last>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let target = target_of(&mut tally)?;
    seeds.for_each_chunk(|view| {
        for seed in view.split() {
            record(deferred, target, seed.0);
        }
    })
}

/// A creation of a seed no row has: what the tests of a row not said record.
fn create_unseeded(deferred: &mut DeferredWriter<'_>) {
    deferred.create(&mut ReflectedValues(&[(Made::DECL, &Made(u32::MAX))]));
}

/// Says the row of the writer it was lent, then a row past its run: both refused, the row
/// left as it was, not said, so that the creation recorded after each is refused. Then says the
/// first row, a row past the run again (refused, the row said kept), and records: kept.
#[system(module = "rows", always)]
fn said_past_the_run(
    mut seeds: Query<'_, &Seed>,
    mut tally: Query<'_, &Last>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let target = target_of(&mut tally)?;
    assert_eq!(deferred.at_row(0), Err(EcsError::RowSaidBySystem));
    create_unseeded(deferred);
    seeds.for_each_chunk(|view| {
        let rows = view.rows();
        assert_eq!(rows.say(view.len()), Err(EcsError::NoSuchRow));
        create_unseeded(deferred);
        assert_eq!(rows.say(0), Ok(()));
        assert_eq!(rows.say(view.len()), Err(EcsError::NoSuchRow));
        if let Some(seed) = view.split().first() {
            record(deferred, target, seed.0);
        }
    })
}

/// Says each row of its first run, then records in the second without saying a row: a run
/// says no row of its own, whatever the one before said.
#[system(module = "rows", always)]
fn unsaid_in_the_second_run(
    mut lit: Query<'_, &Seed, Enabled<Lit>>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut runs = 0_u32;
    lit.for_each_chunk(|view| {
        runs += 1;
        if runs == 1 {
            for _ in view.rows() {}
        } else {
            create_unseeded(deferred);
        }
    })?;
    assert_eq!(runs, 2);
    Ok(())
}

/// Says the row of its first entity by `get_mut` (a creation then is kept: the row is said),
/// then asks for a walk by runs its query is refused (it reads a keyed type), then records:
/// refused, the walk refused at its entry says no row either.
#[system(module = "rows", always)]
fn after_a_walk_refused(
    mut tagged: Query<'_, (&Seed, Option<&Tag>)>,
    mut seeds: Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut first = None;
    seeds.for_each_chunk(|view| first = first.or_else(|| view.entities().first().copied()))?;
    let entity = first.ok_or(EcsError::NoSuchRow)?;
    tagged.get_mut(entity, |_| ())?;
    create_unseeded(deferred);
    assert!(tagged.for_each_chunk(|_| ()).is_err());
    create_unseeded(deferred);
    Ok(())
}

/// Keeps the handles of its block, then, after the walk, records a creation for each,
/// backwards, without saying a row.
#[system(module = "rows", always)]
fn unsaid_after_the_walk(
    mut seeds: Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut held = [EntityHandle::DANGLING; HELD];
    let count = hold(&mut seeds, &mut held)?.len();
    for at in (0..count).rev() {
        deferred.create(&mut ReflectedValues(&[(Made::DECL, &Made(seed_at(at)))]));
    }
    Ok(())
}

/// The same, each row read by `get_mut` before its creation: its row said.
#[system(module = "rows", always)]
fn said_after_the_walk(
    mut seeds: Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut held = [EntityHandle::DANGLING; HELD];
    for &entity in hold(&mut seeds, &mut held)?.iter().rev() {
        let seed = seeds.get_mut(entity, |seed| seed.0)?;
        deferred.create(&mut ReflectedValues(&[(Made::DECL, &Made(seed))]));
    }
    Ok(())
}

/// The seed a body without a read writes for the rank `at` of its buffer.
fn seed_at(at: usize) -> u32 {
    t3dd_base::noise::saturated_u32(at)
}

/// Records a creation before any walk, then walks its block and ends on `get_mut` of its first
/// entity: the next block of the same task starts with no row said all the same.
#[system(module = "rows", always)]
fn before_any_walk(
    mut seeds: Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(Made::DECL, &Made(0))]));
    let mut first = None;
    seeds.for_each_chunk(|view| first = first.or_else(|| view.entities().first().copied()))?;
    if let Some(entity) = first {
        seeds.get_mut(entity, |_| ())?;
    }
    Ok(())
}

/// One task over every block (its second query writes): records backwards, without saying a
/// row, in the order of its writing.
#[system(module = "rows", always)]
fn uncut_backwards(
    mut seeds: Query<'_, &Seed>,
    _spare: Query<'_, &mut Spare>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut held = [EntityHandle::DANGLING; HELD];
    for &entity in hold(&mut seeds, &mut held)?.iter().rev() {
        let seed = seeds.get(entity)?.0;
        deferred.create(&mut ReflectedValues(&[(Made::DECL, &Made(seed))]));
    }
    Ok(())
}

/// The allocations of the bodies of `says_its_rows` since the test last set it to zero, its
/// walks and its records measured alone: neither the preparation nor the binding of a run
/// alone.
static SAYING_ALLOCATED: AtomicU64 = AtomicU64::new(0);

/// The calls of the body of `says_its_rows` since the test last set it to zero: proof that it
/// ran.
static SAYING_CALLS: AtomicU64 = AtomicU64::new(0);

/// Says the row of each row it walks, by its view (in order and backwards) and by `get_mut`,
/// and records at each the seed it has (the world does not change from one run to the next):
/// its body measured.
#[system(module = "rows", always)]
fn says_its_rows(
    mut seeds: Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut outcome = Ok(());
    let allocated = allocation_counter::measure(|| {
        outcome = say_rows(&mut seeds, deferred);
    })
    .count_total;
    SAYING_ALLOCATED.fetch_add(allocated, Ordering::Relaxed);
    SAYING_CALLS.fetch_add(1, Ordering::Relaxed);
    outcome
}

/// The body of `says_its_rows`.
fn say_rows(
    seeds: &mut Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut first = None;
    seeds.for_each_chunk(|view| {
        first = first.or_else(|| view.entities().first().copied());
        let (forward, backward) = (view.rows(), view.rows());
        let values = view.split();
        for ((_, entity), seed) in forward.zip(values) {
            deferred.insert(entity, *seed);
        }
        for ((_, entity), seed) in backward.rev().zip(values.iter().rev()) {
            deferred.insert(entity, *seed);
        }
    })?;
    if let Some(entity) = first {
        let seed = seeds.get_mut(entity, |seed| *seed)?;
        deferred.insert(entity, seed);
    }
    Ok(())
}

/// A world of the rows of the tests, made with `rules`, its entity of `Last` made first.
fn world_with(rules: &t3dd_ecs::EcsRules) -> Result<TestWorld, EcsError> {
    let mut world = TestWorld::new(&[&ROW_TYPES], &[], rules)?;
    world.create_now(&mut ReflectedValues(&[(Last::DECL, &Last(u32::MAX))]))?;
    Ok(world)
}

/// The blocks a system cut by its query of the seeds runs over in `world`.
fn blocks(world: &World) -> Result<u32, EcsError> {
    Ok(QueryState::<&Seed>::new(world.types())?
        .plan_world(world)?
        .blocks)
}

/// The same rows in two worlds: in one block, then in three; their seeds are their ranks.
fn worlds() -> Result<[TestWorld; 2], EcsError> {
    let mut big = world_with(&machine::rules_with_chunk(BIG_CHUNK_BYTES, 1))?;
    let mut small = world_with(&page_rules::page_rules())?;
    let mut seed = 0_u32;
    while blocks(&small)? < SMALL_BLOCKS {
        for world in [&mut big, &mut small] {
            world.create_now(&mut ReflectedValues(&[(Seed::DECL, &Seed(seed))]))?;
        }
        seed += 1;
    }
    assert_eq!(blocks(&big)?, 1);
    assert!(
        usize::try_from(seed).is_ok_and(|rows| rows < HELD),
        "{seed} rows"
    );
    Ok([big, small])
}

/// What a test compares of a world: each value of `Made` with its entity, in the order of the
/// handles, and the value of the one entity of `Last`.
type Sight = (Vec<(EntityHandle, u32)>, Vec<u32>);

/// The sight of `world`.
fn sight(world: &mut World) -> Result<Sight, EcsError> {
    let since = world.version();
    let mut made = Vec::new();
    let mut state = QueryState::<&Made>::new(world.types())?;
    world.query(&mut state, since)?.for_each_chunk(|view| {
        let entities = view.entities();
        for (entity, value) in entities.iter().zip(view.split()) {
            made.push((*entity, value.0));
        }
    })?;
    made.sort_unstable();
    let mut last = Vec::new();
    let mut state = QueryState::<&Last>::new(world.types())?;
    world
        .query(&mut state, since)?
        .for_each(|value| last.push(value.0))?;
    Ok((made, last))
}

/// Runs `system` once on each world, at the rank of these tests, and applies its changes: what
/// each application reported, and each world seen after it.
fn run_on_both(system: &'static SystemDecl) -> Result<[(ApplyReport, Sight); 2], EcsError> {
    let [mut big, mut small] = worlds()?;
    let once = |world: &mut TestWorld| -> Result<(ApplyReport, Sight), EcsError> {
        world.run_alone_at(system, RANK)?;
        let report = world.write_queued_now()?;
        Ok((report, sight(world)?))
    };
    Ok([once(&mut big)?, once(&mut small)?])
}

#[test]
fn a_cut_system_writing_by_handle_backwards_applies_one_order_at_two_block_sizes() -> Outcome {
    let [(big, one), (small, three)] = run_on_both(&BACKWARDS_BY_HANDLE)?;
    assert_eq!((big.refused, small.refused), (0, 0));
    assert!(!one.0.is_empty());
    assert_eq!(one, three);
    Ok(())
}

#[test]
fn a_run_walked_backwards_by_its_rows_applies_one_order_at_two_block_sizes() -> Outcome {
    let [(big, one), (small, three)] = run_on_both(&BACKWARDS_BY_ROWS)?;
    assert_eq!((big.refused, small.refused), (0, 0));
    assert!(!one.0.is_empty());
    assert_eq!(one, three);
    Ok(())
}

#[test]
fn a_record_in_a_run_without_a_row_said_is_refused() -> Outcome {
    let [mut big, _] = worlds()?;
    let before = sight(&mut big)?;
    big.run_alone_at(&UNSAID_IN_A_RUN, RANK)?;
    big.write_queued_now()?;
    let rows = QueryState::<&Seed>::new(big.types())?
        .plan_world(&big)?
        .rows
        .map_or(0, u64::from);
    let status = big.status()?;
    // Two records per row, a creation and a write, each refused and counted twice over.
    assert_eq!(status.deferred_refused, 2 * rows);
    assert_eq!(status.rows_unsaid, 2 * rows);
    assert_eq!(status.rows_unsaid_first, Some(UNSAID_IN_A_RUN.name));
    assert_eq!(sight(&mut big)?, before);
    Ok(())
}

#[test]
fn a_row_said_past_its_run_is_refused() -> Outcome {
    let [(big, one), (small, three)] = run_on_both(&SAID_PAST_THE_RUN)?;
    // Per block, the creation after the refused `at_row` and the one after the refused `say`:
    // no row said by either.
    assert_eq!((big.refused, small.refused), (2, 2 * SMALL_BLOCKS));
    // One creation per run said at its first row: one in the world of one block.
    assert_eq!(one.0.len(), 1);
    assert_eq!(three.0.len(), usize::try_from(SMALL_BLOCKS)?);
    let [mut world, _] = worlds()?;
    world.run_alone_at(&SAID_PAST_THE_RUN, RANK)?;
    world.write_queued_now()?;
    assert_eq!(world.status()?.rows_unsaid, 2);
    Ok(())
}

#[test]
fn each_run_starts_with_no_row_said() -> Outcome {
    let mut world = world_with(&machine::rules_with_chunk(BIG_CHUNK_BYTES, 1))?;
    let mut middle = EntityHandle::DANGLING;
    for seed in 0..5 {
        let entity = world.create_now(&mut ReflectedValues(&[
            (Seed::DECL, &Seed(seed)),
            (Lit::DECL, &Lit(1)),
        ]))?;
        if seed == 2 {
            middle = entity;
        }
    }
    let lit = world.types().key_of::<Lit>().ok_or(EcsError::UnknownType)?;
    // The middle row switched off: one block, two runs.
    assert!(world.set_enabled_now(middle, lit, false)?);
    world.run_alone_at(&UNSAID_IN_THE_SECOND_RUN, RANK)?;
    assert_eq!(world.write_queued_now()?.refused, 1);
    assert_eq!(world.status()?.rows_unsaid, 1);
    Ok(())
}

#[test]
fn a_walk_refused_at_its_entry_leaves_no_row_said() -> Outcome {
    let [mut world, _] = worlds()?;
    world.run_alone_at(&AFTER_A_WALK_REFUSED, RANK)?;
    // Two creations: the one after `get_mut` kept, the one after the walk refused.
    assert_eq!(world.write_queued_now()?.refused, 1);
    assert_eq!(world.status()?.rows_unsaid, 1);
    assert_eq!(sight(&mut world)?.0.len(), 1);
    Ok(())
}

#[test]
fn a_record_after_a_walk_without_a_row_said_is_refused() -> Outcome {
    let [(big, one), (small, three)] = run_on_both(&UNSAID_AFTER_THE_WALK)?;
    assert!(big.refused > 0 && small.refused > 0);
    assert!(one.0.is_empty());
    assert_eq!(one, three);
    let [mut world, _] = worlds()?;
    world.run_alone_at(&UNSAID_AFTER_THE_WALK, RANK)?;
    world.write_queued_now()?;
    let status = world.status()?;
    assert_eq!(status.rows_unsaid, u64::from(big.refused));
    assert_eq!(status.deferred_refused, u64::from(big.refused));
    // Each read by `get_mut` first: nothing refused, one world at both sizes.
    let [(big, one), (small, three)] = run_on_both(&SAID_AFTER_THE_WALK)?;
    assert_eq!((big.refused, small.refused), (0, 0));
    assert!(!one.0.is_empty());
    assert_eq!(one, three);
    Ok(())
}

#[test]
fn a_record_before_any_walk_is_refused() -> Outcome {
    let [(big, one), (small, three)] = run_on_both(&BEFORE_ANY_WALK)?;
    // One creation per block, each before any walk of its body: the first block of a task as
    // the next ones, after the `get_mut` that ended the body before.
    assert_eq!(big.refused, 1);
    assert_eq!(small.refused, SMALL_BLOCKS);
    assert!(one.0.is_empty());
    assert_eq!(one, three);
    Ok(())
}

#[test]
fn an_uncut_system_keeps_its_order_of_writing() -> Outcome {
    let [(big, one), (small, three)] = run_on_both(&UNCUT_BACKWARDS)?;
    assert_eq!((big.refused, small.refused), (0, 0));
    // The order of the writing: the first handle made took the last row, whatever the blocks.
    let seeds: Vec<u32> = one.0.iter().map(|&(_, seed)| seed).collect();
    assert!(!seeds.is_empty());
    assert!(seeds.windows(2).all(|pair| matches!(pair, [a, b] if a > b)));
    assert_eq!(one, three);
    Ok(())
}

#[test]
fn saying_the_row_allocates_nothing() -> Outcome {
    let [_, mut world] = worlds()?;
    // The first runs make the room of the lanes, of the cases and of the node.
    for _ in 0..3 {
        world.run_alone_at(&SAYS_ITS_ROWS, RANK)?;
        world.write_queued_now()?;
    }
    SAYING_ALLOCATED.store(0, Ordering::Relaxed);
    SAYING_CALLS.store(0, Ordering::Relaxed);
    world.run_alone_at(&SAYS_ITS_ROWS, RANK)?;
    // One call per block, each measured.
    assert_eq!(
        SAYING_CALLS.load(Ordering::Relaxed),
        u64::from(SMALL_BLOCKS)
    );
    assert_eq!(SAYING_ALLOCATED.load(Ordering::Relaxed), 0);
    Ok(())
}
