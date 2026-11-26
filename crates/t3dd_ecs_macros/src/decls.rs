//! `#[derive(Resource)]` and `#[derive(Event)]`: the static declaration of a resource and of
//! an event, written with the constructors of `ResourceDecl` and `EventDecl` (docs/design/
//! ecs.md §3.10).

use proc_macro2::TokenStream;
use quote::quote;
use syn::DeriveInput;

use crate::names::refuse_generics;

/// `#[derive(Resource)]`: `#[resource(changes_every_step)]` declares a resource that changes
/// at each step (the clock of the step).
pub(crate) fn derive_resource(input: &DeriveInput) -> syn::Result<TokenStream> {
    refuse_generics(input, "a resource")?;
    let mut every_step = false;
    for attr in &input.attrs {
        if !attr.path().is_ident("resource") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("changes_every_step") {
                if every_step {
                    return Err(meta.error("this key is given twice"));
                }
                every_step = true;
                Ok(())
            } else {
                Err(meta.error("a resource takes `changes_every_step`"))
            }
        })?;
    }
    let ty = &input.ident;
    let every = every_step.then(|| quote!(.every_step()));
    Ok(quote! {
        impl ::t3dd_ecs::Resource for #ty {
            const DECL: &'static ::t3dd_ecs::ResourceDecl =
                &::t3dd_ecs::ResourceDecl::of::<#ty>() #every;
        }
    })
}

/// `#[derive(Event)]`.
pub(crate) fn derive_event(input: &DeriveInput) -> syn::Result<TokenStream> {
    refuse_generics(input, "an event")?;
    if let Some(attr) = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("event"))
    {
        attr.parse_nested_meta(|meta| Err(meta.error("an event takes no key in this build")))?;
    }
    let ty = &input.ident;
    Ok(quote! {
        impl ::t3dd_ecs::Event for #ty {
            const DECL: &'static ::t3dd_ecs::EventDecl = &::t3dd_ecs::EventDecl::of::<#ty>();
        }
    })
}
