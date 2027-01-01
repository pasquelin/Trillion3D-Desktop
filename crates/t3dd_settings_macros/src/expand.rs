//! What `#[derive(Settings)]` writes: the static declaration of the set (`SettingSetDecl`),
//! one `SettingDecl` per field, the `Default` of the set (where each default is written,
//! once), one `SettingRef` per field, and the `SettingSetValue` of the set, a `match` on the
//! rank of each field. Nothing is built at run time, nothing is looked up by name.
//!
//! What the tokens tell, the derivation checks at once: the rules of a declaration
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.3, §3.17, §3.18, §3.20), each refusal naming the setting and
//! the rule. What they do not tell (the kind of a field behind its type, the bounds and the
//! unit the reflection writes, the grammar of a name), the expansion asks the compiler through
//! constants of `t3dd_reflect`; a refusal there is a compile error whose text names the
//! setting.
//!
//! The items the expansion makes live in an anonymous constant: only `DECL` and the constants
//! of the fields are seen outside. Their names are long, so that an expression of `default =
//! …` written by the author, which sees the names of its own module, never meets one.

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Expr, Fields, GenericArgument, Ident, LitStr, PathArguments, Type};
use t3dd_macro_support::{Refusals, TextOrPath, check_at, local, optional};

use crate::attrs::{
    BoundExprs, DefaultAttr, GroupAttr, OnlyInWord, OriginKind, ReflectFieldAttrs,
    ReloadTargetAttr, ScopeWord, SelectsAttr, SetAttrs, SettingAttrs, SourceWord, TakesEffectAttr,
    WriterWord, description_by_macro, has_description,
};

/// The family whose settings never change the simulation (DEC-144): a setting of debugging
/// is never `simulation`.
const DEBUG_FAMILY: &str = "debug";
/// The family of the editor: never in the versioned project.
const EDITOR_FAMILY: &str = "editor";
/// The sources the family of the editor refuses: those of the versioned project.
const EDITOR_REFUSED_SOURCES: &[SourceWord] =
    &[SourceWord::Project, SourceWord::Platform, SourceWord::Scene];
/// The beginnings of the names of the settings that never come from the file for all the
/// projects (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 7), each with why: the settings of the
/// registry itself say how the files are read, and those of the tooling run on hosts that never
/// read that file.
const NEVER_ALL_PROJECTS: &[(&str, &str)] = &[
    (
        "setting.",
        "a setting of the registry itself never comes from the all-projects file: it says how \
         the files are read",
    ),
    (
        "dev.",
        "a setting of the tooling never comes from the all-projects file: the hosts of the \
         tooling never read it",
    ),
];
/// Why a setting of the simulation never comes from the file for all the projects.
const SIMULATION_NOT_ALL_PROJECTS: &str = "a simulation setting never comes from the \
                                           all-projects file: two people in one game would see \
                                           two worlds";
/// The beginnings of the names of the settings that take the file for all the projects without
/// the project: the preferences of the editor, its first use, and the looks of the controls, the
/// light and the compact ones too, the same preferences of appearance
/// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 7 and
/// `001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`).
const ALL_PROJECTS_WITHOUT_PROJECT: &[&str] = &[
    "editor.",
    "controls.look.",
    "controls.look_light.",
    "controls.look_compact.",
];

/// Why the setting `name` never comes from the file for all the projects, when it never does: a
/// setting of the registry, of the tooling or of the simulation. The one rule that both refuses
/// the source written and keeps it from being given by default.
fn all_projects_refusal(name: &str, simulation: bool) -> Option<&'static str> {
    NEVER_ALL_PROJECTS
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map(|(_, why)| *why)
        .or(simulation.then_some(SIMULATION_NOT_ALL_PROJECTS))
}

/// Whether the setting `name` takes the file for all the projects though its declaration does not
/// write it: the rule of the derivation, by its whole name. A setting that admits `project`, or a
/// preference of the editor, does; never one fixed by the build, nor one `all_projects_refusal`
/// refuses.
fn takes_all_projects_by_default(
    name: &str,
    written: &[SourceWord],
    simulation: bool,
    built: bool,
) -> bool {
    let wanted = written.contains(&SourceWord::Project)
        || ALL_PROJECTS_WITHOUT_PROJECT
            .iter()
            .any(|start| name.starts_with(start));
    wanted
        && !built
        && !written.contains(&SourceWord::AllProjects)
        && all_projects_refusal(name, simulation).is_none()
}

/// The segment of the name of a setting per key that each key replaces (`journal.level.*`).
const KEY_SEGMENT: &str = "*";
/// The name of the constant that holds the declaration of the set.
const DECL_CONSTANT: &str = "DECL";
/// The name of the constant that holds the texts of the declaration of the set.
const TEXTS_CONSTANT: &str = "DECL_TEXTS";
/// The name of the constant that holds the limits by a fact the set declares.
const FACT_LIMITS_CONSTANT: &str = "DECL_FACT_LIMITS";
/// What the name of the constant of the default of a field ends with.
const DEFAULT_SUFFIX: &str = "_DEFAULT";
/// What the name of the constant of the bounds of a field ends with.
const RANGE_SUFFIX: &str = "_RANGE";
/// The suffix of the constant of the bounds of a length.
const LENGTH_SUFFIX: &str = "_LENGTH";
/// What the name of the constant of the name of a field ends with.
const NAME_SUFFIX: &str = "_NAME";
/// Fixed (standard): the number types of the Rust language a setting admits (`SettingType`:
/// the integers of 8 to 64 bits and the two floats), the only types whose bounds the constant
/// `<FIELD>_RANGE` holds as a range of the type itself.
const NUMBER_TYPES: &[&str] = &[
    "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "f64",
];
/// Fixed (standard): the unsigned number types among them, which hold no negative bound.
const UNSIGNED_TYPES: &[&str] = &["u8", "u16", "u32", "u64"];
/// Fixed (standard): the type of the booleans of the Rust language, whose operators a constant
/// computes.
const BOOL_TYPE: &str = "bool";
/// Fixed (standard): the floating-point types of the Rust language, whose bounds are written
/// as floats.
const FLOAT_TYPES: &[&str] = &["f32", "f64"];
/// The containers whose value changes behind a shared reference: a read of a setting is a
/// plain load of a field, which they would make something else (§3.9). Refused by name when
/// written with their argument, which no closed choice takes: a choice of the author named
/// `Cell` passes. Any other such type (an atomic written alone, a type that hides one) is
/// refused by the checks of its type (`compile_checks`), which read no name. The raw cell of
/// the standard library is not listed: it is not shared between threads, which `Reflect` asks
/// of every set.
const INTERIOR_MUTABILITY: &[&str] = &[
    "Cell",
    "RefCell",
    "OnceCell",
    "LazyCell",
    "OnceLock",
    "LazyLock",
    "Mutex",
    "RwLock",
    "ReentrantLock",
    "Atomic",
    "AtomicCell",
    "AtomicPtr",
];
/// What the names of the atomics of the standard library begin with.
const ATOMIC: &str = "Atomic";
/// The crates of the standard library, the first segment of a path to one of its types.
const STANDARD_CRATES: &[&str] = &["std", "core"];
/// The container of an optional value.
const OPTION: &str = "Option";
/// The container of a list of settings.
const SETTING_LIST: &str = "SettingList";
/// The container of a setting per key.
const KEYED_SETTING: &str = "KeyedSetting";
/// The text type, refused per key: one value per key is a scalar.
const TEXT: &str = "String";

/// The path of the registry, as the expansion names it.
pub(crate) fn settings_crate() -> TokenStream {
    quote!(::t3dd_settings)
}

/// The path of the reflection, as the expansion names it.
fn reflect_crate() -> TokenStream {
    quote!(::t3dd_reflect)
}

/// What a field holds, by the last segment of its type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holder {
    /// One value.
    Plain,
    /// `Option<T>`.
    Optional,
    /// `SettingList<T>`.
    List,
    /// `KeyedSetting<T>`.
    Keyed,
}

/// The type behind invisible delimiters and parentheses.
fn bare(ty: &Type) -> &Type {
    match ty {
        Type::Group(group) => bare(&group.elem),
        Type::Paren(paren) => bare(&paren.elem),
        other => other,
    }
}

/// The last segment of the path of `ty`, and its first type argument.
fn last_segment(ty: &Type) -> Option<(&Ident, Option<&Type>)> {
    let Type::Path(path) = bare(ty) else {
        return None;
    };
    let segment = path.path.segments.last()?;
    let argument = match &segment.arguments {
        PathArguments::AngleBracketed(arguments) => {
            arguments.args.iter().find_map(|argument| match argument {
                GenericArgument::Type(inner) => Some(inner),
                _ => None,
            })
        }
        _ => None,
    };
    Some((&segment.ident, argument))
}

/// What `ty` holds, and the type of its item.
fn holder_of(ty: &Type) -> (Holder, Option<&Type>) {
    let Some((ident, item)) = last_segment(ty) else {
        return (Holder::Plain, None);
    };
    // One conversion of the name to text, then three comparisons.
    match ident.to_string().as_str() {
        OPTION => (Holder::Optional, item),
        SETTING_LIST => (Holder::List, item),
        KEYED_SETTING => (Holder::Keyed, item),
        _ => (Holder::Plain, None),
    }
}

/// The first type of interior mutability written in `ty`, looked for in every argument.
fn interior_mutability(ty: &Type) -> Option<&Ident> {
    match bare(ty) {
        Type::Path(path) => path.path.segments.iter().find_map(|segment| {
            // One text per segment: comparing the name to each word would write it each time.
            let name = segment.ident.to_string();
            let of_standard = || {
                let first = path.path.segments.first();
                path.path.segments.len() > 1
                    && first
                        .is_some_and(|first| STANDARD_CRATES.iter().any(|one| first.ident == one))
            };
            let with_argument = !segment.arguments.is_empty();
            if with_argument && INTERIOR_MUTABILITY.contains(&name.as_str())
                || name.starts_with(ATOMIC) && of_standard()
            {
                return Some(&segment.ident);
            }
            match &segment.arguments {
                PathArguments::AngleBracketed(arguments) => {
                    arguments.args.iter().find_map(|argument| match argument {
                        GenericArgument::Type(inner) => interior_mutability(inner),
                        _ => None,
                    })
                }
                _ => None,
            }
        }),
        Type::Array(array) => interior_mutability(&array.elem),
        Type::Slice(slice) => interior_mutability(&slice.elem),
        Type::Reference(reference) => interior_mutability(&reference.elem),
        Type::Ptr(pointer) => interior_mutability(&pointer.elem),
        Type::Tuple(tuple) => tuple.elems.iter().find_map(interior_mutability),
        _ => None,
    }
}

/// A setting as the expansion sees it.
struct SettingField<'a> {
    /// The field.
    ident: &'a Ident,
    /// Its type.
    ty: &'a Type,
    /// What it holds.
    holder: Holder,
    /// The type of its item, when it is a container.
    item: Option<&'a Type>,
    /// Its rank, in the set and in the reflection.
    rank: u16,
    /// The name of its field in the reflection.
    field_name: String,
    /// Where that name is written.
    field_name_span: Span,
    /// Its full name: `domain.field`, `domain.field.*` per key, or the name its `name = "…"`
    /// writes (`frame.family.*.budget_permille`).
    name: String,
    /// The segments that name writes between the domain and the field, its `*` aside
    /// (`family`), which the checks of the domain and of the field do not read; none without
    /// `name = "…"`.
    middle: Vec<String>,
    /// Its attributes.
    attrs: SettingAttrs,
    /// The bounds of its `range(…)` in the reflection, as written.
    range: Option<BoundExprs>,
    /// The bounds of its `length(…)` in the reflection, as written.
    length: Option<BoundExprs>,
}

/// Writes the derivation of a set of settings.
pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let owner = ident.to_string();
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a set of settings has no parameter: its declaration is one static table",
        ));
    }
    let named = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => named,
            _ => {
                return Err(syn::Error::new(
                    ident.span(),
                    "a set of settings is a structure with named fields: each field is one \
                     setting, named after it",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new(
                ident.span(),
                "a set of settings is a structure with named fields",
            ));
        }
    };
    let set = SetAttrs::read(&input.attrs)?;
    let Some(domain) = set.domain.clone() else {
        return Err(syn::Error::new(
            ident.span(),
            "a set of settings says its domain: `#[settings(domain = \"module\")]`",
        ));
    };
    let domain_text = domain.value();
    let mut refusals = Refusals::default();
    let mut fields = Vec::new();
    for (position, field) in named.named.iter().enumerate() {
        let Some(field_ident) = &field.ident else {
            continue;
        };
        let Ok(rank) = u16::try_from(position) else {
            refusals.at(
                field_ident.span(),
                format!("`{owner}` holds more settings than a rank of 16 bits numbers"),
            );
            break;
        };
        // An attribute that does not read is one refusal among the others: the next fields
        // are still checked, so that one compilation names every refusal.
        let (attrs, mut reflect) = match (
            SettingAttrs::read(&field.attrs),
            ReflectFieldAttrs::read(&field.attrs),
        ) {
            (Ok(attrs), Ok(reflect)) => (attrs, reflect),
            (attrs, reflect) => {
                for error in [attrs.err(), reflect.err()].into_iter().flatten() {
                    refusals.push(error);
                }
                continue;
            }
        };
        let (field_name, field_name_span) = match &reflect.rename {
            Some(rename) => (rename.value(), rename.span()),
            None => (field_ident.unraw().to_string(), field_ident.span()),
        };
        let (holder, item) = holder_of(&field.ty);
        let (name, middle) = setting_name(
            (&domain_text, &owner),
            &field_name,
            holder,
            attrs.name.as_ref(),
            &mut refusals,
        );
        let setting = SettingField {
            ident: field_ident,
            ty: &field.ty,
            holder,
            item,
            rank,
            field_name,
            field_name_span,
            name,
            middle,
            attrs,
            range: reflect.range.take(),
            length: reflect.length.take(),
        };
        check_field(&setting, &reflect, &field.attrs, &owner, &mut refusals);
        fields.push(setting);
    }
    check_associated_names(ident, &fields, &mut refusals);
    // A setting marked `admin` is in no group of render levels: its own group, or the set's.
    for field in &fields {
        if let Some(admin) = field.attrs.admin
            && matches!(
                field.attrs.group.as_ref().or(set.group.as_ref()),
                Some(GroupAttr::Named(_))
            )
        {
            refusals.at(
                admin,
                format!(
                    "the setting `{}` is marked `admin` in a named group: a setting marked admin \
                     has group = none: no profile of a group may set it",
                    field.name
                ),
            );
        }
    }
    if set.group.is_none() {
        for field in fields.iter().filter(|field| field.attrs.group.is_none()) {
            refusals.at(
                field.ident.span(),
                format!(
                    "the setting `{}` has no group of render levels: say it on the set or on \
                     the field, `group = \"<group>\"` or `group = none`",
                    field.name
                ),
            );
        }
    }
    refusals.finish()?;
    Ok(write_set(input, &set, &domain, &fields))
}

/// Checks one setting against the rules a declaration follows; each refusal names the
/// setting and the rule.
fn check_field(
    field: &SettingField,
    reflect: &ReflectFieldAttrs,
    attrs: &[syn::Attribute],
    owner: &str,
    refusals: &mut Refusals,
) {
    let name = &field.name;
    let span = field.ident.span();
    let family = field.name.split('.').next().unwrap_or_default();
    if let Some(at) = reflect.skip {
        refusals.at(
            at,
            format!(
                "every field of a set is a setting: `skip` would take `{name}` out of the \
                 reflection; move what is not a setting out of `{owner}`"
            ),
        );
    }
    if let Some(at) = reflect.default {
        refusals.at(
            at,
            format!(
                "the default of `{name}` is written once, in `#[setting(default = …)]`: the \
                 reflection takes the `Default` the derivation writes"
            ),
        );
    }
    let constant = constant_name(field.ident);
    if constant == DECL_CONSTANT {
        refusals.at(
            span,
            format!(
                "the field `{}` would make the constant `{constant}`, which holds the \
                 declaration of the set, `{owner}::{DECL_CONSTANT}`: rename the field",
                field.ident
            ),
        );
    }
    let described = has_description(attrs);
    if !described && let Some(at) = description_by_macro(attrs) {
        refusals.at(
            at,
            format!(
                "the description of the setting `{name}` is given by a macro, which the \
                 derivation cannot read: write it in a `///` comment"
            ),
        );
    } else if !described {
        refusals.at(
            span,
            format!(
                "the setting `{name}` has no description: write a `///` comment, in English, \
                 for an author and for an agent"
            ),
        );
    }
    let attrs = &field.attrs;
    let Some(written_at) = attrs.written_at else {
        refusals.at(
            span,
            format!(
                "the field `{}` of `{owner}` is not declared: every field of a set is a setting, \
                 `#[setting(default = …, origin = \"…\", sources = \"…\", writer = …)]`",
                field.field_name
            ),
        );
        return;
    };
    check_type(field, refusals);
    match &attrs.default {
        None => refusals.at(
            written_at,
            format!("the setting `{name}` has no default: `default = …`, written once, here"),
        ),
        Some(default) => {
            if !matches!(default.value, DefaultAttr::Derived { .. }) && attrs.machine_none.is_none()
            {
                refusals.at(
                    default.span,
                    format!(
                        "the setting `{name}` has a fixed default without `machine = none` \
                         (DEC-105): say that the right value does not depend on the machine, or \
                         derive the default from the facts of the machine, \
                         `default = derived(rule, reads = [\"…\"])`"
                    ),
                );
            }
        }
    }
    if attrs.origin.is_none() {
        refusals.at(
            written_at,
            format!(
                "the setting `{name}` does not say where its default comes from: `origin = \
                 \"measure: …\"`, `\"standard: …\"`, `\"fact: …\"`, `\"reasoning: …\"`…"
            ),
        );
    }
    if attrs.writer.is_none() {
        refusals.at(
            written_at,
            format!(
                "the setting `{name}` does not say who may change it in a shipped game: \
                 `writer = player` or `writer = author`"
            ),
        );
    }
    let scope = attrs
        .scope
        .as_ref()
        .map_or(ScopeWord::Global, |scope| scope.value);
    // A setting fixed by the build is in no file: it needs no source, and says none.
    let built = matches!(
        attrs.takes_effect.as_ref().map(|effect| &effect.value),
        Some(TakesEffectAttr::Build { .. })
    );
    match &attrs.sources {
        None if built => {}
        Some(sources) if built => refusals.at(
            sources.span,
            format!(
                "the setting `{name}` is fixed by the build: no file sets it, it declares no \
                 source; remove `sources`"
            ),
        ),
        None => refusals.at(
            written_at,
            format!(
                "the setting `{name}` admits no source besides its default: it would be a \
                 constant; `sources = \"project, session\"`…"
            ),
        ),
        Some(sources) => {
            if sources.value.contains(&SourceWord::Scene) {
                match scope {
                    ScopeWord::Track => {}
                    ScopeWord::User => refusals.at(
                        sources.span,
                        format!(
                            "the setting `{name}` is per user profile: a scene sets nothing of a \
                             person, the source `scene` is refused with `scope = user`"
                        ),
                    ),
                    ScopeWord::Global | ScopeWord::Output => refusals.at(
                        sources.span,
                        format!(
                            "the setting `{name}` takes the source `scene` without `scope = \
                             track`: only a value per world comes from the scene of a world \
                             (setting.not_per_track)"
                        ),
                    ),
                }
            }
            if sources.value.contains(&SourceWord::AllProjects) {
                if let Some(why) = all_projects_refusal(name, attrs.simulation.is_some()) {
                    refusals.at(
                        sources.span,
                        format!("the setting `{name}` takes the source `all_projects`: {why}"),
                    );
                }
                // The file for all the projects is never read by a shipped game, a headless
                // host or the CI: alone, it would leave them a constant.
                if sources.value.len() == 1 {
                    refusals.at(
                        sources.span,
                        format!(
                            "the setting `{name}` takes the source `all_projects` alone: a shipped \
                             game, the CI and a server never read it; add `session`, `user` or \
                             `project`"
                        ),
                    );
                }
            }
            if family == EDITOR_FAMILY {
                for refused in EDITOR_REFUSED_SOURCES
                    .iter()
                    .filter(|source| sources.value.contains(source))
                {
                    refusals.at(
                        sources.span,
                        format!(
                            "the setting `{name}` of the family `{EDITOR_FAMILY}.*` takes the \
                             source `{}`: the editor is never in the versioned project, its \
                             settings come from the user and the session \
                             (setting.source_not_allowed)",
                            refused.name()
                        ),
                    );
                }
            }
        }
    }
    if let Some(simulation) = attrs.simulation {
        if scope != ScopeWord::Track {
            refusals.at(
                simulation,
                format!(
                    "the setting `{name}` changes the simulation without `scope = track` \
                     (DEC-136): a setting of the simulation is per world, replayed from the \
                     record and imposed on a world that does not decide"
                ),
            );
        }
        if family == DEBUG_FAMILY {
            refusals.at(
                simulation,
                format!(
                    "the setting `{name}` of the family `{DEBUG_FAMILY}.*` is marked \
                     `simulation`: debugging never changes the simulation (DEC-144)"
                ),
            );
        }
    }
    if let Some(admin) = attrs.admin
        && scope != ScopeWord::Global
    {
        refusals.at(
            admin,
            format!(
                "the setting `{name}` is marked `admin` without `scope = global`: a setting \
                 marked admin is global: one value for the host"
            ),
        );
    }
    if let Some(takes_effect) = &attrs.takes_effect {
        let reason = match &takes_effect.value {
            TakesEffectAttr::NextBoundary => None,
            TakesEffectAttr::Reload { reason, .. } | TakesEffectAttr::Build { reason, .. } => {
                Some(reason)
            }
        };
        if let Some(reason) = reason
            && reason
                .as_ref()
                .is_none_or(|reason| reason.value().trim().is_empty())
        {
            refusals.at(
                takes_effect.span,
                format!(
                    "the setting `{name}` waits for a reload or a build without saying why: \
                     `reason = \"…\"`"
                ),
            );
        }
        if let TakesEffectAttr::Build { value, .. } = &takes_effect.value {
            if value.is_none() {
                refusals.at(
                    takes_effect.span,
                    format!(
                        "the setting `{name}` is fixed by the build without saying the value this \
                         build was compiled with, which every reader of the setting is shown: \
                         `build(value = …, reason = \"…\")`"
                    ),
                );
            }
            if let Some(DefaultAttr::ByHost { .. } | DefaultAttr::Derived { .. }) =
                attrs.default_rule()
            {
                refusals.at(
                    takes_effect.span,
                    format!(
                        "the setting `{name}` is fixed by the build: its default is the one value \
                         a build takes when it says nothing, never by host nor derived"
                    ),
                );
            }
        }
    }
    if let Some(limit) = &attrs.fact_limit {
        if field.holder == Holder::Keyed {
            refusals.at(
                limit.span,
                format!(
                    "the setting per key `{name}` takes a limit by a fact: no setting per key has \
                     one; bound each value with `range(…)`"
                ),
            );
        }
        if matches!(
            attrs.takes_effect.as_ref().map(|effect| &effect.value),
            Some(TakesEffectAttr::Build { .. })
        ) {
            refusals.at(
                limit.span,
                format!(
                    "the setting `{name}` is fixed by the build and takes a limit by a fact: a \
                     build is made before the machine is known; take `fact_limit` out"
                ),
            );
        }
        for fact in limit.value.sides() {
            if fact.value().contains('*') {
                refusals.at(
                    fact.span(),
                    format!(
                        "the limit `{}` of the setting `{name}` is a family of facts: a limit is \
                         one number, name one whole fact, e.g. `memory.allowed_bytes`",
                        fact.value()
                    ),
                );
            }
        }
    }
    for former in attrs.renamed_from.iter().flatten() {
        // A `*` inside a segment of the former name of a setting without key is left to the
        // grammar of names, which refuses it at compile time.
        match (
            field.holder == Holder::Keyed,
            cut_name(&former.value()).place,
        ) {
            (true, KeyPlace::One) | (false, KeyPlace::Absent | KeyPlace::InsideSegment) => {}
            (true, _) => refusals.at(
                former.span(),
                format!(
                    "the former name `{}` of the setting per key `{name}` does not hold one \
                     `*`, a whole segment, wherever it is (first, in the middle or last): each \
                     key replaces its `*`, as in the name, otherwise every key would read the \
                     same former name",
                    former.value()
                ),
            ),
            (false, _) => refusals.at(
                former.span(),
                format!(
                    "the former name `{}` of the setting `{name}` holds a segment `*`: only a \
                     setting per key takes a former name with a `*`, where its key goes",
                    former.value()
                ),
            ),
        }
    }
    // The replacement of a setting per key is one setting, or a setting per key: a `*` more,
    // or one inside a segment, is refused here as for a former name.
    if field.holder == Holder::Keyed
        && let Some((replaced_by, _)) = &attrs.deprecated
        && matches!(
            cut_name(&replaced_by.value()).place,
            KeyPlace::Several | KeyPlace::InsideSegment
        )
    {
        refusals.at(
            replaced_by.span(),
            format!(
                "the replacement `{}` of the setting per key `{name}` holds more than one `*`, \
                 or a `*` inside a segment: a setting per key gives way to one setting, without \
                 `*`, or to a setting per key, whose one `*` is a whole segment, wherever it is",
                replaced_by.value()
            ),
        );
    }
    match (field.holder, &attrs.keys) {
        (Holder::Keyed, None) => refusals.at(
            written_at,
            format!(
                "the setting per key `{name}` does not name its set of keys, known at the \
                 freeze: `keys = \"<set of keys>\"`"
            ),
        ),
        (Holder::Plain | Holder::Optional | Holder::List, Some(keys)) => refusals.at(
            keys.span(),
            format!(
                "the setting `{name}` names a set of keys but holds one value: a setting per \
                 key is a field `KeyedSetting<T>`"
            ),
        ),
        _ => {}
    }
    if let (Holder::Keyed, Some(length)) = (field.holder, &field.length) {
        refusals.at(
            length.least.span(),
            format!(
                "the setting per key `{name}` bounds a length: each key holds one value, and the \
                 number of keys comes from its set of keys; bound each value with `range(…)`"
            ),
        );
    }
}

/// Checks the type of a setting: the closed list of `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3, as far as the tokens
/// tell. The rest is the bound `SettingType`, and the kind the registry reads at its freeze.
fn check_type(field: &SettingField, refusals: &mut Refusals) {
    let name = &field.name;
    if let Some(cell) = interior_mutability(field.ty) {
        refusals.at(
            cell.span(),
            format!(
                "the setting `{name}` holds `{cell}`, whose value changes behind a shared \
                 reference: a read of a setting is a plain load of a field"
            ),
        );
        return;
    }
    let Some(item) = field.item else {
        return;
    };
    let (inner, _) = holder_of(item);
    let refusal = match (field.holder, inner) {
        (Holder::Optional, Holder::Optional) => {
            Some("an optional setting holds one value or none, never an optional one")
        }
        (Holder::Optional, Holder::List) => {
            Some("an optional setting holds no list: an empty list already says none")
        }
        (Holder::Optional | Holder::List, Holder::Keyed) => {
            Some("a setting per key is a field of the set, never inside another value")
        }
        (Holder::List, Holder::Optional | Holder::List) => {
            Some("a list of settings holds values of one admitted type, not containers")
        }
        (Holder::Keyed, Holder::Optional | Holder::List | Holder::Keyed) => Some(
            "a setting per key holds one scalar per key, never a container: a write of a \
                 key after the freeze allocates nothing",
        ),
        (Holder::Keyed, Holder::Plain)
            if last_segment(item).is_some_and(|(ident, _)| ident == TEXT) =>
        {
            Some(
                "a setting per key holds one scalar per key, never a text: a write of a key \
                 after the freeze allocates nothing",
            )
        }
        _ => None,
    };
    if let Some(refusal) = refusal {
        refusals.at(item.span(), format!("the setting `{name}`: {refusal}"));
    }
}

/// A group of render levels, as `GroupName`.
fn group_name(s: &TokenStream, group: &GroupAttr) -> TokenStream {
    match group {
        GroupAttr::None => quote!(#s::GroupName::None),
        GroupAttr::Named(name) => quote!(#s::GroupName::Named(#name)),
    }
}

/// `text` without its last segment `*` (`gpu.*` gives `gpu`), when it ends with one: a family
/// of names.
fn without_key_segment(text: &str) -> Option<&str> {
    text.strip_suffix(KEY_SEGMENT)?.strip_suffix('.')
}

/// Where a dotted name places a key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyPlace {
    /// No `*`.
    Absent,
    /// One segment `*`: the name of a setting per key.
    One,
    /// Several segments `*`.
    Several,
    /// A `*` with other characters in its segment (`family_*`).
    InsideSegment,
}

/// A dotted name cut once: where it places a key, and what it is without it. The one reading
/// of the `*` of a name, a former name or a replacement.
struct NameCut<'a> {
    /// Where the name places a key.
    place: KeyPlace,
    /// Its segments, in order, each segment `*` aside.
    words: Vec<&'a str>,
}

/// `text` cut once, in one pass over its segments.
fn cut_name(text: &str) -> NameCut<'_> {
    let mut place = KeyPlace::Absent;
    let mut words = Vec::new();
    for segment in text.split('.') {
        if segment == KEY_SEGMENT {
            place = match place {
                KeyPlace::Absent => KeyPlace::One,
                KeyPlace::One | KeyPlace::Several => KeyPlace::Several,
                KeyPlace::InsideSegment => KeyPlace::InsideSegment,
            };
        } else {
            if segment.contains(KEY_SEGMENT) {
                place = KeyPlace::InsideSegment;
            }
            words.push(segment);
        }
    }
    NameCut { place, words }
}

/// The full name of the setting `field_name` of the set `owner` in `domain`, and the segments
/// it writes between the domain and the field: `domain.field` and `domain.field.*` per key
/// write none; the name `written` by `name = "…"`, which places the key of a setting per key
/// elsewhere (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`, point 4), may. A written name that
/// breaks its rule is refused, and the setting keeps the name it has without it, which its
/// other refusals say.
fn setting_name(
    (domain, owner): (&str, &str),
    field_name: &str,
    holder: Holder,
    written: Option<&LitStr>,
    refusals: &mut Refusals,
) -> (String, Vec<String>) {
    let mut name = format!("{domain}.{field_name}");
    if holder == Holder::Keyed {
        name.push('.');
        name.push_str(KEY_SEGMENT);
    }
    let Some(written) = written else {
        return (name, Vec::new());
    };
    let text = written.value();
    let read = if holder == Holder::Keyed {
        read_keyed_name(&text, (domain, owner), field_name)
    } else {
        Err(format!(
            "the setting `{name}` is not a setting per key: `name` places the key of a setting \
             per key (a field `KeyedSetting<T>` with `keys = \"…\"`); any other setting is named \
             after its domain and its field, renamed by `#[reflect(rename = \"…\")]`"
        ))
    };
    match read {
        Ok(middle) => (text, middle),
        Err(refusal) => {
            refusals.at(written.span(), refusal);
            (name, Vec::new())
        }
    }
}

/// The segments `text`, written by `name = "…"` on the setting per key `field_name` of the set
/// `owner` in `domain`, writes between the domain and the field (`family` in
/// `frame.family.*.budget_permille`), when it holds one `*`, a whole segment, starts with the
/// domain and, once its `*` is taken out, ends with the field; otherwise its refusal, which
/// says what to write, made only then.
fn read_keyed_name(
    text: &str,
    (domain, owner): (&str, &str),
    field_name: &str,
) -> Result<Vec<String>, String> {
    let refused = |rule: &str, then: &str| {
        Err(format!(
            "the name `{text}` of the setting per key `{field_name}` of `{owner}` {rule}, e.g. \
             `{domain}.{KEY_SEGMENT}.{field_name}`{then}"
        ))
    };
    let cut = cut_name(text);
    match cut.place {
        KeyPlace::One => {}
        KeyPlace::Several => {
            return refused(
                "holds more than one `*`: one key per setting, one `*`, a whole segment",
                "",
            );
        }
        KeyPlace::InsideSegment => {
            return refused(
                "holds a `*` inside a segment: the `*` is a whole segment, between two dots or \
                 at the end",
                "",
            );
        }
        KeyPlace::Absent => {
            return refused(
                "has no `*`: write where each key goes, a whole segment",
                "; without `name`, the key goes at the end",
            );
        }
    }
    if after_domain(text, domain).is_none() {
        return refused(
            &format!(
                "does not start with the domain `{domain}` of the set, then a dot: write the full \
                 name"
            ),
            "",
        );
    }
    // The words of the domain come first; the field is the last word, after them.
    // `after_domain` has just checked the domain as text: its words are skipped by their count.
    let middle = cut
        .words
        .split_last()
        .filter(|(last, _)| **last == field_name)
        .and_then(|(_, before)| before.get(domain.split('.').count()..));
    match middle {
        Some(middle) => Ok(middle.iter().map(|word| (*word).to_owned()).collect()),
        None => refused(
            &format!("does not end with its field `{field_name}` once its `*` is taken out"),
            "; to change the last word, rename the field (`#[reflect(rename = \"…\")]`)",
        ),
    }
}

/// What `text` writes after the domain `domain` and its dot, when it starts with them.
fn after_domain<'a>(text: &'a str, domain: &str) -> Option<&'a str> {
    text.strip_prefix(domain)?.strip_prefix('.')
}

/// What a dotted name admits besides the segments of the grammar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NameForm {
    /// Nothing: a name of one setting.
    Plain,
    /// A last segment `*`: a family of names a rule reads (`gpu.*`).
    Family,
    /// One segment `*`, wherever it is: a name of a setting per key (`kit.former_level.*`,
    /// `frame.family.*.budget_permille`).
    PerKey,
}

/// The check that the constant `path` a derived default of the setting `name` reads holds a
/// name of a fact or a setting: one segment `[a-z][a-z0-9_]*`, or several joined by dots. A
/// family (`gpu.*`) is written, not named by a constant.
fn named_read_check(path: &syn::Path, name: &str) -> TokenStream {
    let r = reflect_crate();
    let shown = text_of(&path.to_token_stream());
    check_at(
        path.span(),
        &quote!(
            #r::derive_support::is_name_segment(#path) || #r::derive_support::is_stable_name(#path)
        ),
        &format!(
            "the read `{shown}` of the setting `{name}` holds no name of a fact or a setting: \
             segments `[a-z][a-z0-9_]*` joined by dots (a family is written, `\"domain.*\"`)"
        ),
    )
}

/// The checks that each segment of a dotted `text` follows the grammar of a name, besides what
/// its `form` admits.
fn name_checks(text: &LitStr, form: NameForm, refusal: &str) -> TokenStream {
    let value = text.value();
    // A name per key reaches here with one `*` at most, a whole segment: more is refused at
    // the expansion (`check_field`).
    let condition = match form {
        NameForm::Plain => segments_condition(value.split('.')),
        NameForm::Family => {
            segments_condition(without_key_segment(&value).unwrap_or(&value).split('.'))
        }
        NameForm::PerKey => segments_condition(cut_name(&value).words),
    }
    .unwrap_or_else(|| quote!(false));
    check_at(text.span(), &condition, refusal)
}

/// The condition that each of `segments` follows the grammar of a name; none without a
/// segment.
fn segments_condition<S: ToTokens>(segments: impl IntoIterator<Item = S>) -> Option<TokenStream> {
    let r = reflect_crate();
    segments
        .into_iter()
        .map(|segment| quote!(#r::derive_support::is_name_segment(#segment)))
        .reduce(|all, one| quote!(#all && #one))
}

/// The check that `text`, a name of one segment, follows the grammar of a name whole: a dot
/// in it is refused (`001-socle-du-moteur-et-reglages/186-reglages-decision-011-validation.md`, point 10).
fn segment_check(text: &LitStr, refusal: &str) -> TokenStream {
    let r = reflect_crate();
    check_at(
        text.span(),
        &quote!(#r::derive_support::is_name_segment(#text)),
        refusal,
    )
}

/// The constant name of the field `ident`: its name in capitals.
fn constant_name(ident: &Ident) -> Ident {
    format_ident!(
        "{}",
        ident.unraw().to_string().to_uppercase(),
        span = ident.span()
    )
}

/// The name of a constant of the field `ident`: its name in capitals, then `suffix`.
fn suffixed_name(ident: &Ident, suffix: &str) -> Ident {
    format_ident!("{}{suffix}", constant_name(ident), span = ident.span())
}

/// Whether a constant can hold `expr` whatever its type: literals, paths (a constant, a
/// variant), operators, casts, indexing, a field, a tuple, an array, and the constructor of a
/// variant or of a tuple structure (`Some(4)`), whose name starts with a capital. A call of a
/// function, a method or a macro may not be constant: a default written so has no constant
/// `<FIELD>_DEFAULT`, and the code reads the `Default` of the set.
fn holds_in_a_constant(expr: &Expr) -> bool {
    match expr {
        Expr::Lit(_) | Expr::Path(_) => true,
        Expr::Unary(unary) => {
            !matches!(unary.op, syn::UnOp::Deref(_)) && holds_in_a_constant(&unary.expr)
        }
        Expr::Binary(binary) => {
            holds_in_a_constant(&binary.left) && holds_in_a_constant(&binary.right)
        }
        Expr::Paren(paren) => holds_in_a_constant(&paren.expr),
        Expr::Group(group) => holds_in_a_constant(&group.expr),
        Expr::Cast(cast) => holds_in_a_constant(&cast.expr),
        Expr::Index(index) => holds_in_a_constant(&index.expr) && holds_in_a_constant(&index.index),
        Expr::Field(field) => holds_in_a_constant(&field.base),
        Expr::Tuple(tuple) => tuple.elems.iter().all(holds_in_a_constant),
        Expr::Array(array) => array.elems.iter().all(holds_in_a_constant),
        Expr::Call(call) => {
            let constructor = match call.func.as_ref() {
                Expr::Path(path) => path.path.segments.last().is_some_and(|segment| {
                    segment.ident.to_string().starts_with(char::is_uppercase)
                }),
                _ => false,
            };
            constructor && call.args.iter().all(holds_in_a_constant)
        }
        _ => false,
    }
}

/// The type of the value a default of `field` writes: the item for a setting per key (each key
/// starts from it), the type of the field otherwise.
fn default_type<'a>(field: &SettingField<'a>) -> &'a Type {
    match (field.holder, field.item) {
        (Holder::Keyed, Some(item)) => item,
        _ => field.ty,
    }
}

/// Whether `expr` holds an operator anywhere: what a constant computes for a number or a
/// boolean only, the operators of the other types admitted (a vector of the maths) being no
/// constant functions
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 42 (c)). An index or a field of a constant is no operator: a constant reads it for any
/// type (`ColorSpace::KNOWN[0]`).
fn has_operator(expr: &Expr) -> bool {
    match expr {
        Expr::Unary(_) | Expr::Binary(_) => true,
        Expr::Paren(paren) => has_operator(&paren.expr),
        Expr::Group(group) => has_operator(&group.expr),
        Expr::Cast(cast) => has_operator(&cast.expr),
        Expr::Index(index) => has_operator(&index.expr) || has_operator(&index.index),
        Expr::Field(field) => has_operator(&field.base),
        Expr::Tuple(tuple) => tuple.elems.iter().any(has_operator),
        Expr::Array(array) => array.elems.iter().any(has_operator),
        Expr::Call(call) => call.args.iter().any(has_operator),
        _ => false,
    }
}

/// Whether `ty` is a number of the language a setting admits, or a boolean.
fn number_or_bool(ty: &Type) -> bool {
    // An optional one too: `Some(-4)` holds in a constant of an `Option<i16>`
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 48 (b)).
    if let Some((ident, Some(inner))) = last_segment(ty)
        && ident == OPTION
    {
        return number_or_bool(inner);
    }
    number_type(ty).is_some()
        || matches!(bare(ty), Type::Path(path) if path.path.is_ident(BOOL_TYPE))
}

/// The constant of the default of `field`, `<FIELD>_DEFAULT`, when its default is one value a
/// constant holds (`holds_in_a_constant`), and, when it holds an operator, is a number or a
/// boolean: its name, its type and its value. None for a default by
/// host (two values) or derived (a rule on the machine).
fn default_constant<'a>(field: &'a SettingField) -> Option<(Ident, &'a Type, &'a Expr)> {
    let ty = default_type(field);
    match field.attrs.default_rule() {
        Some(DefaultAttr::Value(expr))
            if holds_in_a_constant(expr) && (!has_operator(expr) || number_or_bool(ty)) =>
        {
            Some((suffixed_name(field.ident, DEFAULT_SUFFIX), ty, expr))
        }
        _ => None,
    }
}

/// The name of the number type `ty`, when it is one of the language's.
fn number_type(ty: &Type) -> Option<&'static str> {
    let Type::Path(path) = bare(ty) else {
        return None;
    };
    let segment = path.path.segments.last()?;
    if !segment.arguments.is_empty() {
        return None;
    }
    let name = segment.ident.to_string();
    NUMBER_TYPES.iter().copied().find(|number| *number == name)
}

/// One bound of a range of the number type `number`, as the constant writes it: an integer
/// written for a float becomes a float; a named bound takes the type by a cast, which the
/// reflection has checked it fits; any other form, `None`.
fn range_bound(expr: &Expr, ty: &Type, number: &str) -> Option<TokenStream> {
    let float = FLOAT_TYPES.contains(&number);
    match expr {
        // A written integer the type does not hold gives no constant: the refusal of the reflection
        // is said first
        // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
        // point 42 (c)).
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(int),
            ..
        }) if !float && !fits(int, number, false) => None,
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(_),
            expr: inner,
            ..
        }) if UNSIGNED_TYPES.contains(&number) || negative_overflows(inner, number) => None,
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(int),
            ..
        }) => Some(if float {
            let text = format!("{}.0", int.base10_digits());
            let float = syn::LitFloat::new(&text, int.span());
            quote!(#float)
        } else {
            let int = unsuffixed_int(int);
            quote!(#int)
        }),
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Float(written),
            ..
        }) => float.then(|| {
            // Rewritten only when it bears a suffix: otherwise as it is written.
            if written.suffix().is_empty() {
                quote!(#written)
            } else {
                let written = syn::LitFloat::new(written.base10_digits(), written.span());
                quote!(#written)
            }
        }),
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(_),
            expr: inner,
            ..
        }) => match &**inner {
            // A written integer negated holds once negated, at the end of its type too
            // (`range(-128..=127)` for an `i8`;
            // `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 48 (b)):
            // written as it is, never checked again as the positive integer it negates.
            Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Int(int),
                ..
            }) if !float => {
                let int = unsuffixed_int(int);
                Some(quote!(-#int))
            }
            _ => range_bound(inner, ty, number).map(|bound| quote!(-#bound)),
        },
        Expr::Path(_) => Some(quote!((#expr) as #ty)),
        Expr::Paren(paren) => range_bound(&paren.expr, ty, number),
        Expr::Group(group) => range_bound(&group.expr, ty, number),
        _ => None,
    }
}

/// The written integer `int` without the suffix of its type (`8u64` is `8`): a number, as the
/// reflection reads it, which the constant writes in the type of its field
/// (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`, point
/// 55 (c)). Without a suffix, it stays as it is written, `_` and base included.
fn unsuffixed_int(int: &syn::LitInt) -> syn::LitInt {
    if int.suffix().is_empty() {
        int.clone()
    } else {
        syn::LitInt::new(int.base10_digits(), int.span())
    }
}

/// Whether the written integer `int`, negated or not, lies within the integer type `number`.
fn fits(int: &syn::LitInt, number: &str, negative: bool) -> bool {
    let Ok(value) = int.base10_parse::<i128>() else {
        return false;
    };
    let value = if negative { -value } else { value };
    let (least, greatest) = match number {
        "u8" => (i128::from(u8::MIN), i128::from(u8::MAX)),
        "u16" => (i128::from(u16::MIN), i128::from(u16::MAX)),
        "u32" => (i128::from(u32::MIN), i128::from(u32::MAX)),
        "u64" => (i128::from(u64::MIN), i128::from(u64::MAX)),
        "i8" => (i128::from(i8::MIN), i128::from(i8::MAX)),
        "i16" => (i128::from(i16::MIN), i128::from(i16::MAX)),
        "i32" => (i128::from(i32::MIN), i128::from(i32::MAX)),
        "i64" => (i128::from(i64::MIN), i128::from(i64::MAX)),
        _ => return true,
    };
    (least..=greatest).contains(&value)
}

/// Whether the negation of the written integer `inner` lies outside the integer type `number`.
fn negative_overflows(inner: &Expr, number: &str) -> bool {
    match inner {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(int),
            ..
        }) => !FLOAT_TYPES.contains(&number) && !fits(int, number, true),
        _ => false,
    }
}

/// The constant of the bounds of `field`, `<FIELD>_RANGE`, when it holds numbers of a type of
/// the language and its range reads: its name, the type of a bound, and both bounds.
fn range_constant<'a>(
    field: &'a SettingField,
) -> Option<(Ident, &'a Type, TokenStream, TokenStream)> {
    let range = field.range.as_ref()?;
    let ty = match (field.holder, field.item) {
        (Holder::Plain, _) => field.ty,
        (_, Some(item)) => item,
        (_, None) => return None,
    };
    let number = number_type(ty)?;
    let least = range_bound(&range.least, ty, number)?;
    let greatest = range_bound(&range.greatest, ty, number)?;
    Some((
        suffixed_name(field.ident, RANGE_SUFFIX),
        ty,
        least,
        greatest,
    ))
}

/// One bound of a `length(…)`, as the constant writes it: a whole number, or the path of a
/// constant `u32`, the two forms the reflection reads; any other form, `None`.
fn length_bound(expr: &Expr) -> Option<TokenStream> {
    match expr {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(int),
            ..
        }) => {
            let int = unsuffixed_int(int);
            Some(quote!(#int))
        }
        Expr::Path(_) => Some(quote!(#expr)),
        Expr::Paren(paren) => length_bound(&paren.expr),
        Expr::Group(group) => length_bound(&group.expr),
        _ => None,
    }
}

/// The constant of the bounds of the length of `field`, `<FIELD>_LENGTH`, a `RangeInclusive`
/// of `u32` (the bytes of a text, the items of a list), when it has a `length(…)`: its name
/// and both bounds.
fn length_constant(field: &SettingField) -> Option<(Ident, TokenStream, TokenStream)> {
    let length = field.length.as_ref()?;
    Some((
        suffixed_name(field.ident, LENGTH_SUFFIX),
        length_bound(&length.least)?,
        length_bound(&length.greatest)?,
    ))
}

/// Refuses two constants of the set of one name: the texts of the declaration, the constant
/// of a field, its name, its default and its bounds (the declaration itself is checked by
/// `check_field`).
fn check_associated_names(owner: &Ident, fields: &[SettingField], refusals: &mut Refusals) {
    let mut names: Vec<(String, Span, String)> = vec![
        (
            TEXTS_CONSTANT.to_owned(),
            owner.span(),
            "the texts of its declaration".to_owned(),
        ),
        (
            FACT_LIMITS_CONSTANT.to_owned(),
            owner.span(),
            "the limits by a fact of its declaration".to_owned(),
        ),
    ];
    for field in fields {
        let setting = &field.name;
        names.push((
            constant_name(field.ident).to_string(),
            field.ident.span(),
            format!("the setting `{setting}`"),
        ));
        names.push((
            suffixed_name(field.ident, NAME_SUFFIX).to_string(),
            field.ident.span(),
            format!("the name of `{setting}`"),
        ));
        if let Some((name, _, _)) = default_constant(field) {
            names.push((
                name.to_string(),
                field.ident.span(),
                format!("the default of `{setting}`"),
            ));
        }
        if let Some((name, _, _, _)) = range_constant(field) {
            names.push((
                name.to_string(),
                field.ident.span(),
                format!("the bounds of `{setting}`"),
            ));
        }
        if let Some((name, _, _)) = length_constant(field) {
            names.push((
                name.to_string(),
                field.ident.span(),
                format!("the bounds of the length of `{setting}`"),
            ));
        }
    }
    for (at, (name, span, what)) in names.iter().enumerate() {
        if let Some((_, _, first)) = names.iter().take(at).find(|(other, _, _)| other == name) {
            refusals.at(
                *span,
                format!("`{owner}::{name}` would hold both {first} and {what}: rename the field"),
            );
        }
    }
}

/// The text of the tokens `tokens`, as a check reads it, the same whatever prints tokens: one
/// space between two words (a name or a literal), none elsewhere, so that a path reads as
/// written (`t3dd_journal::RING_RECORDS`, `Some(2)`, `1.0/2.0`, `MOST as u32`).
fn text_of(tokens: &TokenStream) -> String {
    let mut text = String::new();
    write_text(tokens, &mut text);
    text
}

/// Writes `tokens` at the end of `text`, by the rule of `text_of`.
fn write_text(tokens: &TokenStream, text: &mut String) {
    let mut after_word = false;
    for token in tokens.clone() {
        match token {
            TokenTree::Ident(_) | TokenTree::Literal(_) => {
                if after_word {
                    text.push(' ');
                }
                text.push_str(&token.to_string());
                after_word = true;
            }
            TokenTree::Punct(punct) => {
                text.push(punct.as_char());
                after_word = false;
            }
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => (Some('('), Some(')')),
                    Delimiter::Brace => (Some('{'), Some('}')),
                    Delimiter::Bracket => (Some('['), Some(']')),
                    Delimiter::None => (None, None),
                };
                text.extend(open);
                write_text(&group.stream(), text);
                text.extend(close);
                after_word = false;
            }
        }
    }
}

/// The `BoundTexts` of `bounds`, or `None`.
fn bound_texts(bounds: Option<&BoundExprs>) -> TokenStream {
    let s = settings_crate();
    optional(bounds.map(|bounds| {
        let least = text_of(&bounds.least.to_token_stream());
        let greatest = text_of(&bounds.greatest.to_token_stream());
        quote!(#s::BoundTexts { least: #least, greatest: #greatest })
    }))
}

/// Writes the `SettingTexts` of one setting: the expressions of its default, of its range and
/// of its length, as written.
fn setting_texts(field: &SettingField) -> TokenStream {
    let s = settings_crate();
    let defaults: Vec<String> = match field.attrs.default_rule() {
        Some(DefaultAttr::Value(expr)) => vec![text_of(&expr.to_token_stream())],
        Some(DefaultAttr::ByHost {
            development,
            shipped,
        }) => vec![
            text_of(&development.to_token_stream()),
            text_of(&shipped.to_token_stream()),
        ],
        Some(DefaultAttr::Derived { .. }) | None => Vec::new(),
    };
    let range = bound_texts(field.range.as_ref());
    let length = bound_texts(field.length.as_ref());
    quote! {
        #s::SettingTexts {
            default: &[#(#defaults),*],
            range: #range,
            length: #length,
        }
    }
}

/// The reason of a reload or a build, as written; empty when absent (refused before the
/// expansion is written).
fn reason_text(reason: Option<&LitStr>) -> LitStr {
    reason
        .cloned()
        .unwrap_or_else(|| LitStr::new("", Span::call_site()))
}

/// Writes the `SettingDecl` of one setting.
fn setting_decl(field: &SettingField) -> TokenStream {
    let s = settings_crate();
    let attrs = &field.attrs;
    let name = LitStr::new(&field.name, field.field_name_span);
    let rank = u32::from(field.rank);
    let default = match attrs.default_rule() {
        // Shown beside the value compiled in, which the set starts with.
        Some(DefaultAttr::Value(expr)) if built_value(field).is_some() => {
            let ty = default_type(field);
            quote! {
                #s::DefaultRule::Built {
                    declared: || {
                        let declared: #ty = #expr;
                        #s::SettingType::to_value(&declared)
                    },
                }
            }
        }
        Some(DefaultAttr::ByHost { .. }) => quote!(#s::DefaultRule::ByHost),
        Some(DefaultAttr::Derived { rule, reads }) => {
            quote!(#s::DefaultRule::Derived { rule: #rule, reads: &[#(#reads),*] })
        }
        Some(DefaultAttr::Value(_)) | None => quote!(#s::DefaultRule::Fixed),
    };
    let machine = if attrs.machine_none.is_some() {
        quote!(#s::MachineRule::None)
    } else {
        quote!(#s::MachineRule::Unstated)
    };
    let origin = attrs
        .origin
        .as_ref()
        .map_or_else(TokenStream::new, |origin| {
            let (kind, text) = &origin.value;
            let text = LitStr::new(text, origin.span);
            let variant = match kind {
                OriginKind::Measure => quote!(Measure),
                OriginKind::Trillion3d => quote!(Trillion3d),
                OriginKind::Standard => quote!(Standard),
                OriginKind::Fact => quote!(Fact),
                OriginKind::Reasoning => quote!(Reasoning),
                OriginKind::ToMeasure => quote!(ToMeasure),
            };
            quote!(#s::DefaultOrigin::#variant(#text))
        });
    let written: &[SourceWord] = attrs
        .sources
        .as_ref()
        .map_or(&[], |sources| sources.value.as_slice());
    let built = matches!(
        attrs.takes_effect.as_ref().map(|effect| &effect.value),
        Some(TakesEffectAttr::Build { .. })
    );
    let by_default =
        takes_all_projects_by_default(&field.name, written, attrs.simulation.is_some(), built)
            .then_some(&SourceWord::AllProjects);
    let sources = by_default
        .into_iter()
        .chain(written)
        .map(|source| match source {
            SourceWord::AllProjects => quote!(#s::Source::AllProjects),
            SourceWord::Project => quote!(#s::Source::Project),
            SourceWord::Platform => quote!(#s::Source::Platform),
            SourceWord::Scene => quote!(#s::Source::Scene),
            SourceWord::User => quote!(#s::Source::User),
            SourceWord::Session => quote!(#s::Source::Session),
        });
    let writer = match attrs.writer {
        Some(WriterWord::Player) => quote!(#s::Writer::Player),
        Some(WriterWord::Author) | None => quote!(#s::Writer::Author),
    };
    let scope = match attrs.scope.as_ref().map(|scope| scope.value) {
        Some(ScopeWord::Track) => quote!(#s::Scope::Track),
        Some(ScopeWord::Output) => quote!(#s::Scope::Output),
        Some(ScopeWord::User) => quote!(#s::Scope::User),
        Some(ScopeWord::Global) | None => quote!(#s::Scope::Global),
    };
    let simulation = attrs.simulation.is_some();
    let admin = attrs.admin.is_some();
    let takes_effect = match attrs.takes_effect.as_ref().map(|effect| &effect.value) {
        Some(TakesEffectAttr::Reload { target, reason }) => {
            let reason = reason_text(reason.as_ref());
            let target = match target {
                ReloadTargetAttr::Resource(resource) => {
                    quote!(#s::ReloadTarget::Resource(#resource))
                }
                ReloadTargetAttr::Scene => quote!(#s::ReloadTarget::Scene),
                ReloadTargetAttr::Module => quote!(#s::ReloadTarget::Module),
                ReloadTargetAttr::Host => quote!(#s::ReloadTarget::Host),
            };
            quote!(#s::TakesEffect::Reload { target: #target, reason: #reason })
        }
        Some(TakesEffectAttr::Build { reason, .. }) => {
            let reason = reason_text(reason.as_ref());
            quote!(#s::TakesEffect::Build { reason: #reason })
        }
        Some(TakesEffectAttr::NextBoundary) | None => quote!(#s::TakesEffect::NextBoundary),
    };
    let group = optional(attrs.group.as_ref().map(|group| group_name(&s, group)));
    let selects = optional(attrs.selects.as_ref().map(|selects| match selects {
        SelectsAttr::Group(group) => quote!(#s::Selects::Group(#group)),
        SelectsAttr::Free(profile) => quote!(#s::Selects::Free(#profile)),
    }));
    let keys = optional(attrs.keys.as_ref().map(|keys| quote!(#keys)));
    let rebuilds = attrs.rebuilds.iter().flatten();
    let since = optional(attrs.since.as_ref().map(|since| quote!(#since)));
    let renamed_from = attrs.renamed_from.iter().flatten();
    let deprecated = optional(attrs.deprecated.as_ref().map(|(replaced_by, removed_in)| {
        quote!(#s::Deprecation { replaced_by: #replaced_by, removed_in: #removed_in })
    }));
    let only_in = match attrs.only_in {
        Some(OnlyInWord::Development) => quote!(#s::OnlyIn::Development),
        Some(OnlyInWord::Test) => quote!(#s::OnlyIn::Test),
        Some(OnlyInWord::All) | None => quote!(#s::OnlyIn::All),
    };
    quote! {
        #s::SettingDecl {
            name: #name,
            path: &[#rank],
            default: #default,
            machine: #machine,
            origin: #origin,
            sources: #s::SourceSet::of(&[#(#sources),*]),
            writer: #writer,
            scope: #scope,
            simulation: #simulation,
            admin: #admin,
            takes_effect: #takes_effect,
            group: #group,
            selects: #selects,
            keys: #keys,
            rebuilds: &[#(#rebuilds),*],
            since: #since,
            renamed_from: &[#(#renamed_from),*],
            deprecated: #deprecated,
            only_in: #only_in,
        }
    }
}

/// `tokens` with `Self` written as `owner`: the starting values are written in a function of
/// their own, outside every `impl`, where `Self` names nothing.
fn naming_the_set(tokens: TokenStream, owner: &Ident) -> TokenStream {
    tokens
        .into_iter()
        .map(|token| match token {
            TokenTree::Ident(word) if word == "Self" => {
                TokenTree::Ident(Ident::new(&owner.to_string(), word.span()))
            }
            TokenTree::Group(group) => {
                let mut named =
                    Group::new(group.delimiter(), naming_the_set(group.stream(), owner));
                named.set_span(group.span());
                TokenTree::Group(named)
            }
            other => other,
        })
        .collect()
}

/// The expression of the value this build was compiled with, when the build fixes `field`.
fn built_value<'a>(field: &'a SettingField) -> Option<&'a Expr> {
    match field
        .attrs
        .takes_effect
        .as_ref()
        .map(|effect| &effect.value)
    {
        Some(TakesEffectAttr::Build { value, .. }) => value.as_deref(),
        _ => None,
    }
}

/// The value a field of the set `owner` starts with: the value compiled in, for a setting the
/// build fixes; its default otherwise, written here and nowhere else, or read from its constant
/// `<FIELD>_DEFAULT`, which holds it. `shipped` is the local
/// that says whether the host is a shipped game; `derived` the function that runs a rule on an
/// unknown machine.
fn starting_value(
    owner: &Ident,
    field: &SettingField,
    shipped: &Ident,
    derived: &Ident,
) -> TokenStream {
    let s = settings_crate();
    let value = match (built_value(field), field.attrs.default.as_ref()) {
        (Some(value), _) => naming_the_set(quote!(#value), owner),
        (None, Some(default)) => match &default.value {
            // The constant of the default, when there is one, holds the expression: it is
            // written there once.
            DefaultAttr::Value(expr) => match default_constant(field) {
                Some((constant, _, _)) => quote!(#owner::#constant),
                None => naming_the_set(quote!(#expr), owner),
            },
            DefaultAttr::ByHost {
                development,
                shipped: shipped_value,
            } => naming_the_set(
                quote!(if #shipped { #shipped_value } else { #development }),
                owner,
            ),
            DefaultAttr::Derived { .. } => {
                let rank = usize::from(field.rank);
                quote_spanned!(default.span => #derived(#rank))
            }
        },
        (None, None) => quote!(::core::default::Default::default()),
    };
    if field.holder == Holder::Keyed {
        quote!(#s::KeyedSetting::new(#value))
    } else {
        value
    }
}

/// Writes the derivation of a set, once its declaration is checked.
fn write_set(
    input: &DeriveInput,
    set: &SetAttrs,
    domain: &LitStr,
    fields: &[SettingField],
) -> TokenStream {
    let (s, r) = (settings_crate(), reflect_crate());
    let ident = &input.ident;
    let vis = &input.vis;
    let owner = ident.to_string();
    let decl = format_ident!("__T3DD_SETTINGS_DECL");
    let texts_static = format_ident!("__T3DD_SETTINGS_TEXTS");
    let new_default = format_ident!("__t3dd_settings_new_default");
    let starting = format_ident!("__t3dd_settings_starting");
    let derived = format_ident!("__t3dd_settings_derived");
    let (field, value, key, context, shipped, rank, setting, rule, reads, facts) = (
        local("field"),
        local("value"),
        local("key"),
        local("context"),
        local("shipped"),
        local("rank"),
        local("setting"),
        local("rule"),
        local("reads"),
        local("facts"),
    );

    let group = set.group.as_ref().map_or_else(
        || quote!(#s::GroupName::None),
        |group| group_name(&s, group),
    );
    let check = optional(
        set.check
            .as_ref()
            .map(|check| quote!(#check as #s::SetCheck)),
    );
    let outweighs = optional(
        set.outweighs
            .as_ref()
            .map(|outweighs| quote!(#outweighs as #s::SetOutweighs)),
    );
    let decls = fields.iter().map(setting_decl);

    let by_host = fields
        .iter()
        .any(|field| matches!(field.attrs.default_rule(), Some(DefaultAttr::ByHost { .. })));
    let any_derived = fields.iter().any(|field| {
        matches!(
            field.attrs.default_rule(),
            Some(DefaultAttr::Derived { .. })
        )
    });
    let (starting_parameter, from_context, development_host) = if by_host {
        (
            quote!(#shipped: bool),
            quote!(::core::matches!(#context.profile, ::t3dd_base::HostProfile::ShippedGame)),
            quote!(false),
        )
    } else {
        (TokenStream::new(), TokenStream::new(), TokenStream::new())
    };
    let context_parameter = if by_host { quote!(#context) } else { quote!(_) };
    let members = fields.iter().map(|field| field.ident);
    let starts = fields
        .iter()
        .map(|field| starting_value(ident, field, &shipped, &derived));
    let derived_function = if any_derived {
        quote! {
            /// The value of a derived default on a machine that tells nothing: the rule of
            /// the setting at `rank` run on no fact; the `Default` of the type when the rule
            /// gives a value of another kind (the freeze reports such a rule).
            fn #derived<T: #s::SettingType + ::core::default::Default>(#rank: usize) -> T {
                match #decl.settings.get(#rank).map(|#setting| #setting.default) {
                    ::core::option::Option::Some(#s::DefaultRule::Derived {
                        rule: #rule,
                        reads: #reads,
                    }) => {
                        let #facts = #s::FactSet::new();
                        let #value = #rule(&#s::FactView::of_facts(&#facts, #reads));
                        <T as #s::SettingType>::from_value(&#value).unwrap_or_default()
                    }
                    _ => <T as ::core::default::Default>::default(),
                }
            }
        }
    } else {
        TokenStream::new()
    };

    let constants = fields.iter().map(|field| {
        let constant = constant_name(field.ident);
        let rank = field.rank;
        let doc = format!("The setting `{}`.", field.name);
        let name_constant = suffixed_name(field.ident, NAME_SUFFIX);
        let name_doc = format!(
            "The name of the setting `{}`: what a reader of the name takes, so that it is \
             written once.",
            field.name
        );
        let name_text = LitStr::new(&field.name, field.field_name_span);
        let default = default_constant(field).map(|(name, ty, expr)| {
            let doc = format!(
                "The default of the setting `{}`, as its declaration writes it.",
                field.name
            );
            quote! {
                #[doc = #doc]
                #vis const #name: #ty = #expr;
            }
        });
        let range = range_constant(field).map(|(name, ty, least, greatest)| {
            let doc = format!(
                "The bounds of the setting `{}`, both included, as its declaration writes them.",
                field.name
            );
            quote! {
                #[doc = #doc]
                #vis const #name: ::core::ops::RangeInclusive<#ty> =
                    ::core::ops::RangeInclusive::new(#least, #greatest);
            }
        });
        let length = length_constant(field).map(|(name, least, greatest)| {
            let doc = format!(
                "The bounds of the length of the setting `{}`, both included, as its declaration \
                 writes them: bytes of a text, items of a list.",
                field.name
            );
            quote! {
                #[doc = #doc]
                #vis const #name: ::core::ops::RangeInclusive<u32> =
                    ::core::ops::RangeInclusive::new(#least, #greatest);
            }
        });
        quote! {
            #[doc = #doc]
            #vis const #constant: #s::SettingRef = #s::SettingRef {
                set: &#decl,
                field: #s::FieldIndex(#rank),
            };
            #[doc = #name_doc]
            #vis const #name_constant: &'static str = #name_text;
            #default
            #range
            #length
        }
    });
    let texts = fields.iter().map(setting_texts);
    let texts_constant = format_ident!("{TEXTS_CONSTANT}");
    let texts_doc = format!(
        "The texts of the declaration of `{owner}`: the expressions of each default and bound, \
         as written, in the order of the settings."
    );
    let fact_limits = fields.iter().filter_map(|field| {
        let limit = &field.attrs.fact_limit.as_ref()?.value;
        let rank = field.rank;
        let side = |fact: &Option<LitStr>| optional(fact.as_ref().map(ToTokens::to_token_stream));
        let (min, max) = (side(&limit.min), side(&limit.max));
        Some(quote!(#s::FactLimit { field: #s::FieldIndex(#rank), min: #min, max: #max }))
    });
    let fact_limits_constant = format_ident!("{FACT_LIMITS_CONSTANT}");
    let fact_limits_doc = format!(
        "The limits of the settings of `{owner}` that a fact of the machine gives, in the order \
         of the settings: those that declare one."
    );
    let decl_constant = format_ident!("{DECL_CONSTANT}");
    let decl_doc = format!(
        "The declaration of the settings of `{owner}`: what its module gives the registry."
    );

    let (plain, keyed): (Vec<&SettingField>, Vec<&SettingField>) = fields
        .iter()
        .partition(|field| field.holder != Holder::Keyed);
    let plain_ranks: Vec<u16> = plain.iter().map(|field| field.rank).collect();
    let plain_members: Vec<&Ident> = plain.iter().map(|field| field.ident).collect();
    let by_rank = |arms: TokenStream, otherwise: TokenStream, unused: TokenStream| {
        if plain.is_empty() {
            quote!({
                let _ = (#field, #unused);
                #otherwise
            })
        } else {
            quote!(match #field.0 {
                #arms
                _ => #otherwise,
            })
        }
    };
    let read = by_rank(
        quote!(#(#plain_ranks => #s::SettingType::to_value(&self.#plain_members),)*),
        quote!(#s::SettingValue::Empty),
        quote!(()),
    );
    let mismatch = quote!(::core::result::Result::Err(#s::KindMismatch));
    let write = by_rank(
        quote!(#(#plain_ranks => #s::SettingType::assign(&mut self.#plain_members, #value),)*),
        mismatch.clone(),
        quote!(#value),
    );
    let swap = by_rank(
        quote!(#(#plain_ranks => #s::SettingType::swap_value(&mut self.#plain_members, #value),)*),
        mismatch.clone(),
        quote!(#value),
    );
    let keyed_methods = if keyed.is_empty() {
        TokenStream::new()
    } else {
        let ranks: Vec<u16> = keyed.iter().map(|field| field.rank).collect();
        let members: Vec<&Ident> = keyed.iter().map(|field| field.ident).collect();
        quote! {
            fn read_keyed(&self, #field: #s::FieldIndex, #key: usize) -> #s::SettingValue {
                match #field.0 {
                    #(#ranks => self.#members.read(#key),)*
                    _ => #s::SettingValue::Empty,
                }
            }
            fn write_keyed(
                &mut self,
                #field: #s::FieldIndex,
                #key: usize,
                #value: &#s::SettingValue,
            ) -> ::core::result::Result<(), #s::KindMismatch> {
                match #field.0 {
                    #(#ranks => self.#members.write(#key, #value),)*
                    _ => #mismatch,
                }
            }
        }
    };

    let checks = compile_checks(ident, domain, set.group.as_ref(), fields);
    let count = fields.len();
    let field_count = format!(
        "every field of `{owner}` is a setting the reflection describes, in the same order"
    );
    let count_check = check_at(
        ident.span(),
        &quote!(<#ident as #r::Reflected>::TYPE_DESC.fields.len() == #count),
        &field_count,
    );

    quote! {
        const _: () = {
            /// The texts of the declaration: one copy, at one address.
            static #texts_static: [#s::SettingTexts; #count] = [#(#texts),*];

            static #decl: #s::SettingSetDecl = #s::SettingSetDecl {
                domain: #domain,
                type_name: <#ident as #r::Reflected>::TYPE_DESC.stable_name,
                group: #group,
                settings: &[#(#decls),*],
                new_default: #new_default,
                check: #check,
                outweighs: #outweighs,
            };

            fn #new_default(
                #context_parameter: &#s::DefaultContext,
            ) -> ::std::boxed::Box<dyn #s::SettingSetValue> {
                ::std::boxed::Box::new(#starting(#from_context))
            }

            /// The set at its defaults, each written here once.
            fn #starting(#starting_parameter) -> #ident {
                #ident {
                    #(#members: #starts,)*
                }
            }

            #derived_function

            impl ::core::default::Default for #ident {
                /// The defaults of the declaration, those of a host of development.
                fn default() -> Self {
                    #starting(#development_host)
                }
            }

            impl #ident {
                #[doc = #decl_doc]
                #vis const #decl_constant: &'static #s::SettingSetDecl = &#decl;
                #[doc = #texts_doc]
                #vis const #texts_constant: &'static [#s::SettingTexts] = &#texts_static;
                #[doc = #fact_limits_doc]
                #vis const #fact_limits_constant: &'static [#s::FactLimit] = &[#(#fact_limits),*];
                #(#constants)*
            }

            impl #s::SettingSetValue for #ident {
                fn decl(&self) -> &'static #s::SettingSetDecl {
                    &#decl
                }
                fn texts(&self) -> &'static [#s::SettingTexts] {
                    Self::#texts_constant
                }
                fn fact_limits(&self) -> &'static [#s::FactLimit] {
                    Self::#fact_limits_constant
                }
                fn read(&self, #field: #s::FieldIndex) -> #s::SettingValue {
                    #read
                }
                fn write(
                    &mut self,
                    #field: #s::FieldIndex,
                    #value: &#s::SettingValue,
                ) -> ::core::result::Result<(), #s::KindMismatch> {
                    #write
                }
                fn swap(
                    &mut self,
                    #field: #s::FieldIndex,
                    #value: &mut #s::SettingValue,
                ) -> ::core::result::Result<(), #s::KindMismatch> {
                    #swap
                }
                fn clone_set(&self) -> ::std::boxed::Box<dyn #s::SettingSetValue> {
                    ::std::boxed::Box::new(::core::clone::Clone::clone(self))
                }
                #keyed_methods
            }

            const _: () = {
                #count_check
                #checks
            };
        };
    }
}

/// The checks at compile time: each type admitted, each number bounded and with its unit,
/// each name in the grammar of the names of the engine.
fn compile_checks(
    ident: &Ident,
    domain: &LitStr,
    group: Option<&GroupAttr>,
    fields: &[SettingField],
) -> TokenStream {
    let (s, r) = (settings_crate(), reflect_crate());
    let domain_text = domain.value();
    let mut checks = name_checks(
        domain,
        NameForm::Plain,
        &format!(
            "the domain `{domain_text}` of `{ident}` is outside the grammar of names: segments \
             `[a-z][a-z0-9_]*` joined by dots"
        ),
    );
    if let Some(GroupAttr::Named(group)) = group {
        checks.extend(segment_check(
            group,
            &format!(
                "the group of render levels `{}` of `{ident}` is outside `[a-z][a-z0-9_]*`",
                group.value()
            ),
        ));
    }
    let desc = quote!(<#ident as #r::Reflected>::TYPE_DESC);
    for field in fields {
        let name = &field.name;
        let rank = usize::from(field.rank);
        let ty = field.ty;
        let span = ty.span();
        let admitted_type = match (field.holder, field.item) {
            (Holder::Keyed, Some(item)) => item,
            _ => ty,
        };
        // The bound is checked where the type is written: a type outside the closed list is
        // refused there, by name.
        checks.extend(quote_spanned! {span =>
            let _ = {
                const fn admitted<T: #s::SettingType>() {}
                admitted::<#admitted_type>
            };
        });
        // A constant refuses a reference to a value that changes behind it, whatever hides it: a
        // type whose `SettingType` is written by hand too. No value of the type is made.
        checks.extend(quote_spanned! {span =>
            {
                const HELD: &::core::mem::MaybeUninit<#ty> =
                    &::core::mem::MaybeUninit::<#ty>::uninit();
                let _ = HELD;
            }
        });
        let field_desc = quote!(#desc.fields[#rank]);
        checks.extend(check_at(
            field.ident.span(),
            &quote!(
                !::core::matches!(
                    #field_desc.item_kind,
                    #r::ValueKind::Int { .. } | #r::ValueKind::Float { .. }
                ) || #field_desc.range.is_some()
            ),
            &format!(
                "the setting `{name}` holds numbers without bounds: `#[reflect(range(a..=b))]`, \
                 both bounds given and included"
            ),
        ));
        checks.extend(check_at(
            field.ident.span(),
            &quote!(
                !::core::matches!(
                    #field_desc.item_kind,
                    #r::ValueKind::Int { .. } | #r::ValueKind::Float { .. } | #r::ValueKind::Rate
                ) || #field_desc.unit.is_some()
            ),
            &format!(
                "the setting `{name}` holds numbers without a unit: `#[reflect(unit = \"…\")]`, \
                 `\"none\"` for a quantity without one"
            ),
        ));
        let field_name = &field.field_name;
        checks.extend(check_at(
            field.field_name_span,
            &quote!(#r::derive_support::is_name_segment(#field_name)),
            &format!(
                "the name `{}` of the setting `{name}` is outside `[a-z][a-z0-9_]*`",
                field.field_name
            ),
        ));
        checks.extend(text_checks(field, (&domain_text, ident)));
    }
    checks
}

/// The checks of the names an attribute of a setting writes: its name, its set of keys, what
/// its rule reads, what it rebuilds, its former names, its replacement, what it selects, what
/// it reloads.
fn text_checks(field: &SettingField, (domain, owner): (&str, &Ident)) -> TokenStream {
    let name = &field.name;
    let attrs = &field.attrs;
    let mut checks = TokenStream::new();
    // A name written by `name = "…"` (accepted: a setting per key): what it writes between the
    // domain and the field, which the checks of both do not read.
    if let Some(written) = &attrs.name
        && let Some(condition) = segments_condition(&field.middle)
    {
        checks.extend(check_at(
            written.span(),
            &condition,
            &format!(
                "the name `{name}` of the setting per key `{field}` of `{owner}` is outside the \
                 grammar of names: segments `[a-z][a-z0-9_]*` joined by dots, and one `*`, e.g. \
                 `{domain}.{KEY_SEGMENT}.{field}`",
                field = field.field_name
            ),
        ));
    }
    let mut segment = |text: &LitStr, what: &str| {
        checks.extend(segment_check(
            text,
            &format!(
                "the {what} `{}` of the setting `{name}` is outside `[a-z][a-z0-9_]*`",
                text.value()
            ),
        ));
    };
    if let Some(keys) = &attrs.keys {
        segment(keys, "set of keys");
    }
    if let Some(GroupAttr::Named(group)) = &attrs.group {
        segment(group, "group of render levels");
    }
    for rebuilt in attrs.rebuilds.iter().flatten() {
        segment(rebuilt, "rebuilt part");
    }
    match &attrs.selects {
        Some(SelectsAttr::Group(group)) => segment(group, "group of profiles"),
        Some(SelectsAttr::Free(profile)) => segment(profile, "free profile"),
        None => {}
    }
    if let Some(TakesEffectAttr::Reload {
        target: ReloadTargetAttr::Resource(resource),
        ..
    }) = attrs.takes_effect.as_ref().map(|effect| &effect.value)
    {
        segment(resource, "reloaded resource");
    }
    let dotted = |text: &LitStr, form: NameForm, what: &str| {
        name_checks(
            text,
            form,
            &format!(
                "the {what} `{}` of the setting `{name}` is outside the grammar of names: \
                 segments `[a-z][a-z0-9_]*` joined by dots",
                text.value()
            ),
        )
    };
    if let Some(DefaultAttr::Derived { reads, .. }) = attrs.default_rule() {
        for read in reads {
            checks.extend(match read {
                TextOrPath::Text(text) => dotted(text, NameForm::Family, "read"),
                TextOrPath::Declared(path) => named_read_check(path, name),
            });
        }
    }
    for fact in attrs
        .fact_limit
        .iter()
        .flat_map(|limit| limit.value.sides())
    {
        checks.extend(dotted(fact, NameForm::Plain, "limit by a fact"));
    }
    // The former names of a setting per key are templates, like its name: each key replaces
    // their segment `*`, wherever it is (`journal.former_level.*`, required by `check_field`).
    // Its replacement may be one or the other: a setting per key may give way to a single one.
    let form = if field.holder == Holder::Keyed {
        NameForm::PerKey
    } else {
        NameForm::Plain
    };
    for former in attrs.renamed_from.iter().flatten() {
        checks.extend(dotted(former, form, "former name"));
    }
    if let Some((replaced_by, _)) = &attrs.deprecated {
        checks.extend(dotted(replaced_by, form, "replacement"));
    }
    checks
}

#[cfg(test)]
mod tests;
