//! What `#[derive(SettingChoice)]` writes: the `SettingType` of a closed choice, a value of
//! which is the rank of its variant (`SettingValue::Choice`), in the order the variants are
//! written, the order of their names in the reflection (`snake_case`, by `#[derive(Reflect)]`).
//! Never a text, never a conversion: a rank past the variants is refused. The value is written
//! by the rank of the variant and read back by the variant of a rank, one numbering. A type that
//! reads its table itself asks for it, as `t3dd_base::define_choice_table!` writes it:
//! `#[setting_choice(table)]` gives `ALL` and `rank`, `#[setting_choice(table, read)]` also
//! `from_rank`; without it, neither is public, and the two conversions stay inside the
//! derivation.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Fields};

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
    let (table, read) = options(&input.attrs)?;
    let mut variants = Vec::new();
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
        // The rank a value holds is 16 bits: `to_value` narrows `rank` without a loss.
        u16::try_from(position).map_err(|_| {
            syn::Error::new(
                variant.ident.span(),
                format!("`{ident}` holds more variants than a rank of 16 bits numbers"),
            )
        })?;
        variants.push(&variant.ident);
    }
    let s = settings_crate();
    let (value, rank, choice) = (local("value"), local("rank"), local("choice"));
    let positions: Vec<_> = (0..variants.len())
        .map(proc_macro2::Literal::usize_unsuffixed)
        .collect();
    let count = proc_macro2::Literal::usize_unsuffixed(variants.len());
    let mismatch = quote!(::core::result::Result::Err(#s::KindMismatch));
    let rank_match = quote! {
        match #choice {
            #(#ident::#variants => #positions,)*
        }
    };
    let from_rank_match = quote! {
        match #rank {
            #(#positions => ::core::option::Option::Some(#ident::#variants),)*
            _ => ::core::option::Option::None,
        }
    };
    let from_rank_doc = quote! {
        /// The choice of rank `rank`, in the order its variants are written; `None` past
        /// the last.
    };
    // Asked for, the table is the type's own; otherwise the two conversions are functions of
    // the derivation alone.
    let conversions = if table {
        let from_rank = read.then(|| {
            quote! {
                #from_rank_doc
                pub const fn from_rank(#rank: usize) -> ::core::option::Option<Self> {
                    #from_rank_match
                }
            }
        });
        let local_from_rank = (!read).then(|| {
            quote! {
                #from_rank_doc
                const fn from_rank(#rank: usize) -> ::core::option::Option<#ident> {
                    #from_rank_match
                }
            }
        });
        quote! {
            #[automatically_derived]
            impl #ident {
                /// Fixed (structure): every choice, in the order its variants are written, each
                /// at its rank.
                pub const ALL: [Self; #count] = [#(Self::#variants),*];

                /// Its rank, in the order its variants are written: what a value holds.
                pub const fn rank(self) -> usize {
                    let #choice = self;
                    #rank_match
                }

                #from_rank
            }

            /// The rank of `choice`, `rank` of its type.
            const fn rank(#choice: &#ident) -> usize {
                #ident::rank(*#choice)
            }

            #local_from_rank
        }
    } else {
        quote! {
            /// The rank of `choice`, in the order its variants are written: what a value holds.
            const fn rank(#choice: &#ident) -> usize {
                #rank_match
            }

            #from_rank_doc
            const fn from_rank(#rank: usize) -> ::core::option::Option<#ident> {
                #from_rank_match
            }
        }
    };
    let read_back = if read {
        quote!(#ident::from_rank)
    } else {
        quote!(from_rank)
    };
    Ok(quote! {
        const _: () = {
            #conversions

            impl #s::SettingType for #ident {
                fn to_value(&self) -> #s::SettingValue {
                    // At most 65 536 variants, refused at the derivation otherwise.
                    #s::SettingValue::Choice(rank(self) as u16)
                }
                fn from_value(
                    #value: &#s::SettingValue,
                ) -> ::core::result::Result<Self, #s::KindMismatch> {
                    match #value {
                        #s::SettingValue::Choice(#rank) => {
                            #read_back(usize::from(*#rank)).ok_or(#s::KindMismatch)
                        }
                        _ => #mismatch,
                    }
                }
            }
        };
    })
}

/// The options of `#[setting_choice(…)]`: whether the type asks for its table (`table`: `ALL`
/// and `rank`), and with it the variant of a rank (`read`: `from_rank`). A word unknown, a
/// word read twice and `read` without `table`, in one attribute or in several, are refused.
fn options(attrs: &[Attribute]) -> syn::Result<(bool, bool)> {
    let (mut table, mut read) = (false, false);
    let mut read_in = None;
    for attr in attrs
        .iter()
        .filter(|attr| attr.path().is_ident(CHOICE_ATTRIBUTE))
    {
        attr.parse_nested_meta(|meta| {
            let word = if meta.path.is_ident(TABLE_WORD) {
                &mut table
            } else if meta.path.is_ident(READ_WORD) {
                &mut read
            } else {
                return Err(meta.error(format!(
                    "`{CHOICE_ATTRIBUTE}` takes `{TABLE_WORD}` and `{READ_WORD}`"
                )));
            };
            if *word {
                return Err(meta.error("a word of `setting_choice` read twice"));
            }
            *word = true;
            Ok(())
        })?;
        if read && read_in.is_none() {
            read_in = Some(attr);
        }
    }
    if let Some(attr) = read_in.filter(|_| !table) {
        return Err(syn::Error::new_spanned(
            attr,
            format!("`{READ_WORD}` reads the table back: it comes with `{TABLE_WORD}`"),
        ));
    }
    Ok((table, read))
}

/// The attribute of the options of a closed choice.
const CHOICE_ATTRIBUTE: &str = "setting_choice";
/// The word that asks for the table: `ALL` and `rank`.
const TABLE_WORD: &str = "table";
/// The word that asks for `from_rank`, with the table.
const READ_WORD: &str = "read";
