//! The derivations and the attribute of the world: `#[derive(Component)]`,
//! `#[derive(Resource)]`, `#[derive(Event)]`, `#[derive(SameBits)]`, `#[derive(SystemNeeds)]`,
//! `component_set!` and `#[system]`.
//!
//! Work package P1, lot L6a. Design: `docs/design/ecs.md` (§3.4, §3.6, §3.9, §4; amendments
//! 20 and 24, §15).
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
//! `#[component(storage = "dense" | "keyed", tracking = "rows" | "chunks", toggle,
//! role = "authored" | "runtime" | "derived", replicated, no_same_bits)]`, every key
//! optional. `tracking = "chunks"` is refused on a type `authored` or `replicated`: those are
//! marked row by row in every build. A type `authored` must be `Clone` (the scene copies its
//! rows). The derivation implements `SameBits` too, unless `no_same_bits`.
//!
//! # `#[system]`
//!
//! `#[system(module = "physics", name = "physics.integrate", after = "physics.collide",
//! before = "…", phase = "simulate", exclusive, always)]` on a function: `module` is required;
//! the stable name is `module.function` when `name` is not given, and must start with the
//! module and a dot. The function stays as it is; beside it, a `static` of the function's
//! name in capitals holds its `SystemDecl`. An exclusive system takes `&mut World` alone. A
//! system is a plain function (no `async`, no `extern`, no qualifier of safety), and returns
//! `()` or `Result<(), EcsError>`. A `cfg` or a `cfg_attr` on the function is applied by the
//! compiler before the macro runs: a function taken away never reaches it, nor makes a
//! `static`.

mod component;
mod decls;
mod names;
mod needs;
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
/// read it run at each step.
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

/// Declares a system: the function stays, and a `static` of its name in capitals holds its
/// `SystemDecl`. The attributes are those of the documentation of this crate.
#[proc_macro_attribute]
pub fn system(attr: TokenStream, item: TokenStream) -> TokenStream {
    system::expand(attr.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
