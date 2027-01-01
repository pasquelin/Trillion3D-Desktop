//! `#[derive(Resource)]` and `#[derive(Event)]`: the static declaration of a resource and of
//! an event, written with the constructors of `ResourceDecl` and `EventDecl` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md
//! §3.10).

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::DeriveInput;
use syn::spanned::Spanned;

use crate::names::{engine_check, flag, flag_at, refuse_generics};

/// `#[derive(Resource)]`: `#[resource(changes_every_step)]` declares a resource that changes
/// at each step (the clock of the step); `#[resource(predicted)]`, one a client advances alone
/// and corrects (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1), which is `Copy` or `RollbackCopy` and never of the
/// interface; `#[resource(simulation = f)]`, one of the simulation, made by `f` at the birth of
/// each world; `#[resource(per_world = f)]`, one each world makes by `f` for itself, never compared
/// (`ResourceScope`).
pub(crate) fn derive_resource(input: &DeriveInput) -> syn::Result<TokenStream> {
    refuse_generics(input, "a resource")?;
    let mut every_step = false;
    let mut predicted = None;
    let mut made: Option<(&str, syn::Path)> = None;
    for attr in &input.attrs {
        if !attr.path().is_ident("resource") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("changes_every_step") {
                flag(&mut every_step, &meta)
            } else if meta.path.is_ident("predicted") {
                flag_at(&mut predicted, &meta)
            } else if let Some(constructor) = [
                ("simulation", "simulation"),
                ("per_world", "made_by_each_world"),
            ]
            .into_iter()
            .find_map(|(key, constructor)| meta.path.is_ident(key).then_some(constructor))
            {
                if made.is_some() {
                    return Err(
                        meta.error("a resource is made one way: `simulation` or `per_world`, once")
                    );
                }
                made = Some((constructor, meta.value()?.parse()?));
                Ok(())
            } else {
                Err(meta.error(
                    "a resource takes `changes_every_step`, `predicted`, and `simulation = f` or `per_world = f`",
                ))
            }
        })?;
    }
    let ty = &input.ident;
    let every = every_step.then(|| quote!(.every_step()));
    let made_decl = made.map(|(constructor, make)| {
        let constructor = syn::Ident::new(constructor, make.span());
        quote_spanned! {make.span()=>
            .#constructor(|facts| {
                let made: #ty = #make(facts);
                ::std::boxed::Box::new(made)
            })
        }
    });
    // The copy into the reserve of the photo, by a function without capture that asks the probe:
    // the inherent method of a type `Copy`, the trait's for a type `RollbackCopy`
    // (`004-monde-entites-et-composants` 75.13).
    let predicted_decl = predicted.map(|span| {
        quote_spanned! {span=>
            .predicted_with(|src, dst| {
                use ::t3dd_ecs::__support::RollbackCopied as _;
                ::t3dd_ecs::__support::PredictedProbe::<#ty>(::core::marker::PhantomData)
                    .probe()
                    .copy(src, dst)
            })
        }
    });
    // A resource `predicted` copies into its reserve: `Copy` (the probe's own constant), or
    // `RollbackCopy` (the trait's), said in the words of the world.
    let checks = predicted.map(|span| {
        let probe =
            quote_spanned! {span=> ::t3dd_ecs::__support::PredictedProbe::<#ty>(::core::marker::PhantomData).copies() };
        let ui = engine_check(
            span,
            &quote_spanned!(span=> !::t3dd_ecs::__support::in_ui_module(
                <#ty as ::t3dd_ecs::Resource>::DECL.desc.stable_name
            )),
            "a resource of the interface (its stable name in the module of the interface, \
             `UI_MODULE`) is never `predicted` (`ecs.ui_type_predicted`): the interface lives out \
             of the photo of the world",
        );
        quote! {
            const _: () = {
                use ::t3dd_ecs::__support::RollbackCopied as _;
                // Never called: its body is checked, which is all it is for.
                fn copies() {
                    #probe;
                }
                let _: fn() = copies;
            };
            #ui
        }
    });
    Ok(quote! {
        impl ::t3dd_ecs::Resource for #ty {
            const DECL: &'static ::t3dd_ecs::ResourceDecl =
                &::t3dd_ecs::ResourceDecl::of::<#ty>() #every #predicted_decl #made_decl;
        }
        #checks
    })
}

/// `#[derive(Event)]`: `#[event(presentation)]` declares an event of presentation (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md
/// §3.22.5).
pub(crate) fn derive_event(input: &DeriveInput) -> syn::Result<TokenStream> {
    refuse_generics(input, "an event")?;
    let mut presentation = false;
    // Every `#[event]` read: a key of a second one is refused too, never passed over.
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("event"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("presentation") {
                flag(&mut presentation, &meta)
            } else {
                Err(meta.error("an event takes `presentation`"))
            }
        })?;
    }
    let ty = &input.ident;
    let presentation = presentation.then(|| quote!(.presentation()));
    Ok(quote! {
        impl ::t3dd_ecs::Event for #ty {
            const DECL: &'static ::t3dd_ecs::EventDecl =
                &::t3dd_ecs::EventDecl::of::<#ty>() #presentation;
        }
    })
}
