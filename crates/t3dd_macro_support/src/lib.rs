//! What the crates of procedural macros share to read their attributes: a key given once, a
//! key without value, a word among a list, a key of another attribute passed over, the
//! attributes of one name and the `///` lines of an item; with one message for each fault of
//! the author, whatever the macro.
//! And the few pieces every expansion writes alike: a value read as a text, a name given as a
//! text or as the path of its constant, a local name, a check at compile time, an optional value,
//! and the refusals gathered so that one compilation names them all.
//!
//! Work package P1, lot `P1-audit-macros`. Design:
//! `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/032-audit-des-macros-et-des-aides-d-outillage.md`,
//! points 1 to 8,
//! `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`
//! and `057-les-pieces-que-chaque-expansion-ecrit-pareil-une-fois.md`.
//!
//! A crate of procedural macros exports macros only: what they share lives here, in an
//! ordinary library. It knows no attribute: each crate of macros keeps its keys, its lists of
//! words and its rules. Only the crates of macros take it, so it is built for the machine that
//! compiles and never enters a program; `dev.crate_graph.check` refuses a game that reaches it
//! otherwise.
//!
//! [`word_named`], [`word_of`], [`word_value`], [`quoted_word`], [`known_word`], [`set_once`]
//! and [`Refusals::at`] (whose text is any `Display`, as `syn::Error::new` takes it) are generic
//! in a public interface between crates: the rule that forbids it serves the rebuilds of the
//! engine and of a game, which this crate never touches; one copy per type of value would
//! multiply the functions for nothing.

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{ToTokens, quote, quote_spanned};
use syn::meta::ParseNestedMeta;
use syn::parse::discouraged::Speculative;
use syn::spanned::Spanned;
use syn::{Attribute, Expr, Ident, Lit, LitStr, Path, Token};

/// Fixed (format): the refusal of a key given a second time, in every attribute of every
/// macro.
pub const GIVEN_TWICE: &str = "this key is given twice";

/// Fixed (format): the refusal of a value after a key that takes none, in every attribute of
/// every macro: it names the key and the form to write.
fn takes_no_value(key: &str) -> String {
    format!("`{key}` takes no value: write `{key}` alone")
}

/// Fixed (format): the refusal of a word that is not among `words`, in every attribute of
/// every macro: it names the word, then what the words are (`kind`, when not empty) and every
/// word of the list, `a`, `b` or `c`.
fn unknown_word<T>(word: &str, kind: &str, words: Words<T>) -> String {
    let mut text = format!("`{word}` is not ");
    if !kind.is_empty() {
        text.push_str(kind);
        text.push_str(": ");
    }
    let last = words.len().saturating_sub(1);
    for (rank, (listed, _)) in words.iter().enumerate() {
        if rank > 0 {
            text.push_str(if rank == last { " or " } else { ", " });
        }
        text.push('`');
        text.push_str(listed);
        text.push('`');
    }
    text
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

/// The word of `value` among `words`; empty when the list does not name it.
pub fn word_of<T: Copy + PartialEq>(words: Words<T>, value: T) -> &'static str {
    words
        .iter()
        .find(|(_, known)| *known == value)
        .map_or("", |(word, _)| word)
}

/// The value the word `text`, written at `span`, names among `words` (a word read from a
/// longer text, as one of a list); otherwise refused by the one message of an unknown word,
/// which lists `words` after `kind` (empty: the list alone).
pub fn known_word<T: Copy>(text: &str, span: Span, words: Words<T>, kind: &str) -> syn::Result<T> {
    word_named(words, text).ok_or_else(|| syn::Error::new(span, unknown_word(text, kind, words)))
}

/// Reads `= <word>` among `words`, with where the word is written; otherwise refused by the
/// message that names the word and lists `words` after `kind` (empty: the list alone).
pub fn word_value<T: Copy>(
    meta: &ParseNestedMeta,
    words: Words<T>,
    kind: &str,
) -> syn::Result<(T, Span)> {
    let ident: Ident = meta.value()?.parse()?;
    let span = ident.span();
    known_word(&ident.to_string(), span, words, kind).map(|value| (value, span))
}

/// The value a word written between quotes (`storage = "dense"`) names among `words`;
/// otherwise refused in the words of [`word_value`].
pub fn quoted_word<T: Copy>(text: &LitStr, words: Words<T>, kind: &str) -> syn::Result<T> {
    known_word(&text.value(), text.span(), words, kind)
}

/// Refuses the key of `meta` when it is already `given`. Called before the value is read, it
/// refuses a key given twice for that, whatever its second value; [`set_once`], which takes a
/// value already read, refuses a second value that does not read for that first.
pub fn refuse_twice(given: bool, meta: &ParseNestedMeta) -> syn::Result<()> {
    if given {
        Err(meta.error(GIVEN_TWICE))
    } else {
        Ok(())
    }
}

/// Sets `slot` once; a second time is refused.
pub fn set_once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot.is_some(), meta)?;
    *slot = Some(value);
    Ok(())
}

/// Refuses anything written after a key that takes no value (`admin = true`, `admin("yes")`),
/// naming the key, rather than leaving the parser refuse the rest in its own words. [`flag`]
/// and [`flag_at`] call it; a key without value that a macro reads otherwise calls it first.
pub fn refuse_value(meta: &ParseNestedMeta) -> syn::Result<()> {
    if meta.input.is_empty() || meta.input.peek(Token![,]) {
        return Ok(());
    }
    let key = meta.path.require_ident()?;
    Err(meta.error(takes_no_value(&key.to_string())))
}

/// Reads a key without value: refused with a value, then refused a second time.
pub fn flag(slot: &mut bool, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_value(meta)?;
    refuse_twice(*slot, meta)?;
    *slot = true;
    Ok(())
}

/// Reads a key without value, keeping where it is written: refused with a value, then
/// refused a second time.
pub fn flag_at(slot: &mut Option<Span>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_value(meta)?;
    set_once(slot, meta.path.span(), meta)
}

/// Passes over, without a word, whatever follows a key that another macro reads, up to the
/// next key: that macro refuses what is wrong in it, once, in its own words. `= expression` is
/// read as an expression, whose commas (`Map::<K, V>::new()`) do not end the key.
pub fn pass_over(meta: &ParseNestedMeta) -> syn::Result<()> {
    if meta.input.peek(Token![=]) {
        let ahead = meta.input.fork();
        if ahead.parse::<Token![=]>().is_ok() && ahead.parse::<Expr>().is_ok() {
            meta.input.advance_to(&ahead);
        }
    }
    while !meta.input.is_empty() && !meta.input.peek(Token![,]) {
        meta.input.parse::<TokenTree>()?;
    }
    Ok(())
}

/// The attributes of `attrs` written `#[name(…)]`, in their order: a name of one word, never a
/// path, the constant of its macro.
pub fn attributes_named<'a>(
    attrs: &'a [Attribute],
    name: &'static str,
) -> impl Iterator<Item = &'a Attribute> {
    attrs.iter().filter(move |attr| attr.path().is_ident(name))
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

/// Reads `= "…"`.
pub fn text_value(meta: &ParseNestedMeta) -> syn::Result<LitStr> {
    meta.value()?.parse()
}

/// A name given in an attribute as written, or as the path of the constant that declares it
/// (`module = crate::MODULE_NAME`, `passes = Settings::NAME`), so that the name is written once,
/// by its declaration.
pub enum TextOrPath {
    /// The name written.
    Text(LitStr),
    /// The path of its constant.
    Declared(Path),
}

impl TextOrPath {
    /// Where the name is written, for a refusal.
    pub fn span(&self) -> Span {
        match self {
            Self::Text(text) => text.span(),
            Self::Declared(path) => path.span(),
        }
    }
}

/// The name as an expansion writes it: the text, or the path of its constant.
impl ToTokens for TextOrPath {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        match self {
            Self::Text(text) => text.to_tokens(tokens),
            Self::Declared(path) => path.to_tokens(tokens),
        }
    }
}

/// Reads `= "<name>"` or `= <path>`; anything else, `=` missing included, is refused by `form`,
/// the message that says the two forms. A path followed by more than the next key (a call, an
/// operation) is no path either.
pub fn text_or_path(meta: &ParseNestedMeta, form: &str) -> syn::Result<TextOrPath> {
    if !meta.input.peek(Token![=]) {
        return Err(meta.error(form));
    }
    let value = meta.value()?;
    if value.peek(LitStr) {
        Ok(TextOrPath::Text(value.parse()?))
    } else if let Ok(path) = value.parse::<Path>()
        && (value.is_empty() || value.peek(Token![,]))
    {
        Ok(TextOrPath::Declared(path))
    } else {
        Err(meta.error(form))
    }
}

/// A name of an expansion, invisible to the code around it.
pub fn local(name: &str) -> Ident {
    Ident::new(name, Span::mixed_site())
}

/// A check at compile time, placed at `span`: `condition`, or a refusal that says `text`.
pub fn check_at(span: Span, condition: &TokenStream, text: &str) -> TokenStream {
    let text = LitStr::new(text, Span::call_site());
    quote_spanned!(span => ::core::assert!(#condition, "{}", #text);)
}

/// `Option::Some(value)`, or `None`, by full paths.
pub fn optional(value: Option<TokenStream>) -> TokenStream {
    match value {
        Some(value) => quote!(::core::option::Option::Some(#value)),
        None => quote!(::core::option::Option::None),
    }
}

/// The refusals of an expansion, gathered so that one compilation names them all.
#[derive(Default)]
pub struct Refusals(Option<syn::Error>);

impl Refusals {
    /// Adds a refusal at `span`.
    pub fn at(&mut self, span: Span, text: impl core::fmt::Display) {
        self.push(syn::Error::new(span, text));
    }

    /// Adds `error`: a rule broken (by `at`), or an attribute that does not read.
    pub fn push(&mut self, error: syn::Error) {
        match &mut self.0 {
            Some(all) => all.combine(error),
            None => self.0 = Some(error),
        }
    }

    /// The refusals, if any.
    pub fn finish(self) -> syn::Result<()> {
        self.0.map_or(Ok(()), Err)
    }
}

// The aids the tests of the crates of macros share, under the two barriers of the rule of the test
// aids (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;

#[cfg(test)]
mod tests;
