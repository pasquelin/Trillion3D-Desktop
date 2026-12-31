//! `#[derive(SameBits)]`, and the same expansion for `#[derive(Component)]`: every field
//! compared by its own `SameBits`, joined by `&`, never `&&`, so that the comparison of a row
//! has no branch and the tracked slice vectorises (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, `011-api-publique.md` precision 24
//! point 6). A variant of an enumeration is compared first, then its fields. A type with
//! parameters is compared when each of its fields is: one bound per field.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields};

/// The implementation of `SameBits` for the type of `input`: `#[derive(SameBits)]`, and the
/// comparison `#[derive(Component)]` writes.
pub(crate) fn implementation(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ty = &input.ident;
    let body = match &input.data {
        Data::Struct(data) => {
            let fields = compared(&data.fields, |at, field| {
                let member = field
                    .ident
                    .clone()
                    .map_or_else(|| syn::Member::from(at), syn::Member::Named);
                (quote!(self.#member), quote!(other.#member))
            });
            joined(&fields)
        }
        // An enumeration without variant has no value to compare.
        Data::Enum(data) if data.variants.is_empty() => quote!(match *self {}),
        Data::Enum(data) => {
            let arms = data.variants.iter().map(|variant| {
                let name = &variant.ident;
                let (left, right) = bindings(&variant.fields);
                let fields = compared(&variant.fields, |at, _| {
                    let a = format_ident!("left_{at}");
                    let b = format_ident!("right_{at}");
                    (quote!(*#a), quote!(*#b))
                });
                let all = joined(&fields);
                quote!((Self::#name #left, Self::#name #right) => #all)
            });
            // An enumeration of one variant has no other arm to reach.
            let rest = (data.variants.len() > 1).then(|| quote!(_ => false,));
            quote! {
                match (self, other) {
                    #(#arms,)*
                    #rest
                }
            }
        }
        Data::Union(data) => {
            return Err(syn::Error::new(
                data.union_token.span(),
                "a union is not compared bit by bit: its live field is not known",
            ));
        }
    };
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    // A type without parameter needs no bound: its fields are checked where they are written.
    let where_clause = if input.generics.params.is_empty() {
        quote!(#where_clause)
    } else {
        let predicates = where_clause
            .into_iter()
            .flat_map(|clause| clause.predicates.iter());
        let field_types: Vec<&syn::Type> = match &input.data {
            Data::Struct(data) => data.fields.iter().map(|field| &field.ty).collect(),
            Data::Enum(data) => data
                .variants
                .iter()
                .flat_map(|variant| variant.fields.iter().map(|field| &field.ty))
                .collect(),
            // Refused above.
            Data::Union(_) => Vec::new(),
        };
        quote! {
            where #(#predicates,)* #(#field_types: ::t3dd_ecs::SameBits,)*
        }
    };
    Ok(quote! {
        impl #impl_generics ::t3dd_ecs::SameBits for #ty #ty_generics #where_clause {
            #[inline]
            fn same_bits(&self, other: &Self) -> bool {
                #body
            }
        }
    })
}

/// The comparisons joined by `&`; `true` without any.
fn joined(fields: &[TokenStream]) -> TokenStream {
    match fields.split_first() {
        None => quote!(true),
        Some((first, rest)) => quote!(#first #(& #rest)*),
    }
}

/// The comparison of each field, `SameBits` of its type: a field whose type has none is named
/// in the error, at the field.
fn compared(
    fields: &Fields,
    sides: impl Fn(usize, &syn::Field) -> (TokenStream, TokenStream),
) -> Vec<TokenStream> {
    fields
        .iter()
        .enumerate()
        .map(|(at, field)| {
            let (left, right) = sides(at, field);
            let field_ty = &field.ty;
            quote_spanned! {field.ty.span()=>
                <#field_ty as ::t3dd_ecs::SameBits>::same_bits(&#left, &#right)
            }
        })
        .collect()
}

/// The patterns that bind the fields of a variant on each side: `left_0`, `right_0`…
fn bindings(fields: &Fields) -> (TokenStream, TokenStream) {
    let side = |prefix: &str| {
        let names: Vec<_> = (0..fields.len())
            .map(|at| format_ident!("{prefix}_{at}"))
            .collect();
        match fields {
            Fields::Named(named) => {
                let members = named.named.iter().filter_map(|field| field.ident.as_ref());
                quote!({ #(#members: #names),* })
            }
            Fields::Unnamed(_) => quote!(( #(#names),* )),
            Fields::Unit => quote!(),
        }
    };
    (side("left"), side("right"))
}
