//! What `#[derive(Reflect)]` writes: the descriptor of the type, built with the constructors
//! a person would call by hand (`TypeDesc::structure`, `FieldDesc::of`, `with_*`), and the
//! `Reflect` of the type, a `match` on the rank of each field. Linear in the fields: one
//! descriptor of field, one arm of each `match`, one check at compile time.
//!
//! What the tokens do not tell (whether the type implements `Default`, the kind of a field,
//! the unit or the color space a text names), the expansion asks the compiler through
//! constants of `t3dd_reflect::derive_support`, and a refusal there is a compile error that
//! names the field.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields, Ident, Index, LitStr, Member, Type};

use crate::attrs::{
    Bound, Display, Editor, FieldAttrs, FieldDefault, TimecodeSource, TypeAttrs, VariantAttrs,
};

/// The version of a type that does not say its own: its first.
const FIRST_VERSION: u32 = 1;

/// The path of the reflection, as the expansion names it.
fn reflect_crate() -> TokenStream {
    quote!(::t3dd_reflect)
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
        let (member, name) = match &field.ident {
            Some(ident) => {
                let name = match &attrs.rename {
                    Some(rename) => rename.value(),
                    None => ident.unraw().to_string(),
                };
                (Member::Named(ident.clone()), name)
            }
            None => {
                if let Some(rename) = &attrs.rename {
                    return Err(syn::Error::new(
                        rename.span(),
                        "a field by rank is named by its rank: it takes no `rename`",
                    ));
                }
                (Member::Unnamed(Index::from(position)), rank.to_string())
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
        });
    }
    Ok((shape, read))
}

/// The text of a refusal at compile time, given as is to `panic!("{}", …)`.
fn panic_text(text: &str) -> LitStr {
    LitStr::new(text, Span::call_site())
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
    let item_kind = quote!(<#ty as #r::Reflected>::ITEM_KIND);
    let mut desc = quote!(#r::FieldDesc::of::<#ty>(#name));
    let mut checks = TokenStream::new();
    let label = format!("the field `{name}` of `{owner}`");

    if !attrs.aliases.is_empty() {
        let aliases = &attrs.aliases;
        desc.extend(quote!(.with_aliases(&[#(#aliases),*])));
    }
    if attrs.text_key {
        if attrs.timecode.is_some() {
            return Err(syn::Error::new(
                field.span,
                "a field is a key of text or a time code, not both",
            ));
        }
        desc.extend(quote!(.with_value_kind(#r::ValueKind::TextKey)));
        let message = panic_text(&format!(
            "{label} is declared `text_key`: it holds a text, a list of texts or an optional text"
        ));
        checks.extend(quote!(assert!(matches!(#item_kind, #r::ValueKind::Text), "{}", #message);));
    }
    match &attrs.timecode {
        Some(source) => {
            let source = match source {
                TimecodeSource::Fixed {
                    num,
                    den,
                    drop_frame,
                } => quote!(#r::TimecodeFormatSource::Fixed(#r::derive_support::TimecodeFormat {
                    rate: #r::derive_support::Rate::new_const(#num, #den),
                    drop_frame: #drop_frame,
                })),
                TimecodeSource::Field(format_field) => {
                    let wanted = format_field.value();
                    let Some(sibling) = siblings.iter().find(|sibling| {
                        !sibling.attrs.skip && sibling.name == wanted && sibling.name != *name
                    }) else {
                        return Err(syn::Error::new(
                            format_field.span(),
                            format!(
                                "no field `{wanted}` beside this one holds the format of the time code"
                            ),
                        ));
                    };
                    let format_ty = sibling.ty;
                    let message = panic_text(&format!(
                        "the field `{wanted}` named by the time code of {label} is not a `TimecodeFormat`"
                    ));
                    checks.extend(quote!(assert!(
                        matches!(<#format_ty as #r::Reflected>::VALUE_KIND, #r::ValueKind::TimecodeFormat),
                        "{}",
                        #message
                    );));
                    quote!(#r::TimecodeFormatSource::Field(#format_field))
                }
            };
            desc.extend(quote!(.with_value_kind(#r::ValueKind::Timecode { format: #source })));
            let message = panic_text(&format!(
                "{label} says where the format of its time code comes from, but holds no time code"
            ));
            checks.extend(quote!(assert!(matches!(#item_kind, #r::ValueKind::Timecode { .. }), "{}", #message);));
        }
        None => {
            let message = panic_text(&format!(
                "ecs.timecode_without_format: {label} is a time code, which names no instant \
                 without its format: say where it comes from, \
                 `#[reflect(timecode(format = \"24000/1001\", drop_frame = false))]` or \
                 `#[reflect(timecode(format_field = \"<field>\"))]`"
            ));
            checks.extend(quote!(assert!(!matches!(#item_kind, #r::ValueKind::Timecode { .. }), "{}", #message);));
        }
    }
    if let Some((min, max)) = attrs.range {
        let [min, max] = [min, max].map(|bound| match bound {
            Bound::Int(value) => quote!(#r::derive_support::Bound::Int(#value)),
            Bound::Float(value) => quote!(#r::derive_support::Bound::Float(#value)),
        });
        let message = panic_text(&format!(
            "the range of {label} does not fit its kind: integer bounds within what its integer \
             holds, the least first"
        ));
        desc.extend(quote!(.with_range(
            #r::derive_support::checked_range(#item_kind, #min, #max, #message)
        )));
    }
    if let Some((min, max)) = attrs.length {
        desc.extend(quote!(.with_length(#min, #max)));
    }
    if let Some(pattern) = &attrs.pattern {
        desc.extend(quote!(.with_pattern(#pattern)));
    }
    if let Some(unit) = &attrs.unit {
        let message = panic_text(&format!(
            "the unit `{}` of {label} is not in the closed list of units; a count is written \
             `count(<noun>)`",
            unit.value()
        ));
        desc.extend(quote!(.with_unit(#r::derive_support::checked_unit(#unit, #message))));
    }
    if let Some(space) = &attrs.color_space {
        let message = panic_text(&format!(
            "the color space `{}` of {label} is not a known one (`srgb`, `linear_srgb`, \
             `display_p3`, `linear_display_p3`, `rec2020_linear`, `rec2100_pq`, `rec2100_hlg`, \
             `acescg`, `aces2065_1`, `cie_xyz_d65`), nor a space a project names, \
             `named:<key>` with a key in `[a-z][a-z0-9_]*` of 31 bytes at most",
            space.value()
        ));
        desc.extend(quote!(.with_color_space(
            #r::derive_support::checked_color_space(#space, #message)
        )));
    } else if matches!(attrs.editor.display, Some(Display::Color)) {
        return Err(syn::Error::new(
            field.span,
            format!(
                "{label} is shown as a color: say the space its values are written in, \
                 `color_space = \"linear_srgb\"`"
            ),
        ));
    }
    let mut flags = TokenStream::new();
    if attrs.read_only {
        flags.extend(quote!(.with_flags(#r::FieldFlags::READ_ONLY)));
    }
    match attrs.replicate {
        Some(true) => flags.extend(quote!(.with_flags(#r::FieldFlags::REPLICATED))),
        Some(false) => flags.extend(quote!(.without_flags(#r::FieldFlags::REPLICATED))),
        None => {}
    }
    if attrs.saved == Some(false) {
        flags.extend(quote!(.without_flags(#r::FieldFlags::SAVED)));
    }
    desc.extend(flags);
    if let Some(setting) = &attrs.quantize {
        desc.extend(quote!(.with_quantize(#setting)));
    }
    let doc = &attrs.doc;
    let mut texts = quote!(#r::FieldTexts::documented(#doc));
    texts.extend(editor_texts(r, &attrs.editor));
    let together = match attrs.editor.multi_edit {
        Some(false) => quote!(false),
        explicit => {
            if explicit == Some(true) {
                let message = panic_text(&format!(
                    "{label} is never edited across several objects: a reference to an \
                     entity, a link or a stable identity takes no `multi_edit = true`"
                ));
                checks.extend(quote!(assert!(#r::derive_support::edited_together(#item_kind), "{}", #message);));
            }
            quote!(#r::derive_support::edited_together(#item_kind))
        }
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

/// The value a field starts with when its owner is built from nothing: its default, or the
/// starting value of its type (`None` from the function when it has none).
fn field_start(r: &TokenStream, field: &FieldInfo) -> TokenStream {
    let ty = field.ty;
    match (&field.attrs.default, field.attrs.skip) {
        (Some(FieldDefault::Expr(expr)), _) => quote!(#expr),
        (Some(FieldDefault::OfType), _) => quote!(<#ty as ::core::default::Default>::default()),
        (None, false) => {
            quote!(<#ty as #r::Reflected>::starting().ok_or(#r::ReflectError::NoDefault)?)
        }
        (None, true) => quote!((#r::derive_support::DefaultProbe::<#ty>::STARTING
            .ok_or(#r::ReflectError::NoDefault)?)()),
    }
}

/// The value a field holds when its owner is built from nothing and every field has a
/// default: the default.
fn field_default(field: &FieldInfo) -> TokenStream {
    let ty = field.ty;
    match &field.attrs.default {
        Some(FieldDefault::Expr(expr)) => quote!(#expr),
        _ => quote!(<#ty as ::core::default::Default>::default()),
    }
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

/// The checks every type has: its names, and whether it implements `Default` when it says
/// so.
fn type_checks(r: &TokenStream, ident: &Ident, attrs: &TypeAttrs) -> TokenStream {
    let owner = ident.to_string();
    let names = panic_text(&format!(
        "a name of `{owner}` is outside the grammar: its stable name and former names \
         `module.name`, names of fields and variants and their former names `[a-z][a-z0-9_]*`, \
         a setting of quantization `domain.name`"
    ));
    let mut checks = quote!(assert!(
        #r::derive_support::names_are_valid(<#ident as #r::Reflected>::TYPE_DESC),
        "{}",
        #names
    ););
    if attrs.default.is_some() {
        let message = panic_text(&format!(
            "`{owner}` says `default`, its starting value is its `Default`: it implements none"
        ));
        checks.extend(quote!(assert!(
            #r::derive_support::DefaultProbe::<#ident>::STARTING.is_some(),
            "{}",
            #message
        );));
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
    let r = reflect_crate();
    let ident = &input.ident;
    let owner = ident.to_string();
    let (shape, fields) = read_fields(fields)?;
    let reflected: Vec<&FieldInfo> = fields.iter().filter(|field| !field.attrs.skip).collect();

    let mut descs = Vec::new();
    let mut checks = type_checks(&r, ident, attrs);
    for field in &reflected {
        let code = field_code(&r, field, &owner, &fields)?;
        descs.push(code.desc);
        checks.extend(code.checks);
    }

    // The starting value: the `Default` of the type, or every field by its default.
    let defaults = fields
        .iter()
        .filter(|field| field.attrs.default.is_some())
        .count();
    if defaults > 0 && attrs.default.is_some() {
        return Err(syn::Error::new(
            ident.span(),
            "the type says `default`, its starting value is its `Default`: its fields take no \
             `default`",
        ));
    }
    let (starting, boxed, fieldwise) = if defaults == 0 {
        (
            quote!(#r::derive_support::DefaultProbe::<Self>::STARTING.map(|make| make())),
            quote!(#r::derive_support::DefaultProbe::<Self>::BOXED),
            TokenStream::new(),
        )
    } else if defaults == fields.len() {
        let values = fields.iter().map(|field| {
            let member = &field.member;
            let value = field_default(field);
            quote!(#member: #value)
        });
        let message = panic_text(&format!(
            "`{owner}` implements `Default`: that is its starting value, and its fields take no \
             `default`"
        ));
        checks.extend(quote!(assert!(
            #r::derive_support::DefaultProbe::<#ident>::STARTING.is_none(),
            "{}",
            #message
        );));
        (
            quote!(Some(starting_value())),
            quote!(Some(boxed_starting_value)),
            quote! {
                fn starting_value() -> #ident {
                    #ident { #(#values),* }
                }
                fn boxed_starting_value() -> ::std::boxed::Box<dyn #r::Reflect> {
                    ::std::boxed::Box::new(starting_value())
                }
            },
        )
    } else {
        return Err(syn::Error::new(
            ident.span(),
            "the starting value of a structure is its `Default`, or a `default` on every field, \
             skipped ones included: not some of them",
        ));
    };

    let constructor = match shape {
        Shape::Named | Shape::Unit => quote!(structure),
        Shape::Ranked => quote!(tuple),
    };
    let version = attrs.version.unwrap_or(FIRST_VERSION);
    let mut type_desc =
        quote!(#r::TypeDesc::#constructor(#stable_name, #version, &[#(#descs),*], #boxed));
    let value_kind = mark_type(&r, attrs, &mut type_desc);
    type_desc.extend(type_texts(&r, attrs));

    let arms: Vec<TokenStream> = reflected
        .iter()
        .enumerate()
        .map(|(rank, field)| {
            let member = &field.member;
            quote!(#rank => Some(&self.#member),)
        })
        .collect();
    let arms_mut: Vec<TokenStream> = reflected
        .iter()
        .enumerate()
        .map(|(rank, field)| {
            let member = &field.member;
            quote!(#rank => Some(&mut self.#member),)
        })
        .collect();

    Ok(quote! {
        const _: () = {
            use #r::derive_support::WithoutDefault;
            #fieldwise
            impl #r::Reflected for #ident {
                const VALUE_KIND: #r::ValueKind = #value_kind;
                const TYPE_DESC: &'static #r::TypeDesc = &#type_desc;
                fn starting() -> ::core::option::Option<Self> {
                    #starting
                }
            }
            impl #r::Reflect for #ident {
                fn type_desc(&self) -> &'static #r::TypeDesc {
                    <Self as #r::Reflected>::TYPE_DESC
                }
                fn field(&self, index: usize) -> ::core::option::Option<&dyn #r::Reflect> {
                    match index {
                        #(#arms)*
                        _ => None,
                    }
                }
                fn field_mut(&mut self, index: usize) -> ::core::option::Option<&mut dyn #r::Reflect> {
                    match index {
                        #(#arms_mut)*
                        _ => None,
                    }
                }
                fn set_from(&mut self, other: &dyn #r::Reflect) -> ::core::result::Result<(), #r::ReflectError> {
                    #r::copy_value(self, other)
                }
                fn visit(&self, visitor: &mut dyn #r::ValueVisitor) {
                    #r::visit_composite(self, visitor);
                }
            }
            const _: () = {
                #checks
            };
        };
    })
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

/// The stable name of a variant: its name in `snake_case`, or its `rename`.
fn variant_name(ident: &Ident, attrs: &VariantAttrs) -> String {
    if let Some(rename) = &attrs.rename {
        return rename.value();
    }
    let mut name = String::new();
    for (at, c) in ident.unraw().to_string().chars().enumerate() {
        if c.is_uppercase() {
            if at > 0 {
                name.push('_');
            }
            name.extend(c.to_lowercase());
        } else {
            name.push(c);
        }
    }
    name
}

/// Builds a variant with every field at the value `start` gives it.
fn build_variant(
    ident: &Ident,
    fields: &[FieldInfo],
    mut start: impl FnMut(&FieldInfo) -> TokenStream,
) -> TokenStream {
    let values = fields.iter().map(|field| {
        let member = &field.member;
        let value = start(field);
        quote!(#member: #value)
    });
    quote!(Self::#ident { #(#values),* })
}

/// Writes the derivation of an enumeration.
fn derive_enum(
    input: &DeriveInput,
    attrs: &TypeAttrs,
    stable_name: &LitStr,
    data: &syn::DataEnum,
) -> syn::Result<TokenStream> {
    let r = reflect_crate();
    let ident = &input.ident;
    let owner = ident.to_string();
    if data.variants.is_empty() {
        return Err(syn::Error::new(
            ident.span(),
            "an enumeration without variants has no value to reflect",
        ));
    }
    let mut checks = type_checks(&r, ident, attrs);
    let mut variant_descs = Vec::new();
    let mut field_arms = Vec::new();
    let mut rank_arms = Vec::new();
    let mut select_arms = Vec::new();
    let mut select_with_arms = Vec::new();
    for (rank, variant) in data.variants.iter().enumerate() {
        let variant_attrs = VariantAttrs::read(&variant.attrs)?;
        let name = variant_name(&variant.ident, &variant_attrs);
        let (shape, fields) = read_fields(&variant.fields)?;
        let reflected: Vec<&FieldInfo> = fields.iter().filter(|field| !field.attrs.skip).collect();
        let label = format!("{owner}::{}", variant.ident);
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
        for (field_rank, field) in reflected.iter().enumerate() {
            let member = &field.member;
            field_arms.push(
                quote!((Self::#variant_ident { #member: value, .. }, #field_rank) => Some(value),),
            );
        }
        rank_arms.push(quote!(Self::#variant_ident { .. } => #rank,));
        let built = build_variant(variant_ident, &fields, |field| field_start(&r, field));
        select_arms.push(quote!(#rank => #built,));
        if let [only] = reflected.as_slice() {
            let only_member = &only.member;
            let built = build_variant(variant_ident, &fields, |field| {
                if field.member == *only_member {
                    let ty = field.ty;
                    quote!(<#ty as #r::Reflected>::from_reflected(value).ok_or(#r::ReflectError::TypeMismatch)?)
                } else {
                    field_start(&r, field)
                }
            });
            select_with_arms.push(quote!(#rank => #built,));
        }
    }

    let version = attrs.version.unwrap_or(FIRST_VERSION);
    let mut type_desc = quote!(#r::TypeDesc::enumeration(
        #stable_name,
        #version,
        &[#(#variant_descs),*],
        #r::derive_support::DefaultProbe::<Self>::BOXED
    ));
    let value_kind = mark_type(&r, attrs, &mut type_desc);
    type_desc.extend(type_texts(&r, attrs));

    // The same arms read and write: the binding takes the mutability of `self`.
    let field_body = if field_arms.is_empty() {
        quote!({
            let _ = index;
            None
        })
    } else {
        quote!(match (self, index) {
            #(#field_arms)*
            _ => None,
        })
    };
    let select_with = if select_with_arms.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            fn select_variant_with(
                &mut self,
                rank: usize,
                value: &dyn #r::Reflect,
            ) -> ::core::result::Result<(), #r::ReflectError> {
                if self.variant_rank() == Some(rank) {
                    return #r::Reflect::field_mut(self, 0)
                        .ok_or(#r::ReflectError::NoSuchField)?
                        .set_from(value);
                }
                *self = match rank {
                    #(#select_with_arms)*
                    _ => {
                        #r::Reflect::select_variant(self, rank)?;
                        return #r::Reflect::field_mut(self, 0)
                            .ok_or(#r::ReflectError::NoSuchField)?
                            .set_from(value);
                    }
                };
                Ok(())
            }
        }
    };
    Ok(quote! {
        const _: () = {
            use #r::derive_support::WithoutDefault;
            impl #r::Reflected for #ident {
                const VALUE_KIND: #r::ValueKind = #value_kind;
                const TYPE_DESC: &'static #r::TypeDesc = &#type_desc;
                fn starting() -> ::core::option::Option<Self> {
                    #r::derive_support::DefaultProbe::<Self>::STARTING.map(|make| make())
                }
            }
            impl #r::Reflect for #ident {
                fn type_desc(&self) -> &'static #r::TypeDesc {
                    <Self as #r::Reflected>::TYPE_DESC
                }
                fn field(&self, index: usize) -> ::core::option::Option<&dyn #r::Reflect> {
                    #field_body
                }
                fn field_mut(&mut self, index: usize) -> ::core::option::Option<&mut dyn #r::Reflect> {
                    #field_body
                }
                fn set_from(&mut self, other: &dyn #r::Reflect) -> ::core::result::Result<(), #r::ReflectError> {
                    #r::copy_value(self, other)
                }
                fn visit(&self, visitor: &mut dyn #r::ValueVisitor) {
                    #r::visit_composite(self, visitor);
                }
                fn variant_rank(&self) -> ::core::option::Option<usize> {
                    Some(match self {
                        #(#rank_arms)*
                    })
                }
                fn select_variant(&mut self, rank: usize) -> ::core::result::Result<(), #r::ReflectError> {
                    if self.variant_rank() == Some(rank) {
                        return Ok(());
                    }
                    *self = match rank {
                        #(#select_arms)*
                        _ => return Err(#r::ReflectError::NoSuchField),
                    };
                    Ok(())
                }
                #select_with
            }
            const _: () = {
                #checks
            };
        };
    })
}
