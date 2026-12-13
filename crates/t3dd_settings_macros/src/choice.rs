//! What `#[derive(SettingChoice)]` writes: the `SettingType` of a closed choice, a value of
//! which is the rank of its variant (`SettingValue::Choice`), in the order the variants are
//! written, the order of their names in the reflection (`snake_case`, by `#[derive(Reflect)]`).
//! Never a text, never a conversion: a rank past the variants is refused. With it, the table of
//! the choice (`ALL`), the rank of a variant (`rank`) and the variant of a rank (`from_rank`), the
//! three `t3dd_base::define_choice_table!` gives a choice of a crate under the settings.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields};

use crate::expand::{local, settings_crate};

/// Writes the `SettingType` of a closed choice.
pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a closed choice has no parameter: its variants are its values",
        ));
    }
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new(
            ident.span(),
            "a closed choice is an enumeration of variants without fields",
        ));
    };
    if data.variants.is_empty() {
        return Err(syn::Error::new(
            ident.span(),
            "a closed choice has one variant at least: without one, no value",
        ));
    }
    let mut variants = Vec::new();
    let mut ranks = Vec::new();
    for (position, variant) in data.variants.iter().enumerate() {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new(
                variant.ident.span(),
                format!(
                    "the variant `{}` of the closed choice `{ident}` holds fields: a choice is \
                     one of its names, nothing more",
                    variant.ident
                ),
            ));
        }
        let rank = u16::try_from(position).map_err(|_| {
            syn::Error::new(
                variant.ident.span(),
                format!("`{ident}` holds more variants than a rank of 16 bits numbers"),
            )
        })?;
        variants.push(&variant.ident);
        ranks.push(rank);
    }
    let s = settings_crate();
    let (value, rank) = (local("value"), local("rank"));
    let positions: Vec<_> = (0..variants.len())
        .map(proc_macro2::Literal::usize_unsuffixed)
        .collect();
    let count = proc_macro2::Literal::usize_unsuffixed(variants.len());
    let mismatch = quote!(::core::result::Result::Err(#s::KindMismatch));
    Ok(quote! {
        const _: () = {
            #[automatically_derived]
            impl #ident {
                /// Fixed (structure): every choice, in the order its variants are written, each
                /// at its rank.
                pub const ALL: [Self; #count] = [#(Self::#variants),*];

                /// Its rank, in the order its variants are written: what `from_rank` reads back.
                pub const fn rank(self) -> usize {
                    match self {
                        #(Self::#variants => #positions,)*
                    }
                }

                /// The choice of rank `rank`, in the order its variants are written; `None` past
                /// the last.
                pub const fn from_rank(#rank: usize) -> ::core::option::Option<Self> {
                    match #rank {
                        #(#positions => ::core::option::Option::Some(Self::#variants),)*
                        _ => ::core::option::Option::None,
                    }
                }
            }
            impl #s::SettingType for #ident {
                fn to_value(&self) -> #s::SettingValue {
                    #s::SettingValue::Choice(match self {
                        #(Self::#variants => #ranks,)*
                    })
                }
                fn from_value(
                    #value: &#s::SettingValue,
                ) -> ::core::result::Result<Self, #s::KindMismatch> {
                    match #value {
                        #s::SettingValue::Choice(#rank) => {
                            Self::from_rank(usize::from(*#rank)).ok_or(#s::KindMismatch)
                        }
                        _ => #mismatch,
                    }
                }
            }
        };
    })
}
