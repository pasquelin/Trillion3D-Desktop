//! The tests of the lot ecs-lots-de-creation-reutilises of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md` (`005-changements-de-structure-differes.md` precision 56):
//! a creation batch emptied by `CreationBatch::clear` is filled again and applied again
//! without an allocation, once warm, its sections, columns and lists keeping their room, and
//! the rows its groups cover checked in a set the world keeps; a batch holding handles reserved
//! for rows not applied is not emptied.

#[path = "common/holders.rs"]
mod holders;
#[path = "common/kinds.rs"]
mod kinds;
#[path = "common/rounds.rs"]
mod rounds;
#[path = "common/track.rs"]
mod track;

use holders::holders_of;
use kinds::{Count, Follows, Mark, Note, Spot, Tally};
use rounds::{MEASURED, WARM};
use t3dd_base::test_support::allocations_of;
use t3dd_ecs::deferred::SectionId;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::test_support::{test_rules, type_key, types_of};
use t3dd_ecs::{
    BatchOrigin, Component, CreationBatch, EcsError, EntityHandle, ExtractMode, ExtractSelection,
    ReflectedValues, TypeRegistry, World, component_set,
};

use t3dd_base::test_support::Outcome;

/// The types of the tests.
static REUSED: t3dd_ecs::ComponentSet =
    component_set!(kinds: Count, Mark, Tally, Spot, Note, Follows);

/// Fixed (test): the rows of each section of the batch of a round: a few shots of a step.
const SHOTS: u32 = 8;

/// A world of the types of the tests, its structure log at the floor of `ecs.log.max_bytes`:
/// its two rings reach their bound within the warm rounds and stop growing (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md
/// precision 47).
fn world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&REUSED);
    let mut rules = test_rules();
    rules.log_max_bytes = *t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_RANGE.start();
    // A step as long as the bound of a whole test: a batch held up by a loaded machine never passes
    // its part of the step, whose warning allocates its line.
    rules.facts.step_nanos = u64::try_from(t3dd_base::test_support::TEST_WAIT_LIMIT.as_nanos())
        .map_err(|_| EcsError::Full)?;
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

/// Pushes the counts `0..rows` in the column of `Count` of the section `section` of `batch`.
fn push_counts(
    batch: &mut CreationBatch,
    section: SectionId,
    keys: &Keys,
    rows: u32,
) -> Result<(), EcsError> {
    for row in 0..rows {
        batch
            .column(section, keys.count)?
            .push_reflected(&Count(row))?;
    }
    Ok(())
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
        allocations += allocations_of!(|| {
            outcome = (|| {
                batch.clear()?;
                let made = filler(batch, round)?;
                let progress = world.apply_creation_batch(batch, BatchOrigin::World)?;
                assert!(progress.done(), "the batch of a round is applied whole");
                assert_eq!(progress.links_refused, 0);
                Ok(made)
            })();
        });
        let made = outcome?;
        holders_of(world, &mut state, &mut found)?;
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
    push_counts(&mut batch, counts, &keys, 4)?;
    batch.group(&[(counts, 0, 3)])?;
    assert_eq!(
        world.apply_creation_batch(&mut batch, BatchOrigin::World),
        Err(EcsError::NoSuchRow)
    );
    // The same batch, emptied and filled again with every row in a group: applied whole, the
    // rows the refused one covered never taken for rows of this one.
    batch.clear()?;
    let counts = batch.section(&[keys.count])?;
    push_counts(&mut batch, counts, &keys, 4)?;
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

/// A batch dropped between two steps gives the handles of its rows not applied back to its world,
/// at the next batch or the next step; the row applied stays.
#[test]
fn a_batch_dropped_before_its_end_leaves_no_handle_reserved() -> Outcome {
    let (mut world, keys) = one_row_world()?;
    drop(cut_batches(&mut world, &keys, 1)?);
    let left = world.status()?.reserved;
    assert!(left > 0);
    // The next batch gives them back before it reserves its own: never two lots held.
    drop(cut_batches(&mut world, &keys, 1)?);
    assert_eq!(world.status()?.reserved, left);
    // So does the next step.
    let time = track::next(&world);
    track::track_step(&mut world, time)?;
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

/// A world that applies one row per step, and the keys of its types.
fn one_row_world() -> Outcome<(World, Keys)> {
    let mut rules = test_rules();
    // Fixed (test): one row per step, so that a batch of two rows is cut after its first.
    rules.world_batch_rows_per_step = 1;
    let mut types = TypeRegistry::new();
    types.declare(&REUSED);
    let world = World::new(&types.freeze()?, &rules)?;
    let keys = Keys::of(&world)?;
    Ok((world, keys))
}

/// Batches cut after their first row, `count` of them, each holding handles of its own.
fn cut_batches(world: &mut World, keys: &Keys, count: usize) -> Outcome<Vec<CreationBatch>> {
    let mut batches = Vec::new();
    for _ in 0..count {
        let mut batch = CreationBatch::new(world.types());
        fill(&mut batch, keys, 2)?;
        let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
        assert!(progress.groups_left > 0);
        batches.push(batch);
    }
    Ok(batches)
}

/// A row whose column is read elsewhere waits for the next call: the handle taken for it goes
/// back, none stays reserved without a holder.
#[test]
fn a_row_that_waits_for_its_column_keeps_no_handle() -> Outcome {
    let (mut world, keys) = one_row_world()?;
    let mut batch = CreationBatch::new(world.types());
    let counts = batch.section(&[keys.count])?;
    push_counts(&mut batch, counts, &keys, 2)?;
    batch.group(&[(counts, 0, 1)])?;
    batch.group(&[(counts, 1, 1)])?;
    // The first row applied, the second left for the next call.
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    let share = world.storage_binding()?.share();
    {
        let _reading = share.read_store(keys.count)?;
        let refused = world.apply_creation_batch(&mut batch, BatchOrigin::World);
        assert_eq!(refused.err(), Some(EcsError::Busy));
    }
    assert_eq!(world.status()?.reserved, 0);
    assert!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)?
            .done()
    );
    assert_eq!((world.status()?.entities, world.status()?.reserved), (2, 0));
    Ok(())
}

/// Whatever the number of batches dropped between two steps, no handle stays reserved.
#[test]
fn many_batches_dropped_at_once_leave_no_handle_reserved() -> Outcome {
    // Fixed (test): more than the lists that wait in the world.
    const DROPPED: usize = 200;
    let (mut world, keys) = one_row_world()?;
    let batches = cut_batches(&mut world, &keys, DROPPED)?;
    assert!(world.status()?.reserved > 0);
    drop(batches);
    let time = track::next(&world);
    track::track_step(&mut world, time)?;
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

/// The handles given out after two batches were dropped are the same in whatever order the
/// threads dropped them.
#[test]
fn the_order_of_the_drops_changes_no_handle_given_after() -> Outcome {
    let mut given = Vec::new();
    for reversed in [false, true] {
        let (mut world, keys) = one_row_world()?;
        let mut batches = cut_batches(&mut world, &keys, 3)?;
        if reversed {
            batches.reverse();
        }
        drop(batches);
        let time = track::next(&world);
        track::track_step(&mut world, time)?;
        let mut handles = [EntityHandle::DANGLING; 6];
        world.reserve_entities(&mut handles)?;
        given.push(handles);
    }
    assert_eq!(given[0], given[1]);
    Ok(())
}

/// A row held by two groups counts once in the bounds of a step, in the first: a batch whose
/// rows hold within the bound is applied in one call.
#[test]
fn a_row_of_two_groups_counts_once_in_the_bounds() -> Outcome {
    let mut rules = test_rules();
    rules.world_batch_rows_per_step = 4;
    let mut types = TypeRegistry::new();
    types.declare(&REUSED);
    let mut world = World::new(&types.freeze()?, &rules)?;
    let keys = Keys::of(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let counts = batch.section(&[keys.count])?;
    push_counts(&mut batch, counts, &keys, 4)?;
    batch.group(&[(counts, 0, 3), (counts, 1, 2)])?;
    batch.group(&[(counts, 0, 4)])?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert!(progress.done());
    assert_eq!((progress.rows_applied, progress.oversized_groups), (4, 0));
    Ok(())
}

/// A batch holding handles reserved for rows not applied is not emptied (`Reserved`), nothing
/// changed: given in advance and not applied, or reserved by an application cut before its
/// end. Given back (`World::cancel_creation_batch`), or applied to its end, it is.
#[test]
fn a_batch_holding_reserved_handles_is_not_cleared() -> Outcome {
    let (mut world, keys) = one_row_world()?;
    // Handles given in advance.
    let mut batch = CreationBatch::new(world.types());
    let counts = batch.section(&[keys.count])?;
    let mut handles = [EntityHandle::DANGLING; 2];
    world.reserve_entities(&mut handles)?;
    batch.use_reserved(counts, &handles)?;
    push_counts(&mut batch, counts, &keys, 2)?;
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
