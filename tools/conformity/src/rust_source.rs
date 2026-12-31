//! A file of Rust read as tokens, the way the compiler cuts it (`proc_macro2`, the lexer `syn`
//! stands on): comments and the text of literals are never code, a lifetime is never a keyword,
//! and the tokens inside a macro are read like the rest. An attribute `allow`, `expect`,
//! `path` or `cfg_attr` is read by `syn` as a meta item, the forms of `cfg_attr` unfolded;
//! any other finds nothing, and its tokens alone are read.
//!
//! What it finds is what gets around the compiler (DEC-042, DEC-083, DEC-086): `unsafe` in any
//! of its uses, `transmute`, an item `static mut` (a type `&'static mut` is safe Rust, DEC-224
//! answer A6), a function of ours named `…_unchecked` (calling one of a library is allowed, an
//! `unsafe` call being refused anyway, A6), `UnsafeCell`, `mem::forget`, `ManuallyDrop`, raw
//! pointers (their types, and the operators `&raw const` and `&raw mut`), `#[allow]` in any of its forms (an `allow` a macro takes first too, whatever its
//! delimiters), `#[expect]` without a reason, an `#[expect]` of a lint of the lists of the web, or
//! of a group that holds one, that does not carry a condition false on the web target (it would
//! silence the refusal on the web itself), and an `include!` or a `#[path]` aimed at a file that
//! is not Rust.
//!
//! It reads the origins the settings declare too (`origin = "…"`), whatever attribute or macro
//! holds them.
//!
//! Each finding says its line: `proc_macro2` keeps the positions of its tokens, its option
//! `span-locations` (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md`). A finding of an attribute says the
//! line of its `#`; one of what a macro takes first, the line of its word.

use std::str::FromStr;

use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};

use crate::layout::RUST_FILE_SUFFIX;
use syn::punctuated::Punctuated;
use syn::token::Comma;
use syn::{Expr, ExprLit, Lit, Meta, MetaNameValue};

/// What a file holds that gets around the compiler: its kind (a stable identifier) and what
/// it is, for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hatch {
    /// The stable identifier.
    pub kind: &'static str,
    /// What was found.
    pub what: String,
    /// The line it is on, from 1.
    pub line: u32,
}

/// What a reading found in one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// What gets around the compiler, in the order of the file.
    pub hatches: Vec<Hatch>,
    /// The files of Rust it brings in: by an `include!`, by a `#[path]`, or as its modules.
    pub brought: Vec<Brought>,
    /// The origins it declares, in the order of the file.
    pub origins: Vec<Origin>,
    /// The line of the token being read.
    line: u32,
    /// The modules written in the file that hold the token being read, the outermost first.
    inside: Vec<String>,
    /// Whether the text holds a part of an identifier refused wherever it stands
    /// ([`REFUSED_PARTS`]): only then is each identifier written out, to be searched.
    parts_in_text: bool,
    /// Whether the text holds the ending of a function that skips a check
    /// ([`UNCHECKED_SUFFIX`]): only then is the name after `fn` written out.
    unchecked_in_text: bool,
}

/// A file of Rust another one brings in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    /// How it is brought in.
    pub way: Way,
    /// The path as written, or the name of the module.
    pub target: String,
    /// The modules written in the file that hold the bringing, the outermost first: each is a
    /// folder where the compiler looks.
    pub inside: Vec<String>,
    /// The line that brings it in.
    pub line: u32,
}

/// The origin of a default a setting declares: `origin = "…"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// Its text, its escapes read.
    pub text: String,
    /// The line of its key.
    pub line: u32,
}

/// How a file of Rust brings in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// `include!("part.rs")`: beside the file, whatever the module.
    Include,
    /// `#[path = "part.rs"]` on a module.
    Path,
    /// `mod part;`.
    Module,
}

/// Why a file does not read as Rust: the line where the reading stopped, and what stopped it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    /// The line, from 1; 0 when the file could not be read at all.
    pub line: u32,
    /// What stopped the reading.
    pub why: String,
}

// The words the reading looks for, each as it is written and raw (`r#allow` is `allow`):
// compared to an identifier without a text of its own. A keyword written raw (`r#unsafe`) is
// an identifier, not the keyword.
/// The attribute that lowers a lint level.
const ALLOW: &[&str] = &["allow", "r#allow"];
/// The attribute that expects a lint, with its reason.
const EXPECT: &[&str] = &["expect", "r#expect"];
/// The attribute that gives the file of a module.
const PATH: &[&str] = &["path", "r#path"];
/// The operator that takes a raw pointer, after `&` and before `const` or `mut`: a name of its
/// own anywhere else.
const RAW: &str = "raw";
/// The condition that holds attributes.
const CFG_ATTR: &[&str] = &["cfg_attr", "r#cfg_attr"];
/// The attributes that set a lint level, or hold one: read in the content of a call of a
/// macro.
const LINT_ATTRIBUTES: &[&[&str]] = &[ALLOW, EXPECT, CFG_ATTR];
/// The attributes read by `syn`: every other one (`doc`, `derive`, `cfg`…) finds nothing, and
/// is left to the reading of its tokens.
const READ_ATTRIBUTES: &[&[&str]] = &[ALLOW, EXPECT, PATH, CFG_ATTR];
/// The module of `forget`.
const MEM: &[&str] = &["mem", "r#mem"];
/// The function that skips the drop of a value.
const FORGET: &[&str] = &["forget", "r#forget"];
/// The macro that brings in the text of a file.
const INCLUDE: &[&str] = &["include", "r#include"];
/// The key of the origin of a default, in the attribute of a setting.
const ORIGIN: &[&str] = &["origin", "r#origin"];
/// The keywords that may stand before `!` in an expression (`if !(…)`): no name of a macro.
const EXPRESSION_KEYWORDS: &[&str] = &["if", "while", "match", "return", "break", "in", "yield"];
/// The lints the lists of the analysis for the web feed (`tools/clippy-web/clippy.toml`):
/// written once here, where the check refuses an expectation of one of them that does not carry
/// a condition false on the web target; the tool reads them here to refuse them in its analysis.
pub const WEB_LIST_LINTS: &[&str] = &["clippy::disallowed_methods", "clippy::disallowed_types"];
/// Fixed (standard): the groups of lints of Clippy that hold a lint of [`WEB_LIST_LINTS`] (both
/// are lints of `clippy::style`, which `clippy::all` holds): an expectation of one of them
/// silences the refusal of the analysis as an expectation of the lint itself does, and is refused
/// the same way. Apart from [`WEB_LIST_LINTS`], which the tool refuses in its analysis lint by
/// lint.
const WEB_LIST_GROUPS: &[&str] = &["clippy::all", "clippy::style"];
/// What joins the words of the path of a lint in [`WEB_LIST_LINTS`] and [`WEB_LIST_GROUPS`].
const LINT_PATH_SEPARATOR: &str = "::";
/// The facts of the web target, `wasm32-unknown-unknown`, as a condition of compilation names
/// them: each holds there, and the same fact of another value does not.
const WEB_TARGET_FACTS: &[(&str, &str)] = &[
    ("target_arch", "wasm32"),
    ("target_os", "unknown"),
    ("target_family", "wasm"),
];
/// The families a condition names by a word alone, neither of which the web target is of.
const OTHER_FAMILIES: &[&str] = &["unix", "windows"];
/// The conditions that join others: all of them, any of them, the opposite of one.
const ALL: &str = "all";
const ANY: &str = "any";
const NOT: &str = "not";
/// What opens an identifier written raw (`r#mem`).
const RAW_PREFIX: &str = "r#";
/// The ending of the name of a function that skips a check of its caller's.
const UNCHECKED_SUFFIX: &str = "_unchecked";
/// The parts of an identifier refused wherever they stand in it, each with the kind of its
/// finding: a change of type that skips the checks, a cell that skips the borrow rules, a value
/// whose drop is skipped.
const REFUSED_PARTS: &[(&str, &str)] = &[
    ("transmute", "transmute"),
    ("UnsafeCell", "unsafe-cell"),
    ("ManuallyDrop", "manually-drop"),
];

/// Reads `text`, a file of Rust; `Err` with the line and why when it does not cut into tokens
/// (a delimiter left open, a literal left unterminated).
pub fn read(text: &str) -> Result<Reading, Unreadable> {
    with_tokens(text, |tokens| {
        let mut reading = Reading {
            parts_in_text: REFUSED_PARTS.iter().any(|(part, _)| text.contains(part)),
            unchecked_in_text: text.contains(UNCHECKED_SUFFIX),
            ..Reading::default()
        };
        walk(tokens, Content::Plain, &mut reading);
        reading
    })
}

/// What `read` draws from `text`, read as tokens of Rust; `Err` as the function `read` of this
/// module says. The tokens are let go before this returns, read or not, and so are the positions
/// this thread kept for them: whatever `read` keeps holds no position, and a thread that reads many
/// files does not keep them all. The one reading of a source as tokens, for this check and for
/// `xtask`.
pub fn with_tokens<T>(text: &str, read: impl FnOnce(TokenStream) -> T) -> Result<T, Unreadable> {
    let drawn = TokenStream::from_str(text)
        .map_err(|error| Unreadable {
            line: line_of(error.span()),
            why: error.to_string(),
        })
        .map(read);
    proc_macro2::extra::invalidate_current_thread_spans();
    drawn
}

/// The line, from 1, a span starts on.
fn line_of(span: Span) -> u32 {
    u32::try_from(span.start().line).unwrap_or(u32::MAX)
}

/// What the tokens of a group are, for what is read of them before their tokens one by one.
#[derive(Clone, Copy)]
enum Content {
    /// Tokens of code.
    Plain,
    /// The content of a call of a macro, whose first element is read also as an attribute
    /// ([`read_macro_content`]).
    MacroCall,
    /// An attribute, the tokens between its brackets ([`attribute`]).
    Attribute,
}

/// Reads the tokens of `stream`, and of every group in it; `content` says what they are.
fn walk(stream: TokenStream, content: Content, reading: &mut Reading) {
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    match content {
        Content::Plain => {}
        Content::MacroCall => read_macro_content(&tokens, reading),
        Content::Attribute => attribute(&tokens, reading),
    }
    for (at, token) in tokens.iter().enumerate() {
        reading.line = line_of(token.span());
        let after = tokens.get(at + 1..).unwrap_or_default();
        match token {
            TokenTree::Ident(ident) => ident_hatches(ident, &tokens, at, reading),
            TokenTree::Punct(punct) if punct.as_char() == '*' => {
                if let Some(ident) = pointer_word(after.first())
                    && !opens_a_constant_block(ident, after.get(1))
                {
                    reading.hatch("raw-pointer", format!("a raw pointer `*{ident}`"));
                }
            }
            TokenTree::Punct(punct) if punct.as_char() == '&' => {
                if matches!(after.first(), Some(TokenTree::Ident(raw)) if raw == RAW)
                    && let Some(ident) = pointer_word(after.get(1))
                {
                    reading.hatch("raw-pointer", format!("a raw pointer `&{RAW} {ident}`"));
                }
            }
            TokenTree::Group(group) => {
                let content = if is_macro_call(&tokens, at) {
                    Content::MacroCall
                } else if group.delimiter() == Delimiter::Bracket
                    && let Some(line) = hash_line(&tokens, at)
                {
                    // A finding of an attribute says the line of its `#`.
                    reading.line = line;
                    Content::Attribute
                } else {
                    Content::Plain
                };
                let module = module_written_here(&tokens, at);
                let depth = reading.inside.len();
                reading.inside.extend(module);
                walk(group.stream(), content, reading);
                reading.inside.truncate(depth);
            }
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// The word of `token` that makes a raw pointer of the `*` or the `&raw` before it.
fn pointer_word(token: Option<&TokenTree>) -> Option<&Ident> {
    match token {
        Some(TokenTree::Ident(ident)) if ident == "const" || ident == "mut" => Some(ident),
        _ => None,
    }
}

/// Whether `word`, followed by `next`, opens a block of constant (`const { 4 }`): after a `*`,
/// a product, no pointer.
fn opens_a_constant_block(word: &Ident, next: Option<&TokenTree>) -> bool {
    word == "const"
        && matches!(next, Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace)
}

/// The name of the module whose content is the group at `at` of `tokens` (`mod name { … }`).
fn module_written_here(tokens: &[TokenTree], at: usize) -> Option<String> {
    match tokens.get(..=at).unwrap_or_default() {
        [
            ..,
            TokenTree::Ident(module),
            TokenTree::Ident(name),
            TokenTree::Group(content),
        ] if module == "mod" && content.delimiter() == Delimiter::Brace => Some(written(name)),
        _ => None,
    }
}

/// Whether the group at `at` of `tokens` is the content of a call of a macro: it follows
/// `name !`, whatever its delimiters (`m![…]`, `m!(…)`, `m! {…}`). An attribute (`#![…]`), an
/// array or an index (`[…]`, `t[…]`), a negation after a keyword (`if !(…)`) is none.
fn is_macro_call(tokens: &[TokenTree], at: usize) -> bool {
    matches!(
        tokens.get(..at).unwrap_or_default(),
        [.., TokenTree::Ident(name), TokenTree::Punct(bang)]
            if bang.as_char() == '!' && !is_one_of(name, EXPRESSION_KEYWORDS)
    )
}

/// When the token at `at` of `tokens` follows `#` or `#!`, as the brackets of an attribute do:
/// the line of its `#`.
fn hash_line(tokens: &[TokenTree], at: usize) -> Option<u32> {
    let hash = match tokens.get(..at).unwrap_or_default() {
        [.., TokenTree::Punct(hash)] if hash.as_char() == '#' => Some(hash),
        [.., TokenTree::Punct(hash), TokenTree::Punct(bang)]
            if hash.as_char() == '#' && bang.as_char() == '!' =>
        {
            Some(hash)
        }
        _ => None,
    };
    hash.map(|hash| line_of(hash.span()))
}

/// Whether `ident` is one of `words`, compared without a text of its own.
fn is_one_of(ident: &Ident, words: &[&str]) -> bool {
    words.iter().any(|word| ident == word)
}

/// Reads the content of a call of a macro, `tokens`: its first element, the name that opens
/// it and its group of arguments, whatever follows them (the end, `,`, `;`, `=>`, or more
/// tokens), is read as an attribute when it sets a lint level (`allow`, `expect`, a
/// `cfg_attr` that holds one) and its arguments are meta items too (lint names, a reason): a
/// macro may make it the attribute it reads as. An element after a comma, or one whose
/// arguments are an expression (`assert!(expect(&x))`), is read as a call.
fn read_macro_content(tokens: &[TokenTree], reading: &mut Reading) {
    let [TokenTree::Ident(ident), TokenTree::Group(group), ..] = tokens else {
        return;
    };
    if group.delimiter() != Delimiter::Parenthesis
        || !LINT_ATTRIBUTES.iter().any(|words| is_one_of(ident, words))
    {
        return;
    }
    let element: TokenStream = [
        TokenTree::Ident(ident.clone()),
        TokenTree::Group(group.clone()),
    ]
    .into_iter()
    .collect();
    let Ok(meta) = syn::parse2::<Meta>(element) else {
        return;
    };
    if arguments(&meta).is_some() {
        // The line of the element, where its word stands.
        reading.line = line_of(ident.span());
        meta_item(&meta, false, reading);
    }
}

/// What the identifier `ident`, the token `at` of `tokens`, gets around with its neighbours.
/// Each word of every file passes here: it is compared without a text of its own, and written
/// out only when the file holds what is searched inside a word.
fn ident_hatches(ident: &Ident, tokens: &[TokenTree], at: usize, reading: &mut Reading) {
    let before = at.checked_sub(1).and_then(|before| tokens.get(before));
    let following = tokens.get(at + 1..).unwrap_or_default();
    let (next, after_next) = (following.first(), following.get(1));
    let next_ident =
        |wanted: &str| matches!(next, Some(TokenTree::Ident(ident)) if *ident == wanted);
    if ident == "unsafe" {
        reading.hatch("unsafe-code", "`unsafe`".to_owned());
    } else if ident == "static" {
        // A lifetime, `'static`, is no item: `&'static mut T` is safe Rust.
        if next_ident("mut") && !is_quote(before) {
            reading.hatch("static-mut", "an item `static mut`".to_owned());
        }
    } else if ident == "fn" {
        if reading.unchecked_in_text
            && let Some(TokenTree::Ident(function)) = next
        {
            let function = written(function);
            if function.ends_with(UNCHECKED_SUFFIX) {
                reading.hatch(
                    "unchecked-function",
                    format!("a function of ours named `{function}`"),
                );
            }
        }
    } else if ident == "mod" {
        if let Some(TokenTree::Ident(module)) = next
            && is_punct(after_next, ';')
        {
            reading.brings(Way::Module, written(module));
        }
    } else if is_one_of(ident, MEM) {
        if is_path_separator(next, after_next)
            && matches!(following, [_, _, TokenTree::Ident(word), ..] if is_one_of(word, FORGET))
        {
            reading.hatch("mem-forget", "`mem::forget`".to_owned());
        }
    } else if is_one_of(ident, ORIGIN) {
        if is_punct(next, '=')
            && let Some(TokenTree::Literal(literal)) = after_next
            && let Lit::Str(text) = Lit::new(literal.clone())
        {
            reading.origins.push(Origin {
                text: text.value(),
                line: reading.line,
            });
        }
    } else if is_one_of(ident, INCLUDE)
        && let (Some(TokenTree::Punct(bang)), Some(TokenTree::Group(group))) = (next, after_next)
        && bang.as_char() == '!'
    {
        match syn::parse2::<syn::LitStr>(group.stream()) {
            Ok(target) if target.value().ends_with(RUST_FILE_SUFFIX) => {
                reading.brings(Way::Include, target.value());
            }
            Ok(target) => reading.hatch(
                "include-not-rust",
                format!(
                    "`include!` of `{}`, a file that is not Rust",
                    target.value()
                ),
            ),
            Err(_) => reading.hatch(
                "include-not-rust",
                "`include!` of a path that is not written out: the check cannot tell \
                 it is Rust"
                    .to_owned(),
            ),
        }
    }
    if reading.parts_in_text {
        let name = written(ident);
        for &(part, kind) in REFUSED_PARTS {
            if name.contains(part) {
                reading.hatch(kind, format!("`{name}`"));
            }
        }
    }
}

/// The text of `ident`, written as it is read (`mem` for `r#mem`): one allocation for a name
/// not written raw; a raw one may cost two, its prefix taken off in place.
fn written(ident: &Ident) -> String {
    let mut text = ident.to_string();
    if text.starts_with(RAW_PREFIX) {
        text.drain(..RAW_PREFIX.len());
    }
    text
}

/// Whether `token` is the punctuation `wanted`.
fn is_punct(token: Option<&TokenTree>, wanted: char) -> bool {
    matches!(token, Some(TokenTree::Punct(punct)) if punct.as_char() == wanted)
}

/// Whether `token` is the quote of a lifetime.
fn is_quote(token: Option<&TokenTree>) -> bool {
    is_punct(token, '\'')
}

/// Whether the two tokens are `::`.
fn is_path_separator(first: Option<&TokenTree>, second: Option<&TokenTree>) -> bool {
    is_punct(first, ':') && is_punct(second, ':')
}

/// Reads one attribute, `tokens`, those between its brackets, as a meta item, when its first
/// word is one of [`READ_ATTRIBUTES`]: any other finds nothing, and is not given to `syn`, so
/// that a line of documentation (`#[doc = "…"]`) costs no reading of its own. Its tokens are
/// read like any other by the loop of [`walk`].
fn attribute(tokens: &[TokenTree], reading: &mut Reading) {
    let Some(TokenTree::Ident(ident)) = tokens.first() else {
        return;
    };
    if !READ_ATTRIBUTES.iter().any(|words| is_one_of(ident, words)) {
        return;
    }
    match syn::parse2::<Meta>(tokens.iter().cloned().collect()) {
        Ok(meta) => meta_item(&meta, false, reading),
        // An attribute `syn` cannot read as a meta item: its first word still says what it
        // is, and a lint level without a reason it can see is refused.
        Err(_) => {
            if is_one_of(ident, ALLOW) {
                reading.hatch("allow-attribute", "`#[allow]`".to_owned());
            } else if is_one_of(ident, EXPECT) {
                reading.hatch(
                    "expect-without-reason",
                    "`#[expect]` the check cannot read".to_owned(),
                );
            }
        }
    }
}

/// Reads one meta item of an attribute, or of what a macro takes first and may make one: its
/// name is compared without a text of its own. Any name looked for here is in
/// [`READ_ATTRIBUTES`] too, or an attribute of that name never reaches this function. `off_web`
/// says whether a condition it lies under is false on the web target.
fn meta_item(meta: &Meta, off_web: bool, reading: &mut Reading) {
    let Some(name) = meta.path().get_ident() else {
        return;
    };
    if is_one_of(name, ALLOW) {
        reading.hatch("allow-attribute", "`#[allow]`".to_owned());
    } else if is_one_of(name, EXPECT) {
        // Read once, for the reason and for the lints.
        let items = arguments(meta);
        let has_reason = items.as_ref().is_some_and(|items| {
            items
                .iter()
                .any(|item| matches!(item, Meta::NameValue(pair) if pair.path.is_ident("reason")))
        });
        if !has_reason {
            reading.hatch(
                "expect-without-reason",
                "`#[expect]` without `reason = \"…\"`".to_owned(),
            );
        }
        if !off_web && items.as_ref().is_some_and(names_a_web_list) {
            reading.hatch(
                "web-expectation-unguarded",
                "`#[expect]` of a lint of the lists of the web, or of a group that holds one, \
                 without a condition false on the web target (`not(all(target_arch = \"wasm32\", \
                 target_os = \"unknown\"))`): it would silence the refusal on the web itself"
                    .to_owned(),
            );
        }
    } else if is_one_of(name, PATH) {
        if let Meta::NameValue(pair) = meta
            && let Expr::Lit(ExprLit {
                lit: Lit::Str(target),
                ..
            }) = &pair.value
        {
            let target = target.value();
            if target.ends_with(RUST_FILE_SUFFIX) {
                reading.brings(Way::Path, target);
            } else {
                reading.hatch(
                    "path-not-rust",
                    format!("`#[path]` of `{target}`, a file that is not Rust"),
                );
            }
        }
    } else if is_one_of(name, CFG_ATTR)
        && let Some(items) = arguments(meta)
    {
        // The first item is the condition; the others are attributes, under it.
        let mut items = items.iter();
        let off_web = off_web || items.next().is_some_and(false_on_web);
        for item in items {
            meta_item(item, off_web, reading);
        }
    }
}

/// Whether `items`, the arguments of an expectation, name a lint of the lists of the web
/// ([`WEB_LIST_LINTS`]) or a group that holds one ([`WEB_LIST_GROUPS`]): each word of its path
/// that word of the lint, read as written and raw (`clippy::r#all` is `clippy::all` to the
/// compiler).
fn names_a_web_list(items: &Punctuated<Meta, Comma>) -> bool {
    items.iter().any(|item| match item {
        Meta::Path(path) => WEB_LIST_LINTS.iter().chain(WEB_LIST_GROUPS).any(|lint| {
            let mut words = lint.split(LINT_PATH_SEPARATOR);
            path.segments.iter().all(|segment| {
                words
                    .next()
                    .is_some_and(|word| written(&segment.ident) == word)
            }) && words.next().is_none()
        }),
        Meta::List(_) | Meta::NameValue(_) => false,
    })
}

/// Whether the condition of compilation `condition` is false on the web target: a fact of the
/// target of another value than the web's ([`WEB_TARGET_FACTS`]), a family it is not of, the
/// opposite of a condition that holds there, all of conditions one of which is false there, or
/// any of conditions each false there. What the reading cannot tell is not false there.
fn false_on_web(condition: &Meta) -> bool {
    match condition {
        Meta::NameValue(pair) => web_fact(pair) == Some(false),
        Meta::Path(path) => OTHER_FAMILIES.iter().any(|family| path.is_ident(family)),
        Meta::List(list) => arguments(condition).is_some_and(|items| {
            if list.path.is_ident(NOT) {
                only(&items).is_some_and(true_on_web)
            } else if list.path.is_ident(ALL) {
                items.iter().any(false_on_web)
            } else if list.path.is_ident(ANY) {
                !items.is_empty() && items.iter().all(false_on_web)
            } else {
                false
            }
        }),
    }
}

/// Whether the condition of compilation `condition` holds on the web target: a fact of it
/// ([`WEB_TARGET_FACTS`]), the opposite of a condition false there, all of conditions each true
/// there, or any of conditions one of which is true there.
fn true_on_web(condition: &Meta) -> bool {
    match condition {
        Meta::NameValue(pair) => web_fact(pair) == Some(true),
        Meta::Path(_) => false,
        Meta::List(list) => arguments(condition).is_some_and(|items| {
            if list.path.is_ident(NOT) {
                only(&items).is_some_and(false_on_web)
            } else if list.path.is_ident(ALL) {
                items.iter().all(true_on_web)
            } else if list.path.is_ident(ANY) {
                items.iter().any(true_on_web)
            } else {
                false
            }
        }),
    }
}

/// What the fact of the target `pair` says of the web target: whether it holds there, when it
/// names a fact of [`WEB_TARGET_FACTS`]; nothing when it names another.
fn web_fact(pair: &MetaNameValue) -> Option<bool> {
    let Expr::Lit(ExprLit {
        lit: Lit::Str(text),
        ..
    }) = &pair.value
    else {
        return None;
    };
    WEB_TARGET_FACTS
        .iter()
        .find(|(name, _)| pair.path.is_ident(name))
        .map(|(_, value)| text.value() == *value)
}

/// The one item of `items`, when it holds exactly one.
fn only(items: &Punctuated<Meta, Comma>) -> Option<&Meta> {
    let mut items = items.iter();
    match (items.next(), items.next()) {
        (Some(item), None) => Some(item),
        _ => None,
    }
}

/// The arguments of `meta` read as meta items themselves (lint names, a reason, attributes);
/// `None` when it has no parentheses or they hold something else (an expression).
fn arguments(meta: &Meta) -> Option<Punctuated<Meta, Comma>> {
    match meta {
        Meta::List(list) => list
            .parse_args_with(Punctuated::<Meta, Comma>::parse_terminated)
            .ok(),
        Meta::Path(_) | Meta::NameValue(_) => None,
    }
}

impl Reading {
    fn hatch(&mut self, kind: &'static str, what: String) {
        let line = self.line;
        self.hatches.push(Hatch { kind, what, line });
    }

    /// Notes that the file brings in `target`, as `way` says, from where the reading stands.
    fn brings(&mut self, way: Way, target: String) {
        self.brought.push(Brought {
            way,
            target,
            inside: self.inside.clone(),
            line: self.line,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds a text holds, in order.
    fn kinds(text: &str) -> Vec<&'static str> {
        read(text)
            .map(|reading| {
                reading
                    .hatches
                    .into_iter()
                    .map(|hatch| hatch.kind)
                    .collect()
            })
            .unwrap_or_else(|_| vec!["unreadable"])
    }

    /// The kinds a text holds, each with its line, in order; none when it does not read.
    fn lines(text: &str) -> Vec<(&'static str, u32)> {
        read(text)
            .map(|reading| {
                reading
                    .hatches
                    .into_iter()
                    .map(|hatch| (hatch.kind, hatch.line))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What each finding of a text says, in order; none when it does not read.
    fn whats(text: &str) -> Vec<String> {
        read(text)
            .map(|reading| {
                reading
                    .hatches
                    .into_iter()
                    .map(|hatch| hatch.what)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A word of Rust put together at run time, so that this file holds none of them.
    fn word(parts: &[&str]) -> String {
        parts.concat()
    }

    #[test]
    fn what_gets_around_the_compiler_is_found() {
        let unsafe_word = word(&["un", "safe"]);
        assert_eq!(
            kinds(&format!("fn f() {{ {unsafe_word} {{ g() }} }}")),
            ["unsafe-code"]
        );
        assert_eq!(
            kinds(&format!("static {} X: u8 = 0;", word(&["m", "ut"]))),
            ["static-mut"]
        );
        assert_eq!(kinds("fn f(x: &'static mut u8) {}"), Vec::<&str>::new());
        assert_eq!(
            kinds(&format!("fn get{}(x: u8) {{}}", UNCHECKED_SUFFIX)),
            ["unchecked-function"]
        );
        assert_eq!(
            kinds(&format!("fn f() {{ x.get{}(1); }}", UNCHECKED_SUFFIX)),
            Vec::<&str>::new()
        );
        assert_eq!(
            kinds(&format!(
                "#[{}(dead_code)] fn f() {{}}",
                word(&["al", "low"])
            )),
            ["allow-attribute"]
        );
        assert_eq!(
            kinds(&format!(
                "#![cfg_attr(test, r#{}(unused))]",
                word(&["al", "low"])
            )),
            ["allow-attribute"]
        );
        assert_eq!(
            kinds("#[expect(dead_code)] fn f() {}"),
            ["expect-without-reason"]
        );
        assert_eq!(
            kinds("#[cfg_attr(test, expect(unused, reason = \"probe\"))] fn f() {}"),
            Vec::<&str>::new()
        );
        assert_eq!(kinds("#[path = \"data.txt\"] mod m;"), ["path-not-rust"]);
        assert_eq!(kinds("#[path = \"other.rs\"] mod m;"), Vec::<&str>::new());
        assert_eq!(kinds("include!(\"table.txt\");"), ["include-not-rust"]);
        assert_eq!(
            kinds("include!(concat!(\"a\", \".rs\"));"),
            ["include-not-rust"]
        );
        assert_eq!(kinds("let p: *const u8 = q;"), ["raw-pointer"]);
        assert_eq!(kinds("let p = &raw mut x;"), ["raw-pointer"]);
        assert_eq!(kinds("let p = &raw const x.y;"), ["raw-pointer"]);
        // A value named `raw`, and a product by a block of constant, are none.
        assert_eq!(kinds("f(&raw, &raw.x);"), Vec::<&str>::new());
        assert_eq!(kinds("let n = x * const { 4 };"), Vec::<&str>::new());
        assert_eq!(kinds("std::mem::forget(x);"), ["mem-forget"]);
    }

    /// Each file brought in is noted with how it is, the modules that hold it and its line.
    #[test]
    fn the_files_brought_in_are_noted() {
        let text = "include!(\"a.rs\");\n#[path = \"b.rs\"]\nmod b;\nmod outer {\n    mod r#in;\n    \
                    mod inner {\n        #[cfg_attr(unix, path = \"c.rs\")]\n        mod c {}\n    }\n}\nmod d;";
        let brought = read(text).map(|reading| reading.brought);
        let brought: Vec<(Way, &str, String, u32)> = brought
            .iter()
            .flatten()
            .map(|file| {
                let inside = file.inside.join("/");
                (file.way, file.target.as_str(), inside, file.line)
            })
            .collect();
        let none = String::new;
        assert_eq!(
            brought,
            [
                (Way::Include, "a.rs", none(), 1),
                (Way::Path, "b.rs", none(), 2),
                (Way::Module, "b", none(), 3),
                (Way::Module, "in", "outer".to_owned(), 5),
                (Way::Path, "c.rs", "outer/inner".to_owned(), 7),
                (Way::Module, "d", none(), 11),
            ]
        );
    }

    #[test]
    fn each_finding_says_its_line() {
        let text = format!(
            "//! A file.\n\nfn f() {{\n    {} {{ g() }}\n}}\n\n#[cfg_attr(\n    test,\n    {}(x)\n)]\nfn h() {{}}\n",
            word(&["un", "safe"]),
            word(&["al", "low"])
        );
        assert_eq!(lines(&text), [("unsafe-code", 4), ("allow-attribute", 7)]);
        // The line of the `#`, when its brackets open on another one.
        let allow = word(&["al", "low"]);
        assert_eq!(
            lines(&format!(
                "#\n[{allow}(x)]\nfn g() {{}}\n#!\n\n[{allow}(y)]\n"
            )),
            [("allow-attribute", 1), ("allow-attribute", 4)]
        );
    }

    /// What a macro takes first, read as an attribute, is refused once, at the line of its word;
    /// a real attribute stays one finding (seventh review of LT4).
    #[test]
    fn an_attribute_given_to_a_macro_is_refused_once_at_its_line() {
        let allow = word(&["al", "low"]);
        assert_eq!(
            lines(&format!("m![\n    {allow}(dead_code, reason = \"r\")\n];")),
            [("allow-attribute", 2)]
        );
        assert_eq!(
            lines(&format!(
                "#[{allow}(dead_code, reason = \"r\")]\nfn f() {{}}"
            )),
            [("allow-attribute", 1)]
        );
        assert_eq!(lines(&format!("m!(\"x\", {allow}(dead_code));")), []);
        // Brackets that follow no macro, with names as a lint takes them: an array, an index.
        assert_eq!(lines(&format!("let v = [{allow}(x)];")), []);
        assert_eq!(lines(&format!("let v = table[{allow}(i)];")), []);
        // A keyword before `!` names no macro.
        assert_eq!(lines(&format!("if !({allow}(x)) {{}}")), []);
        // The first element is its name and its arguments, whatever follows them.
        assert_eq!(
            lines(&format!("m![{allow}(dead_code); fn g() {{}}];")),
            [("allow-attribute", 1)]
        );
    }

    /// An identifier written raw is written out as it is read, its prefix taken off (ninth review
    /// of LT4, F3).
    #[test]
    fn a_raw_identifier_is_written_as_it_is_read() {
        assert_eq!(
            whats(&format!("fn r#get{UNCHECKED_SUFFIX}() {{}}")),
            [format!("a function of ours named `get{UNCHECKED_SUFFIX}`")]
        );
        let (part, _) = REFUSED_PARTS[2];
        assert_eq!(
            whats(&format!("let x: r#{part} = y;")),
            [format!("`{part}`")]
        );
    }

    /// Each attribute the reading looks for is found written raw too, its name compared
    /// without a text of its own (tenth review of LT4, M1).
    #[test]
    fn an_attribute_written_raw_is_the_attribute() {
        let allow = word(&["al", "low"]);
        assert_eq!(
            kinds(&format!("#[r#{allow}(dead_code)] fn f() {{}}")),
            ["allow-attribute"]
        );
        assert_eq!(
            kinds(&format!("#[r#{allow} + 1] fn f() {{}}")),
            ["allow-attribute"]
        );
        assert_eq!(
            kinds("#[r#expect(dead_code)] fn f() {}"),
            ["expect-without-reason"]
        );
        assert_eq!(
            kinds("#[r#expect + 1] fn f() {}"),
            ["expect-without-reason"]
        );
        assert_eq!(kinds("#[r#path = \"data.txt\"] mod m;"), ["path-not-rust"]);
        assert_eq!(
            kinds("#[r#cfg_attr(test, expect(dead_code))] fn f() {}"),
            ["expect-without-reason"]
        );
        assert_eq!(kinds("#[doc = \"A line.\"] fn f() {}"), Vec::<&str>::new());
    }

    /// The tokens of an attribute are read once: an identifier refused inside it is one
    /// finding (review of LT4, zone B, F1).
    #[test]
    fn an_attribute_is_read_once() {
        let unsafe_word = word(&["un", "safe"]);
        assert_eq!(
            kinds(&format!("#[{unsafe_word}(no_mangle)] fn f() {{}}")),
            ["unsafe-code"]
        );
        assert_eq!(
            kinds(&format!(
                "#[cfg_attr(x, {unsafe_word}(export_name = \"f\"))] fn f() {{}}"
            )),
            ["unsafe-code"]
        );
        assert_eq!(
            kinds(&format!("#![{}(no_mangle)]", word(&["un", "safe"]))),
            ["unsafe-code"]
        );
    }

    #[test]
    fn comments_and_literals_are_never_code() {
        let unsafe_word = word(&["un", "safe"]);
        assert_eq!(
            kinds(&format!(
                "// {unsafe_word}\n/* {unsafe_word} */\nconst S: &str = \"{unsafe_word}\";"
            )),
            Vec::<&str>::new()
        );
        // Inside a macro, the tokens are read like the rest.
        assert_eq!(
            kinds(&format!("m! {{ {unsafe_word} {{ }} }}")),
            ["unsafe-code"]
        );
        assert_eq!(kinds("fn f( {"), ["unreadable"]);
    }
}
