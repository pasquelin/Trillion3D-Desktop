//! The tests of the lot ecs-L12 of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md`
//! (`006-systemes-ressources-et-couts.md` precision 28 point 1): a parameter narrows the first query of its node to a window of rows
//! in the order of the query; the node plans the blocks the window touches only, and each task
//! walks its range of them, the rows of the first and of the last block cut. The same rows at
//! two sizes of block, on one participant and on four, the window inside one block, across
//! blocks, archetypes and groups, running on past the last row to the first, into the block it
//! started in; each row served once; nothing allocated; the refusals.

#[path = "common/machine.rs"]
mod machine;

#[path = "common/page_rules.rs"]
mod page_rules;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

#[path = "common/runner.rs"]
#[expect(
    dead_code,
    reason = "the bench of a step is shared by several programs of tests; these use only `Runner` and `Machine`"
)]
mod runner;

use core::marker::PhantomData;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use t3dd_base::HasErrorCode;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_ecs::query::{Enabled, QueryState, RowsChanged};
use t3dd_ecs::{
    Component, ComponentSet, DeferredWriter, EcsError, EcsRules, GroupKey, NeedBuild, NeedPlan,
    Query, ReflectedValues, RunCtx, SystemDecl, SystemNeed, SystemNeeds, TestWorld, TypeRegistry,
    World, component_set, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use runner::{Machine, Runner};

/// The rank of a row among the rows made, the same in every world of a test.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.seed")]
struct Seed(u32);

/// How many times the system that walks every row served a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.served")]
struct Served(u32);

/// How many times the system that walks the rows switched on served a row. Marked row by row
/// whatever the build: under marks per chunk (the default of a build without
/// `row-tracking-default`), one row changed makes its whole chunk pass `RowsChanged`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.lit_served")]
#[component(tracking = "rows")]
struct LitServed(u32);

/// A switch every row is born with, on; some are switched off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.lit")]
#[component(toggle)]
struct Lit(u8);

/// A wide value: the rows of its archetype fill fewer of them a block.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.wide")]
struct Wide([u64; 4]);

/// The key that groups the rows of the third archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.band")]
#[component(group_key)]
struct Band(u16);

impl GroupKey for Band {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

/// What the system that changes the structure made for a row: the case of the test, and the
/// seed of the row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "window.made")]
struct Made {
    case: u32,
    seed: u32,
}

static WINDOW_TYPES: ComponentSet =
    component_set!(window: Seed, Served, LitServed, Lit, Wide, Band, Made);

/// Fixed (test): the window parameters of the tests, one slot each: the tests run at once.
const SLOTS: usize = 8;

/// The first rank of the window of each slot.
static STARTS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];

/// The rows of the window of each slot.
static LENS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

/// The blocks the node of each slot planned at its last run: the end of the ranges its tasks
/// were given, the largest.
static PLANNED: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

/// The case the system that changes the structure writes in what it makes.
static CASE: AtomicU32 = AtomicU32::new(0);

/// The runs of no row `serve_lit` was given: none, a run is given for rows of the window.
static EMPTY_RUNS: AtomicU32 = AtomicU32::new(0);

/// Sets the window of `slot`, and forgets the blocks it planned.
fn set_window(slot: usize, start: u64, len: u32) {
    if let (Some(first), Some(rows), Some(planned)) =
        (STARTS.get(slot), LENS.get(slot), PLANNED.get(slot))
    {
        first.store(start, Ordering::Release);
        rows.store(len, Ordering::Release);
        planned.store(0, Ordering::Release);
    }
}

/// The blocks the node of `slot` planned at its last run.
fn planned(slot: usize) -> u32 {
    PLANNED
        .get(slot)
        .map_or(0, |planned| planned.load(Ordering::Acquire))
}

/// A parameter that narrows the first query of its system to the window of the slot `SLOT`,
/// declared at its building, and notes the blocks each task is given.
struct Window<'w, const SLOT: usize>(PhantomData<&'w ()>);

impl<'w, const SLOT: usize> SystemNeed for Window<'w, SLOT> {
    type State = ();
    type Item<'a, 'b>
        = Window<'a, SLOT>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        need.want_row_window();
        Ok(())
    }

    fn plan(_state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let start = STARTS
            .get(SLOT)
            .map_or(0, |start| start.load(Ordering::Acquire));
        let len = LENS.get(SLOT).map_or(0, |len| len.load(Ordering::Acquire));
        plan.narrow_rows(start, len)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        if let Some(planned) = PLANNED.get(SLOT) {
            planned.fetch_max(ctx.blocks().end, Ordering::AcqRel);
        }
        Ok(Window(PhantomData))
    }
}

/// A parameter that asks a window of rows it did not declare at its building.
struct Undeclared<'w>(PhantomData<&'w ()>);

impl<'w> SystemNeed for Undeclared<'w> {
    type State = ();
    type Item<'a, 'b>
        = Undeclared<'a>
    where
        'b: 'a;

    fn build(_need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        Ok(())
    }

    fn plan(_state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        plan.narrow_rows(0, 1)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        _ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(Undeclared(PhantomData))
    }
}

/// What `Laps` was told of the first query of its system once every parameter was planned: the
/// rows a window counts, and whether the query keeps its rows by what changed.
static TOLD: Mutex<Vec<Option<(u32, bool)>>> = Mutex::new(Vec::new());

/// A parameter that serves the rows lap by lap: here the three rows from the second.
struct Laps<'w>(PhantomData<&'w ()>);

impl<'w> SystemNeed for Laps<'w> {
    type State = ();
    type Item<'a, 'b>
        = Laps<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        need.want_row_laps();
        Ok(())
    }

    fn plan_rows(_state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let told = plan.rows().map(|rows| (rows, plan.filters_changes()));
        TOLD.locked().push(told);
        if told.is_some() {
            plan.narrow_rows(1, 3)?;
        }
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        _ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(Laps(PhantomData))
    }
}

/// Its parameter of laps before its query, which filters nothing.
#[system(module = "window", always)]
fn laps_first(_laps: Laps<'_>, mut served: Query<'_, &mut Served>) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Its parameter of laps after its query, which keeps the rows changed.
#[system(module = "window", always)]
fn laps_last(
    mut served: Query<'_, &Served, RowsChanged<Served>>,
    _laps: Laps<'_>,
) -> Result<(), EcsError> {
    served.for_each(|_| {})
}

/// A grouping that holds a parameter of laps.
#[derive(SystemNeeds)]
struct Grouped<'w> {
    _laps: Laps<'w>,
}

/// Its parameter of laps in a grouping: planned as one given alone.
#[system(module = "window", always)]
fn laps_grouped(_group: Grouped<'_>, mut served: Query<'_, &mut Served>) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Laps without a query: nothing to narrow, not refused.
#[system(module = "window", always)]
fn laps_alone(_laps: Laps<'_>) {}

/// Laps of a system `predicted` that reads: never narrowed.
#[system(module = "window", always, predicted)]
fn laps_predicted(_laps: Laps<'_>, mut served: Query<'_, &Served>) -> Result<(), EcsError> {
    served.for_each(|_| {})
}

/// Laps of a system `predicted` whose first query writes: refused at its building.
#[system(module = "window", always, predicted)]
fn laps_predicted_writer(
    _laps: Laps<'_>,
    mut served: Query<'_, &mut Served>,
) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// A parameter that reserves an output per block of the plan.
struct PerBlock<'w>(PhantomData<&'w ()>);

impl<'w> SystemNeed for PerBlock<'w> {
    type State = ();
    type Item<'a, 'b>
        = PerBlock<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        need.want_block_runs();
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        _ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(PerBlock(PhantomData))
    }
}

/// A system that reserves an output per block and asks a window: refused at its building.
#[system(module = "window", always)]
fn window_with_outputs(
    mut served: Query<'_, &mut Served>,
    _output: PerBlock<'_>,
    _window: Window<'_, 6>,
) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Serves each row of its window once.
#[system(module = "window", always)]
fn serve(mut served: Query<'_, &mut Served>, _window: Window<'_, 0>) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Serves each row of its window switched on once, by the runs of rows switched on; counts the
/// runs of no row it is given.
#[system(module = "window", always)]
fn serve_lit(
    mut served: Query<'_, &mut LitServed, Enabled<Lit>>,
    _window: Window<'_, 1>,
) -> Result<(), EcsError> {
    served.for_each_chunk(|view| {
        if view.is_empty() {
            EMPTY_RUNS.fetch_add(1, Ordering::AcqRel);
        }
        view.split().write_tracked(|served| LitServed(served.0 + 1));
    })
}

/// Makes one entity for each row of its window, each record at the row its view says.
#[system(module = "window", always, touches(Made))]
fn make(
    mut seeds: Query<'_, &Seed>,
    deferred: &mut DeferredWriter<'_>,
    _window: Window<'_, 2>,
) -> Result<(), EcsError> {
    let case = CASE.load(Ordering::Acquire);
    seeds.for_each_chunk(|view| {
        let rows = view.rows();
        for ((_, _), seed) in rows.zip(view.split()) {
            deferred.create(&mut ReflectedValues(&[(
                Made::DECL,
                &Made { case, seed: seed.0 },
            )]));
        }
    })
}

/// Serves each row of its window once, as `serve`, at the slot of the test of the allocations.
#[system(module = "window", always)]
fn serve_measured(
    mut served: Query<'_, &mut Served>,
    _window: Window<'_, 3>,
) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Serves the rows of its window whose count changed since its last run, a type it writes itself;
/// its second query writes, so that one task walks every block of the window.
#[system(module = "window", always)]
fn serve_changed(
    mut served: Query<'_, &mut LitServed, RowsChanged<LitServed>>,
    _made: Query<'_, &mut Made>,
    _window: Window<'_, 7>,
) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Serves its window in a world without a row.
#[system(module = "window", always)]
fn serve_empty(mut served: Query<'_, &mut Served>, _window: Window<'_, 4>) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// The same walk, without a window: what the run of `serve_measured` is compared with.
#[system(module = "window", always)]
fn serve_plain(mut served: Query<'_, &mut Served>) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// A system without a query that asks a window: refused at its building.
#[system(module = "window", always)]
fn window_without_query(_window: Window<'_, 4>) -> Result<(), EcsError> {
    Ok(())
}

/// A system whose parameter asks a window it did not declare: refused at its plan.
#[system(module = "window", always)]
fn window_undeclared(
    mut served: Query<'_, &mut Served>,
    _window: Undeclared<'_>,
) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Two windows asked at one plan: refused at the plan.
#[system(module = "window", always)]
fn window_twice(
    mut served: Query<'_, &mut Served>,
    _window: Window<'_, 5>,
    _again: Window<'_, 5>,
) -> Result<(), EcsError> {
    served.for_each(|mut served| served.0 += 1)
}

/// Fixed (test): the rows of each of the two archetypes without a group.
const PLAIN_ROWS: u32 = 1_500;

/// Fixed (test): the keys of the groups of the third archetype, in the order their first rows
/// are made: not the order of the keys.
const BANDS: [u16; 3] = [7, 2, 5];

/// Fixed (test): the rows of each group.
const BAND_ROWS: u32 = 700;

/// Fixed (test): one row in this many is switched off.
const OFF_EVERY: u32 = 5;

/// The bytes of a chunk of the world of big blocks.
const BIG_CHUNK_BYTES: u32 = 256 * 1024;

/// The rows of the tests, made in one order in every world: rows of the first archetype, of
/// the second (wider rows), and of three groups of the third, made in turn; one row in
/// `OFF_EVERY` switched off.
fn fill(world: &mut World) -> Result<(), EcsError> {
    let lit = world.types().key_of::<Lit>().ok_or(EcsError::UnknownType)?;
    let mut seed = 0_u32;
    let mut made = |world: &mut World, values: &mut ReflectedValues<'_>| -> Result<(), EcsError> {
        let entity = world.create_now(values)?;
        if seed.is_multiple_of(OFF_EVERY) {
            world.set_enabled_now(entity, lit, false)?;
        }
        seed += 1;
        Ok(())
    };
    for at in 0..PLAIN_ROWS {
        let s = Seed(at);
        made(
            world,
            &mut ReflectedValues(&[
                (Seed::DECL, &s),
                (Served::DECL, &Served(0)),
                (LitServed::DECL, &LitServed(0)),
                (Lit::DECL, &Lit(1)),
            ]),
        )?;
    }
    for at in 0..PLAIN_ROWS {
        let s = Seed(PLAIN_ROWS + at);
        made(
            world,
            &mut ReflectedValues(&[
                (Seed::DECL, &s),
                (Served::DECL, &Served(0)),
                (LitServed::DECL, &LitServed(0)),
                (Lit::DECL, &Lit(1)),
                (Wide::DECL, &Wide([u64::from(at); 4])),
            ]),
        )?;
    }
    let mut next = 2 * PLAIN_ROWS;
    for _ in 0..BAND_ROWS {
        for band in BANDS {
            let s = Seed(next);
            next += 1;
            made(
                world,
                &mut ReflectedValues(&[
                    (Seed::DECL, &s),
                    (Served::DECL, &Served(0)),
                    (LitServed::DECL, &LitServed(0)),
                    (Lit::DECL, &Lit(1)),
                    (Band::DECL, &Band(band)),
                ]),
            )?;
        }
    }
    Ok(())
}

/// A world of the types of the tests, made with `rules`, filled.
fn world_with(rules: &EcsRules) -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&WINDOW_TYPES);
    let mut world = World::new(&types.freeze()?, rules)?;
    fill(&mut world)?;
    Ok(world)
}

/// The two sizes of block of the tests: big blocks, and blocks of a page.
fn rules() -> [EcsRules; 2] {
    [
        machine::rules_with_chunk(BIG_CHUNK_BYTES, 1),
        page_rules::page_rules(),
    ]
}

/// What a test reads of a world in the order of the query: each row's seed, whether it is
/// switched on, and the rank of its block in the plan of the query.
type Order = Vec<(u32, bool, u32)>;

/// The order of the query of the rows of `world`.
fn order(world: &mut World) -> Result<Order, EcsError> {
    let since = world.version();
    let mut rows = Vec::new();
    let mut state = QueryState::<(&Seed, &Served)>::new(world.types())?;
    world.query(&mut state, since)?.for_each_chunk(|view| {
        let block = view.block();
        let (seeds, _) = view.split();
        for seed in seeds {
            rows.push((seed.0, false, block));
        }
    })?;
    let mut lit = BTreeSet::new();
    let mut state = QueryState::<&Seed, Enabled<Lit>>::new(world.types())?;
    world.query(&mut state, since)?.for_each(|seed| {
        lit.insert(seed.0);
    })?;
    for row in &mut rows {
        row.1 = lit.contains(&row.0);
    }
    Ok(rows)
}

/// The ranks of the query in a window of `len` rows from `start`, from its first row on.
fn window_ranks(rows: usize, start: u64, len: u32) -> Vec<usize> {
    let len = usize::try_from(len).unwrap_or(usize::MAX);
    if rows == 0 || len >= rows {
        return (0..rows).collect();
    }
    let first = usize::try_from(start % u64::try_from(rows).unwrap_or(u64::MAX)).unwrap_or(0);
    (0..len).map(|at| (first + at) % rows).collect()
}

/// What a test expects of a window: the seeds served, those switched on among them, and the
/// blocks the window touches.
#[derive(PartialEq, Eq, Debug)]
struct Expected {
    served: BTreeSet<u32>,
    lit: BTreeSet<u32>,
    blocks: u32,
}

/// What the window of `len` rows from `start` keeps of `order`.
fn expected(order: &[(u32, bool, u32)], start: u64, len: u32) -> Expected {
    let mut served = BTreeSet::new();
    let mut lit = BTreeSet::new();
    let mut blocks = BTreeSet::new();
    for rank in window_ranks(order.len(), start, len) {
        if let Some(&(seed, on, block)) = order.get(rank) {
            served.insert(seed);
            if on {
                lit.insert(seed);
            }
            blocks.insert(block);
        }
    }
    Expected {
        served,
        lit,
        blocks: u32::try_from(blocks.len()).unwrap_or(u32::MAX),
    }
}

/// The counts of each seed in `world`: served, and served while switched on.
fn counts(world: &mut World) -> Result<BTreeMap<u32, (u32, u32)>, EcsError> {
    let since = world.version();
    let mut seen = BTreeMap::new();
    let mut state = QueryState::<(&Seed, &Served, &LitServed)>::new(world.types())?;
    world
        .query(&mut state, since)?
        .for_each(|(seed, served, lit)| {
            seen.insert(seed.0, (served.0, lit.0));
        })?;
    Ok(seen)
}

/// The seeds the system that changes the structure made at the case `case`, in the order its
/// records were applied.
fn made_at(world: &mut World, case: u32) -> Result<Vec<u32>, EcsError> {
    let since = world.version();
    let mut seeds = Vec::new();
    let mut state = QueryState::<&Made>::new(world.types())?;
    world.query(&mut state, since)?.for_each(|made| {
        if made.case == case {
            seeds.push(made.seed);
        }
    })?;
    Ok(seeds)
}

/// The windows of the tests, by their first rank and their rows, against the rows of the query
/// (`rows`): inside a block, across blocks and archetypes, past the last row to the first, into
/// the block it started in, a start past the rows, every row, more, none.
fn windows(rows: u64) -> Vec<(u64, u32)> {
    let all = u32::try_from(rows).unwrap_or(u32::MAX);
    vec![
        (3, 5),
        (100, 1_400),
        (1_400, 300),
        (rows - 40, 90),
        (rows / 2 + 3, all - 1),
        (rows + 17, 1_000),
        (rows * 5 + 1, 2_222),
        (9, all),
        (9, all + 10),
        (11, 0),
        (u64::from(2 * PLAIN_ROWS + 650), 1_300),
    ]
}

/// The rows served at each window of `windows`, by the three systems, in a world of `rules`
/// played on `workers` workers of frame and the test thread: each checked against what the
/// order of the query of that world expects. The orders of the query, for the caller to
/// compare from one size of block to the other.
fn play_windows(rules: &EcsRules, workers: u32) -> Outcome<Vec<u32>> {
    let world = world_with(rules)?;
    let mut runner = Runner::start(workers)?;
    let mut machine = Machine::new(&mut runner, world, &[&SERVE, &SERVE_LIT, &MAKE])?;
    let order = order(machine.world()?)?;
    let rows = u64::try_from(order.len())?;
    // Several blocks of each archetype in the world of blocks of a page.
    let blocks = order.last().map_or(0, |row| row.2 + 1);
    assert!(blocks >= 3, "{blocks} blocks");
    for (case, (start, len)) in (1_u32..).zip(windows(rows)) {
        for slot in 0..3 {
            set_window(slot, start, len);
        }
        CASE.store(case, Ordering::Release);
        let before = counts(machine.world()?)?;
        machine.play(1)?;
        let after = counts(machine.world()?)?;
        let want = expected(&order, start, len);
        let mut served = BTreeSet::new();
        let mut lit = BTreeSet::new();
        for (seed, &(was_served, was_lit)) in &before {
            let &(now_served, now_lit) = after.get(seed).ok_or("a row lost")?;
            // Each row of the window once, and no other.
            match (now_served - was_served, now_lit - was_lit) {
                (0, 0) => {}
                (1, more) if more <= 1 => {
                    served.insert(*seed);
                    if more == 1 {
                        lit.insert(*seed);
                    }
                }
                twice => {
                    return Err(format!("seed {seed} served {twice:?} at {start}, {len}").into());
                }
            }
        }
        let made = made_at(machine.world()?, case)?;
        let label = format!("window {start}, {len} on {workers} workers");
        assert_eq!(served, want.served, "{label}");
        assert_eq!(lit, want.lit, "{label}");
        // The records are applied in the order of the query, the same at any size of block.
        let mut ranks = window_ranks(order.len(), start, len);
        ranks.sort_unstable();
        let in_order: Vec<u32> = ranks
            .iter()
            .filter_map(|&rank| order.get(rank).map(|row| row.0))
            .collect();
        assert_eq!(made, in_order, "{label}");
        // The blocks the window touches, and no other.
        for slot in 0..3 {
            assert_eq!(planned(slot), want.blocks, "{label}, slot {slot}");
        }
    }
    machine.release()?;
    Ok(order.iter().map(|row| row.0).collect())
}

#[test]
fn narrowed_rows_same_any_chunk_size_and_cut() -> Outcome {
    let mut orders = Vec::new();
    for rules in rules() {
        for workers in [0, 3] {
            orders.push(play_windows(&rules, workers)?);
        }
    }
    assert_eq!(EMPTY_RUNS.load(Ordering::Acquire), 0);
    // The order of the query is the same at both sizes of block.
    assert!(
        orders
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a == b))
    );
    Ok(())
}

#[test]
fn a_window_back_in_its_first_block_serves_only_the_rows_changed_before_the_run() -> Outcome {
    for rules in rules() {
        let world = world_with(&rules)?;
        let mut runner = Runner::start(3)?;
        let mut machine = Machine::new(&mut runner, world, &[&SERVE_CHANGED])?;
        let order = order(machine.world()?)?;
        let rows = u64::try_from(order.len())?;
        // The first run, which never read, serves every row.
        set_window(7, 0, u32::MAX);
        machine.play(1)?;
        // One row in three changed; the window leaves one row out and comes back to its block.
        let world = machine.world()?;
        let since = world.version();
        let mut state = QueryState::<(&Seed, &mut LitServed)>::new(world.types())?;
        world
            .query(&mut state, since)?
            .for_each(|(seed, mut served)| {
                if seed.0.is_multiple_of(3) {
                    served.0 += 10;
                }
            })?;
        let before = counts(machine.world()?)?;
        let (start, len) = (rows / 2 + 3, u32::try_from(rows - 1)?);
        set_window(7, start, len);
        machine.play(1)?;
        let after = counts(machine.world()?)?;
        let served: BTreeSet<u32> = before
            .iter()
            .filter(|&(seed, &(_, was))| after.get(seed).is_some_and(|&(_, now)| now == was + 1))
            .map(|(&seed, _)| seed)
            .collect();
        let mut want = expected(&order, start, len);
        want.served.retain(|seed| seed.is_multiple_of(3));
        assert_eq!(served, want.served);
        assert_eq!(planned(7), want.blocks);
        machine.release()?;
    }
    Ok(())
}

#[test]
fn a_window_of_an_empty_world_plans_nothing() -> Outcome {
    let mut world = TestWorld::new(&[&WINDOW_TYPES], &[], &machine::rules())?;
    set_window(4, 17, 5);
    world.run_alone_at(&SERVE_EMPTY, NodeRank(0))?;
    assert_eq!(planned(4), 0);
    Ok(())
}

#[test]
fn the_window_of_a_plan_allocates_nothing() -> Outcome {
    let mut world = TestWorld::new(&[&WINDOW_TYPES], &[], &page_rules::page_rules())?;
    fill(&mut world)?;
    let rows = u64::from(PLAIN_ROWS) * 2 + u64::from(BAND_ROWS) * 3;
    // A window that runs on past the last row into the block it started in.
    set_window(3, rows / 2 + 3, u32::try_from(rows - 1)?);
    for _ in 0..3 {
        world.run_alone_at(&SERVE_MEASURED, NodeRank(0))?;
        world.run_alone_at(&SERVE_PLAIN, NodeRank(1))?;
    }
    let measured =
        |world: &mut TestWorld, decl: &'static SystemDecl, rank| -> Result<u64, EcsError> {
            let mut report = Err(EcsError::NodeNotBound);
            let allocations = allocations_of!(|| report = world.run_alone_at(decl, NodeRank(rank)));
            report?;
            Ok(allocations)
        };
    let narrowed = measured(&mut world, &SERVE_MEASURED, 0)?;
    let plain = measured(&mut world, &SERVE_PLAIN, 1)?;
    assert_eq!(narrowed, plain, "the window allocates");
    // A row more, out of the measure: the query sums its archetypes again, in its room.
    world.create_now(&mut ReflectedValues(&[
        (Seed::DECL, &Seed(u32::MAX)),
        (Served::DECL, &Served(0)),
    ]))?;
    let narrowed = measured(&mut world, &SERVE_MEASURED, 0)?;
    world.create_now(&mut ReflectedValues(&[
        (Seed::DECL, &Seed(u32::MAX - 1)),
        (Served::DECL, &Served(0)),
    ]))?;
    let plain = measured(&mut world, &SERVE_PLAIN, 1)?;
    assert_eq!(narrowed, plain, "the sums made again allocate");
    Ok(())
}

#[test]
fn a_window_with_nothing_to_narrow_or_an_output_per_block_is_refused_at_the_building() -> Outcome {
    let mut world = TestWorld::new(&[&WINDOW_TYPES], &[], &machine::rules())?;
    for (decl, why) in [
        (&WINDOW_WITHOUT_QUERY, "has no query"),
        (&WINDOW_WITH_OUTPUTS, "output per block"),
    ] {
        let refused = world.run_alone_at(decl, NodeRank(0)).err().ok_or("built")?;
        assert_eq!(refused.code(), t3dd_ecs::codes::DECLARATION_REFUSED);
        assert!(refused.to_string().contains(why), "{refused}");
    }
    Ok(())
}

#[test]
fn laps_are_planned_once_every_parameter_is() -> Outcome {
    let mut world = TestWorld::new(&[&WINDOW_TYPES], &[], &machine::rules())?;
    fill(&mut world)?;
    let rows = 2 * PLAIN_ROWS + 3 * BAND_ROWS;
    let systems = [
        &LAPS_FIRST,
        &LAPS_LAST,
        &LAPS_GROUPED,
        &LAPS_ALONE,
        &LAPS_PREDICTED,
    ];
    for (rank, decl) in (0..).zip(systems) {
        world.run_alone_at(decl, NodeRank(rank))?;
    }
    // Whatever the order of the parameters, and in a grouping; nothing for a system never
    // narrowed.
    let told = core::mem::take(&mut *TOLD.locked());
    let plain = Some((rows, false));
    assert_eq!(told, [plain, Some((rows, true)), plain, None, None]);
    let served: u32 = counts(&mut world)?
        .values()
        .map(|&(served, _)| served)
        .sum();
    // Three rows by each of the two systems that write.
    assert_eq!(served, 6);
    let refused = world
        .run_alone_at(&LAPS_PREDICTED_WRITER, NodeRank(5))
        .err()
        .ok_or("built")?;
    assert_eq!(refused.code(), t3dd_ecs::codes::DECLARATION_REFUSED);
    assert!(
        refused.to_string().contains("first query writes"),
        "{refused}"
    );
    Ok(())
}

#[test]
fn a_window_not_declared_or_asked_twice_is_refused_at_the_plan() -> Outcome {
    let mut world = TestWorld::new(&[&WINDOW_TYPES], &[], &machine::rules())?;
    fill(&mut world)?;
    set_window(5, 0, 10);
    for (decl, rank) in [(&WINDOW_UNDECLARED, 0), (&WINDOW_TWICE, 1)] {
        let refused = world
            .run_alone_at(decl, NodeRank(rank))
            .err()
            .ok_or("run")?;
        assert_eq!(
            refused.code(),
            t3dd_ecs::codes::DECLARATION_REFUSED,
            "{}",
            decl.name
        );
    }
    // Nothing served.
    assert!(counts(&mut world)?.values().all(|&(served, _)| served == 0));
    Ok(())
}
