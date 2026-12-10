//! The tests of the lot ecs-archetypes-directs of `docs/design/ecs.md` (amendment 54): several
//! types given at once, to an entity that has some or at its birth, reach the archetype of
//! arrival in one step, none made between: at once (`World::insert_all_now`, `World::create_now`,
//! `World::insert_now` with a companion, `World::reserve_rows`), by the deferred writer (a
//! creation, an insertion with a companion) and by a creation batch. Taken again, the same
//! passage makes no archetype and, once warm, allocates nothing.

use t3dd_ecs::query::QueryState;
use t3dd_ecs::test_support::{test_rules, type_key};
use t3dd_ecs::{
    BatchOrigin, Component, CreationBatch, EcsError, EntityHandle, ReflectedValues, SystemId,
    TypeRegistry, World, WriterId, component_set,
};
use t3dd_reflect::Reflect;

/// The outcome of a test.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A count: every entity of the tests has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.count")]
struct Count(u32);

/// A mark the tests give an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.mark")]
struct Mark(u16);

/// A tally the tests give an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.tally")]
struct Tally(u64);

/// A flag without a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.flag")]
struct Flag;

/// A spot: given with its companion, `Mark`, when the entity has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.spot")]
#[component(companion = Mark)]
struct Spot(u32);

/// A note kept by entity: it moves no row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.note")]
#[component(storage = "keyed")]
struct Note(u8);

/// What an entity follows: a link, one target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "arrival.follows")]
#[component(relation(targets = "one", on_target_destroyed = "remove"))]
struct Follows;

/// The types of the tests.
static ARRIVAL: t3dd_ecs::ComponentSet =
    component_set!(arrival: Count, Mark, Tally, Flag, Spot, Note, Follows);

/// Fixed (test): the rounds played before a measure, for the lists of the world and the rings
/// of its structure log to make their room.
const WARM: u32 = 32_768;

/// Fixed (test): the rounds measured.
const MEASURED: u32 = 256;

/// A world of the types of the tests, its structure log at the floor of `ecs.log.max_bytes`:
/// its two rings reach their bound within the warm rounds and stop growing (docs/design/ecs.md
/// amendment 47).
fn world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&ARRIVAL);
    let mut rules = test_rules();
    rules.log_max_bytes = *t3dd_ecs::settings::EcsLogSettings::MAX_BYTES_RANGE.start();
    World::new(&types.freeze()?, &rules)
}

/// The count of archetypes of `world`.
fn archetypes(world: &World) -> Result<u32, EcsError> {
    Ok(world.status()?.archetypes)
}

/// An entity of a count alone.
fn counted(world: &mut World) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[(Count::DECL, &Count(1))]))
}

/// A mark, a tally and a flag given at once to `entity`.
fn three(world: &mut World, entity: EntityHandle) -> Result<(), EcsError> {
    world.insert_all_now(
        entity,
        &mut ReflectedValues(&[
            (Mark::DECL, &Mark(2)),
            (Tally::DECL, &Tally(3)),
            (Flag::DECL, &Flag),
        ]),
    )
}

/// An entity born of a tally, a count and a mark.
fn born_of_three(world: &mut World) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Tally::DECL, &Tally(3)),
        (Count::DECL, &Count(1)),
        (Mark::DECL, &Mark(2)),
    ]))
}

/// What a round does in its measure, to the entity made for it out of the measure, if any.
type Act<'a> = dyn FnMut(&mut World, Option<EntityHandle>) -> Result<(), EcsError> + 'a;

/// What makes the entity of a round, out of the measure.
type Made<'a> = dyn FnMut(&mut World) -> Result<Option<EntityHandle>, EcsError> + 'a;

/// Every entity of `world` that holds a count, in `found`: those of a round, each made with
/// one.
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

/// Plays `rounds` rounds on `world`: the entity of each made by `made` out of the measure,
/// `act` in the measure, every entity of the round destroyed after it; the allocations of the
/// measures.
fn measured_rounds(
    world: &mut World,
    rounds: u32,
    made: &mut Made<'_>,
    act: &mut Act<'_>,
) -> Result<u64, EcsError> {
    let mut state = QueryState::<&Count>::new(world.types())?;
    let mut found = Vec::new();
    let mut allocations = 0;
    for _ in 0..rounds {
        let entity = made(world)?;
        let mut outcome = Ok(());
        allocations += allocation_counter::measure(|| outcome = act(world, entity)).count_total;
        outcome?;
        counted_entities(world, &mut state, &mut found)?;
        assert!(!found.is_empty(), "the round made its entity");
        for &entity in &found {
            world.destroy_now(entity)?;
        }
    }
    Ok(allocations)
}

/// Warms `world` with `WARM` rounds, then measures `MEASURED`: no allocation.
fn allocates_nothing(world: &mut World, made: &mut Made<'_>, act: &mut Act<'_>) -> Outcome {
    measured_rounds(world, WARM, made, act)?;
    assert_eq!(measured_rounds(world, MEASURED, made, act)?, 0);
    Ok(())
}

/// The deferred writer of `world`, of one lane.
fn deferred_writer(world: &mut World) -> Result<WriterId, EcsError> {
    world.set_lanes(1)?;
    world.add_writer(SystemId(t3dd_tasks::NodeRank(1)))
}

/// Three types given at once to an entity that has one make one archetype, the one of the
/// four, and none between; given again to another entity, they make none.
#[test]
fn three_types_added_at_once_make_one_archetype() -> Outcome {
    let mut world = world()?;
    let (first, second) = (counted(&mut world)?, counted(&mut world)?);
    let before = archetypes(&world)?;
    three(&mut world, first)?;
    assert_eq!(archetypes(&world)?, before + 1);
    three(&mut world, second)?;
    assert_eq!(archetypes(&world)?, before + 1);
    let keys = [
        type_key::<Mark>(&world)?,
        type_key::<Tally>(&world)?,
        type_key::<Flag>(&world)?,
    ];
    for entity in [first, second] {
        for key in keys {
            assert!(world.has(entity, key)?);
        }
    }
    Ok(())
}

/// Three types given at once, once warm: no allocation.
#[test]
fn three_types_added_at_once_allocate_nothing() -> Outcome {
    let mut world = world()?;
    allocates_nothing(
        &mut world,
        &mut |world| counted(world).map(Some),
        &mut |world, entity| three(world, entity.ok_or(EcsError::Stale)?),
    )
}

/// An entity born of three types makes one archetype, none between; a second birth of the
/// same types, in another order, makes none.
#[test]
fn a_birth_of_three_types_makes_one_archetype() -> Outcome {
    let mut world = world()?;
    let before = archetypes(&world)?;
    born_of_three(&mut world)?;
    assert_eq!(archetypes(&world)?, before + 1);
    world.create_now(&mut ReflectedValues(&[
        (Mark::DECL, &Mark(5)),
        (Count::DECL, &Count(6)),
        (Tally::DECL, &Tally(7)),
    ]))?;
    assert_eq!(archetypes(&world)?, before + 1);
    Ok(())
}

/// A birth of three types, once warm: no allocation.
#[test]
fn a_birth_of_three_types_allocates_nothing() -> Outcome {
    let mut world = world()?;
    allocates_nothing(&mut world, &mut |_| Ok(None), &mut |world, _| {
        born_of_three(world).map(|_| ())
    })
}

/// A type with a companion given at once to an entity that has neither: one archetype, the
/// one of the entity, the type and its companion, none between; taken again, none.
#[test]
fn a_type_and_its_companion_make_one_archetype() -> Outcome {
    let mut world = world()?;
    let (first, second) = (counted(&mut world)?, counted(&mut world)?);
    let before = archetypes(&world)?;
    world.insert_now(first, Spot(4))?;
    assert_eq!(archetypes(&world)?, before + 1);
    world.insert_now(second, Spot(5))?;
    assert_eq!(archetypes(&world)?, before + 1);
    assert!(world.has(first, type_key::<Mark>(&world)?)?);
    Ok(())
}

/// A room reserved for rows of three types makes their one archetype, with the companion of
/// the spot, none between; a birth of the same types lands there and makes none.
#[test]
fn a_reserve_of_three_types_makes_one_archetype() -> Outcome {
    let mut world = world()?;
    let keys = [
        type_key::<Tally>(&world)?,
        type_key::<Spot>(&world)?,
        type_key::<Count>(&world)?,
    ];
    let before = archetypes(&world)?;
    world.reserve_rows(&keys, 16, None)?;
    assert_eq!(archetypes(&world)?, before + 1);
    world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(1)),
        (Spot::DECL, &Spot(2)),
        (Tally::DECL, &Tally(3)),
    ]))?;
    assert_eq!(archetypes(&world)?, before + 1);
    Ok(())
}

/// A creation of three types by the deferred writer, applied.
fn deferred_birth(world: &mut World, writer: WriterId) -> Result<(), EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[
            (Tally::DECL, &Tally(3)),
            (Count::DECL, &Count(1)),
            (Spot::DECL, &Spot(2)),
        ]));
    })?;
    world.write_queued_now().map(|_| ())
}

/// A creation of three types by the deferred writer makes one archetype, with the companion
/// of the spot, none between; a second, none.
#[test]
fn a_deferred_birth_of_three_types_makes_one_archetype() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    let before = archetypes(&world)?;
    deferred_birth(&mut world, writer)?;
    assert_eq!(archetypes(&world)?, before + 1);
    deferred_birth(&mut world, writer)?;
    assert_eq!(archetypes(&world)?, before + 1);
    assert_eq!(world.status()?.entities, 2);
    Ok(())
}

/// A creation of three types by the deferred writer, once warm: no allocation.
#[test]
fn a_deferred_birth_of_three_types_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    allocates_nothing(&mut world, &mut |_| Ok(None), &mut |world, _| {
        deferred_birth(world, writer)
    })
}

/// A stable identity held already, held by an entity of a count.
fn held_identity(world: &mut World) -> Result<t3dd_ecs::StableIdentity, EcsError> {
    let held = t3dd_ecs::StableIdentity(t3dd_base::StableId::from_parts(4, 4));
    world.create_now(&mut ReflectedValues(&[
        (Count::DECL, &Count(1)),
        (t3dd_ecs::StableIdentity::DECL, &held),
    ]))?;
    Ok(held)
}

/// Applies one creation of `values` by the deferred writer of `world`: its report.
fn deferred_creation(
    world: &mut World,
    writer: WriterId,
    values: &[(&'static t3dd_ecs::ComponentDecl, &dyn Reflect)],
) -> Result<t3dd_ecs::ApplyReport, EcsError> {
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(values));
    })?;
    world.write_queued_now()
}

/// A creation by the deferred writer that gives a type twice is refused before its values are
/// read: a stable identity held already, after it or before it, is neither refused nor counted
/// (docs/design/ecs.md amendment 54 point 3).
#[test]
fn a_deferred_birth_of_a_type_twice_is_refused_when_met() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    let held = held_identity(&mut world)?;
    let identity: (&'static t3dd_ecs::ComponentDecl, &dyn Reflect) =
        (t3dd_ecs::StableIdentity::DECL, &held);
    let once: (&'static t3dd_ecs::ComponentDecl, &dyn Reflect) = (Count::DECL, &Count(2));
    let twice: (&'static t3dd_ecs::ComponentDecl, &dyn Reflect) = (Count::DECL, &Count(3));
    for values in [[once, twice, identity], [identity, once, twice]] {
        let report = deferred_creation(&mut world, writer, &values)?;
        assert_eq!((report.created, report.refused), (0, 1));
        assert_eq!(world.status()?.identities_refused, 0);
        assert_eq!(world.status()?.entities, 1);
    }
    Ok(())
}

/// A type kept by entity given twice is refused, by the deferred writer as at once: the second
/// value does not take the place of the first.
#[test]
fn a_keyed_type_given_twice_is_refused() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    let values: [(&'static t3dd_ecs::ComponentDecl, &dyn Reflect); 3] = [
        (Count::DECL, &Count(1)),
        (Note::DECL, &Note(2)),
        (Note::DECL, &Note(3)),
    ];
    assert_eq!(
        world.create_now(&mut ReflectedValues(&values)),
        Err(EcsError::DuplicateComponent)
    );
    let report = deferred_creation(&mut world, writer, &values)?;
    assert_eq!((report.created, report.refused), (0, 1));
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

/// A removal of several types that names one twice is refused as such, key by key in their
/// order, before the entity is looked for: `DuplicateComponent` for a handle gone stale, for a
/// link named after the double, and for more keys than the world has types, the last refused
/// without an allocation (the room of the world does not grow).
#[test]
fn a_removal_of_a_type_twice_is_refused_before_the_entity_is_found() -> Outcome {
    let mut world = world()?;
    let gone = counted(&mut world)?;
    world.destroy_now(gone)?;
    let (count, follows) = (type_key::<Count>(&world)?, type_key::<Follows>(&world)?);
    assert_eq!(
        world.remove_all_now(gone, &[count, count]),
        Err(EcsError::DuplicateComponent)
    );
    let live = counted(&mut world)?;
    assert_eq!(
        world.remove_all_now(live, &[count, count, follows]),
        Err(EcsError::DuplicateComponent)
    );
    assert_eq!(
        world.remove_all_now(live, &[follows, count, count]),
        Err(EcsError::WrongType)
    );
    let many = [count; 64];
    let mut refused = Ok(());
    let allocations =
        allocation_counter::measure(|| refused = world.remove_all_now(live, &many)).count_total;
    assert_eq!(refused, Err(EcsError::DuplicateComponent));
    assert_eq!(allocations, 0);
    assert!(world.has(live, count)?);
    Ok(())
}

/// A reserve that names one type again and again reserves its archetype, and it alone, even
/// with more keys than the world has types.
#[test]
fn a_reserve_of_a_type_named_again_reserves_it_once() -> Outcome {
    let mut world = world()?;
    let count = type_key::<Count>(&world)?;
    let before = archetypes(&world)?;
    world.reserve_rows(&[count; 4], 8, None)?;
    assert_eq!(archetypes(&world)?, before + 1);
    world.reserve_rows(&[count; 64], 8, None)?;
    assert_eq!(archetypes(&world)?, before + 1);
    counted(&mut world)?;
    assert_eq!(archetypes(&world)?, before + 1);
    Ok(())
}

/// A type with a companion given by the deferred writer to an entity that has neither: one
/// archetype, none between; a second time, none.
#[test]
fn a_deferred_type_and_its_companion_make_one_archetype() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    let (first, second) = (counted(&mut world)?, counted(&mut world)?);
    let before = archetypes(&world)?;
    for entity in [first, second] {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.insert(entity, Spot(9));
        })?;
        world.write_queued_now()?;
        assert_eq!(archetypes(&world)?, before + 1);
    }
    assert!(world.has(second, type_key::<Mark>(&world)?)?);
    Ok(())
}

/// A type with a companion given by the deferred writer to an entity that has neither, once
/// warm: the type and its companion reached in one step (`step_archetype_adding`), no
/// allocation.
#[test]
fn a_deferred_type_and_its_companion_allocate_nothing() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    let mark = type_key::<Mark>(&world)?;
    allocates_nothing(
        &mut world,
        &mut |world| counted(world).map(Some),
        &mut |world, entity| {
            let entity = entity.ok_or(EcsError::Stale)?;
            world.begin_writes(writer, 1)?;
            world.write_deferred(writer, 0, 0, &mut |deferred| {
                deferred.insert(entity, Spot(9));
            })?;
            world.write_queued_now()?;
            // The companion came with the type: the step measured is the one of both.
            if world.has(entity, mark)? {
                Ok(())
            } else {
                Err(EcsError::NoComponent)
            }
        },
    )
}

/// A creation batch of one section of a tally, a count and a spot, of `rows` rows.
fn batch_of_three(world: &World, rows: u32) -> Result<CreationBatch, EcsError> {
    let (tally, count, spot) = (
        type_key::<Tally>(world)?,
        type_key::<Count>(world)?,
        type_key::<Spot>(world)?,
    );
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[tally, count, spot])?;
    for row in 0..rows {
        batch
            .column(section, tally)?
            .push_reflected(&Tally(u64::from(row)))?;
        batch.column(section, count)?.push_reflected(&Count(row))?;
        batch.column(section, spot)?.push_reflected(&Spot(row))?;
    }
    batch.group(&[(section, 0, rows)])?;
    Ok(batch)
}

/// A creation batch of three types makes one archetype, with the companion of the spot, none
/// between; a second batch of the same types, none.
#[test]
fn a_batch_of_three_types_makes_one_archetype() -> Outcome {
    let mut world = world()?;
    let before = archetypes(&world)?;
    for _ in 0..2 {
        let mut batch = batch_of_three(&world, 4)?;
        world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
        assert_eq!(archetypes(&world)?, before + 1);
    }
    assert_eq!(world.status()?.entities, 8);
    Ok(())
}

/// A creation batch of one section of a count alone, of `rows` rows.
fn batch_of_one(world: &World, rows: u32) -> Result<CreationBatch, EcsError> {
    let count = type_key::<Count>(world)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[count])?;
    for row in 0..rows {
        batch.column(section, count)?.push_reflected(&Count(row))?;
    }
    batch.group(&[(section, 0, rows)])?;
    Ok(batch)
}

/// The allocations of the application of `batch`, made out of the measure; the entities made
/// are destroyed after it, so that each application finds the stores as the one before left
/// them.
fn batch_allocations(
    world: &mut World,
    mut batch: CreationBatch,
    state: &mut QueryState<&'static Count>,
    found: &mut Vec<EntityHandle>,
) -> Result<u64, EcsError> {
    let mut applied = Ok(());
    let allocations = allocation_counter::measure(|| {
        applied = world
            .apply_creation_batch(&mut batch, BatchOrigin::World)
            .map(|_| ());
    })
    .count_total;
    applied?;
    counted_entities(world, state, found)?;
    for &entity in found.iter() {
        world.destroy_now(entity)?;
    }
    Ok(allocations)
}

/// The archetype of a batch of three types and a companion, reached at once, allocates
/// nothing once warm: such a batch allocates no more to apply than a batch of one type, whose
/// archetype is one step away. A batch made new allocates its own lists at its first
/// application (where each row is, the handles of its rows), the same for both; a batch
/// emptied and filled again does not (`tests/creation_batch_reused.rs`).
#[test]
fn a_batch_of_three_types_allocates_no_more_than_a_batch_of_one() -> Outcome {
    let mut world = world()?;
    let mut state = QueryState::<&Count>::new(world.types())?;
    let mut found = Vec::new();
    let (mut three, mut one) = (u64::MAX, u64::MAX);
    for round in 0..64 {
        let made = batch_of_three(&world, 4)?;
        let made = batch_allocations(&mut world, made, &mut state, &mut found)?;
        let alone = batch_of_one(&world, 4)?;
        let alone = batch_allocations(&mut world, alone, &mut state, &mut found)?;
        if round >= 48 {
            three = three.min(made);
            one = one.min(alone);
        }
    }
    assert_eq!(three, one);
    Ok(())
}

/// Declares a mark per name, of the module `wide`, and their set: types that take a world past
/// 64 types.
macro_rules! wide_marks {
    ($($name:ident = $label:literal),* $(,)?) => {
        $(
            /// A mark of the wide set.
            #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
            #[reflect(name = $label)]
            struct $name;
        )*

        /// The wide set.
        static WIDE: t3dd_ecs::ComponentSet = component_set!(wide: $($name),*);
    };
}

wide_marks!(
    Wide00 = "wide.mark00",
    Wide01 = "wide.mark01",
    Wide02 = "wide.mark02",
    Wide03 = "wide.mark03",
    Wide04 = "wide.mark04",
    Wide05 = "wide.mark05",
    Wide06 = "wide.mark06",
    Wide07 = "wide.mark07",
    Wide08 = "wide.mark08",
    Wide09 = "wide.mark09",
    Wide10 = "wide.mark10",
    Wide11 = "wide.mark11",
    Wide12 = "wide.mark12",
    Wide13 = "wide.mark13",
    Wide14 = "wide.mark14",
    Wide15 = "wide.mark15",
    Wide16 = "wide.mark16",
    Wide17 = "wide.mark17",
    Wide18 = "wide.mark18",
    Wide19 = "wide.mark19",
    Wide20 = "wide.mark20",
    Wide21 = "wide.mark21",
    Wide22 = "wide.mark22",
    Wide23 = "wide.mark23",
    Wide24 = "wide.mark24",
    Wide25 = "wide.mark25",
    Wide26 = "wide.mark26",
    Wide27 = "wide.mark27",
    Wide28 = "wide.mark28",
    Wide29 = "wide.mark29",
    Wide30 = "wide.mark30",
    Wide31 = "wide.mark31",
    Wide32 = "wide.mark32",
    Wide33 = "wide.mark33",
    Wide34 = "wide.mark34",
    Wide35 = "wide.mark35",
    Wide36 = "wide.mark36",
    Wide37 = "wide.mark37",
    Wide38 = "wide.mark38",
    Wide39 = "wide.mark39",
    Wide40 = "wide.mark40",
    Wide41 = "wide.mark41",
    Wide42 = "wide.mark42",
    Wide43 = "wide.mark43",
    Wide44 = "wide.mark44",
    Wide45 = "wide.mark45",
    Wide46 = "wide.mark46",
    Wide47 = "wide.mark47",
    Wide48 = "wide.mark48",
    Wide49 = "wide.mark49",
    Wide50 = "wide.mark50",
    Wide51 = "wide.mark51",
    Wide52 = "wide.mark52",
    Wide53 = "wide.mark53",
    Wide54 = "wide.mark54",
    Wide55 = "wide.mark55",
    Wide56 = "wide.mark56",
    Wide57 = "wide.mark57",
    Wide58 = "wide.mark58",
    Wide59 = "wide.mark59",
    Wide60 = "wide.mark60",
    Wide61 = "wide.mark61",
    Wide62 = "wide.mark62",
    Wide63 = "wide.mark63",
);

/// The first deferred birth after a rekey that takes the world past 64 types allocates
/// nothing: the set of the types a birth gives is made again for the new types by the rekey,
/// beside the world, never by the first application (docs/design/ecs.md amendment 54).
#[test]
fn a_deferred_birth_after_a_rekey_past_64_types_allocates_nothing() -> Outcome {
    let mut world = world()?;
    let writer = deferred_writer(&mut world)?;
    let mut state = QueryState::<&Count>::new(world.types())?;
    let mut found = Vec::new();
    for _ in 0..WARM {
        deferred_birth(&mut world, writer)?;
        counted_entities(&mut world, &mut state, &mut found)?;
        for &entity in &found {
            world.destroy_now(entity)?;
        }
    }
    let before = world.types().len();
    let mut wide = TypeRegistry::new();
    wide.declare(&ARRIVAL);
    wide.declare(&WIDE);
    world.rekey(&wide.freeze()?)?;
    assert!(before <= 64 && world.types().len() > 64, "past 64 types");
    let mut born = Ok(());
    let allocations =
        allocation_counter::measure(|| born = deferred_birth(&mut world, writer)).count_total;
    born?;
    assert_eq!(allocations, 0);
    Ok(())
}
