//! The passage of entities from one world to another (docs/design/ecs.md §3.19): taken out by
//! `World::extract` under the form a loading takes in, applied by the world of arrival as a
//! creation batch; the identities kept, the references inside the selection replaced, those to
//! the outside made dangling and counted, the types the world of arrival lacks named.

use t3dd_base::StableId;
use t3dd_ecs::{
    BatchOrigin, Component, ComponentDecl, ComponentSet, CreationBatch, EcsError, EntityHandle,
    ExtractMode, ExtractSelection, FingerprintForm, FrozenTypes, StableIdentity, TypeRegistry,
    World,
};

use crate::support::{
    Aims, Bundle, ChildOf, Health, Heavy, Holds, Mood, Outcome, PartOf, Position, Remembers,
    Velocity, key, read, rules,
};

/// A type of another module, declared before the module `game`: every key of the world of
/// arrival differs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "other.tag")]
pub struct Tag(pub u32);

impl Component for Tag {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Tag>();
}

/// The module `other`.
static OTHER_TYPES: ComponentSet = ComponentSet {
    module: "other",
    components: &[Tag::DECL],
};

/// The module `game` without the mood and without the link `Remembers`.
static GAME_WITHOUT_MOOD: ComponentSet = ComponentSet {
    module: "game",
    components: &[
        Position::DECL,
        Velocity::DECL,
        Health::DECL,
        crate::support::Frozen::DECL,
        crate::support::Cell::DECL,
        Aims::DECL,
        Heavy::DECL,
        Holds::DECL,
        PartOf::DECL,
        ChildOf::DECL,
    ],
};

/// The types of the modules `sets`, in that order.
fn types_of(sets: &[&'static ComponentSet]) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    for set in sets {
        registry.declare(set);
    }
    registry.freeze()
}

/// A world of the modules `sets`.
fn world_of(sets: &[&'static ComponentSet]) -> Result<World, EcsError> {
    World::new(&types_of(sets)?, &rules(4096))
}

/// A tree of `parts` parts of a whole, each aiming at the next, identities given; and an
/// entity outside it, which the first part aims at.
fn tree(
    world: &mut World,
    parts: u16,
) -> Result<(EntityHandle, Vec<EntityHandle>, EntityHandle), Box<dyn std::error::Error>> {
    let outside = world.create_now(&mut Bundle::at(-1.0))?;
    let whole = world.create_now(&mut Bundle {
        identity: Some(StableIdentity(StableId::from_parts(3, 0))),
        ..Bundle::at(0.0)
    })?;
    let mut made = Vec::new();
    for at in 0..parts {
        let part = world.create_now(&mut Bundle {
            identity: Some(StableIdentity(StableId::from_parts(3, u64::from(at) + 1))),
            mood: (at % 2 == 0).then_some(Mood { level: 1.0 }),
            velocity: Some(Velocity { x: f32::from(at) }),
            ..Bundle::at(f32::from(at))
        })?;
        world.relate_now(key::<PartOf>(world)?, part, whole, &PartOf)?;
        made.push(part);
    }
    for pair in made.windows(2) {
        if let [part, next] = pair {
            world.insert_now(*part, Aims { target: *next })?;
        }
    }
    if let Some(&last) = made.last() {
        world.insert_now(last, Aims { target: whole })?;
    }
    if let Some(&first) = made.first() {
        world.relate_now(key::<Holds>(world)?, first, outside, &Holds)?;
    }
    Ok((whole, made, outside))
}

/// Applies `batch` to `world` until it is done.
fn apply(world: &mut World, batch: &mut CreationBatch) -> Result<(), EcsError> {
    while !world
        .apply_creation_batch(batch, BatchOrigin::World)?
        .done()
    {}
    Ok(())
}

#[test]
fn extract_apply_roundtrip() -> Outcome {
    let mut from = world_of(&[&crate::support::GAME_TYPES])?;
    let (whole, parts, outside) = tree(&mut from, 6)?;
    let part_of = key::<PartOf>(&from)?;
    // Only the parts' identities and their authored content, before.
    let before = from.fingerprint(FingerprintForm::Content)?;
    let mut to = world_of(&[&OTHER_TYPES, &crate::support::GAME_TYPES])?;
    let mut batch = CreationBatch::new(to.types());
    // The whole and its subtree (the sources of its links `PartOf`).
    let report = from.extract(
        &ExtractSelection::entities(&[whole], &[part_of]),
        ExtractMode::Move,
        &mut batch,
    )?;
    assert_eq!(report.entities, 7);
    assert_eq!(report.types_absent, 0);
    // The link of the first part to the outside: dropped and counted.
    assert_eq!(report.dangling_refs, 1);
    // They left: only the outside stays.
    assert!(!from.contains(whole) && parts.iter().all(|part| !from.contains(*part)));
    assert!(from.contains(outside));
    assert_eq!(from.status()?.entities, 1);
    apply(&mut to, &mut batch)?;
    assert_eq!(to.status()?.entities, 7);
    // The same content, by the identities, in a world whose keys all differ.
    assert_eq!(to.fingerprint(FingerprintForm::Content)?, before);
    // The identities kept; the references replaced by the handles of the world of arrival.
    let arrived_whole = to.find_stable(StableId::from_parts(3, 0)).ok_or("whole")?;
    let mut previous = None;
    for at in (1..=6).rev() {
        let part = to.find_stable(StableId::from_parts(3, at)).ok_or("part")?;
        let aims = read::<Aims>(&to, part)?;
        assert_eq!(aims.target, previous.unwrap_or(arrived_whole));
        previous = Some(part);
    }
    let mut sources = 0;
    to.for_each_source(key::<PartOf>(&to)?, arrived_whole, &mut |_, _| sources += 1)?;
    assert_eq!(sources, 6);
    Ok(())
}

#[test]
fn extract_dangling_counted() -> Outcome {
    let mut from = world_of(&[&crate::support::GAME_TYPES])?;
    let (_, parts, _) = tree(&mut from, 4)?;
    let mut batch = CreationBatch::new(from.types());
    // The second part alone, copied: its aims to the third, outside the selection, dangle.
    let report = from.extract(
        &ExtractSelection::entities(&parts[1..2], &[]),
        ExtractMode::Copy,
        &mut batch,
    )?;
    assert_eq!(report.entities, 1);
    // Its aims and its link to the whole.
    assert_eq!(report.dangling_refs, 2);
    // Copied: still there.
    assert!(from.contains(parts[1]));
    let mut to = world_of(&[&crate::support::GAME_TYPES])?;
    apply(&mut to, &mut batch)?;
    let arrived = to.find_stable(StableId::from_parts(3, 2)).ok_or("part")?;
    assert_eq!(read::<Aims>(&to, arrived)?.target, EntityHandle::DANGLING);
    assert_eq!(to.status()?.links, 0);
    // The same identity again: refused by the world of arrival, counted.
    let mut again = CreationBatch::new(to.types());
    from.extract(
        &ExtractSelection::entities(&parts[1..2], &[]),
        ExtractMode::Copy,
        &mut again,
    )?;
    let progress = to.apply_creation_batch(&mut again, BatchOrigin::World)?;
    assert_eq!(progress.identities_refused, 1);
    assert_eq!(to.status()?.entities, 1);
    Ok(())
}

#[test]
fn extract_absent_type_reported() -> Outcome {
    let mut from = world_of(&[&crate::support::GAME_TYPES])?;
    let (whole, _, _) = tree(&mut from, 4)?;
    let rememberer = from.create_now(&mut Bundle::at(5.0))?;
    from.relate_now(key::<Remembers>(&from)?, rememberer, whole, &Remembers)?;
    let mut to = world_of(&[&GAME_WITHOUT_MOOD])?;
    let mut batch = CreationBatch::new(to.types());
    let part_of = key::<PartOf>(&from)?;
    let report = from.extract(
        &ExtractSelection::entities(&[whole, rememberer], &[part_of]),
        ExtractMode::Move,
        &mut batch,
    )?;
    // The mood and the link `Remembers`, named; the rest arrives.
    assert_eq!(report.types_absent, 2);
    let mut absent = batch.types_absent().to_vec();
    absent.sort_unstable();
    assert_eq!(absent, ["game.mood", "game.remembers"]);
    apply(&mut to, &mut batch)?;
    assert_eq!(to.status()?.entities, 6);
    assert_eq!(to.status()?.keyed_values, 0);
    // A batch that holds sections already is refused.
    assert_eq!(
        from.extract(
            &ExtractSelection::entities(&[], &[]),
            ExtractMode::Copy,
            &mut batch,
        )
        .err(),
        Some(EcsError::WrongType)
    );
    Ok(())
}
