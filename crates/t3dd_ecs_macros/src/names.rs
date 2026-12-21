//! What the macros share: the grammar of the names (the engine's own, read from `t3dd_base`),
//! the keys of an attribute given once, the refusal of a type with parameters, and the
//! canonical form of a type, every lifetime made `'static`, by which the expansion names the
//! implementation of a parameter.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{DeriveInput, GenericArgument, Lifetime, PathArguments, Type, TypeParamBound};

// A key given once and a key without value, read as every crate of macros reads them, with
// the same message for the same fault (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`).
pub(crate) use t3dd_macro_support::{flag, flag_at, refuse_twice};

/// Whether `text` is one segment of a name: `[a-z][a-z0-9_]*`, the engine's own rule
/// (`t3dd_base::is_name_segment`), read here to place the message at the text that breaks it;
/// the expansion asserts the same names again in constants (`engine_check`).
pub(crate) fn is_segment(text: &str) -> bool {
    t3dd_base::is_name_segment(text)
}

/// A constant that asserts `test` (an expression of `::t3dd_ecs::__support`) with the engine's
/// grammar, refused with `message`, placed at `span`: the check of `check_at`, in a constant.
pub(crate) fn engine_check(
    span: Span,
    test: &proc_macro2::TokenStream,
    message: &str,
) -> proc_macro2::TokenStream {
    let check = t3dd_macro_support::check_at(span, test, message);
    quote::quote_spanned! {span=> const _: () = { #check }; }
}

/// A name key an attribute gives the engine (`base.name_key_invalid` otherwise): the name of a
/// family of systems, the key of a link in its setting. One rule, said the same way where the text
/// is read and in the constant that checks it again.
pub(crate) struct NameKeyRule {
    /// What the key names, the start of the message.
    pub(crate) what: &'static str,
    /// A key that follows the rule and one that does not, the end of the message.
    pub(crate) example: &'static str,
}

impl NameKeyRule {
    /// The message of a key that breaks the rule.
    fn message(&self) -> String {
        format!(
            "{} is a name key (`base.name_key_invalid`): one segment `[a-z][a-z0-9_]*`, without a \
             dot, of `NAME_KEY_MAX_BYTES` bytes at most ({})",
            self.what, self.example
        )
    }

    /// Refuses `key` where it is written when it is not one segment.
    pub(crate) fn check(&self, key: &syn::LitStr) -> syn::Result<()> {
        if is_segment(&key.value()) {
            Ok(())
        } else {
            Err(syn::Error::new(key.span(), self.message()))
        }
    }

    /// The constant that checks `key` again with the engine's grammar, its length as its
    /// segment (`engine_check`).
    pub(crate) fn engine_check(&self, key: &syn::LitStr) -> proc_macro2::TokenStream {
        engine_check(
            key.span(),
            &quote::quote!(::t3dd_ecs::__support::is_name_key(#key)),
            &self.message(),
        )
    }
}

/// Refuses a name of module that is not one segment, at `span`.
pub(crate) fn check_module(text: &str, span: Span) -> syn::Result<()> {
    if is_segment(text) {
        Ok(())
    } else {
        Err(syn::Error::new(span, t3dd_base::MODULE_NAME_RULE))
    }
}

/// One refusal that holds to two keys, underlined at both, with one message.
pub(crate) fn both(first: Span, second: Span, message: &str) -> syn::Error {
    let mut refused = syn::Error::new(first, message);
    refused.combine(syn::Error::new(second, message));
    refused
}

/// Reads `= "…"` after the key, saying the key and its form when another follows it.
pub(crate) fn text_of(meta: &ParseNestedMeta) -> syn::Result<syn::LitStr> {
    if meta.input.peek(syn::Token![=]) {
        let value = meta.value()?;
        if value.peek(syn::LitStr) {
            return value.parse();
        }
    }
    let key = meta.path.require_ident()?;
    Err(meta.error(format!("`{key}` takes a text: write `{key} = \"…\"`")))
}

/// Whether every segment of `text`, the parts between its dots, follows the grammar of a
/// segment: a name of the engine (`t3dd_base::is_dotted_name`, its fewest segments counted
/// there and nowhere else), or a single segment. A name of a system is refused besides unless
/// it starts with its module and a dot.
pub(crate) fn segments_follow_grammar(text: &str) -> bool {
    t3dd_base::is_dotted_name(text) || t3dd_base::is_name_segment(text)
}

/// Refuses a type with parameters: its declaration is one static value.
pub(crate) fn refuse_generics(input: &DeriveInput, what: &str) -> syn::Result<()> {
    if input.generics.params.is_empty() {
        Ok(())
    } else {
        Err(syn::Error::new(
            input.generics.span(),
            format!("{what} is a type without parameter: its declaration is one static value"),
        ))
    }
}

/// The lifetime every lifetime of a canonical type becomes.
fn statik() -> Lifetime {
    Lifetime::new("'static", Span::call_site())
}

/// `ty` with every lifetime, named or elided, made `'static`: the type the expansion names an
/// implementation by. A lifetime elided in a path (`Query<(&A,)>` for `Query<'_, (&A,)>`)
/// cannot be seen, and is refused by the compiler with its own words.
pub(crate) fn canonical(ty: &Type) -> Type {
    let mut ty = ty.clone();
    make_static(&mut ty);
    ty
}

/// Makes every lifetime of `ty` `'static`, in place.
fn make_static(ty: &mut Type) {
    match ty {
        Type::Reference(reference) => {
            reference.lifetime = Some(statik());
            make_static(&mut reference.elem);
        }
        Type::Path(path) => {
            if let Some(qself) = &mut path.qself {
                make_static(&mut qself.ty);
            }
            for segment in &mut path.path.segments {
                arguments_static(&mut segment.arguments);
            }
        }
        Type::Tuple(tuple) => tuple.elems.iter_mut().for_each(make_static),
        Type::Array(array) => make_static(&mut array.elem),
        Type::Slice(slice) => make_static(&mut slice.elem),
        Type::Paren(paren) => make_static(&mut paren.elem),
        Type::Group(group) => make_static(&mut group.elem),
        Type::TraitObject(object) => bounds_static(object.bounds.iter_mut()),
        Type::ImplTrait(object) => bounds_static(object.bounds.iter_mut()),
        Type::Ptr(pointer) => make_static(&mut pointer.elem),
        // A function type has its own lifetimes, bound by it: never a parameter of a system.
        _ => {}
    }
}

/// Makes the lifetimes of the arguments of a segment of a path `'static`.
fn arguments_static(arguments: &mut PathArguments) {
    // The arguments of a trait of functions bind their own lifetimes: only those between angle
    // brackets are made `'static`.
    if let PathArguments::AngleBracketed(angle) = arguments {
        for argument in &mut angle.args {
            match argument {
                GenericArgument::Lifetime(lifetime) => *lifetime = statik(),
                GenericArgument::Type(ty) => make_static(ty),
                GenericArgument::AssocType(assoc) => make_static(&mut assoc.ty),
                _ => {}
            }
        }
    }
}

/// Makes the lifetimes of `bounds` `'static`.
fn bounds_static<'a>(bounds: impl Iterator<Item = &'a mut TypeParamBound>) {
    for bound in bounds {
        match bound {
            TypeParamBound::Lifetime(lifetime) => *lifetime = statik(),
            TypeParamBound::Trait(bound) => {
                for segment in &mut bound.path.segments {
                    arguments_static(&mut segment.arguments);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use quote::ToTokens;

    use super::*;

    #[test]
    fn names_follow_the_grammar() {
        assert!(is_segment("npc_decide"));
        assert!(is_segment("a1"));
        assert!(!is_segment("Npc"));
        assert!(!is_segment("1a"));
        assert!(!is_segment(""));
        assert!(segments_follow_grammar("physics.integrate"));
        assert!(segments_follow_grammar("physics"));
        assert!(!segments_follow_grammar("physics..integrate"));
        assert!(!segments_follow_grammar("Physics.integrate"));
    }

    #[test]
    fn every_lifetime_becomes_static() -> syn::Result<()> {
        let ty: Type =
            syn::parse_str("Query<'w, (&'w mut Placement, &Velocity), Enabled<Moving>>")?;
        // Every lifetime, named, elided or anonymous, is `'static`, and nothing else moved.
        let made = canonical(&ty).to_token_stream().to_string();
        assert_eq!(made.matches("'static").count(), 3);
        assert_eq!(
            made.replace("'static ", ""),
            "Query < , (& mut Placement , & Velocity) , Enabled < Moving > >"
        );
        let ty: Type = syn::parse_str("&mut DeferredWriter<'_>")?;
        let made = canonical(&ty).to_token_stream().to_string();
        assert_eq!(made.matches("'static").count(), 2);
        assert_eq!(made.replace("'static ", ""), "& mut DeferredWriter < >");
        Ok(())
    }
}
