//! `component_set!(module: A, B, C)`: the `ComponentSet` of a module, its name checked by the
//! grammar of a segment (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.4). The module is any word, a keyword or a raw
//! name too, read as `#[system(module = "…")]` reads its text.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Ident, Token, Type};

use crate::names::{check_module, engine_check};

/// What the macro reads: the module, a colon, the types.
struct SetInput {
    module: Ident,
    types: Punctuated<Type, Token![,]>,
}

impl Parse for SetInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Any word, a keyword too (`match`), as `#[system(module = "match")]` takes it.
        let module = Ident::parse_any(input)?;
        input.parse::<Token![:]>()?;
        let types = Punctuated::parse_terminated(input)?;
        Ok(Self { module, types })
    }
}

/// The expansion.
pub(crate) fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let set: SetInput = syn::parse2(input)?;
    // A raw name (`r#match`) is named without its prefix.
    let module = set.module.unraw().to_string();
    check_module(&module, set.module.span())?;
    let types = set.types.iter();
    let check = engine_check(
        set.module.span(),
        &quote!(::t3dd_ecs::__support::is_name_segment(#module)),
        "the name of a module is one segment of the engine's grammar",
    );
    Ok(quote! {
        {
            #check
            ::t3dd_ecs::ComponentSet {
                module: #module,
                components: &[#(<#types as ::t3dd_ecs::Component>::DECL),*],
            }
        }
    })
}
