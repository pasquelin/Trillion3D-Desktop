//! `component_set!(module: A, B, C)`: the `ComponentSet` of a module, its name checked by the
//! grammar of a segment (docs/design/ecs.md §3.4).

use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Ident, Token, Type};

use crate::names::is_segment;

/// What the macro reads: the module, a colon, the types.
struct SetInput {
    module: Ident,
    types: Punctuated<Type, Token![,]>,
}

impl Parse for SetInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let module: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let types = Punctuated::parse_terminated(input)?;
        Ok(Self { module, types })
    }
}

/// The expansion.
pub(crate) fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let set: SetInput = syn::parse2(input)?;
    let module = set.module.to_string();
    if !is_segment(&module) {
        return Err(syn::Error::new(
            set.module.span(),
            "the name of a module is one segment `[a-z][a-z0-9_]*`",
        ));
    }
    let types = set.types.iter();
    Ok(quote! {
        ::t3dd_ecs::ComponentSet {
            module: #module,
            components: &[#(<#types as ::t3dd_ecs::Component>::DECL),*],
        }
    })
}
