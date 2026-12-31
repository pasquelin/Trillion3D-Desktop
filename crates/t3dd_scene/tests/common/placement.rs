//! Where an object lies: a component of the tests of the format, of the migration and of the
//! compositions, written once. Not a module of `common`: `types.rs` and `compose.rs` (which does
//! not take `common`) each take it by its path.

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
