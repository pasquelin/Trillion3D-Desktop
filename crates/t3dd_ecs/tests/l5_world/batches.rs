//! What the first review of L5 found in the creation batches and in `World::extract`
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md `003-architecture-crates-identites-et-stockage.md` precision 23 points 4 and 5): rows named by their section and their row, sections
//! without a column, references without a link, batches cancelled or made for other types,
//! links given up, the budget of a service, and a passage that moves.

use t3dd_base::test_support::Outcome;
use t3dd_base::{ModuleName, StableId};
use t3dd_ecs::{
    AppliedFrom, BatchOrigin, BatchProgress, CreationBatch, EcsError, EcsRules, EntityHandle,
    ExtractMode, ExtractSelection, ReflectedValues, StableIdentity, World,
};

use crate::batch::apply_all;
use crate::script::Census;
use crate::support::{
    Aims, Bundle, CHUNK_SIZES, Mood, PartOf, Position, Remembers, Velocity, reflected, type_key,
    types, whole_aimed_by_its_parts,
};

/// Rules of chunks of a page, a batch of the game cut at `rows` rows.
fn rules(rows: u32) -> EcsRules {
    let mut rules = crate::support::rules(CHUNK_SIZES[0]);
    rules.world_batch_rows_per_step = rows;
    rules
}

/// A world of the module `game` with its census.
fn counted(rules: &EcsRules) -> Result<(World, Census), EcsError> {
    let mut world = World::new(&types()?, rules)?;
    let (census, observer) = Census::new();
    world.add_structure_observer(observer);
    Ok((world, census))
}

#[test]
fn local_references_keep_their_rows_whatever_the_order_of_the_sections() -> Outcome {
    let (mut world, census) = counted(&rules(2))?;
    let (position, aims, part_of) = (
        type_key::<Position>(&world)?,
        type_key::<Aims>(&world)?,
        type_key::<PartOf>(&world)?,
    );
    let mut batch = CreationBatch::new(world.types());
    // The parts first, the whole after them; each part aims at the whole.
    let parts = batch.section(&[position, aims])?;
    let whole = batch.section(&[position])?;
    for row in 0..3 {
        let target = batch.local_reference(whole, 0)?;
        batch.column(parts, position)?.push_reflected(&Position {
            x: 2.0,
            y: row as f32,
        })?;
        batch
            .column(parts, aims)?
            .push_reflected(&Aims { target })?;
        batch.link(part_of, (parts, row), (whole, 0), &PartOf)?;
    }
    batch
        .column(whole, position)?
        .push_reflected(&Position { x: 1.0, y: 1.0 })?;
    batch.group(&[(parts, 0, 3)])?;
    batch.group(&[(whole, 0, 1)])?;
    // Cut at two rows: the parts alone, then the whole.
    apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    whole_aimed_by_its_parts(&world, &census, (aims, part_of), 3)?;
    Ok(())
}

/// A module `game` of three of its types only: no mood among them.
static WITHOUT_MOOD: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "game",
    components: &[
        <Position as t3dd_ecs::Component>::DECL,
        <Aims as t3dd_ecs::Component>::DECL,
        <PartOf as t3dd_ecs::Component>::DECL,
    ],
};

#[test]
fn extract_of_entities_without_a_column_applies() -> Outcome {
    let (mut from, _) = counted(&rules(16_384))?;
    let empty = from.create_now(&mut ReflectedValues(&[]))?;
    let moody = from.create_now(&mut Bundle {
        mood: Some(Mood { level: 1.0 }),
        ..Bundle::default()
    })?;
    let plain = from.create_now(&mut Bundle::at(3.0))?;
    let mut to = World::new(&crate::support::types_of(&[&WITHOUT_MOOD])?, &rules(16_384))?;
    let mut batch = CreationBatch::new(to.types());
    from.extract(
        &ExtractSelection::entities(&[empty, moody, plain], &[]),
        ExtractMode::Move,
        &mut batch,
    )?;
    let calls = apply_all(&mut to, &mut batch, BatchOrigin::World)?;
    assert!(calls.last().is_some_and(BatchProgress::done));
    // The entity without a component, the one whose only type the world lacks, and the plain
    // one: all three arrive.
    assert_eq!(to.status()?.entities, 3);
    assert_eq!(from.status()?.entities, 0);
    Ok(())
}

#[test]
fn extract_keeps_references_without_a_link() -> Outcome {
    let (mut from, _) = counted(&rules(16_384))?;
    let a = from.create_now(&mut Bundle {
        aims: Some(Aims::default()),
        identity: Some(StableIdentity(StableId::from_parts(4, 1))),
        ..Bundle::at(1.0)
    })?;
    let b = from.create_now(&mut Bundle {
        aims: Some(Aims { target: a }),
        identity: Some(StableIdentity(StableId::from_parts(4, 2))),
        ..Bundle::at(2.0)
    })?;
    from.insert_now(a, Aims { target: b })?;
    let (mut to, _) = counted(&rules(1))?;
    let mut batch = CreationBatch::new(to.types());
    let report = from.extract(
        &ExtractSelection::entities(&[a, b], &[]),
        ExtractMode::Copy,
        &mut batch,
    )?;
    assert_eq!(report.dangling_refs, 0);
    // One row per call: `a` arrives before `b`, and still aims at it.
    apply_all(&mut to, &mut batch, BatchOrigin::World)?;
    let (arrived_a, arrived_b) = (
        to.find_stable(StableId::from_parts(4, 1)).ok_or("a")?,
        to.find_stable(StableId::from_parts(4, 2)).ok_or("b")?,
    );
    assert_eq!(reflected::<Aims>(&to, arrived_a)?.target, arrived_b);
    assert_eq!(reflected::<Aims>(&to, arrived_b)?.target, arrived_a);
    Ok(())
}

#[test]
fn a_cancelled_batch_gives_its_handles_back() -> Outcome {
    let (mut world, _) = counted(&rules(1))?;
    let (position, aims) = (type_key::<Position>(&world)?, type_key::<Aims>(&world)?);
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[position, aims])?;
    for row in 0..5 {
        let target = batch.local_reference(section, (row + 1) % 5)?;
        batch
            .column(section, position)?
            .push_reflected(&Position::default())?;
        batch
            .column(section, aims)?
            .push_reflected(&Aims { target })?;
        batch.group(&[(section, row, 1)])?;
    }
    // One row applied, every handle reserved.
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(world.status()?.reserved, 4);
    assert_eq!(world.cancel_creation_batch(&mut batch)?, 4);
    assert_eq!(world.status()?.reserved, 0);
    assert_eq!(world.status()?.entities, 1);
    assert!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)?
            .done()
    );
    Ok(())
}

/// A batch given up goes back by slices: none gives back more than it is asked, the batch is
/// emptied only after the last one, and one dropped half way gives the rest back by itself.
#[test]
fn a_cancelled_batch_gives_its_handles_back_by_slices() -> Outcome {
    let (mut world, _) = counted(&rules(1))?;
    let filled = |world: &mut World| -> Outcome<CreationBatch> {
        let mut batch = CreationBatch::new(world.types());
        let section = batch.section(&[])?;
        let mut handles = [EntityHandle::DANGLING; 4];
        world.reserve_entities(&mut handles)?;
        batch.rows(section, 4)?;
        batch.use_reserved(section, &handles)?;
        for row in 0..4 {
            batch.group(&[(section, row, 1)])?;
        }
        Ok(batch)
    };
    let mut batch = filled(&mut world)?;
    // One row applied: its handle counts in a slice, and its entity lives on.
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(world.status()?.reserved, 3);
    let first = world.cancel_creation_batch_slice(&mut batch, 2)?;
    assert_eq!((first.given_back, first.done), (2, false));
    assert_eq!(world.status()?.reserved, 1);
    assert_eq!(batch.clear(), Err(EcsError::Reserved));
    assert!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)?
            .done()
    );
    let last = world.cancel_creation_batch_slice(&mut batch, 2)?;
    assert_eq!((last.given_back, last.done), (1, true));
    assert_eq!((world.status()?.reserved, world.status()?.entities), (0, 1));
    batch.clear()?;
    // Never applied, given up, dropped after its first slice: the next batch of the world
    // takes the rest back.
    let mut dropped = filled(&mut world)?;
    assert!(!world.cancel_creation_batch_slice(&mut dropped, 1)?.done);
    assert_eq!(dropped.clear(), Err(EcsError::Reserved));
    drop(dropped);
    world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn a_batch_the_world_cannot_take_is_refused_before_any_row() -> Outcome {
    let (mut world, _) = counted(&rules(16_384))?;
    let other = World::new(&types()?, &rules(16_384))?;
    let position = type_key::<Position>(&world)?;
    // Made for the types of another freeze.
    let mut foreign = CreationBatch::new(other.types());
    let section = foreign.section(&[position])?;
    foreign
        .column(section, position)?
        .push_reflected(&Position::default())?;
    foreign.group(&[(section, 0, 1)])?;
    assert_eq!(
        world
            .apply_creation_batch(&mut foreign, BatchOrigin::World)
            .err(),
        Some(EcsError::WrongType)
    );
    // Columns of unequal lengths.
    let velocity = type_key::<Velocity>(&world)?;
    let mut uneven = CreationBatch::new(world.types());
    let section = uneven.section(&[position, velocity])?;
    uneven
        .column(section, position)?
        .push_reflected(&Position::default())?;
    uneven.group(&[(section, 0, 1)])?;
    assert_eq!(
        world
            .apply_creation_batch(&mut uneven, BatchOrigin::World)
            .err(),
        Some(EcsError::WrongType)
    );
    // A row in no group.
    let mut loose = CreationBatch::new(world.types());
    let section = loose.section(&[position])?;
    for _ in 0..2 {
        loose
            .column(section, position)?
            .push_reflected(&Position::default())?;
    }
    loose.group(&[(section, 0, 1)])?;
    assert_eq!(
        world
            .apply_creation_batch(&mut loose, BatchOrigin::World)
            .err(),
        Some(EcsError::NoSuchRow)
    );
    assert_eq!(world.status()?.entities, 0);
    assert_eq!(world.status()?.reserved, 0);
    Ok(())
}

#[test]
fn a_link_to_a_refused_row_is_given_up_and_counted() -> Outcome {
    let (mut world, _) = counted(&rules(16_384))?;
    let held = StableIdentity(StableId::from_parts(6, 1));
    world.create_now(&mut Bundle {
        identity: Some(held),
        ..Bundle::default()
    })?;
    let (position, stable, part_of) = (
        type_key::<Position>(&world)?,
        type_key::<StableIdentity>(&world)?,
        type_key::<PartOf>(&world)?,
    );
    let mut batch = CreationBatch::new(world.types());
    let parts = batch.section(&[position])?;
    let wholes = batch.section(&[stable])?;
    batch
        .column(parts, position)?
        .push_reflected(&Position::default())?;
    batch.column(wholes, stable)?.push_reflected(&held)?;
    batch.link(part_of, (parts, 0), (wholes, 0), &PartOf)?;
    batch.group(&[(parts, 0, 1), (wholes, 0, 1)])?;
    let calls = apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    assert_eq!(calls[0].identities_refused, 1);
    assert_eq!(calls[0].links_refused, 1);
    assert_eq!(world.status()?.links, 0);
    Ok(())
}

#[test]
fn a_service_group_past_the_clock_is_counted() -> Outcome {
    // A step of a nanosecond: the first group is past the budget alone.
    let mut one_nanosecond = rules(16_384);
    one_nanosecond.facts.step_nanos = 1;
    let (mut world, _) = counted(&one_nanosecond)?;
    let position = type_key::<Position>(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[position])?;
    for _ in 0..1000 {
        batch
            .column(section, position)?
            .push_reflected(&Position::default())?;
    }
    batch.group(&[(section, 0, 1000)])?;
    let progress = world.apply_creation_batch(
        &mut batch,
        BatchOrigin::Service {
            owner: ModuleName("scene"),
        },
    )?;
    assert_eq!(progress.oversized_groups, 1);
    assert_eq!(world.status()?.oversized_groups, 1);
    Ok(())
}

#[test]
fn extract_moves_closes_by_destroy_source_and_counts_what_it_leaves() -> Outcome {
    let (mut from, _) = counted(&rules(16_384))?;
    let whole = from.create_now(&mut Bundle {
        velocity: Some(Velocity { x: 4.0 }),
        mood: Some(Mood { level: 2.0 }),
        identity: Some(StableIdentity(StableId::from_parts(8, 0))),
        ..Bundle::at(1.0)
    })?;
    let part = from.create_now(&mut Bundle {
        identity: Some(StableIdentity(StableId::from_parts(8, 1))),
        ..Bundle::at(2.0)
    })?;
    let watcher = from.create_now(&mut Bundle::at(3.0))?;
    from.relate_now(type_key::<PartOf>(&from)?, part, whole, &PartOf)?;
    from.relate_now(type_key::<Remembers>(&from)?, watcher, whole, &Remembers)?;
    let (notices, observer) = crate::batch::Seen::new();
    from.add_structure_observer(observer);
    let (mut to, _) = counted(&rules(16_384))?;
    let mut batch = CreationBatch::new(to.types());
    // The whole alone, without following `PartOf`: its part goes with it all the same.
    let report = from.extract(
        &ExtractSelection::entities(&[whole], &[]),
        ExtractMode::Move,
        &mut batch,
    )?;
    assert_eq!(report.entities, 2);
    assert_eq!(report.closed_by_destroy_source, 1);
    // The link of the watcher, left behind.
    assert_eq!(report.incoming_links_dropped, 1);
    assert!(from.contains(watcher) && !from.contains(part));
    // One notice for the whole passage.
    let seen: Vec<AppliedFrom> = notices.applied().iter().map(|(from, _)| *from).collect();
    assert_eq!(seen, [AppliedFrom::Immediate]);
    apply_all(&mut to, &mut batch, BatchOrigin::World)?;
    // The values travel, the column ones and the keyed ones.
    let arrived = to.find_stable(StableId::from_parts(8, 0)).ok_or("whole")?;
    assert_eq!(reflected::<Velocity>(&to, arrived)?, Velocity { x: 4.0 });
    assert_eq!(reflected::<Mood>(&to, arrived)?, Mood { level: 2.0 });
    assert!(to.find_stable(StableId::from_parts(8, 1)).is_some());
    assert_eq!(to.status()?.links, 1);
    Ok(())
}

#[test]
fn a_batch_applied_once_takes_nothing_more() -> Outcome {
    let (mut world, _) = counted(&rules(2))?;
    let position = type_key::<Position>(&world)?;
    // A section of another batch, past the sections of this one.
    let mut other = CreationBatch::new(world.types());
    other.section(&[position])?;
    let foreign = other.section(&[position])?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[position])?;
    assert_eq!(
        batch.local_reference(foreign, 0).err(),
        Some(EcsError::NoSuchRow)
    );
    for at in 0..4_u16 {
        batch.column(section, position)?.push_reflected(&Position {
            x: f32::from(at),
            y: 0.0,
        })?;
    }
    batch.group(&[(section, 0, 2)])?;
    batch.group(&[(section, 2, 2)])?;
    // A first call, cut after one group: the batch is checked and fixed.
    let first = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert!(!first.done());
    // Nothing is added after: refused, the batch goes on as it was.
    assert_eq!(batch.section(&[position]).err(), Some(EcsError::Busy));
    assert_eq!(batch.group(&[(section, 0, 1)]).err(), Some(EcsError::Busy));
    assert_eq!(batch.rows(section, 9).err(), Some(EcsError::Busy));
    assert_eq!(
        batch.local_reference(section, 0).err(),
        Some(EcsError::Busy)
    );
    assert_eq!(batch.column(section, position).err(), Some(EcsError::Busy));
    let part_of = type_key::<PartOf>(&world)?;
    assert_eq!(
        batch
            .link(part_of, (section, 0), (section, 1), &PartOf)
            .err(),
        Some(EcsError::Busy)
    );
    assert_eq!(
        batch
            .use_reserved(section, &[EntityHandle::DANGLING; 4])
            .err(),
        Some(EcsError::Busy)
    );
    apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    assert_eq!(world.status()?.entities, 4);
    Ok(())
}

/// A value without a starting value: the reflection cannot make one, so only a move takes it
/// from one world to another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, t3dd_reflect::Reflect)]
#[reflect(name = "seal.sealed")]
pub struct Sealed {
    pub owner: EntityHandle,
}

impl t3dd_ecs::Component for Sealed {
    const DECL: &'static t3dd_ecs::ComponentDecl =
        &t3dd_ecs::ComponentDecl::of_cloneable::<Sealed>();
}

/// The module `seal`.
static SEAL_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "seal",
    components: &[<Sealed as t3dd_ecs::Component>::DECL],
};

#[test]
fn extract_moves_a_value_the_reflection_cannot_make() -> Outcome {
    let types = crate::support::types_of(&[&crate::support::GAME_TYPES, &SEAL_TYPES])?;
    let mut from = World::new(&types, &rules(16_384))?;
    let entity = from.create_now(&mut Bundle::at(1.0))?;
    from.insert_now(entity, Sealed { owner: entity })?;
    // And a marker, which has no value in the world: its row takes its starting value.
    from.insert_now(entity, crate::support::Frozen)?;
    // A copy goes through the reflection: refused for this value.
    let mut copy = CreationBatch::new(from.types());
    let copied = from.extract(
        &ExtractSelection::entities(&[entity], &[]),
        ExtractMode::Copy,
        &mut copy,
    );
    assert_eq!(
        copied.err(),
        Some(EcsError::Reflect(t3dd_reflect::ReflectError::TypeMismatch))
    );
    // A move takes the value itself, never a copy: it arrives, its reference made local.
    let (mut to, census, _) = crate::apply::deferred_world_with(&types, &rules(16_384), 0, 1)?;
    let mut batch = CreationBatch::new(to.types());
    from.extract(
        &ExtractSelection::entities(&[entity], &[]),
        ExtractMode::Move,
        &mut batch,
    )?;
    assert!(!from.contains(entity));
    apply_all(&mut to, &mut batch, BatchOrigin::World)?;
    let arrived = *census.live().first().ok_or("arrived")?;
    assert_eq!(reflected::<Sealed>(&to, arrived)?.owner, arrived);
    assert!(to.has(arrived, type_key::<crate::support::Frozen>(&to)?)?);
    Ok(())
}

#[test]
fn a_row_whose_handle_is_no_longer_reserved_is_refused_and_counted() -> Outcome {
    let (mut world, census) = counted(&rules(16_384))?;
    let position = type_key::<Position>(&world)?;
    let mut handles = [EntityHandle::DANGLING; 3];
    world.reserve_entities(&mut handles)?;
    // The caller gives the second one back before the batch is applied.
    assert_eq!(world.cancel_reserved(&handles[1..2])?, 1);
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[position])?;
    for at in 0..3_u16 {
        batch.column(section, position)?.push_reflected(&Position {
            x: f32::from(at),
            y: 0.0,
        })?;
    }
    batch.use_reserved(section, &handles)?;
    batch.group(&[(section, 0, 3)])?;
    let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    // The row of the handle given back refused, counted; the batch done, the others made.
    assert!(progress.done());
    assert_eq!((progress.rows_applied, progress.handles_refused), (3, 1));
    assert_eq!(census.live(), [handles[0], handles[2]]);
    assert_eq!(reflected::<Position>(&world, handles[2])?.x, 2.0);
    Ok(())
}
