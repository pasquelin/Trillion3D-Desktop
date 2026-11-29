//! The switch of a type read with the row, during a walk (docs/design/ecs.md §3.7, §3.12):
//! `Switch<T>` and `SwitchMut<T>` give, by runs, row by row and by handle, the state and the
//! marks the world holds; an archetype without the type matches, its rows off and never
//! marked; a filter on the same type reads the chunk the access borrowed; a set marks a row
//! once, only when its bit changes; the accesses are a read and a write; a walk allocates
//! nothing.

#[path = "common/machine.rs"]
mod machine;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

use std::collections::{HashMap, HashSet};

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::{
    AccessMode, AnyRowsChanged, Enabled, QueryState, RowFilter, Switch, SwitchMut,
};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentKey, ComponentSet, EcsError, EcsRules, EntityHandle,
    ReflectedValues, TypeRegistry, World, component_set,
};
use t3dd_reflect::Reflect;

/// The result of a test that may fail on an error of the world.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A lamp: a switch on at the birth of a row, marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "switch.lamp")]
#[component(toggle, tracking = "rows")]
struct Lamp(u32);

/// A flag: a marker with a switch off at the birth of a row, marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "switch.flag")]
#[component(toggle, switched_off_at_birth, tracking = "rows")]
struct Flag;

/// A spot: a value without a switch, that every entity of the trial holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "switch.spot")]
#[component(tracking = "rows")]
struct Spot(u32);

static SWITCHES: ComponentSet = component_set!(switch: Lamp, Flag, Spot);

/// The nodes of the steps of these tests.
const NODES: u32 = 4;

/// One rank in this many holds a spot alone, without a lamp.
const WITHOUT_LAMP: u32 = 5;

/// One rank in this many holds a flag too.
const WITH_FLAG: u32 = 3;

/// One row in this many has its lamp flipped at each step of the walk that allocates nothing.
const FLIP_EVERY: usize = 4;

/// The base of the first step of the trial.
const FIRST_STEP: u64 = 10;

/// The base of the step after it.
const NEXT_STEP: u64 = 20;

/// The version a query without a filter of changes is given: the start of the world.
const FROM_START: WorldVersion = WorldVersion(0);

/// The entities made before the first step.
const ENTITIES: u32 = 600;

/// The entities born in the first step.
const ARRIVALS: u32 = 100;

/// In the first step, a walk that writes switches off one lamp of a value in this many.
const SWITCHED_OFF_EVERY: u32 = 3;

/// In the first step, the same walk writes the value of one lamp in this many.
const WRITTEN_EVERY: u32 = 7;

/// In the first step, the world flips one lamp in this many.
const FLIPPED_BY_WORLD_EVERY: u32 = 11;

/// In the first step, the world switches on the flag of one rank in this many.
const FLAG_ON_EVERY: u32 = 4;

/// The rows a walk sets: one in this many, every other row.
const EVERY_OTHER: usize = 2;

/// The entities of the walk that allocates nothing.
const MANY_ENTITIES: u32 = 2000;

/// The entities that walk reads by handle at each step.
const BODIES: usize = 100;

/// The steps run before the one measured, so that every buffer has its room.
const WARM_STEPS: usize = 40;

/// The rows of a word of switches.
const WORD_ROWS: u32 = u64::BITS;

/// The words of switches of a full chunk of the trial.
const CHUNK_WORDS: u32 = 2;

/// The most rows of a chunk of the trial: two words, so that a run of a whole chunk crosses a
/// word, and a few hundred entities of one archetype fill several chunks.
const CHUNK_ROWS: u32 = CHUNK_WORDS * WORD_ROWS;

/// The rules of the worlds of the trial: chunks of a page of the machine, from one row, and of
/// `CHUNK_ROWS` rows at most.
fn page_rules() -> EcsRules {
    let mut rules = machine::rules_with_chunk(machine::rules().facts.page_bytes, 1);
    rules.chunk_max_rows = CHUNK_ROWS;
    rules
}

/// What the rows of `entities` cross: whether one archetype holds them in several chunks (a
/// row whose rank in its archetype is not its row in its chunk: a chunk past the first), and
/// whether a chunk holds them in several words (a row in it past the first word).
fn crossed(
    world: &World,
    entities: impl IntoIterator<Item = EntityHandle>,
) -> Result<(bool, bool), EcsError> {
    let (mut chunks, mut words) = (false, false);
    for entity in entities {
        let place = world.place(entity)?;
        chunks |= place.rank != place.row_in_block;
        words |= place.row_in_block >= WORD_ROWS;
    }
    Ok((chunks, words))
}

/// A world of the types of the trial.
fn world() -> Result<World, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&SWITCHES);
    World::new(&registry.freeze()?, &page_rules())
}

/// The key of the type `T` in `world`.
fn key<T: Component>(world: &World) -> Result<ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
}

/// The versions of the step of base `base`.
fn steps(base: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(base),
        end: WorldVersion(base + u64::from(NODES)),
    }
}

/// The version of the node of rank `rank` of the step of base `base`.
fn node(base: u64, rank: u64) -> WorldVersion {
    WorldVersion(base + rank)
}

/// Opens the step of base `base`, then enters its first node.
fn open(world: &mut World, base: u64) -> Result<(), EcsError> {
    world.open_step(steps(base), crate::track::next(world))?;
    world.enter_node(node(base, 1))
}

/// Whether the rank `rank` holds a lamp.
fn has_lamp(rank: u32) -> bool {
    !rank.is_multiple_of(WITHOUT_LAMP)
}

/// The entities of `entities`, made by `populate` from rank 0, that hold a lamp.
fn with_lamps(entities: &[EntityHandle]) -> impl Iterator<Item = EntityHandle> + '_ {
    (0_u32..)
        .zip(entities)
        .filter(|&(rank, _)| has_lamp(rank))
        .map(|(_, &entity)| entity)
}

/// Creates an entity of each rank of `ranks`: a spot, a lamp of its rank but every
/// `WITHOUT_LAMP`-th, a flag every `WITH_FLAG`-th; four archetypes, the lamps among them.
fn populate(
    world: &mut World,
    ranks: core::ops::Range<u32>,
) -> Result<Vec<EntityHandle>, EcsError> {
    let mut made = Vec::new();
    for rank in ranks {
        let (spot, lamp) = (Spot(rank), Lamp(rank));
        let mut values: Vec<(&ComponentDecl, &dyn Reflect)> = vec![(Spot::DECL, &spot)];
        if has_lamp(rank) {
            values.push((Lamp::DECL, &lamp));
        }
        if rank.is_multiple_of(WITH_FLAG) {
            values.push((Flag::DECL, &Flag));
        }
        made.push(world.create_now(&mut ReflectedValues(&values))?);
    }
    Ok(made)
}

/// What the world holds of the switch `T` of each entity: whether it is on, and whether its
/// row of `T` is marked after `since` (`changed_rows`). An entity without `T`: off, unmarked.
fn world_view<T: Component>(
    world: &World,
    entities: &[EntityHandle],
    since: WorldVersion,
) -> Result<HashMap<EntityHandle, (bool, bool)>, EcsError> {
    let key = key::<T>(world)?;
    let mut marked = HashSet::new();
    world.changed_rows(key, since).for_each(&mut |entity, _| {
        marked.insert(entity);
    })?;
    let mut view = HashMap::new();
    for &entity in entities {
        let on = match world.is_enabled(entity, key) {
            Ok(on) => on,
            Err(EcsError::NoComponent) => false,
            Err(error) => return Err(error),
        };
        view.insert(entity, (on, marked.contains(&entity)));
    }
    Ok(view)
}

/// What a walk by runs of `state` reads of the switch `T` of each row, with its entity, in the
/// order of the walk; and, for each run, what is past it (off, unmarked) and what its chunk
/// says (no row on when `any_on` is false, none marked when `any_marked_since` is).
fn by_runs<T: Component, F: RowFilter>(
    world: &mut World,
    state: &mut QueryState<Switch<T>, F>,
    since: WorldVersion,
) -> Result<Vec<(EntityHandle, bool, bool)>, EcsError> {
    let mut seen = Vec::new();
    world.query(state, FROM_START)?.for_each_run(|view| {
        let entities = view.entities();
        let run = view.split();
        let rows = entities.len();
        let on = (0..rows).filter(|&at| run.is_on(at)).count();
        let marked = (0..rows).filter(|&at| run.marked_since(at, since)).count();
        assert!(
            run.any_on() || on == 0,
            "a chunk counted off holds no row on"
        );
        assert!(
            run.any_marked_since(since) || marked == 0,
            "a chunk unmarked holds no row marked"
        );
        assert!(!run.is_on(rows) && !run.marked_since(rows, since));
        for (at, &entity) in entities.iter().enumerate() {
            seen.push((entity, run.is_on(at), run.marked_since(at, since)));
        }
    })?;
    Ok(seen)
}

/// The accesses `state` declares, in order.
fn accesses_of<D: t3dd_ecs::query::RowAccess, F: RowFilter>(
    state: &QueryState<D, F>,
) -> Vec<(ComponentKey, AccessMode)> {
    let mut seen = Vec::new();
    state.accesses(&mut |key, mode| seen.push((key, mode)));
    seen
}

/// The rows of the type of `key` changed after `since`, as `changed_rows` reads them.
fn changed(world: &World, key: ComponentKey, since: WorldVersion) -> Result<u64, EcsError> {
    Ok(world
        .changed_rows(key, since)
        .for_each(&mut |_, _| {})?
        .rows_read)
}

/// A world, and its entities, whose lamps were flipped by a walk that writes them, as a system
/// does (`set_toggle`), and by the world (`set_enabled_now`), written, and born, in the first
/// step (`FIRST_STEP`); whose flags were switched on before it and in it, and born in it.
fn stepped_world() -> Result<(World, Vec<EntityHandle>), Box<dyn std::error::Error>> {
    let mut world = world()?;
    let (lamp, flag) = (key::<Lamp>(&world)?, key::<Flag>(&world)?);
    let mut entities = populate(&mut world, 0..ENTITIES)?;
    // Flags switched on before the step: on, and unmarked after it opens.
    for (rank, &entity) in (0_u32..).zip(&entities) {
        if rank.is_multiple_of(WITH_FLAG) && rank.is_multiple_of(WITHOUT_LAMP) {
            world.set_enabled_now(entity, flag, true)?;
        }
    }
    open(&mut world, FIRST_STEP)?;
    // A walk that writes the lamps, as a system: some switched off, some written, one mark
    // each.
    let mut writer = QueryState::<&mut Lamp>::new(world.types())?;
    world.query(&mut writer, FROM_START)?.for_each(|mut row| {
        let rank = row.0;
        if rank.is_multiple_of(SWITCHED_OFF_EVERY) {
            row.set_toggle(false);
        }
        if rank.is_multiple_of(WRITTEN_EVERY) {
            row.0 = rank + 1;
        }
    })?;
    // The world flips some lamps, and switches some flags on.
    for (rank, &entity) in (0_u32..).zip(&entities) {
        if has_lamp(rank) && rank.is_multiple_of(FLIPPED_BY_WORLD_EVERY) {
            let on = world.is_enabled(entity, lamp)?;
            world.set_enabled_now(entity, lamp, !on)?;
        }
        if rank.is_multiple_of(WITH_FLAG) && rank.is_multiple_of(FLAG_ON_EVERY) {
            world.set_enabled_now(entity, flag, true)?;
        }
    }
    // Rows that arrive in the step: marked at their birth.
    entities.extend(populate(&mut world, ENTITIES..ENTITIES + ARRIVALS)?);
    world.written_in(steps(FIRST_STEP), &NodeSet::with_capacity(NODES));
    Ok((world, entities))
}

#[test]
fn switch_reads_with_the_row() -> Outcome {
    let (mut world, entities) = stepped_world()?;
    let since = WorldVersion(FIRST_STEP);
    let lamps = world_view::<Lamp>(&world, &entities, since)?;
    let flags = world_view::<Flag>(&world, &entities, since)?;
    // The trial holds every case: lamps on and off, marked and not, and so do the flags.
    for view in [&lamps, &flags] {
        for wanted in [(true, true), (true, false), (false, true), (false, false)] {
            assert!(view.values().any(|&seen| seen == wanted), "{wanted:?}");
        }
    }

    // By runs, every chunk whole: each entity once, as the world holds it.
    let mut lamp_runs = QueryState::<Switch<Lamp>>::new(world.types())?;
    let runs = by_runs(&mut world, &mut lamp_runs, since)?;
    assert_eq!(runs.len(), entities.len());
    // An archetype of lamps fills several chunks, and a run of a whole chunk crosses a word.
    assert_eq!(crossed(&world, with_lamps(&entities))?, (true, true));
    for &(entity, on, marked) in &runs {
        assert_eq!(lamps.get(&entity), Some(&(on, marked)), "{entity:?}");
    }
    // By runs that start inside their chunk: the stretches of flags on.
    let mut cut = QueryState::<Switch<Lamp>, Enabled<Flag>>::new(world.types())?;
    let cut_runs = by_runs(&mut world, &mut cut, since)?;
    let flags_on = flags.values().filter(|&&(on, _)| on).count();
    assert!(flags_on > 0);
    assert_eq!(cut_runs.len(), flags_on);
    // Runs cut inside their chunk, past its first word too.
    assert!(crossed(&world, cut_runs.iter().map(|&(entity, _, _)| entity))?.1);
    for &(entity, on, marked) in &cut_runs {
        assert_eq!(lamps.get(&entity), Some(&(on, marked)), "{entity:?}");
    }
    // A marker: a flip or an arrival only.
    let mut flag_runs = QueryState::<Switch<Flag>>::new(world.types())?;
    for (entity, on, marked) in by_runs(&mut world, &mut flag_runs, since)? {
        assert_eq!(flags.get(&entity), Some(&(on, marked)), "{entity:?}");
    }

    // Row by row, in the order of the walk, through both accesses.
    let mut rows = Vec::new();
    world
        .query(&mut lamp_runs, FROM_START)?
        .for_each(|row| rows.push((row.is_on(), row.marked_since(since))))?;
    let mut written = QueryState::<SwitchMut<Lamp>>::new(world.types())?;
    let mut rows_mut = Vec::new();
    world
        .query(&mut written, FROM_START)?
        .for_each(|row| rows_mut.push((row.is_on(), row.marked_since(since))))?;
    let expected: Vec<(bool, bool)> = runs.iter().map(|&(_, on, marked)| (on, marked)).collect();
    assert_eq!(rows, expected);
    assert_eq!(rows_mut, expected);
    // By runs through the access that sets.
    let mut runs_mut = Vec::new();
    world
        .query(&mut written, FROM_START)?
        .for_each_run(|view| {
            let rows = view.len();
            let run = view.split();
            runs_mut.extend((0..rows).map(|at| (run.is_on(at), run.marked_since(at, since))));
        })?;
    assert_eq!(runs_mut, expected);

    // By handle, through both accesses.
    let read = world.query(&mut lamp_runs, FROM_START)?;
    for &entity in &entities {
        let row = read.get(entity)?;
        assert_eq!(
            lamps.get(&entity),
            Some(&(row.is_on(), row.marked_since(since)))
        );
    }
    drop(read);
    let mut write = world.query(&mut written, FROM_START)?;
    for &entity in &entities {
        let row = write.get(entity)?;
        let by_get = (row.is_on(), row.marked_since(since));
        drop(row);
        let by_get_mut = write.get_mut(entity, |row| (row.is_on(), row.marked_since(since)))?;
        assert_eq!(lamps.get(&entity), Some(&by_get));
        assert_eq!(by_get_mut, by_get);
    }
    Ok(())
}

#[test]
fn switch_of_an_absent_type_is_off() -> Outcome {
    let (mut world, entities) = stepped_world()?;
    let lamp = key::<Lamp>(&world)?;
    let spot = key::<Spot>(&world)?;
    // The spots alone arrived in the step too: their rows are marked, their lamp is not.
    let since = WorldVersion(FIRST_STEP);
    let without: Vec<EntityHandle> = (0_u32..)
        .zip(&entities)
        .filter(|&(rank, _)| !has_lamp(rank))
        .map(|(_, &entity)| entity)
        .collect();
    assert!(changed(&world, spot, since)? > 0);
    // The archetypes without a lamp match all the same: every spot is walked.
    let mut read = QueryState::<(Switch<Lamp>, &Spot)>::new(world.types())?;
    let (mut walked, mut absent) = (0, 0);
    world.query(&mut read, FROM_START)?.for_each_run(|view| {
        let rows = view.len();
        walked += rows;
        let (lamps, _) = view.split();
        if !lamps.present() {
            absent += rows;
            assert!(!lamps.any_on() && !lamps.any_marked_since(FROM_START));
            assert!((0..rows).all(|at| !lamps.is_on(at) && !lamps.marked_since(at, since)));
        }
    })?;
    assert_eq!(walked, entities.len());
    assert_eq!(absent, without.len());
    let query = world.query(&mut read, FROM_START)?;
    for &entity in &without {
        let (row, _) = query.get(entity)?;
        assert!(!row.present() && !row.is_on() && !row.marked_since(FROM_START));
    }
    drop(query);
    // A set there writes nothing, marks nothing, raises no version.
    open(&mut world, NEXT_STEP)?;
    let before = world.type_version(lamp)?;
    let mut write = QueryState::<(SwitchMut<Lamp>, &Spot)>::new(world.types())?;
    let mut set = 0;
    world.query(&mut write, FROM_START)?.for_each_run(|view| {
        let rows = view.len();
        let (mut lamps, _) = view.split();
        if !lamps.present() {
            set += (0..rows).filter(|&at| lamps.set(at, true)).count();
            assert!(!lamps.any_on() && (0..rows).all(|at| !lamps.is_on(at)));
        }
    })?;
    world
        .query(&mut write, FROM_START)?
        .for_each(|(mut row, _)| {
            if !row.present() {
                set += usize::from(row.set(true));
                assert!(!row.is_on() && !row.marked_since(FROM_START));
            }
        })?;
    let mut query = world.query(&mut write, FROM_START)?;
    for &entity in &without {
        set += usize::from(query.get_mut(entity, |(mut row, _)| row.set(true))?);
    }
    drop(query);
    assert_eq!(set, 0);
    assert_eq!(world.type_version(lamp)?, before);
    assert_eq!(changed(&world, lamp, WorldVersion(NEXT_STEP))?, 0);
    Ok(())
}

#[test]
fn switch_shares_the_block_of_its_filter() -> Outcome {
    let (mut world, entities) = stepped_world()?;
    let (lamp, spot) = (key::<Lamp>(&world)?, key::<Spot>(&world)?);
    let since = WorldVersion(FIRST_STEP);
    let lamps = world_view::<Lamp>(&world, &entities, since)?;
    // A filter on the type the access sets: no store of its own, one access of the type.
    let mut lit = QueryState::<SwitchMut<Lamp>, Enabled<Lamp>>::new(world.types())?;
    assert_eq!(accesses_of(&lit), [(lamp, AccessMode::Write)]);
    // Its walk reads the chunk the access holds to write: a second borrow would be refused.
    open(&mut world, NEXT_STEP)?;
    let mut switched_off = 0;
    world.query(&mut lit, FROM_START)?.for_each_run(|view| {
        let rows = view.len();
        let mut run = view.split();
        assert!(run.present() && run.any_on());
        for at in 0..rows {
            assert!(run.is_on(at), "the filter keeps the rows on");
            switched_off += usize::from(run.set(at, false));
        }
    })?;
    let on = lamps.values().filter(|&&(on, _)| on).count();
    assert!(on > 0);
    assert_eq!(switched_off, on);
    assert_eq!(
        changed(&world, lamp, WorldVersion(NEXT_STEP))?,
        u64::try_from(on)?
    );
    let mut left = 0;
    world.query(&mut lit, FROM_START)?.for_each(|_| left += 1)?;
    assert_eq!(left, 0);
    world.written_in(steps(NEXT_STEP), &NodeSet::with_capacity(NODES));
    // A filter of changes on the types the query reads: their chunks, no store more.
    let mut moved =
        QueryState::<(Switch<Lamp>, &Spot), AnyRowsChanged<(Spot, Lamp)>>::new(world.types())?;
    assert_eq!(
        accesses_of(&moved),
        [(lamp, AccessMode::Read), (spot, AccessMode::Read)]
    );
    let mut kept = 0;
    world
        .query(&mut moved, WorldVersion(NEXT_STEP))?
        .for_each(|(row, _)| {
            assert!(row.marked_since(WorldVersion(NEXT_STEP)));
            kept += 1;
        })?;
    assert_eq!(kept, on);
    Ok(())
}

#[test]
fn switch_mut_marks_once() -> Outcome {
    let mut world = world()?;
    let lamp = key::<Lamp>(&world)?;
    let entities = populate(&mut world, 0..ENTITIES)?;
    let mut flip = QueryState::<SwitchMut<Lamp>>::new(world.types())?;
    open(&mut world, FIRST_STEP)?;
    // By runs: every other row of a run switched off, then set off again.
    let (mut flipped, mut again, mut past) = (0_u64, 0, 0);
    let mut chunks = 0;
    world.query(&mut flip, FROM_START)?.for_each_run(|view| {
        let rows = view.len();
        let mut run = view.split();
        if run.present() {
            chunks += 1;
            for at in (0..rows).step_by(EVERY_OTHER) {
                flipped += u64::from(run.set(at, false));
                again += usize::from(run.set(at, false));
                assert!(!run.is_on(at) && run.marked_since(at, WorldVersion(FIRST_STEP)));
            }
        }
        past += usize::from(run.set(rows, false));
    })?;
    assert!(chunks > 1, "the runs of lamps: {chunks}");
    // One archetype of lamps fills several chunks, its full ones of two words.
    assert_eq!(crossed(&world, with_lamps(&entities))?, (true, true));
    assert!(flipped > 0);
    assert_eq!((again, past), (0, 0));
    // One mark per row flipped, and the version of the type raised to the node's.
    assert_eq!(changed(&world, lamp, WorldVersion(FIRST_STEP))?, flipped);
    assert_eq!(world.type_version(lamp)?, node(FIRST_STEP, 1));
    // In the next node, a set to the state each row has: nothing marked, no version raised.
    world.enter_node(node(FIRST_STEP, 2))?;
    let mut same = 0;
    world.query(&mut flip, FROM_START)?.for_each(|mut row| {
        let on = row.is_on();
        same += usize::from(row.set(on));
    })?;
    assert_eq!(same, 0);
    assert_eq!(world.type_version(lamp)?, node(FIRST_STEP, 1));
    assert_eq!(changed(&world, lamp, node(FIRST_STEP, 1))?, 0);
    // Row by row: the lamps off switched on again, each marked once.
    world.enter_node(node(FIRST_STEP, 3))?;
    let mut on_again = 0_u64;
    world.query(&mut flip, FROM_START)?.for_each(|mut row| {
        if row.present() && !row.is_on() {
            on_again += u64::from(row.set(true));
            assert!(!row.set(true));
        }
    })?;
    assert_eq!(on_again, flipped);
    assert_eq!(changed(&world, lamp, node(FIRST_STEP, 2))?, flipped);
    assert_eq!(world.type_version(lamp)?, node(FIRST_STEP, 3));
    world.written_in(steps(FIRST_STEP), &NodeSet::with_capacity(NODES));
    // By handle: one row, marked once, the version raised at the end of the call.
    open(&mut world, NEXT_STEP)?;
    let first = with_lamps(&entities).next().ok_or("a lamp")?;
    let mut query = world.query(&mut flip, FROM_START)?;
    assert!(query.get_mut(first, |mut row| row.set(false))?);
    assert!(!query.get_mut(first, |mut row| row.set(false))?);
    drop(query);
    assert_eq!(changed(&world, lamp, WorldVersion(NEXT_STEP))?, 1);
    assert_eq!(world.type_version(lamp)?, node(NEXT_STEP, 1));
    assert!(!world.is_enabled(first, lamp)?);
    Ok(())
}

#[test]
fn switch_accesses_are_read_and_write() -> Outcome {
    let world = world()?;
    let (lamp, spot) = (key::<Lamp>(&world)?, key::<Spot>(&world)?);
    let read = QueryState::<Switch<Lamp>>::new(world.types())?;
    assert_eq!(accesses_of(&read), [(lamp, AccessMode::Read)]);
    let write = QueryState::<(SwitchMut<Lamp>, &Spot)>::new(world.types())?;
    assert_eq!(
        accesses_of(&write),
        [(lamp, AccessMode::Write), (spot, AccessMode::Read)]
    );
    // A switch read beside its type read: one read. Set beside it: refused, a type written is
    // touched once.
    let both = QueryState::<(Switch<Lamp>, &Lamp)>::new(world.types())?;
    assert_eq!(accesses_of(&both), [(lamp, AccessMode::Read)]);
    for refused in [
        QueryState::<(SwitchMut<Lamp>, &Lamp)>::new(world.types()).err(),
        QueryState::<(&mut Lamp, Switch<Lamp>)>::new(world.types()).err(),
        QueryState::<(SwitchMut<Lamp>, SwitchMut<Lamp>)>::new(world.types()).err(),
    ] {
        assert!(
            matches!(refused, Some(EcsError::QueryRefused { .. })),
            "{refused:?}"
        );
    }
    Ok(())
}

/// What each access of a step of the walk that allocates nothing gave, counted apart.
#[derive(Default, Debug)]
struct Seen {
    /// The lamps on or marked, read by runs.
    lamps: usize,
    /// The flags flipped by runs.
    flags: usize,
    /// The lamps flipped or marked, row by row.
    rows: usize,
    /// The lamps on, read by handle.
    handles: usize,
}

#[test]
fn switch_walk_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let entities = populate(&mut world, 0..MANY_ENTITIES)?;
    let bodies: Vec<EntityHandle> = entities.iter().copied().take(BODIES).collect();
    let mut runs =
        QueryState::<(Switch<Lamp>, SwitchMut<Flag>), AnyRowsChanged<(Lamp, Flag)>>::new(
            world.types(),
        )?;
    let mut rows = QueryState::<SwitchMut<Lamp>>::new(world.types())?;
    let mut handles = QueryState::<Switch<Lamp>>::new(world.types())?;
    let ran = NodeSet::with_capacity(NODES);
    // From the base of a step to the next: its nodes, then the version of the boundary.
    let stride = u64::from(NODES) + 1;
    let mut frame = |world: &mut World, base: u64| -> Result<Seen, EcsError> {
        // The base of the last step: what it wrote is after it.
        let since = WorldVersion(base - stride);
        open(world, base)?;
        let mut seen = Seen::default();
        // By runs: the rows the last step flipped, their lamps read, every other flag flipped.
        world.query(&mut runs, since)?.for_each_run(|view| {
            let len = view.len();
            let (lamps, mut flags) = view.split();
            if lamps.any_on() || lamps.any_marked_since(since) {
                seen.lamps += (0..len).filter(|&at| lamps.is_on(at)).count();
                seen.lamps += (0..len).filter(|&at| lamps.marked_since(at, since)).count();
            }
            if flags.present() {
                for at in (0..len).step_by(EVERY_OTHER) {
                    let on = flags.is_on(at);
                    seen.flags += usize::from(flags.set(at, !on));
                }
            }
        })?;
        // Row by row: one lamp in `FLIP_EVERY` flipped, the others set to the state they have.
        let mut rank = 0_usize;
        world.query(&mut rows, since)?.for_each(|mut row| {
            let on = row.is_on();
            let flip = rank.is_multiple_of(FLIP_EVERY);
            seen.rows += usize::from(row.set(on != flip)) + usize::from(row.marked_since(since));
            rank += 1;
        })?;
        {
            let query = world.query(&mut handles, since)?;
            for &body in &bodies {
                seen.handles += usize::from(query.get(body)?.is_on());
            }
        }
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
    // Every access ran on rows in the step measured.
    let seen = outcome?;
    assert!(seen.lamps > 0, "{seen:?}");
    assert!(seen.flags > 0, "{seen:?}");
    assert!(seen.rows > 0, "{seen:?}");
    assert!(seen.handles > 0, "{seen:?}");
    assert_eq!(allocations, 0);
    Ok(())
}
