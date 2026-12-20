//! What `#[derive(Reflect)]` writes: the descriptor of the type, built with the constructors
//! a person would call by hand (`TypeDesc::structure`, `FieldDesc::of`, `with_*`), and the
//! `Reflect` of the type, a `match` on the rank of each field. Linear in the fields: one
//! descriptor of field, one arm of each `match`, a few checks at compile time. A structure
//! that flattens a field joins its descriptors with those of the type flattened, at compile
//! time, and hands the ranks of that type to its `field` (`flattened_fields`).
//!
//! What the tokens do not tell (whether the type implements `Default`, the kind of a field,
//! the unit, the color space or the format of a time code a text names, whether a name
//! follows the grammar), the expansion asks the compiler through the constants of
//! `t3dd_reflect::derive_support`; a refusal there is a compile error whose text names the
//! field.
//!
//! Where each check is placed: those of a fixed format of a time code, of a unit and of a
//! color space at the text of their attribute, their path spelled there, so that the compiler
//! points at it; those of `range`, `length`, `pattern` and `text_key` at the field; those of
//! a name at the name.
//!
//! The names the expansion makes are hygienic (`Span::mixed_site`), the trait it needs is
//! brought in without a name (`as _`), and the items of the prelude and the macros of `core`
//! are named by their full paths: an expression of `default = …` sees only the names of its
//! own crate, and `Self`.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields, Ident, Index, LitStr, Member, Type};
use t3dd_macro_support::{check_at, local};

use crate::attrs::{
    Bound, Display, Editor, FieldAttrs, FieldDefault, LengthBound, TimecodeSource, Trust,
    TypeAttrs, VariantAttrs,
};

/// Fixed (format): the version of a type that does not say its own: its first.
const FIRST_VERSION: u32 = 1;

/// The path of the reflection, as the expansion names it: `::t3dd_reflect`, or the path the
/// type gives by `crate = "…"` (a crate that re-exports the reflection, so that its users
/// depend on it alone).
fn reflect_crate(attrs: &TypeAttrs) -> TokenStream {
    match &attrs.crate_path {
        Some(path) => path.to_token_stream(),
        None => quote!(::t3dd_reflect),
    }
}

/// The path of the reflection `r`, written at `span`: a call through it is placed there
/// whole, so that a refusal at compile time points at the attribute it checks.
fn reflect_crate_at(r: &TokenStream, span: Span) -> TokenStream {
    r.clone()
        .into_iter()
        .map(|mut token| {
            token.set_span(span);
            token
        })
        .collect()
}

/// `Option::Some`, by its full path.
fn some() -> TokenStream {
    quote!(::core::option::Option::Some)
}

/// `Option::None`, by its full path.
fn none() -> TokenStream {
    quote!(::core::option::Option::None)
}

/// `Result::Ok`, by its full path.
fn ok() -> TokenStream {
    quote!(::core::result::Result::Ok)
}

/// `Result::Err`, by its full path.
fn err() -> TokenStream {
    quote!(::core::result::Result::Err)
}

/// A field as the expansion sees it.
struct FieldInfo<'a> {
    /// How the code reaches it: `self.name` or `self.0`.
    member: Member,
    /// Its type.
    ty: &'a Type,
    /// Its attributes.
    attrs: FieldAttrs,
    /// Its stable name, for a field the reflection sees: its name, or its rank among the
    /// reflected fields for a field by rank.
    name: String,
    /// Where it is written.
    span: Span,
    /// Where its stable name is written: its `rename`, or its name.
    name_span: Span,
}

/// The shape of a list of fields.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Named,
    Ranked,
    Unit,
}

/// Reads the fields of a structure or a variant.
fn read_fields(fields: &Fields) -> syn::Result<(Shape, Vec<FieldInfo<'_>>)> {
    let shape = match fields {
        Fields::Named(_) => Shape::Named,
        Fields::Unnamed(_) => Shape::Ranked,
        Fields::Unit => Shape::Unit,
    };
    let mut read = Vec::new();
    let mut rank = 0usize;
    for (position, field) in fields.iter().enumerate() {
        let attrs = FieldAttrs::read(&field.attrs)?;
        let span = field.span();
        let (member, name, name_span) = match &field.ident {
            Some(ident) => match &attrs.rename {
                Some(rename) => (Member::Named(ident.clone()), rename.value(), rename.span()),
                None => (
                    Member::Named(ident.clone()),
                    ident.unraw().to_string(),
                    ident.span(),
                ),
            },
            None => {
                if let Some(rename) = &attrs.rename {
                    return Err(syn::Error::new(
                        rename.span(),
                        "a field by rank is named by its rank: it takes no `rename`",
                    ));
                }
                (
                    Member::Unnamed(Index::from(position)),
                    rank.to_string(),
                    span,
                )
            }
        };
        if !attrs.skip {
            rank += 1;
        }
        read.push(FieldInfo {
            member,
            ty: &field.ty,
            attrs,
            name,
            span,
            name_span,
        });
    }
    Ok((shape, read))
}

/// The text of a refusal at compile time, given as is to `panic!("{}", …)`.
fn panic_text(text: &str) -> LitStr {
    LitStr::new(text, Span::call_site())
}

/// The checks that each former name of `aliases` follows `rule` (a test of `derive_support`),
/// each at its place; `refusal` writes the text that refuses one.
fn check_aliases(
    rule: &TokenStream,
    aliases: &[LitStr],
    refusal: impl Fn(&str) -> String,
) -> TokenStream {
    aliases
        .iter()
        .map(|alias| {
            check_at(
                alias.span(),
                &quote!(#rule(#alias)),
                &refusal(&alias.value()),
            )
        })
        .collect()
}

/// Refuses a name given twice among `names` (names and former names, in the order written),
/// at the place of the second; `among` says where.
fn refuse_twice(names: &[(String, Span)], among: &str) -> syn::Result<()> {
    let mut seen = HashSet::new();
    for (name, span) in names {
        if !seen.insert(name.as_str()) {
            return Err(syn::Error::new(
                *span,
                format!(
                    "the name `{name}` is given twice among {among}, as a name or a former name"
                ),
            ));
        }
    }
    Ok(())
}

/// The names and former names of the reflected fields, where they are written.
fn field_names(fields: &[&FieldInfo]) -> Vec<(String, Span)> {
    let mut names = Vec::new();
    for field in fields {
        names.push((field.name.clone(), field.name_span));
        names.extend(
            field
                .attrs
                .aliases
                .iter()
                .map(|alias| (alias.value(), alias.span())),
        );
    }
    names
}

/// The check of the field `format_field` names as holding the format of the time code of
/// `field` (`label` in the messages): a field of its own beside it, by its name, whose type is a
/// `TimecodeFormat`; or else, when fields beside it are flattened, a field of one of their types,
/// by its name or a former name, of that kind — known at compile time only, where their
/// descriptors are, as the reading finds it at run time among the fields of the owner.
fn format_field_check(
    r: &TokenStream,
    format_field: &LitStr,
    field: &FieldInfo,
    label: &str,
    siblings: &[FieldInfo],
) -> syn::Result<TokenStream> {
    let wanted = format_field.value();
    let reflected = || siblings.iter().filter(|sibling| !sibling.attrs.skip);
    if let Some(sibling) = reflected().find(|sibling| {
        !sibling.attrs.flatten && sibling.name == wanted && sibling.name != field.name
    }) {
        let format_ty = sibling.ty;
        return Ok(check_at(
            format_field.span(),
            &quote!(::core::matches!(
                <#format_ty as #r::Reflected>::VALUE_KIND,
                #r::ValueKind::TimecodeFormat
            )),
            &format!(
                "the field `{wanted}` named by the time code of {label} is not a `TimecodeFormat`"
            ),
        ));
    }
    let flattened: Vec<TokenStream> = reflected()
        .filter(|sibling| sibling.attrs.flatten)
        .map(|sibling| {
            let ty = sibling.ty;
            quote!(#r::derive_support::names_a_timecode_format(
                <#ty as #r::Reflected>::TYPE_DESC.fields,
                #format_field
            ))
        })
        .collect();
    if flattened.is_empty() {
        return Err(syn::Error::new(
            format_field.span(),
            format!("no field `{wanted}` beside this one holds the format of the time code"),
        ));
    }
    Ok(check_at(
        format_field.span(),
        &quote!(#(#flattened)||*),
        &format!(
            "no field `{wanted}` beside {label}, of its own or flattened, holds a `TimecodeFormat` \
             for its time code"
        ),
    ))
}

/// The constants a field of the reflection needs: its descriptor and its checks.
struct FieldCode {
    desc: TokenStream,
    checks: TokenStream,
}

/// Writes the descriptor of a reflected field and the checks of its attributes; `owner`
/// names the type in the messages, `siblings` are the fields beside it.
fn field_code(
    r: &TokenStream,
    field: &FieldInfo,
    owner: &str,
    siblings: &[FieldInfo],
) -> syn::Result<FieldCode> {
    let ty = field.ty;
    let attrs = &field.attrs;
    let name = &field.name;
    let span = field.span;
    let item_kind = quote!(<#ty as #r::Reflected>::ITEM_KIND);
    let mut desc = quote!(#r::FieldDesc::of::<#ty>(#name));
    let mut checks = TokenStream::new();
    let label = format!("the field `{name}` of `{owner}`");

    // A field by rank is named by its rank: only a named field has a name to check.
    if matches!(field.member, Member::Named(_)) {
        checks.extend(check_at(
            field.name_span,
            &quote!(#r::derive_support::is_name_segment(#name)),
            &format!("the name `{name}` of a field of `{owner}` is outside `[a-z][a-z0-9_]*`"),
        ));
    }
    if !attrs.aliases.is_empty() {
        let aliases = &attrs.aliases;
        checks.extend(check_aliases(
            &quote!(#r::derive_support::is_name_segment),
            aliases,
            |alias| format!("the former name `{alias}` of {label} is outside `[a-z][a-z0-9_]*`"),
        ));
        desc.extend(quote!(.with_aliases(&[#(#aliases),*])));
    }
    if attrs.text_key {
        if attrs.timecode.is_some() {
            return Err(syn::Error::new(
                span,
                "a field is a key of text or a time code, not both",
            ));
        }
        desc.extend(quote!(.with_value_kind(#r::ValueKind::TextKey)));
        checks.extend(check_at(
            span,
            &quote!(::core::matches!(#item_kind, #r::ValueKind::Text)),
            &format!("{label} is `text_key`: it holds a text, a list of texts or an optional text"),
        ));
    }
    match &attrs.timecode {
        Some(source) => {
            let source = match source {
                TimecodeSource::Fixed {
                    num,
                    den,
                    drop_frame,
                    at,
                } => {
                    let refusal = panic_text(&format!(
                        "the format {num}/{den} of the time code of {label} is refused: a rate \
                         above zero, whole or n × 1000 / 1001, its images of a second within 16 \
                         bits, and dropped frame numbers only at 30000/1001 and 60000/1001"
                    ));
                    // Written at the attribute, so that a refusal points at the format.
                    let r_at = reflect_crate_at(r, *at);
                    let checked = quote_spanned!(*at =>
                        #r_at::derive_support::checked_timecode_format(
                            #num, #den, #drop_frame, #refusal
                        )
                    );
                    quote!(#r::TimecodeFormatSource::Fixed(#checked))
                }
                TimecodeSource::Field(format_field) => {
                    checks.extend(format_field_check(
                        r,
                        format_field,
                        field,
                        &label,
                        siblings,
                    )?);
                    quote!(#r::TimecodeFormatSource::Field(#format_field))
                }
            };
            desc.extend(quote!(.with_value_kind(#r::ValueKind::Timecode { format: #source })));
            checks.extend(check_at(
                span,
                &quote!(::core::matches!(#item_kind, #r::ValueKind::Timecode { .. })),
                &format!(
                    "{label} says where the format of its time code comes from, but holds none"
                ),
            ));
        }
        None => checks.extend(check_at(
            span,
            &quote!(!::core::matches!(#item_kind, #r::ValueKind::Timecode { .. })),
            &format!(
                "ecs.timecode_without_format: {label}: add `timecode(format = …)` or \
                 `timecode(format_field = …)`"
            ),
        )),
    }
    if let Some((min, max)) = &attrs.range {
        let [min, max] = [min, max].map(|bound| match bound {
            Bound::Int(value) => quote!(#r::derive_support::Bound::Int(#value)),
            Bound::Float(value) => quote!(#r::derive_support::Bound::Float(#value)),
            // A named bound: its value, read at compile time, made a bound by the type of its
            // constant; finite and in order, checked with the others by `checked_range`.
            Bound::Named { path, negative } => {
                let value = if *negative {
                    quote!(-#path)
                } else {
                    quote!(#path)
                };
                quote!(#r::derive_support::NamedBound(#value).bound())
            }
        });
        let refusal = panic_text(&format!(
            "the range of {label} is refused: a field of numbers or a wrapper of one number, \
             integer bounds within what its integer holds, finite bounds for a float, not both \
             past what it holds, the least first"
        ));
        let r_at = reflect_crate_at(r, span);
        desc.extend(
            quote_spanned!(span => .with_range(#r_at::derive_support::checked_range(
                <#ty as #r::Reflected>::NUMBER_KIND,
                #min,
                #max,
                #refusal
            ))),
        );
    }
    if let Some((min, max)) = &attrs.length {
        checks.extend(check_at(
            span,
            &quote!(#r::derive_support::takes_length(
                <#ty as #r::Reflected>::HELD_KIND
            )),
            &format!(
                "{label} takes no `length`: a text or a list does, optional or not, not a wrapper"
            ),
        ));
        let named = [min, max]
            .iter()
            .any(|bound| matches!(bound, LengthBound::Named(_)));
        let [min, max] = [min, max].map(|bound| match bound {
            LengthBound::Count(count) => quote!(#count),
            LengthBound::Named(path) => quote!(#path),
        });
        if named {
            // A named bound: in order, checked where its value is known, in the descriptor,
            // as `checked_range` checks a range (`Self::…` reads there too).
            let refusal = panic_text(&format!(
                "the least length of {label} is above the greatest"
            ));
            let r_at = reflect_crate_at(r, span);
            desc = quote_spanned!(span => #r_at::derive_support::checked_length(
                #desc,
                #min,
                #max,
                #refusal
            ));
        } else {
            // Two numbers are in order, checked at the expansion.
            desc.extend(quote!(.with_length(#min, #max)));
        }
    }
    if let Some(pattern) = &attrs.pattern {
        checks.extend(check_at(
            span,
            &quote!(#r::derive_support::takes_pattern(#item_kind)),
            &format!(
                "{label} takes no `pattern`: a text, or texts of a list or an optional value, \
                 do, not a wrapper"
            ),
        ));
        let pattern =
            crate::pattern::pattern_expression(r, pattern, &format!("the pattern of {label}"))?;
        desc.extend(quote!(.with_pattern(#pattern)));
    }
    if let Some(unit) = &attrs.unit {
        let refusal = panic_text(&format!(
            "the unit `{}` of {label} is not in the closed list of units; a count is written \
             `count(<noun>)`",
            unit.value()
        ));
        let r_at = reflect_crate_at(r, unit.span());
        desc.extend(quote_spanned!(unit.span() => .with_unit(
            #r_at::derive_support::checked_unit(#unit, #refusal)
        )));
    }
    if let Some(space) = &attrs.color_space {
        let refusal = panic_text(&format!(
            "the color space `{}` of {label} is not in the text form of a color space: a \
             known space, or `named:<key>`, as `ColorSpace::parse` reads it",
            space.value()
        ));
        let r_at = reflect_crate_at(r, space.span());
        desc.extend(quote_spanned!(space.span() => .with_color_space(
            #r_at::derive_support::checked_color_space(#space, #refusal)
        )));
    } else if matches!(attrs.editor.display, Some(Display::Color)) {
        return Err(syn::Error::new(
            span,
            format!(
                "{label} is shown as a color: say the space its values are written in, \
                 `color_space = \"linear_srgb\"`"
            ),
        ));
    }
    if attrs.read_only {
        desc.extend(quote!(.with_flags(#r::FieldFlags::READ_ONLY)));
    }
    match attrs.trust {
        Some(Trust::Untrusted) => desc.extend(quote!(.with_flags(#r::FieldFlags::UNTRUSTED))),
        Some(Trust::Trusted) => desc.extend(quote!(.with_flags(#r::FieldFlags::TRUSTED))),
        None => {}
    }
    if attrs.path {
        desc.extend(quote!(.with_flags(#r::FieldFlags::PATH)));
    }
    match attrs.replicate {
        Some(true) => desc.extend(quote!(.with_flags(#r::FieldFlags::REPLICATED))),
        Some(false) => desc.extend(quote!(.without_flags(#r::FieldFlags::REPLICATED))),
        None => {}
    }
    if attrs.saved == Some(false) {
        desc.extend(quote!(.without_flags(#r::FieldFlags::SAVED)));
    }
    if let Some(setting) = &attrs.quantize {
        checks.extend(check_at(
            setting.span(),
            &quote!(#r::derive_support::is_stable_name(#setting)),
            &format!(
                "the setting `{}` that quantizes {label} is outside `domain.name`",
                setting.value()
            ),
        ));
        desc.extend(quote!(.with_quantize(#setting)));
    }
    let doc = &attrs.doc;
    let mut texts = quote!(#r::FieldTexts::documented(#doc));
    texts.extend(editor_texts(r, &attrs.editor));
    // `multi_edit = true` is checked against the kind; without the key, the kind decides.
    if attrs.editor.multi_edit == Some(true) {
        checks.extend(check_at(
            span,
            &quote!(#r::derive_support::edited_together(#item_kind)),
            &format!(
                "{label} is never edited across several objects: a reference to an entity, a \
                 link or a stable identity takes no `multi_edit = true`"
            ),
        ));
    }
    let together = if attrs.editor.multi_edit == Some(false) {
        quote!(false)
    } else {
        quote!(#r::derive_support::edited_together(#item_kind))
    };
    texts.extend(quote!(.edited_together(#together)));
    desc.extend(quote!(.with_texts(&#texts)));
    Ok(FieldCode { desc, checks })
}

/// The calls of the texts builder for the attributes of the editor.
fn editor_texts(r: &TokenStream, editor: &Editor) -> TokenStream {
    let mut texts = TokenStream::new();
    if let Some(title) = &editor.title {
        texts.extend(quote!(.titled(#title)));
    }
    if let Some(category) = &editor.category {
        texts.extend(quote!(.in_category(#category)));
    }
    if let Some(group) = &editor.group {
        texts.extend(quote!(.in_group(#group)));
    }
    if let Some(order) = editor.order {
        texts.extend(quote!(.ordered(#order)));
    }
    if let Some(display) = editor.display {
        let variant = match display {
            Display::Color => quote!(Color),
            Display::Angle => quote!(Angle),
            Display::Length => quote!(Length),
            Display::Slider => quote!(Slider),
            Display::Hidden => quote!(Hidden),
        };
        texts.extend(quote!(.shown_as(#r::EditorDisplay::#variant)));
    }
    texts
}

/// The texts of a type, when it has any.
fn type_texts(r: &TokenStream, attrs: &TypeAttrs) -> TokenStream {
    let editor = editor_texts(r, &attrs.editor);
    if attrs.doc.is_empty() && editor.is_empty() {
        return TokenStream::new();
    }
    let doc = &attrs.doc;
    quote!(.with_texts(&#r::TypeTexts::documented(#doc) #editor))
}

/// Where a value built from nothing is made: in a function that gives an `Option`, or one
/// that gives a `Result`.
#[derive(Clone, Copy)]
enum Made {
    Optional,
    Fallible,
}

/// The value a field starts with when its owner is built from nothing: its `default`, or
/// the starting value of its type; when it has none, the function gives `None`, or
/// `NoDefault`.
fn field_start(r: &TokenStream, field: &FieldInfo, made: Made) -> TokenStream {
    let ty = field.ty;
    let absent = match made {
        Made::Optional => quote!(?),
        Made::Fallible => quote!(.ok_or(#r::ReflectError::NoDefault)?),
    };
    match (&field.attrs.default, field.attrs.skip) {
        (Some(FieldDefault::Expr(expr)), _) => quote!(#expr),
        (Some(FieldDefault::OfType), _) => quote!(<#ty as ::core::default::Default>::default()),
        (None, false) => quote!(<#ty as #r::Reflected>::starting()#absent),
        (None, true) => {
            quote!((#r::derive_support::DefaultProbe::<#ty>::STARTING #absent)())
        }
    }
}

/// Builds `#path { member: value, … }`, every field at the value `start` gives it.
fn build(
    path: &TokenStream,
    fields: &[FieldInfo],
    mut start: impl FnMut(&FieldInfo) -> TokenStream,
) -> TokenStream {
    let values = fields.iter().map(|field| {
        let member = &field.member;
        let value = start(field);
        quote!(#member: #value)
    });
    quote!(#path { #(#values),* })
}

/// Writes the `Reflected` and `Reflect` of a type.
pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a reflected type has no parameter: its descriptor is one static description",
        ));
    }
    let attrs = TypeAttrs::read(&input.attrs)?;
    let Some(stable_name) = attrs.name.clone() else {
        return Err(syn::Error::new(
            input.ident.span(),
            "a reflected type says its stable name: `#[reflect(name = \"module.name\")]`",
        ));
    };
    match &input.data {
        Data::Struct(data) => derive_struct(input, &attrs, &stable_name, &data.fields),
        Data::Enum(data) => derive_enum(input, &attrs, &stable_name, data),
        Data::Union(data) => Err(syn::Error::new(
            data.union_token.span,
            "a union is not reflected: which field holds the value is not known",
        )),
    }
}

/// The checks every type has: its stable name and former names, each at its place; whether
/// it implements `Default` when it says so.
fn type_checks(r: &TokenStream, ident: &Ident, attrs: &TypeAttrs, name: &LitStr) -> TokenStream {
    let owner = ident.to_string();
    let mut checks = check_at(
        name.span(),
        &quote!(#r::derive_support::is_stable_name(#name)),
        &format!(
            "the stable name `{}` of `{owner}` is outside `module.name`: segments \
             `[a-z][a-z0-9_]*` joined by dots",
            name.value()
        ),
    );
    checks.extend(check_aliases(
        &quote!(#r::derive_support::is_stable_name),
        &attrs.aliases,
        |alias| format!("the former stable name `{alias}` of `{owner}` is outside `module.name`"),
    ));
    if attrs.default {
        checks.extend(check_at(
            ident.span(),
            &quote!(#r::derive_support::DefaultProbe::<#ident>::STARTING.is_some()),
            &format!(
                "`{owner}` says `default`, its starting value is its `Default`: it implements none"
            ),
        ));
    }
    checks
}

/// Writes the derivation of a structure.
fn derive_struct(
    input: &DeriveInput,
    attrs: &TypeAttrs,
    stable_name: &LitStr,
    fields: &Fields,
) -> syn::Result<TokenStream> {
    let r = reflect_crate(attrs);
    let ident = &input.ident;
    let owner = ident.to_string();
    let (shape, fields) = read_fields(fields)?;
    let reflected: Vec<&FieldInfo> = fields.iter().filter(|field| !field.attrs.skip).collect();
    if shape == Shape::Ranked
        && let Some(flattened) = reflected.iter().find(|field| field.attrs.flatten)
    {
        return Err(syn::Error::new(
            flattened.span,
            "a field by rank is not flattened: the fields of its type keep their names, which \
             a structure of fields by rank has none of",
        ));
    }
    let own: Vec<&FieldInfo> = reflected
        .iter()
        .copied()
        .filter(|field| !field.attrs.flatten)
        .collect();
    refuse_twice(&field_names(&own), &format!("the fields of `{owner}`"))?;

    let mut descs = Vec::new();
    let mut checks = type_checks(&r, ident, attrs, stable_name);
    for (position, field) in reflected.iter().enumerate() {
        if field.attrs.flatten {
            descs.push(TokenStream::new());
            checks.extend(flatten_checks(&r, position, &owner, &reflected));
            continue;
        }
        let code = field_code(&r, field, &owner, &fields)?;
        descs.push(code.desc);
        checks.extend(code.checks);
    }

    // The starting value: the `Default` of the type; or, without it, each field by its
    // `default` or the starting value of its type (none when one has none). Only a
    // structure whose every field has a `default` — a flattened field counting the starting
    // value its type shows — shows one in its descriptor.
    let defaults = fields
        .iter()
        .filter(|field| field.attrs.default.is_some())
        .count();
    if defaults > 0 {
        if attrs.default {
            return Err(syn::Error::new(
                ident.span(),
                "the type says `default`, its starting value is its `Default`: its fields take \
                 no `default`",
            ));
        }
        checks.extend(check_at(
            ident.span(),
            &quote!(#r::derive_support::DefaultProbe::<#ident>::STARTING.is_none()),
            &format!(
                "`{owner}` implements `Default`: that is its starting value, and its fields take \
                 no `default`"
            ),
        ));
    }
    let (some, none) = (some(), none());
    let make = local("make");
    let fieldwise = || {
        build(&quote!(Self), &fields, |field| {
            field_start(&r, field, Made::Optional)
        })
    };
    // A type that says `default` has one, and a type with a field `default` has none, both
    // checked above: only the other ones ask at compile time.
    let starting = if attrs.default {
        quote!(#r::derive_support::DefaultProbe::<Self>::STARTING.map(|#make| #make()))
    } else if defaults > 0 {
        let fieldwise = fieldwise();
        quote!(#some(#fieldwise))
    } else {
        let fieldwise = fieldwise();
        quote! {
            match #r::derive_support::DefaultProbe::<Self>::STARTING {
                #some(#make) => #some(#make()),
                #none => #some(#fieldwise),
            }
        }
    };
    // A field flattened without a `default` starts as its type does: it counts as having a
    // `default` when the descriptor of its type shows a starting value, known at compile time,
    // as its twin written flat would give each of its fields one.
    let flattened_starts: Vec<TokenStream> = fields
        .iter()
        .filter(|field| field.attrs.flatten && field.attrs.default.is_none())
        .map(|field| {
            let ty = field.ty;
            quote!(<#ty as #r::Reflected>::TYPE_DESC.default_value.is_some())
        })
        .collect();
    let probed = quote!(#r::derive_support::DefaultProbe::<Self>::BOXED);
    // The starting value boxed, when it is chosen at compile time: a constant of its own, as a
    // choice is not promoted into the descriptor.
    let mut started_item = TokenStream::new();
    let boxed = if defaults + flattened_starts.len() != fields.len() || fields.is_empty() {
        probed
    } else if flattened_starts.is_empty() {
        // Every field has a `default`: the same value as `starting`, which no `?` can miss.
        let every = fieldwise();
        quote!(#some((|| -> ::std::boxed::Box<dyn #r::Reflect> {
            ::std::boxed::Box::new(#every)
        }) as fn() -> ::std::boxed::Box<dyn #r::Reflect>))
    } else {
        // `starting`, boxed, when every type flattened starts; a type whose fields are all
        // flattened keeps its `Default` first, as `starting` does.
        let started = quote! {
            if #(#flattened_starts)&&* {
                #some(#r::derive_support::boxed_starting::<#ident>
                    as fn() -> ::std::boxed::Box<dyn #r::Reflect>)
            } else {
                #none
            }
        };
        let chosen = if defaults > 0 {
            started
        } else {
            quote!(match #r::derive_support::DefaultProbe::<#ident>::BOXED {
                #some(#make) => #some(#make),
                #none => #started,
            })
        };
        let name = local("STARTING_BOXED");
        started_item = quote! {
            const #name: ::core::option::Option<fn() -> ::std::boxed::Box<dyn #r::Reflect>> =
                #chosen;
        };
        quote!(#name)
    };

    let constructor = match shape {
        Shape::Named | Shape::Unit => quote!(structure),
        Shape::Ranked => quote!(tuple),
    };
    let version = attrs.version.unwrap_or(FIRST_VERSION);
    let index = local("index");
    let flattens = reflected.iter().any(|field| field.attrs.flatten);
    let (fields_desc, joined, field_body, field_mut_body) = if flattens {
        let flat = flattened_fields(&r, ident, &reflected, &descs, &index);
        (
            quote!(<Self as #r::derive_support::FlattenedFields>::FIELDS),
            flat.joined,
            flat.field_body,
            flat.field_mut_body,
        )
    } else {
        let members: Vec<&Member> = reflected.iter().map(|field| &field.member).collect();
        (
            quote!(&[#(#descs),*]),
            TokenStream::new(),
            rank_match(&index, &members, &quote!(&)),
            rank_match(&index, &members, &quote!(&mut)),
        )
    };
    let mut type_desc = quote!(#r::TypeDesc::#constructor(
        ::core::any::TypeId::of::<Self>(), #stable_name, #version, #fields_desc, #boxed));
    // Its own skipped fields, and those of the structures it flattens; joined by `|`, which a
    // constant promoted in place takes, where `||` would not be.
    let skips_own = fields.iter().any(|field| field.attrs.skip);
    let flattened_types = reflected
        .iter()
        .filter(|field| field.attrs.flatten)
        .map(|field| field.ty);
    type_desc.extend(quote!(.with_skipped_fields(
        #skips_own #(| <#flattened_types as #r::Reflected>::TYPE_DESC.skips_fields)*
    )));
    let value_kind = mark_type(&r, attrs, &mut type_desc);
    type_desc.extend(type_texts(&r, attrs));
    let methods = common_reflect_methods(&r, &index, &field_body, &field_mut_body);

    Ok(quote! {
        const _: () = {
            use #r::derive_support::WithoutDefault as _;
            #joined
            #started_item
            impl #r::Reflected for #ident {
                const VALUE_KIND: #r::ValueKind = #value_kind;
                const TYPE_DESC: &'static #r::TypeDesc = &#type_desc;
                fn starting() -> ::core::option::Option<Self> {
                    #starting
                }
            }
            impl #r::Reflect for #ident {
                #methods
            }
            const _: () = {
                #checks
            };
        };
    })
}

/// The methods of `Reflect` a structure and an enumeration write alike: the descriptor, the field
/// at a rank (`field_body`, `field_mut_body`, over the local `index`), the copy of a value and the
/// visit of a composite.
fn common_reflect_methods(
    r: &TokenStream,
    index: &Ident,
    field_body: &TokenStream,
    field_mut_body: &TokenStream,
) -> TokenStream {
    let (other, visitor) = (local("other"), local("visitor"));
    quote! {
        fn type_desc(&self) -> &'static #r::TypeDesc {
            <Self as #r::Reflected>::TYPE_DESC
        }
        fn field(&self, #index: usize) -> ::core::option::Option<&dyn #r::Reflect> {
            #field_body
        }
        fn field_mut(
            &mut self,
            #index: usize,
        ) -> ::core::option::Option<&mut dyn #r::Reflect> {
            #field_mut_body
        }
        fn set_from(
            &mut self,
            #other: &dyn #r::Reflect,
        ) -> ::core::result::Result<(), #r::ReflectError> {
            #r::copy_value(self, #other)
        }
        fn visit(&self, #visitor: &mut dyn #r::ValueVisitor) {
            #r::visit_composite(self, #visitor);
        }
    }
}

/// The checks of a flattened field, at compile time where the descriptors are known: its type
/// is a structure of named fields; no name or former name of its fields is that of a field of
/// the owner, nor of the fields of a field flattened before it. The field is `reflected[position]`.
fn flatten_checks(
    r: &TokenStream,
    position: usize,
    owner: &str,
    reflected: &[&FieldInfo],
) -> TokenStream {
    let field = reflected[position];
    let ty = field.ty;
    let name = &field.name;
    let fields = quote!(<#ty as #r::Reflected>::TYPE_DESC.fields);
    let mut checks = check_at(
        field.span,
        &quote!(#r::derive_support::flattens(<#ty as #r::Reflected>::TYPE_DESC)),
        &format!(
            "the field `{name}` of `{owner}` is flattened: its type is a structure of named fields"
        ),
    );
    for (at, other) in reflected.iter().enumerate() {
        if other.attrs.flatten {
            // Each pair of flattened fields once: the later one checks the earlier.
            if at < position {
                let other_ty = other.ty;
                let other_name = &other.name;
                checks.extend(check_at(
                    field.span,
                    &quote!(!#r::derive_support::share_a_name(
                        #fields,
                        <#other_ty as #r::Reflected>::TYPE_DESC.fields
                    )),
                    &format!(
                        "the fields flattened from `{name}` and from `{other_name}` into \
                         `{owner}` share a name or a former name"
                    ),
                ));
            }
            continue;
        }
        let names = std::iter::once((other.name.clone(), other.name_span)).chain(
            other
                .attrs
                .aliases
                .iter()
                .map(|alias| (alias.value(), alias.span())),
        );
        for (own, at) in names {
            checks.extend(check_at(
                at,
                &quote!(!#r::derive_support::names_a_field(#fields, #own)),
                &format!(
                    "the name `{own}` of a field of `{owner}` is also a name or a former name of \
                     the fields flattened from `{name}`"
                ),
            ));
        }
    }
    checks
}

/// A `match` on `rank` that gives each of `members` at its place, borrowed by `borrow` (`&` or
/// `&mut`), and none past them: the body of `field` or `field_mut` over a run of fields.
fn rank_match(rank: &Ident, members: &[&Member], borrow: &TokenStream) -> TokenStream {
    let (some, none) = (some(), none());
    let ranks = 0..members.len();
    quote! {
        match #rank {
            #(#ranks => #some(#borrow self.#members),)*
            _ => #none,
        }
    }
}

/// What a structure that flattens some of its fields writes beside the usual derivation.
struct Flattened {
    /// The implementation of `FlattenedFields`: its descriptors joined, once.
    joined: TokenStream,
    /// The body of `field`.
    field_body: TokenStream,
    /// The body of `field_mut`.
    field_mut_body: TokenStream,
}

/// Writes the descriptors of a structure that flattens some of its fields, joined at compile
/// time, and the bodies of `field` and `field_mut`. The rank of a field is its place among the
/// fields described: a run of its own fields is a `match` on the rank, as without flattening;
/// a field flattened is the next ranks, as many as its type has fields, a count known at
/// compile time, handed to the `field` of its type. Reaching a field costs a comparison and a
/// subtraction by part before it, never a search; nothing is computed at start.
fn flattened_fields(
    r: &TokenStream,
    ident: &Ident,
    reflected: &[&FieldInfo],
    descs: &[TokenStream],
    index: &Ident,
) -> Flattened {
    /// A part of the structure: a run of its own fields, or one field flattened.
    enum Part<'a> {
        Own(Vec<&'a Member>),
        Flattened(&'a FieldInfo<'a>),
    }
    let mut parts: Vec<Part> = Vec::new();
    let mut joined_parts = Vec::new();
    let mut counts = Vec::new();
    for (field, desc) in reflected.iter().zip(descs) {
        if field.attrs.flatten {
            let ty = field.ty;
            let fields = quote!(<#ty as #r::Reflected>::TYPE_DESC.fields);
            counts.push(quote!(#fields.len()));
            joined_parts.push(fields);
            parts.push(Part::Flattened(field));
            continue;
        }
        joined_parts.push(quote!(&[#desc]));
        counts.push(quote!(1usize));
        match parts.last_mut() {
            Some(Part::Own(run)) => run.push(&field.member),
            _ => parts.push(Part::Own(vec![&field.member])),
        }
    }
    let (rank, count) = (local("rank"), local("count"));
    // The steps of `field` (`mutable` false) or `field_mut`: each part but the last takes the
    // rank when it is within its count, and passes on the rest; the last takes what is left.
    let steps = |mutable: bool| {
        let (borrow, reach) = if mutable {
            (quote!(&mut), quote!(field_mut))
        } else {
            (quote!(&), quote!(field))
        };
        let last = parts.len().saturating_sub(1);
        let mut written = TokenStream::new();
        for (at, part) in parts.iter().enumerate() {
            let (length, take) = match part {
                Part::Own(run) => {
                    let length = run.len();
                    (quote!(#length), rank_match(&rank, run, &borrow))
                }
                Part::Flattened(field) => {
                    let ty = field.ty;
                    let member = &field.member;
                    (
                        quote!(const { <#ty as #r::Reflected>::TYPE_DESC.fields.len() }),
                        quote!(#r::Reflect::#reach(#borrow self.#member, #rank)),
                    )
                }
            };
            if at == last {
                written.extend(take);
            } else {
                written.extend(quote! {
                    let #count: usize = #length;
                    if #rank < #count {
                        return #take;
                    }
                    #rank -= #count;
                });
            }
        }
        // One part reads the rank as it is: nothing is subtracted from it.
        let binding = if parts.len() > 1 {
            quote!(let mut #rank = #index;)
        } else {
            quote!(let #rank = #index;)
        };
        quote! {
            #binding
            #written
        }
    };
    let joined = quote! {
        impl #r::derive_support::FlattenedFields for #ident {
            const FIELDS: &'static [#r::FieldDesc] = &#r::derive_support::joined_fields::<
                { 0usize #(+ #counts)* },
            >(&[#(#joined_parts),*]);
        }
    };
    Flattened {
        joined,
        field_body: steps(false),
        field_mut_body: steps(true),
    }
}

/// Adds the former names of the type to its descriptor, and marks it when it is a link;
/// gives the kind of a value of the type.
fn mark_type(r: &TokenStream, attrs: &TypeAttrs, type_desc: &mut TokenStream) -> TokenStream {
    if !attrs.aliases.is_empty() {
        let aliases = &attrs.aliases;
        type_desc.extend(quote!(.with_aliases(&[#(#aliases),*])));
    }
    if attrs.relation {
        type_desc.extend(quote!(.with_value_kind(#r::ValueKind::Relation)));
        quote!(#r::ValueKind::Relation)
    } else {
        quote!(#r::ValueKind::Composite)
    }
}

/// A name in `snake_case`: words split before a capital that follows a small letter or a
/// digit, and before the last capital of a run followed by a small letter; a run of
/// capitals is one word (`RGB` → `rgb`, `HDRPq` → `hdr_pq`), and an underscore already
/// written separates words once (`Foo_Bar` → `foo_bar`).
pub(crate) fn snake_case(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (at, &c) in chars.iter().enumerate() {
        if c == '_' {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        if c.is_uppercase() && at > 0 && !out.ends_with('_') {
            let before = chars[at - 1];
            let after = chars.get(at + 1).copied();
            let starts_word = before.is_lowercase()
                || before.is_ascii_digit()
                || (before.is_uppercase() && after.is_some_and(char::is_lowercase));
            if starts_word {
                out.push('_');
            }
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// Writes the derivation of an enumeration.
fn derive_enum(
    input: &DeriveInput,
    attrs: &TypeAttrs,
    stable_name: &LitStr,
    data: &syn::DataEnum,
) -> syn::Result<TokenStream> {
    let r = reflect_crate(attrs);
    let ident = &input.ident;
    let owner = ident.to_string();
    if data.variants.is_empty() {
        return Err(syn::Error::new(
            ident.span(),
            "an enumeration without variants has no value to reflect",
        ));
    }
    let (some, none, ok, err) = (some(), none(), ok(), err());
    let (index, value, rank, source) = (
        local("index"),
        local("value"),
        local("rank"),
        local("source"),
    );
    let mut checks = type_checks(&r, ident, attrs, stable_name);
    let mut variant_names = Vec::new();
    let mut variant_descs = Vec::new();
    let mut field_arms = Vec::new();
    let mut rank_arms = Vec::new();
    let mut skipped_arms = Vec::new();
    let mut asks_skipped = false;
    let mut select_arms = Vec::new();
    let mut select_with_arms = Vec::new();
    let mut adopt_arms = Vec::new();
    let mut chosen_arms = Vec::new();
    // Whether a variant has a field the reflection skips.
    let mut skips_fields = false;
    for (variant_rank, variant) in data.variants.iter().enumerate() {
        let variant_attrs = VariantAttrs::read(&variant.attrs)?;
        let (name, name_span) = match &variant_attrs.rename {
            Some(rename) => (rename.value(), rename.span()),
            None => (
                snake_case(&variant.ident.unraw().to_string()),
                variant.ident.span(),
            ),
        };
        variant_names.push((name.clone(), name_span));
        checks.extend(check_at(
            name_span,
            &quote!(#r::derive_support::is_name_segment(#name)),
            &format!("the name `{name}` of a variant of `{owner}` is outside `[a-z][a-z0-9_]*`"),
        ));
        variant_names.extend(
            variant_attrs
                .aliases
                .iter()
                .map(|alias| (alias.value(), alias.span())),
        );
        checks.extend(check_aliases(
            &quote!(#r::derive_support::is_name_segment),
            &variant_attrs.aliases,
            |alias| {
                format!(
                    "the former name `{alias}` of the variant `{name}` of `{owner}` is outside \
                     `[a-z][a-z0-9_]*`"
                )
            },
        ));
        let (shape, fields) = read_fields(&variant.fields)?;
        if let Some(flattened) = fields.iter().find(|field| field.attrs.flatten) {
            return Err(syn::Error::new(
                flattened.span,
                "a field of a variant is not flattened: flatten it in a structure the variant \
                 holds",
            ));
        }
        skips_fields |= fields.iter().any(|field| field.attrs.skip);
        let reflected: Vec<&FieldInfo> = fields.iter().filter(|field| !field.attrs.skip).collect();
        let label = format!("{owner}::{}", variant.ident);
        refuse_twice(
            &field_names(&reflected),
            &format!("the fields of `{label}`"),
        )?;
        let mut descs = Vec::new();
        for field in &reflected {
            let code = field_code(&r, field, &label, &fields)?;
            descs.push(code.desc);
            checks.extend(code.checks);
        }
        let mut desc = if reflected.is_empty() {
            quote!(#r::VariantDesc::unit(#name))
        } else if shape == Shape::Ranked {
            quote!(#r::VariantDesc::with_ranked(#name, &[#(#descs),*]))
        } else {
            quote!(#r::VariantDesc::with_named(#name, &[#(#descs),*]))
        };
        if !variant_attrs.aliases.is_empty() {
            let aliases = &variant_attrs.aliases;
            desc.extend(quote!(.with_aliases(&[#(#aliases),*])));
        }
        let editor = editor_texts(&r, &variant_attrs.editor);
        if !variant_attrs.doc.is_empty() || !editor.is_empty() {
            let doc = &variant_attrs.doc;
            desc.extend(quote!(.with_texts(&#r::VariantTexts::documented(#doc) #editor)));
        }
        variant_descs.push(desc);

        let variant_ident = &variant.ident;
        let path = quote!(Self::#variant_ident);
        for (field_rank, field) in reflected.iter().enumerate() {
            let member = &field.member;
            field_arms.push(quote!((#path { #member: #value, .. }, #field_rank) => #some(#value),));
        }
        rank_arms.push(quote!(#path { .. } => #variant_rank,));
        // What `field_start` asks of a skipped field without a `default`.
        let skipped: Vec<_> = fields
            .iter()
            .filter(|field| field.attrs.skip && field.attrs.default.is_none())
            .map(|field| field.ty)
            .collect();
        asks_skipped |= !skipped.is_empty();
        skipped_arms.push(quote!(#path { .. } =>
            true #(&& #r::derive_support::DefaultProbe::<#skipped>::STARTING.is_some())*,));
        let built = build(&path, &fields, |field| {
            field_start(&r, field, Made::Fallible)
        });
        select_arms.push(quote!(#variant_rank => #built,));
        if reflected.is_empty() {
            // A variant without fields, chosen by its name: made without the starting value
            // of the type.
            let chosen = build(&path, &fields, |field| {
                field_start(&r, field, Made::Optional)
            });
            chosen_arms.push(quote!(#variant_rank => #some(#chosen),));
        }
        match reflected.as_slice() {
            // One field without a `default`: made from the value given, so that a field
            // without a starting value (a reference to an entity) is still read.
            [only] if only.attrs.default.is_none() => {
                let built = build(&path, &fields, |field| {
                    if field.member == only.member {
                        let ty = field.ty;
                        quote!(#r::derive_support::made_from::<#ty>(#value)?)
                    } else {
                        field_start(&r, field, Made::Fallible)
                    }
                });
                select_with_arms.push(quote!(#variant_rank => #built,));
            }
            // Several fields: each made from the field of the source, a field without a
            // starting value included.
            [_, _, ..] => {
                let mut position = 0usize;
                let built = build(&path, &fields, |field| {
                    if field.attrs.skip {
                        return field_start(&r, field, Made::Fallible);
                    }
                    let ty = field.ty;
                    let at = position;
                    position += 1;
                    quote!(#r::derive_support::made_from::<#ty>(
                        #source.field(#at).ok_or(#r::ReflectError::NoSuchField)?
                    )?)
                });
                adopt_arms.push(quote!(#variant_rank => #built,));
            }
            _ => {}
        }
    }
    refuse_twice(&variant_names, &format!("the variants of `{owner}`"))?;

    let version = attrs.version.unwrap_or(FIRST_VERSION);
    let mut type_desc = quote!(#r::TypeDesc::enumeration(
        ::core::any::TypeId::of::<Self>(),
        #stable_name,
        #version,
        &[#(#variant_descs),*],
        #r::derive_support::DefaultProbe::<Self>::BOXED
    ));
    if skips_fields {
        type_desc.extend(quote!(.with_skipped_fields(true)));
    }
    let value_kind = mark_type(&r, attrs, &mut type_desc);
    type_desc.extend(type_texts(&r, attrs));

    // The same arms read and write: the binding takes the mutability of `self`.
    let field_body = if field_arms.is_empty() {
        quote!({
            let _ = #index;
            #none
        })
    } else {
        quote!(match (self, #index) {
            #(#field_arms)*
            _ => #none,
        })
    };
    let select_with = if select_with_arms.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            fn select_variant_with(
                &mut self,
                #rank: usize,
                #value: &dyn #r::Reflect,
            ) -> ::core::result::Result<(), #r::ReflectError> {
                if #r::Reflect::variant_rank(self) == #some(#rank) {
                    return #r::Reflect::field_mut(self, 0)
                        .ok_or(#r::ReflectError::NoSuchField)?
                        .set_from(#value);
                }
                *self = match #rank {
                    #(#select_with_arms)*
                    _ => {
                        #r::Reflect::select_variant(self, #rank)?;
                        return #r::Reflect::field_mut(self, 0)
                            .ok_or(#r::ReflectError::NoSuchField)?
                            .set_from(#value);
                    }
                };
                #ok(())
            }
        }
    };
    let adopt = if adopt_arms.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            fn adopt_variant(
                &mut self,
                #source: &dyn #r::Reflect,
            ) -> ::core::result::Result<(), #r::ReflectError> {
                let #rank = #source.variant_rank().ok_or(#r::ReflectError::TypeMismatch)?;
                *self = match #rank {
                    #(#adopt_arms)*
                    // A variant of one field or none, as the reflection does by default.
                    _ => {
                        return match #source.field(0) {
                            #some(#value) => #r::Reflect::select_variant_with(self, #rank, #value),
                            #none => #r::Reflect::select_variant(self, #rank),
                        };
                    }
                };
                #ok(())
            }
        }
    };
    let check_skipped = if asks_skipped {
        quote! {
            fn check_copy(
                &self,
                _: ::core::option::Option<&dyn #r::Reflect>,
            ) -> ::core::result::Result<(), #r::ReflectError> {
                if match self {
                    #(#skipped_arms)*
                } {
                    #ok(())
                } else {
                    #err(#r::ReflectError::NoDefault)
                }
            }
        }
    } else {
        TokenStream::new()
    };
    let make = local("make");
    let methods = common_reflect_methods(&r, &index, &field_body, &field_body);
    let (chosen, made) = (local("chosen"), local("made"));
    // A rank past the variants, or a variant with fields: never made from its name alone.
    let from_chosen = if chosen_arms.is_empty() {
        quote! {
            let _ = #chosen;
            return #none;
        }
    } else {
        quote! {
            return match #chosen.rank {
                #(#chosen_arms)*
                _ => #none,
            };
        }
    };
    Ok(quote! {
        const _: () = {
            use #r::derive_support::WithoutDefault as _;
            impl #r::Reflected for #ident {
                const VALUE_KIND: #r::ValueKind = #value_kind;
                const TYPE_DESC: &'static #r::TypeDesc = &#type_desc;
                fn starting() -> ::core::option::Option<Self> {
                    #r::derive_support::DefaultProbe::<Self>::STARTING.map(|#make| #make())
                }
                fn from_reflected(
                    #value: &dyn #r::Reflect,
                ) -> ::core::option::Option<Self> {
                    if let #some(#chosen) = #r::value_as::<#r::ChosenVariant>(#value) {
                        #from_chosen
                    }
                    let mut #made = <Self as #r::Reflected>::starting()?;
                    #r::Reflect::set_from(&mut #made, #value).ok()?;
                    #some(#made)
                }
            }
            impl #r::Reflect for #ident {
                #methods
                fn variant_rank(&self) -> ::core::option::Option<usize> {
                    #some(match self {
                        #(#rank_arms)*
                    })
                }
                fn select_variant(
                    &mut self,
                    #rank: usize,
                ) -> ::core::result::Result<(), #r::ReflectError> {
                    if #r::Reflect::variant_rank(self) == #some(#rank) {
                        return #ok(());
                    }
                    *self = match #rank {
                        #(#select_arms)*
                        _ => return #err(#r::ReflectError::NoSuchField),
                    };
                    #ok(())
                }
                #select_with
                #adopt
                #check_skipped
            }
            const _: () = {
                #checks
            };
        };
    })
}

#[cfg(test)]
mod tests;
