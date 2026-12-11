//! Where an object lies: a component of the tests of the format, of the migration and of the
//! compositions, written once. `compose.rs`, which does not take `common`, takes it by its path
//! (`#[path = "common/placement.rs"] mod placement;`); the other test files through
//! `common::types`.

use t3dd_ecs::{Component, ComponentDecl, Role};

/// Where an object lies.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.placement")]
pub struct Placement {
    pub position: [f64; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Component for Placement {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Placement>().with_role(Role::Authored);
}
