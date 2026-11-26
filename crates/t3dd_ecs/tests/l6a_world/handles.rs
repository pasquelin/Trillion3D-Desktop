//! A row written by its handle (`Query::get_mut`), and the keyed types read by a query
//! (docs/design/ecs.md §3.7, amendment 20 point 19): by handle as `&T`, row by row as
//! `Option<&T>`; never written by a query, never walked by runs.

use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, OnTargetDestroyed, RelationDecl,
    RelationTargets, Storage, TestWorld, World, component_set,
};
use t3dd_reflect::Reflect;

use crate::support::{Mark, Outcome, Position, Speed, flock, rules};

/// Opens a step of one node after the boundary; its versions.
fn open(world: &mut World) -> Result<VersionRange, EcsError> {
    let start = world.version().0 + 1;
    let step = VersionRange {
        start: WorldVersion(start),
        end: WorldVersion(start + 1),
    };
    world.open_step(step)?;
    Ok(step)
}

/// Closes the step `step`.
fn close(world: &mut World, step: VersionRange) {
    let mut ran = t3dd_ecs::change::NodeSet::with_capacity(1);
    ran.insert(t3dd_tasks::NodeRank(0));
    world.written_in(step, &ran);
}

#[test]
fn get_mut_writes_one_row_by_its_handle() -> Outcome {
    let mut world = flock(10)?;
    let mut handles = Vec::new();
    let mut all = QueryState::<&Position>::new(world.types())?;
    let mut seen = Vec::new();
    world
        .query(&mut all, WorldVersion(0))?
        .for_each_chunk(|view| seen.extend_from_slice(view.entities()))?;
    handles.extend(seen.iter().copied().take(3));
    let key = world
        .types()
        .key_of::<Position>()
        .ok_or(EcsError::UnknownType)?;
    let before = world.type_version(key)?;
    let step = open(&mut world)?;
    let target = *handles.get(1).ok_or("an entity")?;
    let mut writer = QueryState::<(&mut Position, &Speed)>::new(world.types())?;
    let moved =
        world
            .query(&mut writer, WorldVersion(0))?
            .get_mut(target, |(mut position, speed)| {
                position.x += speed.x;
                position.x
            })?;
    close(&mut world, step);
    // The version of the type raised once, at the version of the node.
    assert_eq!(world.type_version(key)?, step.start);
    assert!(world.type_version(key)? > before);
    // Only that row reads changed since before the step (a type marked by chunk shows its
    // chunk: every row of the chunk of the target).
    let mut changed = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let mut read = Vec::new();
    world
        .query(&mut changed, before)?
        .for_each(|position| read.push(position.x))?;
    assert!(read.contains(&moved));
    // A handle the query does not match, or a stale one, is refused.
    let mut speeds_only =
        QueryState::<&mut Speed, t3dd_ecs::query::Without<Position>>::new(world.types())?;
    let refused = world
        .query(&mut speeds_only, WorldVersion(0))?
        .get_mut(target, |_| ());
    assert_eq!(refused.err(), Some(EcsError::NoComponent));
    Ok(())
}

#[test]
fn keyed_types_are_read_by_handle_and_row_by_row() -> Outcome {
    let mut world = flock(6)?;
    let mut all = QueryState::<&Position>::new(world.types())?;
    let mut seen = Vec::new();
    world
        .query(&mut all, WorldVersion(0))?
        .for_each_chunk(|view| seen.extend_from_slice(view.entities()))?;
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
    assert_eq!(marks.len(), seen.len());
    assert_eq!(marks.iter().filter(|mark| mark.is_some()).count(), 3);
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
fn get_mut_finds_a_keyed_type_by_its_entity() -> Outcome {
    let mut world = flock(2)?;
    let seen = entities(&mut world)?;
    let marked = *seen.first().ok_or("an entity")?;
    let plain = *seen.get(1).ok_or("an entity")?;
    world.insert_now(marked, Mark(7))?;
    let step = open(&mut world)?;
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
    close(&mut world, step);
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
struct Bound {
    strength: u8,
}

impl Component for Bound {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Bound>()
        .with_storage(Storage::Keyed)
        .with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::Remove,
            ordered: false,
        });
}

static LINKS: ComponentSet = component_set!(links: Bound);

#[test]
fn a_link_is_refused_by_a_query() -> Outcome {
    let world = TestWorld::new(&[&LINKS], &[], &rules())?;
    assert_eq!(Bound::default().strength, 0);
    assert!(matches!(
        QueryState::<&Bound>::new(world.types()),
        Err(EcsError::QueryRefused {
            ty: "links.bound",
            ..
        })
    ));
    Ok(())
}
