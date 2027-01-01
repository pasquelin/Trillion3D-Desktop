//! `#[derive(SystemNeeds)]`: a grouping of parameters used as one parameter (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md
//! §3.9). Each field is a parameter; the grouping builds, plans and takes them in the
//! order of its fields. The implementation is named by the type with its lifetimes made
//! `'static`, as the system names each parameter; what a task receives is the type at the
//! lifetimes of the task, each field made from its parameter at those lifetimes. A grouping
//! has no lifetime, one (the task's), or two: the task's first, the world's second, as
//! `&'w mut DeferredWriter<'x>` and `EventOutbox<'w, 'x, E>` need. Its gate is open when the
//! gate of each field is, and it asks its node to run when a field does.

use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields, GenericParam};

use crate::names::canonical;

/// Fixed (structure): the lifetimes a grouping takes at most: the task's, then the world's. A
/// parameter has no other lifetime to give its fields.
pub(crate) const GROUPING_LIFETIMES: usize = 2;

/// `#[derive(SystemNeeds)]`.
pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    let refused = |span| {
        syn::Error::new(
            span,
            format!(
                "a grouping of parameters is a structure of named fields with \
                 {GROUPING_LIFETIMES} lifetimes at most (the task's, then the world's), and no \
                 other parameter"
            ),
        )
    };
    let mut lifetimes = 0_usize;
    for param in &input.generics.params {
        match param {
            GenericParam::Lifetime(_) => lifetimes += 1,
            other => return Err(refused(other.span())),
        }
    }
    if lifetimes > GROUPING_LIFETIMES {
        return Err(refused(input.generics.span()));
    }
    let Data::Struct(data) = &input.data else {
        return Err(refused(input.ident.span()));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(refused(data.fields.span()));
    };
    let ty = &input.ident;
    let (named, item) = match lifetimes {
        0 => (quote!(#ty), quote!(#ty)),
        1 => (quote!(#ty<'static>), quote!(#ty<'a>)),
        _ => (quote!(#ty<'static, 'static>), quote!(#ty<'a, 'b>)),
    };
    let types: Vec<_> = fields
        .named
        .iter()
        .map(|field| canonical(&field.ty))
        .collect();
    let names: Vec<_> = fields
        .named
        .iter()
        .filter_map(|field| field.ident.as_ref())
        .collect();
    let ranks: Vec<_> = (0..types.len()).map(syn::Index::from).collect();
    let need = quote!(::t3dd_ecs::SystemNeed);
    let support = quote!(::t3dd_ecs::__support);
    Ok(quote! {
        impl #need for #named {
            type State = (#(<#types as #need>::State,)*);
            type Item<'a, 'b> = #item where 'b: 'a;

            fn build(
                need: &mut #support::NeedBuild<'_>,
            ) -> ::core::result::Result<Self::State, ::t3dd_ecs::EcsError> {
                ::core::result::Result::Ok((#(<#types as #need>::build(need)?,)*))
            }

            fn plan(
                state: &mut Self::State,
                plan: &mut #support::NeedPlan<'_>,
            ) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
                #(<#types as #need>::plan(&mut state.#ranks, plan)?;)*
                let _ = (state, plan);
                ::core::result::Result::Ok(())
            }

            fn plan_rows(
                state: &mut Self::State,
                plan: &mut #support::NeedPlan<'_>,
            ) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
                #(<#types as #need>::plan_rows(&mut state.#ranks, plan)?;)*
                let _ = (state, plan);
                ::core::result::Result::Ok(())
            }

            fn gate(state: &Self::State, plan: &#support::NeedPlan<'_>) -> bool {
                let _ = (state, plan);
                true #(&& <#types as #need>::gate(&state.#ranks, plan))*
            }

            fn reopens_at(
                state: &Self::State,
                plan: &#support::NeedPlan<'_>,
            ) -> ::core::option::Option<#support::SimInstant> {
                let _ = (state, plan);
                #support::latest_reopening(&[#((
                    <#types as #need>::gate(&state.#ranks, plan),
                    <#types as #need>::reopens_at(&state.#ranks, plan),
                )),*])
            }

            fn asks_run(state: &Self::State, plan: &#support::NeedPlan<'_>) -> bool {
                let _ = (state, plan);
                false #(|| <#types as #need>::asks_run(&state.#ranks, plan))*
            }

            fn fetch<'a, 'c: 'a, 'b: 'c>(
                state: &'a Self::State,
                ctx: &'a #support::RunCtx<'c, 'b>,
            ) -> ::core::result::Result<Self::Item<'a, 'b>, ::t3dd_ecs::EcsError> {
                let _ = (state, ctx);
                ::core::result::Result::Ok(#ty {
                    #(#names: <#types as #need>::fetch(&state.#ranks, ctx)?,)*
                })
            }
        }
    })
}
