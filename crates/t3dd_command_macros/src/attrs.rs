//! The attributes `#[command_set(…)]`, `#[command(…)]`, `#[plan]` and `#[event_topic(…)]`,
//! read from the tokens, and the description of an item, read from its `///` comments. A key
//! read twice, a key out of its place and a value of the wrong form are refused here, at the
//! attribute.

use proc_macro2::{Span, TokenTree};
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Expr, Ident, Lit, LitInt, LitStr, Path, Token, token};

/// A word of an attribute, and the value it names.
pub(crate) type Words<T> = &'static [(&'static str, T)];

/// The class of effect of a command (`docs/design/commandes.md` §3.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EffectWord {
    Observe,
    Control,
    Edit,
    Persist,
    Destroy,
    External,
}

impl EffectWord {
    /// Every class, with its word.
    pub(crate) const WORDS: Words<Self> = &[
        ("observe", Self::Observe),
        ("control", Self::Control),
        ("edit", Self::Edit),
        ("persist", Self::Persist),
        ("destroy", Self::Destroy),
        ("external", Self::External),
    ];

    /// The word of the class.
    pub(crate) fn word(self) -> &'static str {
        word_of(Self::WORDS, self)
    }
}

/// When a command is applied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PhaseWord {
    Immediate,
    FrameBoundary,
    Background,
}

impl PhaseWord {
    const WORDS: Words<Self> = &[
        ("immediate", Self::Immediate),
        ("frame_boundary", Self::FrameBoundary),
        ("background", Self::Background),
    ];
}

/// What a command reaches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ScopeWord {
    Track,
    Global,
}

impl ScopeWord {
    const WORDS: Words<Self> = &[("track", Self::Track), ("global", Self::Global)];
}

/// How a command is undone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum UndoWord {
    None,
    Step,
    Recoverable,
}

impl UndoWord {
    const WORDS: Words<Self> = &[
        ("none", Self::None),
        ("step", Self::Step),
        ("recoverable", Self::Recoverable),
    ];
}

/// Whether a command is a game action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlayWord {
    None,
    Input,
}

impl PlayWord {
    const WORDS: Words<Self> = &[("none", Self::None), ("input", Self::Input)];
}

/// The rank of a background job.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PriorityWord {
    Interactive,
    Normal,
    Background,
}

impl PriorityWord {
    const WORDS: Words<Self> = &[
        ("interactive", Self::Interactive),
        ("normal", Self::Normal),
        ("background", Self::Background),
    ];
}

/// Whether a background job pauses and resumes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ResumableWord {
    None,
    InProcess,
    Checkpoint,
}

impl ResumableWord {
    const WORDS: Words<Self> = &[
        ("none", Self::None),
        ("in_process", Self::InProcess),
        ("checkpoint", Self::Checkpoint),
    ];
}

/// What a command does while its module is off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ModuleOffWord {
    Refuse,
    Allow,
    AnswersBlocked,
}

impl ModuleOffWord {
    const WORDS: Words<Self> = &[
        ("refuse", Self::Refuse),
        ("allow", Self::Allow),
        ("answers_blocked", Self::AnswersBlocked),
    ];
}

/// A value of an attribute, and where it is written.
#[derive(Clone, Copy)]
pub(crate) struct At<T> {
    pub(crate) value: T,
    pub(crate) span: Span,
}

/// An example call: its arguments in JSON, and its result when it is deterministic.
pub(crate) struct ExampleAttr {
    pub(crate) args: LitStr,
    pub(crate) result: Option<LitStr>,
}

/// How a set names its module, or a topic its name: the name written, or the path of the
/// constant that declares it (`module = crate::MODULE_NAME`, a `ModuleName`; `name =
/// crate::TOPIC`, a `&str`), so that the name is written once.
pub(crate) enum NameAttr {
    Text(LitStr),
    Declared(Path),
}

impl NameAttr {
    /// Where the name is written, for a refusal.
    pub(crate) fn span(&self) -> Span {
        match self {
            Self::Text(text) => text.span(),
            Self::Declared(path) => path.span(),
        }
    }
}

/// Reads `= "<name>"` or `= <path>`; any other value is refused by `form`.
fn name_value(meta: &ParseNestedMeta, form: &str) -> syn::Result<NameAttr> {
    let value = meta.value()?;
    if value.peek(LitStr) {
        Ok(NameAttr::Text(value.parse()?))
    } else if let Ok(path) = value.parse::<Path>() {
        Ok(NameAttr::Declared(path))
    } else {
        Err(meta.error(form))
    }
}

/// The refusal of a value of `module` that is neither a text nor a path.
const MODULE_FORM: &str = "`module` takes the name of the module or the path of its constant: \
                           write `module = \"<name>\"` or `module = <path of its ModuleName>`";

/// The refusal of a key a topic does not take, or of a name neither a text nor a path.
const TOPIC_FORM: &str = "a topic takes `name = \"<domain>.<event>\"` or `name = <path of the \
                          constant of its name>`";

/// The refusal of a key a set does not take.
const SET_FORM: &str = "a set takes `module = \"<name>\"` or `module = <path of its ModuleName>`, \
                        or nothing for the foundation and the tool";

/// What the attributes of a set say.
#[derive(Default)]
pub(crate) struct SetAttrs {
    /// The module whose commands these are; none for the foundation and the tool.
    pub(crate) module: Option<NameAttr>,
}

/// What the attribute of a command says.
#[derive(Default)]
pub(crate) struct CommandAttrs {
    pub(crate) name: Option<LitStr>,
    pub(crate) title: Option<LitStr>,
    pub(crate) effect: Option<At<EffectWord>>,
    pub(crate) phase: Option<At<PhaseWord>>,
    pub(crate) scope: Option<At<ScopeWord>>,
    pub(crate) undo: Option<At<UndoWord>>,
    pub(crate) play: Option<At<PlayWord>>,
    pub(crate) rate: Option<At<u32>>,
    pub(crate) errors: Option<ErrorsAttr>,
    pub(crate) examples: Vec<ExampleAttr>,
    pub(crate) requires: Option<Vec<Ident>>,
    pub(crate) when_module_off: Option<ModuleOffWord>,
    pub(crate) admin: Option<Span>,
    pub(crate) destructive: Option<Span>,
    pub(crate) connection_state: Option<Span>,
    pub(crate) idempotent: Option<Span>,
    pub(crate) alloc_free: Option<Span>,
    pub(crate) gesture: Option<LitStr>,
    pub(crate) priority: Option<At<PriorityWord>>,
    pub(crate) resumable: Option<At<ResumableWord>>,
    pub(crate) since: Option<u32>,
    pub(crate) deprecated: Option<(LitStr, LitStr)>,
    pub(crate) available: Option<Path>,
    pub(crate) checked_by: Option<Path>,
    pub(crate) applied_at_boundary: Option<Path>,
    pub(crate) prepared_at_boundary: Option<Path>,
    /// The argument that names the module the command switches.
    pub(crate) switches_module: Option<LitStr>,
    /// How the end of the command, an event, is waited for.
    pub(crate) ending: Option<EndingAttr>,
}

/// What `ending(…)` says: the topics of the end, how its answer is built, and the command that
/// reads the outcome again after `pending`.
pub(crate) struct EndingAttr {
    pub(crate) done: LitStr,
    pub(crate) failed: Option<LitStr>,
    pub(crate) answer: Path,
    pub(crate) after_pending: LitStr,
    /// Where it is written.
    pub(crate) span: Span,
}

/// Reads `(done = "…", failed = "…", answer = PATH, after_pending = "…")`; `failed` may be left
/// out, for an end that cannot fail.
fn ending_value(meta: &ParseNestedMeta) -> syn::Result<EndingAttr> {
    let (mut done, mut failed, mut answer, mut after_pending) = (None, None, None, None);
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("done") {
            set_once(&mut done, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("failed") {
            set_once(&mut failed, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("answer") {
            set_once(&mut answer, inner.value()?.parse()?, &inner)
        } else if inner.path.is_ident("after_pending") {
            set_once(&mut after_pending, text_value(&inner)?, &inner)
        } else {
            Err(inner
                .error("an end by an event takes `done`, `failed`, `answer` and `after_pending`"))
        }
    })?;
    match (done, answer, after_pending) {
        (Some(done), Some(answer), Some(after_pending)) => Ok(EndingAttr {
            done,
            failed,
            answer,
            after_pending,
            span: meta.path.span(),
        }),
        _ => Err(meta.error(
            "an end by an event says its topic, how its answer is built and the command that \
             reads it after `pending`: `ending(done = \"…\", failed = \"…\", answer = ANSWER, \
             after_pending = \"…\")`",
        )),
    }
}

/// What the attribute of a topic says.
#[derive(Default)]
pub(crate) struct TopicAttrs {
    pub(crate) name: Option<NameAttr>,
}

/// The word of `value` among `words`.
pub(crate) fn word_of<T: Copy + PartialEq>(words: Words<T>, value: T) -> &'static str {
    words
        .iter()
        .find(|(_, known)| *known == value)
        .map_or("", |(word, _)| word)
}

/// The value the word `text` names among `words`.
pub(crate) fn word_named<T: Copy>(words: Words<T>, text: &str) -> Option<T> {
    words
        .iter()
        .find(|(word, _)| *word == text)
        .map(|(_, value)| *value)
}

/// Sets `slot` once; a second time is refused.
fn set_once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta) -> syn::Result<()> {
    if slot.is_some() {
        return Err(meta.error("this key is given twice"));
    }
    *slot = Some(value);
    Ok(())
}

/// Sets a flag once, where it is written; a second time is refused.
fn set_flag(slot: &mut Option<Span>, meta: &ParseNestedMeta) -> syn::Result<()> {
    if !meta.input.is_empty() && !meta.input.peek(Token![,]) {
        return Err(meta.error("this key is a flag: written alone, without a value"));
    }
    set_once(slot, meta.path.span(), meta)
}

/// Reads `= <word>` among `words`; refused with the list `expected` otherwise.
fn word_value<T: Copy>(
    meta: &ParseNestedMeta,
    words: Words<T>,
    expected: &str,
) -> syn::Result<At<T>> {
    let ident: Ident = meta.value()?.parse()?;
    word_named(words, &ident.to_string())
        .map(|value| At {
            value,
            span: ident.span(),
        })
        .ok_or_else(|| syn::Error::new(ident.span(), format!("this is {expected}")))
}

/// Reads `= "…"`.
fn text_value(meta: &ParseNestedMeta) -> syn::Result<LitStr> {
    meta.value()?.parse()
}

/// Reads `= <integer>`, at least `least`.
fn number_value(meta: &ParseNestedMeta, least: u32, expected: &str) -> syn::Result<At<u32>> {
    let number: LitInt = meta.value()?.parse()?;
    let value: u32 = number.base10_parse()?;
    if value < least {
        return Err(syn::Error::new(
            number.span(),
            format!("this is {expected}"),
        ));
    }
    Ok(At {
        value,
        span: number.span(),
    })
}

/// Reads `rate = <n> per second`: a quota of actions per second and per player, one at least.
fn rate_value(meta: &ParseNestedMeta) -> syn::Result<At<u32>> {
    let rate = number_value(
        meta,
        1,
        "a quota of one action per second at least; without `rate`, the quota of the settings \
         holds",
    )?;
    let unit = |word: &str| -> syn::Result<()> {
        let ident: Ident = meta.input.parse().map_err(|_| {
            syn::Error::new(
                rate.span,
                "a quota is written with its unit: `rate = <n> per second`",
            )
        })?;
        if ident == word {
            Ok(())
        } else {
            Err(syn::Error::new(
                ident.span(),
                "a quota is written with its unit: `rate = <n> per second`",
            ))
        }
    };
    unit("per")?;
    unit("second")?;
    Ok(rate)
}

/// Reads `(<path>, …)`: the codes a command may answer with, statics of `ErrorCode`.
fn paths_list(meta: &ParseNestedMeta) -> syn::Result<Vec<Path>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let paths = content
        .parse_terminated(Path::parse_mod_style, Token![,])
        .map_err(|error| {
            syn::Error::new(
                error.span(),
                "a code is the path of its static, declared by `error_code!`: \
                 `errors(codes::NOT_PAUSED, …)`",
            )
        })?;
    Ok(paths.into_iter().collect())
}

/// The codes a command declares it may answer with.
pub(crate) enum ErrorsAttr {
    /// `errors(code, …)`: the statics of the codes, one by one.
    Codes(Vec<Path>),
    /// `errors = FAMILY`: the path of a constant `&[&ErrorCode]`.
    Family(Path),
}

/// Reads `(<word>, …)`: the capabilities a command requires.
fn words_list(meta: &ParseNestedMeta) -> syn::Result<Vec<Ident>> {
    let mut words = Vec::new();
    meta.parse_nested_meta(|inner| {
        let ident = inner.path.get_ident().cloned().ok_or_else(|| {
            inner.error("a capability is one word: `gpu`, `window`, `editor`, `document_open`…")
        })?;
        if !inner.input.is_empty() && !inner.input.peek(Token![,]) {
            return Err(inner.error("a capability is one word, without a value"));
        }
        words.push(ident);
        Ok(())
    })?;
    Ok(words)
}

/// Reads `example(args = "…", result = "…")`, `args` given.
fn example_value(meta: &ParseNestedMeta) -> syn::Result<ExampleAttr> {
    let mut args = None;
    let mut result = None;
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("args") {
            set_once(&mut args, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("result") {
            set_once(&mut result, text_value(&inner)?, &inner)
        } else {
            Err(inner.error("an example takes `args` and, when it is deterministic, `result`"))
        }
    })?;
    let args = args.ok_or_else(|| {
        meta.error("an example gives the arguments of the call: `example(args = r#\"{…}\"#)`")
    })?;
    Ok(ExampleAttr { args, result })
}

/// Reads `deprecated(replaced_by = "…", until = "…")`, both given.
fn deprecated_value(meta: &ParseNestedMeta) -> syn::Result<(LitStr, LitStr)> {
    let mut replaced_by = None;
    let mut until = None;
    meta.parse_nested_meta(|inner| {
        if inner.path.is_ident("replaced_by") {
            set_once(&mut replaced_by, text_value(&inner)?, &inner)
        } else if inner.path.is_ident("until") {
            set_once(&mut until, text_value(&inner)?, &inner)
        } else {
            Err(inner.error("a former name takes `replaced_by` and `until`"))
        }
    })?;
    match (replaced_by, until) {
        (Some(replaced_by), Some(until)) => Ok((replaced_by, until)),
        _ => Err(meta.error(
            "a former name says its replacement and the work package at whose end it goes: \
             `deprecated(replaced_by = \"…\", until = \"P3\")`",
        )),
    }
}

impl SetAttrs {
    /// Reads the arguments of `#[command_set(…)]`.
    pub(crate) fn read(arguments: proc_macro2::TokenStream) -> syn::Result<Self> {
        let mut read = Self::default();
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("module") {
                let module = name_value(&meta, MODULE_FORM)?;
                set_once(&mut read.module, module, &meta)
            } else {
                Err(meta.error(SET_FORM))
            }
        });
        syn::parse::Parser::parse2(parser, arguments)?;
        Ok(read)
    }
}

impl CommandAttrs {
    /// Reads the attribute `#[command(…)]` of a command; `#[command]` alone says nothing,
    /// and the command is refused for what it lacks.
    pub(crate) fn read(attr: &Attribute) -> syn::Result<Self> {
        let mut read = Self::default();
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            attr.parse_nested_meta(|meta| read.key(&meta))?;
        }
        Ok(read)
    }

    /// Reads one key.
    fn key(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let path = &meta.path;
        if path.is_ident("name") {
            set_once(&mut self.name, text_value(meta)?, meta)
        } else if path.is_ident("title") {
            set_once(&mut self.title, text_value(meta)?, meta)
        } else if path.is_ident("effect") {
            let effect = word_value(
                meta,
                EffectWord::WORDS,
                "a class of effect: `observe`, `control`, `edit`, `persist`, `destroy` or \
                 `external`",
            )?;
            set_once(&mut self.effect, effect, meta)
        } else if path.is_ident("phase") {
            let phase = word_value(
                meta,
                PhaseWord::WORDS,
                "a phase: `immediate`, `frame_boundary` or `background`",
            )?;
            set_once(&mut self.phase, phase, meta)
        } else if path.is_ident("scope") {
            let scope = word_value(meta, ScopeWord::WORDS, "a scope: `track` or `global`")?;
            set_once(&mut self.scope, scope, meta)
        } else if path.is_ident("undo") {
            let undo = word_value(
                meta,
                UndoWord::WORDS,
                "a way of undoing: `none`, `step` or `recoverable`",
            )?;
            set_once(&mut self.undo, undo, meta)
        } else if path.is_ident("play") {
            let play = word_value(meta, PlayWord::WORDS, "`none` or `input`")?;
            set_once(&mut self.play, play, meta)
        } else if path.is_ident("rate") {
            set_once(&mut self.rate, rate_value(meta)?, meta)
        } else if path.is_ident("errors") {
            // `errors = FAMILY`: a constant `&[&ErrorCode]` written once for the commands that
            // share it; `errors(code, …)`: the codes one by one.
            let errors = if meta.input.peek(Token![=]) {
                let family = meta.value()?.call(Path::parse_mod_style).map_err(|error| {
                    syn::Error::new(
                        error.span(),
                        "a family of codes is the path of a constant `&[&ErrorCode]`: \
                         `errors = FAMILY`",
                    )
                })?;
                ErrorsAttr::Family(family)
            } else {
                ErrorsAttr::Codes(paths_list(meta)?)
            };
            set_once(&mut self.errors, errors, meta)
        } else if path.is_ident("example") {
            self.examples.push(example_value(meta)?);
            Ok(())
        } else if path.is_ident("requires") {
            set_once(&mut self.requires, words_list(meta)?, meta)
        } else if path.is_ident("when_module_off") {
            let rule = word_value(
                meta,
                ModuleOffWord::WORDS,
                "`refuse`, `allow` or `answers_blocked`",
            )?;
            set_once(&mut self.when_module_off, rule.value, meta)
        } else if path.is_ident("admin") {
            set_flag(&mut self.admin, meta)
        } else if path.is_ident("destructive") {
            set_flag(&mut self.destructive, meta)
        } else if path.is_ident("connection_state") {
            set_flag(&mut self.connection_state, meta)
        } else if path.is_ident("idempotent") {
            set_flag(&mut self.idempotent, meta)
        } else if path.is_ident("alloc_free") {
            set_flag(&mut self.alloc_free, meta)
        } else if path.is_ident("gesture") {
            set_once(&mut self.gesture, text_value(meta)?, meta)
        } else if path.is_ident("priority") {
            let priority = word_value(
                meta,
                PriorityWord::WORDS,
                "a rank: `interactive`, `normal` or `background`",
            )?;
            set_once(&mut self.priority, priority, meta)
        } else if path.is_ident("resumable") {
            let resumable = word_value(
                meta,
                ResumableWord::WORDS,
                "`none`, `in_process` or `checkpoint`",
            )?;
            set_once(&mut self.resumable, resumable, meta)
        } else if path.is_ident("since") {
            let since = number_value(meta, 1, "a level of API, one at least")?;
            set_once(&mut self.since, since.value, meta)
        } else if path.is_ident("deprecated") {
            set_once(&mut self.deprecated, deprecated_value(meta)?, meta)
        } else if path.is_ident("available") {
            set_once(&mut self.available, meta.value()?.parse()?, meta)
        } else if path.is_ident("checked_by") {
            set_once(&mut self.checked_by, meta.value()?.parse()?, meta)
        } else if path.is_ident("applied_at_boundary") {
            set_once(&mut self.applied_at_boundary, meta.value()?.parse()?, meta)
        } else if path.is_ident("prepared_at_boundary") {
            set_once(&mut self.prepared_at_boundary, meta.value()?.parse()?, meta)
        } else if path.is_ident("switches_module") {
            set_once(&mut self.switches_module, text_value(meta)?, meta)
        } else if path.is_ident("ending") {
            set_once(&mut self.ending, ending_value(meta)?, meta)
        } else {
            Err(meta.error(
                "a command takes `name`, `title`, `effect`, `phase`, `scope`, `undo`, `play`, \
                 `rate`, `errors`, `example`, `requires`, `when_module_off`, `admin`, \
                 `destructive`, `connection_state`, `idempotent`, `alloc_free`, `gesture`, \
                 `priority`, `resumable`, \
                 `since`, `deprecated`, `available`, `checked_by`, `applied_at_boundary`, \
                 `prepared_at_boundary`, `switches_module` and `ending`",
            ))
        }
    }
}

impl TopicAttrs {
    /// Reads the attribute `#[event_topic(…)]` of a topic; `#[event_topic]` alone says
    /// nothing, and the topic is refused for its name.
    pub(crate) fn read(attr: &Attribute) -> syn::Result<Self> {
        let mut read = Self::default();
        if matches!(attr.meta, syn::Meta::Path(_)) {
            return Ok(read);
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                let name = name_value(&meta, TOPIC_FORM)?;
                set_once(&mut read.name, name, &meta)
            } else {
                Err(meta.error(TOPIC_FORM))
            }
        })?;
        Ok(read)
    }
}

/// The attribute `#[plan]` takes nothing: a plan is paired with its command by its name.
pub(crate) fn check_plan_attribute(attr: &Attribute) -> syn::Result<()> {
    if matches!(attr.meta, syn::Meta::Path(_)) {
        Ok(())
    } else {
        Err(syn::Error::new(
            attr.span(),
            "`#[plan]` takes nothing: the plan of the command `step` is the function `step_plan`",
        ))
    }
}

/// Where the reading of the `///` comments of an item stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DescriptionPart {
    /// Before the summary.
    Before,
    /// In it.
    Summary,
    /// Past it.
    Details,
}

/// The description of an item, from its `///` comments: its first paragraph, the summary,
/// on one line; and the paragraphs after it, the details.
pub(crate) struct Description {
    pub(crate) summary: String,
    pub(crate) details: String,
}

impl Description {
    /// Reads the `///` comments of an item; `None` when it has none with a word in it.
    pub(crate) fn read(attrs: &[Attribute]) -> Option<Self> {
        let mut summary = String::new();
        let mut details = String::new();
        let mut part = DescriptionPart::Before;
        for line in attrs.iter().filter_map(doc_line) {
            let line = line.strip_prefix(' ').unwrap_or(&line).trim_end();
            match (part, line.is_empty()) {
                (DescriptionPart::Before, true) => {}
                (DescriptionPart::Before | DescriptionPart::Summary, false) => {
                    if part == DescriptionPart::Summary {
                        summary.push(' ');
                    }
                    summary.push_str(line.trim_start());
                    part = DescriptionPart::Summary;
                }
                (DescriptionPart::Summary, true) => part = DescriptionPart::Details,
                (DescriptionPart::Details, empty) => {
                    if !details.is_empty() || !empty {
                        details.push_str(line);
                        details.push('\n');
                    }
                }
            }
        }
        let kept = details.trim_end().len();
        details.truncate(kept);
        (!summary.is_empty()).then_some(Self { summary, details })
    }
}

/// The text of a `#[doc = "…"]` attribute.
fn doc_line(attr: &Attribute) -> Option<String> {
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

/// Fixed (format): the key of the reflection that leaves a field out of the walk: never on a
/// field of the arguments or of the result of a command, whose box is kept from one call to
/// the next and written by a copy that walks the fields (docs/design/commandes.md, amendment 85).
pub(crate) const SKIP_KEY: &str = "skip";

/// Fixed (format): the keys of the reflection a type of a command refuses on a field: `skip`,
/// and the keys that say how far a text is to be trusted, a result's, never an argument's.
pub(crate) const REFUSED_KEYS: &[&str] = &[SKIP_KEY, "untrusted", "trusted"];

/// The keys of `#[reflect(…)]` among `keys`, with where each is written; every other key is
/// the reflection's, and passed over.
pub(crate) fn reflect_keys(attrs: &[Attribute], keys: &[&str]) -> syn::Result<Vec<(String, Span)>> {
    let mut found = Vec::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("reflect")) {
        attr.parse_nested_meta(|meta| {
            if let Some(ident) = meta.path.get_ident() {
                let text = ident.to_string();
                if keys.contains(&text.as_str()) {
                    found.push((text, ident.span()));
                }
            }
            pass_over(&meta)
        })?;
    }
    Ok(found)
}

/// Passes over the value of a key of the reflection: `= expression`, or `(…)`.
fn pass_over(meta: &ParseNestedMeta) -> syn::Result<()> {
    if meta.input.peek(Token![=]) {
        meta.value()?.parse::<Expr>()?;
    } else if meta.input.peek(token::Paren) {
        meta.input.parse::<TokenTree>()?;
    }
    Ok(())
}
