//! The derivations and the attribute of the world: `#[derive(Component)]`,
//! `#[derive(Resource)]`, `#[derive(Event)]`, `#[derive(SameBits)]`, `#[derive(SystemNeeds)]`,
//! `component_set!` and `#[system]`.
//!
//! Work package P1, lots L6a and L6b. Design: `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md` (§3.4, §3.6, §3.9,
//! §3.17.1, §3.18 to §3.22, §4; `011-api-publique.md` precisions 20 and 24).
//!
//! The expansion writes what a person would write by hand against `t3dd_ecs`, which
//! re-exports these macros: a crate that derives depends on `t3dd_ecs` alone (and on
//! `t3dd_reflect` for `#[derive(Reflect)]`, which a component, a resource and an event carry).
//! A type without parameter only: its declaration is one static value.
//!
//! The macros read the attributes, never the meaning of a signature: the accesses of a system
//! come from the trait `SystemNeed` of each parameter, when the system is built (§3.9). The
//! examples that must not compile are in the documentation of `t3dd_ecs::stage`.
//!
//! # `#[derive(Component)]`
//!
//! `#[component(storage = "dense" | "keyed", tracking = "rows" | "chunks", toggle, role =
//! "authored" | "runtime" | "derived", replicated, no_same_bits, predicted, cosmetic, derived,
//! group_key, relation(targets = "one" | "many", on_target_destroyed = "remove" |
//! "destroy_source" | "keep_dangling", ordered, setting_key = "…"), replace_recorded,
//! companion = Type, switched_off_at_birth)]`, every key optional; a key without value (`predicted`) takes none.
//! `tracking = "chunks"` is refused on a type `authored`, `replicated` or `predicted`: a type
//! `authored` is marked row by row in every build, the others under their option (`replication`,
//! `rollback`), and the refusal keeps adding that option from ever breaking a build. A type
//! `authored` must be `Clone` (the scene copies its rows). A type `predicted` is `Copy` and dense,
//! never a link, and never of the module `ui`. `derived` is the role `derived`. A type `cosmetic`
//! is of the role `runtime`, never `predicted` nor `replicated`. `group_key` asks the type to
//! implement `GroupKey`, and is dense; an `ordered` link, `RelationOrder`; a link says both its
//! rules, and has neither `storage` nor `tracking`, and `setting_key` names its key in the setting
//! `ecs.relation.on_target_destroyed.*` (its stable name, each `.` made `_`, without it); a
//! switch (`toggle`) is dense, on at the birth of a row unless `switched_off_at_birth`, which asks for `toggle`. The rules the freeze holds too
//! (a type dense, `cosmetic` local, a link never predicted) are asserted from the engine's own rule
//! (`ShapeRule`), on the key in cause: the two never part. `replace_recorded` (a value that changes
//! only through an application, each replacement that changes its bits recorded) compares by
//! `SameBits`, and is never on a link. `companion = Type` (a type an entity receives, its starting
//! value, in the same move as this one when it has none) is never on a link nor a keyed type; the
//! companion is a component with a `Default`, dense, no group key, without a companion of its own,
//! asserted where the declaration is made. The derivation implements `SameBits` too, unless
//! `no_same_bits`.
//!
//! # `#[derive(Resource)]` and `#[derive(Event)]`
//!
//! `#[resource(changes_every_step, predicted)]`: a resource `predicted` is `Copy` or
//! `RollbackCopy`, and never of the module `ui`. `#[resource(simulation = f)]`: of the simulation,
//! made by `f(&ResourceFacts)` at the birth of each world and compared between two worlds;
//! `#[resource(per_world = f)]`: made the same way, never compared. `#[event(presentation)]`: an
//! event of presentation.
//!
//! # `#[system]`
//!
//! `#[system(module = "physics", name = "physics.integrate", after = "physics.collide", before =
//! "…", phase = "simulate", exclusive, always, predicted, cosmetic, derived, family =
//! "physics_solve", touches(A, B), destroys_with(C), passes = "physics.passes")]` on a function:
//! `module` is required; the stable name is `module.function` when `name` is not given, and must
//! start with the module and a dot. The function stays as it is; beside it, a `static` of the
//! function's name in capitals holds its `SystemDecl`. An exclusive system takes `&mut World`
//! alone. A system is a plain function (no `async`, no `extern`, no qualifier of safety), and
//! returns `()` or `Result<(), EcsError>`. A `cfg` or a `cfg_attr` on the function is applied by
//! the compiler before the macro runs: a function taken away never reaches it, nor makes a
//! `static`. A system is never both `cosmetic` and `predicted`, nor `cosmetic` and `derived`; an
//! exclusive system is neither `cosmetic` nor `derived`, and never in a family. A type of
//! `touches(…)` or `destroys_with(…)` of a system `cosmetic` is `cosmetic`, of a system `derived`
//! of the role `derived`: asserted on the type where it is written, by the rule the building of the
//! system reads too (`SystemClasses::reach_refusal`). The name of a family is a name key
//! (`base.name_key_invalid`). `passes` names the key of the setting that gives the count of nodes
//! the system is compiled in, written or as the path of the constant that declares it
//! (`passes = EcsSpatialSettings::DEPTH_PASSES_NAME`): never on an exclusive system nor a member
//! of a family (`ecs.passes_refused`), the setting judged when the graph is compiled. The body of a system
//! `predicted` calls no function of the closed list of the maths of the platform (`sin`, `cos`,
//! `exp`, `ln`, `powf`, `mul_add`…): the message names the one of `t3dd_math` to call. What the
//! functions it calls do is not read.

#[cfg(test)]
mod attribute_tests;
mod component;
mod decls;
mod names;
mod needs;
mod platform_math;
mod same_bits;
mod set;
mod system;
#[cfg(test)]
mod tests;

use proc_macro::TokenStream;

/// Derives `t3dd_ecs::Component` (and `t3dd_ecs::SameBits`, unless `no_same_bits`): the
/// static declaration of a type of component. The attributes are those of the documentation
/// of this crate.
#[proc_macro_derive(Component, attributes(component))]
pub fn derive_component(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    component::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `t3dd_ecs::Resource`: `#[resource(changes_every_step)]` makes the systems that
/// read it run at each step; `#[resource(simulation = f)]` and `#[resource(per_world = f)]` make it
/// at the birth of each world.
#[proc_macro_derive(Resource, attributes(resource))]
pub fn derive_resource(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    decls::derive_resource(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `t3dd_ecs::Event`.
#[proc_macro_derive(Event, attributes(event))]
pub fn derive_event(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    decls::derive_event(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `t3dd_ecs::SameBits`: every field compared, without short-circuit, the floats by
/// their bits. For the types nested in a component.
#[proc_macro_derive(SameBits)]
pub fn derive_same_bits(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    same_bits::implementation(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `t3dd_ecs::SystemNeed` for a grouping of parameters: a structure of named fields,
/// each a parameter, with two lifetimes at most: the task's, then the world's
/// (`&'w mut DeferredWriter<'x>`, `EventOutbox<'w, 'x, E>`).
#[proc_macro_derive(SystemNeeds)]
pub fn derive_system_needs(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    needs::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The types of components a module declares: `component_set!(physics: RigidBody, Velocity)`
/// gives the `ComponentSet` of the module `physics`.
#[proc_macro]
pub fn component_set(input: TokenStream) -> TokenStream {
    set::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The text of a refusal that the derivation and a declaration written by hand both say,
/// written once: `refusal_text!(passes_on_exclusive)` gives it as a literal, for `t3dd_ecs`.
#[doc(hidden)]
#[proc_macro]
pub fn refusal_text(input: TokenStream) -> TokenStream {
    system::refusal_text(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Declares a system: the function stays, and a `static` of its name in capitals holds its
/// `SystemDecl`. The attributes are those of the documentation of this crate.
#[proc_macro_attribute]
pub fn system(attr: TokenStream, item: TokenStream) -> TokenStream {
    system::expand(attr.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
