//! The kinds of components the programs of tests of the passages of a row share (`arrival_at_once`,
//! `creation_batch_reused`, `l7d_spatial`), of the module `kinds`: written once, each program
//! declaring the ones it uses in its own set.

use t3dd_ecs::Component;
use t3dd_reflect::Reflect;

/// A count: every entity of the tests has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "kinds.count")]
pub struct Count(pub u32);

/// A mark the tests give an entity: the companion of a spot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "kinds.mark")]
pub struct Mark(pub u16);

/// A tally the tests give an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "kinds.tally")]
pub struct Tally(pub u64);

/// A spot: given with its companion, `Mark`, when the entity has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "kinds.spot")]
#[component(companion = Mark)]
pub struct Spot(pub u32);

/// A note kept by entity: it moves no row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "kinds.note")]
#[component(storage = "keyed")]
pub struct Note(pub u8);

/// What an entity follows: a link, one target, removed with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "kinds.follows")]
#[component(relation(targets = "one", on_target_destroyed = "remove"))]
pub struct Follows;
