//! The first read of a query (docs/design/ecs.md §3.6, §3.7): a run whose `since` is 0, a
//! reader that never read, keeps every row through its filters of changes, the rows born at
//! version 0 too, and still tests its switches; the switch accesses keep their own marks. An
//! ordinary run, `since` past 0, keeps only the rows changed after it, and neither allocates.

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

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::{AnyRowsChanged, Enabled, QueryState, RowsChanged, Switch};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, ReflectedValues, World, component_set,
};
use t3dd_reflect::Reflect;

/// The result of a test that may fail on an error of the world.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A seed: a value every entity of the trial holds, marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first_read.seed")]
#[component(tracking = "rows")]
struct Seed(u32);

/// A lamp: a switch on at the birth of a row, marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first_read.lamp")]
#[component(toggle, tracking = "rows")]
struct Lamp(u32);

/// A flag: a marker with a switch off at the birth of a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first_read.flag")]
#[component(toggle, switched_off_at_birth, tracking = "rows")]
struct Flag;

static FIRST_READ: ComponentSet = component_set!(first_read: Seed, Lamp, Flag);

/// The version of a reader that never read.
const NEVER_READ: WorldVersion = WorldVersion(0);

/// The nodes of the steps of these tests.
const NODES: u32 = 4;

/// The entities made before the first step, at version 0.
const ENTITIES: u32 = 600;

/// One rank in this many holds no lamp.
const WITHOUT_LAMP: u32 = 5;

/// One rank in this many holds a flag, switched off.
const WITH_FLAG: u32 = 3;

/// In a step, a walk that writes changes the seed of one rank in this many.
const WRITTEN_EVERY: u32 = 7;

/// The base of the first step.
const FIRST_STEP: u64 = 10;

/// The steps run before the one measured, so that every buffer has its room.
const WARM_STEPS: usize = 40;

/// A world of the types of the trial, of chunks of a page of the machine, from one row, so that
/// the entities fill several chunks.
fn world() -> Result<World, EcsError> {
    World::new(
        &t3dd_ecs::test_support::types_of(&[&FIRST_READ])?,
        &page_rules::page_rules(),
    )
}

/// The versions of the step of base `base`.
fn steps(base: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(base),
        end: WorldVersion(base + u64::from(NODES)),
    }
}

/// Opens the step of base `base`, then enters its first node.
fn open(world: &mut World, base: u64) -> Result<(), EcsError> {
    world.open_step(steps(base), crate::track::next(world))?;
    world.enter_node(WorldVersion(base + 1))
}

/// Whether the rank `rank` holds a lamp.
fn has_lamp(rank: u32) -> bool {
    !rank.is_multiple_of(WITHOUT_LAMP)
}

/// Creates `ENTITIES` entities: a seed of its rank each, a lamp but every `WITHOUT_LAMP`-th,
/// a flag every `WITH_FLAG`-th; four archetypes, all born at the version of the world.
fn populate(world: &mut World) -> Result<(), EcsError> {
    for rank in 0..ENTITIES {
        let (seed, lamp) = (Seed(rank), Lamp(rank));
        let mut values: Vec<(&ComponentDecl, &dyn Reflect)> = vec![(Seed::DECL, &seed)];
        if has_lamp(rank) {
            values.push((Lamp::DECL, &lamp));
        }
        if rank.is_multiple_of(WITH_FLAG) {
            values.push((Flag::DECL, &Flag));
        }
        world.create_now(&mut ReflectedValues(&values))?;
    }
    Ok(())
}

/// The entities that hold a lamp.
fn lamps() -> usize {
    (0..ENTITIES).filter(|&rank| has_lamp(rank)).count()
}

/// The rows `RowsChanged<Seed>` keeps at `since`, row by row and by runs, which agree.
fn changed_seeds(world: &mut World, since: WorldVersion) -> Result<usize, EcsError> {
    let mut state = QueryState::<&Seed, RowsChanged<Seed>>::new(world.types())?;
    let mut rows = 0_usize;
    world.query(&mut state, since)?.for_each(|_| rows += 1)?;
    let mut by_runs = 0_usize;
    world
        .query(&mut state, since)?
        .for_each_chunk(|view| by_runs += view.len())?;
    assert_eq!(rows, by_runs);
    Ok(rows)
}

#[test]
fn a_first_pass_sees_rows_born_at_version_zero() -> Outcome {
    let mut world = world()?;
    populate(&mut world)?;
    // A world that never stepped: every row is marked at 0.
    assert_eq!(world.version(), NEVER_READ);
    let all = usize::try_from(ENTITIES)?;

    // A filter of changes keeps every row of a first pass.
    assert_eq!(changed_seeds(&mut world, NEVER_READ)?, all);
    // One mark of several, as well: every archetype has the seed.
    let mut any = QueryState::<&Seed, AnyRowsChanged<(Seed, Lamp)>>::new(world.types())?;
    let mut rows = 0_usize;
    world.query(&mut any, NEVER_READ)?.for_each(|_| rows += 1)?;
    assert_eq!(rows, all);
    // An archetype without any of the types of one mark of several keeps no row, at a first
    // pass too: the entities without a lamp nor a flag are not seen.
    let mut either = QueryState::<&Seed, AnyRowsChanged<(Lamp, Flag)>>::new(world.types())?;
    let mut rows = 0_usize;
    world
        .query(&mut either, NEVER_READ)?
        .for_each(|_| rows += 1)?;
    let lit_or_flagged = (0..ENTITIES)
        .filter(|&rank| has_lamp(rank) || rank.is_multiple_of(WITH_FLAG))
        .count();
    assert_eq!(rows, lit_or_flagged);
    // A type tested and not read, whose store the filter borrows for itself: every row that
    // holds it.
    let mut lamped = QueryState::<&Seed, RowsChanged<Lamp>>::new(world.types())?;
    let mut rows = 0_usize;
    world
        .query(&mut lamped, NEVER_READ)?
        .for_each(|_| rows += 1)?;
    assert_eq!(rows, lamps());
    // A walk of changes from 0 too.
    let mut read = QueryState::<&Seed>::new(world.types())?;
    let mut rows = 0_usize;
    world
        .query(&mut read, NEVER_READ)?
        .for_each_changed(NEVER_READ, |_| rows += 1)?;
    assert_eq!(rows, all);

    // The switches are still tested: the lamps alone, all on at birth; no flag, all off.
    let mut lit = QueryState::<&Seed, (RowsChanged<Seed>, Enabled<Lamp>)>::new(world.types())?;
    let mut rows = 0_usize;
    world.query(&mut lit, NEVER_READ)?.for_each(|_| rows += 1)?;
    assert_eq!(rows, lamps());
    let mut flagged = QueryState::<&Seed, (RowsChanged<Seed>, Enabled<Flag>)>::new(world.types())?;
    let mut rows = 0_usize;
    world
        .query(&mut flagged, NEVER_READ)?
        .for_each(|_| rows += 1)?;
    assert_eq!(rows, 0);

    // A switch access keeps its own marks: no row is marked after 0.
    let mut switches = QueryState::<(&Seed, Switch<Lamp>), RowsChanged<Seed>>::new(world.types())?;
    let (mut rows, mut marked) = (0_usize, 0_usize);
    world
        .query(&mut switches, NEVER_READ)?
        .for_each(|(_, lamp)| {
            rows += 1;
            marked += usize::from(lamp.marked_since(NEVER_READ));
        })?;
    assert_eq!((rows, marked), (all, 0));

    // In a step: a first pass still sees every row; an ordinary pass, none before a write,
    // then the rows written only.
    open(&mut world, FIRST_STEP)?;
    let since = WorldVersion(FIRST_STEP);
    assert_eq!(changed_seeds(&mut world, NEVER_READ)?, all);
    assert_eq!(changed_seeds(&mut world, since)?, 0);
    let mut writer = QueryState::<&mut Seed>::new(world.types())?;
    world.query(&mut writer, NEVER_READ)?.for_each(|mut seed| {
        if seed.0.is_multiple_of(WRITTEN_EVERY) {
            seed.0 += ENTITIES;
        }
    })?;
    let written = (0..ENTITIES)
        .filter(|rank| rank.is_multiple_of(WRITTEN_EVERY))
        .count();
    assert_eq!(changed_seeds(&mut world, since)?, written);
    assert_eq!(changed_seeds(&mut world, NEVER_READ)?, all);
    world.written_in(steps(FIRST_STEP), &NodeSet::with_capacity(NODES));
    Ok(())
}

/// What the passes of a step of the walk that allocates nothing kept.
#[derive(Default, Debug)]
struct Seen {
    /// The rows of the first pass.
    first: usize,
    /// The rows of the ordinary pass.
    ordinary: usize,
}

#[test]
fn a_first_pass_and_an_ordinary_pass_allocate_nothing() -> Outcome {
    let mut world = world()?;
    populate(&mut world)?;
    let mut first = QueryState::<&Seed, RowsChanged<Seed>>::new(world.types())?;
    let mut ordinary = QueryState::<&Seed, RowsChanged<Seed>>::new(world.types())?;
    let mut writer = QueryState::<&mut Seed>::new(world.types())?;
    let ran = NodeSet::with_capacity(NODES);
    // From the base of a step to the next: its nodes, then the version of the boundary.
    let stride = u64::from(NODES) + 1;
    let mut frame = |world: &mut World, base: u64| -> Result<Seen, EcsError> {
        open(world, base)?;
        let mut seen = Seen::default();
        // Some seeds written, then a first pass and an ordinary pass from the base of the step.
        world.query(&mut writer, NEVER_READ)?.for_each(|mut seed| {
            if seed.0.is_multiple_of(WRITTEN_EVERY) {
                seed.0 = seed.0.wrapping_add(WRITTEN_EVERY);
            }
        })?;
        world
            .query(&mut first, NEVER_READ)?
            .for_each(|_| seen.first += 1)?;
        world
            .query(&mut ordinary, WorldVersion(base))?
            .for_each(|_| seen.ordinary += 1)?;
        world.written_in(steps(base), &ran);
        Ok(seen)
    };
    let mut base = FIRST_STEP;
    for _ in 0..WARM_STEPS {
        frame(&mut world, base)?;
        base += stride;
    }
    let mut outcome = Ok(Seen::default());
    let allocations = allocation_counter::measure(|| outcome = frame(&mut world, base)).count_total;
    let seen = outcome?;
    // The first pass kept every row; the ordinary pass, the rows written alone.
    assert_eq!(seen.first, usize::try_from(ENTITIES)?);
    assert!(seen.ordinary > 0 && seen.ordinary < seen.first, "{seen:?}");
    assert_eq!(allocations, 0);
    Ok(())
}
