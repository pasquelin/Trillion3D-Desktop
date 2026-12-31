//! The maths of the platform refused in the body of a system `predicted` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md
//! §3.21, T-CPU-13, T-ECS-6): the transcendental functions of the floats of the standard
//! library, and the fused multiply-add, may differ in their last bit from one machine to the
//! next, so a system that two machines replay calls only the maths of `t3dd_math`. The list
//! is closed: each name, called as a method (`x.sin()`, whatever its receiver, whose type is not
//! seen: the message says both cases) or through the type of a float (`f64::sin(x)`, and
//! `<f64>::sin(x)`), is refused with the path to take instead; a call written by the path of
//! another type, or through a trait (`<f64 as Trait>::sin`), passes. The body
//! is read token by token, the macros it calls with it; a function it calls, a call through a
//! trait, a float between parentheses (`<(f64)>::sin(x)`) and a float given to a `macro_rules!`
//! as a type (`<$t>::sin(x)`, with `$t:ty`) are not seen: the test of the fingerprints between
//! architectures is the guarantee.

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};
use quote::ToTokens;
use syn::Block;

/// Fixed (standard): the functions of the floats of the standard library whose last bit is not
/// fixed from one machine to the next, and what a system `predicted` writes instead.
const REFUSED: &[(&str, &str)] = &[
    ("sin", "`t3dd_math::transcendental::sin`, or `sin_f32`"),
    ("cos", "`t3dd_math::transcendental::cos`, or `cos_f32`"),
    (
        "sin_cos",
        "`t3dd_math::transcendental::sin_cos`, or `sin_cos_f32`",
    ),
    ("tan", "`t3dd_math::transcendental::tan`, or `tan_f32`"),
    ("asin", "`t3dd_math::transcendental::asin`, or `asin_f32`"),
    ("acos", "`t3dd_math::transcendental::acos`, or `acos_f32`"),
    ("atan", "`t3dd_math::transcendental::atan`, or `atan_f32`"),
    (
        "atan2",
        "`t3dd_math::transcendental::atan2`, or `atan2_f32`",
    ),
    ("exp", "`t3dd_math::transcendental::exp`, or `exp_f32`"),
    ("ln", "`t3dd_math::transcendental::ln`, or `ln_f32`"),
    ("powf", "`t3dd_math::transcendental::pow`, or `pow_f32`"),
    (
        "mul_add",
        "`a * b + c`, written out: no multiply-add fused by the choice of the machine",
    ),
    (
        "powi",
        "`t3dd_math::transcendental::pow`, or `pow_f32`, or the products written out",
    ),
    ("exp2", "`t3dd_math::transcendental::exp` of `x * LN_2`"),
    ("exp_m1", "`t3dd_math::transcendental::exp`, minus one"),
    ("ln_1p", "`t3dd_math::transcendental::ln` of one plus `x`"),
    (
        "log",
        "`t3dd_math::transcendental::ln`, divided by the `ln` of the base",
    ),
    ("log2", "`t3dd_math::transcendental::ln`, divided by `LN_2`"),
    (
        "log10",
        "`t3dd_math::transcendental::ln`, divided by `LN_10`",
    ),
    (
        "cbrt",
        "`t3dd_math::transcendental::pow` of one third for `x >= 0`, and the negative of `pow(-x, 1/3)` for a negative `x`",
    ),
    (
        "hypot",
        "`(x * x + y * y).sqrt()`, a root rounded the same everywhere, `x` and `y` first divided by the larger of the two (then multiplied back) when they can be large",
    ),
    (
        "sinh",
        "`t3dd_math::transcendental::exp`, as its definition writes it",
    ),
    (
        "cosh",
        "`t3dd_math::transcendental::exp`, as its definition writes it",
    ),
    (
        "tanh",
        "`t3dd_math::transcendental::exp`, as its definition writes it",
    ),
    (
        "asinh",
        "`t3dd_math::transcendental::ln`, as its definition writes it",
    ),
    (
        "acosh",
        "`t3dd_math::transcendental::ln`, as its definition writes it",
    ),
    (
        "atanh",
        "`t3dd_math::transcendental::ln`, as its definition writes it",
    ),
];

/// Fixed (standard): the types of floats of the language, a call can go through:
/// `f64::sin(x)`.
const FLOATS: &[&str] = &["f32", "f64"];

/// What a system `predicted` writes instead of `name`, when the list refuses it.
fn refused(name: &str) -> Option<&'static str> {
    REFUSED
        .iter()
        .find(|(refused, _)| *refused == name)
        .map(|(_, instead)| *instead)
}

/// Refuses the first call of the maths of the platform in `body`, at its name, with the path
/// to take instead.
pub(crate) fn refuse_in(body: &Block) -> syn::Result<()> {
    walk(body.to_token_stream())
}

/// Walks `tokens`, and the groups in them.
fn walk(tokens: TokenStream) -> syn::Result<()> {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    for (at, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Group(group) => walk(group.stream())?,
            TokenTree::Ident(ident) => {
                let Some(instead) = refused(&ident.to_string()) else {
                    continue;
                };
                let (before, from) = trees.split_at(at);
                // By the path of a float, the call is the maths of the platform; by a method,
                // the type of its receiver is not seen: both cases are said.
                let said = if let Some(float) = float_path(before) {
                    format!("`{float}::{ident}` is the maths of the platform; write {instead}")
                } else if is_method_call(before, from) {
                    format!(
                        "`.{ident}(…)` is the maths of the platform if its receiver is a float: \
                         write {instead}; if the receiver is not a float, write the call by the \
                         path of its type (`Type::{ident}(&receiver, …)`)"
                    )
                } else {
                    continue;
                };
                return Err(syn::Error::new(
                    ident.span(),
                    format!(
                        "a system `predicted` calls only the maths of `t3dd_math`, the same bits \
                         on every machine: {said}"
                    ),
                ));
            }
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
    Ok(())
}

/// Whether the name that starts `from`, after `before`, is a call of a method: `.name(`.
fn is_method_call(before: &[TokenTree], from: &[TokenTree]) -> bool {
    let dot = matches!(before, [.., TokenTree::Punct(punct)] if punct.as_char() == '.');
    let called = matches!(
        from,
        [_, TokenTree::Group(group), ..] if group.delimiter() == Delimiter::Parenthesis
    );
    dot && called
}

/// What comes before the path separator, `::`, that ends `tokens`, if they end with one.
fn before_separator(tokens: &[TokenTree]) -> Option<&[TokenTree]> {
    let [rest @ .., TokenTree::Punct(first), TokenTree::Punct(second)] = tokens else {
        return None;
    };
    let separator =
        first.as_char() == ':' && first.spacing() == Spacing::Joint && second.as_char() == ':';
    separator.then_some(rest)
}

/// The type of a float a name after `before` follows, with a path separator: `f64` for
/// `f64::name`, for `<f64>::name` (the type itself between angle brackets, not a trait) and
/// for `<core::primitive::f64>::name`, wherever it is written (`006-systemes-ressources-et-couts.md` precision 24 point 42 (a));
/// never for the parameter of a generic type, `Type::<f64>::name`, whose function is the
/// generic type's.
fn float_path(before: &[TokenTree]) -> Option<&'static str> {
    let float = match before_separator(before)? {
        [head @ .., TokenTree::Punct(close)] if close.as_char() == '>' => {
            // The path between the angle brackets: segments and separators only, no `as`.
            let open = head.iter().rposition(|tree| {
                !matches!(tree, TokenTree::Ident(ident) if ident != "as")
                    && !matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ':')
            })?;
            let (outside, inside) = head.split_at(open);
            let [TokenTree::Punct(angle), path @ ..] = inside else {
                return None;
            };
            // `Type::<f64>::name` alone is a generic type: `::` glued before the brackets.
            if angle.as_char() != '<' || before_separator(outside).is_some() {
                return None;
            }
            let [.., TokenTree::Ident(float)] = path else {
                return None;
            };
            float
        }
        [.., TokenTree::Ident(float)] => float,
        _ => return None,
    };
    FLOATS.iter().copied().find(|name| float == name)
}
