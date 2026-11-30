//! The compiler of the patterns of texts, the one there is: a pattern written in a field
//! (`#[reflect(pattern = "…")]`) or given to `t3dd_reflect::text_pattern!` is read here,
//! refused when it is outside the subset or too big, and made into the tables of a
//! deterministic automaton over the bytes of a text, which the code written places in a
//! `static`: checking a text then compiles nothing, keeps nothing and holds nothing on the
//! stack. The search that reads the tables lives in the reflection.

mod automaton;
mod syntax;
/// The form of the tables of a pattern and the build setting of its program: the very file of
/// `t3dd_reflect`, compiled here as well, so that the tables written and the search that reads
/// them follow one definition.
#[path = "../../../t3dd_reflect/src/pattern_tables.rs"]
pub(crate) mod tables;
#[cfg(test)]
mod tests;
mod utf8;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Ident, LitByteStr, LitStr};

use self::automaton::{Tables, tables};
use self::syntax::{PATTERN_INTERVALS_MOST, PATTERN_LOOP_MOST, compile};
use self::tables::{
    PATTERN_PROGRAM_CAPACITY, PATTERN_PROGRAM_CAPACITY_MAX, PATTERN_TABLE_ENTRIES_MOST,
    PROGRAM_CAPACITY_SETTING,
};

/// Why a pattern is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PatternError {
    /// Outside the subset the reflection checks, or not a pattern at all.
    Unsupported,
    /// More instructions, once its repetitions are unrolled, than the build setting
    /// `reflect.pattern.program_capacity` holds.
    Program,
    /// A loop or an alternative that spans more instructions than a relative jump reaches.
    Span,
    /// More intervals in its classes than an index of 16 bits reaches.
    Intervals,
    /// An automaton whose table passes `PATTERN_TABLE_ENTRIES_MOST` entries.
    Table,
}

/// The tables of `pattern`, compiled with room for `capacity` instructions.
fn compiled(pattern: &str, capacity: usize) -> Result<Tables, PatternError> {
    tables(&compile(pattern, capacity)?)
}

/// Why `subject` (a pattern, named as the message names it) is refused, and what to write.
fn refusal(error: PatternError, subject: &str) -> String {
    match error {
        PatternError::Unsupported => format!(
            "{subject} is outside the subset the reflection checks: write it with characters, \
             `.`, classes `[…]` and `[^…]`, `\\d` `\\w` `\\s` and their negations, the escapes \
             of the characters of the syntax, `\\n` `\\r` `\\t` `\\f` `\\v`, `\\-` in a class, \
             groups `(…)` and `(?:…)`, `|`, `^`, `$`, and the repetitions `*` `+` `?` `{{n}}` \
             `{{n,}}` `{{n,m}}`, greedy or lazy, nothing else"
        ),
        PatternError::Program => program_refusal(subject, PROGRAM_CAPACITY_SETTING.value()),
        PatternError::Span => format!(
            "{subject} has a loop or an alternative of more than {PATTERN_LOOP_MOST} instructions \
             once its repetitions are unrolled, whatever the build settings: write fewer \
             repetitions inside it"
        ),
        PatternError::Intervals => format!(
            "{subject} holds more than {PATTERN_INTERVALS_MOST} intervals in its classes, \
             whatever the build settings: write its classes with fewer characters and ranges"
        ),
        PatternError::Table => format!(
            "{subject} makes an automaton of more than {PATTERN_TABLE_ENTRIES_MOST} entries in \
             its table while it is built, before it is made minimal, whatever the build \
             settings: anchor it at its start with `^`, or write fewer counted repetitions"
        ),
    }
}

/// Why `subject` is refused when it needs more instructions than `capacity`, the value of the
/// build setting `reflect.pattern.program_capacity`: the setting to raise while it is under
/// its most, the pattern to simplify once it is there.
fn program_refusal(subject: &str, capacity: u64) -> String {
    let needs = format!(
        "{subject} needs more than {capacity} instructions once its repetitions are unrolled"
    );
    let (key, variable) = (
        PROGRAM_CAPACITY_SETTING.key(),
        PROGRAM_CAPACITY_SETTING.variable(),
    );
    if capacity < PATTERN_PROGRAM_CAPACITY_MAX {
        format!(
            "{needs}: write fewer repetitions, or raise the build setting `{key}` (`{variable}`, \
             compiled at {capacity}, at most {PATTERN_PROGRAM_CAPACITY_MAX})"
        )
    } else {
        format!(
            "{needs}, the most the build setting `{key}` admits: simplify it, with fewer \
             repetitions"
        )
    }
}

/// The expression of the pattern `pattern`, a `&'static TextPattern` of the reflection `r`
/// placed in a `static`, in a block `const` so that it is a constant even inside the
/// descriptors of a derived type; or its refusal, at the text of the pattern, which names it as
/// `subject`.
pub(crate) fn pattern_expression(
    r: &TokenStream,
    pattern: &LitStr,
    subject: &str,
) -> syn::Result<TokenStream> {
    let Tables {
        classes,
        next,
        start,
        stride,
    } = compiled(&pattern.value(), PATTERN_PROGRAM_CAPACITY)
        .map_err(|error| syn::Error::new(pattern.span(), refusal(error, subject)))?;
    let classes = LitByteStr::new(&classes, pattern.span());
    let name = Ident::new("PATTERN", Span::mixed_site());
    let refused = format!("the tables written for {subject} are refused by the reflection");
    Ok(quote! {
        const {
        static #name: #r::TextPattern = match #r::TextPattern::from_tables(
            #pattern,
            #classes,
            &[#(#next),*],
            #start,
            #stride,
        ) {
            ::core::option::Option::Some(pattern) => pattern,
            ::core::option::Option::None => ::core::panic!(#refused),
        };
        &#name
        }
    })
}
