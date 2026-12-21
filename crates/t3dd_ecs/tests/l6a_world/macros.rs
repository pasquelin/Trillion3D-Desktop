//! What the derivations and the attribute of the systems admit (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9,
//! amendment 24): a grouping of two lifetimes that holds a deferred writer or an outbox; a
//! system taken away by a `cfg`; functions whose names a hidden body would have made collide;
//! a raw name; a set of a module named by a keyword; `SameBits` derived on an enumeration of
//! fields and on a type with parameters.

use t3dd_base::test_support::Outcome;
use t3dd_base::{AssetId, StableId};
use t3dd_ecs::{
    AssetHandle, AssetRef, CellKey64, CellKey128, Component, ComponentSet, DeferredWriter,
    EcsError, EventOutbox, MachineId, ObjectLink, Query, ReflectedValues, SameBits, SystemNeeds,
    component_set, system,
};
use t3dd_reflect::Reflect;

use crate::support::{Health, LISTEN, Position, Tally, Wrapped, flock, rows_of};

/// A grouping that holds a writer of deferred changes: the task's lifetime, then the world's.
#[derive(SystemNeeds)]
pub struct Spawning<'w, 'x> {
    pub places: Query<'w, &'w Position>,
    pub writer: &'w mut DeferredWriter<'x>,
}

/// A grouping that holds an outbox.
#[derive(SystemNeeds)]
pub struct Telling<'w, 'x> {
    pub places: Query<'w, &'w Position>,
    pub outbox: EventOutbox<'w, 'x, Wrapped>,
}

/// Creates one entity with a health for each place.
#[system(module = "flock")]
fn spawn_each(mut spawning: Spawning<'_, '_>) -> Result<(), EcsError> {
    let writer = &mut *spawning.writer;
    spawning.places.for_each(|_| {
        writer.create(&mut ReflectedValues(&[(Health::DECL, &Health(1))]));
    })
}

/// Sends one event for each place.
#[system(module = "flock")]
fn tell_each(mut telling: Telling<'_, '_>) -> Result<(), EcsError> {
    let outbox = &mut telling.outbox;
    telling
        .places
        .for_each(|place| outbox.send(Wrapped { x: place.x }))
}

/// Never built: a `cfg` that is never true takes the function away before the macro runs,
/// and so its declaration.
#[system(module = "flock")]
#[cfg(any())]
fn never(_places: Query<'_, &Position>) {}

/// Two names a body named after the function would have made the same, beside a type of the
/// author of the name such a body would have taken.
#[system(module = "flock")]
fn move_1() {}

#[system(module = "flock")]
fn move1() {}

/// The author's own type: it only needs to exist beside the systems.
struct Move1System;

/// A raw name.
#[system(module = "flock", name = "flock.move_all")]
fn r#move() {}

/// A module named by a keyword.
static KEYWORD: ComponentSet = component_set!(match: Position);

#[test]
fn a_grouping_holds_a_writer_or_an_outbox() -> Outcome {
    let mut world = flock(3)?;
    world.run(&SPAWN_EACH)?;
    assert_eq!(rows_of::<Health>(&mut world)?, 3);
    world.run(&LISTEN)?;
    world.run(&TELL_EACH)?;
    world.run(&LISTEN)?;
    assert_eq!(world.resource::<Tally>()?.heard, 3);
    Ok(())
}

#[test]
fn names_a_body_would_take_are_free() {
    // Named so that the type of the author is used: the test is that it compiles.
    let _author = Move1System;
    assert_eq!(MOVE_1.name, "flock.move_1");
    assert_eq!(MOVE1.name, "flock.move1");
    assert_eq!(MOVE.name, "flock.move_all");
    assert_eq!(KEYWORD.module, "match");
}

/// A variant with named fields, one with fields by rank and one without data.
#[derive(Clone, Copy, Debug, SameBits)]
enum Reading {
    Span { low: f32, high: f32 },
    Level(f32, u8),
    Silent,
}

/// A type with a parameter, nested in a component.
#[derive(Clone, Copy, Debug, SameBits)]
struct MinMax<T> {
    min: T,
    max: T,
}

#[test]
fn same_bits_derived_on_variants_and_parameters() {
    let span = |low, high| Reading::Span { low, high };
    assert!(span(-0.0, 1.0).same_bits(&span(-0.0, 1.0)));
    assert!(!span(-0.0, 1.0).same_bits(&span(0.0, 1.0)));
    assert!(!span(1.0, 1.0).same_bits(&span(1.0, 2.0)));
    assert!(Reading::Level(1.0, 2).same_bits(&Reading::Level(1.0, 2)));
    assert!(!Reading::Level(1.0, 2).same_bits(&Reading::Level(1.0, 3)));
    assert!(!Reading::Level(1.0, 2).same_bits(&span(1.0, 2.0)));
    assert!(Reading::Silent.same_bits(&Reading::Silent));
    assert!(!Reading::Silent.same_bits(&Reading::Level(0.0, 0)));
    let nan = f32::from_bits(0x7FC0_0001);
    let bounds = MinMax { min: nan, max: 1.0 };
    assert!(bounds.same_bits(&MinMax { min: nan, max: 1.0 }));
    assert!(!bounds.same_bits(&MinMax {
        min: f32::from_bits(0x7FC0_0002),
        max: 1.0,
    }));
}

/// A component that holds the types of the socle a component may hold: it derives `Component`,
/// and so `SameBits`, field by field.
#[derive(Clone, Copy, Debug, Reflect, Component)]
#[reflect(name = "flock.door")]
struct Door {
    target: ObjectLink,
    owner: MachineId,
    asset: AssetRef,
    handle: AssetHandle,
    near: CellKey64,
    far: CellKey128,
}

#[test]
fn socle_types_compare_by_bits() -> Result<(), EcsError> {
    let near = CellKey64::new(1, 2, 3, 4)?;
    let other = CellKey64::new(1, 2, 3, 5)?;
    let door = Door {
        target: ObjectLink {
            document: StableId::from_bits(1),
            object: StableId::from_bits(2),
        },
        owner: MachineId(1),
        asset: AssetRef(AssetId::from_bits(3)),
        handle: AssetHandle::from_raw(t3dd_base::test_support::handle_at(4)),
        near,
        far: near.widen(),
    };
    assert!(door.same_bits(&door));
    // Each field of the socle compared: one of them changed, the door differs.
    let changed = [
        Door {
            target: ObjectLink {
                object: StableId::from_bits(9),
                ..door.target
            },
            ..door
        },
        Door {
            owner: MachineId(2),
            ..door
        },
        Door {
            asset: AssetRef(AssetId::from_bits(9)),
            ..door
        },
        Door {
            handle: AssetHandle::from_raw(t3dd_base::test_support::handle_at(9)),
            ..door
        },
        Door {
            near: other,
            ..door
        },
        Door {
            far: other.widen(),
            ..door
        },
    ];
    for (field, differing) in changed.iter().enumerate() {
        assert!(!door.same_bits(differing), "field {field}");
    }
    assert_eq!(<Door as Component>::DECL.desc.stable_name, "flock.door");
    Ok(())
}
