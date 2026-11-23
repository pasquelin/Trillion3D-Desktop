//! What `#[command_set]` writes: for each function marked `#[command(…)]` in its module, the
//! static declaration (`CommandDecl`), the erased entry and plan that call the typed
//! functions, and a type that names the command (`TypedCommand`, its `CommandRef`, and
//! `SystemSendable` or `PlayInput` when the declaration admits them); for each type alias
//! marked `#[event_topic(…)]`, the static declaration of the topic; and the static list of
//! the module, `SET`. Nothing is built at run time, nothing is looked up by name.
//!
//! What the tokens tell, the expansion checks at once, each refusal naming the command and
//! the rule. What they do not tell (the bounds of the grammar, the verbs, the descriptor of
//! the arguments, their size), the expansion asks the compiler through constants of
//! `t3dd_command`; a refusal there is a compile error whose text names
//! the command.
//!
//! The functions of the set keep their names and their bodies: a test calls them as they
//! are written. What the expansion adds is named `__t3dd_…`, out of the way of the module's
//! own names.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{
    Attribute, FnArg, GenericArgument, Ident, Item, ItemFn, ItemMod, ItemType, LitStr,
    PathArguments, ReturnType, Type,
};

use crate::attrs::{
    CommandAttrs, Description, EffectWord, ExampleAttr, ModuleOffWord, PhaseWord, PlayWord,
    PriorityWord, ResumableWord, ScopeWord, SetAttrs, TopicAttrs, UndoWord, check_plan_attribute,
};

/// The name of the static list of a set.
const SET_STATIC: &str = "SET";
/// What follows the name of a command's function in the name of its plan.
const PLAN_SUFFIX: &str = "_plan";
/// The argument a gesture command carries: `begin`, `update` or `end`.
const GESTURE_PHASE_FIELD: &str = "phase";
/// The fewest segments of a name: a domain, then a verb or an event.
const NAME_MIN_SEGMENTS: usize = 2;
/// The crate whose attributes the set reads, written in a path (`t3dd_command::command`).
const COMMAND_CRATE: &str = "t3dd_command";

/// The path of the registry, as the expansion names it.
fn command_crate() -> TokenStream {
    quote!(::t3dd_command)
}

/// The path of the reflection, as the expansion names it.
fn reflect_crate() -> TokenStream {
    quote!(::t3dd_command::__macro_support)
}

/// A local name of the expansion, invisible to the code of the module.
fn local(name: &str) -> Ident {
    Ident::new(name, Span::mixed_site())
}

/// A check at compile time, placed at `span`: `condition`, or a refusal that says `text`.
fn check_at(span: Span, condition: &TokenStream, text: &str) -> TokenStream {
    let text = LitStr::new(text, Span::call_site());
    quote_spanned!(span => ::core::assert!(#condition, "{}", #text);)
}

/// The refusals of a set, gathered so that one compilation names them all.
#[derive(Default)]
struct Refusals(Option<syn::Error>);

impl Refusals {
    /// Adds a refusal at `span`.
    fn at(&mut self, span: Span, text: impl core::fmt::Display) {
        self.push(syn::Error::new(span, text));
    }

    /// Adds `error`: a rule broken (by `at`), or an attribute that does not read.
    fn push(&mut self, error: syn::Error) {
        match &mut self.0 {
            Some(all) => all.combine(error),
            None => self.0 = Some(error),
        }
    }

    /// The refusals, if any.
    fn finish(self) -> syn::Result<()> {
        self.0.map_or(Ok(()), Err)
    }
}

/// The attributes a set reads on its items.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Command,
    Plan,
    Topic,
}

impl Mark {
    /// Every mark, with the name of its attribute.
    const NAMES: [(&'static str, Mark); 3] = [
        ("command", Mark::Command),
        ("plan", Mark::Plan),
        ("event_topic", Mark::Topic),
    ];

    /// The mark `attr` is: `#[command(…)]`, or `#[t3dd_command::command(…)]`.
    fn of(attr: &Attribute) -> Option<Self> {
        let path = attr.path();
        let last = path.segments.last()?;
        let in_place = match path.segments.len() {
            1 => path.leading_colon.is_none(),
            2 => path.segments[0].ident == COMMAND_CRATE,
            _ => false,
        };
        if !in_place || !last.arguments.is_none() {
            return None;
        }
        // One text of the name, compared to each mark.
        let name = last.ident.to_string();
        Self::NAMES
            .iter()
            .find(|(mark, _)| *mark == name)
            .map(|(_, mark)| *mark)
    }

    /// The attribute, as written.
    fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(_, mark)| *mark == self)
            .map_or("", |(name, _)| name)
    }
}

/// Takes the marks out of `attrs`, the other attributes left in place.
fn take_marks(attrs: &mut Vec<Attribute>) -> Vec<(Mark, Attribute)> {
    let mut marks = Vec::new();
    let mut kept = Vec::with_capacity(attrs.len());
    for attr in attrs.drain(..) {
        match Mark::of(&attr) {
            Some(mark) => marks.push((mark, attr)),
            None => kept.push(attr),
        }
    }
    *attrs = kept;
    marks
}

/// How a handler gives its result.
enum ResultForm {
    /// `fn(args, ctx) -> Result<R, CommandError>`: done when it answers `Ok`.
    Returned,
    /// `fn(args, result: &mut R, ctx) -> Result<Applied, CommandError>`, or the step of a job.
    InPlace,
}

/// The parameters of a typed function of the set, as the expansion reads them.
struct Params {
    /// The type of the arguments.
    args: Type,
    /// Whether the arguments are taken by value (a `Copy` type) rather than by reference.
    args_by_value: bool,
    /// The type of the result.
    result: Option<Type>,
    /// How the result is given.
    form: ResultForm,
    /// The last segment of the type of the context, and where it is written.
    ctx: Option<Ident>,
}

/// The type behind a reference, and whether the reference is `&mut`.
fn referent(ty: &Type) -> Option<(&Type, bool)> {
    match ty {
        Type::Reference(reference) => {
            Some((reference.elem.as_ref(), reference.mutability.is_some()))
        }
        Type::Group(group) => referent(&group.elem),
        Type::Paren(paren) => referent(&paren.elem),
        _ => None,
    }
}

/// The last segment of the path of `ty`.
fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    match ty {
        Type::Path(path) => path.path.segments.last(),
        Type::Group(group) => last_segment(&group.elem),
        Type::Paren(paren) => last_segment(&paren.elem),
        _ => None,
    }
}

/// The first type argument of `Result<R, …>`, the return type of `output`.
fn returned_ok(output: &ReturnType) -> Option<&Type> {
    let ReturnType::Type(_, ty) = output else {
        return None;
    };
    let segment = last_segment(ty)?;
    if segment.ident != "Result" {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    })
}

/// The types of the parameters of `function`: a receiver or a pattern without a type is
/// refused.
fn param_types(function: &ItemFn) -> syn::Result<Vec<&Type>> {
    function
        .sig
        .inputs
        .iter()
        .map(|input| match input {
            FnArg::Typed(typed) => Ok(typed.ty.as_ref()),
            FnArg::Receiver(receiver) => Err(syn::Error::new(
                receiver.span(),
                "a command is a free function of its module, without `self`",
            )),
        })
        .collect()
}

/// The type of the arguments of a parameter: `&A` or, for a `Copy` type, `A`.
fn args_of(ty: &Type, what: &str) -> syn::Result<(Type, bool)> {
    match referent(ty) {
        Some((_, true)) => Err(syn::Error::new(
            ty.span(),
            format!(
                "the arguments of {what} are read, never changed: take them by `&`, or by value \
                 for a `Copy` type"
            ),
        )),
        Some((inner, false)) => Ok((inner.clone(), false)),
        None => Ok((ty.clone(), true)),
    }
}

/// The last segment of the type of a context: `&mut ControlCtx<'_>` gives `ControlCtx`.
fn ctx_of(ty: &Type) -> Option<Ident> {
    referent(ty)
        .and_then(|(inner, _)| last_segment(inner))
        .map(|segment| segment.ident.clone())
}

/// Reads the parameters of a handler: `(args, ctx) -> Result<R, CommandError>`, or
/// `(args, result: &mut R, ctx)`.
fn handler_params(function: &ItemFn, name: &str) -> syn::Result<Params> {
    let types = param_types(function)?;
    let what = format!("`{name}`");
    match types.as_slice() {
        [args, ctx] => {
            let (args, args_by_value) = args_of(args, &what)?;
            let result = returned_ok(&function.sig.output).cloned().ok_or_else(|| {
                syn::Error::new(
                    function.sig.output.span(),
                    format!(
                        "the handler of `{name}` answers `Result<Result type, CommandError>`; or \
                         it takes `result: &mut Result type` before its context and answers \
                         `HandlerResult`, to say `Unchanged` or `Pending`"
                    ),
                )
            })?;
            Ok(Params {
                args,
                args_by_value,
                result: Some(result),
                form: ResultForm::Returned,
                ctx: ctx_of(ctx),
            })
        }
        [args, result, ctx] => {
            let (args, args_by_value) = args_of(args, &what)?;
            let result = match referent(result) {
                Some((inner, true)) => inner.clone(),
                _ => {
                    return Err(syn::Error::new(
                        result.span(),
                        format!(
                            "the handler of `{name}` writes its result in place: `result: &mut \
                             Result type`, between the arguments and the context"
                        ),
                    ));
                }
            };
            Ok(Params {
                args,
                args_by_value,
                result: Some(result),
                form: ResultForm::InPlace,
                ctx: ctx_of(ctx),
            })
        }
        _ => Err(syn::Error::new(
            function.sig.inputs.span(),
            format!(
                "the handler of `{name}` takes its arguments and its context, `(args: &Args, ctx: \
                 &mut ControlCtx<'_>)`, or its arguments, its result in place and its context"
            ),
        )),
    }
}

/// Reads the parameters of a plan: `(args, ctx: &ObserveCtx<'_>)`.
fn plan_params(function: &ItemFn) -> syn::Result<Params> {
    let types = param_types(function)?;
    let what = format!("the plan `{}`", function.sig.ident);
    match types.as_slice() {
        [args, ctx] => {
            let (args, args_by_value) = args_of(args, &what)?;
            Ok(Params {
                args,
                args_by_value,
                result: None,
                form: ResultForm::Returned,
                ctx: ctx_of(ctx),
            })
        }
        _ => Err(syn::Error::new(
            function.sig.inputs.span(),
            format!(
                "{what} takes the arguments of its command and a context of observation: \
                 `(args: &Args, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError>`"
            ),
        )),
    }
}

/// Refuses what a typed function of a set may not be: generic, `async`, variadic.
fn check_plain_function(function: &ItemFn, refusals: &mut Refusals) {
    let sig = &function.sig;
    if !sig.generics.params.is_empty() || sig.generics.where_clause.is_some() {
        refusals.at(
            sig.generics.span(),
            format!(
                "`{}` has parameters of type: a command is one static declaration, its types \
                 known",
                sig.ident
            ),
        );
    }
    if let Some(asyncness) = &sig.asyncness {
        refusals.at(
            asyncness.span(),
            format!(
                "`{}` is `async`: a command runs at its phase, a long one as a background job \
                 (`phase = background`)",
                sig.ident
            ),
        );
    }
    if let Some(variadic) = &sig.variadic {
        refusals.at(
            variadic.span(),
            format!("`{}` takes a variable list of arguments", sig.ident),
        );
    }
}

/// The context a command of this class and phase receives.
fn expected_ctx(effect: EffectWord, play: PlayWord, phase: PhaseWord) -> &'static str {
    if play == PlayWord::Input {
        return "PlayCtx";
    }
    if phase == PhaseWord::Background {
        return "JobCtx";
    }
    match effect {
        EffectWord::Observe => "ObserveCtx",
        EffectWord::Control => "ControlCtx",
        EffectWord::Edit => "EditCtx",
        EffectWord::Persist => "PersistCtx",
        EffectWord::Destroy => "DestroyCtx",
        EffectWord::External => "ExternalCtx",
    }
}

/// The context of a plan.
const PLAN_CTX: &str = "ObserveCtx";

/// A command of the set, read and checked.
struct Command {
    function: Ident,
    name: LitStr,
    /// The text of the name, read once.
    text: String,
    attrs: CommandAttrs,
    description: Description,
    params: Params,
    effect: EffectWord,
    phase: PhaseWord,
    scope: ScopeWord,
    play: PlayWord,
    plan: Option<(Ident, Params)>,
    vis: syn::Visibility,
}

/// A topic of the set.
struct Topic {
    alias: Ident,
    name: LitStr,
    /// The text of the name, read once.
    text: String,
    summary: String,
    vis: syn::Visibility,
}

/// What a set needs of the helpers of its checks.
#[derive(Default)]
struct Helpers {
    verbs: bool,
    fields: bool,
    paths: bool,
}

/// Writes the expansion of `#[command_set]`.
pub(crate) fn command_set(arguments: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let set = SetAttrs::read(arguments)?;
    let mut module: ItemMod = syn::parse2(item).map_err(|error| {
        syn::Error::new(
            error.span(),
            "`#[command_set]` marks the inline module of a set of commands: `mod commands { … }`",
        )
    })?;
    if let Some(unsafety) = &module.unsafety {
        return Err(syn::Error::new(
            unsafety.span(),
            "a set of commands is a plain module",
        ));
    }
    let Some((brace, items)) = module.content.take() else {
        return Err(syn::Error::new(
            module.ident.span(),
            "a set of commands is an inline module, its commands written in it: `mod commands { … }`",
        ));
    };

    let mut refusals = Refusals::default();
    // The items stay where they are; the marked ones are named by their rank among them.
    let mut kept = Vec::with_capacity(items.len());
    let mut commands: Vec<(usize, Attribute)> = Vec::new();
    let mut plans: Vec<(String, usize)> = Vec::new();
    let mut topics: Vec<(usize, Attribute)> = Vec::new();
    for mut item in items {
        let rank = kept.len();
        let marks = match &mut item {
            Item::Fn(function) => take_marks(&mut function.attrs),
            Item::Type(alias) => take_marks(&mut alias.attrs),
            Item::Struct(it) => take_marks(&mut it.attrs),
            Item::Enum(it) => take_marks(&mut it.attrs),
            Item::Const(it) => take_marks(&mut it.attrs),
            Item::Static(it) => take_marks(&mut it.attrs),
            Item::Mod(it) => take_marks(&mut it.attrs),
            Item::Impl(it) => take_marks(&mut it.attrs),
            Item::Use(it) => take_marks(&mut it.attrs),
            _ => Vec::new(),
        };
        let mut marks = marks.into_iter();
        match (marks.next(), marks.next(), &item) {
            (None, _, _) => {}
            (Some((Mark::Command, attr)), None, Item::Fn(_)) => commands.push((rank, attr)),
            (Some((Mark::Plan, attr)), None, Item::Fn(function)) => {
                match check_plan_attribute(&attr) {
                    Ok(()) => plans.push((function.sig.ident.unraw().to_string(), rank)),
                    Err(error) => refusals.push(error),
                }
            }
            (Some((Mark::Topic, attr)), None, Item::Type(_)) => topics.push((rank, attr)),
            (Some((mark, attr)), None, _) => refusals.at(
                attr.span(),
                match mark {
                    Mark::Command | Mark::Plan => {
                        format!("`#[{}]` marks a function of the set", mark.name())
                    }
                    Mark::Topic => "`#[event_topic]` marks a type alias of the payload of the \
                                    topic: `pub type JobProgress = ProgressPayload;`"
                        .to_owned(),
                },
            ),
            (Some(_), Some((mark, attr)), _) => refusals.at(
                attr.span(),
                format!(
                    "`#[{}]` is one mark too many: an item of a set is a command, a plan or a \
                     topic, once",
                    mark.name()
                ),
            ),
        }
        kept.push(item);
    }

    let mut read = Vec::with_capacity(commands.len());
    for (rank, attr) in &commands {
        let Some(Item::Fn(function)) = kept.get(*rank) else {
            continue;
        };
        if let Some(command) = read_command(function, attr, &mut plans, &kept, &mut refusals) {
            read.push(command);
        }
    }
    for (ident, rank) in &plans {
        let Some(Item::Fn(plan)) = kept.get(*rank) else {
            continue;
        };
        let command = ident.strip_suffix(PLAN_SUFFIX).unwrap_or(ident);
        refusals.at(
            plan.sig.ident.span(),
            format!(
                "the plan `{ident}` names no command of the set: the plan of the command `{command}` \
                 is the function `{command}{PLAN_SUFFIX}`, next to a function `{command}` marked \
                 `#[command]`"
            ),
        );
    }
    for (rank, command) in read.iter().enumerate() {
        if read[..rank]
            .iter()
            .any(|earlier| earlier.text == command.text)
        {
            refusals.at(
                command.name.span(),
                format!(
                    "the command `{}` is declared twice in the set",
                    command.text
                ),
            );
        }
    }
    let mut read_topics = Vec::with_capacity(topics.len());
    for (rank, attr) in &topics {
        let Some(Item::Type(alias)) = kept.get(*rank) else {
            continue;
        };
        if let Some(topic) = read_topic(alias, attr, &mut refusals) {
            read_topics.push(topic);
        }
    }
    refusals.finish()?;

    let written = write_set(&set, &read, &read_topics);
    kept.push(Item::Verbatim(written));
    module.content = Some((brace, kept));
    Ok(quote!(#module))
}

/// Reads one command, its plan taken out of `plans`; `None` when its signature does not read
/// (the refusal is in `refusals`).
fn read_command(
    function: &ItemFn,
    attr: &Attribute,
    plans: &mut Vec<(String, usize)>,
    items: &[Item],
    refusals: &mut Refusals,
) -> Option<Command> {
    let ident = &function.sig.ident;
    // The plan is the command's even when the command is refused: it is not said twice.
    let plan_name = format!("{}{PLAN_SUFFIX}", ident.unraw());
    let plan = plans
        .iter()
        .position(|(name, _)| *name == plan_name)
        .map(|rank| plans.remove(rank).1)
        .and_then(|rank| match items.get(rank) {
            Some(Item::Fn(plan)) => Some(plan),
            _ => None,
        });
    let attrs = match CommandAttrs::read(attr) {
        Ok(attrs) => attrs,
        Err(error) => {
            refusals.push(error);
            return None;
        }
    };
    let Some(name) = attrs.name.clone() else {
        refusals.at(
            attr.span(),
            format!(
                "the command `{ident}` has no name: `#[command(name = \"<domain>.<verb>\", …)]`"
            ),
        );
        return None;
    };
    let text = name.value();
    check_plain_function(function, refusals);
    let params = match handler_params(function, &text) {
        Ok(params) => params,
        Err(error) => {
            refusals.push(error);
            return None;
        }
    };
    let play = attrs.play.map_or(PlayWord::None, |play| play.value);
    let phase = attrs
        .phase
        .map_or(PhaseWord::FrameBoundary, |phase| phase.value);
    let scope = attrs.scope.map_or(ScopeWord::Track, |scope| scope.value);
    let effect = match (attrs.effect, play) {
        (Some(effect), _) => effect.value,
        (None, PlayWord::Input) => EffectWord::Control,
        (None, PlayWord::None) => {
            refusals.at(
                name.span(),
                format!(
                    "the command `{text}` has no class of effect: `effect = observe`, `control`, \
                     `edit`, `persist`, `destroy` or `external`; its context follows from it"
                ),
            );
            return None;
        }
    };
    let Some(description) = Description::read(&function.attrs) else {
        refusals.at(
            ident.span(),
            format!(
                "the command `{text}` has no description: a `///` comment, in English, for an \
                 agent; its first line is the summary, the paragraphs after it the details"
            ),
        );
        return None;
    };
    let plan = match plan {
        Some(plan) => {
            check_plain_function(plan, refusals);
            match plan_params(plan) {
                Ok(params) => {
                    if params.ctx.as_ref().is_none_or(|ctx| ctx != PLAN_CTX) {
                        refusals.at(
                            plan.sig.inputs.span(),
                            format!(
                                "the plan `{plan_name}` describes without applying: its context \
                                 is `&ObserveCtx<'_>`"
                            ),
                        );
                    }
                    Some((plan.sig.ident.clone(), params))
                }
                Err(error) => {
                    refusals.push(error);
                    None
                }
            }
        }
        None => None,
    };
    let command = Command {
        function: ident.clone(),
        name,
        text,
        attrs,
        description,
        params,
        effect,
        phase,
        scope,
        play,
        plan,
        vis: function.vis.clone(),
    };
    check_command(&command, &plan_name, refusals);
    Some(command)
}

/// Checks a command against the rules a declaration follows; each refusal names the command
/// and the rule.
fn check_command(command: &Command, plan_name: &str, refusals: &mut Refusals) {
    let attrs = &command.attrs;
    let name = command.text.as_str();
    let span = command.name.span();
    let segments = name.split('.').count();
    if segments < NAME_MIN_SEGMENTS {
        refusals.at(
            span,
            format!(
                "the name `{name}` is `domain.verb` or `domain.verb_object`, with at most two \
                 subdomains between them"
            ),
        );
    }
    if command.effect != EffectWord::Observe && command.plan.is_none() {
        refusals.at(
            command.function.span(),
            format!(
                "the command `{name}` of class `{}` has no plan for its dry run: write \
                 `#[plan] fn {plan_name}(args: &Args, ctx: &ObserveCtx<'_>) -> Result<Plan, \
                 CommandError>`, which says what the call would change without applying it",
                command.effect.word()
            ),
        );
    }
    if attrs.examples.is_empty() {
        refusals.at(
            span,
            format!(
                "the command `{name}` shows no example: `example(args = r#\"{{…}}\"#)`, one \
                 call at least, with its `result` when it is deterministic"
            ),
        );
    }
    let expected = expected_ctx(command.effect, command.play, command.phase);
    match &command.params.ctx {
        Some(ctx) if ctx == expected => {}
        written => refusals.at(
            written
                .as_ref()
                .map_or(command.function.span(), Ident::span),
            format!(
                "the command `{name}` receives `&{}{expected}<'_>`: its context is what its \
                 class lets it touch{}",
                if expected == PLAN_CTX { "" } else { "mut " },
                match (command.play, command.phase) {
                    (PlayWord::Input, _) => ", a game action the world of its track and its stamp",
                    (_, PhaseWord::Background) => ", a background job its own progress and state",
                    _ => "",
                }
            ),
        ),
    }
    check_phase(command, refusals);
    check_keys_in_place(command, refusals);
    if command.play == PlayWord::Input {
        check_game_action(command, refusals);
    }
}

/// The rules of the phase: what a background job takes, and an edit at the boundary.
fn check_phase(command: &Command, refusals: &mut Refusals) {
    let attrs = &command.attrs;
    let name = command.text.as_str();
    let background = command.phase == PhaseWord::Background;
    if background && matches!(command.params.form, ResultForm::Returned) {
        refusals.at(
            command.function.span(),
            format!(
                "the job `{name}` runs step by step: `fn(args: &Args, result: &mut Result, ctx: \
                 &mut JobCtx<'_>) -> Result<JobStep, CommandError>`, called again while it \
                 answers `Continue`"
            ),
        );
    }
    if command.effect == EffectWord::Edit && command.phase == PhaseWord::Immediate {
        refusals.at(
            attrs.phase.map_or(command.name.span(), |phase| phase.span),
            format!(
                "the edit `{name}` is `immediate`: an edit is applied at the boundary of its \
                 track, which holds the documents"
            ),
        );
    }
    if !background {
        let job_keys = [
            attrs.priority.map(|priority| (priority.span, "priority")),
            attrs
                .resumable
                .map(|resumable| (resumable.span, "resumable")),
            attrs
                .applied_at_boundary
                .as_ref()
                .map(|path| (path.span(), "applied_at_boundary")),
        ];
        for (at, key) in job_keys.into_iter().flatten() {
            refusals.at(
                at,
                format!(
                    "`{key}` belongs to a background job: the command `{name}` is not \
                     `phase = background`"
                ),
            );
        }
    }
}

/// The keys that belong to one class only.
fn check_keys_in_place(command: &Command, refusals: &mut Refusals) {
    let attrs = &command.attrs;
    let name = command.text.as_str();
    if let Some(gesture) = &attrs.gesture
        && command.effect != EffectWord::Edit
    {
        refusals.at(
            gesture.span(),
            format!(
                "the command `{name}` declares a gesture but is not an edit: a gesture opens, \
                 feeds and closes one step of undo of a document"
            ),
        );
    }
    if let Some(destructive) = attrs.destructive
        && command.effect != EffectWord::External
    {
        refusals.at(
            destructive,
            format!(
                "`destructive` says that an `external` command may lose data outside the engine; \
                 the command `{name}` is `{}` (a `destroy` command always is)",
                command.effect.word()
            ),
        );
    }
    if let Some(rate) = attrs.rate
        && command.play != PlayWord::Input
    {
        refusals.at(
            rate.span,
            format!(
                "`rate` is the quota of a game action: the command `{name}` is not `play = input`"
            ),
        );
    }
}

/// The rules of a game action (DEC-136): scope `track`, class `control`, applied at the
/// boundary, allocation-free, never undone. Its arguments (`Copy`, within
/// `PLAY_ARGS_MAX_BYTES`, without a path) are checked at compile time.
fn check_game_action(command: &Command, refusals: &mut Refusals) {
    let attrs = &command.attrs;
    let name = command.text.as_str();
    let rule = "(DEC-136: a game action is stamped by the gate, replayed and resimulated)";
    if let Some(effect) = attrs.effect
        && effect.value != EffectWord::Control
    {
        refusals.at(
            effect.span,
            format!(
                "the game action `{name}` is of class `control`, not `{}`: it changes the world \
                 of its track and nothing else {rule}",
                effect.value.word()
            ),
        );
    }
    if let Some(scope) = attrs.scope
        && scope.value != ScopeWord::Track
    {
        refusals.at(
            scope.span,
            format!(
                "the game action `{name}` is of scope `track`: it acts on the world of one track \
                 {rule}"
            ),
        );
    }
    if let Some(phase) = attrs.phase
        && phase.value != PhaseWord::FrameBoundary
    {
        refusals.at(
            phase.span,
            format!(
                "the game action `{name}` is applied at the boundary of its step, \
                 `frame_boundary`, in the order of the stamps {rule}"
            ),
        );
    }
    if let Some(undo) = attrs.undo
        && undo.value != UndoWord::None
    {
        refusals.at(
            undo.span,
            format!(
                "the game action `{name}` is `undo = none`: a predicted action is undone by \
                 rolling the world back, never by the history of a document {rule}"
            ),
        );
    }
    if attrs.alloc_free.is_none() {
        refusals.at(
            command.name.span(),
            format!(
                "the game action `{name}` allocates nothing on the frame: write `alloc_free`, \
                 which the test of the boundary proves {rule}"
            ),
        );
    }
    let fixed_keys = [
        attrs
            .gesture
            .as_ref()
            .map(|gesture| (gesture.span(), "gesture")),
        attrs
            .checked_by
            .as_ref()
            .map(|path| (path.span(), "checked_by")),
    ];
    for (at, key) in fixed_keys.into_iter().flatten() {
        refusals.at(
            at,
            format!("the game action `{name}` takes no `{key}`: its class and its scope are fixed {rule}"),
        );
    }
}

/// Reads one topic.
fn read_topic(alias: &ItemType, attr: &Attribute, refusals: &mut Refusals) -> Option<Topic> {
    let attrs = match TopicAttrs::read(attr) {
        Ok(attrs) => attrs,
        Err(error) => {
            refusals.push(error);
            return None;
        }
    };
    let ident = &alias.ident;
    let Some(name) = attrs.name else {
        refusals.at(
            attr.span(),
            format!(
                "the topic `{ident}` has no name: `#[event_topic(name = \"<domain>.<event>\")]`"
            ),
        );
        return None;
    };
    let text = name.value();
    if !alias.generics.params.is_empty() {
        refusals.at(
            alias.generics.span(),
            format!("the topic `{text}` has one payload, its type known"),
        );
    }
    if text.split('.').count() < NAME_MIN_SEGMENTS {
        refusals.at(
            name.span(),
            format!("the topic `{text}` is `domain.event` or `domain.subdomain.event`"),
        );
    }
    let Some(description) = Description::read(&alias.attrs) else {
        refusals.at(
            ident.span(),
            format!(
                "the topic `{text}` has no description: a `///` comment of one line, for an agent"
            ),
        );
        return None;
    };
    Some(Topic {
        alias: ident.clone(),
        name,
        text,
        summary: description.summary,
        vis: alias.vis.clone(),
    })
}

/// `Option::Some(value)`, or `None`, by full paths.
fn optional(value: Option<TokenStream>) -> TokenStream {
    match value {
        Some(value) => quote!(::core::option::Option::Some(#value)),
        None => quote!(::core::option::Option::None),
    }
}

/// What ends the name of the type of a command: its function alone in `UpperCamelCase` would
/// meet the types of its arguments and results (`session_info` and `SessionInfo`).
const MARKER_SUFFIX: &str = "Command";

/// The name of the type of a command: its function in `UpperCamelCase`, then `Command`.
fn marker_name(function: &Ident) -> Ident {
    let text = function.unraw().to_string();
    let mut camel = String::with_capacity(text.len() + MARKER_SUFFIX.len());
    for part in text.split('_').filter(|part| !part.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            camel.extend(first.to_uppercase());
            camel.push_str(chars.as_str());
        }
    }
    camel.push_str(MARKER_SUFFIX);
    Ident::new(&camel, function.span())
}

/// The name of the static of a topic: its alias in `SCREAMING_SNAKE_CASE`.
fn topic_static(alias: &Ident) -> Ident {
    let text = alias.unraw().to_string();
    let mut screaming = String::with_capacity(text.len() + text.len() / 2);
    let mut previous: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let next_lower = chars.peek().is_some_and(|next| next.is_lowercase());
        if c.is_uppercase()
            && previous.is_some_and(|before| {
                before.is_lowercase()
                    || before.is_ascii_digit()
                    || (before.is_uppercase() && next_lower)
            })
        {
            screaming.push('_');
        }
        screaming.extend(c.to_uppercase());
        previous = Some(c);
    }
    Ident::new(&screaming, alias.span())
}

/// The variant of `Effect` of a class.
fn effect_variant(effect: EffectWord) -> TokenStream {
    let c = command_crate();
    match effect {
        EffectWord::Observe => quote!(#c::Effect::Observe),
        EffectWord::Control => quote!(#c::Effect::Control),
        EffectWord::Edit => quote!(#c::Effect::Edit),
        EffectWord::Persist => quote!(#c::Effect::Persist),
        EffectWord::Destroy => quote!(#c::Effect::Destroy),
        EffectWord::External => quote!(#c::Effect::External),
    }
}

/// The expression that passes the arguments, downcast in `args`, to a typed function.
fn pass_args(args: &Ident, by_value: bool) -> TokenStream {
    if by_value {
        quote!(*#args)
    } else {
        quote!(#args)
    }
}

/// The name of the helper that answers a type that is not the declared one.
fn mismatch_helper() -> Ident {
    format_ident!("__t3dd_types_mismatch")
}

/// The name of the module of the helpers of the checks.
fn checks_module() -> Ident {
    format_ident!("__t3dd_command_checks")
}

/// Writes the erased entry of a command, its plan, and the shims of its typed functions.
fn write_shims(command: &Command) -> (TokenStream, TokenStream) {
    let (c, r) = (command_crate(), reflect_crate());
    let (args, out, ctx, registry, grants) = (
        local("args"),
        local("out"),
        local("ctx"),
        local("registry"),
        local("grants"),
    );
    let mismatch = mismatch_helper();
    let function = &command.function;
    let fn_text = function.unraw().to_string();
    let params = &command.params;
    let args_ty = &params.args;
    let result_ty = params.result.as_ref();
    let pass = pass_args(&args, params.args_by_value);
    let downcast_args = quote! {
        let ::core::option::Option::Some(#args) = #r::value_as::<#args_ty>(#args) else {
            return ::core::result::Result::Err(#mismatch());
        };
    };
    let downcast_out = quote! {
        let ::core::option::Option::Some(#out) = #r::value_as_mut::<#result_ty>(#out) else {
            return ::core::result::Result::Err(#mismatch());
        };
    };
    let run = format_ident!("__t3dd_run_{}", fn_text);
    let ctx_ty = Ident::new(
        expected_ctx(command.effect, command.play, command.phase),
        Span::call_site(),
    );
    let background = command.phase == PhaseWord::Background;
    let answer = if background {
        quote!(::core::result::Result<#c::JobStep, #c::CommandError>)
    } else {
        quote!(#c::HandlerResult)
    };
    let call = match params.form {
        ResultForm::Returned => quote! {
            *#out = #function(#pass, #ctx)?;
            ::core::result::Result::Ok(#c::Applied::Done)
        },
        ResultForm::InPlace => quote!(#function(#pass, #out, #ctx)),
    };
    let mut shims = quote! {
        fn #run(
            #args: &dyn #r::Reflect,
            #out: &mut dyn #r::Reflect,
            #ctx: &mut #c::#ctx_ty<'_>,
        ) -> #answer {
            #downcast_args
            #downcast_out
            #call
        }
    };
    let entry = if background {
        let effect = effect_variant(command.effect);
        quote!(#c::Entry::Background { effect: #effect, run: #run })
    } else if command.play == PlayWord::Input {
        quote!(#c::Entry::Play(#run))
    } else {
        match command.effect {
            EffectWord::Observe => quote!(#c::Entry::Observe(#run)),
            EffectWord::Control => quote!(#c::Entry::Control(#run)),
            EffectWord::Edit => quote!(#c::Entry::Edit(#run)),
            EffectWord::Persist => quote!(#c::Entry::Persist(#run)),
            EffectWord::Destroy => quote!(#c::Entry::Destroy(#run)),
            EffectWord::External => quote!(#c::Entry::External(#run)),
        }
    };
    let mut extra = quote!(entry: #entry,);

    let plan = match &command.plan {
        Some((plan, plan_params)) => {
            let shim = format_ident!("__t3dd_plan_{}", fn_text);
            let pass = pass_args(&args, plan_params.args_by_value);
            shims.extend(quote! {
                fn #shim(
                    #args: &dyn #r::Reflect,
                    #ctx: &mut #c::ObserveCtx<'_>,
                ) -> ::core::result::Result<#c::Plan, #c::CommandError> {
                    #downcast_args
                    #plan(#pass, #ctx)
                }
            });
            Some(quote!(#shim))
        }
        None => None,
    };
    let plan = optional(plan);
    extra.extend(quote!(plan: #plan,));

    let available = optional(command.attrs.available.as_ref().map(|path| quote!(#path)));
    extra.extend(quote!(available: #available,));

    let apply = command.attrs.applied_at_boundary.as_ref().map(|path| {
        let shim = format_ident!("__t3dd_apply_{}", fn_text);
        shims.extend(quote! {
            fn #shim(
                #args: &dyn #r::Reflect,
                #out: &mut dyn #r::Reflect,
                #ctx: &mut #c::EditCtx<'_>,
            ) -> ::core::result::Result<#c::JobStep, #c::CommandError> {
                #downcast_args
                #downcast_out
                #path(#args, #out, #ctx)
            }
        });
        quote!(#shim)
    });
    let apply = optional(apply);
    extra.extend(quote!(apply: #apply,));

    let gate_check = command.attrs.checked_by.as_ref().map(|path| {
        let shim = format_ident!("__t3dd_check_{}", fn_text);
        shims.extend(quote! {
            fn #shim(
                #registry: &#c::Registry,
                #args: &dyn #r::Reflect,
                #grants: #c::Grants,
            ) -> ::core::result::Result<bool, #c::CommandError> {
                #downcast_args
                #path(#registry, #args, #grants)
            }
        });
        quote!(#shim)
    });
    let gate_check = optional(gate_check);
    extra.extend(quote!(gate_check: #gate_check,));
    (shims, extra)
}

/// Writes the static declaration of a command.
fn write_decl(command: &Command, decl: &Ident, extra: &TokenStream) -> TokenStream {
    let (c, r) = (command_crate(), reflect_crate());
    let attrs = &command.attrs;
    let name = &command.name;
    let title = attrs.title.clone().unwrap_or_else(|| name.clone());
    let summary = LitStr::new(&command.description.summary, command.function.span());
    let details = LitStr::new(&command.description.details, command.function.span());
    let args_ty = &command.params.args;
    let result_ty = &command.params.result;
    let phase = match command.phase {
        PhaseWord::Immediate => quote!(#c::Phase::Immediate),
        PhaseWord::FrameBoundary => quote!(#c::Phase::FrameBoundary),
        PhaseWord::Background => quote!(#c::Phase::Background),
    };
    let scope = match command.scope {
        ScopeWord::Track => quote!(#c::Scope::Track),
        ScopeWord::Global => quote!(#c::Scope::Global),
    };
    let examples = attrs.examples.iter().map(|ExampleAttr { args, result }| {
        let result = optional(result.as_ref().map(|result| quote!(#result)));
        quote!(#c::Example { args: #args, result: #result })
    });
    let errors = attrs.errors.iter().flatten();
    let undo = match attrs.undo.map_or(UndoWord::None, |undo| undo.value) {
        UndoWord::None => quote!(#c::UndoKind::None),
        UndoWord::Step => quote!(#c::UndoKind::Step),
        UndoWord::Recoverable => quote!(#c::UndoKind::Recoverable),
    };
    let requires =
        attrs
            .requires
            .iter()
            .flatten()
            .fold(quote!(#c::Capabilities::NONE), |all, word| {
                let constant = Ident::new(&word.to_string().to_uppercase(), word.span());
                quote!(#all.union(#c::Capabilities::#constant))
            });
    let when_module_off = match attrs.when_module_off.unwrap_or(ModuleOffWord::Refuse) {
        ModuleOffWord::Refuse => quote!(#c::WhenModuleOff::Refuse),
        ModuleOffWord::Allow => quote!(#c::WhenModuleOff::Allow),
    };
    let (admin, destructive, idempotent) = (
        attrs.admin.is_some(),
        attrs.destructive.is_some(),
        attrs.idempotent.is_some(),
    );
    let input = command.play == PlayWord::Input;
    let alloc_free = attrs.alloc_free.is_some();
    let play = if input {
        quote!(#c::PlayKind::Input)
    } else {
        quote!(#c::PlayKind::None)
    };
    let play_rate = attrs.rate.map_or(0, |rate| rate.value);
    let gesture = optional(attrs.gesture.as_ref().map(|gesture| quote!(#gesture)));
    let priority = match attrs
        .priority
        .map_or(PriorityWord::Normal, |priority| priority.value)
    {
        PriorityWord::Interactive => quote!(#c::JobPriority::Interactive),
        PriorityWord::Normal => quote!(#c::JobPriority::Normal),
        PriorityWord::Background => quote!(#c::JobPriority::Background),
    };
    let resumable = match attrs
        .resumable
        .map_or(ResumableWord::None, |resumable| resumable.value)
    {
        ResumableWord::None => quote!(#c::Resumable::None),
        ResumableWord::InProcess => quote!(#c::Resumable::InProcess),
        ResumableWord::Checkpoint => quote!(#c::Resumable::Checkpoint),
    };
    let since = attrs.since.unwrap_or(1);
    let deprecated = optional(attrs.deprecated.as_ref().map(
        |(replaced_by, until)| quote!(#c::Deprecation { replaced_by: #replaced_by, until: #until }),
    ));
    quote! {
        static #decl: #c::CommandDecl = #c::CommandDecl {
            name: #name,
            title: #title,
            summary: #summary,
            details: #details,
            phase: #phase,
            scope: #scope,
            args: <#args_ty as #r::Reflected>::TYPE_DESC,
            result: <#result_ty as #r::Reflected>::TYPE_DESC,
            examples: &[#(#examples),*],
            errors: &[#(&#errors),*],
            undo: #undo,
            requires: #requires,
            when_module_off: #when_module_off,
            admin: #admin,
            destructive: #destructive,
            idempotent: #idempotent,
            alloc_free: #alloc_free,
            play: #play,
            play_rate: #play_rate,
            gesture: #gesture,
            priority: #priority,
            resumable: #resumable,
            since: #since,
            deprecated: #deprecated,
            #extra
        };
    }
}

/// The checks that a dotted name follows the grammar of the names (`docs/design/commandes.md`
/// §9.3), against the bounds and the segments of `t3dd_command::grammar`: its length, its
/// segments, each lower snake_case, and, for a command, its verb.
fn name_checks(
    name: &LitStr,
    value: &str,
    what: &str,
    verb: bool,
    helpers: &mut Helpers,
) -> TokenStream {
    let c = command_crate();
    let r = reflect_crate();
    let checks_mod = checks_module();
    let span = name.span();
    let length = value.len();
    let count = value.split('.').count();
    let mut checks = check_at(
        span,
        &quote!(#length <= #c::grammar::NAME_MAX_BYTES),
        &format!(
            "the name of the {what} `{value}` is longer than `t3dd_command::grammar::NAME_MAX_BYTES`"
        ),
    );
    checks.extend(check_at(
        span,
        &quote!(#count <= #c::grammar::NAME_MAX_SEGMENTS),
        &format!(
            "the name of the {what} `{value}` has more segments than \
             `t3dd_command::grammar::NAME_MAX_SEGMENTS`: a domain, at most two subdomains, then \
             its last segment"
        ),
    ));
    let segments = value
        .split('.')
        .map(|segment| quote!(#r::is_name_segment(#segment)))
        .reduce(|all, one| quote!(#all && #one))
        .unwrap_or_else(|| quote!(false));
    checks.extend(check_at(
        span,
        &segments,
        &format!(
            "the name of the {what} `{value}` is outside the grammar of names: segments \
             `[a-z][a-z0-9_]*` joined by dots"
        ),
    ));
    if verb {
        helpers.verbs = true;
        let last = value.rsplit('.').next().unwrap_or_default();
        checks.extend(check_at(
            span,
            &quote!(#checks_mod::is_verb(#last)),
            &format!(
                "the last segment `{last}` of the command `{value}` is no verb of \
                 `t3dd_command::grammar::VERBS`, alone or as `verb_object`: each verb has one \
                 meaning, and the list grows only by amendment"
            ),
        ));
    }
    checks
}

/// The check that `text`, a name of one segment, follows the grammar of a name whole: a dot
/// in it is refused.
fn segment_check(text: &LitStr, refusal: &str) -> TokenStream {
    let r = reflect_crate();
    check_at(text.span(), &quote!(#r::is_name_segment(#text)), refusal)
}

/// The check that `ty` is `Copy`, placed where the type is written, its refusal saying
/// `text` (a trait of its own carries the message: the compiler names the rule, not only
/// the missing trait).
fn copy_check(ty: &Type, text: &str, label: &str) -> TokenStream {
    quote_spanned! {ty.span() =>
        let _ = {
            #[diagnostic::on_unimplemented(message = #text, label = #label)]
            trait CopiedArguments {}
            impl<T: ::core::marker::Copy> CopiedArguments for T {}
            const fn copied<T: CopiedArguments>() {}
            copied::<#ty>
        };
    }
}

/// The checks at compile time of one command.
fn command_checks(command: &Command, helpers: &mut Helpers) -> TokenStream {
    let (c, r) = (command_crate(), reflect_crate());
    let checks_mod = checks_module();
    let name = command.text.as_str();
    let attrs = &command.attrs;
    let mut checks = name_checks(&command.name, &command.text, "command", true, helpers);
    let summary_chars = command.description.summary.chars().count();
    checks.extend(check_at(
        command.function.span(),
        &quote!(#summary_chars <= #c::grammar::SUMMARY_MAX_CHARS),
        &format!(
            "the summary of the command `{name}` is longer than \
             `t3dd_command::grammar::SUMMARY_MAX_CHARS` characters: one line for an agent; say \
             the rest in the paragraphs after it"
        ),
    ));
    let args_ty = &command.params.args;
    let args_desc = quote!(<#args_ty as #r::Reflected>::TYPE_DESC);
    checks.extend(check_at(
        args_ty.span(),
        &quote!(#args_desc.default_value.is_some()),
        &format!(
            "the arguments of the command `{name}` have no starting value, which the reader \
             fills: `#[reflect(default)]` with `Default`, or a `default` on each field"
        ),
    ));
    if let Some(result_ty) = &command.params.result {
        checks.extend(check_at(
            result_ty.span(),
            &quote!(<#result_ty as #r::Reflected>::TYPE_DESC.default_value.is_some()),
            &format!(
                "the result of the command `{name}` has no starting value, which the handler \
                 fills: `#[reflect(default)]` with `Default`, or a `default` on each field"
            ),
        ));
    }
    let by_reference = "derive `Clone, Copy` on this type, or take it by `&`";
    if command.params.args_by_value && command.play != PlayWord::Input {
        checks.extend(copy_check(
            args_ty,
            &format!(
                "the command `{name}` takes its arguments `{{Self}}` by value, which are not \
                 `Copy`: a call copies them out of the value the reader filled, never clones them"
            ),
            by_reference,
        ));
    }
    if let Some((plan_fn, plan)) = &command.plan
        && plan.args_by_value
    {
        checks.extend(copy_check(
            &plan.args,
            &format!(
                "the plan `{plan_fn}` takes its arguments `{{Self}}` by value, which are not \
                 `Copy`: a call copies them out of the value the reader filled, never clones them"
            ),
            by_reference,
        ));
    }
    if let Some(gesture) = &attrs.gesture {
        checks.extend(segment_check(
            gesture,
            &format!(
                "the kind of gesture `{}` of the command `{name}` is outside `[a-z][a-z0-9_]*`",
                gesture.value()
            ),
        ));
        helpers.fields = true;
        checks.extend(check_at(
            gesture.span(),
            &quote!(#checks_mod::has_field(#args_desc, #GESTURE_PHASE_FIELD)),
            &format!(
                "the gesture command `{name}` takes the argument `{GESTURE_PHASE_FIELD}`, a choice \
                 of `begin`, `update` and `end`, which opens, feeds and closes its step"
            ),
        ));
    }
    if let Some((replaced_by, _)) = &attrs.deprecated {
        checks.extend(name_checks(
            replaced_by,
            &replaced_by.value(),
            "command",
            true,
            helpers,
        ));
    }
    if command.play == PlayWord::Input {
        let rule = "(DEC-136: its arguments are copied into the lanes of the actions, kept for \
                    a resimulation, sent over the network)";
        checks.extend(copy_check(
            args_ty,
            &format!("the arguments `{{Self}}` of the game action `{name}` are not `Copy` {rule}"),
            "derive `Clone, Copy` on this type",
        ));
        checks.extend(check_at(
            args_ty.span(),
            &quote!(::core::mem::size_of::<#args_ty>() <= #c::PLAY_ARGS_MAX_BYTES),
            &format!(
                "the arguments of the game action `{name}` are larger than \
                 `t3dd_command::PLAY_ARGS_MAX_BYTES` {rule}"
            ),
        ));
        helpers.paths = true;
        checks.extend(check_at(
            args_ty.span(),
            &quote!(!#checks_mod::takes_path(#args_desc)),
            &format!(
                "the game action `{name}` takes a path (command.path_in_play_input): a sound \
                 plays by a named event, an asset by its identity, never by a path"
            ),
        ));
    }
    quote!(const _: () = { #checks };)
}

/// The helpers of the checks a set needs, and only those: an unused one would be dead code
/// in the crate that declares the set.
fn write_helpers(helpers: &Helpers) -> TokenStream {
    if !helpers.verbs && !helpers.fields && !helpers.paths {
        return TokenStream::new();
    }
    let (c, r) = (command_crate(), reflect_crate());
    let checks_mod = checks_module();
    let mut body = TokenStream::new();
    if helpers.verbs || helpers.fields {
        body.extend(quote! {
            /// Whether `a` starts with `b`.
            pub(super) const fn starts_with(a: &[u8], b: &[u8]) -> bool {
                if a.len() < b.len() {
                    return false;
                }
                let mut rank = 0;
                while rank < b.len() {
                    if a[rank] != b[rank] {
                        return false;
                    }
                    rank += 1;
                }
                true
            }
        });
    }
    if helpers.verbs {
        body.extend(quote! {
            /// Whether `segment` is a verb of the closed list, alone or as `verb_object`.
            pub(super) const fn is_verb(segment: &str) -> bool {
                let segment = segment.as_bytes();
                let verbs = #c::grammar::VERBS;
                let mut rank = 0;
                while rank < verbs.len() {
                    let verb = verbs[rank].as_bytes();
                    if starts_with(segment, verb)
                        && (segment.len() == verb.len()
                            || (segment.len() > verb.len() + 1 && segment[verb.len()] == b'_'))
                    {
                        return true;
                    }
                    rank += 1;
                }
                false
            }
        });
    }
    if helpers.fields {
        body.extend(quote! {
            /// Whether the type of `desc` has a field named `name`.
            pub(super) const fn has_field(desc: &#r::TypeDesc, name: &str) -> bool {
                let name = name.as_bytes();
                let fields = desc.fields;
                let mut rank = 0;
                while rank < fields.len() {
                    let field = fields[rank].name.as_bytes();
                    if field.len() == name.len() && starts_with(field, name) {
                        return true;
                    }
                    rank += 1;
                }
                false
            }
        });
    }
    if helpers.paths {
        body.extend(quote! {
            /// Whether a field of `fields` is flagged a path.
            const fn flags_path(fields: &[#r::FieldDesc]) -> bool {
                let mut rank = 0;
                while rank < fields.len() {
                    if fields[rank].flags.contains(#r::FieldFlags::PATH) {
                        return true;
                    }
                    rank += 1;
                }
                false
            }

            /// Whether the type of `desc` takes a path: a field, or a field of a variant,
            /// flagged `FieldFlags::PATH`. Deeper, the registry looks at its registration.
            pub(super) const fn takes_path(desc: &#r::TypeDesc) -> bool {
                if flags_path(desc.fields) {
                    return true;
                }
                let variants = desc.variants;
                let mut rank = 0;
                while rank < variants.len() {
                    if flags_path(variants[rank].fields) {
                        return true;
                    }
                    rank += 1;
                }
                false
            }
        });
    }
    quote! {
        /// The checks of the set at compile time.
        mod #checks_mod {
            #body
        }
    }
}

/// Writes what a set adds to its module.
fn write_set(set: &SetAttrs, commands: &[Command], topics: &[Topic]) -> TokenStream {
    let c = command_crate();
    let r = reflect_crate();
    let mut written = TokenStream::new();
    let mut helpers = Helpers::default();
    let mut markers = Vec::with_capacity(commands.len());
    for command in commands {
        let fn_text = command.function.unraw().to_string();
        let marker = marker_name(&command.function);
        let decl = format_ident!("__T3DD_COMMAND_{}", fn_text.to_uppercase());
        let (shims, extra) = write_shims(command);
        let static_decl = write_decl(command, &decl, &extra);
        let checks = command_checks(command, &mut helpers);
        let name = &command.name;
        let args_ty = &command.params.args;
        let result_ty = &command.params.result;
        let vis = &command.vis;
        let doc = format!(
            "The command `{}`: {}",
            command.text, command.description.summary
        );
        let ref_doc = format!(
            "The reference of the interface to `{}`, resolved by its name at each generation of \
             the catalogue.",
            command.text
        );
        // What `run_sent` plays, and only that (amendment 20, point 4): a game action, or a
        // control of its track applied at the boundary.
        let sendable = command.play == PlayWord::Input
            || (command.scope == ScopeWord::Track
                && command.effect == EffectWord::Control
                && command.phase != PhaseWord::Background);
        let sendable = if sendable {
            quote!(impl #c::SystemSendable for #marker {})
        } else {
            TokenStream::new()
        };
        let input = if command.play == PlayWord::Input {
            quote!(impl #c::PlayInput for #marker {})
        } else {
            TokenStream::new()
        };
        written.extend(quote! {
            #[doc = #doc]
            #vis enum #marker {}

            impl #c::TypedCommand for #marker {
                type Args = #args_ty;
                type Result = #result_ty;
                const DECL: &'static #c::CommandDecl = &#decl;
            }

            impl #marker {
                #[doc = #ref_doc]
                pub const REF: #c::CommandRef = #c::CommandRef::new(#name);
            }

            #sendable
            #input
            #static_decl
            #shims
            #checks
        });
        markers.push(marker);
    }
    let mut topic_statics = Vec::with_capacity(topics.len());
    for topic in topics {
        let static_name = topic_static(&topic.alias);
        let (alias, name, vis) = (&topic.alias, &topic.name, &topic.vis);
        let summary = LitStr::new(&topic.summary, alias.span());
        let doc = format!("The topic `{}`: {}", topic.text, topic.summary);
        let checks = name_checks(name, &topic.text, "topic", false, &mut helpers);
        written.extend(quote! {
            #[doc = #doc]
            #vis static #static_name: #c::TopicDecl = #c::TopicDecl {
                name: #name,
                summary: #summary,
                payload: <#alias as #r::Reflected>::TYPE_DESC,
            };
            const _: () = { #checks };
        });
        topic_statics.push(static_name);
    }
    if !commands.is_empty() {
        let mismatch = mismatch_helper();
        written.extend(quote! {
            /// The answer to a value that is not of the types a command declares: a defect of
            /// the engine, never reached through the registry, which builds them.
            #[cold]
            fn #mismatch() -> #c::CommandError {
                #c::CommandError::new(
                    #c::codes::INTERNAL,
                    ::t3dd_command::__macro_support::message!(
                        "a value is not of the types its command declares; a report is written to the log"
                    ),
                )
            }
        });
    }
    written.extend(write_helpers(&helpers));
    let (module, set_doc) = match &set.module {
        Some(module) => {
            let check = segment_check(
                module,
                &format!(
                    "the module `{}` is outside `[a-z][a-z0-9_]*`: a module is named by one segment",
                    module.value()
                ),
            );
            written.extend(quote!(const _: () = { #check };));
            (
                quote!(::core::option::Option::Some(::t3dd_command::__macro_support::ModuleName(#module))),
                format!(
                    "The commands and topics of the module `{}`: what its step `declare` gives the \
                     registry.",
                    module.value()
                ),
            )
        }
        None => (
            quote!(::core::option::Option::None),
            "The commands and topics of the foundation: what its step `declare` gives the \
             registry."
                .to_owned(),
        ),
    };
    let set_static = format_ident!("{SET_STATIC}");
    written.extend(quote! {
        #[doc = #set_doc]
        pub static #set_static: #c::CommandSet = #c::CommandSet {
            module: #module,
            commands: &[#(<#markers as #c::TypedCommand>::DECL),*],
            topics: &[#(&#topic_statics),*],
        };
    });
    written
}

#[cfg(test)]
mod tests;
