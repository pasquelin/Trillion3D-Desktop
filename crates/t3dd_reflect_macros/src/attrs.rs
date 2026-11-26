//! The attributes `#[reflect(…)]` of a type, a field and a variant, read from the tokens,
//! and the documentation of each. A key read twice, a key out of its place and a value of
//! the wrong form are refused here, at the attribute.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::parse::ParseStream;
use syn::spanned::Spanned;
use syn::{Attribute, Expr, Lit, LitBool, LitFloat, LitInt, LitStr, Token};

use crate::pattern::{
    INTERVAL_CAPACITY_SETTING, PATTERN_INTERVAL_CAPACITY, PATTERN_PROGRAM_CAPACITY,
    PROGRAM_CAPACITY_SETTING, PatternError, pattern_is_supported,
};

/// The name of the attribute the derivation reads.
const ATTRIBUTE: &str = "reflect";

/// A bound of `range(a..=b)`, as written.
#[derive(Clone)]
pub(crate) enum Bound {
    /// An integer, its sign applied.
    Int(i128),
    /// A finite float, its sign applied.
    Float(f64),
    /// The path of a constant of a number type, a minus sign before it or not: checked at
    /// compile time, where its value is known (ecs.md amendment 19).
    Named { path: syn::Path, negative: bool },
}

/// A bound of `length(a..=b)`, as written: a whole number, or the path of a constant `u32`,
/// checked at compile time (ecs.md amendment 19).
#[derive(Clone)]
pub(crate) enum LengthBound {
    /// A whole number.
    Count(u32),
    /// The path of a constant.
    Named(syn::Path),
}

/// The forms of display of `editor(display = "…")`, and the word of each.
#[derive(Clone, Copy)]
pub(crate) enum Display {
    Color,
    Angle,
    Length,
    Slider,
    Hidden,
}

impl Display {
    /// Fixed (structure): every form, one per variant, with its word.
    const WORDS: [(&'static str, Display); 5] = [
        ("color", Self::Color),
        ("angle", Self::Angle),
        ("length", Self::Length),
        ("slider", Self::Slider),
        ("hidden", Self::Hidden),
    ];
}

/// Where the format of a time code comes from: `timecode(format = "…", drop_frame = …)`,
/// or `timecode(format_field = "…")`.
pub(crate) enum TimecodeSource {
    /// A fixed format: the rate `num / den`, the rule of dropped frame numbers, and where
    /// the format is written.
    Fixed {
        num: u32,
        den: u32,
        drop_frame: bool,
        at: Span,
    },
    /// The neighbor field that holds the format, by its stable name.
    Field(LitStr),
}

/// The attributes of the editor (`editor(…)`), all optional.
#[derive(Default)]
pub(crate) struct Editor {
    pub(crate) title: Option<LitStr>,
    pub(crate) category: Option<LitStr>,
    pub(crate) group: Option<LitStr>,
    pub(crate) order: Option<u32>,
    pub(crate) display: Option<Display>,
    pub(crate) multi_edit: Option<bool>,
}

/// What the attributes of a type say.
#[derive(Default)]
pub(crate) struct TypeAttrs {
    pub(crate) name: Option<LitStr>,
    pub(crate) version: Option<u32>,
    pub(crate) aliases: Vec<LitStr>,
    pub(crate) relation: bool,
    pub(crate) default: bool,
    /// The path of the reflection the expansion names (`crate = "…"`), when not
    /// `::t3dd_reflect`.
    pub(crate) crate_path: Option<syn::Path>,
    pub(crate) editor: Editor,
    pub(crate) doc: String,
}

/// Reads `= "…"`, a path to the reflection: a crate that re-exports it, `::my_crate::reflect`.
fn crate_path_value(meta: &ParseNestedMeta) -> syn::Result<syn::Path> {
    let text = text_value(meta)?;
    let refused = || {
        syn::Error::new(
            text.span(),
            "`crate` names the path the reflection is reached by, as `::t3dd_reflect` or \
             `::my_crate::reflect`: segments of identifiers joined by `::`, without generic \
             arguments; `crate`, `self` and `Self` only first, `super` only first, after a \
             first `self`, or after other `super`",
        )
    };
    // A path parsed has one segment at least; left to refuse are generic arguments and the
    // keywords of a path out of their place, which only the compiler would refuse, with its
    // own words, in the code written.
    let path: syn::Path = text.parse().map_err(|_| refused())?;
    let mut supers = true;
    for (at, segment) in path.segments.iter().enumerate() {
        let ident = &segment.ident;
        let first = at == 0 && path.leading_colon.is_none();
        let is_super = ident == "super";
        let out_of_place = if is_super {
            !supers || path.leading_colon.is_some()
        } else {
            (ident == "crate" || ident == "self" || ident == "Self") && !first
        };
        // A `super` may follow the `self` that starts a path, as Rust reads it.
        supers &= is_super || (first && ident == "self");
        if !segment.arguments.is_none() || out_of_place {
            return Err(refused());
        }
    }
    Ok(path)
}

/// The default of a field: an expression, or the `Default` of its type (`default` alone).
pub(crate) enum FieldDefault {
    Expr(Box<Expr>),
    OfType,
}

/// Where the text of a field comes from: `untrusted` (a document, a client, a player) or
/// `trusted` (the engine itself). One or the other, never both.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Trust {
    Untrusted,
    Trusted,
}

/// What the attributes of a field say.
#[derive(Default)]
pub(crate) struct FieldAttrs {
    pub(crate) rename: Option<LitStr>,
    pub(crate) aliases: Vec<LitStr>,
    pub(crate) skip: bool,
    pub(crate) default: Option<FieldDefault>,
    pub(crate) range: Option<(Bound, Bound)>,
    pub(crate) length: Option<(LengthBound, LengthBound)>,
    pub(crate) pattern: Option<LitStr>,
    pub(crate) unit: Option<LitStr>,
    pub(crate) color_space: Option<LitStr>,
    pub(crate) replicate: Option<bool>,
    pub(crate) saved: Option<bool>,
    pub(crate) read_only: bool,
    pub(crate) quantize: Option<LitStr>,
    pub(crate) text_key: bool,
    pub(crate) timecode: Option<TimecodeSource>,
    pub(crate) trust: Option<Trust>,
    pub(crate) path: bool,
    pub(crate) editor: Editor,
    pub(crate) doc: String,
    /// Where the first key that describes the field is written: none may stand beside
    /// `skip`, which takes `default` alone.
    described_at: Option<Span>,
}

/// What the attributes of a variant say.
#[derive(Default)]
pub(crate) struct VariantAttrs {
    pub(crate) rename: Option<LitStr>,
    pub(crate) aliases: Vec<LitStr>,
    pub(crate) editor: Editor,
    pub(crate) doc: String,
}

/// Sets `slot` once; a second time is refused.
fn set_once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta) -> syn::Result<()> {
    if slot.is_some() {
        return Err(meta.error("this key is given twice"));
    }
    *slot = Some(value);
    Ok(())
}

/// Sets a flag once; a second time is refused.
fn set_flag(flag: &mut bool, meta: &ParseNestedMeta) -> syn::Result<()> {
    if *flag {
        return Err(meta.error("this key is given twice"));
    }
    *flag = true;
    Ok(())
}

/// The documentation of an item: its `///` lines, each without the one space that follows
/// the slashes, joined by line feeds.
fn doc_of(attrs: &[Attribute]) -> String {
    let mut lines = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(pair) = &attr.meta
            && let Expr::Lit(syn::ExprLit {
                lit: Lit::Str(text),
                ..
            }) = &pair.value
        {
            let line = text.value();
            lines.push(match line.strip_prefix(' ') {
                Some(rest) => rest.to_owned(),
                None => line,
            });
        }
    }
    lines.join("\n")
}

/// Calls `read` on each key of each `#[reflect(…)]` of `attrs`.
fn each_key(
    attrs: &[Attribute],
    mut read: impl FnMut(ParseNestedMeta) -> syn::Result<()>,
) -> syn::Result<()> {
    for attr in attrs {
        if attr.path().is_ident(ATTRIBUTE) {
            attr.parse_nested_meta(&mut read)?;
        }
    }
    Ok(())
}

/// Reads `= "…"`.
fn text_value(meta: &ParseNestedMeta) -> syn::Result<LitStr> {
    meta.value()?.parse()
}

/// Reads `= true` or `= false`.
fn bool_value(meta: &ParseNestedMeta) -> syn::Result<bool> {
    Ok(meta.value()?.parse::<LitBool>()?.value)
}

/// Reads `= <integer>` that fits 32 bits.
fn u32_value(meta: &ParseNestedMeta) -> syn::Result<u32> {
    meta.value()?.parse::<LitInt>()?.base10_parse()
}

/// Reads `("…", "…")`, one name or more.
fn names_list(meta: &ParseNestedMeta) -> syn::Result<Vec<LitStr>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let names =
        content.parse_terminated(|input: ParseStream| input.parse::<LitStr>(), Token![,])?;
    if names.is_empty() {
        return Err(meta.error("give one former name at least"));
    }
    Ok(names.into_iter().collect())
}

/// Reads one bound: an integer, a float, or the path of a constant, a minus sign before it or
/// not.
fn bound(input: ParseStream) -> syn::Result<Bound> {
    let negative = input.parse::<Option<Token![-]>>()?.is_some();
    if !input.peek(LitFloat) && !input.peek(LitInt) {
        let path = input.call(syn::Path::parse_mod_style).map_err(|error| {
            syn::Error::new(
                error.span(),
                "a bound is a number, or the path of a constant of a number type",
            )
        })?;
        return Ok(Bound::Named { path, negative });
    }
    if input.peek(LitFloat) {
        let float: LitFloat = input.parse()?;
        let value: f64 = float.base10_parse()?;
        if !value.is_finite() {
            return Err(syn::Error::new(float.span(), "a bound is a finite number"));
        }
        return Ok(Bound::Float(if negative { -value } else { value }));
    }
    let int: LitInt = input.parse()?;
    let value: i128 = int.base10_parse()?;
    Ok(Bound::Int(if negative { -value } else { value }))
}

/// Reads `(a..=b)`, both bounds given.
fn range_value(meta: &ParseNestedMeta) -> syn::Result<(Bound, Bound)> {
    let content;
    syn::parenthesized!(content in meta.input);
    let min = bound(&content)?;
    content.parse::<Token![..=]>()?;
    let max = bound(&content)?;
    Ok((min, max))
}

/// Reads one bound of a length: a whole number, or the path of a constant `u32`.
fn length_bound(input: ParseStream) -> syn::Result<LengthBound> {
    if input.peek(LitInt) {
        return Ok(LengthBound::Count(input.parse::<LitInt>()?.base10_parse()?));
    }
    let path = input.call(syn::Path::parse_mod_style).map_err(|error| {
        syn::Error::new(
            error.span(),
            "a bound of a length is a whole number, or the path of a constant `u32`",
        )
    })?;
    Ok(LengthBound::Named(path))
}

/// Reads `(a..=b)` of lengths. Two numbers are checked here; a named bound at compile time.
fn length_value(meta: &ParseNestedMeta) -> syn::Result<(LengthBound, LengthBound)> {
    let content;
    syn::parenthesized!(content in meta.input);
    let min = length_bound(&content)?;
    content.parse::<Token![..=]>()?;
    let max = length_bound(&content)?;
    if let (LengthBound::Count(min), LengthBound::Count(max)) = (&min, &max)
        && min > max
    {
        return Err(meta.error("the least length is above the greatest"));
    }
    Ok((min, max))
}

/// Reads `= "…"` and checks the pattern against the subset the reflection checks.
fn pattern_value(meta: &ParseNestedMeta) -> syn::Result<LitStr> {
    let pattern = text_value(meta)?;
    match pattern_is_supported(&pattern.value()) {
        Ok(()) => Ok(pattern),
        Err(PatternError::Unsupported) => Err(syn::Error::new(
            pattern.span(),
            "this pattern is outside the subset the reflection checks: characters, `.`, classes, \
             `\\d` `\\w` `\\s` and their negations, escapes of the syntax, groups, `|`, `^`, `$` \
             and repetitions (ecs.reflect_pattern_unsupported)",
        )),
        Err(PatternError::TooComplex) => Err(syn::Error::new(
            pattern.span(),
            format!(
                "this pattern is too big for the checker once its repetitions are unrolled: \
                 this build holds {PATTERN_PROGRAM_CAPACITY} instructions (the build setting \
                 {program}, {program_variable}) and {PATTERN_INTERVAL_CAPACITY} intervals \
                 ({interval}, {interval_variable}), which a project may raise; a loop of more \
                 than {loop_most} instructions is refused whatever the room \
                 (ecs.reflect_pattern_too_complex)",
                program = PROGRAM_CAPACITY_SETTING.key,
                program_variable = PROGRAM_CAPACITY_SETTING.variable,
                interval = INTERVAL_CAPACITY_SETTING.key,
                interval_variable = INTERVAL_CAPACITY_SETTING.variable,
                loop_most = i16::MAX,
            ),
        )),
    }
}

/// Reads a rate, `120` or `24000/1001`: digits only, a fraction for a rate that is not
/// whole. Whether the format is valid is checked at compile time, by
/// `derive_support::checked_timecode_format`.
fn rate(text: &LitStr) -> syn::Result<(u32, u32)> {
    let value = text.value();
    let number = |part: &str| {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(syn::Error::new(
                text.span(),
                "a rate is `120` or a fraction `24000/1001`, in digits: a decimal is never \
                 guessed into a fraction",
            ));
        }
        part.parse::<u32>()
            .map_err(|_| syn::Error::new(text.span(), "a term of a rate fits 32 bits"))
    };
    match value.split_once('/') {
        Some((num, den)) => Ok((number(num)?, number(den)?)),
        None => Ok((number(&value)?, 1)),
    }
}

/// Reads `timecode(format = "…", drop_frame = …)` or `timecode(format_field = "…")`.
fn timecode_value(meta: &ParseNestedMeta) -> syn::Result<TimecodeSource> {
    let mut format = None;
    let mut drop_frame = None;
    let mut format_field = None;
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("format") {
            set_once(&mut format, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("drop_frame") {
            set_once(&mut drop_frame, bool_value(&inner)?, &inner)
        } else if inner.path.is_ident("format_field") {
            set_once(&mut format_field, text_value(&inner)?, &inner)
        } else {
            Err(inner.error("a time code takes `format` and `drop_frame`, or `format_field`"))
        }
    })?;
    match (format, format_field) {
        (Some(format), None) => {
            let (num, den) = rate(&format)?;
            Ok(TimecodeSource::Fixed {
                num,
                den,
                drop_frame: drop_frame.unwrap_or(false),
                at: format.span(),
            })
        }
        (None, Some(field)) if drop_frame.is_none() => Ok(TimecodeSource::Field(field)),
        (None, Some(_)) => Err(meta.error(
            "`drop_frame` belongs to a fixed format; the field named by `format_field` holds \
             its own",
        )),
        _ => Err(meta.error(
            "say where the format of the time code comes from: `format = \"…\"` or \
             `format_field = \"…\"`, one of them",
        )),
    }
}

/// Which keys of `editor(…)` a place takes.
#[derive(Clone, Copy)]
enum EditorPlace {
    Type,
    Field,
    Variant,
}

/// Reads `editor(…)` into `editor`.
fn editor_value(
    meta: &ParseNestedMeta,
    editor: &mut Editor,
    place: EditorPlace,
) -> syn::Result<()> {
    meta.parse_nested_meta(|inner| {
        let field_only = matches!(place, EditorPlace::Field);
        let not_variant = !matches!(place, EditorPlace::Variant);
        if inner.path.is_ident("title") {
            set_once(&mut editor.title, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("category") && not_variant {
            set_once(&mut editor.category, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("display") && not_variant {
            let word = text_value(&inner)?;
            let display = Display::WORDS
                .iter()
                .find(|(text, _)| *text == word.value())
                .map(|(_, display)| *display)
                .ok_or_else(|| {
                    syn::Error::new(
                        word.span(),
                        "a display is `color`, `angle`, `length`, `slider` or `hidden`",
                    )
                })?;
            set_once(&mut editor.display, display, &inner)
        } else if inner.path.is_ident("hidden") && not_variant {
            set_once(&mut editor.display, Display::Hidden, &inner)
        } else if inner.path.is_ident("group") && field_only {
            set_once(&mut editor.group, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("order") && field_only {
            set_once(&mut editor.order, u32_value(&inner)?, &inner)
        } else if inner.path.is_ident("multi_edit") && field_only {
            set_once(&mut editor.multi_edit, bool_value(&inner)?, &inner)
        } else {
            Err(inner.error(match place {
                EditorPlace::Type => {
                    "the editor of a type takes `title`, `category`, `display` and `hidden`"
                }
                EditorPlace::Field => {
                    "the editor of a field takes `title`, `category`, `group`, `order`, `display`, \
                     `hidden` and `multi_edit`"
                }
                EditorPlace::Variant => "the editor of a variant takes `title`",
            }))
        }
    })
}

impl TypeAttrs {
    /// Reads the attributes of a type.
    pub(crate) fn read(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut read = Self {
            doc: doc_of(attrs),
            ..Self::default()
        };
        each_key(attrs, |meta| {
            if meta.path.is_ident("name") {
                set_once(&mut read.name, text_value(&meta)?, &meta)
            } else if meta.path.is_ident("version") {
                set_once(&mut read.version, u32_value(&meta)?, &meta)
            } else if meta.path.is_ident("alias") {
                read.aliases.extend(names_list(&meta)?);
                Ok(())
            } else if meta.path.is_ident("relation") {
                set_flag(&mut read.relation, &meta)
            } else if meta.path.is_ident("default") {
                set_flag(&mut read.default, &meta)
            } else if meta.path.is_ident("crate") {
                set_once(&mut read.crate_path, crate_path_value(&meta)?, &meta)
            } else if meta.path.is_ident("editor") {
                editor_value(&meta, &mut read.editor, EditorPlace::Type)
            } else {
                Err(meta.error(
                    "a type takes `name`, `version`, `alias`, `relation`, `default`, `crate` and \
                     `editor`",
                ))
            }
        })?;
        Ok(read)
    }
}

impl FieldAttrs {
    /// Reads the attributes of a field.
    pub(crate) fn read(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut read = Self {
            doc: doc_of(attrs),
            ..Self::default()
        };
        each_key(attrs, |meta| read.key(&meta))?;
        if read.skip
            && let Some(at) = read.described_at
        {
            return Err(syn::Error::new(
                at,
                "a skipped field is not described: beside `skip`, only `default`",
            ));
        }
        Ok(read)
    }

    /// Reads one key.
    fn key(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let path = &meta.path;
        if self.described_at.is_none() && !path.is_ident("skip") && !path.is_ident("default") {
            self.described_at = Some(path.span());
        }
        if path.is_ident("rename") {
            set_once(&mut self.rename, text_value(meta)?, meta)
        } else if path.is_ident("alias") {
            self.aliases.extend(names_list(meta)?);
            Ok(())
        } else if path.is_ident("skip") {
            set_flag(&mut self.skip, meta)
        } else if path.is_ident("default") {
            let default = if meta.input.peek(Token![=]) {
                FieldDefault::Expr(Box::new(meta.value()?.parse()?))
            } else {
                FieldDefault::OfType
            };
            set_once(&mut self.default, default, meta)
        } else if path.is_ident("range") {
            set_once(&mut self.range, range_value(meta)?, meta)
        } else if path.is_ident("length") {
            set_once(&mut self.length, length_value(meta)?, meta)
        } else if path.is_ident("pattern") {
            set_once(&mut self.pattern, pattern_value(meta)?, meta)
        } else if path.is_ident("unit") {
            set_once(&mut self.unit, text_value(meta)?, meta)
        } else if path.is_ident("color_space") {
            set_once(&mut self.color_space, text_value(meta)?, meta)
        } else if path.is_ident("replicate") {
            set_once(&mut self.replicate, bool_value(meta)?, meta)
        } else if path.is_ident("saved") {
            set_once(&mut self.saved, bool_value(meta)?, meta)
        } else if path.is_ident("read_only") {
            set_flag(&mut self.read_only, meta)
        } else if path.is_ident("quantize") {
            set_once(&mut self.quantize, text_value(meta)?, meta)
        } else if path.is_ident("text_key") {
            set_flag(&mut self.text_key, meta)
        } else if path.is_ident("timecode") {
            set_once(&mut self.timecode, timecode_value(meta)?, meta)
        } else if path.is_ident("untrusted") {
            self.set_trust(Trust::Untrusted, meta)
        } else if path.is_ident("trusted") {
            self.set_trust(Trust::Trusted, meta)
        } else if path.is_ident("path") {
            set_flag(&mut self.path, meta)
        } else if path.is_ident("editor") {
            editor_value(meta, &mut self.editor, EditorPlace::Field)
        } else {
            Err(meta.error(
                "a field takes `rename`, `alias`, `skip`, `default`, `range`, `length`, `pattern`, \
                 `unit`, `color_space`, `replicate`, `saved`, `read_only`, `quantize`, \
                 `text_key`, `timecode`, `untrusted`, `trusted`, `path` and `editor`",
            ))
        }
    }

    /// Sets where the text of the field comes from, once: the same key twice, or both, is
    /// refused.
    fn set_trust(&mut self, trust: Trust, meta: &ParseNestedMeta) -> syn::Result<()> {
        match self.trust {
            None => {
                self.trust = Some(trust);
                Ok(())
            }
            Some(given) if given == trust => Err(meta.error("this key is given twice")),
            Some(_) => Err(meta.error(
                "a text comes from a document, a client or a player (`untrusted`), or from the \
                 engine itself (`trusted`), not both: keep `untrusted` when any part of it can \
                 come from outside the engine",
            )),
        }
    }
}

impl VariantAttrs {
    /// Reads the attributes of a variant.
    pub(crate) fn read(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut read = Self {
            doc: doc_of(attrs),
            ..Self::default()
        };
        each_key(attrs, |meta| {
            if meta.path.is_ident("rename") {
                set_once(&mut read.rename, text_value(&meta)?, &meta)
            } else if meta.path.is_ident("alias") {
                read.aliases.extend(names_list(&meta)?);
                Ok(())
            } else if meta.path.is_ident("editor") {
                editor_value(&meta, &mut read.editor, EditorPlace::Variant)
            } else {
                Err(meta.error("a variant takes `rename`, `alias` and `editor`"))
            }
        })?;
        Ok(read)
    }
}
