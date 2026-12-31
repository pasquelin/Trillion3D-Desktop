//! A row written by its handle (`Query::get_mut`), and the keyed types read by a query
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7, `011-api-publique.md` precision 20 point 19): by handle as `&T`, row by row as
//! `Option<&T>`; never written by a query, never walked by runs.

use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{QueryState, RowsChanged, Without};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, OnTargetDestroyed, RelationDecl,
    RelationTargets, Storage, TestWorld, World, component_set,
};
use t3dd_reflect::Reflect;

use crate::support::{
    Health, Mark, Position, Speed, close_step, flock, open_step, page_rules, populate,
};

/// The entities the flock holds, in the order of the walk.
fn entities(world: &mut World) -> Result<Vec<t3dd_ecs::EntityHandle>, EcsError> {
    let mut all = QueryState::<&Position>::new(world.types())?;
    let mut seen = Vec::new();
    world
        .query(&mut all, WorldVersion(0))?
        .for_each_chunk(|view| seen.extend_from_slice(view.entities()))?;
    Ok(seen)
}

#[test]
fn get_mut_writes_one_row_by_its_handle() -> Outcome {
    let mut world = flock(10)?;
    let seen = entities(&mut world)?;
    let key = world
        .types()
        .key_of::<Position>()
        .ok_or(EcsError::UnknownType)?;
    let before = world.type_version(key)?;
    let step = open_step(&mut world)?;
    let target = *seen.get(1).ok_or("an entity")?;
    let mut writer = QueryState::<(&mut Position, &Speed)>::new(world.types())?;
    let moved =
        world
            .query(&mut writer, WorldVersion(0))?
            .get_mut(target, |(mut position, speed)| {
                position.x += speed.x;
                position.x
            })?;
    close_step(&mut world, step);
    // The version of the type raised once, at the version of the node.
    assert_eq!(world.type_version(key)?, step.start);
    assert!(world.type_version(key)? > before);
    // The row reads changed since before the step, with the value written (a type marked by
    // chunk shows its whole chunk; one marked by row, only that row: the test below).
    let mut changed = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let mut read = Vec::new();
    world
        .query(&mut changed, before)?
        .for_each(|position| read.push(position.x))?;
    assert!(read.contains(&moved));
    // A handle the query does not match is refused.
    let mut speeds_only = QueryState::<&mut Speed, Without<Position>>::new(world.types())?;
    let refused = world
        .query(&mut speeds_only, WorldVersion(0))?
        .get_mut(target, |_| ());
    assert_eq!(refused.err(), Some(EcsError::NoComponent));
    // So is the handle of an entity destroyed, its place given to another since.
    world.destroy_now(target)?;
    populate(&mut world, 1)?;
    let stale = world
        .query(&mut writer, WorldVersion(0))?
        .get_mut(target, |_| ());
    assert_eq!(stale.err(), Some(EcsError::Stale));
    Ok(())
}

#[test]
fn get_mut_marks_only_its_row() -> Outcome {
    let mut world = flock(10)?;
    let seen = entities(&mut world)?;
    for &entity in &seen {
        world.insert_now(entity, Health(1))?;
    }
    // A step played first: a first read sees every row born at version 0 (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md
    // §3.7); the read below starts at its boundary.
    let born = open_step(&mut world)?;
    close_step(&mut world, born);
    let before = world.version();
    let step = open_step(&mut world)?;
    let target = *seen.get(3).ok_or("an entity")?;
    let mut writer = QueryState::<&mut Health>::new(world.types())?;
    world
        .query(&mut writer, WorldVersion(0))?
        .get_mut(target, |mut health| health.0 = 5)?;
    close_step(&mut world, step);
    // A type marked row by row: only that row reads changed, with its value.
    let mut changed = QueryState::<&Health, RowsChanged<Health>>::new(world.types())?;
    let mut read = Vec::new();
    world
        .query(&mut changed, before)?
        .for_each(|health| read.push(health.0))?;
    assert_eq!(read, [5]);
    Ok(())
}

#[test]
fn keyed_types_are_read_by_handle_and_row_by_row() -> Outcome {
    let mut world = flock(6)?;
    let seen = entities(&mut world)?;
    // Every other entity gets a mark.
    for (at, &entity) in seen.iter().enumerate().filter(|(at, _)| at % 2 == 0) {
        world.insert_now(entity, Mark(u32::try_from(at)?))?;
    }
    // Row by row, `Option<&T>`: the mark of each row found by its entity.
    let mut optional = QueryState::<(&Position, Option<&Mark>)>::new(world.types())?;
    let mut marks = Vec::new();
    world
        .query(&mut optional, WorldVersion(0))?
        .for_each(|(_, mark)| marks.push(mark.map(|mark| mark.0)))?;
    // Each row finds its own entity's mark, or none.
    assert_eq!(marks, [Some(0), None, Some(2), None, Some(4), None]);
    // By handle, `&T`: the value, or `NoComponent` for an entity without it.
    let mut by_handle = QueryState::<(&Position, &Mark)>::new(world.types())?;
    let query = world.query(&mut by_handle, WorldVersion(0))?;
    let first = *seen.first().ok_or("an entity")?;
    let second = *seen.get(1).ok_or("an entity")?;
    assert_eq!(query.get(first)?.1.0, 0);
    assert_eq!(query.get(second).err(), Some(EcsError::NoComponent));
    drop(query);
    // Walked as `&T`, or by runs: refused, naming the type.
    let walked = world
        .query(&mut by_handle, WorldVersion(0))?
        .for_each(|_| ());
    assert!(matches!(
        walked,
        Err(EcsError::QueryRefused {
            ty: "flock.mark",
            ..
        })
    ));
    let by_runs = world
        .query(&mut optional, WorldVersion(0))?
        .for_each_chunk(|_| ());
    assert!(matches!(by_runs, Err(EcsError::QueryRefused { .. })));
    // Written by a query: refused when it is built.
    assert!(matches!(
        QueryState::<&mut Mark>::new(world.types()),
        Err(EcsError::QueryRefused {
            ty: "flock.mark",
            ..
        })
    ));
    Ok(())
}

#[test]
fn get_mut_finds_a_keyed_type_by_its_entity() -> Outcome {
    let mut world = flock(2)?;
    let seen = entities(&mut world)?;
    let marked = *seen.first().ok_or("an entity")?;
    let plain = *seen.get(1).ok_or("an entity")?;
    world.insert_now(marked, Mark(7))?;
    let step = open_step(&mut world)?;
    let mut writer = QueryState::<(&mut Position, &Mark)>::new(world.types())?;
    let mut query = world.query(&mut writer, WorldVersion(0))?;
    // The keyed value found by the entity, as `get` finds it.
    let read = query.get_mut(marked, |(mut position, mark)| {
        position.y = 100.0;
        mark.0
    })?;
    assert_eq!(read, 7);
    // An entity without it: `NoComponent`.
    assert_eq!(
        query.get_mut(plain, |_| ()).err(),
        Some(EcsError::NoComponent)
    );
    drop(query);
    close_step(&mut world, step);
    Ok(())
}

#[test]
fn a_keyed_type_alone_is_read_by_handle_or_as_an_option() -> Outcome {
    let mut world = flock(4)?;
    let seen = entities(&mut world)?;
    let marked = *seen.first().ok_or("an entity")?;
    let plain = *seen.get(1).ok_or("an entity")?;
    world.insert_now(marked, Mark(9))?;
    // `&T` alone: built, read by handle, walked by neither `for_each` nor runs.
    let mut by_handle = QueryState::<&Mark>::new(world.types())?;
    let query = world.query(&mut by_handle, WorldVersion(0))?;
    assert_eq!(query.get(marked)?.0, 9);
    assert_eq!(query.get(plain).err(), Some(EcsError::NoComponent));
    drop(query);
    let walked = world
        .query(&mut by_handle, WorldVersion(0))?
        .for_each(|_| ());
    assert!(matches!(walked, Err(EcsError::QueryRefused { .. })));
    let by_runs = world
        .query(&mut by_handle, WorldVersion(0))?
        .for_each_chunk(|_| ());
    assert!(matches!(by_runs, Err(EcsError::QueryRefused { .. })));
    // `Option<&T>` alone: walked, each row with its own mark or none.
    let mut optional = QueryState::<Option<&Mark>>::new(world.types())?;
    let mut marks = Vec::new();
    world
        .query(&mut optional, WorldVersion(0))?
        .for_each(|mark| marks.push(mark.map(|mark| mark.0)))?;
    assert_eq!(marks, [Some(9), None, None, None]);
    Ok(())
}

#[test]
fn rows_by_handle_and_keyed_reads_allocate_nothing() -> Outcome {
    // The three paths of a frame, in steady state: a row written by its handle
    // (`Query::get_mut`), a keyed type read by handle, and as `Option<&T>` in `for_each`.
    let mut world = flock(64)?;
    let seen = entities(&mut world)?;
    let marked: Vec<_> = seen.iter().copied().step_by(2).collect();
    for (at, &entity) in marked.iter().enumerate() {
        world.insert_now(entity, Mark(u32::try_from(at)?))?;
    }
    let mut writer = QueryState::<(&mut Position, &Speed)>::new(world.types())?;
    let mut by_handle = QueryState::<(&Position, &Mark)>::new(world.types())?;
    let mut optional = QueryState::<(&Position, Option<&Mark>)>::new(world.types())?;
    let mut frame = |world: &mut World| -> Result<u64, EcsError> {
        let mut seen_rows = 0_u64;
        {
            let mut query = world.query(&mut writer, WorldVersion(0))?;
            for &entity in &seen {
                query.get_mut(entity, |(mut position, speed)| position.x += speed.x)?;
                seen_rows += 1;
            }
        }
        {
            let query = world.query(&mut by_handle, WorldVersion(0))?;
            for &entity in &marked {
                seen_rows += u64::from(query.get(entity)?.1.0);
            }
        }
        world
            .query(&mut optional, WorldVersion(0))?
            .for_each(|(_, mark)| seen_rows += u64::from(mark.is_some()))?;
        Ok(seen_rows)
    };
    for _ in 0..4 {
        let step = open_step(&mut world)?;
        frame(&mut world)?;
        close_step(&mut world, step);
    }
    let step = open_step(&mut world)?;
    let mut outcome = Ok(0);
    let allocations = allocations_of!(|| outcome = frame(&mut world));
    close_step(&mut world, step);
    // 64 rows written, the marks 0 to 31 read by handle, 32 rows marked walked.
    assert_eq!(outcome?, 64 + (0..32).sum::<u64>() + 32);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn changes_of_a_keyed_type_are_refused() -> Outcome {
    let mut world = flock(2)?;
    let mut optional = QueryState::<(&Position, Option<&Mark>)>::new(world.types())?;
    // A change of a keyed value is not in the marks of the chunks: refused, never lost.
    let walked = world
        .query(&mut optional, WorldVersion(0))?
        .for_each_changed(WorldVersion(0), |_| ());
    assert!(matches!(
        walked,
        Err(EcsError::QueryRefused {
            ty: "flock.mark",
            ..
        })
    ));
    Ok(())
}

/// A link declared by hand as kept by entity: no keyed store is made for a link.
#[derive(Clone, Copy, Debug, Default, Reflect)]
#[reflect(name = "links.bound")]
struct Bound;

impl Component for Bound {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Bound>()
        .with_storage(Storage::Keyed)
        .with_relation(RelationDecl::unordered(
            RelationTargets::Many,
            OnTargetDestroyed::Remove,
        ));
}

static LINKS: ComponentSet = component_set!(links: Bound);

#[test]
fn a_link_is_refused_by_a_query() -> Outcome {
    let world = TestWorld::new(&[&LINKS], &[], &page_rules())?;
    assert!(matches!(
        QueryState::<&Bound>::new(world.types()),
        Err(EcsError::QueryRefused {
            ty: "links.bound",
            ..
        })
    ));
    Ok(())
}
