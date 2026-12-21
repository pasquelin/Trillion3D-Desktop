//! `#[derive(Reflect)]`: the one static description of a type, for the commands, the
//! settings, the scene, the network and the inspector of the editor.
//!
//! Work package P1, lots L2 and L2b. Design: `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md` (§3.14, §4, §14; `004-monde-entites-et-composants` 2.1
//! to 14 and 66, §15; the marks of trust and of paths, `004-monde-entites-et-composants` 8.1 and `004-monde-entites-et-composants`).
//!
//! The derivation writes what a person would write by hand with the constructors of
//! `t3dd_reflect` (`TypeDesc::structure`, `FieldDesc::of`, `with_*`), so that a derived
//! descriptor keeps the same contract (the name, the version, the shape) as its twin written
//! by hand, the two describing two types; and the `Reflect` of the type, a `match`
//! on the rank of each field, in safe Rust. `t3dd_reflect` re-exports it: a crate that
//! derives depends on `t3dd_reflect` alone, which the expansion names. A type without
//! parameter only: its descriptor is one static description.
//!
//! The worked example, tested, and the examples that must not compile are in
//! `crates/t3dd_reflect/src/derive_refusals.rs`, read by the tests of the documentation of
//! `t3dd_reflect` (they need the reflection, which this crate may not depend on); the texts of
//! the refusals are proven by the tests of this crate (`src/expand/tests.rs`).
//!
//! # The attributes
//!
//! On the type, `#[reflect(…)]`:
//!
//! | Key | Meaning |
//! |-----|---------|
//! | `name = "module.name"` | the stable name, required |
//! | `version = N` | the version the author sets, `1` when not said |
//! | `alias("module.former", …)` | former stable names, read only when a name is unknown |
//! | `relation` | a link type: a composite of kind `relation` |
//! | `default` | the starting value is the `Default` of the type, checked |
//! | `crate = "::path"` | the path the code written names the reflection by, `::t3dd_reflect` when not said: a crate that re-exports the reflection passes it, so that its users depend on it alone |
//! | `editor(title = "…", category = "…", display = "…", hidden)` | the level "texts" |
//!
//! The starting value of the type is its `Default` when it implements one, found at compile
//! time; otherwise, for a structure, each field by its `default` or by the starting value of
//! its type, none when one has neither. Only a structure whose every field has a `default`
//! shows its starting value in its descriptor.
//!
//! On a field: `rename = "…"`, `alias("…", …)`, `skip`, `flatten`, `default` or
//! `default = expr`, `range(a..=b)`, `length(a..=b)`, `pattern = "…"` (the subset of
//! `t3dd_reflect`), `unit = "…"` (the closed list; a count is `count(<noun>)`),
//! `color_space = "…"`, `replicate = bool`, `saved = bool`, `read_only`,
//! `quantize = "domain.setting"`,
//! `text_key`, `timecode(format = "24000/1001", drop_frame = false)` or
//! `timecode(format_field = "…")`, `untrusted` or `trusted`, `path`, and `editor(title,
//! category, group, order, display, hidden, multi_edit)`. A reference to an entity, a link
//! and a stable identity are never edited across several objects.
//!
//! A bound of `range(a..=b)` or `length(a..=b)` is a number written, or the path of a
//! constant (`range(0..=COUNT_MAX)`; for a length, a constant `u32`): a bound shared by
//! several fields is written once. Two numbers are checked at the expansion; a named bound at
//! compile time, where its value is known: finite, within the width of the field, the least
//! first (`004-monde-entites-et-composants` 19.1).
//!
//! `untrusted`, `trusted` and `path` set the flags `FieldFlags::UNTRUSTED`, `TRUSTED` and
//! `PATH`, the very ones a descriptor written by hand sets: a text that comes from a
//! document, a client or a player, never copied into a description shown to an agent; a
//! text the engine writes itself; a file path, refused in an argument of a game action. A
//! text is `untrusted` or `trusted`, never both. On a list or an optional value, the mark
//! holds for its items.
//!
//! `flatten` puts the fields of the field's type among those of its owner, by their own names
//! and in their order, where the field stands (`004-monde-entites-et-composants`): the
//! descriptor of the owner lists them, its walk gives them, its reader reads them, as if the
//! owner wrote each one itself. Its type is a structure of named fields; beside `flatten`, a
//! field takes only `default`, and neither a field by rank nor a field of a variant is
//! flattened. The descriptors are joined at compile time, once per type; a rank reaches its
//! field by a comparison and a subtraction per part before it, never a search. A name or a
//! former name of the owner's fields met again among the fields flattened, or two flattened
//! fields that share one, is refused at compile time, where the fields of the types flattened
//! are known.
//!
//! On a variant: `rename = "…"`, `alias("…", …)`, `editor(title = "…")`. A variant is named
//! by its name in `snake_case`, a run of capitals making one word (`HDRPq` is `hdr_pq`). Two
//! fields, or two variants, never share a name or a former name; beside `skip`, a field
//! takes only `default`.
//!
//! The documentation of the type, of each field and of each variant comes from their `///`
//! comments, kept with the option `descriptions` of `t3dd_reflect` only.
//!
//! # Refused at compile time
//!
//! Each refusal is a documentation example that must not compile, in a module named after
//! its test (`timecode_field_without_format_refused`…), in `t3dd_reflect`
//! (`src/derive_refusals.rs`): the examples need the reflection, and this crate may not
//! depend on it, even for its tests, since the reflection depends on this crate.

mod attrs;
mod expand;
mod pattern;

use proc_macro::TokenStream;
use syn::parse::{ParseStream, Parser};
use syn::{LitStr, Token};

/// Derives `t3dd_reflect::Reflected` and `t3dd_reflect::Reflect`: the static descriptor of
/// the type and the reading and writing of its fields by rank. The attributes are those of
/// the documentation of this crate.
#[proc_macro_derive(Reflect, attributes(reflect))]
pub fn derive_reflect(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    expand::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// What `t3dd_reflect::text_pattern!` expands to, not a macro to call by hand: given the path
/// of the reflection and the text of a pattern, the pattern compiled, a `&'static TextPattern`
/// placed in a `static` and usable in a constant; or its refusal, at the text of the pattern.
#[doc(hidden)]
#[proc_macro]
pub fn compiled_text_pattern(input: TokenStream) -> TokenStream {
    let read = |input: ParseStream| {
        let mut reflection = proc_macro2::TokenStream::new();
        while !input.peek(Token![,]) {
            reflection.extend([input.parse::<proc_macro2::TokenTree>()?]);
        }
        input.parse::<Token![,]>()?;
        let text: LitStr = input.parse()?;
        Ok((reflection, text))
    };
    read.parse(input)
        .and_then(|(reflection, text)| {
            pattern::pattern_expression(&reflection, &text, "this pattern")
        })
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
