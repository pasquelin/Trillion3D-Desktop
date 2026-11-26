//! `#[derive(Component)]`: the static declaration of a type of component, written as a person
//! would write it with the constructors of `ComponentDecl` (docs/design/ecs.md §3.4, §4), and
//! its `SameBits` (amendment 24 point 6).

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::meta::ParseNestedMeta;
use syn::{DeriveInput, LitStr};

use crate::names::refuse_generics;
use crate::same_bits;

/// The name of the attribute the derivation reads.
const ATTRIBUTE: &str = "component";

/// Where the rows of the type live.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StorageKind {
    Dense,
    Keyed,
}

/// What the world marks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TrackingKind {
    Rows,
    Chunks,
}

/// The role of the type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RoleKind {
    Authored,
    Runtime,
    Derived,
}

/// What `#[component(…)]` says, each key at most once.
#[derive(Default)]
struct Attrs {
    storage: Option<StorageKind>,
    tracking: Option<(TrackingKind, Span)>,
    toggle: bool,
    role: Option<RoleKind>,
    replicated: Option<Span>,
    no_same_bits: bool,
}

/// Reads `= "…"` among `words`.
fn word<T: Copy>(meta: &ParseNestedMeta, words: &[(&str, T)]) -> syn::Result<T> {
    let text: LitStr = meta.value()?.parse()?;
    let value = text.value();
    words
        .iter()
        .find(|(word, _)| *word == value)
        .map(|(_, kind)| *kind)
        .ok_or_else(|| {
            let allowed: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
            syn::Error::new(
                text.span(),
                format!("`{value}` is not one of {}", allowed.join(", ")),
            )
        })
}

/// Refuses a key given twice.
fn once<T>(slot: &Option<T>, meta: &ParseNestedMeta) -> syn::Result<()> {
    if slot.is_some() {
        Err(meta.error("this key is given twice"))
    } else {
        Ok(())
    }
}

impl Attrs {
    /// The attributes of the type.
    fn read(input: &DeriveInput) -> syn::Result<Self> {
        let mut attrs = Self::default();
        for attr in &input.attrs {
            if !attr.path().is_ident(ATTRIBUTE) {
                continue;
            }
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("storage") {
                    once(&attrs.storage, &meta)?;
                    attrs.storage = Some(word(
                        &meta,
                        &[("dense", StorageKind::Dense), ("keyed", StorageKind::Keyed)],
                    )?);
                } else if meta.path.is_ident("tracking") {
                    once(&attrs.tracking, &meta)?;
                    let span = meta.path.require_ident()?.span();
                    let kind = word(
                        &meta,
                        &[
                            ("rows", TrackingKind::Rows),
                            ("chunks", TrackingKind::Chunks),
                        ],
                    )?;
                    attrs.tracking = Some((kind, span));
                } else if meta.path.is_ident("role") {
                    once(&attrs.role, &meta)?;
                    attrs.role = Some(word(
                        &meta,
                        &[
                            ("authored", RoleKind::Authored),
                            ("runtime", RoleKind::Runtime),
                            ("derived", RoleKind::Derived),
                        ],
                    )?);
                } else if meta.path.is_ident("toggle") {
                    if attrs.toggle {
                        return Err(meta.error("this key is given twice"));
                    }
                    attrs.toggle = true;
                } else if meta.path.is_ident("replicated") {
                    once(&attrs.replicated, &meta)?;
                    attrs.replicated = Some(meta.path.require_ident()?.span());
                } else if meta.path.is_ident("no_same_bits") {
                    if attrs.no_same_bits {
                        return Err(meta.error("this key is given twice"));
                    }
                    attrs.no_same_bits = true;
                } else {
                    return Err(meta.error(
                        "a component takes `storage`, `tracking`, `toggle`, `role`, `replicated` \
                         and `no_same_bits`",
                    ));
                }
                Ok(())
            })?;
        }
        attrs.check()?;
        Ok(attrs)
    }

    /// The combinations that cannot hold.
    fn check(&self) -> syn::Result<()> {
        let Some((TrackingKind::Chunks, span)) = self.tracking else {
            return Ok(());
        };
        if self.role == Some(RoleKind::Authored) {
            return Err(syn::Error::new(
                span,
                "`tracking = \"chunks\"` is refused on a type `authored`: the scene follows what \
                 it writes row by row, so such a type is marked by row in every build",
            ));
        }
        if self.replicated.is_some() {
            return Err(syn::Error::new(
                span,
                "`tracking = \"chunks\"` is refused on a type `replicated`: the network compares \
                 each row to what each machine acknowledged, so such a type is marked by row \
                 (adding the network module never makes a game fail to compile)",
            ));
        }
        Ok(())
    }
}

/// `#[derive(Component)]`.
pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    refuse_generics(input, "a component")?;
    let attrs = Attrs::read(input)?;
    let ty = &input.ident;
    let authored = attrs.role == Some(RoleKind::Authored);
    // A type `authored` copies its rows (the scene, a loading in bulk): `Clone`, said in our
    // words. Any other copies when it can, moves otherwise.
    let start = if authored {
        quote_spanned! {ty.span()=>
            ::t3dd_ecs::__support::AuthoredProbe::<#ty>::DECL
        }
    } else {
        quote!(::t3dd_ecs::__support::DeclProbe::<#ty>::DECL)
    };
    let storage = match attrs.storage {
        Some(StorageKind::Keyed) => quote!(.with_storage(::t3dd_ecs::Storage::Keyed)),
        Some(StorageKind::Dense) | None => quote!(),
    };
    let tracking = match attrs.tracking {
        Some((TrackingKind::Rows, _)) => quote!(.with_tracking(::t3dd_ecs::Tracking::Rows)),
        Some((TrackingKind::Chunks, _)) | None => quote!(),
    };
    let role = match attrs.role {
        Some(RoleKind::Authored) => quote!(.with_role(::t3dd_ecs::Role::Authored)),
        Some(RoleKind::Derived) => quote!(.with_role(::t3dd_ecs::Role::Derived)),
        Some(RoleKind::Runtime) | None => quote!(),
    };
    let toggle = attrs.toggle.then(|| quote!(.toggled()));
    let replicated = attrs.replicated.map(|_| quote!(.replicated()));
    let same_bits = if attrs.no_same_bits {
        quote!()
    } else {
        same_bits::implementation(input)?
    };
    Ok(quote! {
        const _: () = {
            use ::t3dd_ecs::__support::MovedDecl as _;
            impl ::t3dd_ecs::Component for #ty {
                const DECL: &'static ::t3dd_ecs::ComponentDecl = &#start
                    #storage #tracking #role #toggle #replicated;
            }
        };
        #same_bits
    })
}
