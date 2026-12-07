//! What the tests of this crate and of the crates that declare components share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): the frozen types of a list of modules, the key of a type, a step closed by one node,
//! a value given to a bundle.

use t3dd_tasks::NodeRank;

use crate::change::{NodeSet, VersionRange};
use crate::{
    BundleValue, BundleVisitor, Component, ComponentKey, ComponentSet, EcsError, FrozenTypes,
    TypeRegistry, World,
};

/// The types of the modules `sets`, declared in this order, frozen.
pub fn types_of(sets: &[&'static ComponentSet]) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    for set in sets {
        registry.declare(set);
    }
    registry.freeze()
}

/// The key of the type `T` in `world`: `UnknownType` when its freeze does not know it.
pub fn type_key<T: Component>(world: &World) -> Result<ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
}

/// Closes the step `step`, run by the node of rank 0 of the graph 0; whether the step's write
/// summary says it wrote.
pub fn close_step(world: &mut World, step: VersionRange) -> bool {
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    world.written_in(step, &ran)
}

/// Gives `visitor` the value of `value`, moved, when there is one.
pub fn give<T: Component>(visitor: &mut dyn BundleVisitor, value: &mut Option<T>) {
    if value.is_some() {
        visitor.component(T::DECL, BundleValue::Moved(value));
    }
}
