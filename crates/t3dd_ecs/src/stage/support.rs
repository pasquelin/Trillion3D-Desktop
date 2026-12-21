//! What the code `t3dd_ecs_macros` writes reaches, and nothing else: hidden from the
//! documentation, for the expansion only.

use core::marker::PhantomData;

use t3dd_reflect::Reflected;

pub use t3dd_base::{SimInstant, is_dotted_name, is_name_segment};
pub use t3dd_profiling::cpu_zone;

use crate::registry::decl::ComponentDecl;
pub use crate::registry::frozen::ShapeRule;
use crate::registry::frozen::{UI_MODULE, shape_refusal};
use crate::resource::RollbackCopy;
use crate::stage::decl::SystemClasses;
pub use crate::stage::need::{NeedBuild, NeedPlan, RunCtx};
pub use crate::stage::node::{SystemBody, build_exclusive, build_system};

/// When the gate of a system, shut by cadences alone, reopens (`SystemNeed::reopens_at`):
/// the latest instant its shut parameters give, each given with whether its gate is open;
/// `None` when one shut parameter gives none, or none is shut. Read once, when the gate is
/// shut past a deadline; no allocation.
pub fn latest_reopening(params: &[(bool, Option<SimInstant>)]) -> Option<SimInstant> {
    params
        .iter()
        .filter(|(open, _)| !open)
        .try_fold(None, |latest: Option<SimInstant>, &(_, at)| {
            at.map(|at| Some(latest.map_or(at, |was| was.max(at))))
        })
        .flatten()
}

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

/// A type `predicted` is photographed by copies of its rows: it must be `Copy`, said in the
/// words of the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is a component `predicted` and must be `Copy`",
    note = "the photo of a step copies the rows of a type `predicted`: derive `Copy` on it, or do not predict it"
)]
pub trait PredictedCopy: Copy {}

impl<T: Copy> PredictedCopy for T {}

/// Asks `T` to be `PredictedCopy`: the bound the expansion writes for a component `predicted`.
pub const fn require_predicted<T: PredictedCopy>() {}

/// A resource `predicted` that is not `Copy` is copied into a reserve of the same capacity,
/// without allocation (`RollbackCopy`).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is a resource `predicted` and must be `Copy`, or `RollbackCopy`",
    note = "the photo of a step copies a resource `predicted`: derive `Copy` on it, or implement `RollbackCopy`, a copy of a fixed capacity that never allocates"
)]
pub trait PredictedResourceCopy {}

impl<T: RollbackCopy + Clone> PredictedResourceCopy for T {}

/// What checks that a resource `predicted` copies, in a function the expansion never calls:
/// the inherent method for a type `Copy`, found first; `RollbackCopied` otherwise (which the
/// expansion brings into scope), whose method asks `PredictedResourceCopy`, so that a resource
/// that is neither is refused with its message.
pub struct PredictedProbe<T>(pub PhantomData<T>);

impl<T: Copy> PredictedProbe<T> {
    /// A resource `Copy`.
    pub fn copies(&self) {}
}

impl<T: Copy + Send + Sync + 'static> PredictedProbe<T> {
    /// The copy of a resource `Copy` into the reserve of the photo (`ResourceCopy`): what the
    /// function the derivation passes to `ResourceDecl::predicted_with` calls.
    pub fn copy(
        &self,
        src: &dyn core::any::Any,
        dst: Option<&mut dyn core::any::Any>,
    ) -> Option<Box<dyn core::any::Any + Send + Sync>> {
        crate::resource::copy_of_copy::<T>(src, dst)
    }
}

/// The answer of `PredictedProbe` for a resource that is not `Copy`: it must be
/// `RollbackCopy`, asked by the method itself, so that the message of the world is the one
/// shown.
pub trait RollbackCopied<T> {
    /// The probe itself, by the trait: what the function the derivation passes calls first, so
    /// that the trait it brings into scope is read whatever the resource.
    fn probe(&self) -> &Self {
        self
    }

    /// A resource `RollbackCopy`.
    fn copies(&self)
    where
        T: PredictedResourceCopy,
    {
    }

    /// The copy of a resource `RollbackCopy` into the reserve of the photo: its reserve a clone
    /// of the same capacity, each copy after it `copy_into`.
    fn copy(
        &self,
        src: &dyn core::any::Any,
        dst: Option<&mut dyn core::any::Any>,
    ) -> Option<Box<dyn core::any::Any + Send + Sync>>
    where
        T: PredictedResourceCopy + RollbackCopy + Clone + Send + Sync + 'static,
    {
        crate::resource::copy_of_rollback_copy::<T>(src, dst)
    }
}

impl<T> RollbackCopied<T> for PredictedProbe<T> {}

/// Whether the stable name `name` belongs to the module of the interface (`UI_MODULE`): its
/// first segment, then a dot.
pub const fn in_ui_module(name: &str) -> bool {
    match name.as_bytes().split_at_checked(UI_MODULE.len()) {
        Some((module, [b'.', ..])) => t3dd_base::same_text(module, UI_MODULE.as_bytes()),
        _ => false,
    }
}

/// Whether the reflected type `T` is a type of the interface: its stable name in its module.
pub const fn declared_by_ui<T: Reflected>() -> bool {
    in_ui_module(T::TYPE_DESC.stable_name)
}

/// Refuses at compile time a type `decl` that a system of the classes `classes` says it
/// touches or that the entities it destroys carry, against the rule the building of the
/// system reads too (`SystemClasses::reach_refusal`): one source, one verdict.
pub const fn refuse_reach(classes: SystemClasses, decl: &ComponentDecl) {
    if let Some(rule) = classes.reach_refusal(decl) {
        panic!("{}", rule.reason());
    }
}

/// Refuses at compile time a declaration that breaks one of `rules`, the rules of shape whose
/// key the expansion places this assertion on (`ShapeRule`): the message is the freeze's,
/// one source for the two.
pub const fn refuse_shape(decl: &ComponentDecl, rules: &[ShapeRule]) {
    let Some(broken) = shape_refusal(decl) else {
        return;
    };
    let mut rest = rules;
    while let [rule, tail @ ..] = rest {
        if *rule as u8 == broken as u8 {
            panic!("{}", broken.reason());
        }
        rest = tail;
    }
}

/// Whether `text` is a name key (`NameKey`, `base.name_key_invalid` otherwise): the name of a
/// family of systems, checked by the engine's own rule.
pub const fn is_name_key(text: &str) -> bool {
    t3dd_base::NameKey::new(text).is_ok()
}
