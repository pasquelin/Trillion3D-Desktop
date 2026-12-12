//! What `#[command_args]` and `#[command_result]` write: the derivation of the reflection,
//! and nothing else (`docs/design/commandes.md` §3.3.1). One description of a type serves
//! the schema, the reading of the arguments, the writing of the result and their bounds. The
//! derivation names the reflection through `t3dd_command` (`#[reflect(crate = "…")]`), as the
//! rest of the expansion does. The expansion adds one check at compile time: the type has a
//! starting value, which the reader fills (arguments) or the handler fills (result).

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, LitStr};

use crate::Refusals;
use crate::attrs::{SKIP_KEYS, TRUST_KEYS, reflect_keys};
use crate::set::{MACRO_SUPPORT, reflect_crate};

/// What the type is to its command.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// What a command reads.
    Args,
    /// What a command answers, or the payload of a topic.
    Result,
}

impl Role {
    /// The attribute, as written.
    fn attribute(self) -> &'static str {
        match self {
            Self::Args => "command_args",
            Self::Result => "command_result",
        }
    }

    /// What the type is, in a message, and the verb that agrees with it.
    fn what(self) -> (&'static str, &'static str) {
        match self {
            Self::Args => ("arguments", "have"),
            Self::Result => ("result", "has"),
        }
    }
}

/// Whether `attrs` derive `Reflect` already.
fn derives_reflect(attrs: &[syn::Attribute]) -> syn::Result<Option<Span>> {
    let mut found = None;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("derive")) {
        attr.parse_nested_meta(|meta| {
            if meta
                .path
                .segments
                .last()
                .is_some_and(|segment| segment.ident == "Reflect")
            {
                found = Some(meta.path.span());
            }
            Ok(())
        })?;
    }
    Ok(found)
}

/// The fields of a type, of each variant for an enumeration.
fn all_fields(data: &Data) -> Vec<&syn::Field> {
    match data {
        Data::Struct(data) => data.fields.iter().collect(),
        Data::Enum(data) => data
            .variants
            .iter()
            .flat_map(|variant| &variant.fields)
            .collect(),
        Data::Union(_) => Vec::new(),
    }
}

/// Writes the expansion of `#[command_args]` or `#[command_result]`.
pub(crate) fn command_type(
    role: Role,
    arguments: TokenStream,
    item: TokenStream,
) -> syn::Result<TokenStream> {
    let attribute = role.attribute();
    let (what, have) = role.what();
    if !arguments.is_empty() {
        return Err(syn::Error::new(
            arguments.span(),
            format!(
                "`#[{attribute}]` takes nothing: the stable name and the bounds are said by \
                 `#[reflect(…)]`"
            ),
        ));
    }
    let input: DeriveInput = syn::parse2(item)?;
    let ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new(
            input.generics.span(),
            format!(
                "the {what} `{ident}` {have} no parameter of type: one static description \
                 describes the type"
            ),
        ));
    }
    if let Data::Union(union) = &input.data {
        return Err(syn::Error::new(
            union.union_token.span(),
            format!("the {what} of a command: a structure or an enumeration"),
        ));
    }
    if let Some(at) = derives_reflect(&input.attrs)? {
        return Err(syn::Error::new(
            at,
            format!(
                "`#[{attribute}]` poses the derivation of the reflection: remove `Reflect` from \
                 the `derive`"
            ),
        ));
    }
    let are = match role {
        Role::Args => "are",
        Role::Result => "is",
    };
    let mut refusals = Refusals::default();
    for field in all_fields(&input.data) {
        for (_, at) in reflect_keys(&field.attrs, SKIP_KEYS)? {
            refusals.at(
                at,
                format!(
                    "`skip` leaves a field out of the walk; the {what} of `{ident}` {are} kept from \
                     one call to the next and written by a copy that walks every field, so a \
                     field left out would keep the value of an earlier call: remove it"
                ),
            );
        }
        if role == Role::Args {
            for (key, at) in reflect_keys(&field.attrs, TRUST_KEYS)? {
                refusals.at(
                    at,
                    format!(
                        "`{key}` says how far a text of a result is to be trusted by an agent \
                         that reads it; the arguments of `{ident}` are read by the engine, never \
                         shown as data: remove it"
                    ),
                );
            }
        }
    }
    refusals.finish()?;
    let refusal = LitStr::new(
        &format!(
            "the {what} `{ident}` {have} no starting value, which {} fills: `#[reflect(default)]` \
             with `Default`, or a `default` on each field",
            match role {
                Role::Args => "the reader",
                Role::Result => "the handler",
            }
        ),
        Span::call_site(),
    );
    let r = reflect_crate();
    // The derivation names the reflection through this crate too (`ecs.md`, amendment 18
    // point 6): the crate of the type depends on `t3dd_command` alone.
    let path = LitStr::new(MACRO_SUPPORT, Span::call_site());
    let check = quote_spanned! {ident.span() =>
        ::core::assert!(
            <#ident as #r::Reflected>::TYPE_DESC.default_value.is_some(),
            "{}",
            #refusal
        );
    };
    Ok(quote! {
        #[derive(#r::Reflect)]
        #[reflect(crate = #path)]
        #input
        const _: () = { #check };
    })
}
