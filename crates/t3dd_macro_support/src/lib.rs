//! What the crates of procedural macros share to read their attributes: a key given once, a
//! key without value, a word among a list, a key of another attribute passed over, and the
//! `///` lines of an item; with one message for each fault of the author, whatever the macro.
//!
//! Work package P1, lot `P1-audit-macros`. Design: `docs/design/workspace.md`, amendment 33,
//! points 1 to 8.
//!
//! A crate of procedural macros exports macros only: what they share lives here, in an
//! ordinary library. It knows no attribute: each crate of macros keeps its keys, its lists of
//! words and its rules. Only the crates of macros take it, so it is built for the machine that
//! compiles and never enters a program; `dev.crate_graph.check` refuses a game that reaches it
//! otherwise.
//!
//! [`word_named`] and [`set_once`] are generic in a public interface between crates: the rule
//! that forbids it serves the rebuilds of the engine and of a game, which this crate never
//! touches; one copy per type of value would multiply the functions for nothing.

use proc_macro2::{Span, TokenTree};
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Expr, Lit, Token, token};

/// Fixed (format): the refusal of a key given a second time, in every attribute of every
/// macro.
pub const GIVEN_TWICE: &str = "this key is given twice";

/// The refusal of a value after a key that takes none, naming the key and the form to write.
fn takes_no_value(key: &str) -> String {
    format!("`{key}` takes no value: write `{key}` alone")
}

/// A word of an attribute, and the value it names.
pub type Words<T> = &'static [(&'static str, T)];

/// The value the word `text` names among `words`.
pub fn word_named<T: Copy>(words: Words<T>, text: &str) -> Option<T> {
    words
        .iter()
        .find(|(word, _)| *word == text)
        .map(|(_, value)| *value)
}

/// Refuses the key of `meta` when `slot` already holds its value; checked before the value
/// is read, so that a key given twice is refused for that, whatever its second value.
pub fn refuse_twice<T>(slot: &Option<T>, meta: &ParseNestedMeta) -> syn::Result<()> {
    if slot.is_some() {
        Err(meta.error(GIVEN_TWICE))
    } else {
        Ok(())
    }
}

/// Sets `slot` once; a second time is refused.
pub fn set_once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot, meta)?;
    *slot = Some(value);
    Ok(())
}

/// Refuses anything written after a key that takes no value (`admin = true`, `admin("yes")`),
/// naming the key, rather than leaving the parser refuse the rest in its own words.
fn refuse_value(meta: &ParseNestedMeta) -> syn::Result<()> {
    if meta.input.is_empty() || meta.input.peek(Token![,]) {
        return Ok(());
    }
    let key = meta.path.require_ident()?;
    Err(meta.error(takes_no_value(&key.to_string())))
}

/// Reads a key without value: refused with a value, then refused a second time.
pub fn flag(slot: &mut bool, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_value(meta)?;
    if *slot {
        return Err(meta.error(GIVEN_TWICE));
    }
    *slot = true;
    Ok(())
}

/// Reads a key without value, keeping where it is written: refused with a value, then
/// refused a second time.
pub fn flag_at(slot: &mut Option<Span>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_value(meta)?;
    set_once(slot, meta.path.span(), meta)
}

/// Passes over the value of a key that another attribute reads: `= expression`, or `(…)`.
pub fn pass_over(meta: &ParseNestedMeta) -> syn::Result<()> {
    if meta.input.peek(Token![=]) {
        meta.value()?.parse::<Expr>()?;
    } else if meta.input.peek(token::Paren) {
        meta.input.parse::<TokenTree>()?;
    }
    Ok(())
}

/// The text of a `#[doc = "…"]` attribute, as written: a `///` line keeps the space that
/// follows the slashes.
pub fn doc_line(attr: &Attribute) -> Option<String> {
    if !attr.path().is_ident("doc") {
        return None;
    }
    match &attr.meta {
        syn::Meta::NameValue(pair) => match &pair.value {
            Expr::Lit(syn::ExprLit {
                lit: Lit::Str(text),
                ..
            }) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

/// The documentation of an item: its `///` lines, each without the one space that follows
/// the slashes, joined by line feeds.
pub fn doc_of(attrs: &[Attribute]) -> String {
    let lines: Vec<String> = attrs
        .iter()
        .filter_map(doc_line)
        .map(|line| match line.strip_prefix(' ') {
            Some(rest) => rest.to_owned(),
            None => line,
        })
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests;
