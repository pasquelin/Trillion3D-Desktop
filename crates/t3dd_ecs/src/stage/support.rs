//! What the code `t3dd_ecs_macros` writes reaches, and nothing else: hidden from the
//! documentation, for the expansion only.

use core::marker::PhantomData;

use t3dd_reflect::Reflected;

pub use t3dd_base::is_name_segment;
pub use t3dd_profiling::cpu_zone;

use crate::registry::decl::ComponentDecl;
pub use crate::stage::need::{NeedBuild, NeedPlan, RunCtx};
pub use crate::stage::node::{SystemBody, build_exclusive, build_system};

/// A type `authored` copies its rows (the scene, a loading in bulk): it must be `Clone`, said
/// in the words of the world.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is a component `authored` and must be `Clone`",
    note = "the scene and the loadings in bulk copy the rows of a type `authored`: derive or implement `Clone` on it"
)]
pub trait AuthoredClone: Reflected + Clone {}

impl<T: Reflected + Clone> AuthoredClone for T {}

/// Whether `text` is a stable name: segments of the engine's grammar joined by dots, two at
/// least, the one rule of the reflection. The expansion asserts its names with it, in a
/// constant, so that the macros' own check, which places the message, never parts from it.
pub use t3dd_reflect::derive_support::is_stable_name;

/// Asks `T` to be `AuthoredClone`: the bound the expansion writes for a type `authored`, so
/// that the message above is the one shown.
pub const fn require_authored<T: AuthoredClone>() {}

/// The declaration a type starts from: one that copies its values when the type is `Clone`
/// (the inherent constant, found first), one that moves them otherwise (`MovedDecl`, which the
/// expansion brings into scope). Never built.
pub struct DeclProbe<T>(PhantomData<T>);

impl<T: Reflected + Clone> DeclProbe<T> {
    /// The declaration of a type that copies.
    pub const DECL: ComponentDecl = ComponentDecl::of_cloneable::<T>();
}

/// The answer of `DeclProbe` for a type that is not `Clone`: its values move.
pub trait MovedDecl<T: Reflected> {
    /// The declaration of a type that moves.
    const DECL: ComponentDecl = ComponentDecl::of::<T>();
}

impl<T: Reflected> MovedDecl<T> for DeclProbe<T> {}

/// The declaration of a type `authored`: it copies, and its type must be `Clone`.
pub struct AuthoredProbe<T>(PhantomData<T>);

impl<T: AuthoredClone> AuthoredProbe<T> {
    /// The declaration of a type `authored`.
    pub const DECL: ComponentDecl = ComponentDecl::of_cloneable::<T>();
}
