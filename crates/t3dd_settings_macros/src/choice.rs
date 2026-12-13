//! What `#[derive(SettingChoice)]` writes: the `SettingType` of a closed choice, a value of
//! which is the rank of its variant (`SettingValue::Choice`), in the order the variants are
//! written, the order of their names in the reflection (`snake_case`, by `#[derive(Reflect)]`).
//! Never a text, never a conversion: a rank past the variants is refused. The value is written
//! by the rank of the variant and read back by the variant of a rank, one numbering. A type that
//! reads its table itself asks for it, as `t3dd_base::define_choice_table!` writes it:
//! `#[setting_choice(table)]` gives `ALL` and `rank`, `#[setting_choice(table, read)]` also
//! `from_rank`, public; the word `byte` adds `byte`, the rank as a byte, and with `read`
//! `from_byte`, the variant of a byte, as the word `byte` of the macro does; and the word `crate`
//! keeps them inside the crate of the type, for a type nothing outside it reads by its rank
//! (`#[setting_choice(table, read, byte, crate)]`, as `pub(crate)` does for the macro); without
//! `table`, none is written, and the two conversions stay inside the derivation. A table holds
//! at most `t3dd_settings::CHOICE_RANKS` variants, checked by the compiler, so that every rank
//! fits a byte, as the macro checks it.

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
    let Options {
        table,
        read,
        byte,
        inner,
    } = options(&input.attrs)?;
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
        let vis = if inner {
            quote!(pub(crate))
        } else {
            quote!(pub)
        };
        let from_rank = read.then(|| {
            quote! {
                #from_rank_doc
                #vis const fn from_rank(#rank: usize) -> ::core::option::Option<Self> {
                    #from_rank_match
                }
            }
        });
        let to_byte = byte.then(|| {
            quote! {
                /// Its rank as a byte, what an atomic or a packed word holds it as: never a lost
                /// bit, a table holding at most `CHOICE_RANKS` variants.
                #vis const fn byte(self) -> u8 {
                    self.rank() as u8
                }
            }
        });
        let from_byte = (byte && read).then(|| {
            quote! {
                /// The choice of the byte `byte`, as `byte` gives it; `None` past the last.
                #vis const fn from_byte(byte: u8) -> ::core::option::Option<Self> {
                    Self::from_rank(byte as usize)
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
                #vis const ALL: [Self; #count] = [#(Self::#variants),*];

                /// Its rank, in the order its variants are written: what a value holds.
                #vis const fn rank(self) -> usize {
                    let #choice = self;
                    #rank_match
                }

                #from_rank

                #to_byte

                #from_byte
            }

            /// The rank of `choice`, `rank` of its type.
            const fn rank(#choice: &#ident) -> usize {
                #ident::rank(*#choice)
            }

            #local_from_rank

            // Every rank fits a byte, as `t3dd_base::define_choice_table!` checks it.
            ::core::assert!(
                #count <= #s::CHOICE_RANKS,
                "a closed choice holds at most `CHOICE_RANKS` variants: every rank fits a byte"
            );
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

/// The options of `#[setting_choice(…)]`.
struct Options {
    /// The type asks for its table (`table`: `ALL` and `rank`).
    table: bool,
    /// And with it the variant of a rank (`read`: `from_rank`).
    read: bool,
    /// And with it the rank as a byte (`byte`: `byte`, and `from_byte` with `read`).
    byte: bool,
    /// The table stays inside the crate of the type (`crate`).
    inner: bool,
}

/// The options of `#[setting_choice(…)]`: `table`, `read`, `byte` and `crate` (`Options`). A
/// word unknown, a word read twice, and `read`, `byte` or `crate` without `table`, in one
/// attribute or in several, are refused.
fn options(attrs: &[Attribute]) -> syn::Result<Options> {
    let (mut table, mut read, mut byte, mut inner) = (false, false, false, false);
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
            } else if meta.path.is_ident(BYTE_WORD) {
                &mut byte
            } else if meta.path.is_ident(CRATE_WORD) {
                &mut inner
            } else {
                return Err(meta.error(format!(
                    "`{CHOICE_ATTRIBUTE}` takes `{TABLE_WORD}`, `{READ_WORD}`, `{BYTE_WORD}` and \
                     `{CRATE_WORD}`"
                )));
            };
            if *word {
                return Err(meta.error("a word of `setting_choice` read twice"));
            }
            *word = true;
            Ok(())
        })?;
        if (read || byte || inner) && read_in.is_none() {
            read_in = Some(attr);
        }
    }
    if let Some(attr) = read_in.filter(|_| !table) {
        return Err(syn::Error::new_spanned(
            attr,
            format!(
                "`{READ_WORD}`, `{BYTE_WORD}` and `{CRATE_WORD}` speak of the table: they come \
                 with `{TABLE_WORD}`"
            ),
        ));
    }
    Ok(Options {
        table,
        read,
        byte,
        inner,
    })
}

/// The attribute of the options of a closed choice.
const CHOICE_ATTRIBUTE: &str = "setting_choice";
/// The word that asks for the table: `ALL` and `rank`.
const TABLE_WORD: &str = "table";
/// The word that asks for `from_rank`, with the table.
const READ_WORD: &str = "read";
/// The word that asks for `byte`, and `from_byte` with `read`, with the table.
const BYTE_WORD: &str = "byte";
/// The word that keeps the table inside the crate of the type.
const CRATE_WORD: &str = "crate";
