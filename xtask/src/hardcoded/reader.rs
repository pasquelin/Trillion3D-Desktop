//! The reading of one file of Rust: every numeric literal in the position of an expression that
//! the rule of the hard-coded values refuses (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15, `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`), the
//! constants of a default or a bound of a setting it holds, the numeric build settings it
//! declares (each call of `build_setting!`, its key and its variable), the modules of tests the
//! file declares in other files, which the check leaves out, and, when it is asked, the sets
//! with a check and what each function names, for the join of the constants of settings: one
//! pass over the tree.
//!
//! What is admitted, in the order of §3.15 and of `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`: the attributes (a declaration
//! of a setting, of a range, of a length, and the name of a constant they read, point 9), never
//! read; the item of a `const` or a `static` whose documentation starts with `Fixed (<kind>):`,
//! one of the four kinds of rule n°4, and a reason, and so the written numbers of the variants
//! of an enumeration documented so (point 31); the item of a constant whose documentation
//! starts with `Setting default (<key>):` or `Setting bound (<key>):` (points 7 and 10), seen as
//! far as its kind asks (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`, point 8), listed; the literals of the list admitted (the setting
//! `dev.hardcoded.allowed_literals`), but in a `const` or a `static` of a type of number whose
//! initializer is that one literal: such a constant always says what it is, by its phrase
//! (point 59 (f)); what is only structure (point 1): an index between
//! brackets, the shift of an operation on bits in any
//! base, a literal written in binary or in hexadecimal that is an operand of another operation
//! on bits, the base of a conversion of a number; the code of tests (`#[cfg(test)]`,
//! `#[test]`), the aids of the tests a crate shares with other crates among it
//! (`#[cfg(any(test, all(feature = "test-support", debug_assertions)))]`, and
//! `#[cfg(any(test, feature = "test-support"))]` of the exceptions the rule names; `001-socle-du-moteur-et-reglages/208-reglages-decision-029-validation.md`,
//! point 2). The body of a `macro_rules!` is read (point 5).
//!
//! What this reading adds where the rule is silent: a literal in a pattern (`3 =>`, `0..=9`)
//! is not in the position of an expression, and is not read; `-n` is read as the value `-n`;
//! a float literal whose value is a whole number of the list (`0.0`, `1.0`) is admitted as
//! that number; the justification of a constant covers its whole item, the length of an
//! array in its type with it; an index is the literal between the brackets, never a bound of a
//! range there (`&t[..100]` is a length) nor a number inside a computation (`b[i * 3]`); the arguments
//! of a macro are read when they read as expressions separated by commas (`assert!`,
//! `format!`, `vec!`), or as `vec!`'s `[value; count]`, or, for `matches!`, its value and the
//! guard of its pattern; any other invocation (`json!`, `thread_local!`, `quote!`) is read
//! token by token, every number in it refused unless the list admits it, never skipped
//! (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 59 (a)). The body of a `macro_rules!` is read with its
//! fragments named as identifiers and its repetitions unrolled once, as statements, or as an
//! expression; a body that reads as neither is read token by token, every number in it
//! refused unless the list admits it.

use proc_macro2::{Delimiter, Group, Ident, LineColumn, Spacing, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{
    Attribute, BinOp, Expr, ExprLit, ImplItem, Item, ItemConst, ItemMod, ItemStatic, Lit, Macro,
    Meta, Pat, Token, TraitItem, Type, TypeArray, UnOp,
};

use crate::crate_graph::test_support::TEST_SUPPORT;
use crate::math_api::public;

/// A literal in the position of an expression, not admitted.
pub const LITERAL_IN_EXPRESSION: &str = "literal-in-expression";

/// The length of an array written as a literal, in a type or in `[value; length]`.
pub const LITERAL_ARRAY_LENGTH: &str = "literal-array-length";

/// A literal in the initializer of a `const` or a `static` whose documentation does not start
/// with `Fixed (<kind>):`, one of the four kinds, and a reason, nor with the phrase of a
/// constant of a setting.
pub const FIXED_CONSTANT_WITHOUT_KIND: &str = "fixed-constant-without-kind";

/// A constant of a setting seen less far than its kind admits, whatever it holds, refused at
/// its name: a default `pub`, read by the declaration of the setting in another crate; a bound
/// `pub` or `pub(crate)`, read by a check of its crate too (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 7;
/// `001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`, point 8).
pub const SETTING_CONSTANT_NOT_PUBLIC: &str = "setting-constant-not-public";

/// A constant or a static of a type of number whose initializer is one literal of the list
/// admitted, without the phrase that says what it is: a constant always says it (reglages.md,
/// `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 59 (f)).
pub const CONSTANT_WITHOUT_PHRASE: &str = "constant-without-phrase";

/// Every reason of a refusal, the stable identifiers of the check: each has its case in the
/// samples.
#[cfg(test)]
pub const REASONS: &[&str] = &[
    LITERAL_IN_EXPRESSION,
    LITERAL_ARRAY_LENGTH,
    FIXED_CONSTANT_WITHOUT_KIND,
    SETTING_CONSTANT_NOT_PUBLIC,
    CONSTANT_WITHOUT_PHRASE,
];

/// The types of number of the language, by their names: a constant of one of them initialized
/// by one literal says what it is.
const NUMBER_TYPES: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32",
    "f64",
];

/// The kinds of a constant that rule n°4 keeps a constant (docs/regles/10-tout-reglable.md,
/// « Ce qui reste une constante »): a mathematical or physical constant, the identifier or the
/// version of a format, a value a standard, an interface or the hardware imposes, an invariant
/// of structure. No fifth kind (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 3).
pub const FIXED_KINDS: &[&str] = &["math", "format", "standard", "structure"];

/// What starts the documentation of a constant kept a constant, before its kind.
const FIXED_OPENING: &str = "Fixed (";

/// What closes the kind, or the key of a constant of a setting, before the reason.
const PHRASE_CLOSING: &str = "):";

/// What starts the documentation of the constant of the default of a setting, before its key.
const SETTING_DEFAULT_OPENING: &str = "Setting default (";

/// What starts the documentation of the constant of a bound of a setting, before its key.
const SETTING_BOUND_OPENING: &str = "Setting bound (";

/// The macros whose first argument alone is an expression: the second is a pattern.
const PATTERN_MACROS: &[&str] = &["matches", "assert_matches"];

/// The keywords after which an expression starts, read token by token: none of them is an
/// operand, so that a minus after one is the sign of what follows (`return -1`, `in -1..n`).
const EXPRESSION_KEYWORDS: &[&str] = &[
    "return", "break", "in", "match", "if", "while", "else", "yield", "move",
];

/// The macro that defines macros, whose bodies are read.
const MACRO_RULES: &str = "macro_rules";

/// The macro that declares a numeric build setting, its key then its variable written first
/// (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 34): each call is listed.
const BUILD_SETTING_MACRO: &str = "build_setting";

/// What a fragment of a body of a macro is named as, before its name, so that the body reads as
/// Rust.
const FRAGMENT_PREFIX: &str = "__fragment_";

/// The functions whose argument, at the place given, is the base of a conversion of a number,
/// and the place: `u64::from_str_radix(text, 16)`, `char::from_digit(digit, 10)`.
const RADIX_FUNCTIONS: &[(&str, usize)] = &[("from_str_radix", 1), ("from_digit", 1)];

/// The methods whose argument, at the place given, is the base of a conversion of a number:
/// `c.to_digit(10)`, `c.is_digit(16)`.
const RADIX_METHODS: &[(&str, usize)] = &[("to_digit", 0), ("is_digit", 0)];

/// One literal refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The line, from 1.
    pub line: usize,
    /// The column, from 1, in characters.
    pub column: usize,
    /// The literal as written, its sign with it; the name of a constant refused whole.
    pub literal: String,
    /// The reason: [`LITERAL_IN_EXPRESSION`], [`LITERAL_ARRAY_LENGTH`],
    /// [`FIXED_CONSTANT_WITHOUT_KIND`], [`SETTING_CONSTANT_NOT_PUBLIC`] or
    /// [`CONSTANT_WITHOUT_PHRASE`].
    pub reason: &'static str,
}

/// A module of tests the file declares in another file: `#[cfg(test)] mod name;`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestModule {
    /// The inline modules around the declaration, outermost first.
    pub within: Vec<String>,
    /// The name of the module.
    pub name: String,
    /// The path its attribute `#[path = "…"]` gives, when it has one.
    pub path: Option<String>,
}

/// What a constant of a setting holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingConstantKind {
    /// The default: `Setting default (<key>):`.
    Default,
    /// A bound: `Setting bound (<key>):`.
    Bound,
}

impl SettingConstantKind {
    /// The kind, as a result writes it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Bound => "bound",
        }
    }
}

/// A constant of the default or a bound of a setting, seen as far as its kind asks: a default
/// `pub`, a bound `pub` or `pub(crate)` (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, points 7 and 10; amendment
/// 20, point 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingConstant {
    /// What it holds.
    pub kind: SettingConstantKind,
    /// The setting its documentation names.
    pub key: String,
    /// Its name.
    pub name: String,
    /// The line of its name, from 1.
    pub line: usize,
    /// The inline modules around it, outermost first.
    pub within: Vec<String>,
    /// The type it is a constant of, for a constant of an `impl`.
    pub owner: Option<String>,
}

/// A numeric build setting declared by `build_setting!`: its key and its variable, as written.
/// The compilation checks that the variable is the one of the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildSettingRead {
    /// The key of the setting.
    pub key: String,
    /// The variable of the build that gives it.
    pub variable: String,
    /// The line of the call, from 1.
    pub line: usize,
}

/// What a file holds for the check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    /// The literals refused, in their order in the file.
    pub refused: Vec<Refused>,
    /// The modules of tests declared in other files.
    pub test_modules: Vec<TestModule>,
    /// The constants of settings seen as far as their kind asks, in their order in the file.
    pub setting_constants: Vec<SettingConstant>,
    /// The numeric build settings declared, in their order in the file.
    pub build_settings: Vec<BuildSettingRead>,
    /// The sets with a check and the functions, for the join of the constants of settings.
    pub checks: super::checks::Read,
}

/// Reads the tree `file` against the list admitted `allowed`, in one pass; the sets with a check
/// and the functions too when `bounds` asks for them, for the join of the constants of settings
/// (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 46).
pub fn read(file: &syn::File, allowed: &[i64], bounds: bool) -> Read {
    let mut reader = Reader {
        allowed,
        bounds,
        constant: Constant::Outside,
        within: Vec::new(),
        owner: None,
        trait_impl: false,
        functions: Vec::new(),
        read: Read::default(),
    };
    reader.visit_file(file);
    reader.read
}

/// Where the reading stands with respect to a `const` or a `static`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Constant {
    /// Outside any constant.
    Outside,
    /// In a constant kept a constant, of a kind and with a reason, or in a constant of a
    /// setting: every literal is admitted.
    Fixed,
    /// In a constant whose documentation does not justify it.
    Unjustified,
}

/// How far an item is seen, for the rule of the constants of settings.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// `pub`, or as public as a trait.
    Everywhere,
    /// `pub(crate)`.
    Crate,
    /// No `pub`, `pub(super)`, `pub(in …)`.
    Less,
}

/// How far the visibility `visibility` lets an item be seen.
fn seen(visibility: &syn::Visibility) -> Seen {
    match visibility {
        _ if public(visibility) => Seen::Everywhere,
        syn::Visibility::Restricted(restricted)
            if restricted.in_token.is_none() && restricted.path.is_ident("crate") =>
        {
            Seen::Crate
        }
        _ => Seen::Less,
    }
}

/// Whether a constant of a setting of the kind `kind`, seen as far as `seen`, is admitted: a
/// default `pub`, a bound `pub` or `pub(crate)` (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`, point 8).
fn seen_enough(kind: SettingConstantKind, seen: Seen) -> bool {
    match kind {
        SettingConstantKind::Default => seen == Seen::Everywhere,
        SettingConstantKind::Bound => seen != Seen::Less,
    }
}

/// What a constant item is, for [`Reader::in_constant`].
struct ConstantItem<'a> {
    attrs: &'a [Attribute],
    seen: Seen,
    name: &'a Ident,
    /// The one literal that initializes it, its value with its sign, and the start of its minus
    /// when it has one, when it is of a type of number.
    single: Option<(&'a Lit, Option<i128>, Option<LineColumn>)>,
}

/// The one literal that initializes a constant of the type `ty` by `init`, and its value, its
/// sign with it: when the type is a type of number and the initializer is a literal, or a
/// negated one. A value built, an expression or a call (`AtomicU64::new(0)`) is none.
fn single_literal<'a>(
    ty: &Type,
    init: Option<&'a Expr>,
) -> Option<(&'a Lit, Option<i128>, Option<LineColumn>)> {
    let Type::Path(path) = ty else {
        return None;
    };
    let number = path.qself.is_none()
        && path
            .path
            .get_ident()
            .is_some_and(|name| NUMBER_TYPES.contains(&name.to_string().as_str()));
    if !number {
        return None;
    }
    match init? {
        Expr::Lit(ExprLit { lit, .. }) if numeric(lit) => Some((lit, whole_value(lit), None)),
        Expr::Unary(unary) => match (&unary.op, &*unary.expr) {
            (UnOp::Neg(minus), Expr::Lit(ExprLit { lit, .. })) if numeric(lit) => {
                Some((lit, negated(whole_value(lit)), Some(minus.span.start())))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The visitor of one file.
struct Reader<'a> {
    allowed: &'a [i64],
    /// Whether the sets with a check and the functions are gathered.
    bounds: bool,
    constant: Constant,
    within: Vec<String>,
    owner: Option<String>,
    /// Whether the items read are those of an implementation of a trait, whose constants are
    /// as public as the trait.
    trait_impl: bool,
    /// The functions being read, the innermost last, when `bounds` asks for them.
    functions: Vec<super::checks::FunctionNames>,
    read: Read,
}

/// The value of a numeric literal, as the list admitted compares it: an integer, a float whose
/// value is a whole number, or none (a float with a fraction, an integer past 128 bits).
fn whole_value(lit: &Lit) -> Option<i128> {
    match lit {
        Lit::Int(int) => int.base10_parse::<i128>().ok(),
        Lit::Float(float) => {
            let value = float.base10_parse::<f64>().ok()?;
            // A whole value converts exactly; one past the integers of 128 bits saturates,
            // past every literal of the list, so that it is never admitted.
            (value.trunc() == value).then_some(value as i128)
        }
        _ => None,
    }
}

/// Whether `lit` is numeric.
fn numeric(lit: &Lit) -> bool {
    matches!(lit, Lit::Int(_) | Lit::Float(_))
}

/// Whether `lit` is an integer written in binary or in hexadecimal.
fn written_in_bits(lit: &Lit) -> bool {
    let Lit::Int(int) = lit else {
        return false;
    };
    let text = int.token().to_string();
    text.starts_with("0x") || text.starts_with("0b")
}

/// The literal under `expr`, through parentheses and casts.
fn literal_under(expr: &Expr) -> Option<&Lit> {
    match expr {
        Expr::Lit(ExprLit { lit, .. }) => Some(lit),
        Expr::Paren(inner) => literal_under(&inner.expr),
        Expr::Cast(cast) => literal_under(&cast.expr),
        _ => None,
    }
}

/// Whether `op` shifts bits: its right operand is a width, structure in any base.
fn shifts(op: &BinOp) -> bool {
    matches!(
        op,
        BinOp::Shl(_) | BinOp::Shr(_) | BinOp::ShlAssign(_) | BinOp::ShrAssign(_)
    )
}

/// Whether `op` operates on bits without shifting them.
fn masks(op: &BinOp) -> bool {
    matches!(
        op,
        BinOp::BitAnd(_)
            | BinOp::BitOr(_)
            | BinOp::BitXor(_)
            | BinOp::BitAndAssign(_)
            | BinOp::BitOrAssign(_)
            | BinOp::BitXorAssign(_)
    )
}

/// The attribute of a condition: `#[cfg(<condition>)]`.
const CONDITION_ATTRIBUTE: &str = "cfg";

/// The term of a condition true when all its terms are.
const TERM_ALL: &str = "all";

/// The term of a condition true when one of its terms is.
const TERM_ANY: &str = "any";

/// The term of a condition that names a feature.
const TERM_FEATURE: &str = "feature";

/// The attribute of a test, and the term of a condition true in a build of the tests.
const TERM_TEST: &str = "test";

/// The term of a condition true with the debug assertions.
const TERM_DEBUG_ASSERTIONS: &str = "debug_assertions";

/// Whether one of `attrs` is a condition that holds only when a term `needed` accepts holds
/// ([`holds_only_with`]). The one reader of the conditions of the tooling: the code of tests
/// here ([`test_only`]), a barrier of the tests in the rule of the sources of the crate graph.
pub(crate) fn conditioned_only_with(
    attrs: &[Attribute],
    needed: &dyn Fn(&Meta) -> bool,
    spare: &dyn Fn(&Meta) -> bool,
) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident(CONDITION_ATTRIBUTE)
            && attr
                .parse_args::<Meta>()
                .is_ok_and(|meta| holds_only_with(&meta, needed, spare))
    })
}

/// Whether the condition `meta` holds only when a term `needed` accepts holds: such a term;
/// `all(…)` with one such term; or `any(…)` with one such term, whose other terms each are one
/// too or one `spare` accepts. A condition that does not read holds anywhere.
fn holds_only_with(
    meta: &Meta,
    needed: &dyn Fn(&Meta) -> bool,
    spare: &dyn Fn(&Meta) -> bool,
) -> bool {
    let only = |term: &Meta| holds_only_with(term, needed, spare);
    match meta {
        Meta::List(list) if list.path.is_ident(TERM_ALL) => {
            condition_terms(list).is_some_and(|terms| terms.iter().any(only))
        }
        Meta::List(list) if list.path.is_ident(TERM_ANY) => {
            condition_terms(list).is_some_and(|terms| {
                terms.iter().any(only) && terms.iter().all(|term| only(term) || spare(term))
            })
        }
        other => needed(other),
    }
}

/// The terms of `all(…)` or `any(…)`; `None` when they do not read.
fn condition_terms(list: &syn::MetaList) -> Option<Punctuated<Meta, Token![,]>> {
    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .ok()
}

/// The feature the term `meta` names: `feature = "<name>"`.
pub(crate) fn feature_named(meta: &Meta) -> Option<String> {
    match meta {
        Meta::NameValue(pair) if pair.path.is_ident(TERM_FEATURE) => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(name),
                ..
            }) => Some(name.value()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `meta` is the term `test`, true in a build of the tests.
pub(crate) fn is_test_term(meta: &Meta) -> bool {
    matches!(meta, Meta::Path(path) if path.is_ident(TERM_TEST))
}

/// Whether the element `meta` of an `any(test, …)` is the branch that opens the aids of the
/// tests a crate shares with other crates: its two barriers,
/// `all(feature = "test-support", debug_assertions)`, in either order and nothing else; or
/// `feature = "test-support"` alone, the form of the exceptions the rule names (the review of
/// conformity, not this check, holds that only they write it). Those aids are code of tests: no
/// build shipped holds them (docs/regles/07-conventions-rust.md, « Les aides d'essai partagées
/// entre crates »).
fn opens_shared_test_aids(meta: &Meta) -> bool {
    match meta {
        Meta::NameValue(_) => is_test_support_feature(meta),
        Meta::List(list) if list.path.is_ident(TERM_ALL) => {
            condition_terms(list).is_some_and(|inner| {
                let barrier = |meta: &Meta| {
                    matches!(meta, Meta::Path(path) if path.is_ident(TERM_DEBUG_ASSERTIONS))
                };
                let mut items = inner.iter();
                match (items.next(), items.next(), items.next()) {
                    (Some(first), Some(second), None) => {
                        (is_test_support_feature(first) && barrier(second))
                            || (barrier(first) && is_test_support_feature(second))
                    }
                    _ => false,
                }
            })
        }
        _ => false,
    }
}

/// Whether `meta` is exactly `feature = "test-support"`.
fn is_test_support_feature(meta: &Meta) -> bool {
    feature_named(meta).is_some_and(|name| name == TEST_SUPPORT)
}

/// Whether `attrs` make their item code of tests: `#[test]`, or a `cfg` that holds only in a
/// build of tests: `test`; `all(…)` with one such term; or `any(…)` with one such term, whose
/// others each are one too, or open the aids of the tests a crate shares with other crates
/// ([`opens_shared_test_aids`]).
pub fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident(TERM_TEST))
        || conditioned_only_with(attrs, &is_test_term, &opens_shared_test_aids)
}

/// The module of tests `module`, inside the inline modules `within`, as the walk of the modules
/// leaves it out ([`super::walk_modules`]), its file and its folder never opened: its name, and
/// the path its `#[path]` gives. One declared in another file (`#[cfg(test)] mod tests;`); one
/// written inline that declares, at any depth, a module in another file
/// (`#[cfg(test)] mod tests { mod helpers; }`), whose folder holds that file; `None` for one
/// written inline whole, which has no file of its own. The one writing of a module of tests the
/// walk leaves out.
pub(crate) fn left_out_test_module(module: &ItemMod, within: &[String]) -> Option<TestModule> {
    declares_a_file(module).then(|| TestModule {
        within: within.to_vec(),
        name: module.ident.unraw().to_string(),
        path: path_attribute(&module.attrs),
    })
}

/// Whether `module` is declared in another file, or written inline with such a module among its
/// items, at any depth.
fn declares_a_file(module: &ItemMod) -> bool {
    match &module.content {
        None => true,
        Some((_, items)) => items
            .iter()
            .any(|item| matches!(item, Item::Mod(inner) if declares_a_file(inner))),
    }
}

/// The text of the documentation of `attrs`, its lines joined.
fn documentation(attrs: &[Attribute]) -> String {
    let mut text = String::new();
    for attr in attrs {
        if let Meta::NameValue(pair) = &attr.meta
            && pair.path.is_ident("doc")
            && let Some(line) = text_of(&pair.value)
        {
            text.push_str(&line);
            text.push('\n');
        }
    }
    text
}

/// Whether the documentation of `attrs` keeps its constant a constant: it starts with
/// `Fixed (<kind>):`, one of [`FIXED_KINDS`], followed by a reason.
pub fn justified(attrs: &[Attribute]) -> bool {
    justifies(&documentation(attrs))
}

/// Whether the documentation `text` keeps its constant a constant.
fn justifies(text: &str) -> bool {
    let Some(rest) = text.trim_start().strip_prefix(FIXED_OPENING) else {
        return false;
    };
    let Some((kind, reason)) = rest.split_once(PHRASE_CLOSING) else {
        return false;
    };
    FIXED_KINDS.contains(&kind) && !reason.trim().is_empty()
}

/// What the documentation `text` says of a constant of a setting: its kind and its key, when it
/// starts with `Setting default (<key>):` or `Setting bound (<key>):` and the key is a name of a
/// setting (lower-case words separated by dots, a `*` for a setting per key).
fn setting_constant(text: &str) -> Option<(SettingConstantKind, String)> {
    let text = text.trim_start();
    let (kind, rest) = [
        (SettingConstantKind::Default, SETTING_DEFAULT_OPENING),
        (SettingConstantKind::Bound, SETTING_BOUND_OPENING),
    ]
    .into_iter()
    .find_map(|(kind, opening)| text.strip_prefix(opening).map(|rest| (kind, rest)))?;
    let (key, _) = rest.split_once(PHRASE_CLOSING)?;
    let named = !key.is_empty()
        && key.split(super::checks::KEY_SEPARATOR).all(|part| {
            !part.is_empty()
                && part.chars().all(|character| {
                    character.is_ascii_lowercase()
                        || character.is_ascii_digit()
                        || character == '_'
                        || character == '*'
                })
        });
    named.then(|| (kind, key.to_owned()))
}

/// The value `-n` of a literal of value `n`, for a negation.
fn negated(value: Option<i128>) -> Option<i128> {
    value.and_then(i128::checked_neg)
}

/// Fixed (format): the attribute that gives a module the file of its code, `#[path = "…"]`.
pub(crate) const PATH_ATTRIBUTE: &str = "path";

/// Fixed (format): the attribute that gives other attributes under a condition,
/// `#[cfg_attr(<condition>, …)]`.
pub(crate) const CONDITIONAL_ATTRIBUTE: &str = "cfg_attr";

/// The path of the attribute `#[path = "…"]` among `attrs`, written plainly or under
/// `#[cfg_attr(<condition>, …)]`, at any depth.
pub(crate) fn path_attribute(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| path_in(&attr.meta))
}

/// The path the attribute `meta` gives, plainly or under `cfg_attr`.
fn path_in(meta: &Meta) -> Option<String> {
    match meta {
        Meta::NameValue(pair) if named(&pair.path, PATH_ATTRIBUTE) => text_of(&pair.value),
        Meta::List(list) if named(&list.path, CONDITIONAL_ATTRIBUTE) => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .ok()?
            .iter()
            .skip(1)
            .find_map(path_in),
        _ => None,
    }
}

/// Whether `path` is the single name `name`, written raw (`r#…`) or not.
fn named(path: &syn::Path, name: &str) -> bool {
    path.get_ident().is_some_and(|ident| ident.unraw() == name)
}

/// The text `expr` writes, when it is a literal text.
pub fn text_of(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Some(text.value()),
        _ => None,
    }
}

/// The name of the last segment of `path`: `Budget` of `crate::alloc::Budget`.
pub fn last_name(path: &syn::Path) -> Option<String> {
    path.segments
        .last()
        .map(|segment| segment.ident.to_string())
}

/// The name of the type `ty`, for the path of a constant of its `impl`.
fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => last_name(&path.path),
        _ => None,
    }
}

/// The name of the last segment of the function an expression calls.
fn called_name(func: &Expr) -> Option<String> {
    match func {
        Expr::Path(path) => last_name(&path.path),
        _ => None,
    }
}

/// The place of the base among the arguments of the function or method `name`, in `table`.
fn radix_place(table: &[(&str, usize)], name: &str) -> Option<usize> {
    table
        .iter()
        .find(|(held, _)| *held == name)
        .map(|(_, place)| *place)
}

/// Whether `token` is the operator of a repetition of a macro: `*`, `+` or `?`.
fn repetition_operator(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Punct(punct) if ['*', '+', '?'].contains(&punct.as_char()))
}

/// The body of a `macro_rules!`, its fragments named as identifiers (`$name` becomes
/// `__fragment_name`, `$crate` becomes `crate`) and its repetitions unrolled once
/// (`$( … ),*` becomes `…`), each token keeping its place in the file.
fn unrolled(stream: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::with_capacity(tokens.len());
    let mut rest: &[TokenTree] = &tokens;
    while let [token, after @ ..] = rest {
        rest = after;
        match (token, rest) {
            (TokenTree::Punct(punct), [TokenTree::Ident(name), after @ ..])
                if punct.as_char() == '$' =>
            {
                rest = after;
                let text = name.to_string();
                let text = text.strip_prefix("r#").unwrap_or(&text);
                let renamed = if text == "crate" {
                    Ident::new("crate", name.span())
                } else {
                    Ident::new(&format!("{FRAGMENT_PREFIX}{text}"), name.span())
                };
                out.push(TokenTree::Ident(renamed));
            }
            (TokenTree::Punct(punct), [TokenTree::Group(group), after @ ..])
                if punct.as_char() == '$' && group.delimiter() == Delimiter::Parenthesis =>
            {
                out.extend(unrolled(group.stream()));
                // The operator of the repetition, alone or after its separator.
                rest = match after {
                    [operator, after @ ..] if repetition_operator(operator) => after,
                    [_, operator, after @ ..] if repetition_operator(operator) => after,
                    _ => after,
                };
            }
            (TokenTree::Group(group), _) => {
                let mut inner = Group::new(group.delimiter(), unrolled(group.stream()));
                inner.set_span(group.span());
                out.push(TokenTree::Group(inner));
            }
            (other, _) => out.push(other.clone()),
        }
    }
    out.into_iter().collect()
}

/// The bodies of the rules of a `macro_rules!` whose definition is `tokens`, each the stream
/// between the delimiters of its transcriber; `None` when the definition does not read as
/// rules.
fn rule_bodies(tokens: TokenStream) -> Option<Vec<TokenStream>> {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut bodies = Vec::new();
    let mut rest: &[TokenTree] = &tokens;
    while !rest.is_empty() {
        let [
            TokenTree::Group(_),
            TokenTree::Punct(arrow),
            TokenTree::Punct(head),
            TokenTree::Group(body),
            after @ ..,
        ] = rest
        else {
            return None;
        };
        if arrow.as_char() != '=' || arrow.spacing() != Spacing::Joint || head.as_char() != '>' {
            return None;
        }
        bodies.push(body.stream());
        rest = match after {
            [TokenTree::Punct(punct), after @ ..] if punct.as_char() == ';' => after,
            _ => after,
        };
    }
    Some(bodies)
}

impl Reader<'_> {
    /// Notes the literal `lit`, of value `value` and written after a minus that starts at
    /// `minus` when it has one, in the position `reason` says, unless the list admits it or a
    /// justified constant holds it.
    fn note(
        &mut self,
        lit: &Lit,
        value: Option<i128>,
        minus: Option<LineColumn>,
        reason: &'static str,
    ) {
        let reason = match self.constant {
            _ if self.admits(value) => return,
            Constant::Fixed => return,
            Constant::Unjustified => FIXED_CONSTANT_WITHOUT_KIND,
            Constant::Outside => reason,
        };
        self.refuse(lit, minus, reason);
    }

    /// Whether the list admits the value `value`.
    fn admits(&self, value: Option<i128>) -> bool {
        value.is_some_and(|value| {
            self.allowed
                .iter()
                .any(|allowed| i128::from(*allowed) == value)
        })
    }

    /// Refuses `lit`, written after a minus that starts at `minus` when it has one, for
    /// `reason`, whatever the list admits: at its minus, its sign with it. Its text is written
    /// here only: an admitted literal costs no text.
    fn refuse(&mut self, lit: &Lit, minus: Option<LineColumn>, reason: &'static str) {
        let sign = if minus.is_some() { "-" } else { "" };
        self.refuse_at(
            minus.unwrap_or_else(|| lit.span().start()),
            format!("{sign}{}", written(lit)),
            reason,
        );
    }

    /// Refuses what starts at `start`, written `text`, for `reason`.
    fn refuse_at(&mut self, start: LineColumn, text: String, reason: &'static str) {
        self.read.refused.push(Refused {
            line: start.line,
            column: start.column + 1,
            literal: text,
            reason,
        });
    }

    /// Notes `lit` if it is numeric, as itself.
    fn literal(&mut self, lit: &Lit, reason: &'static str) {
        if numeric(lit) {
            self.note(lit, whole_value(lit), None, reason);
        }
    }

    /// Reads the length of an array: a literal is refused as a length.
    fn length(&mut self, len: &Expr) {
        match len {
            Expr::Lit(ExprLit { lit, .. }) if numeric(lit) => {
                self.literal(lit, LITERAL_ARRAY_LENGTH);
            }
            other => self.visit_expr(other),
        }
    }

    /// Reads the index between brackets: a literal is structure; any other expression is read,
    /// a literal bound of a range with it, a length rather than an index (reglages.md,
    /// `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 59 (b)).
    fn index(&mut self, index: &Expr) {
        if literal_under(index).is_some() {
            return;
        }
        self.visit_expr(index);
    }

    /// Reads the arguments `args` of a call whose base of a conversion is at `radix`: a literal
    /// there is structure.
    fn arguments<'e>(&mut self, args: impl Iterator<Item = &'e Expr>, radix: Option<usize>) {
        for (place, argument) in args.enumerate() {
            if Some(place) == radix && literal_under(argument).is_some() {
                continue;
            }
            self.visit_expr(argument);
        }
    }

    /// Reads the item of a constant `item` with `read`.
    fn in_constant(&mut self, item: &ConstantItem<'_>, read: impl FnOnce(&mut Self)) {
        let former = self.constant;
        // A constant inside a justified one stays justified.
        if former != Constant::Fixed {
            let text = documentation(item.attrs);
            self.constant = if justifies(&text) {
                Constant::Fixed
            } else if let Some((kind, key)) = setting_constant(&text) {
                if seen_enough(kind, item.seen) {
                    self.read.setting_constants.push(SettingConstant {
                        kind,
                        key,
                        name: item.name.to_string(),
                        line: item.name.span().start().line,
                        within: self.within.clone(),
                        owner: self.owner.clone(),
                    });
                } else {
                    // Whatever it holds, what reads it cannot.
                    self.refuse_at(
                        item.name.span().start(),
                        item.name.to_string(),
                        SETTING_CONSTANT_NOT_PUBLIC,
                    );
                }
                Constant::Fixed
            } else {
                // One literal the list admits says nothing of what it is: the constant says it.
                // One the list does not admit is refused as any literal of the constant.
                if let Some((lit, value, minus)) = item.single
                    && self.admits(value)
                {
                    self.refuse(lit, minus, CONSTANT_WITHOUT_PHRASE);
                }
                Constant::Unjustified
            };
        }
        read(self);
        self.constant = former;
    }

    /// Reads the function `name` with `read`: what its body names is gathered when `bounds`
    /// asks for it, a function inside another one gathered apart.
    fn function(&mut self, name: &Ident, read: impl FnOnce(&mut Self)) {
        if !self.bounds {
            read(self);
            return;
        }
        self.functions.push(super::checks::FunctionNames {
            name: name.to_string(),
            ..super::checks::FunctionNames::default()
        });
        read(self);
        self.read.checks.functions.extend(self.functions.pop());
    }

    /// Reads the operand `operand` of an operation on bits: a literal written in bits is
    /// admitted there.
    fn bits_operand(&mut self, operand: &Expr) {
        if literal_under(operand).is_some_and(written_in_bits) {
            return;
        }
        self.visit_expr(operand);
    }

    /// Reads the body `body` of a rule of a `macro_rules!`: as statements, or as an expression;
    /// token by token when it reads as neither.
    fn macro_body(&mut self, body: TokenStream) {
        let body = unrolled(body);
        if let Ok(statements) = syn::Block::parse_within.parse2(body.clone()) {
            for statement in &statements {
                self.visit_stmt(statement);
            }
            return;
        }
        if let Ok(expr) = syn::parse2::<Expr>(body.clone()) {
            self.visit_expr(&expr);
            return;
        }
        self.tokens(body);
    }

    /// Reads every numeric literal of `tokens`, whatever its place: what does not read as Rust
    /// is never read as « nothing found ».
    fn tokens(&mut self, tokens: TokenStream) {
        // A minus alone just before a literal, and after no operand, is its sign: `-1` is
        // compared as `-1`; in `a - 1` and `n? - 1`, the minus subtracts. A name is an operand,
        // a keyword after which an expression starts is not.
        let mut minus: Option<LineColumn> = None;
        let mut after_operand = false;
        for token in tokens {
            let before = minus.take();
            match token {
                TokenTree::Group(group) => {
                    self.tokens(group.stream());
                    after_operand = true;
                }
                TokenTree::Literal(literal) => {
                    let lit = Lit::new(literal);
                    if numeric(&lit) {
                        let value = whole_value(&lit);
                        let value = if before.is_some() {
                            negated(value)
                        } else {
                            value
                        };
                        self.note(&lit, value, before, LITERAL_IN_EXPRESSION);
                    }
                    after_operand = true;
                }
                TokenTree::Ident(name) => {
                    after_operand = !EXPRESSION_KEYWORDS.iter().any(|keyword| name == keyword);
                }
                TokenTree::Punct(punct) => {
                    if punct.as_char() == '-' && punct.spacing() == Spacing::Alone && !after_operand
                    {
                        minus = Some(punct.span().start());
                    }
                    // `?` closes the operand it follows.
                    after_operand = punct.as_char() == '?';
                }
            }
        }
    }

    /// Lists the build setting the call `mac` of `build_setting!` declares, when its key and its
    /// variable, its first two `arguments`, are written as texts.
    fn build_setting(&mut self, mac: &Macro, arguments: &Punctuated<Expr, Token![,]>) {
        let text = |argument: Option<&Expr>| argument.and_then(text_of);
        let mut written = arguments.iter();
        if let (Some(key), Some(variable)) = (text(written.next()), text(written.next())) {
            self.read.build_settings.push(BuildSettingRead {
                key,
                variable,
                line: mac
                    .path
                    .segments
                    .last()
                    .map_or(0, |segment| segment.ident.span().start().line),
            });
        }
    }

    /// Reads the expressions a macro takes, when its arguments read as some, and the bodies of
    /// the rules of a `macro_rules!`.
    fn macro_arguments(&mut self, mac: &Macro) {
        if mac.path.is_ident(MACRO_RULES) {
            match rule_bodies(mac.tokens.clone()) {
                Some(bodies) => {
                    for body in bodies {
                        self.macro_body(body);
                    }
                }
                None => self.tokens(mac.tokens.clone()),
            }
            return;
        }
        let name = last_name(&mac.path).unwrap_or_default();
        if PATTERN_MACROS.contains(&name.as_str()) {
            match mac.parse_body_with(pattern_macro) {
                Ok((expressions, pattern)) => {
                    for expr in &expressions {
                        self.visit_expr(expr);
                    }
                    self.visit_pat(&pattern);
                }
                Err(_) => self.tokens(mac.tokens.clone()),
            }
            return;
        }
        if let Ok(arguments) = mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
        {
            if name == BUILD_SETTING_MACRO {
                self.build_setting(mac, &arguments);
            }
            for argument in &arguments {
                self.visit_expr(argument);
            }
            return;
        }
        let repeated = mac.parse_body_with(|input: syn::parse::ParseStream<'_>| {
            let value: Expr = input.parse()?;
            input.parse::<Token![;]>()?;
            let count: Expr = input.parse()?;
            Ok((value, count))
        });
        match repeated {
            Ok((value, count)) => {
                self.visit_expr(&value);
                self.length(&count);
            }
            // A syntax of its own (`json!`, `thread_local!`, `quote!`): never skipped.
            Err(_) => self.tokens(mac.tokens.clone()),
        }
    }
}

/// The expressions of a call of `matches!` or `assert_matches!`: the value, the guard of the
/// pattern when it has one, and what follows (a message); and the pattern, read as any pattern
/// is.
fn pattern_macro(input: syn::parse::ParseStream<'_>) -> syn::Result<(Vec<Expr>, Pat)> {
    let mut expressions = vec![input.parse::<Expr>()?];
    input.parse::<Token![,]>()?;
    let pattern = Pat::parse_multi_with_leading_vert(input)?;
    if input.peek(Token![if]) {
        input.parse::<Token![if]>()?;
        expressions.push(input.parse()?);
    }
    if input.parse::<Option<Token![,]>>()?.is_some() {
        expressions.extend(Punctuated::<Expr, Token![,]>::parse_terminated(input)?);
    }
    Ok((expressions, pattern))
}

/// The text of the numeric literal `lit` as written, its suffix with it.
fn written(lit: &Lit) -> String {
    match lit {
        Lit::Int(int) => int.token().to_string(),
        Lit::Float(float) => float.token().to_string(),
        _ => String::new(),
    }
}

impl<'ast> Visit<'ast> for Reader<'_> {
    // The attributes are declarations, never expressions: a range, a length, a default of a
    // setting, and the constant of a limit they name, are read by their own checks.
    fn visit_attribute(&mut self, _attr: &'ast Attribute) {}

    fn visit_item(&mut self, item: &'ast Item) {
        match item {
            Item::Mod(module) if test_only(&module.attrs) => {
                self.read
                    .test_modules
                    .extend(left_out_test_module(module, &self.within));
            }
            Item::Mod(module) if module.content.is_some() => {
                self.within.push(module.ident.unraw().to_string());
                visit::visit_item(self, item);
                self.within.pop();
            }
            // A constant and a static are read alike.
            Item::Const(ItemConst {
                attrs,
                vis,
                ident,
                ty,
                expr,
                ..
            })
            | Item::Static(ItemStatic {
                attrs,
                vis,
                ident,
                ty,
                expr,
                ..
            }) if !test_only(attrs) => {
                let described = ConstantItem {
                    attrs,
                    seen: seen(vis),
                    name: ident,
                    single: single_literal(ty, Some(expr)),
                };
                self.in_constant(&described, |reader| visit::visit_item(reader, item));
            }
            // The written numbers of the variants of an enumeration that is a format, a
            // standard or a structure: admitted as a constant is (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`,
            // point 31).
            Item::Enum(enumeration)
                if !test_only(&enumeration.attrs) && justified(&enumeration.attrs) =>
            {
                let former = std::mem::replace(&mut self.constant, Constant::Fixed);
                visit::visit_item(self, item);
                self.constant = former;
            }
            Item::Impl(block) if !test_only(&block.attrs) => {
                let former = self
                    .owner
                    .replace(type_name(&block.self_ty).unwrap_or_default());
                let former_impl = std::mem::replace(&mut self.trait_impl, block.trait_.is_some());
                visit::visit_item(self, item);
                self.trait_impl = former_impl;
                self.owner = former;
            }
            // The constants of a trait are named by the trait.
            Item::Trait(definition) if !test_only(&definition.attrs) => {
                let former = self.owner.replace(definition.ident.to_string());
                visit::visit_item(self, item);
                self.owner = former;
            }
            Item::Struct(definition) if self.bounds && !test_only(&definition.attrs) => {
                self.read
                    .checks
                    .sets
                    .extend(super::checks::set_check(definition));
                visit::visit_item(self, item);
            }
            Item::Fn(function) if !test_only(&function.attrs) => {
                self.function(&function.sig.ident, |reader| {
                    visit::visit_item(reader, item)
                });
            }
            _ if test_only(item_attrs(item)) => {}
            _ => visit::visit_item(self, item),
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        match item {
            ImplItem::Const(constant) if test_only(&constant.attrs) => {}
            ImplItem::Const(constant) => {
                // The constant of an implementation of a trait is as public as the trait: the
                // language refuses `pub` there.
                let described = ConstantItem {
                    attrs: &constant.attrs,
                    seen: if self.trait_impl {
                        Seen::Everywhere
                    } else {
                        seen(&constant.vis)
                    },
                    name: &constant.ident,
                    single: single_literal(&constant.ty, Some(&constant.expr)),
                };
                self.in_constant(&described, |reader| {
                    visit::visit_impl_item(reader, item);
                });
            }
            ImplItem::Fn(function) if test_only(&function.attrs) => {}
            ImplItem::Fn(function) => {
                self.function(&function.sig.ident, |reader| {
                    visit::visit_impl_item(reader, item);
                });
            }
            _ => visit::visit_impl_item(self, item),
        }
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        match item {
            TraitItem::Const(constant) if test_only(&constant.attrs) => {}
            TraitItem::Const(constant) => {
                // The constant of a trait is as public as its trait.
                let described = ConstantItem {
                    attrs: &constant.attrs,
                    seen: Seen::Everywhere,
                    name: &constant.ident,
                    single: single_literal(
                        &constant.ty,
                        constant.default.as_ref().map(|(_, init)| init),
                    ),
                };
                self.in_constant(&described, |reader| {
                    visit::visit_trait_item(reader, item);
                });
            }
            TraitItem::Fn(function) if test_only(&function.attrs) => {}
            TraitItem::Fn(function) => {
                self.function(&function.sig.ident, |reader| {
                    visit::visit_trait_item(reader, item);
                });
            }
            _ => visit::visit_trait_item(self, item),
        }
    }

    // A literal in a pattern is not in the position of an expression: none is refused there.
    // The constants a pattern names are gathered as those of an expression, the bounds of a
    // range with them (`0 | LEAST..=MOST`), a constant alone (`MOST =>`) too.
    fn visit_pat(&mut self, pat: &'ast Pat) {
        match pat {
            Pat::Lit(_) => {}
            Pat::Range(range) => {
                for bound in [&range.start, &range.end].into_iter().flatten() {
                    if let Expr::Path(path) = &**bound {
                        self.visit_expr_path(path);
                    }
                }
            }
            Pat::Ident(binding) if binding.subpat.is_none() => {
                if let Some(function) = self.functions.last_mut() {
                    let name = binding.ident.to_string();
                    if super::checks::constant_name(&name) {
                        function.constants.push(name);
                    }
                }
            }
            _ => visit::visit_pat(self, pat),
        }
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::Unary(unary) => match (&unary.op, &*unary.expr) {
                (UnOp::Neg(minus), Expr::Lit(ExprLit { lit, .. })) if numeric(lit) => {
                    let start = Some(minus.span.start());
                    self.note(lit, negated(whole_value(lit)), start, LITERAL_IN_EXPRESSION);
                }
                (UnOp::Not(_), operand) => self.bits_operand(operand),
                _ => visit::visit_expr(self, expr),
            },
            Expr::Binary(binary) if shifts(&binary.op) => {
                self.bits_operand(&binary.left);
                // The shift is a width: structure, in any base.
                if literal_under(&binary.right).is_none() {
                    self.visit_expr(&binary.right);
                }
            }
            Expr::Binary(binary) if masks(&binary.op) => {
                self.bits_operand(&binary.left);
                self.bits_operand(&binary.right);
            }
            Expr::Index(index) => {
                self.visit_expr(&index.expr);
                self.index(&index.index);
            }
            Expr::Call(call) => {
                let called = called_name(&call.func);
                let radix = called
                    .as_deref()
                    .and_then(|name| radix_place(RADIX_FUNCTIONS, name));
                if let Some(function) = self.functions.last_mut()
                    && let Some(called) = called
                {
                    function.calls.push(called);
                }
                self.visit_expr(&call.func);
                self.arguments(call.args.iter(), radix);
            }
            Expr::MethodCall(call) => {
                self.visit_expr(&call.receiver);
                // What is written between `::<…>`: a constant argument, a type and the length
                // of an array in it, as in the generic arguments of a path.
                if let Some(turbofish) = &call.turbofish {
                    self.visit_angle_bracketed_generic_arguments(turbofish);
                }
                let radix = radix_place(RADIX_METHODS, &call.method.to_string());
                self.arguments(call.args.iter(), radix);
            }
            Expr::Repeat(repeat) => {
                self.visit_expr(&repeat.expr);
                self.length(&repeat.len);
            }
            _ => visit::visit_expr(self, expr),
        }
    }

    fn visit_expr_lit(&mut self, expr: &'ast ExprLit) {
        self.literal(&expr.lit, LITERAL_IN_EXPRESSION);
    }

    fn visit_type_array(&mut self, array: &'ast TypeArray) {
        self.visit_type(&array.elem);
        self.length(&array.len);
    }

    fn visit_expr_path(&mut self, expr: &'ast syn::ExprPath) {
        if let Some(function) = self.functions.last_mut()
            && last_name(&expr.path).is_some_and(|name| super::checks::constant_name(&name))
        {
            let written: Vec<String> = expr
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();
            function.constants.push(written.join(super::PATH_SEPARATOR));
        }
        visit::visit_expr_path(self, expr);
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        self.macro_arguments(mac);
    }
}

/// The attributes of `item`, for the items whose code of tests is left out whole.
fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => &[],
    }
}
