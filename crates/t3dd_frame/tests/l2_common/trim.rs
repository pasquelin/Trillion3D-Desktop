//! What the tests of the trim share, written once: entities of one store of columns, chunks
//! emptied for a trim to give back, and the account of the lanes the tests give the slots. Read
//! by the tests of integration (`l2_common`) and by the tests of the crate itself, which take
//! this file by its path: nothing of the crate is named here.

use t3dd_alloc::{MemoryAccount, TrimReport, TrimScope, declare_account};
use t3dd_ecs::{Component, ComponentSet, ReflectedValues, World, component_set};
use t3dd_reflect::Reflect;

/// A value the entities of the tests of the trim hold: one store of columns, which the nodes of
/// the trim of the stores empty.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "trim_test.weight")]
pub struct Weight {
    /// The value.
    pub value: u64,
}

/// The types of the tests of the trim.
pub static TRIM_TYPES: ComponentSet = component_set!(trim_test: Weight);

/// Makes `entities` entities of the component `value` gives for each, then destroys them all:
/// `world` keeps emptied chunks until it is trimmed.
pub fn leave_room<C: Component + Reflect>(
    world: &mut World,
    entities: u64,
    value: impl Fn(u64) -> C,
) {
    let mut made = Vec::new();
    for at in 0..entities {
        let component = value(at);
        match world.create_now(&mut ReflectedValues(&[(C::DECL, &component)])) {
            Ok(entity) => made.push(entity),
            Err(error) => panic!("an entity: {error}"),
        }
    }
    for entity in made {
        if let Err(error) = world.destroy_now(entity) {
            panic!("the destruction of an entity: {error}");
        }
    }
}

/// The account of the lanes the tests of the trim give the slots.
pub fn lanes_account() -> MemoryAccount {
    match declare_account("test.frame.trim_lanes") {
        Ok(account) => account,
        Err(error) => panic!("an account: {error:?}"),
    }
}

/// What `world` still gives back when the test trims it over `scope`, in bytes.
pub fn still_given_back(world: &mut World, scope: TrimScope) -> u64 {
    let mut report = TrimReport::new();
    if let Err(error) = world.trim(scope, &mut report) {
        panic!("the trim of the test: {error}");
    }
    report.total_bytes()
}
