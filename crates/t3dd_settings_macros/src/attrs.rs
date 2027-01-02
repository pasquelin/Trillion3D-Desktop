//! The attributes `#[settings(…)]` of a set and `#[setting(…)]` of a setting, read from the
//! tokens; and what the derivation reads of `#[reflect(…)]` on a field: its name, and the two
//! keys a setting may not take there (`skip`, `default`). A key read twice, a key out of its
//! place and a value of the wrong form are refused here, at the attribute.

use proc_macro2::{Span, TokenTree};
use syn::meta::ParseNestedMeta;
use syn::parse::discouraged::Speculative;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Attribute, Expr, Ident, LitStr, Path, Token, token};
use t3dd_macro_support::{
    GIVEN_TWICE, TextOrPath, Words, attributes_named, doc_line, flag_at, known_word, pass_over,
    set_once, text_value, word_named, word_of, word_value,
};

/// The attribute of a set.
const SET_ATTRIBUTE: &str = "settings";
/// The attribute of a setting.
const SETTING_ATTRIBUTE: &str = "setting";
/// The attribute of the reflection, read for the name of a field only.
const REFLECT_ATTRIBUTE: &str = "reflect";

/// `group = none` or `group = "name"`.
pub(crate) enum GroupAttr {
    /// No group of render levels touches the setting.
    None,
    /// The group of this name.
    Named(LitStr),
}

/// What the attributes of a set say.
#[derive(Default)]
pub(crate) struct SetAttrs {
    pub(crate) domain: Option<LitStr>,
    pub(crate) group: Option<GroupAttr>,
    pub(crate) check: Option<Path>,
    pub(crate) outweighs: Option<Path>,
}

/// How the default of a setting is made.
pub(crate) enum DefaultAttr {
    /// A value in Rust: `default = 4`.
    Value(Box<Expr>),
    /// `by_host(development = …, shipped = …)`.
    ByHost {
        development: Box<Expr>,
        shipped: Box<Expr>,
    },
    /// `derived(rule, reads = ["fact", Set::SETTING_NAME])`.
    Derived { rule: Path, reads: Vec<TextOrPath> },
}

/// Reads one read of a derived default: a name or a family written (`task.rule.*`), or the path
/// of the constant that holds a name, so that a name declared elsewhere is not written again
/// (`t3dd_settings::fact_names::CPU_LEVELS`, `TaskSettings::FRAME_WORKERS_NAME`).
fn read_attr(input: ParseStream) -> syn::Result<TextOrPath> {
    if input.peek(LitStr) {
        return input.parse().map(TextOrPath::Text);
    }
    let path: Path = input.parse()?;
    // The declaration is written outside the impl of the set: `Self` names nothing there.
    if path
        .segments
        .first()
        .is_some_and(|first| first.ident == "Self")
    {
        return Err(syn::Error::new_spanned(
            &path,
            "a read cannot be named through `Self`, which the declaration does not see: \
             write `TypeName::FIELD_NAME`",
        ));
    }
    Ok(TextOrPath::Declared(path))
}

/// Where a default comes from: the prefix of `origin = "…: …"`.
#[derive(Clone, Copy)]
pub(crate) enum OriginKind {
    Measure,
    Trillion3d,
    Standard,
    Fact,
    Reasoning,
    ToMeasure,
}

impl OriginKind {
    /// Every prefix, with its kind.
    pub(crate) const WORDS: Words<Self> = &[
        ("measure", Self::Measure),
        ("trillion3d", Self::Trillion3d),
        ("standard", Self::Standard),
        ("fact", Self::Fact),
        ("reasoning", Self::Reasoning),
        ("to_measure", Self::ToMeasure),
    ];
}

/// A source a setting admits a value from, besides its default.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceWord {
    AllProjects,
    Project,
    Platform,
    Scene,
    User,
    Session,
}

impl SourceWord {
    /// Every source that may be written in `sources`, with its name.
    pub(crate) const WORDS: Words<Self> = &[
        ("all_projects", Self::AllProjects),
        ("project", Self::Project),
        ("platform", Self::Platform),
        ("scene", Self::Scene),
        ("user", Self::User),
        ("session", Self::Session),
    ];

    /// The name of the source, in messages.
    pub(crate) fn name(self) -> &'static str {
        word_of(Self::WORDS, self)
    }
}

/// Who may change a setting in a shipped game.
#[derive(Clone, Copy)]
pub(crate) enum WriterWord {
    Author,
    Player,
}

impl WriterWord {
    const WORDS: Words<Self> = &[("author", Self::Author), ("player", Self::Player)];
}

/// What one value of a setting is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScopeWord {
    Global,
    Track,
    Output,
    User,
}

impl ScopeWord {
    const WORDS: Words<Self> = &[
        ("global", Self::Global),
        ("track", Self::Track),
        ("output", Self::Output),
        ("user", Self::User),
    ];
}

/// In which outputs of a build a setting exists.
#[derive(Clone, Copy)]
pub(crate) enum OnlyInWord {
    All,
    Development,
    Test,
}

impl OnlyInWord {
    const WORDS: Words<Self> = &[
        ("all", Self::All),
        ("development", Self::Development),
        ("test", Self::Test),
    ];
}

/// What reloads before a value applies.
pub(crate) enum ReloadTargetAttr {
    Resource(LitStr),
    Scene,
    Module,
    Host,
}

/// When a new value takes effect.
pub(crate) enum TakesEffectAttr {
    NextBoundary,
    Reload {
        target: ReloadTargetAttr,
        reason: Option<LitStr>,
    },
    Build {
        /// The expression of the value this build was compiled with.
        value: Option<Box<Expr>>,
        reason: Option<LitStr>,
    },
}

/// What a selector chooses.
pub(crate) enum SelectsAttr {
    Group(LitStr),
    Free(LitStr),
}

/// The facts of the machine a setting never passes: `fact_limit(min = "…", max = "…")`, one
/// side at least.
pub(crate) struct FactLimitAttr {
    pub(crate) min: Option<LitStr>,
    pub(crate) max: Option<LitStr>,
}

impl FactLimitAttr {
    /// The facts named, the least first.
    pub(crate) fn sides(&self) -> impl Iterator<Item = &LitStr> {
        self.min.iter().chain(&self.max)
    }
}

/// A value of an attribute, and where it is written.
pub(crate) struct At<T> {
    pub(crate) value: T,
    pub(crate) span: Span,
}

/// What the attributes of a setting say.
#[derive(Default)]
pub(crate) struct SettingAttrs {
    pub(crate) default: Option<At<DefaultAttr>>,
    pub(crate) machine_none: Option<Span>,
    pub(crate) origin: Option<At<(OriginKind, String)>>,
    pub(crate) sources: Option<At<Vec<SourceWord>>>,
    pub(crate) writer: Option<WriterWord>,
    pub(crate) scope: Option<At<ScopeWord>>,
    pub(crate) simulation: Option<Span>,
    /// `admin`: writing the setting by a command needs the scope `admin` of the caller, or a
    /// person who confirms it at the moment.
    pub(crate) admin: Option<Span>,
    pub(crate) takes_effect: Option<At<TakesEffectAttr>>,
    pub(crate) group: Option<GroupAttr>,
    pub(crate) selects: Option<SelectsAttr>,
    pub(crate) keys: Option<LitStr>,
    /// The full name of a setting per key, where its `*` places the key.
    pub(crate) name: Option<LitStr>,
    pub(crate) rebuilds: Option<Vec<LitStr>>,
    pub(crate) since: Option<LitStr>,
    pub(crate) renamed_from: Option<Vec<LitStr>>,
    pub(crate) deprecated: Option<(LitStr, LitStr)>,
    pub(crate) only_in: Option<OnlyInWord>,
    /// The facts of the machine that narrow its bounds on a device.
    pub(crate) fact_limit: Option<At<FactLimitAttr>>,
    /// Whether the field has a `#[setting(…)]` at all, and where.
    pub(crate) written_at: Option<Span>,
}

/// The two bounds of a `range(a..=b)` or a `length(a..=b)`, as written: the expressions the
/// derivation keeps as text, and whose numbers it gives to the constant `<FIELD>_RANGE`.
pub(crate) struct BoundExprs {
    pub(crate) least: Expr,
    pub(crate) greatest: Expr,
}

/// What the derivation reads of the `#[reflect(…)]` of a field.
#[derive(Default)]
pub(crate) struct ReflectFieldAttrs {
    pub(crate) rename: Option<LitStr>,
    pub(crate) skip: Option<Span>,
    pub(crate) default: Option<Span>,
    /// The bounds of `range(…)`, when they read as two expressions; the reflection checks
    /// them, and refuses what does not read.
    pub(crate) range: Option<BoundExprs>,
    /// The bounds of `length(…)`, likewise.
    pub(crate) length: Option<BoundExprs>,
}

/// Reads `["…", "…"]`, possibly empty.
fn text_list(input: ParseStream) -> syn::Result<Vec<LitStr>> {
    let content;
    syn::bracketed!(content in input);
    let texts = content.parse_terminated(<LitStr as Parse>::parse, Token![,])?;
    Ok(texts.into_iter().collect())
}

/// Reads `("…")`.
fn one_text(input: ParseStream) -> syn::Result<LitStr> {
    let content;
    syn::parenthesized!(content in input);
    let text = content.parse()?;
    if !content.is_empty() {
        return Err(content.error("one name only"));
    }
    Ok(text)
}

/// Whether the next tokens are `word(`.
fn peek_call(input: ParseStream, word: &str) -> bool {
    let fork = input.fork();
    input.peek(Ident)
        && input.peek2(token::Paren)
        && fork.parse::<Ident>().is_ok_and(|ident| ident == word)
}

/// Reads the value of `default`: `by_host(…)`, `derived(…)`, or an expression.
fn default_value(input: ParseStream) -> syn::Result<DefaultAttr> {
    if peek_call(input, "by_host") {
        input.parse::<Ident>()?;
        let content;
        syn::parenthesized!(content in input);
        return by_host(&content);
    }
    if peek_call(input, "derived") {
        input.parse::<Ident>()?;
        let content;
        syn::parenthesized!(content in input);
        return derived(&content);
    }
    Ok(DefaultAttr::Value(Box::new(input.parse()?)))
}

/// What `by_host(…)` reads, said to who calls a function of that name.
const BY_HOST_FORM: &str = "`by_host(…)` is a default by host: `by_host(development = …, \
                            shipped = …)`; a function of that name is called by its path, \
                            `self::by_host(…)`";
/// What `derived(…)` reads, said to who calls a function of that name.
const DERIVED_FORM: &str = "`derived(…)` is a derived default: `derived(rule, reads = \
                            [\"fact\", …])`; a function of that name is called by its path, \
                            `self::derived(…)`";

/// Reads the next `T` of the content of a call of the grammar, refused by `form`, which says
/// that grammar.
fn first_word<T: Parse>(content: ParseStream, form: &str) -> syn::Result<T> {
    let at = content.span();
    content.parse().map_err(|_| syn::Error::new(at, form))
}

/// Reads `development = …, shipped = …`, both given.
fn by_host(content: ParseStream) -> syn::Result<DefaultAttr> {
    let mut development = None;
    let mut shipped = None;
    while !content.is_empty() {
        let key = first_word::<Ident>(content, BY_HOST_FORM)?;
        content.parse::<Token![=]>()?;
        let value: Expr = content.parse()?;
        let slot = if key == "development" {
            &mut development
        } else if key == "shipped" {
            &mut shipped
        } else {
            return Err(syn::Error::new(
                key.span(),
                "a default by host takes `development` and `shipped`",
            ));
        };
        if slot.is_some() {
            return Err(syn::Error::new(key.span(), GIVEN_TWICE));
        }
        *slot = Some(Box::new(value));
        if content.is_empty() {
            break;
        }
        content.parse::<Token![,]>()?;
    }
    match (development, shipped) {
        (Some(development), Some(shipped)) => Ok(DefaultAttr::ByHost {
            development,
            shipped,
        }),
        _ => Err(content
            .error("a default by host gives both values: `by_host(development = …, shipped = …)`")),
    }
}

/// Reads `rule, reads = ["…", PATH, …]`, one read at least.
fn derived(content: ParseStream) -> syn::Result<DefaultAttr> {
    let rule = first_word::<Path>(content, DERIVED_FORM)?;
    first_word::<Token![,]>(content, DERIVED_FORM)?;
    let key = first_word::<Ident>(content, DERIVED_FORM)?;
    if key != "reads" {
        return Err(syn::Error::new(
            key.span(),
            "a derived default says what it reads: `derived(rule, reads = [\"fact\", …])`, a \
             name written or the path of the constant that holds it",
        ));
    }
    content.parse::<Token![=]>()?;
    let list;
    syn::bracketed!(list in content);
    let reads: Vec<TextOrPath> = list
        .parse_terminated(read_attr, Token![,])?
        .into_iter()
        .collect();
    content.parse::<Option<Token![,]>>()?;
    if !content.is_empty() {
        return Err(content.error("a derived default takes its rule and `reads`, nothing more"));
    }
    if reads.is_empty() {
        return Err(syn::Error::new(
            key.span(),
            "a derived default reads one fact or setting at least: a rule that reads nothing \
             is a fixed default, with `machine = none`",
        ));
    }
    Ok(DefaultAttr::Derived { rule, reads })
}

/// Reads `origin = "<kind>: <text>"`.
fn origin_value(meta: &ParseNestedMeta) -> syn::Result<At<(OriginKind, String)>> {
    let text = text_value(meta)?;
    let value = text.value();
    let refused = || {
        syn::Error::new(
            text.span(),
            "an origin is `measure: <bench and result file>`, `trillion3d: <document, section>`, \
             `standard: <standard or interface>`, `fact: <fact>`, `reasoning: <sentence>` or \
             `to_measure: <bench>`",
        )
    };
    let (prefix, rest) = value.split_once(':').ok_or_else(refused)?;
    let kind = word_named(OriginKind::WORDS, prefix.trim()).ok_or_else(refused)?;
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(refused());
    }
    Ok(At {
        value: (kind, rest.to_owned()),
        span: text.span(),
    })
}

/// Reads `sources = "project, platform, user, session"`: one source at least, each once.
fn sources_value(meta: &ParseNestedMeta) -> syn::Result<At<Vec<SourceWord>>> {
    let text = text_value(meta)?;
    let mut sources = Vec::new();
    for part in text.value().split(',').map(str::trim) {
        let source =
            known_word(part, text.span(), SourceWord::WORDS, "a source").map_err(|refused| {
                syn::Error::new(
                    text.span(),
                    format!("{refused}, separated by commas; the default is always one"),
                )
            })?;
        if sources.contains(&source) {
            return Err(syn::Error::new(
                text.span(),
                format!("the source `{part}` is given twice"),
            ));
        }
        sources.push(source);
    }
    Ok(At {
        value: sources,
        span: text.span(),
    })
}

/// Reads `takes_effect = next_boundary | reload(<target>, reason = "…") |
/// build(value = …, reason = "…")`.
fn takes_effect_value(meta: &ParseNestedMeta) -> syn::Result<At<TakesEffectAttr>> {
    let input = meta.value()?;
    let word: Ident = input.parse()?;
    let span = word.span();
    let value = if word == "next_boundary" {
        TakesEffectAttr::NextBoundary
    } else if word == "reload" {
        let content;
        syn::parenthesized!(content in input);
        let target_word: Ident = content.parse()?;
        let target = if target_word == "resource" {
            ReloadTargetAttr::Resource(one_text(&content)?)
        } else if target_word == "scene" {
            ReloadTargetAttr::Scene
        } else if target_word == "module" {
            ReloadTargetAttr::Module
        } else if target_word == "host" {
            ReloadTargetAttr::Host
        } else {
            return Err(syn::Error::new(
                target_word.span(),
                "a reload is of `resource(\"<name>\")`, `scene`, `module` or `host`",
            ));
        };
        let reason = if content.is_empty() {
            None
        } else {
            content.parse::<Token![,]>()?;
            Some(reason(&content)?)
        };
        TakesEffectAttr::Reload { target, reason }
    } else if word == "build" {
        let mut value = None;
        let mut why = None;
        if input.peek(token::Paren) {
            let content;
            syn::parenthesized!(content in input);
            if peek_key(&content, "value") {
                content.parse::<Ident>()?;
                content.parse::<Token![=]>()?;
                value = Some(Box::new(content.parse()?));
                content.parse::<Token![,]>()?;
            }
            why = Some(reason(&content)?);
        }
        TakesEffectAttr::Build { value, reason: why }
    } else {
        return Err(syn::Error::new(
            span,
            "a setting takes effect at `next_boundary`, at a `reload(…)` or at the next `build(…)`",
        ));
    };
    Ok(At { value, span })
}

/// Whether `input` goes on with the key `word`: `word = …`.
fn peek_key(input: ParseStream, word: &str) -> bool {
    let ahead = input.fork();
    ahead.parse::<Ident>().is_ok_and(|key| key == word) && ahead.peek(Token![=])
}

/// Reads `reason = "…"`, the last of a list.
fn reason(content: ParseStream) -> syn::Result<LitStr> {
    let key: Ident = content.parse()?;
    if key != "reason" {
        return Err(syn::Error::new(key.span(), "say why: `reason = \"…\"`"));
    }
    content.parse::<Token![=]>()?;
    let reason = content.parse()?;
    content.parse::<Option<Token![,]>>()?;
    if !content.is_empty() {
        return Err(content.error("the reason is the last key"));
    }
    Ok(reason)
}

/// Reads `group = none` or `group = "name"`.
fn group_value(meta: &ParseNestedMeta) -> syn::Result<GroupAttr> {
    let input = meta.value()?;
    if input.peek(LitStr) {
        return Ok(GroupAttr::Named(input.parse()?));
    }
    let word: Ident = input.parse()?;
    if word == "none" {
        Ok(GroupAttr::None)
    } else {
        Err(syn::Error::new(
            word.span(),
            "a group is `none` or its name in quotes: `group = \"shadow_budget\"`",
        ))
    }
}

/// Reads `selects = group("…")` or `selects = free("…")`.
fn selects_value(meta: &ParseNestedMeta) -> syn::Result<SelectsAttr> {
    let input = meta.value()?;
    let word: Ident = input.parse()?;
    if word == "group" {
        Ok(SelectsAttr::Group(one_text(input)?))
    } else if word == "free" {
        Ok(SelectsAttr::Free(one_text(input)?))
    } else {
        Err(syn::Error::new(
            word.span(),
            "a selector chooses a profile of a `group(\"…\")` or a `free(\"…\")` profile",
        ))
    }
}

/// Reads `deprecated(replaced_by = "…", removed_in = "…")`, both given.
fn deprecated_value(meta: &ParseNestedMeta) -> syn::Result<(LitStr, LitStr)> {
    let mut replaced_by = None;
    let mut removed_in = None;
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("replaced_by") {
            set_once(&mut replaced_by, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("removed_in") {
            set_once(&mut removed_in, text_value(&inner)?, &inner)
        } else {
            Err(inner.error("a deprecation takes `replaced_by` and `removed_in`"))
        }
    })?;
    match (replaced_by, removed_in) {
        (Some(replaced_by), Some(removed_in)) => Ok((replaced_by, removed_in)),
        _ => Err(meta.error(
            "a deprecation names its replacement and the version that removes it: \
             `deprecated(replaced_by = \"…\", removed_in = \"…\")`",
        )),
    }
}

/// Reads `(min = "…", max = "…")`, one side at least, each once.
fn fact_limit_value(meta: &ParseNestedMeta) -> syn::Result<At<FactLimitAttr>> {
    let mut value = FactLimitAttr {
        min: None,
        max: None,
    };
    let span = meta.path.span();
    let ahead = meta.input.fork();
    let sides;
    syn::parenthesized!(sides in ahead);
    if sides.is_empty() {
        return Err(syn::Error::new(
            span,
            "a limit by a fact names one fact at least: `fact_limit(max = \"memory.allowed_bytes\")`, \
             `min = \"…\"` too",
        ));
    }
    meta.parse_nested_meta(|side| {
        if side.path.is_ident("min") {
            set_once(&mut value.min, text_value(&side)?, &side)
        } else if side.path.is_ident("max") {
            set_once(&mut value.max, text_value(&side)?, &side)
        } else {
            Err(side.error("a limit by a fact takes `min` and `max`, each the name of a fact"))
        }
    })?;
    Ok(At { value, span })
}

impl SetAttrs {
    /// Reads the attributes of a set.
    pub(crate) fn read(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut read = Self::default();
        for attr in attributes_named(attrs, SET_ATTRIBUTE) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("domain") {
                    set_once(&mut read.domain, text_value(&meta)?, &meta)
                } else if meta.path.is_ident("group") {
                    set_once(&mut read.group, group_value(&meta)?, &meta)
                } else if meta.path.is_ident("check") {
                    set_once(&mut read.check, meta.value()?.parse()?, &meta)
                } else if meta.path.is_ident("outweighs") {
                    set_once(&mut read.outweighs, meta.value()?.parse()?, &meta)
                } else {
                    Err(meta.error("a set takes `domain`, `group`, `check` and `outweighs`"))
                }
            })?;
        }
        Ok(read)
    }
}

impl SettingAttrs {
    /// How the default is made, when one is given.
    pub(crate) fn default_rule(&self) -> Option<&DefaultAttr> {
        self.default.as_ref().map(|default| &default.value)
    }

    /// Reads the attributes of a setting.
    pub(crate) fn read(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut read = Self::default();
        for attr in attributes_named(attrs, SETTING_ATTRIBUTE) {
            read.written_at.get_or_insert(attr.span());
            attr.parse_nested_meta(|meta| read.key(&meta))?;
        }
        Ok(read)
    }

    /// Reads one key.
    fn key(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let path = &meta.path;
        let span = path.span();
        if path.is_ident("default") {
            let value = default_value(meta.value()?)?;
            set_once(&mut self.default, At { value, span }, meta)
        } else if path.is_ident("machine") {
            let word: Ident = meta.value()?.parse()?;
            if word != "none" {
                return Err(syn::Error::new(
                    word.span(),
                    "`machine = none` is the one value: the author declares that the right \
                     value does not depend on the machine; otherwise the default is derived",
                ));
            }
            set_once(&mut self.machine_none, word.span(), meta)
        } else if path.is_ident("origin") {
            set_once(&mut self.origin, origin_value(meta)?, meta)
        } else if path.is_ident("sources") {
            set_once(&mut self.sources, sources_value(meta)?, meta)
        } else if path.is_ident("writer") {
            let writer = word_value(meta, WriterWord::WORDS, "")?.0;
            set_once(&mut self.writer, writer, meta)
        } else if path.is_ident("scope") {
            let scope = word_value(meta, ScopeWord::WORDS, "a scope")?.0;
            set_once(&mut self.scope, At { value: scope, span }, meta)
        } else if path.is_ident("simulation") {
            flag_at(&mut self.simulation, meta)
        } else if path.is_ident("admin") {
            flag_at(&mut self.admin, meta)
        } else if path.is_ident("takes_effect") {
            set_once(&mut self.takes_effect, takes_effect_value(meta)?, meta)
        } else if path.is_ident("group") {
            set_once(&mut self.group, group_value(meta)?, meta)
        } else if path.is_ident("selects") {
            set_once(&mut self.selects, selects_value(meta)?, meta)
        } else if path.is_ident("keys") {
            set_once(&mut self.keys, text_value(meta)?, meta)
        } else if path.is_ident("name") {
            set_once(&mut self.name, text_value(meta)?, meta)
        } else if path.is_ident("rebuilds") {
            set_once(&mut self.rebuilds, text_list(meta.value()?)?, meta)
        } else if path.is_ident("since") {
            set_once(&mut self.since, text_value(meta)?, meta)
        } else if path.is_ident("renamed_from") {
            set_once(&mut self.renamed_from, text_list(meta.value()?)?, meta)
        } else if path.is_ident("deprecated") {
            set_once(&mut self.deprecated, deprecated_value(meta)?, meta)
        } else if path.is_ident("only_in") {
            let only_in = word_value(meta, OnlyInWord::WORDS, "")?.0;
            set_once(&mut self.only_in, only_in, meta)
        } else if path.is_ident("fact_limit") {
            set_once(&mut self.fact_limit, fact_limit_value(meta)?, meta)
        } else {
            Err(meta.error(
                "a setting takes `default`, `machine`, `origin`, `sources`, `writer`, `scope`, \
                 `simulation`, `admin`, `takes_effect`, `group`, `selects`, `keys`, `name`, `rebuilds`, \
                 `since`, `renamed_from`, `deprecated`, `only_in` and `fact_limit`",
            ))
        }
    }
}

impl ReflectFieldAttrs {
    /// Reads, in the `#[reflect(…)]` of a field, its `rename`, `skip`, `default`, `range` and
    /// `length` (the last two for the constants of its bounds and the texts of its
    /// declaration); every other key is the reflection's, and passed over. What does not read
    /// is passed over too, without a word: the reflection refuses it, once.
    pub(crate) fn read(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut read = Self::default();
        for attr in attributes_named(attrs, REFLECT_ATTRIBUTE) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    // Read on a copy, taken only when it is `= "…"`.
                    let ahead = meta.input.fork();
                    if ahead.parse::<Token![=]>().is_ok()
                        && let Ok(text) = ahead.parse::<LitStr>()
                    {
                        meta.input.advance_to(&ahead);
                        read.rename = Some(text);
                    }
                } else if meta.path.is_ident("skip") {
                    read.skip = Some(meta.path.span());
                } else if meta.path.is_ident("default") {
                    read.default = Some(meta.path.span());
                } else if meta.path.is_ident("range") {
                    read.range = bound_exprs(&meta)?;
                    return Ok(());
                } else if meta.path.is_ident("length") {
                    read.length = bound_exprs(&meta)?;
                    return Ok(());
                }
                pass_over(&meta)
            })?;
        }
        Ok(read)
    }
}

/// Reads `(a..=b)` as its two expressions; `None` when it reads otherwise, which the
/// reflection refuses with its own words. The tokens are taken whole either way.
fn bound_exprs(meta: &ParseNestedMeta) -> syn::Result<Option<BoundExprs>> {
    if !meta.input.peek(token::Paren) {
        pass_over(meta)?;
        return Ok(None);
    }
    let group: TokenTree = meta.input.parse()?;
    let TokenTree::Group(group) = group else {
        return Ok(None);
    };
    let Ok(range) = syn::parse2::<syn::ExprRange>(group.stream()) else {
        return Ok(None);
    };
    Ok(match (range.start, range.limits, range.end) {
        (Some(least), syn::RangeLimits::Closed(_), Some(greatest)) => Some(BoundExprs {
            least: *least,
            greatest: *greatest,
        }),
        _ => None,
    })
}

/// The text of a description that a macro gives (`#[doc = include_str!(…)]`), which no
/// derivation reads; none when every description is written.
pub(crate) fn description_by_macro(attrs: &[Attribute]) -> Option<Span> {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .find_map(|attr| match &attr.meta {
            syn::Meta::NameValue(pair) if matches!(pair.value, Expr::Macro(_)) => {
                Some(pair.value.span())
            }
            _ => None,
        })
}

/// Whether an item has a description: a `///` comment with a word in it.
pub(crate) fn has_description(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .filter_map(doc_line)
        .any(|line| !line.trim().is_empty())
}
