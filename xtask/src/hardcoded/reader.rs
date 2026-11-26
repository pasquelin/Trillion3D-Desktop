//! The reading of one file of Rust: every numeric literal in the position of an expression that
//! the rule of the hard-coded values refuses (docs/design/reglages.md §3.15), and the modules
//! of tests the file declares in other files, which the check leaves out.
//!
//! What is admitted, in the order of §3.15: the attributes (a declaration of a setting, of a
//! range, of a length), never read; the initializer of a `const` or a `static` whose
//! documentation starts with `Fixed (<kind>):`, one of the four kinds of rule n°4, and a
//! reason; the literals of the list admitted (the setting `dev.hardcoded.allowed_literals`);
//! a literal written in binary or in hexadecimal that is an operand of an operation on bits;
//! the code of tests (`#[cfg(test)]`, `#[test]`).
//!
//! What this reading adds where the rule is silent: a literal in a pattern (`3 =>`, `0..=9`)
//! is not in the position of an expression, and is not read; `-n` is read as the value `-n`;
//! a float literal whose value is a whole number of the list (`0.0`, `1.0`) is admitted as
//! that number; the justification of a constant covers its whole item, the length of an
//! array in its type with it; the arguments of a macro are read when they read as
//! expressions separated by commas (`assert!`, `format!`, `vec!`), or as `vec!`'s
//! `[value; count]`, or, for `matches!`, its first argument; any other macro is not read.

use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{
    Attribute, BinOp, Expr, ExprLit, ImplItem, Item, Lit, Macro, Meta, Pat, Token, TraitItem,
    TypeArray, UnOp,
};

/// A literal in the position of an expression, not admitted.
pub const LITERAL_IN_EXPRESSION: &str = "literal-in-expression";

/// The length of an array written as a literal, in a type or in `[value; length]`.
pub const LITERAL_ARRAY_LENGTH: &str = "literal-array-length";

/// A literal in the initializer of a `const` or a `static` whose documentation does not start
/// with `Fixed (<kind>):`, one of the four kinds, and a reason.
pub const FIXED_CONSTANT_WITHOUT_KIND: &str = "fixed-constant-without-kind";

/// Every reason of a refusal, the stable identifiers of the check: each has its case in the
/// samples.
#[cfg(test)]
pub const REASONS: [&str; 3] = [
    LITERAL_IN_EXPRESSION,
    LITERAL_ARRAY_LENGTH,
    FIXED_CONSTANT_WITHOUT_KIND,
];

/// The kinds of a constant that rule n°4 keeps a constant (docs/regles/10-tout-reglable.md,
/// « Ce qui reste une constante »): a mathematical or physical constant, the identifier or the
/// version of a format, a value a standard, an interface or the hardware imposes, an invariant
/// of structure.
pub const FIXED_KINDS: [&str; 4] = ["math", "format", "standard", "structure"];

/// What starts the documentation of a constant kept a constant, before its kind.
const FIXED_OPENING: &str = "Fixed (";

/// What closes the kind, before the reason.
const FIXED_CLOSING: &str = "):";

/// The macros whose first argument alone is an expression: the second is a pattern.
const PATTERN_MACROS: [&str; 2] = ["matches", "assert_matches"];

/// One literal refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The line, from 1.
    pub line: usize,
    /// The column, from 1, in characters.
    pub column: usize,
    /// The literal as written, its sign with it.
    pub literal: String,
    /// The reason: [`LITERAL_IN_EXPRESSION`], [`LITERAL_ARRAY_LENGTH`] or
    /// [`FIXED_CONSTANT_WITHOUT_KIND`].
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

/// What a file holds for the check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    /// The literals refused, in their order in the file.
    pub refused: Vec<Refused>,
    /// The modules of tests declared in other files.
    pub test_modules: Vec<TestModule>,
}

/// Reads the tree `file` against the list admitted `allowed`.
pub fn read(file: &syn::File, allowed: &[i64]) -> Read {
    let mut reader = Reader {
        allowed,
        constant: Constant::Outside,
        within: Vec::new(),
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
    /// In a constant kept a constant, of a kind and with a reason: every literal is admitted.
    Fixed,
    /// In a constant whose documentation does not justify it.
    Unjustified,
}

/// The visitor of one file.
struct Reader<'a> {
    allowed: &'a [i64],
    constant: Constant,
    within: Vec<String>,
    read: Read,
}

/// The value of a numeric literal, as the list admitted compares it: an integer, a float whose
/// value is a whole number within the integers of 32 bits, or none (a float with a fraction or
/// past them, an integer past 128 bits).
fn whole_value(lit: &Lit) -> Option<i128> {
    match lit {
        Lit::Int(int) => int.base10_parse::<i128>().ok(),
        Lit::Float(float) => {
            let value = float.base10_parse::<f64>().ok()?;
            // Only a whole value within the reach of an integer of the list is compared; the
            // conversion is then exact.
            (value.trunc() == value && value.abs() <= f64::from(u32::MAX)).then_some(value as i128)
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

/// Whether `op` operates on bits.
fn on_bits(op: &BinOp) -> bool {
    matches!(
        op,
        BinOp::BitAnd(_)
            | BinOp::BitOr(_)
            | BinOp::BitXor(_)
            | BinOp::Shl(_)
            | BinOp::Shr(_)
            | BinOp::BitAndAssign(_)
            | BinOp::BitOrAssign(_)
            | BinOp::BitXorAssign(_)
            | BinOp::ShlAssign(_)
            | BinOp::ShrAssign(_)
    )
}

/// Whether the configuration `meta` holds only in a build of tests: `test`, or `all(…)` with
/// one such element.
fn requires_test(meta: &Meta) -> bool {
    match meta {
        Meta::Path(path) => path.is_ident("test"),
        Meta::List(list) if list.path.is_ident("all") => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|inner| inner.iter().any(requires_test)),
        Meta::List(list) if list.path.is_ident("any") => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|inner| !inner.is_empty() && inner.iter().all(requires_test)),
        _ => false,
    }
}

/// Whether `attrs` make their item code of tests: `#[test]`, or a `cfg` that holds only in a
/// build of tests.
fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test")
            || (attr.path().is_ident("cfg")
                && attr
                    .parse_args::<Meta>()
                    .is_ok_and(|meta| requires_test(&meta)))
    })
}

/// The text of the documentation of `attrs`, its lines joined.
fn documentation(attrs: &[Attribute]) -> String {
    let mut text = String::new();
    for attr in attrs {
        if let Meta::NameValue(pair) = &attr.meta
            && pair.path.is_ident("doc")
            && let Expr::Lit(ExprLit {
                lit: Lit::Str(line),
                ..
            }) = &pair.value
        {
            text.push_str(&line.value());
            text.push('\n');
        }
    }
    text
}

/// Whether the documentation of `attrs` keeps its constant a constant: it starts with
/// `Fixed (<kind>):`, one of [`FIXED_KINDS`], followed by a reason.
pub fn justified(attrs: &[Attribute]) -> bool {
    let text = documentation(attrs);
    let Some(rest) = text.trim_start().strip_prefix(FIXED_OPENING) else {
        return false;
    };
    let Some((kind, reason)) = rest.split_once(FIXED_CLOSING) else {
        return false;
    };
    FIXED_KINDS.contains(&kind) && !reason.trim().is_empty()
}

/// The value `-n` of a literal of value `n`, for a negation.
fn negated(value: Option<i128>) -> Option<i128> {
    value.and_then(i128::checked_neg)
}

/// The path of the attribute `#[path = "…"]` among `attrs`.
fn path_attribute(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        Meta::NameValue(pair) if pair.path.is_ident("path") => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(path),
                ..
            }) => Some(path.value()),
            _ => None,
        },
        _ => None,
    })
}

impl Reader<'_> {
    /// Notes the literal `lit`, of value `value` and written `text`, in the position `reason`
    /// says, unless the list admits it or a justified constant holds it.
    fn note(&mut self, lit: &Lit, value: Option<i128>, text: String, reason: &'static str) {
        let admitted = value.is_some_and(|value| {
            self.allowed
                .iter()
                .any(|allowed| i128::from(*allowed) == value)
        });
        let reason = match self.constant {
            _ if admitted => return,
            Constant::Fixed => return,
            Constant::Unjustified => FIXED_CONSTANT_WITHOUT_KIND,
            Constant::Outside => reason,
        };
        let start = lit.span().start();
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
            self.note(lit, whole_value(lit), written(lit), reason);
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

    /// Reads the item of a constant, documented by `attrs`, with `read`.
    fn in_constant(&mut self, attrs: &[Attribute], read: impl FnOnce(&mut Self)) {
        let former = self.constant;
        // A constant inside a justified one stays justified.
        if former != Constant::Fixed {
            self.constant = if justified(attrs) {
                Constant::Fixed
            } else {
                Constant::Unjustified
            };
        }
        read(self);
        self.constant = former;
    }

    /// Reads the operand `operand` of an operation on bits: a literal written in bits is
    /// admitted there.
    fn bits_operand(&mut self, operand: &Expr) {
        if literal_under(operand).is_some_and(written_in_bits) {
            return;
        }
        self.visit_expr(operand);
    }

    /// Reads the expressions a macro takes, when its arguments read as some.
    fn macro_arguments(&mut self, mac: &Macro) {
        let name = mac
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string())
            .unwrap_or_default();
        if PATTERN_MACROS.contains(&name.as_str()) {
            let first = mac.parse_body_with(|input: syn::parse::ParseStream<'_>| {
                let expr: Expr = input.parse()?;
                // The pattern and its guard that follow are not expressions.
                input.parse::<proc_macro2::TokenStream>()?;
                Ok(expr)
            });
            if let Ok(expr) = first {
                self.visit_expr(&expr);
            }
            return;
        }
        if let Ok(arguments) = mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
        {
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
        if let Ok((value, count)) = repeated {
            self.visit_expr(&value);
            self.visit_expr(&count);
        }
    }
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
    // setting are read by their own checks.
    fn visit_attribute(&mut self, _attr: &'ast Attribute) {}

    fn visit_item(&mut self, item: &'ast Item) {
        match item {
            Item::Mod(module) if test_only(&module.attrs) => {
                if module.content.is_none() {
                    self.read.test_modules.push(TestModule {
                        within: self.within.clone(),
                        name: module.ident.to_string(),
                        path: path_attribute(&module.attrs),
                    });
                }
            }
            Item::Mod(module) if module.content.is_some() => {
                self.within.push(module.ident.to_string());
                visit::visit_item(self, item);
                self.within.pop();
            }
            Item::Const(constant) if !test_only(&constant.attrs) => {
                self.in_constant(&constant.attrs, |reader| visit::visit_item(reader, item));
            }
            Item::Static(constant) if !test_only(&constant.attrs) => {
                self.in_constant(&constant.attrs, |reader| visit::visit_item(reader, item));
            }
            _ if test_only(item_attrs(item)) => {}
            _ => visit::visit_item(self, item),
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        match item {
            ImplItem::Const(constant) if test_only(&constant.attrs) => {}
            ImplItem::Const(constant) => {
                self.in_constant(&constant.attrs, |reader| {
                    visit::visit_impl_item(reader, item);
                });
            }
            ImplItem::Fn(function) if test_only(&function.attrs) => {}
            _ => visit::visit_impl_item(self, item),
        }
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        match item {
            TraitItem::Const(constant) if test_only(&constant.attrs) => {}
            TraitItem::Const(constant) => {
                self.in_constant(&constant.attrs, |reader| {
                    visit::visit_trait_item(reader, item);
                });
            }
            TraitItem::Fn(function) if test_only(&function.attrs) => {}
            _ => visit::visit_trait_item(self, item),
        }
    }

    // A literal in a pattern is not in the position of an expression.
    fn visit_pat(&mut self, pat: &'ast Pat) {
        if !matches!(pat, Pat::Lit(_) | Pat::Range(_)) {
            visit::visit_pat(self, pat);
        }
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => match &*unary.expr {
                Expr::Lit(ExprLit { lit, .. }) if numeric(lit) => {
                    let text = format!("-{}", written(lit));
                    self.note(lit, negated(whole_value(lit)), text, LITERAL_IN_EXPRESSION);
                }
                _ => visit::visit_expr(self, expr),
            },
            Expr::Unary(unary) if matches!(unary.op, UnOp::Not(_)) => {
                self.bits_operand(&unary.expr);
            }
            Expr::Binary(binary) if on_bits(&binary.op) => {
                self.bits_operand(&binary.left);
                self.bits_operand(&binary.right);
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
