//! `#[derive(Component)]`: the static declaration of a type of component, written as a person
//! would write it with the constructors of `ComponentDecl` (docs/design/ecs.md §3.4, §4), and
//! its `SameBits` (amendment 24 point 6). The attributes of the prediction, the classes of
//! state, the groups and the links (§3.17.1, §3.18 to §3.20, §3.22.3) are lot L6b's.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::meta::ParseNestedMeta;
use syn::{DeriveInput, LitStr};

use crate::names::{flag, refuse_generics, refuse_twice};
use crate::same_bits;

/// Fixed (format): the name of the attribute the derivation reads, which an author writes.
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

/// How many targets a source holds through a link.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetsKind {
    One,
    Many,
}

/// What becomes of a link when its target is destroyed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DestroyedKind {
    Remove,
    DestroySource,
    KeepDangling,
}

/// What `relation(…)` says.
#[derive(Default)]
struct RelationAttrs {
    targets: Option<TargetsKind>,
    on_target_destroyed: Option<DestroyedKind>,
    ordered: bool,
}

/// What `#[component(…)]` says, each key at most once.
#[derive(Default)]
struct Attrs {
    storage: Option<StorageKind>,
    tracking: Option<(TrackingKind, Span)>,
    toggle: bool,
    role: Option<RoleKind>,
    replicated: bool,
    no_same_bits: bool,
    predicted: Option<Span>,
    cosmetic: Option<Span>,
    derived: Option<Span>,
    group_key: Option<Span>,
    relation: Option<(RelationAttrs, Span)>,
}

/// Reads a key without value, refused twice, keeping where it is written.
fn flag_at(slot: &mut Option<Span>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot, meta)?;
    *slot = Some(meta.path.require_ident()?.span());
    Ok(())
}

/// Reads `relation(targets = "…", on_target_destroyed = "…", ordered)`: the two rules are
/// written, never guessed.
fn relation(meta: &ParseNestedMeta) -> syn::Result<(RelationAttrs, Span)> {
    let span = meta.path.require_ident()?.span();
    let mut relation = RelationAttrs::default();
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("targets") {
            refuse_twice(&relation.targets, &inner)?;
            relation.targets = Some(word(
                &inner,
                &[("one", TargetsKind::One), ("many", TargetsKind::Many)],
            )?);
        } else if inner.path.is_ident("on_target_destroyed") {
            refuse_twice(&relation.on_target_destroyed, &inner)?;
            relation.on_target_destroyed = Some(word(
                &inner,
                &[
                    ("remove", DestroyedKind::Remove),
                    ("destroy_source", DestroyedKind::DestroySource),
                    ("keep_dangling", DestroyedKind::KeepDangling),
                ],
            )?);
        } else if inner.path.is_ident("ordered") {
            flag(&mut relation.ordered, &inner)?;
        } else {
            return Err(inner.error("a link takes `targets`, `on_target_destroyed` and `ordered`"));
        }
        Ok(())
    })?;
    if relation.targets.is_none() || relation.on_target_destroyed.is_none() {
        return Err(syn::Error::new(
            span,
            "a link says its targets and its rule: `relation(targets = \"one\" | \"many\", \
             on_target_destroyed = \"remove\" | \"destroy_source\" | \"keep_dangling\")`",
        ));
    }
    Ok((relation, span))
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
                    refuse_twice(&attrs.storage, &meta)?;
                    attrs.storage = Some(word(
                        &meta,
                        &[("dense", StorageKind::Dense), ("keyed", StorageKind::Keyed)],
                    )?);
                } else if meta.path.is_ident("tracking") {
                    refuse_twice(&attrs.tracking, &meta)?;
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
                    refuse_twice(&attrs.role, &meta)?;
                    attrs.role = Some(word(
                        &meta,
                        &[
                            ("authored", RoleKind::Authored),
                            ("runtime", RoleKind::Runtime),
                            ("derived", RoleKind::Derived),
                        ],
                    )?);
                } else if meta.path.is_ident("toggle") {
                    flag(&mut attrs.toggle, &meta)?;
                } else if meta.path.is_ident("replicated") {
                    flag(&mut attrs.replicated, &meta)?;
                } else if meta.path.is_ident("no_same_bits") {
                    flag(&mut attrs.no_same_bits, &meta)?;
                } else if meta.path.is_ident("predicted") {
                    flag_at(&mut attrs.predicted, &meta)?;
                } else if meta.path.is_ident("cosmetic") {
                    flag_at(&mut attrs.cosmetic, &meta)?;
                } else if meta.path.is_ident("derived") {
                    flag_at(&mut attrs.derived, &meta)?;
                } else if meta.path.is_ident("group_key") {
                    flag_at(&mut attrs.group_key, &meta)?;
                } else if meta.path.is_ident("relation") {
                    refuse_twice(&attrs.relation, &meta)?;
                    attrs.relation = Some(relation(&meta)?);
                } else {
                    return Err(meta.error(
                        "a component takes `storage`, `tracking`, `toggle`, `role`, `replicated`, \
                         `no_same_bits`, `predicted`, `cosmetic`, `derived`, `group_key` and \
                         `relation`",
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
        self.check_classes()?;
        self.check_places()?;
        let Some((TrackingKind::Chunks, span)) = self.tracking else {
            return Ok(());
        };
        if self.predicted.is_some() {
            return Err(syn::Error::new(
                span,
                "`tracking = \"chunks\"` is refused on a type `predicted`: the photo of a step \
                 copies the rows marked, so such a type is marked by row (adding the rollback \
                 never makes a game fail to compile)",
            ));
        }
        if self.role == Some(RoleKind::Authored) {
            return Err(syn::Error::new(
                span,
                "`tracking = \"chunks\"` is refused on a type `authored`: the scene follows what \
                 it writes row by row, so such a type is marked by row in every build",
            ));
        }
        if self.replicated {
            return Err(syn::Error::new(
                span,
                "`tracking = \"chunks\"` is refused on a type `replicated`: the network compares \
                 each row to what each machine acknowledged, so such a type is marked by row \
                 (adding the network module never makes a game fail to compile)",
            ));
        }
        Ok(())
    }

    /// The classes of the type: `derived` is its role; `cosmetic` is local to each machine.
    fn check_classes(&self) -> syn::Result<()> {
        if let Some(span) = self.derived
            && self.role.is_some()
        {
            return Err(syn::Error::new(
                span,
                "`derived` is the role `derived`: write `derived` or a `role`, not both",
            ));
        }
        if let Some(span) = self.cosmetic {
            let local = self.predicted.is_none()
                && !self.replicated
                && self.derived.is_none()
                && matches!(self.role, None | Some(RoleKind::Runtime));
            if !local {
                return Err(syn::Error::new(
                    span,
                    "a type `cosmetic` is local to each machine, of role `runtime`: never \
                     `predicted`, `replicated`, `authored` nor `derived`",
                ));
            }
        }
        Ok(())
    }

    /// Where the rows live: a type `predicted` or a group key is dense; a link lives in its
    /// store of pairs, outside the archetypes.
    fn check_places(&self) -> syn::Result<()> {
        let keyed = self.storage == Some(StorageKind::Keyed);
        if let Some(span) = self.predicted
            && keyed
        {
            return Err(syn::Error::new(
                span,
                "a type `predicted` is photographed by its columns: it is dense, never \
                 `storage = \"keyed\"`",
            ));
        }
        if let Some(span) = self.group_key
            && (keyed || self.relation.is_some())
        {
            return Err(syn::Error::new(
                span,
                "a group key orders the rows of an archetype: it is dense, never keyed nor a \
                 link",
            ));
        }
        if let Some((_, span)) = self.relation
            && (self.storage.is_some() || self.toggle)
        {
            return Err(syn::Error::new(
                span,
                "a link lives in its store of pairs, outside the archetypes: no `storage` nor \
                 `toggle`",
            ));
        }
        Ok(())
    }
}

/// The constructor of the declaration of a link of `relation`, for the type `ty`.
fn relation_decl(relation: &RelationAttrs, ty: &syn::Ident) -> TokenStream {
    let targets = match relation.targets {
        Some(TargetsKind::Many) => quote!(::t3dd_ecs::RelationTargets::Many),
        Some(TargetsKind::One) | None => quote!(::t3dd_ecs::RelationTargets::One),
    };
    let destroyed = match relation.on_target_destroyed {
        Some(DestroyedKind::DestroySource) => quote!(::t3dd_ecs::OnTargetDestroyed::DestroySource),
        Some(DestroyedKind::KeepDangling) => quote!(::t3dd_ecs::OnTargetDestroyed::KeepDangling),
        Some(DestroyedKind::Remove) | None => quote!(::t3dd_ecs::OnTargetDestroyed::Remove),
    };
    if relation.ordered {
        quote!(.with_ordered_relation::<#ty>(#targets, #destroyed))
    } else {
        quote! {
            .with_relation(::t3dd_ecs::RelationDecl {
                targets: #targets,
                on_target_destroyed: #destroyed,
                ordered: false,
            })
        }
    }
}

/// The checks of a type `predicted`, at the type: `Copy`, said in the words of the world, and
/// never a type of the interface (`ecs.ui_type_predicted`).
fn predicted_checks(ty: &syn::Ident, span: Span) -> TokenStream {
    quote_spanned! {span=>
        const _: () = ::t3dd_ecs::__support::require_predicted::<#ty>();
        const _: () = ::core::assert!(
            !::t3dd_ecs::__support::declared_by_ui::<#ty>(),
            "a type of the interface (its stable name in the module `ui`) is never `predicted` \
             (`ecs.ui_type_predicted`): the interface lives out of the photo of the world"
        );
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
    // The bound said once, at the type: what it misses is said in the words of the world.
    let authored_bound = authored.then(|| {
        quote_spanned! {ty.span()=>
            const _: () = ::t3dd_ecs::__support::require_authored::<#ty>();
        }
    });
    let storage = match attrs.storage {
        Some(StorageKind::Keyed) => quote!(.with_storage(::t3dd_ecs::Storage::Keyed)),
        Some(StorageKind::Dense) | None => quote!(),
    };
    let tracking = match attrs.tracking {
        Some((TrackingKind::Rows, _)) => quote!(.with_tracking(::t3dd_ecs::Tracking::Rows)),
        // Written, it is kept whatever default the build gives (amendment 25 point 6).
        Some((TrackingKind::Chunks, _)) => quote!(.with_tracking(::t3dd_ecs::Tracking::Chunks)),
        None => quote!(),
    };
    let role = match attrs.role {
        Some(RoleKind::Authored) => quote!(.with_role(::t3dd_ecs::Role::Authored)),
        Some(RoleKind::Derived) => quote!(.with_role(::t3dd_ecs::Role::Derived)),
        Some(RoleKind::Runtime) | None if attrs.derived.is_some() => {
            quote!(.with_role(::t3dd_ecs::Role::Derived))
        }
        Some(RoleKind::Runtime) | None => quote!(),
    };
    let toggle = attrs.toggle.then(|| quote!(.toggled()));
    let replicated = attrs.replicated.then(|| quote!(.replicated()));
    let predicted = attrs.predicted.map(|_| quote!(.predicted()));
    let predicted_checks = attrs.predicted.map(|span| predicted_checks(ty, span));
    let cosmetic = attrs.cosmetic.map(|_| quote!(.cosmetic()));
    let group_key = attrs
        .group_key
        .map(|span| quote_spanned!(span=> .with_group_key::<#ty>()));
    let relation = attrs
        .relation
        .as_ref()
        .map(|(relation, _)| relation_decl(relation, ty));
    let same_bits = if attrs.no_same_bits {
        quote!()
    } else {
        same_bits::implementation(input)?
    };
    Ok(quote! {
        const _: () = {
            #authored_bound
            #predicted_checks
            use ::t3dd_ecs::__support::MovedDecl as _;
            impl ::t3dd_ecs::Component for #ty {
                const DECL: &'static ::t3dd_ecs::ComponentDecl = &#start
                    #storage #tracking #role #toggle #replicated #predicted #cosmetic
                    #group_key #relation;
            }
        };
        #same_bits
    })
}
