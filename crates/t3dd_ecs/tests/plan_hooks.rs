//! The tests of the lot ecs-blocs-du-plan of `docs/design/ecs.md` (amendment 70): what the plan,
//! the walk and the building of a system give its parameters — the blocks of the query that
//! gives the blocks and the rows per block of each archetype, the rank of the block a view
//! comes from, a call without blocks, the version the run reads the changes after, a run asked
//! by a parameter, the host lent by the one that assembles the graph, the count of the trims —
//! and that none of it allocates once the first plan is made.

#[path = "common/machine.rs"]
#[expect(
    dead_code,
    reason = "the machine of the tests is shared by every program of tests; these read its default rules only"
)]
mod machine;

use core::marker::PhantomData;
use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{QueryRun, QueryState, RowsChanged};
use t3dd_ecs::{
    BlockRun, Component, DeferredWriter, EcsError, NeedBuild, NeedPlan, PhaseName, Query,
    ReflectedValues, RunCtx, SystemDecl, SystemNeed, SystemNeeds, SystemSetup, TestWorld, World,
    WorldId, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use t3dd_base::test_support::Outcome;

/// A count: every entity of the tests has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hooks.count")]
struct Count(u32);

/// A load of eight words: its rows are wider, so its blocks hold fewer of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hooks.load")]
struct Load {
    a: u64,
    b: u64,
    c: u64,
    d: u64,
    e: u64,
    f: u64,
    g: u64,
    h: u64,
}

/// A mark no entity of a test has unless the test gives it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "hooks.mark")]
struct Mark(u8);

/// The types of the tests.
static HOOKS: t3dd_ecs::ComponentSet = component_set!(hooks: Count, Load, Mark);

/// Fixed (test): the entities of each archetype of the tests: several blocks of each.
const ROWS: u32 = 3_000;

/// Fixed (test): the probes of the tests, one slot each: the tests run at once.
const SLOTS: usize = 20;

/// What the probe of a slot saw: at its building, at each plan and at each task.
struct Seen {
    /// Whether a query was built before it (`NeedBuild::blocks_claimed`).
    claimed: Option<bool>,
    /// The module and the phase of its system.
    module: &'static str,
    phase: Option<PhaseName>,
    /// The blocks of each plan (`NeedPlan::blocks`).
    blocks: Vec<Option<u32>>,
    /// The rows per block of the last plan (`NeedPlan::block_runs`).
    runs: Vec<BlockRun>,
    /// The blocks and the version of the changes of each task.
    tasks: Vec<(Range<u32>, WorldVersion)>,
}

impl Seen {
    /// Nothing seen.
    const fn new() -> Self {
        Self {
            claimed: None,
            module: "",
            phase: None,
            blocks: Vec::new(),
            runs: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

/// What each probe saw, by slot.
static SEEN: [Mutex<Seen>; SLOTS] = [const { Mutex::new(Seen::new()) }; SLOTS];

/// Fixed (test): no version asked, in `ASK_SINCE`.
const NO_SINCE: u64 = u64::MAX;

/// The version each probe asks its run to read the changes after, by slot; `NO_SINCE` for none.
static ASK_SINCE: [AtomicU64; SLOTS] = [const { AtomicU64::new(NO_SINCE) }; SLOTS];

/// What the probe of `slot` saw, kept by a test that failed or not.
fn seen(slot: usize) -> MutexGuard<'static, Seen> {
    SEEN.get(slot)
        .unwrap_or(&SEEN[0])
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A probe asks the rows per block of the plan.
const WANTS_RUNS: u8 = 1;

/// A probe asks a call without blocks.
const WITHOUT_BLOCKS: u8 = 1 << 1;

/// A probe asks its node to run at each plan.
const ASKS_RUN: u8 = 1 << 2;

/// A probe is taken whole by one task.
const ONE_TASK: u8 = 1 << 3;

/// A parameter that writes what it sees in the slot `SLOT`, and asks what `FLAGS` says.
struct Probe<'w, const SLOT: usize, const FLAGS: u8>(PhantomData<&'w ()>);

impl<'w, const SLOT: usize, const FLAGS: u8> SystemNeed for Probe<'w, SLOT, FLAGS> {
    type State = ();
    type Item<'a, 'b>
        = Probe<'a, SLOT, FLAGS>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let mut seen = seen(SLOT);
        seen.claimed = Some(need.blocks_claimed());
        seen.module = need.module();
        seen.phase = need.phase();
        if FLAGS & WANTS_RUNS != 0 {
            need.want_block_runs();
        }
        if FLAGS & WITHOUT_BLOCKS != 0 {
            need.call_without_blocks();
        }
        if FLAGS & ONE_TASK != 0 {
            need.single_task();
        }
        Ok(())
    }

    fn plan(_state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let mut seen = seen(SLOT);
        seen.blocks.push(plan.blocks());
        seen.runs.clear();
        seen.runs.extend_from_slice(plan.block_runs());
        let since = ASK_SINCE
            .get(SLOT)
            .map_or(NO_SINCE, |asked| asked.load(Ordering::Acquire));
        if since != NO_SINCE {
            plan.read_changes_since(WorldVersion(since));
        }
        Ok(())
    }

    fn asks_run(_state: &Self::State, _plan: &NeedPlan<'_>) -> bool {
        FLAGS & ASKS_RUN != 0
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        seen(SLOT).tasks.push((ctx.blocks(), ctx.since()));
        Ok(Probe(PhantomData))
    }
}

/// A parameter that asks its run to read the changes after the version `SINCE`.
struct ReadsSince<'w, const SINCE: u64>(PhantomData<&'w ()>);

impl<'w, const SINCE: u64> SystemNeed for ReadsSince<'w, SINCE> {
    type State = ();
    type Item<'a, 'b>
        = ReadsSince<'a, SINCE>
    where
        'b: 'a;

    fn build(_need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        Ok(())
    }

    fn plan(_state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        plan.read_changes_since(WorldVersion(SINCE));
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        _ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(ReadsSince(PhantomData))
    }
}

/// A parameter whose gate is always shut.
struct Shut<'w>(PhantomData<&'w ()>);

impl<'w> SystemNeed for Shut<'w> {
    type State = ();
    type Item<'a, 'b>
        = Shut<'a>
    where
        'b: 'a;

    fn build(_need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        Ok(())
    }

    fn gate(_state: &Self::State, _plan: &NeedPlan<'_>) -> bool {
        false
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        _ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(Shut(PhantomData))
    }
}

/// A world of the types of the tests, its systems kept from one run to the next.
fn test_world() -> Result<TestWorld, EcsError> {
    TestWorld::new(&[&HOOKS], &[], &machine::rules())
}

/// `count` entities of a count alone, then `count` of a count and a load: two archetypes, in
/// this order, of different rows per block.
fn two_archetypes(world: &mut World, count: u32) -> Result<(), EcsError> {
    for at in 0..count {
        world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(at))]))?;
    }
    for at in 0..count {
        world.create_now(&mut ReflectedValues(&[
            (Count::DECL, &Count(at)),
            (Load::DECL, &Load::default()),
        ]))?;
    }
    Ok(())
}

/// Walks the counts.
fn walk(counts: &mut Query<'_, &Count>) -> Result<(), EcsError> {
    counts.for_each_chunk(|_| {})
}

#[system(module = "hooks", phase = "publish")]
fn blocks_after_query(
    mut counts: Query<'_, &Count>,
    _probe: Probe<'_, 0, 0>,
) -> Result<(), EcsError> {
    walk(&mut counts)
}

#[system(module = "hooks")]
fn blocks_before_query(
    _probe: Probe<'_, 1, 0>,
    mut counts: Query<'_, &Count>,
) -> Result<(), EcsError> {
    walk(&mut counts)
}

#[system(module = "hooks")]
fn blocks_without_query(_probe: Probe<'_, 2, 0>) {}

/// The blocks are given to a parameter written after the query that gives the blocks, at each
/// plan: the count that query planned; before it is planned, and for a system without a query,
/// none.
#[test]
fn blocks_are_given_after_the_query_that_plans_them() -> Outcome {
    let mut world = test_world()?;
    two_archetypes(&mut world, ROWS)?;
    let after = world.run_alone_at(&BLOCKS_AFTER_QUERY, NodeRank(0))?;
    world.run_alone_at(&BLOCKS_BEFORE_QUERY, NodeRank(1))?;
    world.run_alone_at(&BLOCKS_WITHOUT_QUERY, NodeRank(2))?;
    assert!(after.blocks > 2, "several blocks over two archetypes");
    assert_eq!(seen(0).blocks, [Some(after.blocks)]);
    assert_eq!(seen(1).blocks, [None]);
    assert_eq!(seen(2).blocks, [None]);
    Ok(())
}

/// A parameter is told at its building whether a query built before it gives the blocks, and
/// the module and the phase of its system.
#[test]
fn blocks_claimed_says_a_query_before_the_parameter() -> Outcome {
    let world = test_world()?;
    let setup = SystemSetup::new(world.id(), world.types(), NodeRank(0));
    for decl in [
        &BLOCKS_AFTER_QUERY,
        &BLOCKS_BEFORE_QUERY,
        &BLOCKS_WITHOUT_QUERY,
    ] {
        decl.build_for(&setup)?;
    }
    let after = seen(0);
    assert_eq!(after.claimed, Some(true));
    assert_eq!(
        (after.module, after.phase),
        ("hooks", Some(PhaseName("publish")))
    );
    drop(after);
    let before = seen(1);
    assert_eq!(before.claimed, Some(false));
    assert_eq!((before.module, before.phase), ("hooks", None));
    drop(before);
    assert_eq!(seen(2).claimed, Some(false));
    Ok(())
}

#[system(module = "hooks", always)]
fn runs_asked(
    mut counts: Query<'_, &Count>,
    _probe: Probe<'_, 3, WANTS_RUNS>,
) -> Result<(), EcsError> {
    walk(&mut counts)
}

#[system(module = "hooks", always)]
fn runs_not_asked(mut counts: Query<'_, &Count>, _probe: Probe<'_, 4, 0>) -> Result<(), EcsError> {
    walk(&mut counts)
}

/// Whether `runs` cover the blocks `0..blocks` one after the other, each archetype of `rows`
/// rows in as many blocks as its rows per block make.
fn covers(runs: &[BlockRun], blocks: u32, rows: &[u32]) -> bool {
    let mut next = 0_u32;
    runs.len() == rows.len()
        && runs.iter().zip(rows).all(|(run, &rows)| {
            let follows = run.blocks.start == next;
            next = run.blocks.end;
            follows
                && run.rows_per_block.is_power_of_two()
                && run.blocks.len() == rows.div_ceil(run.rows_per_block) as usize
        })
        && next == blocks
}

/// The rows per block are given, archetype by archetype, to a system a parameter of which asked
/// them, at each plan, and to no other; a third archetype adds its own.
#[test]
fn block_runs_are_filled_only_when_asked() -> Outcome {
    let mut world = test_world()?;
    two_archetypes(&mut world, ROWS)?;
    let asked = world.run_alone_at(&RUNS_ASKED, NodeRank(0))?;
    world.run_alone_at(&RUNS_NOT_ASKED, NodeRank(1))?;
    let first = seen(3).runs.clone();
    assert!(covers(&first, asked.blocks, &[ROWS, ROWS]), "{first:?}");
    // The wider rows of the second archetype fill fewer of them per block.
    assert!(
        first[1].rows_per_block < first[0].rows_per_block,
        "{first:?}"
    );
    assert!(
        seen(4).runs.is_empty(),
        "no vector filled for a node that did not ask"
    );
    // A second plan without a change: the same runs.
    world.run_alone_at(&RUNS_ASKED, NodeRank(0))?;
    assert_eq!(seen(3).runs, first);
    // A third archetype: its runs follow.
    world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(0)),
        (Mark::DECL, &Mark(1)),
    ]))?;
    let third = world.run_alone_at(&RUNS_ASKED, NodeRank(0))?;
    let runs = seen(3).runs.clone();
    assert!(covers(&runs, third.blocks, &[ROWS, ROWS, 1]), "{runs:?}");
    world.run_alone_at(&RUNS_NOT_ASKED, NodeRank(1))?;
    assert!(seen(4).runs.is_empty());
    Ok(())
}

/// A view says the rank of its block in the plan of its query, whatever the range of the task
/// that walks it: a task of several blocks over two archetypes, starting past the first.
#[test]
fn a_walk_says_the_rank_of_its_block() -> Outcome {
    let mut world = t3dd_ecs::test_support::world_of_sets(&[&HOOKS])?;
    two_archetypes(&mut world, ROWS)?;
    let mut state = QueryState::<&Count>::new(world.types())?;
    let share = world.storage_binding()?.share();
    let plan = state.plan(&share)?;
    assert!(plan.blocks > 3, "several blocks over two archetypes");
    let range = 1..plan.blocks - 1;
    let mut ranks = Vec::new();
    share
        .query(
            &state,
            QueryRun {
                version: world.version(),
                since: WorldVersion(0),
                blocks: range.clone(),
            },
        )?
        .for_each_chunk(|view| ranks.push(view.block()))?;
    assert_eq!(ranks, range.collect::<Vec<_>>());
    Ok(())
}

#[system(module = "hooks")]
fn empty_cut(
    mut marks: Query<'_, &Mark>,
    _probe: Probe<'_, 5, WITHOUT_BLOCKS>,
) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "hooks")]
fn empty_single(
    mut marks: Query<'_, &Mark>,
    _probe: Probe<'_, 6, { WITHOUT_BLOCKS | ONE_TASK }>,
) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "hooks")]
fn empty_not_asked(mut marks: Query<'_, &Mark>, _probe: Probe<'_, 7, 0>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

/// A query of no block: a node a parameter of which asked it gives one block to the scheduler
/// and its one task the blocks `0..0`, cut or not; a node that did not ask runs no task.
#[test]
fn a_node_without_blocks_is_called_once_when_asked() -> Outcome {
    let mut world = test_world()?;
    two_archetypes(&mut world, 1)?;
    let cut = world.run_alone_at(&EMPTY_CUT, NodeRank(0))?;
    let single = world.run_alone_at(&EMPTY_SINGLE, NodeRank(1))?;
    let not_asked = world.run_alone_at(&EMPTY_NOT_ASKED, NodeRank(2))?;
    assert_eq!((cut.blocks, single.blocks, not_asked.blocks), (1, 1, 0));
    for slot in [5, 6] {
        // One task, given no block.
        let tasks: Vec<(u32, u32)> = seen(slot)
            .tasks
            .iter()
            .map(|(blocks, _)| (blocks.start, blocks.end))
            .collect();
        assert_eq!(tasks, [(0, 0)], "slot {slot}");
        assert_eq!(seen(slot).blocks, [Some(0)]);
    }
    assert!(seen(7).tasks.is_empty());
    Ok(())
}

#[system(module = "hooks")]
fn structure_then_call(_deferred: &mut DeferredWriter<'_>, _probe: Probe<'_, 8, WITHOUT_BLOCKS>) {}

#[system(module = "hooks")]
fn call_then_structure(_probe: Probe<'_, 9, WITHOUT_BLOCKS>, _deferred: &mut DeferredWriter<'_>) {}

/// A system that changes the structure is refused a call without blocks, whatever the order of
/// its parameters, and the refusal says what to do.
#[test]
fn a_structural_node_refuses_calls_without_blocks() -> Outcome {
    let world = test_world()?;
    let setup = SystemSetup::new(world.id(), world.types(), NodeRank(0));
    for decl in [&STRUCTURE_THEN_CALL, &CALL_THEN_STRUCTURE] {
        let refused = decl.build_for(&setup).err();
        let Some(EcsError::DeclarationRefused { ty, reason }) = refused else {
            return Err(format!("{} not refused: {refused:?}", decl.name).into());
        };
        assert_eq!(ty, decl.name);
        assert!(
            reason.contains("write the structure in another system"),
            "{reason}"
        );
    }
    Ok(())
}

/// The rows the system of the changes read at its last run.
static CHANGED_READ: AtomicU64 = AtomicU64::new(0);

#[system(module = "hooks")]
fn read_changes(
    mut counts: Query<'_, &Count, RowsChanged<Count>>,
    _probe: Probe<'_, 10, ASKS_RUN>,
) -> Result<(), EcsError> {
    CHANGED_READ.store(0, Ordering::Release);
    counts.for_each(|_| {
        CHANGED_READ.fetch_add(1, Ordering::AcqRel);
    })
}

#[system(module = "hooks")]
fn read_changes_twice(_probe: Probe<'_, 11, ASKS_RUN>, _since: ReadsSince<'_, 1>) {}

/// The last version of the changes the probe of `slot` was given.
fn last_since(slot: usize) -> Option<WorldVersion> {
    seen(slot).tasks.last().map(|&(_, since)| since)
}

/// A run reads the changes after the version a parameter gave at its plan, 0 every row; the
/// next run that gives none reads after the run before, as if none was given; given by two
/// parameters, the oldest wins.
#[test]
fn changes_are_read_since_the_version_given_at_the_plan() -> Outcome {
    let mut world = test_world()?;
    two_archetypes(&mut world, ROWS)?;
    let all = u64::from(ROWS) * 2;
    let first = world.run_alone_at(&READ_CHANGES, NodeRank(0))?;
    assert_eq!(CHANGED_READ.load(Ordering::Acquire), all);
    // Nothing changed: nothing read after the last run.
    let second = world.run_alone_at(&READ_CHANGES, NodeRank(0))?;
    assert_eq!(CHANGED_READ.load(Ordering::Acquire), 0);
    assert_eq!(last_since(10), Some(first.version));
    // From 0: every row again.
    ASK_SINCE[10].store(0, Ordering::Release);
    let third = world.run_alone_at(&READ_CHANGES, NodeRank(0))?;
    assert_eq!(CHANGED_READ.load(Ordering::Acquire), all);
    assert_eq!(last_since(10), Some(WorldVersion(0)));
    assert!(second.version < third.version);
    // None given: after the run before, the one row born since alone, in an archetype of its
    // own (the marks of a chunk would keep the rows beside it).
    ASK_SINCE[10].store(NO_SINCE, Ordering::Release);
    world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(0)),
        (Mark::DECL, &Mark(0)),
    ]))?;
    world.run_alone_at(&READ_CHANGES, NodeRank(0))?;
    assert_eq!(CHANGED_READ.load(Ordering::Acquire), 1);
    assert_eq!(last_since(10), Some(third.version));
    // Two parameters: the oldest of 2 and 1, then of 0 and 1.
    ASK_SINCE[11].store(2, Ordering::Release);
    world.run_alone_at(&READ_CHANGES_TWICE, NodeRank(1))?;
    assert_eq!(last_since(11), Some(WorldVersion(1)));
    ASK_SINCE[11].store(0, Ordering::Release);
    world.run_alone_at(&READ_CHANGES_TWICE, NodeRank(1))?;
    assert_eq!(last_since(11), Some(WorldVersion(0)));
    Ok(())
}

#[system(module = "hooks")]
fn asks_its_run(
    mut counts: Query<'_, &Count>,
    _probe: Probe<'_, 12, ASKS_RUN>,
) -> Result<(), EcsError> {
    walk(&mut counts)
}

#[system(module = "hooks")]
fn asks_nothing(mut counts: Query<'_, &Count>, _probe: Probe<'_, 13, 0>) -> Result<(), EcsError> {
    walk(&mut counts)
}

#[system(module = "hooks")]
fn asks_behind_a_shut_gate(
    mut counts: Query<'_, &Count>,
    _probe: Probe<'_, 14, ASKS_RUN>,
    _shut: Shut<'_>,
) -> Result<(), EcsError> {
    walk(&mut counts)
}

/// A grouping of parameters: it asks the run when one of its fields does.
#[derive(SystemNeeds)]
struct Grouped<'w> {
    _probe: Probe<'w, 15, ASKS_RUN>,
    _quiet: Probe<'w, 16, 0>,
}

#[system(module = "hooks")]
fn asks_in_a_grouping(
    mut counts: Query<'_, &Count>,
    _grouped: Grouped<'_>,
) -> Result<(), EcsError> {
    walk(&mut counts)
}

/// A parameter asks its node to run although nothing it watches moved, alone or in a grouping;
/// a gate shut wins; a node no parameter of which asks runs only on a change.
#[test]
fn a_parameter_asks_its_node_to_run() -> Outcome {
    let mut world = test_world()?;
    two_archetypes(&mut world, 1)?;
    let systems: [(&'static SystemDecl, [bool; 2]); 4] = [
        (&ASKS_ITS_RUN, [true, true]),
        (&ASKS_NOTHING, [true, false]),
        (&ASKS_BEHIND_A_SHUT_GATE, [false, false]),
        (&ASKS_IN_A_GROUPING, [true, true]),
    ];
    for round in 0..2 {
        for (rank, (decl, ran)) in (0_u32..).zip(systems) {
            let report = world.run_alone_at(decl, NodeRank(rank))?;
            assert_eq!(
                report.blocks > 0,
                ran[round],
                "{} at round {round}",
                decl.name
            );
        }
    }
    Ok(())
}

/// What the host of the tests saw: the worlds of the systems built with it.
struct HostProbe {
    worlds: Mutex<Vec<WorldId>>,
}

/// A parameter that needs the host of the tests, and keeps the world it was built for in it.
struct NeedsHost<'w>(PhantomData<&'w ()>);

impl<'w> SystemNeed for NeedsHost<'w> {
    type State = ();
    type Item<'a, 'b>
        = NeedsHost<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let host = need
            .host()
            .and_then(|host| host.downcast_ref::<HostProbe>())
            .ok_or(EcsError::DeclarationRefused {
                ty: need.system(),
                reason: "no host of the tests lent",
            })?;
        host.worlds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(need.world());
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        _ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(NeedsHost(PhantomData))
    }
}

#[system(module = "hooks")]
fn with_host(_host: NeedsHost<'_>) {}

/// The host lent to the building of a system reaches its parameters, on each world; without
/// one, a parameter finds none.
#[test]
fn the_host_lent_at_build_reaches_the_parameters() -> Outcome {
    let (first, second) = (test_world()?, test_world()?);
    let probe = HostProbe {
        worlds: Mutex::new(Vec::new()),
    };
    for world in [&first, &second] {
        let setup = SystemSetup::new(world.id(), world.types(), NodeRank(0)).with_host(&probe);
        WITH_HOST.build_for(&setup)?;
    }
    assert_eq!(
        *probe.worlds.lock().unwrap_or_else(PoisonError::into_inner),
        [first.id(), second.id()]
    );
    let setup = SystemSetup::new(first.id(), first.types(), NodeRank(0));
    assert!(matches!(
        WITH_HOST.build_for(&setup).err(),
        Some(EcsError::DeclarationRefused { .. })
    ));
    Ok(())
}

/// Each trim of the world that succeeds moves its count, read by the world and by a share; one
/// that fails does not.
#[test]
fn a_trim_moves_the_count_of_trims() -> Outcome {
    let mut world = t3dd_ecs::test_support::world_of_sets(&[&HOOKS])?;
    assert_eq!(world.trims(), 0);
    world.trim(TrimScope::All, &mut TrimReport::new())?;
    world.trim(TrimScope::Pools, &mut TrimReport::new())?;
    assert_eq!(world.trims(), 2);
    let share = world.storage_binding()?.share();
    assert_eq!(share.trims(), 2);
    // A trim that fails (the layouts read by a share, so the stores cannot change) does not
    // count: the room is given back at the next trim that succeeds.
    let layouts = share.layouts()?;
    assert!(
        world
            .trim(TrimScope::Pools, &mut TrimReport::new())
            .is_err()
    );
    drop(layouts);
    assert_eq!((world.trims(), share.trims()), (2, 2));
    world.trim(TrimScope::Pools, &mut TrimReport::new())?;
    assert_eq!(share.trims(), 3);
    Ok(())
}

/// What the parameter of the measure read, so that nothing it reads is taken out.
static QUIET_READ: AtomicU64 = AtomicU64::new(0);

/// A parameter that takes every hook of the plan, and writes nothing that allocates.
struct EveryHook<'w>(PhantomData<&'w ()>);

impl<'w> SystemNeed for EveryHook<'w> {
    type State = ();
    type Item<'a, 'b>
        = EveryHook<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        need.want_block_runs();
        need.call_without_blocks();
        Ok(())
    }

    fn plan(_state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let rows: u64 = plan
            .block_runs()
            .iter()
            .map(|run| u64::from(run.rows_per_block) * run.blocks.len() as u64)
            .sum();
        let blocks = u64::from(plan.blocks().unwrap_or(0));
        let share = plan.share();
        let removals = share.removals_after(WorldVersion(0))?;
        let read = rows + blocks + u64::from(removals.count) + share.trims();
        QUIET_READ.fetch_add(read, Ordering::Relaxed);
        plan.read_changes_since(WorldVersion(0));
        Ok(())
    }

    fn asks_run(_state: &Self::State, _plan: &NeedPlan<'_>) -> bool {
        true
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        QUIET_READ.fetch_add(ctx.since().0, Ordering::Relaxed);
        Ok(EveryHook(PhantomData))
    }
}

#[system(module = "hooks")]
fn every_hook(mut counts: Query<'_, &Count>, _hooks: EveryHook<'_>) -> Result<(), EcsError> {
    counts.for_each_chunk(|view| {
        QUIET_READ.fetch_add(u64::from(view.block()), Ordering::Relaxed);
    })
}

#[system(module = "hooks", always)]
fn no_hook(mut counts: Query<'_, &Count>) -> Result<(), EcsError> {
    counts.for_each_chunk(|view| {
        QUIET_READ.fetch_add(view.len() as u64, Ordering::Relaxed);
    })
}

#[system(module = "hooks")]
fn every_hook_on_nothing(
    mut marks: Query<'_, &Mark>,
    _hooks: EveryHook<'_>,
) -> Result<(), EcsError> {
    marks.for_each_chunk(|view| {
        QUIET_READ.fetch_add(u64::from(view.block()), Ordering::Relaxed);
    })
}

#[system(module = "hooks", always)]
fn no_hook_on_nothing(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|view| {
        QUIET_READ.fetch_add(view.len() as u64, Ordering::Relaxed);
    })
}

/// Fixed (test): the runs of each system before the one measured: the first builds and binds
/// its node, and its plan makes the room of the vector of the rows per block.
const WARM_RUNS: u32 = 3;

/// The allocations of a run of `decl`, kept by `world` at `rank`.
fn measured_run(
    world: &mut TestWorld,
    decl: &'static SystemDecl,
    rank: u32,
) -> Result<u64, EcsError> {
    let mut report = Err(EcsError::NodeNotBound);
    let allocations =
        allocation_counter::measure(|| report = world.run_alone_at(decl, NodeRank(rank)))
            .count_total;
    report?;
    Ok(allocations)
}

/// Once the first plan is made, the hooks of the plan, of the walk and of the run allocate
/// nothing: a run of a system that takes them all allocates what a run of the same query
/// without them does, and its call without blocks too.
#[test]
fn the_plan_hooks_allocate_nothing() -> Outcome {
    let mut world = test_world()?;
    two_archetypes(&mut world, ROWS)?;
    // A removal, so that the count of the removals reads the log.
    let gone = world.create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark(0))]))?;
    world.destroy_now(gone)?;
    for _ in 0..WARM_RUNS {
        world.run_alone_at(&EVERY_HOOK, NodeRank(0))?;
        world.run_alone_at(&NO_HOOK, NodeRank(1))?;
        world.run_alone_at(&EVERY_HOOK_ON_NOTHING, NodeRank(2))?;
        world.run_alone_at(&NO_HOOK_ON_NOTHING, NodeRank(3))?;
    }
    // The sums of the last plan given again.
    let hooked = measured_run(&mut world, &EVERY_HOOK, 0)?;
    let plain = measured_run(&mut world, &NO_HOOK, 1)?;
    assert_eq!(hooked, plain, "the hooks allocate");
    // A query of no block: the call without blocks.
    let hooked = measured_run(&mut world, &EVERY_HOOK_ON_NOTHING, 2)?;
    let plain = measured_run(&mut world, &NO_HOOK_ON_NOTHING, 3)?;
    assert_eq!(hooked, plain, "the call without blocks allocates");
    // A row more in an archetype matched, out of the measure, before each run: each plan sums
    // again, and the rows per block are written again in their room.
    world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(0))]))?;
    let hooked = measured_run(&mut world, &EVERY_HOOK, 0)?;
    world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(0))]))?;
    let plain = measured_run(&mut world, &NO_HOOK, 1)?;
    assert_eq!(hooked, plain, "the sums made again allocate");
    Ok(())
}
