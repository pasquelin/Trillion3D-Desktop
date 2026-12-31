//! `#[derive(Component)]`: the static declaration of a type of component, written as a person
//! would write it with the constructors of `ComponentDecl` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.4, §4), and
//! its `SameBits` (`011-api-publique.md` precision 24 point 6). The attributes of the prediction, the classes of
//! state, the groups and the links (§3.17.1, §3.18 to §3.20, §3.22.3) are lot L6b's.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::meta::ParseNestedMeta;
use syn::{DeriveInput, Path};
use t3dd_macro_support::quoted_word;

use crate::names::{
    NameKeyRule, both, engine_check, flag, flag_at, refuse_generics, refuse_twice, text_of,
};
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

/// What `relation(…)` says, both rules written; where `ordered` is written, if it is; the key
/// of the type in `ecs.relation.on_target_destroyed.*`, if it gives one.
struct RelationAttrs {
    targets: TargetsKind,
    on_target_destroyed: DestroyedKind,
    ordered: Option<Span>,
    setting_key: Option<syn::LitStr>,
}

/// What `#[component(…)]` says, each key at most once.
#[derive(Default)]
struct Attrs {
    storage: Option<(StorageKind, Span)>,
    tracking: Option<(TrackingKind, Span)>,
    toggle: Option<Span>,
    /// Where `switched_off_at_birth` is written.
    switched_off_at_birth: Option<Span>,
    role: Option<RoleKind>,
    /// Where `role` is written.
    role_at: Option<Span>,
    replicated: bool,
    no_same_bits: bool,
    predicted: Option<Span>,
    cosmetic: Option<Span>,
    derived: Option<Span>,
    group_key: Option<Span>,
    relation: Option<(RelationAttrs, Span)>,
    replace_recorded: Option<Span>,
    /// The companion, and where `companion` is written.
    companion: Option<(Path, Span)>,
}

/// Reads `relation(targets = "…", on_target_destroyed = "…", ordered, setting_key = "…")`: the
/// two rules are written, never guessed.
fn relation(meta: &ParseNestedMeta) -> syn::Result<(RelationAttrs, Span)> {
    let span = meta.path.require_ident()?.span();
    if !meta.input.peek(syn::token::Paren) {
        return Err(meta.error(
            "`relation` takes its rules between parentheses: write `relation(targets = \"one\" \
             | \"many\", on_target_destroyed = \"remove\" | \"destroy_source\" | \
             \"keep_dangling\")`",
        ));
    }
    let mut targets = None;
    let mut on_target_destroyed = None;
    let mut ordered = None;
    let mut setting_key = None;
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("targets") {
            refuse_twice(targets.is_some(), &inner)?;
            targets = Some(quoted_word(
                &text_of(&inner)?,
                &[("one", TargetsKind::One), ("many", TargetsKind::Many)],
                "",
            )?);
        } else if inner.path.is_ident("on_target_destroyed") {
            refuse_twice(on_target_destroyed.is_some(), &inner)?;
            on_target_destroyed = Some(quoted_word(
                &text_of(&inner)?,
                &[
                    ("remove", DestroyedKind::Remove),
                    ("destroy_source", DestroyedKind::DestroySource),
                    ("keep_dangling", DestroyedKind::KeepDangling),
                ],
                "",
            )?);
        } else if inner.path.is_ident("ordered") {
            flag_at(&mut ordered, &inner)?;
        } else if inner.path.is_ident("setting_key") {
            refuse_twice(setting_key.is_some(), &inner)?;
            let key = text_of(&inner)?;
            SETTING_KEY_RULE.check(&key)?;
            setting_key = Some(key);
        } else {
            return Err(inner.error(
                "a link takes `targets`, `on_target_destroyed`, `ordered` and `setting_key`",
            ));
        }
        Ok(())
    })?;
    let (Some(targets), Some(on_target_destroyed)) = (targets, on_target_destroyed) else {
        return Err(syn::Error::new(
            span,
            "a link says its targets and its rule: `relation(targets = \"one\" | \"many\", \
             on_target_destroyed = \"remove\" | \"destroy_source\" | \"keep_dangling\")`",
        ));
    };
    let relation = RelationAttrs {
        targets,
        on_target_destroyed,
        ordered,
        setting_key,
    };
    Ok((relation, span))
}

/// Reads `companion = Type`: the type an entity receives with this one when it has none.
fn companion(meta: &ParseNestedMeta) -> syn::Result<(Path, Span)> {
    let span = meta.path.require_ident()?.span();
    if !meta.input.peek(syn::Token![=]) {
        return Err(meta.error("`companion` names a type: write `companion = Type`"));
    }
    let path: Path = meta.value()?.parse()?;
    Ok((path, span))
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
                    refuse_twice(attrs.storage.is_some(), &meta)?;
                    let span = meta.path.require_ident()?.span();
                    let kind = quoted_word(
                        &text_of(&meta)?,
                        &[("dense", StorageKind::Dense), ("keyed", StorageKind::Keyed)],
                        "",
                    )?;
                    attrs.storage = Some((kind, span));
                } else if meta.path.is_ident("tracking") {
                    refuse_twice(attrs.tracking.is_some(), &meta)?;
                    let span = meta.path.require_ident()?.span();
                    let kind = quoted_word(
                        &text_of(&meta)?,
                        &[
                            ("rows", TrackingKind::Rows),
                            ("chunks", TrackingKind::Chunks),
                        ],
                        "",
                    )?;
                    attrs.tracking = Some((kind, span));
                } else if meta.path.is_ident("role") {
                    refuse_twice(attrs.role.is_some(), &meta)?;
                    attrs.role_at = Some(meta.path.require_ident()?.span());
                    attrs.role = Some(quoted_word(
                        &text_of(&meta)?,
                        &[
                            ("authored", RoleKind::Authored),
                            ("runtime", RoleKind::Runtime),
                            ("derived", RoleKind::Derived),
                        ],
                        "",
                    )?);
                } else if meta.path.is_ident("toggle") {
                    flag_at(&mut attrs.toggle, &meta)?;
                } else if meta.path.is_ident("switched_off_at_birth") {
                    flag_at(&mut attrs.switched_off_at_birth, &meta)?;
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
                    refuse_twice(attrs.relation.is_some(), &meta)?;
                    attrs.relation = Some(relation(&meta)?);
                } else if meta.path.is_ident("replace_recorded") {
                    flag_at(&mut attrs.replace_recorded, &meta)?;
                } else if meta.path.is_ident("companion") {
                    refuse_twice(attrs.companion.is_some(), &meta)?;
                    attrs.companion = Some(companion(&meta)?);
                } else {
                    return Err(meta.error(
                        "a component takes `storage`, `tracking`, `toggle`, `role`, `replicated`, \
                         `no_same_bits`, `predicted`, `cosmetic`, `derived`, `group_key`, \
                         `relation`, `replace_recorded`, `companion` and \
                         `switched_off_at_birth`",
                    ));
                }
                Ok(())
            })?;
        }
        attrs.check()?;
        Ok(attrs)
    }

    /// The combinations that cannot hold and only the derivation sees. Those the freeze refuses
    /// too, the rules of shape, are asserted from the engine's own rule (`shape_checks`).
    fn check(&self) -> syn::Result<()> {
        if let (Some(span), None) = (self.switched_off_at_birth, self.toggle) {
            return Err(syn::Error::new(
                span,
                "a switch off at birth is a switch: write `toggle` too",
            ));
        }
        self.check_classes()?;
        self.check_link()?;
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

    /// The role: `derived` is the role `derived`.
    fn check_classes(&self) -> syn::Result<()> {
        if let (Some(derived), Some(role)) = (self.derived, self.role_at) {
            return Err(both(
                derived,
                role,
                "`derived` is the role `derived`: write `derived` or a `role`, not both",
            ));
        }
        Ok(())
    }

    /// A link lives in its store of pairs, outside the archetypes: no place nor marks of a
    /// column, refused on `relation` and on the key that says one. Its pairs are made and
    /// undone by records of their own, never replaced: `replace_recorded` is refused on it too.
    /// A companion is added in the move of the archetype: neither a link nor a keyed type has
    /// one.
    fn check_link(&self) -> syn::Result<()> {
        if let (Some((_, companion)), Some((StorageKind::Keyed, keyed))) =
            (&self.companion, self.storage)
        {
            return Err(both(
                *companion,
                keyed,
                "a companion is added in the move of the archetype: a keyed type moves no row, \
                 so it has none; take `companion` off, or keep the type in the columns",
            ));
        }
        let Some((_, link)) = self.relation else {
            return Ok(());
        };
        if let Some((_, span)) = &self.companion {
            return Err(both(
                link,
                *span,
                "a link lives outside the archetypes and moves no row: it has no companion; take \
                 `companion` off",
            ));
        }
        if let Some(span) = self.replace_recorded {
            return Err(both(
                link,
                span,
                "a link is made and undone by records of its own (`Relate`, `Unrelate`), never \
                 replaced: take `replace_recorded` off",
            ));
        }
        let said = self
            .storage
            .map(|(_, span)| ("storage", span))
            .or(self.tracking.map(|(_, span)| ("tracking", span)));
        if let Some((key, span)) = said {
            return Err(both(
                link,
                span,
                &format!(
                    "a link lives in its store of pairs, outside the archetypes: it has no \
                     column, so no `{key}`; take `{key}` off"
                ),
            ));
        }
        Ok(())
    }
}

/// The rules of shape the freeze holds too (`ShapeRule`), asserted from the engine's own rule
/// on the key in cause: the derivation and the freeze never part, and the refusal says the
/// freeze's words at the key (`006-systemes-ressources-et-couts.md` precision 24 point 38 (a)).
fn shape_checks(attrs: &Attrs, ty: &syn::Ident) -> TokenStream {
    let rule = |name: &str| {
        let name = quote::format_ident!("{name}");
        quote!(::t3dd_ecs::__support::ShapeRule::#name)
    };
    let keys = [
        (attrs.toggle, vec![rule("ToggleNotDense")]),
        (
            attrs.predicted,
            vec![rule("PredictedLink"), rule("PredictedNotDense")],
        ),
        (attrs.cosmetic, vec![rule("CosmeticNotLocal")]),
        (attrs.group_key, vec![rule("GroupKeyNotDense")]),
    ];
    keys.into_iter()
        .filter_map(|(span, rules)| span.map(|span| (span, rules)))
        .map(|(span, rules)| {
            quote_spanned! {span=>
                const _: () = ::t3dd_ecs::__support::refuse_shape(
                    <#ty as ::t3dd_ecs::Component>::DECL,
                    &[#(#rules),*],
                );
            }
        })
        .collect()
}

/// The rule of the key a link gives its setting (`setting_key`), said where it breaks.
const SETTING_KEY_RULE: NameKeyRule = NameKeyRule {
    what: "the key of a link in `ecs.relation.on_target_destroyed.*`",
    example: "`ties`, never `bond.ties`",
};

/// The check of the key a link gives its setting, in a constant, with the engine's grammar: its
/// length as its segment.
fn setting_key_check(relation: &RelationAttrs) -> Option<TokenStream> {
    relation
        .setting_key
        .as_ref()
        .map(|key| SETTING_KEY_RULE.engine_check(key))
}

/// The constructor of the declaration of a link of `relation`, for the type `ty`.
fn relation_decl(relation: &RelationAttrs, ty: &syn::Ident) -> TokenStream {
    let targets = match relation.targets {
        TargetsKind::Many => quote!(::t3dd_ecs::RelationTargets::Many),
        TargetsKind::One => quote!(::t3dd_ecs::RelationTargets::One),
    };
    let destroyed = match relation.on_target_destroyed {
        DestroyedKind::DestroySource => quote!(::t3dd_ecs::OnTargetDestroyed::DestroySource),
        DestroyedKind::KeepDangling => quote!(::t3dd_ecs::OnTargetDestroyed::KeepDangling),
        DestroyedKind::Remove => quote!(::t3dd_ecs::OnTargetDestroyed::Remove),
    };
    let link = match relation.ordered {
        // Placed on the key: a payload without its key of order is named there.
        Some(span) => quote_spanned!(span=> .with_ordered_relation::<#ty>(#targets, #destroyed)),
        None => quote!(.with_relation(::t3dd_ecs::RelationDecl::unordered(#targets, #destroyed))),
    };
    let key = relation
        .setting_key
        .as_ref()
        .map(|key| quote!(.with_relation_setting_key(#key)));
    quote!(#link #key)
}

/// The checks of a type `predicted`, at the type: `Copy`, said in the words of the world, and
/// never a type of the interface (`ecs.ui_type_predicted`).
fn predicted_checks(ty: &syn::Ident, span: Span) -> TokenStream {
    let ui = engine_check(
        span,
        &quote_spanned!(span=> !::t3dd_ecs::__support::declared_by_ui::<#ty>()),
        "a type of the interface (its stable name in the module of the interface, `UI_MODULE`) is \
         never `predicted` (`ecs.ui_type_predicted`): the interface lives out of the photo of the \
         world",
    );
    quote_spanned! {span=>
        const _: () = ::t3dd_ecs::__support::require_predicted::<#ty>();
        #ui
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
        Some((StorageKind::Keyed, _)) => quote!(.with_storage(::t3dd_ecs::Storage::Keyed)),
        Some((StorageKind::Dense, _)) | None => quote!(),
    };
    let tracking = match attrs.tracking {
        Some((TrackingKind::Rows, _)) => quote!(.with_tracking(::t3dd_ecs::Tracking::Rows)),
        // Written, it is kept whatever default the build gives (`013-surface-de-commande.md` precision 25 point 6).
        Some((TrackingKind::Chunks, _)) => quote!(.with_tracking(::t3dd_ecs::Tracking::Chunks)),
        None => quote!(),
    };
    let role = match attrs.role {
        Some(RoleKind::Authored) => quote!(.with_role(::t3dd_ecs::Role::Authored)),
        Some(RoleKind::Derived) => quote!(.with_role(::t3dd_ecs::Role::Derived)),
        None if attrs.derived.is_some() => quote!(.with_role(::t3dd_ecs::Role::Derived)),
        Some(RoleKind::Runtime) | None => quote!(),
    };
    let toggle = attrs.toggle.map(|_| quote!(.toggled()));
    let switched_off = attrs
        .switched_off_at_birth
        .map(|_| quote!(.switched_off_at_birth()));
    let shape_checks = shape_checks(&attrs, ty);
    let replicated = attrs.replicated.then(|| quote!(.replicated()));
    // The type itself, `Copy`: the photo of its rows is made for it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md
    // precision 75 point 3).
    let predicted = attrs
        .predicted
        .map(|span| quote_spanned!(span=> .predicted::<#ty>()));
    let predicted_checks = attrs.predicted.map(|span| predicted_checks(ty, span));
    let cosmetic = attrs.cosmetic.map(|_| quote!(.cosmetic()));
    let group_key = attrs
        .group_key
        .map(|span| quote_spanned!(span=> .with_group_key::<#ty>()));
    // Placed on the key: a type that cannot be compared bit by bit is named there.
    let replace_recorded = attrs
        .replace_recorded
        .map(|span| quote_spanned!(span=> .replace_recorded::<#ty>()));
    // Placed on the key: a companion that is no component, has no starting value, or breaks a
    // rule of a companion is named there.
    let companion = attrs
        .companion
        .as_ref()
        .map(|(path, span)| quote_spanned!(*span=> .with_companion::<#path>()));
    let setting_key_check = attrs
        .relation
        .as_ref()
        .and_then(|(relation, _)| setting_key_check(relation));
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
            #shape_checks
            #setting_key_check
            use ::t3dd_ecs::__support::MovedDecl as _;
            impl ::t3dd_ecs::Component for #ty {
                const DECL: &'static ::t3dd_ecs::ComponentDecl = &#start
                    #storage #tracking #role #toggle #switched_off #replicated #predicted #cosmetic
                    #group_key #relation #replace_recorded #companion;
            }
        };
        #same_bits
    })
}
