//! The tests of the lot ecs-lots-de-creation-reutilises of `docs/design/ecs.md` (amendment
//! 56): a creation batch emptied by `CreationBatch::clear` is filled again and applied again
//! without an allocation, once warm, its sections, columns and lists keeping their room, and
//! the rows its groups cover checked in a set the world keeps; a batch holding handles reserved
//! for rows not applied is not emptied.

use t3dd_ecs::query::QueryState;
use t3dd_ecs::test_support::{test_rules, type_key, types_of};
use t3dd_ecs::{
    BatchOrigin, Component, CreationBatch, EcsError, EntityHandle, ExtractMode, ExtractSelection,
    ReflectedValues, TypeRegistry, World, component_set,
};
use t3dd_reflect::Reflect;

/// The outcome of a test.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A count: every entity of the tests has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reused.count")]
struct Count(u32);

/// A mark: the companion of a spot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reused.mark")]
struct Mark(u16);

/// A tally.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reused.tally")]
struct Tally(u64);

/// A spot: given with its companion, `Mark`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reused.spot")]
#[component(companion = Mark)]
struct Spot(u32);

/// A note kept by entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reused.note")]
#[component(storage = "keyed")]
struct Note(u8);

/// What an entity follows: a link, one target, removed with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "reused.follows")]
#[component(relation(targets = "one", on_target_destroyed = "remove"))]
struct Follows;

/// The types of the tests.
static REUSED: t3dd_ecs::ComponentSet =
    component_set!(reused: Count, Mark, Tally, Spot, Note, Follows);

/// Fixed (test): the rounds played before a measure, for the lists of the world and of the
/// batch, and the rings of its structure log, to make their room.
const WARM: u32 = 32_768;

/// Fixed (test): the rounds measured.
const MEASURED: u32 = 256;

/// Fixed (test): the rows of each section of the batch of a round: a few shots of a step.
const SHOTS: u32 = 8;

/// A world of the types of the tests, its structure log at the floor of `ecs.log.max_bytes`:
/// its two rings reach their bound within the warm rounds and stop growing (docs/design/ecs.md
/// amendment 47).
fn world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&REUSED);
    let mut rules = test_rules();
    rules.log_max_bytes = *t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_RANGE.start();
    World::new(&types.freeze()?, &rules)
}

/// The keys of the types of the tests in `world`.
struct Keys {
    count: t3dd_ecs::ComponentKey,
    mark: t3dd_ecs::ComponentKey,
    tally: t3dd_ecs::ComponentKey,
    spot: t3dd_ecs::ComponentKey,
    note: t3dd_ecs::ComponentKey,
    follows: t3dd_ecs::ComponentKey,
}

impl Keys {
    /// The keys of `world`.
    fn of(world: &World) -> Result<Self, EcsError> {
        Ok(Self {
            count: type_key::<Count>(world)?,
            mark: type_key::<Mark>(world)?,
            tally: type_key::<Tally>(world)?,
            spot: type_key::<Spot>(world)?,
            note: type_key::<Note>(world)?,
            follows: type_key::<Follows>(world)?,
        })
    }
}

/// Fills `batch`, empty, with the shots of a step: a section of `rows` shots (a tally, a count
/// and a spot, whose companion each receives), a section of `rows` trails (a count and a note
/// kept by entity), each trail following its shot by a link of the batch, a shot and its trail
/// in one group.
fn fill(batch: &mut CreationBatch, keys: &Keys, rows: u32) -> Result<(), EcsError> {
    let shots = batch.section(&[keys.spot, keys.tally, keys.count])?;
    let trails = batch.section(&[keys.note, keys.count])?;
    for row in 0..rows {
        batch
            .column(shots, keys.tally)?
            .push_reflected(&Tally(u64::from(row)))?;
        batch
            .column(shots, keys.count)?
            .push_reflected(&Count(row))?;
        batch.column(shots, keys.spot)?.push_reflected(&Spot(row))?;
        batch
            .column(trails, keys.count)?
            .push_reflected(&Count(row))?;
        batch.column(trails, keys.note)?.push_reflected(&Note(1))?;
        batch.link(keys.follows, (trails, row), (shots, row), &Follows)?;
        batch.group(&[(shots, row, 1), (trails, row, 1)])?;
    }
    Ok(())
}

/// Every entity of `world` that holds a count, in `found`: those of a round.
fn counted_entities(
    world: &mut World,
    state: &mut QueryState<&'static Count>,
    found: &mut Vec<EntityHandle>,
) -> Result<(), EcsError> {
    found.clear();
    let since = world.version();
    world
        .query(state, since)?
        .for_each_chunk(|view| found.extend_from_slice(view.entities()))
}

/// What fills an empty batch for the round of its number: the count of entities it makes.
type Filler<'a> = dyn FnMut(&mut CreationBatch, u32) -> Result<usize, EcsError> + 'a;

/// Plays `rounds` rounds on `world`, one batch reused by each: emptied, filled by `filler` and
/// applied in the measure; every entity of the round destroyed after it. The allocations of the
/// measures.
fn reused_rounds(
    world: &mut World,
    batch: &mut CreationBatch,
    filler: &mut Filler<'_>,
    rounds: u32,
) -> Result<u64, EcsError> {
    let mut state = QueryState::<&Count>::new(world.types())?;
    let mut found = Vec::new();
    let mut allocations = 0;
    for round in 0..rounds {
        let mut outcome: Result<usize, EcsError> = Ok(0);
        allocations += allocation_counter::measure(|| {
            outcome = (|| {
                batch.clear()?;
                let made = filler(batch, round)?;
                let progress = world.apply_creation_batch(batch, BatchOrigin::World)?;
                assert!(progress.done(), "the batch of a round is applied whole");
                assert_eq!(progress.links_refused, 0);
                Ok(made)
            })();
        })
        .count_total;
        let made = outcome?;
        counted_entities(world, &mut state, &mut found)?;
        assert_eq!(found.len(), made, "the round made its entities");
        for &entity in &found {
            world.destroy_now(entity)?;
        }
    }
    Ok(allocations)
}

/// A batch emptied and filled again each step, with the same sections, its rows linked to each
/// other, a companion and a type kept by entity among its types: once warm, neither its filling
/// nor its application allocates.
#[test]
fn a_batch_reused_each_step_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let mut shots = |batch: &mut CreationBatch, _| {
        fill(batch, &keys, SHOTS)?;
        Ok(2 * SHOTS as usize)
    };
    reused_rounds(&mut world, &mut batch, &mut shots, WARM)?;
    assert_eq!(
        reused_rounds(&mut world, &mut batch, &mut shots, MEASURED)?,
        0
    );
    Ok(())
}

/// Fills `batch`, empty, with three sections of `SHOTS` rows each, a group each: counts
/// alone, then counts and a type that changes with `round` (a mark, a note kept by entity, a
/// spot with its companion, by turns), then counts and tallies. The count of entities made.
fn fill_changing_middle(
    batch: &mut CreationBatch,
    keys: &Keys,
    round: u32,
) -> Result<usize, EcsError> {
    // Fixed (test): the kinds of the middle section, taken by turns.
    const KINDS: u32 = 3;
    let middle_key = match round % KINDS {
        0 => keys.mark,
        1 => keys.note,
        _ => keys.spot,
    };
    let first = batch.section(&[keys.count])?;
    let middle = batch.section(&[keys.count, middle_key])?;
    let last = batch.section(&[keys.tally, keys.count])?;
    for row in 0..SHOTS {
        for section in [first, middle, last] {
            batch
                .column(section, keys.count)?
                .push_reflected(&Count(row))?;
        }
        let middle_column = batch.column(middle, middle_key)?;
        match round % KINDS {
            0 => middle_column.push_reflected(&Mark(1))?,
            1 => middle_column.push_reflected(&Note(1))?,
            _ => middle_column.push_reflected(&Spot(row))?,
        };
        batch
            .column(last, keys.tally)?
            .push_reflected(&Tally(u64::from(row)))?;
    }
    for section in [first, middle, last] {
        batch.group(&[(section, 0, SHOTS)])?;
    }
    Ok(3 * SHOTS as usize)
}

/// A batch whose filling keeps its shape from one step to the next, its middle section of other
/// types at each step: each section is taken back at its place, the middle one given its new
/// types with the columns it held for them before; once warm, nothing allocates.
#[test]
fn a_section_whose_types_change_at_its_place_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let mut changing = |batch: &mut CreationBatch, round| fill_changing_middle(batch, &keys, round);
    reused_rounds(&mut world, &mut batch, &mut changing, WARM)?;
    assert_eq!(
        reused_rounds(&mut world, &mut batch, &mut changing, MEASURED)?,
        0
    );
    Ok(())
}

/// A batch emptied is filled again from its first section, with other types and other counts
/// of rows than before: what it holds is the new filling only, its sections numbered from the
/// first, nothing left of the one before.
#[test]
fn a_cleared_batch_holds_its_new_filling_only() -> Outcome {
    let mut world = world()?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    fill(&mut batch, &keys, 3)?;
    assert!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)?
            .done()
    );
    assert_eq!(world.status()?.entities, 6);
    // Filled, never applied, then emptied: none of its rows is created.
    batch.clear()?;
    fill(&mut batch, &keys, 5)?;
    batch.clear()?;
    assert_eq!(batch.section_count(), 0);
    assert_eq!(batch.groups_left(), 0);
    // Another shape: a section of a tally alone, then the shots again, fewer.
    let tallies = batch.section(&[keys.tally])?;
    assert_eq!(batch.section_count(), 1);
    for row in 0..4_u32 {
        batch
            .column(tallies, keys.tally)?
            .push_reflected(&Tally(100 + u64::from(row)))?;
    }
    batch.group(&[(tallies, 0, 4)])?;
    let shots = batch.section(&[keys.count, keys.spot, keys.tally])?;
    batch.column(shots, keys.tally)?.push_reflected(&Tally(7))?;
    batch.column(shots, keys.count)?.push_reflected(&Count(7))?;
    batch.column(shots, keys.spot)?.push_reflected(&Spot(7))?;
    batch.group(&[(shots, 0, 1)])?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert!(progress.done());
    assert_eq!(progress.rows_applied, 5);
    assert_eq!(progress.links_refused, 0);
    assert_eq!(world.status()?.entities, 11);
    // Every tally of the world: those of the first filling, the four and the one of the last.
    let mut state = QueryState::<&Tally>::new(world.types())?;
    let mut tallies = Vec::new();
    let since = world.version();
    world.query(&mut state, since)?.for_each_chunk(|view| {
        tallies.extend(view.split().iter().map(|tally| tally.0));
    })?;
    tallies.sort_unstable();
    assert_eq!(tallies, [0, 1, 2, 7, 100, 101, 102, 103]);
    Ok(())
}

/// A batch one of whose rows lies in no group is refused at its application, and the set of
/// the rows covered the world keeps is left empty: the next batch is checked as if it were the
/// first.
#[test]
fn a_refused_batch_leaves_the_covered_rows_empty() -> Outcome {
    let mut world = world()?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let counts = batch.section(&[keys.count])?;
    for row in 0..4_u32 {
        batch
            .column(counts, keys.count)?
            .push_reflected(&Count(row))?;
    }
    batch.group(&[(counts, 0, 3)])?;
    assert_eq!(
        world.apply_creation_batch(&mut batch, BatchOrigin::World),
        Err(EcsError::NoSuchRow)
    );
    // The same batch, emptied and filled again with every row in a group: applied whole, the
    // rows the refused one covered never taken for rows of this one.
    batch.clear()?;
    let counts = batch.section(&[keys.count])?;
    for row in 0..4_u32 {
        batch
            .column(counts, keys.count)?
            .push_reflected(&Count(row))?;
    }
    batch.group(&[(counts, 0, 2)])?;
    batch.group(&[(counts, 2, 2)])?;
    assert!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)?
            .done()
    );
    assert_eq!(world.status()?.entities, 4);
    Ok(())
}

/// A batch holding handles reserved for rows not applied is not emptied (`Reserved`), nothing
/// changed: given in advance and not applied, or reserved by an application cut before its
/// end. Given back (`World::cancel_creation_batch`), or applied to its end, it is.
#[test]
fn a_batch_holding_reserved_handles_is_not_cleared() -> Outcome {
    let mut rules = test_rules();
    // Fixed (test): one row per step, so that a batch of two rows is cut after its first.
    rules.world_batch_rows_per_step = 1;
    let mut types = TypeRegistry::new();
    types.declare(&REUSED);
    let mut world = World::new(&types.freeze()?, &rules)?;
    let keys = Keys::of(&world)?;
    // Handles given in advance.
    let mut batch = CreationBatch::new(world.types());
    let counts = batch.section(&[keys.count])?;
    let mut handles = [EntityHandle::DANGLING; 2];
    world.reserve_entities(&mut handles)?;
    batch.use_reserved(counts, &handles)?;
    for row in 0..2 {
        batch
            .column(counts, keys.count)?
            .push_reflected(&Count(row))?;
    }
    batch.group(&[(counts, 0, 1)])?;
    batch.group(&[(counts, 1, 1)])?;
    assert_eq!(batch.clear(), Err(EcsError::Reserved));
    assert_eq!(batch.section_count(), 1);
    // Cut after its first row: the second keeps its handle reserved.
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(progress.groups_left, 1);
    assert_eq!(batch.clear(), Err(EcsError::Reserved));
    assert_eq!(world.cancel_creation_batch(&mut batch)?, 1);
    batch.clear()?;
    // Reserved by the application (its rows reference each other) and applied to its end.
    fill(&mut batch, &keys, 2)?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(progress.groups_left, 1);
    assert_eq!(batch.clear(), Err(EcsError::Reserved));
    assert!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)?
            .done()
    );
    batch.clear()?;
    assert_eq!(world.status()?.entities, 5);
    Ok(())
}

/// A batch whose section of reserved handles is applied whole, the rows of another section,
/// whose handles are taken only at its application, not begun: emptied, no handle stays
/// reserved without a holder, and the rows not begun are not created.
#[test]
fn a_batch_whose_reserved_rows_are_all_applied_is_cleared() -> Outcome {
    let mut rules = test_rules();
    // Fixed (test): two rows per step, so that the section given in advance is applied and
    // the other not begun.
    rules.world_batch_rows_per_step = 2;
    let mut world = World::new(&types_of(&[&REUSED])?, &rules)?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let given = batch.section(&[keys.count])?;
    let later = batch.section(&[keys.tally])?;
    let mut handles = [EntityHandle::DANGLING; 2];
    world.reserve_entities(&mut handles)?;
    batch.use_reserved(given, &handles)?;
    for row in 0..2_u32 {
        batch
            .column(given, keys.count)?
            .push_reflected(&Count(row))?;
        batch
            .column(later, keys.tally)?
            .push_reflected(&Tally(u64::from(row)))?;
    }
    batch.group(&[(given, 0, 2)])?;
    batch.group(&[(later, 0, 2)])?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(progress.groups_left, 1);
    batch.clear()?;
    assert_eq!(batch.section_count(), 0);
    assert_eq!(world.status()?.entities, 2);
    for handle in handles {
        assert!(world.contains(handle));
    }
    Ok(())
}

/// `clear` says how many rows it forgets without their entity ever begun: every row of a
/// filling never applied, the rest of a batch cut before its end, none of a batch applied whole.
#[test]
fn a_cleared_batch_counts_the_rows_it_forgets() -> Outcome {
    let mut rules = test_rules();
    // Fixed (test): two rows per step, so that a batch of five rows is cut after its second.
    rules.world_batch_rows_per_step = 2;
    let mut types = TypeRegistry::new();
    types.declare(&REUSED);
    let mut world = World::new(&types.freeze()?, &rules)?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let fill_counts = |batch: &mut CreationBatch| -> Result<(), EcsError> {
        let counts = batch.section(&[keys.count])?;
        for row in 0..5_u32 {
            batch
                .column(counts, keys.count)?
                .push_reflected(&Count(row))?;
            batch.group(&[(counts, row, 1)])?;
        }
        Ok(())
    };
    // Filled, never applied: its five rows.
    fill_counts(&mut batch)?;
    assert_eq!(batch.clear()?, 5);
    // Cut after two rows: the three left.
    fill_counts(&mut batch)?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(progress.rows_applied, 2);
    assert!(!progress.done());
    assert_eq!(batch.groups_left(), 3);
    assert_eq!(batch.clear()?, 3);
    // Applied to its end: none.
    fill_counts(&mut batch)?;
    while !world
        .apply_creation_batch(&mut batch, BatchOrigin::World)?
        .done()
    {}
    assert_eq!(batch.clear()?, 0);
    assert_eq!(world.status()?.entities, 7);
    Ok(())
}

/// A batch emptied takes the entities of an extraction again, as a new one: an extraction
/// refuses a batch that holds sections, never one emptied.
#[test]
fn a_cleared_batch_takes_an_extraction() -> Outcome {
    let mut source = world()?;
    let mut arrival = world()?;
    let keys = Keys::of(&source)?;
    let mut batch = CreationBatch::new(arrival.types());
    for round in 0..3 {
        let entity = source.create_now(&mut ReflectedValues(&[
            (Count::DECL, &Count(round)),
            (Tally::DECL, &Tally(u64::from(round))),
        ]))?;
        batch.clear()?;
        source.extract(
            &ExtractSelection::entities(&[entity], &[keys.follows]),
            ExtractMode::Move,
            &mut batch,
        )?;
        assert!(
            arrival
                .apply_creation_batch(&mut batch, BatchOrigin::World)?
                .done()
        );
    }
    assert_eq!(source.status()?.entities, 0);
    assert_eq!(arrival.status()?.entities, 3);
    Ok(())
}
