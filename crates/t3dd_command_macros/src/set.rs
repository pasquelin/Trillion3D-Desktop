//! What `#[command_set]` writes: for each function marked `#[command(…)]` in its module, the
//! static declaration (`CommandDecl`), the erased entry and plan that call the typed
//! functions, and a type that names the command (`TypedCommand`, its `CommandRef`, and
//! `SystemSendable` or `PlayInput` when the declaration admits them); for each type alias
//! marked `#[event_topic(…)]`, the static declaration of the topic, its payload
//! `t3dd_command::EventWords` when the alias names no type; and the static list of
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

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::ext::IdentExt;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, FnArg, GenericArgument, GenericParam, Ident, Item, ItemFn, ItemMod, ItemType,
    LitStr, Path, PathArguments, ReturnType, Token, Type,
};

use crate::attrs::{
    CommandAttrs, Description, EffectWord, EndingAttr, ExampleAttr, ModuleOffWord, PhaseWord,
    PlayWord, PriorityWord, ResumableWord, ScopeWord, SetAttrs, TopicAttrs, UndoWord, WayBackAttr,
    Words, check_plan_attribute, word_named, word_of,
};
use t3dd_macro_support::{Refusals, TextOrPath, check_at, local, optional};

/// The name of the static list of a set.
const SET_STATIC: &str = "SET";
/// What follows the name of a command's function in the name of its plan.
const PLAN_SUFFIX: &str = "_plan";
/// The crate whose attributes the set reads, written in a path (`t3dd_command::command`).
const COMMAND_CRATE: &str = "t3dd_command";

/// The path of the registry, as the expansion names it.
fn command_crate() -> TokenStream {
    quote!(::t3dd_command)
}

/// The path of what the expansion names of the reflection, of the grammar and of the
/// foundation, through `t3dd_command` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.3): written once, as text, since
/// `#[reflect(crate = "…")]` takes it so.
pub(crate) const MACRO_SUPPORT: &str = "::t3dd_command::__macro_support";

/// The path `MACRO_SUPPORT`, as the expansion names it (a test checks that they say the same).
pub(crate) fn reflect_crate() -> TokenStream {
    quote!(::t3dd_command::__macro_support)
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
    const NAMES: Words<Self> = &[
        ("command", Self::Command),
        ("plan", Self::Plan),
        ("event_topic", Self::Topic),
    ];

    /// The mark `attr` is: `#[command(…)]`, or `#[t3dd_command::command(…)]`.
    fn of(attr: &Attribute) -> Option<Self> {
        Self::named(attr.path())
    }

    /// The mark the path of an attribute names.
    fn named(path: &syn::Path) -> Option<Self> {
        let last = path.segments.last()?;
        let in_place = match path.segments.len() {
            1 => path.leading_colon.is_none(),
            2 => path.segments[0].ident == COMMAND_CRATE,
            _ => false,
        };
        if !in_place || !last.arguments.is_none() {
            return None;
        }
        word_named(Self::NAMES, &last.ident.to_string())
    }

    /// The attribute, as written.
    fn name(self) -> &'static str {
        word_of(Self::NAMES, self)
    }
}

/// The refusal of `#[event_topic]` on an item it cannot mark: what it marks, in each form.
const TOPIC_MARKS_AN_ALIAS: &str = "`#[event_topic]` marks a type alias of the payload of the \
                                    topic: `pub type JobProgress;` for the words of an event, \
                                    `pub type JobProgress = ProgressPayload;` for another type; \
                                    an alias written without its type has no parameter, no \
                                    bound and no `where`";

/// An item the parser keeps as tokens that begins as a type alias, `type JobProgress…`: its
/// attributes, its visibility, its name, and the tokens after the name.
struct BareAlias {
    attrs: Vec<Attribute>,
    vis: syn::Visibility,
    ident: Ident,
    rest: TokenStream,
}

impl syn::parse::Parse for BareAlias {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let vis = input.parse()?;
        input.parse::<Token![type]>()?;
        let ident = input.parse()?;
        let rest = input.parse()?;
        Ok(Self {
            attrs,
            vis,
            ident,
            rest,
        })
    }
}

/// `item`, or, for a topic whose alias is written without its type (`type JobProgress;`,
/// which the parser keeps as tokens), the same alias whose type is `t3dd_command::EventWords`,
/// the payload of every topic but a few. A topic whose alias without its type the set cannot
/// read (`type X<T>;`, `type X: Bound;`, `type X where …;`), or whose mark a `#[cfg_attr(…)]`
/// poses, is refused, its marks taken out; any other item without a body stays as it is,
/// refused by the compiler.
fn with_payload(item: Item, refusals: &mut Refusals) -> Item {
    let Item::Verbatim(tokens) = &item else {
        return item;
    };
    let Ok(BareAlias {
        mut attrs,
        vis,
        ident,
        rest,
    }) = syn::parse2::<BareAlias>(tokens.clone())
    else {
        return item;
    };
    let topic = attrs
        .iter()
        .find(|attr| Mark::of(attr) == Some(Mark::Topic))
        .map(Spanned::span);
    if topic.is_some() && syn::parse2::<Token![;]>(rest.clone()).is_ok() {
        let c = command_crate();
        return Item::Type(syn::parse_quote_spanned! {ident.span()=>
            #(#attrs)*
            #vis type #ident = #c::EventWords;
        });
    }
    let posed = attrs.iter().any(|attr| {
        Mark::of(attr).is_none() && posed(&attr.meta, &Derivations::NONE) == Some(Posed::Mark)
    });
    if topic.is_none() && !posed {
        return item;
    }
    if let Some(span) = topic {
        refusals.at(span, TOPIC_MARKS_AN_ALIAS);
    }
    let marked = !take_marks(&mut attrs, &Derivations::NONE).is_empty();
    check_conditions(&attrs, marked, &Derivations::NONE, refusals);
    Item::Verbatim(quote! {
        #(#attrs)*
        #vis type #ident #rest
    })
}

/// The attributes of `item`, for every sort of item that bears attributes: a mark on any of
/// them is read, and refused where it does not belong, with the rule of the set.
fn attrs_of(item: &mut Item) -> Option<&mut Vec<Attribute>> {
    match item {
        Item::Fn(it) => Some(&mut it.attrs),
        Item::Type(it) => Some(&mut it.attrs),
        Item::Struct(it) => Some(&mut it.attrs),
        Item::Enum(it) => Some(&mut it.attrs),
        Item::Union(it) => Some(&mut it.attrs),
        Item::Trait(it) => Some(&mut it.attrs),
        Item::TraitAlias(it) => Some(&mut it.attrs),
        Item::Const(it) => Some(&mut it.attrs),
        Item::Static(it) => Some(&mut it.attrs),
        Item::Mod(it) => Some(&mut it.attrs),
        Item::Impl(it) => Some(&mut it.attrs),
        Item::Use(it) => Some(&mut it.attrs),
        Item::Macro(it) => Some(&mut it.attrs),
        Item::ExternCrate(it) => Some(&mut it.attrs),
        Item::ForeignMod(it) => Some(&mut it.attrs),
        _ => None,
    }
}

/// The derivations of a type (a structure, an enumeration, a union): for each `derive(…)`, the
/// predicates of the `cfg_attr` around it, the outer first, none for a `#[derive(…)]`. An
/// attribute `command(…)` or `plan(…)` written without a path, under those predicates at
/// least, may be the helper of that derivation (a parser of command lines), and stays its own.
struct Derivations(Vec<Vec<String>>);

impl Derivations {
    /// Those of an item that is no type.
    const NONE: Self = Self(Vec::new());

    /// Those of `item`.
    fn of(item: &Item) -> Self {
        let attrs = match item {
            Item::Struct(it) => &it.attrs,
            Item::Enum(it) => &it.attrs,
            Item::Union(it) => &it.attrs,
            _ => return Self::NONE,
        };
        let mut found = Self::NONE;
        for attr in attrs {
            walk_posed(&attr.meta, &mut Vec::new(), &mut |meta, predicates| {
                if meta.path().is_ident("derive") {
                    found.0.push(predicates.to_vec());
                }
            });
        }
        found
    }

    /// Whether one of them stands wherever an attribute under `predicates` does.
    fn cover(&self, predicates: &[String]) -> bool {
        self.0.iter().any(|around| predicates.starts_with(around))
    }
}

/// Takes the marks out of `attrs`, the other attributes left in place: an item without a mark
/// keeps its list as it is. A `#[command]` or a `#[plan]` written without a path stays when
/// one of `derivations` covers it, its helper; one written `#[t3dd_command::…]` is still a mark.
fn take_marks(attrs: &mut Vec<Attribute>, derivations: &Derivations) -> Vec<(Mark, Attribute)> {
    let helpers = derivations.cover(&[]);
    let mut marks = Vec::new();
    let mut rank = 0;
    while let Some(attr) = attrs.get(rank) {
        match Mark::of(attr) {
            Some(Mark::Command | Mark::Plan) if helpers && attr.path().get_ident().is_some() => {
                rank += 1;
            }
            Some(mark) => marks.push((mark, attrs.remove(rank))),
            None => rank += 1,
        }
    }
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

/// Refuses what a typed function of a set may not be: generic, `async`, variadic. A named
/// lifetime is refused too: the shims give the arguments, the result and the context lifetimes
/// of their own, which `'_` writes.
fn check_plain_function(function: &ItemFn, refusals: &mut Refusals) {
    let sig = &function.sig;
    for param in &sig.generics.params {
        let text = match param {
            GenericParam::Lifetime(lifetime) => format!(
                "`{}` names the lifetime `{}`: write `'_` instead; the shims give its arguments, \
                 its result and its context lifetimes of their own, never one shared",
                sig.ident, lifetime.lifetime
            ),
            GenericParam::Type(_) | GenericParam::Const(_) => format!(
                "`{}` has a parameter of type or of constant: a command is one static \
                 declaration, its types known",
                sig.ident
            ),
        };
        refusals.at(param.span(), text);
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
    /// The type that names it, `<Function>Command`.
    marker: Ident,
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
    /// The static it makes, its alias in `SCREAMING_SNAKE_CASE`.
    static_name: Ident,
    name: TextOrPath,
    /// The text of the name, read once; the path of its constant, as written, for a name
    /// declared elsewhere.
    text: String,
    summary: String,
    vis: syn::Visibility,
}

/// Writes the expansion of `#[command_set]`.
pub(crate) fn command_set(arguments: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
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
    // An argument that does not read is a refusal as any other: the module stays.
    let set = SetAttrs::read(arguments)
        .map_err(|error| refusals.push(error))
        .ok();
    // The items stay where they are; the marked ones are named by their rank among them.
    let mut kept = Vec::with_capacity(items.len());
    let mut commands: Vec<(usize, Attribute)> = Vec::new();
    let mut plans: Vec<(String, usize)> = Vec::new();
    let mut topics: Vec<(usize, Attribute)> = Vec::new();
    for item in items {
        let mut item = with_payload(item, &mut refusals);
        let rank = kept.len();
        let derivations = Derivations::of(&item);
        let marks = match attrs_of(&mut item) {
            Some(attrs) => {
                let marks = take_marks(attrs, &derivations);
                check_conditions(attrs, !marks.is_empty(), &derivations, &mut refusals);
                marks
            }
            None => Vec::new(),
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
                    Mark::Topic => TOPIC_MARKS_AN_ALIAS.to_owned(),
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
        let earlier = &read[..rank];
        if earlier.iter().any(|other| other.text == command.text) {
            refusals.at(
                command.name.span(),
                format!(
                    "the command `{}` is declared twice in the set",
                    command.text
                ),
            );
        }
        if let Some(other) = earlier.iter().find(|other| other.marker == command.marker) {
            refusals.at(
                command.function.span(),
                format!(
                    "the functions `{}` and `{}` would both name the type `{}`: rename one",
                    other.function, command.function, command.marker
                ),
            );
        }
    }
    if let Some(span) = set.as_ref().and_then(|set| set.markers)
        && commands.is_empty()
    {
        refusals.at(
            span,
            "`markers` gathers the markers of the commands of the set, and it has none: remove \
             the key, or declare a command",
        );
    }
    let mut read_topics = Vec::with_capacity(topics.len());
    for (rank, attr) in &topics {
        let Some(Item::Type(alias)) = kept.get(*rank) else {
            continue;
        };
        if let Some(topic) = read_topic(alias, attr, &mut refusals) {
            check_topic(&topic, &read_topics, &mut refusals);
            if let Some(command) = read.iter().find(|command| command.marker == topic.alias) {
                refusals.at(
                    topic.alias.span(),
                    format!(
                        "the function `{}` would name the type `{}`, the alias of this topic: \
                         rename one",
                        command.function, command.marker
                    ),
                );
            }
            read_topics.push(topic);
        }
    }
    // A refusal leaves the module without its marks: the compiler says the refusals, the
    // functions and types of the module still where they were.
    let set = match (refusals.finish(), set) {
        (Ok(()), Some(set)) => set,
        (refused, _) => {
            let errors = refused.err().map(syn::Error::into_compile_error);
            module.content = Some((brace, kept));
            return Ok(quote!(#errors #module));
        }
    };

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
        marker: marker_name(ident),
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
    if let Some(ending) = &attrs.ending
        && (command.effect != EffectWord::Control
            || command.phase != PhaseWord::Immediate
            || command.scope != ScopeWord::Global)
    {
        refusals.at(
            ending.span,
            format!(
                "the end of `{name}` is an event: a global control command played at once \
                 (`effect = control, phase = immediate, scope = global`), which deposits a \
                 request its module applies later, and whose answer `pending` the gate sees and \
                 waits on"
            ),
        );
    }
    let prepared = attrs.prepared_at_boundary.is_some();
    if background
        && let Some(path) = &attrs.applied_at_boundary
        && !matches!(
            command.effect,
            EffectWord::Edit | EffectWord::Persist | EffectWord::Destroy
        )
        && !(prepared && command.effect == EffectWord::Control)
    {
        refusals.at(
            path.span(),
            format!(
                "`applied_at_boundary` applies what the job `{name}` made to a document at the \
                 boundary of its track: a job of class `edit`, `persist` or `destroy`, not `{}`; \
                 or a job of class `control` prepared first (`prepared_at_boundary`)",
                command.effect.word()
            ),
        );
    }
    if let Some(path) = &attrs.prepared_at_boundary {
        check_prepared(command, path, refusals);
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

/// The rules of a prepared command: global, at a boundary or in a job, of class `persist` or
/// `destroy`, or a background job of any class (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.15).
fn check_prepared(command: &Command, path: &Path, refusals: &mut Refusals) {
    let name = command.text.as_str();
    if command.scope != ScopeWord::Global {
        refusals.at(
            path.span(),
            format!(
                "the command `{name}` is prepared at node S2 of the service lot, which serves the \
                 global commands: write `scope = global`"
            ),
        );
    }
    if command.phase == PhaseWord::Immediate {
        refusals.at(
            path.span(),
            format!(
                "the command `{name}` is `immediate`: a prepared command waits for node S2 of the \
                 service lot"
            ),
        );
    }
    let background = command.phase == PhaseWord::Background;
    if !background && !matches!(command.effect, EffectWord::Persist | EffectWord::Destroy) {
        refusals.at(
            path.span(),
            format!(
                "`prepared_at_boundary` prepares the job of `{name}`: a command of class \
                 `persist` or `destroy`, or a background job, not `{}`",
                command.effect.word()
            ),
        );
    }
    if let Some(resumable) = command.attrs.resumable
        && resumable.value == ResumableWord::Checkpoint
    {
        refusals.at(
            resumable.span,
            format!(
                "the prepared job `{name}` does not resume from a checkpoint: a resume would \
                 skip its preparation, and what it hands on lives in memory"
            ),
        );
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
    let background = command.phase == PhaseWord::Background;
    if attrs.takes_several_boundaries.is_none()
        && command.effect == EffectWord::Edit
        && command.phase == PhaseWord::FrameBoundary
    {
        refusals.at(
            command.name.span(),
            format!(
                "the edit `{name}` does not say whether it may go on at the next boundary: write \
                 `takes_several_boundaries = true` when it reads `EditCtx::past_deadline` or \
                 calls `EditCtx::again` (or cannot know), `takes_several_boundaries = false` \
                 otherwise; a batch refuses a long edit before any effect"
            ),
        );
    }
    if let Some(several) = attrs.takes_several_boundaries.map(|several| several.span)
        && (background || command.effect != EffectWord::Edit)
    {
        let class = if background {
            "a background job".to_owned()
        } else {
            format!("`{}`", command.effect.word())
        };
        refusals.at(
            several,
            format!(
                "`takes_several_boundaries` says that an edit may go on at the next boundary, \
                 refused as a step of a batch; the command `{name}` is {class}"
            ),
        );
    }
    if let Some(connection_state) = attrs.connection_state
        && command.effect != EffectWord::Observe
    {
        refusals.at(
            connection_state,
            format!(
                "`connection_state` says that an `observe` command opens or ends a state of its \
                 own connection; the command `{name}` is `{}`",
                command.effect.word()
            ),
        );
    }
    let destructive = attrs
        .destructive
        .or(attrs.way_back.as_ref().map(|way_back| way_back.span));
    if let Some(destructive) = destructive
        && command.effect == EffectWord::Observe
    {
        refusals.at(
            destructive,
            format!(
                "`destructive` says that a command may take away or replace what exists; the \
                 command `{name}` is `observe`, which changes nothing"
            ),
        );
    }
    if (attrs.destructive.is_some() || command.effect == EffectWord::Destroy)
        && attrs.way_back.is_none()
    {
        refusals.at(
            attrs.destructive.unwrap_or_else(|| command.name.span()),
            format!(
                "the destructive command `{name}` says neither its way back nor that it has none: \
                 write `way_back = step`, `undone_by = \"…\"`, `undone_by = result`, or \
                 `no_way_back(reason = \"…\")`"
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

/// What an attribute poses that a set refuses, the weaker first: a mark weighs more than a
/// condition, since a mark posed is refused on any item.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Posed {
    /// A condition, `cfg(…)`.
    Condition,
    /// A mark of the set, `command(…)`, `plan` or `event_topic(…)`.
    Mark,
}

/// What `meta`, an attribute of an item, poses that a set refuses: a condition, or a mark of
/// the set, itself or by a `cfg_attr(predicate, …)`; of several, the mark. The helper of one of
/// `derivations` is no mark.
fn posed(meta: &syn::Meta, derivations: &Derivations) -> Option<Posed> {
    let mut most = None;
    walk_posed(meta, &mut Vec::new(), &mut |meta, predicates| {
        let path = meta.path();
        let found = match Mark::named(path) {
            Some(Mark::Command | Mark::Plan)
                if path.get_ident().is_some() && derivations.cover(predicates) =>
            {
                None
            }
            Some(_) => Some(Posed::Mark),
            None => path.is_ident("cfg").then_some(Posed::Condition),
        };
        most = most.max(found);
    });
    most
}

/// Gives `each` the attribute `meta`, or those it poses when it is a `cfg_attr(predicate, …)`,
/// read whole, a nested `cfg_attr` too: each with the predicates around it, the outer first.
/// A predicate is read as tokens up to its comma, whatever it is (a path, `all(…)`, `true`,
/// `false`); attributes posed that do not read are left to the compiler.
fn walk_posed(
    meta: &syn::Meta,
    predicates: &mut Vec<String>,
    each: &mut dyn FnMut(&syn::Meta, &[String]),
) {
    let syn::Meta::List(list) = meta else {
        return each(meta, predicates);
    };
    if !list.path.is_ident("cfg_attr") {
        return each(meta, predicates);
    }
    // A comma inside the predicate lies in a group: the first one at this level ends it.
    let mut tokens = list.tokens.clone().into_iter();
    let predicate: TokenStream = tokens
        .by_ref()
        .take_while(|token| !matches!(token, TokenTree::Punct(punct) if punct.as_char() == ','))
        .collect();
    let Ok(attributes) =
        Punctuated::<syn::Meta, Token![,]>::parse_terminated.parse2(tokens.collect())
    else {
        return;
    };
    predicates.push(predicate.to_string());
    for posed in &attributes {
        walk_posed(posed, predicates, each);
    }
    predicates.pop();
}

/// Refuses the conditions of compilation of `item` that a set cannot follow (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.3): a `#[cfg(…)]` on a command, a plan or a topic (`marked`), whose declaration would
/// stay in the set when the item goes, or a `#[cfg_attr(…)]` that poses one; a
/// `#[cfg_attr(…)]` that poses a mark of the set, on any item whose marks the set reads, but
/// the helper of one of `derivations`. Any other `#[cfg_attr(…)]` passes.
fn check_conditions(
    attrs: &[Attribute],
    marked: bool,
    derivations: &Derivations,
    refusals: &mut Refusals,
) {
    // The marks are already taken out of `attrs`: a mark found is one a `cfg_attr` poses.
    for attr in attrs {
        match posed(&attr.meta, derivations) {
            Some(Posed::Condition) if marked => refusals.at(
                attr.span(),
                "a command, a plan or a topic is not conditioned by `cfg`: its declaration \
                 would stay in the set when the item goes; put the condition on the whole set, \
                 `#[cfg(…)] mod …`, or move the item to a set of its own",
            ),
            Some(Posed::Mark) => refusals.at(
                attr.span(),
                "a mark of the set (`#[command]`, `#[plan]`, `#[event_topic]`) is not posed by \
                 `#[cfg_attr(…)]`: the set reads its marks before any condition; put the \
                 condition on the whole set, `#[cfg(…)] mod …`",
            ),
            _ => {}
        }
    }
}

/// Refuses a topic that meets an earlier one of the set: the same name, or the same static;
/// or whose static would be the list of the set, `SET`. A name the path of a constant gives is
/// compared at compile time (`same_name_checks`): its text here is the path.
fn check_topic(topic: &Topic, earlier: &[Topic], refusals: &mut Refusals) {
    if earlier.iter().any(|other| other.text == topic.text) {
        refusals.at(
            topic.name.span(),
            format!("the topic `{}` is declared twice in the set", topic.text),
        );
    }
    if topic.static_name == SET_STATIC {
        refusals.at(
            topic.alias.span(),
            format!(
                "the topic alias `{}` would make the static `{SET_STATIC}`, which holds the list \
                 of the set: rename it",
                topic.alias
            ),
        );
    } else if let Some(other) = earlier
        .iter()
        .find(|other| other.static_name == topic.static_name)
    {
        refusals.at(
            topic.alias.span(),
            format!(
                "the topic aliases `{}` and `{}` would both make the static `{}`: rename one",
                other.alias, topic.alias, topic.static_name
            ),
        );
    }
}

/// The checks, at compile time, that `topic` has no name of `earlier` when one of the two is
/// named by the path of its constant: its text is the path, not the name, so `check_topic`
/// cannot compare them.
fn same_name_checks(topic: &Topic, earlier: &[Topic]) -> TokenStream {
    let c = command_crate();
    let name = &topic.name;
    earlier
        .iter()
        .filter(|other| {
            matches!(topic.name, TextOrPath::Declared(_))
                || matches!(other.name, TextOrPath::Declared(_))
        })
        .map(|other| {
            let other_name = &other.name;
            check_at(
                topic.name.span(),
                &quote!(!#c::grammar::same_text(#name.as_bytes(), #other_name.as_bytes())),
                &format!(
                    "the topics `{}` and `{}` have the same name: a topic is declared once in \
                     the set",
                    other.text, topic.text
                ),
            )
        })
        .collect()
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
    let text = match &name {
        TextOrPath::Text(name) => name.value(),
        TextOrPath::Declared(path) => path_text(path),
    };
    if !alias.generics.params.is_empty() {
        refusals.at(
            alias.generics.span(),
            format!("the topic `{text}` has one payload, its type known"),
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
        static_name: topic_static(ident),
        name,
        text,
        summary: description.summary,
        vis: alias.vis.clone(),
    })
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
    let mut screaming = String::new();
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

/// The variant of a class, the same in `Effect` and in `Entry`.
fn effect_variant(effect: EffectWord) -> Ident {
    let variant = match effect {
        EffectWord::Observe => "Observe",
        EffectWord::Control => "Control",
        EffectWord::Edit => "Edit",
        EffectWord::Persist => "Persist",
        EffectWord::Destroy => "Destroy",
        EffectWord::External => "External",
    };
    Ident::new(variant, Span::call_site())
}

/// The name of the helper that answers a type that is not the declared one.
fn mismatch_helper() -> Ident {
    format_ident!("__t3dd_types_mismatch")
}

/// What the shims of a command make: their code, the entry of the declaration, and the fields
/// of the declaration they fill (plan, condition, application, check of scopes), only those
/// given.
struct Shims {
    code: TokenStream,
    entry: TokenStream,
    fields: TokenStream,
}

/// The name of the function that copies the arguments, and only a `Copy` type passes.
const COPIED: &str = "__t3dd_copied";

/// The rule that only a `Copy` type passes, its refusal saying `text` and `label`: a trait of
/// its own carries the message, so that the compiler names the rule and says nothing else, and
/// `__t3dd_copied` copies a value of a type that follows it. Its names are the expansion's,
/// out of the way of the module's own.
fn copy_rule(text: &str, label: &str) -> TokenStream {
    let copied = Ident::new(COPIED, Span::call_site());
    quote! {
        #[diagnostic::on_unimplemented(message = #text, label = #label)]
        trait __T3ddCopiedArguments: ::core::marker::Copy {}
        impl<T: ::core::marker::Copy> __T3ddCopiedArguments for T {}
        const fn #copied<T: __T3ddCopiedArguments>(value: &T) -> T {
            *value
        }
    }
}

/// The rule that the plan `plan` takes the arguments of its command, `plan_args` the type it
/// takes: a refusal in words, at that type, rather than a bare mismatch of types.
fn same_args_rule(plan: &Ident, command: &Command, plan_args: &Type) -> TokenStream {
    let text = format!(
        "the plan `{plan}` takes the arguments `{{Self}}`, its command `{}` takes `{{A}}`: a plan \
         reads the arguments of its command",
        command.text
    );
    let args = &command.params.args;
    let check = Ident::new(
        "__t3dd_same_arguments",
        Span::call_site().located_at(plan_args.span()),
    );
    quote! {
        #[diagnostic::on_unimplemented(message = #text, label = "take the arguments of the command here")]
        trait __T3ddSameArguments<A: ?::core::marker::Sized> {}
        impl<A: ?::core::marker::Sized> __T3ddSameArguments<A> for A {}
        fn __t3dd_same_arguments<P, A>()
        where
            P: ?::core::marker::Sized + __T3ddSameArguments<A>,
            A: ?::core::marker::Sized,
        {
        }
        #check::<#plan_args, #args>();
    }
}

/// The name of `__t3dd_copied`, placed where `ty` is written: a refusal of the rule points
/// there.
fn copied_at(ty: &Type) -> Ident {
    Ident::new(COPIED, Span::call_site().located_at(ty.span()))
}

/// The arguments, downcast in `args`, as the typed function of `command` (or its `plan`) takes
/// them, read in `params`: by reference, or copied by `__t3dd_copied`, its refusal written
/// where the type is.
fn pass_args(
    args: &Ident,
    params: &Params,
    command: &Command,
    plan: Option<&Ident>,
) -> (TokenStream, TokenStream) {
    if !params.args_by_value {
        return (TokenStream::new(), quote!(#args));
    }
    let (text, label) = copy_refusal(command, plan);
    // The argument is resolved as the shim's own, placed where the type is written.
    let args_at = Ident::new(
        &args.to_string(),
        Span::mixed_site().located_at(params.args.span()),
    );
    let copied = copied_at(&params.args);
    (copy_rule(&text, label), quote!(#copied(#args_at)))
}

/// What a refused copy says, and where it points.
fn copy_refusal(command: &Command, plan: Option<&Ident>) -> (String, &'static str) {
    let name = &command.text;
    match (plan, command.play) {
        (Some(plan), _) => (
            format!(
                "the plan `{plan}` takes its arguments `{{Self}}` by value, which are not `Copy`: \
                 a call copies them out of the value the reader filled, never clones them"
            ),
            "derive `Clone, Copy` on this type, or take it by `&`",
        ),
        (None, PlayWord::Input) => (
            format!(
                "the arguments `{{Self}}` of the game action `{name}` are not `Copy` {COPY_RULE}"
            ),
            "derive `Clone, Copy` on this type",
        ),
        (None, PlayWord::None) => (
            format!(
                "the command `{name}` takes its arguments `{{Self}}` by value, which are not \
                 `Copy`: a call copies them out of the value the reader filled, never clones them"
            ),
            "derive `Clone, Copy` on this type, or take it by `&`",
        ),
    }
}

/// Why the arguments of a game action are `Copy`.
const COPY_RULE: &str = "(DEC-136: its arguments are copied into the lanes of the actions, kept \
                         for a resimulation, sent over the network)";

/// Writes the erased entry of a command, its plan, and the shims of its typed functions.
fn write_shims(command: &Command) -> Shims {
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
    let (copy, pass) = pass_args(&args, params, command, None);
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
    let mut code = quote! {
        fn #run(
            #args: &dyn #r::Reflect,
            #out: &mut dyn #r::Reflect,
            #ctx: &mut #c::#ctx_ty<'_>,
        ) -> #answer {
            #copy
            #downcast_args
            #downcast_out
            #call
        }
    };
    let variant = effect_variant(command.effect);
    let entry = if background {
        quote!(#c::Entry::Background { effect: #c::Effect::#variant, run: #run })
    } else if command.play == PlayWord::Input {
        quote!(#c::Entry::Play(#run))
    } else {
        quote!(#c::Entry::#variant(#run))
    };
    let mut fields = TokenStream::new();

    if let Some((plan, plan_params)) = &command.plan {
        let shim = format_ident!("__t3dd_plan_{}", fn_text);
        let (copy, pass) = pass_args(&args, plan_params, command, Some(plan));
        let plan_args_ty = &plan_params.args;
        let same = same_args_rule(plan, command, plan_args_ty);
        code.extend(quote! {
            fn #shim(
                #args: &dyn #r::Reflect,
                #ctx: &mut #c::ObserveCtx<'_>,
            ) -> ::core::result::Result<#c::Plan, #c::CommandError> {
                #same
                #copy
                // Downcast to the type the plan takes: the rule above says, alone, when it is not
                // the command's.
                let ::core::option::Option::Some(#args) = #r::value_as::<#plan_args_ty>(#args) else {
                    return ::core::result::Result::Err(#mismatch());
                };
                #plan(#pass, #ctx)
            }
        });
        fields.extend(quote!(plan: ::core::option::Option::Some(#shim),));
    }
    if let Some(path) = &command.attrs.available {
        fields.extend(quote!(available: ::core::option::Option::Some(#path),));
    }
    if let Some(path) = &command.attrs.applied_at_boundary {
        let shim = format_ident!("__t3dd_apply_{}", fn_text);
        code.extend(quote! {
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
        fields.extend(quote!(apply: ::core::option::Option::Some(#shim),));
    }
    if let Some(path) = &command.attrs.prepared_at_boundary {
        let shim = format_ident!("__t3dd_prepare_{}", fn_text);
        code.extend(quote! {
            fn #shim(
                #args: &dyn #r::Reflect,
                #out: &mut dyn #r::Reflect,
                #ctx: &mut #c::ControlCtx<'_>,
            ) -> ::core::result::Result<#c::Prepared, #c::CommandError> {
                #downcast_args
                #downcast_out
                #path(#args, #out, #ctx)
            }
        });
        fields.extend(quote!(prepare: ::core::option::Option::Some(#shim),));
    }
    if let Some(path) = &command.attrs.checked_by {
        let shim = format_ident!("__t3dd_check_{}", fn_text);
        code.extend(quote! {
            fn #shim(
                #registry: &#c::Registry,
                #args: &dyn #r::Reflect,
                #grants: #c::Grants,
            ) -> ::core::result::Result<bool, #c::CommandError> {
                #downcast_args
                #path(#registry, #args, #grants)
            }
        });
        fields.extend(quote!(gate_check: ::core::option::Option::Some(#shim),));
    }
    Shims {
        code,
        entry,
        fields,
    }
}

/// Writes the static declaration of a command: the keys given, the fields its shims fill, then
/// the defaults of `CommandDecl::new`, the one place they are written. The static is the value
/// of `TypedCommand::DECL`, in its own scope: its address is the identity of the command, and it
/// has no name that another command could meet.
fn write_decl(command: &Command, entry: TokenStream, shim_fields: TokenStream) -> TokenStream {
    let (c, r) = (command_crate(), reflect_crate());
    let attrs = &command.attrs;
    let name = &command.name;
    let summary = LitStr::new(&command.description.summary, command.function.span());
    let args_ty = &command.params.args;
    let result_ty = &command.params.result;
    let mut fields = TokenStream::new();
    if let Some(title) = &attrs.title {
        fields.extend(quote!(title: #title,));
    }
    if !command.description.details.is_empty() {
        let details = LitStr::new(&command.description.details, command.function.span());
        fields.extend(quote!(details: #details,));
    }
    if let Some(phase) = attrs.phase {
        let phase = match phase.value {
            PhaseWord::Immediate => quote!(#c::Phase::Immediate),
            PhaseWord::FrameBoundary => quote!(#c::Phase::FrameBoundary),
            PhaseWord::Background => quote!(#c::Phase::Background),
        };
        fields.extend(quote!(phase: #phase,));
    }
    if let Some(scope) = attrs.scope {
        let scope = match scope.value {
            ScopeWord::Track => quote!(#c::Scope::Track),
            ScopeWord::Global => quote!(#c::Scope::Global),
        };
        fields.extend(quote!(scope: #scope,));
    }
    let examples = attrs.examples.iter().map(|ExampleAttr { args, result }| {
        let result = optional(result.as_ref().map(|result| quote!(#result)));
        quote!(#c::Example { args: #args, result: #result })
    });
    fields.extend(quote!(examples: &[#(#examples),*],));
    match &attrs.errors {
        Some(crate::attrs::ErrorsAttr::Codes(errors)) => {
            fields.extend(quote!(errors: &[#(&#errors),*],));
        }
        Some(crate::attrs::ErrorsAttr::Family(family)) => {
            fields.extend(quote!(errors: #family,));
        }
        None => {}
    }
    if let Some(undo) = attrs.undo {
        let undo = match undo.value {
            UndoWord::None => quote!(#c::UndoKind::None),
            UndoWord::Step => quote!(#c::UndoKind::Step),
            UndoWord::Recoverable => quote!(#c::UndoKind::Recoverable),
        };
        fields.extend(quote!(undo: #undo,));
    }
    if let Some(requires) = &attrs.requires {
        let requires = requires
            .iter()
            .fold(quote!(#c::Capabilities::NONE), |all, word| {
                let constant = Ident::new(&word.unraw().to_string().to_uppercase(), word.span());
                quote!(#all.with(#c::Capabilities::#constant))
            });
        fields.extend(quote!(requires: #requires,));
    }
    if let Some(rule) = attrs.when_module_off {
        let rule = match rule {
            ModuleOffWord::Refuse => quote!(#c::WhenModuleOff::Refuse),
            ModuleOffWord::Allow => quote!(#c::WhenModuleOff::Allow),
            ModuleOffWord::AnswersBlocked => quote!(#c::WhenModuleOff::AnswersBlocked),
        };
        fields.extend(quote!(when_module_off: #rule,));
    }
    // A way back is that of a destructive command: saying it says it is one.
    let way_back = attrs.way_back.as_ref();
    let destructive = attrs.destructive.or(way_back.map(|way_back| way_back.span));
    if let Some(way_back) = way_back {
        let way_back = match &way_back.value {
            WayBackAttr::Step => quote!(Step),
            WayBackAttr::InResult => quote!(InResult),
            WayBackAttr::Command { command, when } => {
                let when = optional(when.as_ref().map(|when| quote!(#when)));
                quote!(Command { command: #command, when: #when })
            }
            WayBackAttr::Never { reason, loses_work } => {
                quote!(Never { reason: #reason, loses_work: #loses_work })
            }
        };
        fields.extend(quote!(way_back: ::core::option::Option::Some(#c::WayBack::#way_back),));
    }
    let flags = [
        (attrs.admin, quote!(admin)),
        (destructive, quote!(destructive)),
        (attrs.connection_state, quote!(connection_state)),
        (attrs.idempotent, quote!(idempotent)),
        (attrs.alloc_free, quote!(alloc_free)),
    ];
    for (_, field) in flags.iter().filter(|(given, _)| given.is_some()) {
        fields.extend(quote!(#field: true,));
    }
    if let Some(several) = attrs.takes_several_boundaries {
        let several = several.value;
        fields.extend(quote!(takes_several_boundaries: ::core::option::Option::Some(#several),));
    }
    if command.play == PlayWord::Input {
        fields.extend(quote!(play: #c::PlayKind::Input,));
    }
    if let Some(rate) = attrs.rate {
        let rate = rate.value;
        fields.extend(quote!(play_rate: #rate,));
    }
    if let Some(gesture) = &attrs.gesture {
        fields.extend(quote!(gesture: ::core::option::Option::Some(#gesture),));
    }
    if let Some(priority) = attrs.priority {
        let priority = match priority.value {
            PriorityWord::Interactive => quote!(#c::JobPriority::Interactive),
            PriorityWord::Normal => quote!(#c::JobPriority::Normal),
            PriorityWord::Background => quote!(#c::JobPriority::Background),
        };
        fields.extend(quote!(priority: #priority,));
    }
    if let Some(resumable) = attrs.resumable {
        let resumable = match resumable.value {
            ResumableWord::None => quote!(#c::Resumable::None),
            ResumableWord::InProcess => quote!(#c::Resumable::InProcess),
            ResumableWord::Checkpoint => quote!(#c::Resumable::Checkpoint),
        };
        fields.extend(quote!(resumable: #resumable,));
    }
    if let Some(since) = attrs.since {
        fields.extend(quote!(since: #since,));
    }
    if let Some((replaced_by, until)) = &attrs.deprecated {
        fields.extend(quote!(deprecated: ::core::option::Option::Some(
            #c::Deprecation { replaced_by: #replaced_by, until: #until }
        ),));
    }
    if let Some(field) = &attrs.switches_module {
        fields.extend(quote!(switches_module: ::core::option::Option::Some(#field),));
    }
    if let Some(tracks) = &attrs.lends_tracks {
        fields.extend(quote!(lends_tracks: &[#(#tracks),*],));
    }
    let ending = attrs.ending.as_ref().map(|ending| {
        let EndingAttr {
            done,
            failed,
            answer,
            after_pending,
            ..
        } = ending;
        let failed = optional(failed.as_ref().map(|failed| quote!(#failed)));
        // Named out of the way of the module's names, as all the expansion adds: an answer the
        // module calls `ENDING` is never shadowed by it.
        fields.extend(quote!(ending: ::core::option::Option::Some(&__T3DD_ENDING),));
        quote! {
            static __T3DD_ENDING: #c::EndingDecl = #c::EndingDecl {
                done: #done,
                failed: #failed,
                answer: &#answer,
                after_pending: #after_pending,
            };
        }
    });
    fields.extend(shim_fields);
    quote! {
        {
            #ending
            static __T3DD_DECL: #c::CommandDecl = #c::CommandDecl {
                #fields
                ..#c::CommandDecl::new(
                    #name,
                    #summary,
                    <#args_ty as #r::Reflected>::TYPE_DESC,
                    <#result_ty as #r::Reflected>::TYPE_DESC,
                    #entry,
                )
            };
            &__T3DD_DECL
        }
    }
}

/// The checks that a dotted name follows the grammar of the names (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md`
/// §9.3), against the bounds, the segments and the verbs of `t3dd_command::grammar`, the one
/// copy of each rule: its length, its count of segments, each segment lower snake_case, and,
/// for a command, its verb.
fn name_checks(name: &LitStr, value: &str, what: &str, verb: bool) -> TokenStream {
    let r = reflect_crate();
    let span = name.span();
    let length = value.len();
    let count = value.split('.').count();
    let mut checks = check_at(
        span,
        &quote!(#length <= #r::NAME_MAX_BYTES),
        &format!(
            "the name of the {what} `{value}` is longer than `t3dd_command::grammar::NAME_MAX_BYTES`"
        ),
    );
    checks.extend(check_at(
        span,
        &quote!(#r::NAME_MIN_SEGMENTS <= #count),
        &format!(
            "the name of the {what} `{value}` has fewer segments than \
             `t3dd_command::grammar::NAME_MIN_SEGMENTS`: a domain, then {}",
            if verb {
                "its verb, `domain.verb` or `domain.verb_object`"
            } else {
                "its event, `domain.event` up to `domain.subdomain.subdomain.event`"
            }
        ),
    ));
    checks.extend(check_at(
        span,
        &quote!(#count <= #r::NAME_MAX_SEGMENTS),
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
        let last = value.rsplit('.').next().unwrap_or_default();
        checks.extend(check_at(
            span,
            &quote!(#r::is_verb_segment(#last)),
            &format!(
                "the last segment `{last}` of the {what} `{value}` is no verb of \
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

/// A path as it is written, `crate::MODULE_NAME`, for a documentation or a refusal.
fn path_text(path: &syn::Path) -> String {
    let segments: Vec<String> = path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect();
    let joined = segments.join("::");
    if path.leading_colon.is_some() {
        format!("::{joined}")
    } else {
        joined
    }
}

/// The check that `ty` is `Copy`, by the rule of the copy, its refusal written where the type
/// is: the arguments of a game action taken by reference (taken by value, the copy of the shim
/// checks them).
fn copy_check(ty: &Type, text: &str, label: &str) -> TokenStream {
    let rule = copy_rule(text, label);
    let copied = copied_at(ty);
    quote! {
        let _ = {
            #rule
            #copied::<#ty>
        };
    }
}

/// The summary of a command or a topic, against `SUMMARY_MAX_CHARS`.
fn summary_check(span: Span, summary: &str, what: &str) -> TokenStream {
    let r = reflect_crate();
    let chars = summary.chars().count();
    check_at(
        span,
        &quote!(#chars <= #r::SUMMARY_MAX_CHARS),
        &format!(
            "the summary of the {what} is longer than `t3dd_command::grammar::SUMMARY_MAX_CHARS` \
             characters: one line for an agent; say the rest in the paragraphs after it"
        ),
    )
}

/// The checks at compile time of one command. The starting values of its types are checked
/// by their own attributes, `#[command_args]` and `#[command_result]`, and by the registry.
fn command_checks(command: &Command) -> TokenStream {
    let (c, r) = (command_crate(), reflect_crate());
    let name = command.text.as_str();
    let attrs = &command.attrs;
    let mut checks = name_checks(&command.name, &command.text, "command", true);
    checks.extend(summary_check(
        command.function.span(),
        &command.description.summary,
        &format!("command `{name}`"),
    ));
    let args_ty = &command.params.args;
    let args_desc = quote!(<#args_ty as #r::Reflected>::TYPE_DESC);
    if let Some(gesture) = &attrs.gesture {
        checks.extend(segment_check(
            gesture,
            &format!(
                "the kind of gesture `{}` of the command `{name}` is outside `[a-z][a-z0-9_]*`",
                gesture.value()
            ),
        ));
        checks.extend(check_at(
            gesture.span(),
            &quote!(#r::has_field(#args_desc, #r::GESTURE_PHASE_FIELD)),
            &format!(
                "the gesture command `{name}` takes the argument \
                 `t3dd_command::grammar::GESTURE_PHASE_FIELD`, `phase`: a choice of `begin`, \
                 `update` and `end`, which opens, feeds and closes its step"
            ),
        ));
    }
    if let Some(field) = &attrs.switches_module {
        checks.extend(check_at(
            field.span(),
            &quote!(#r::has_field(#args_desc, #field)),
            &format!(
                "the command `{name}` switches the module its argument `{}` names: its arguments \
                 have no such field",
                field.value()
            ),
        ));
    }
    for field in attrs.lends_tracks.iter().flatten() {
        checks.extend(check_at(
            field.span(),
            &quote!(#r::has_field(#args_desc, #field)),
            &format!(
                "the command `{name}` needs the world of the track its argument `{}` names: its \
                 arguments have no such field",
                field.value()
            ),
        ));
    }
    let phase = attrs
        .gesture
        .as_ref()
        .map(|gesture| gesture_phase_check(command, gesture));
    if let Some((replaced_by, _)) = &attrs.deprecated {
        checks.extend(name_checks(
            replaced_by,
            &replaced_by.value(),
            &format!("replacement of `{name}`,"),
            true,
        ));
    }
    if command.play == PlayWord::Input {
        if !command.params.args_by_value {
            let (text, label) = copy_refusal(command, None);
            checks.extend(copy_check(args_ty, &text, label));
        }
        checks.extend(check_at(
            args_ty.span(),
            &quote!(::core::mem::size_of::<#args_ty>() <= #c::PLAY_ARGS_MAX_BYTES),
            &format!(
                "the arguments of the game action `{name}` are larger than \
                 `t3dd_command::PLAY_ARGS_MAX_BYTES` {COPY_RULE}"
            ),
        ));
        checks.extend(check_at(
            args_ty.span(),
            &quote!(!#r::takes_path_at_first_level(#args_desc)),
            &format!(
                "the game action `{name}` takes a path (command.path_in_play_input): a sound \
                 plays by a named event, an asset by its identity, never by a path"
            ),
        ));
    }
    quote! {
        const _: () = { #checks };
        #phase
    }
}

/// The check that the argument `phase` of a gesture command is a choice of `begin`, `update`
/// and `end`, in this order (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.3), by `grammar::is_gesture_phase` on the type
/// of the field. The type is read through a function that names the field, never called: a
/// constant function cannot follow the descriptor of a field to its type. It stands in a
/// constant of its own, so that a missing field still says the refusal of `has_field`; the
/// field is written `phase`, the name `grammar::GESTURE_PHASE_FIELD` that `has_field` checks.
fn gesture_phase_check(command: &Command, gesture: &LitStr) -> TokenStream {
    let r = reflect_crate();
    let name = &command.text;
    let args_ty = &command.params.args;
    let field = Ident::new("phase", gesture.span());
    let check = check_at(
        gesture.span(),
        &quote!(#r::is_gesture_phase(type_of_field(|args: &#args_ty| &args.#field))),
        &format!(
            "the argument `phase` of the gesture command `{name}` is a choice of `begin`, \
             `update` and `end`, in this order, without data: the boundary opens, feeds and \
             closes the gesture by its rank"
        ),
    );
    quote! {
        const _: () = {
            const fn type_of_field<A, T: #r::Reflected>(
                _field: fn(&A) -> &T,
            ) -> &'static #r::TypeDesc {
                T::TYPE_DESC
            }
            #check
        };
    }
}

/// Writes what a set adds to its module.
fn write_set(set: &SetAttrs, commands: &[Command], topics: &[Topic]) -> TokenStream {
    let c = command_crate();
    let r = reflect_crate();
    let mut written = TokenStream::new();
    let mut markers = Vec::with_capacity(commands.len());
    for command in commands {
        let marker = &command.marker;
        let Shims {
            code: shims,
            entry,
            fields,
        } = write_shims(command);
        let decl = write_decl(command, entry, fields);
        let checks = command_checks(command);
        let name = &command.name;
        let args_ty = &command.params.args;
        let result_ty = &command.params.result;
        // The visibility of the marker: the set's when it gathers its markers, else the
        // function's.
        let vis = if set.markers.is_some() {
            quote!(pub)
        } else {
            command.vis.to_token_stream()
        };
        let doc = format!(
            "The command `{}`: {}",
            command.text, command.description.summary
        );
        let name_doc = format!(
            "The name of the command, `{}`, written once in its declaration: what a message, a \
             surface or a test that names the command takes.",
            command.text
        );
        let ref_doc = format!(
            "The reference of the interface to `{}`, resolved by its name at each generation of \
             the catalogue.",
            command.text
        );
        // What `run_sent` plays, and only that (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.3): a game action, or a
        // `control` of scope `track`, outside a background job.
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
                const DECL: &'static #c::CommandDecl = #decl;
            }

            impl #marker {
                #[doc = #name_doc]
                pub const NAME: &'static str = #name;

                #[doc = #ref_doc]
                pub const REF: #c::CommandRef = #c::CommandRef::new(Self::NAME);
            }

            #sendable
            #input
            #shims
            #checks
        });
        markers.push(marker);
    }
    let mut topic_statics = Vec::with_capacity(topics.len());
    for (at, topic) in topics.iter().enumerate() {
        let static_name = &topic.static_name;
        let (alias, vis) = (&topic.alias, &topic.vis);
        let summary = LitStr::new(&topic.summary, alias.span());
        let (name, doc, mut checks) = match &topic.name {
            TextOrPath::Text(name) => (
                quote!(#name),
                format!("The topic `{}`: {}", topic.text, topic.summary),
                name_checks(name, &topic.text, "topic", false),
            ),
            TextOrPath::Declared(path) => (
                // The constant itself, checked at compile time by the rule the registry applies
                // when it freezes: the same grammar as a name written here.
                quote!(#path),
                format!("The topic that `{}` names: {}", topic.text, topic.summary),
                check_at(
                    path.span(),
                    &quote!(#c::grammar::check_topic_name(#path).is_ok()),
                    &format!(
                        "the topic that `{}` names is outside the grammar of names: \
                         `domain.event` up to `domain.subdomain.subdomain.event`, segments \
                         `[a-z][a-z0-9_]*` joined by dots, at most \
                         `t3dd_command::grammar::NAME_MAX_BYTES` bytes",
                        topic.text
                    ),
                ),
            ),
        };
        checks.extend(summary_check(
            alias.span(),
            &topic.summary,
            &format!("topic `{}`", topic.text),
        ));
        checks.extend(same_name_checks(topic, &topics[..at]));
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
                    #r::message!(
                        "a value is not of the types its command declares"
                    ),
                )
            }
        });
    }
    let (module, set_doc) = match &set.module {
        Some(TextOrPath::Text(module)) => {
            let check = segment_check(
                module,
                &format!(
                    "the module `{}` is outside `[a-z][a-z0-9_]*`: a module is named by one segment",
                    module.value()
                ),
            );
            written.extend(quote!(const _: () = { #check };));
            (
                Some(quote!(#r::ModuleName(#module))),
                format!(
                    "The commands and topics of the module `{}`: what its step `declare` gives the \
                     registry.",
                    module.value()
                ),
            )
        }
        Some(TextOrPath::Declared(path)) => {
            // The name is the declaration's, read where it is written: the set checks it as it
            // would a name written here, and its documentation names the constant.
            let shown = path_text(path);
            let check = check_at(
                path.span(),
                &quote!(#r::is_name_segment((#path).0)),
                &format!(
                    "the module that `{shown}` names is outside `[a-z][a-z0-9_]*`: a module is named \
                     by one segment"
                ),
            );
            written.extend(quote!(const _: () = { #check };));
            (
                Some(quote!(#path)),
                format!(
                    "The commands and topics of the module that `{shown}` names: what its step \
                     `declare` gives the registry."
                ),
            )
        }
        None => (
            None,
            "The commands and topics of the foundation: what its step `declare` gives the \
             registry."
                .to_owned(),
        ),
    };
    let module = optional(module);
    if set.markers.is_some() {
        written.extend(quote! {
            /// The marker of each command of the set, public: its name (`NAME`) and its
            /// reference (`REF`), which the crate re-exports once (`pub use …::markers::*`).
            pub mod markers {
                pub use super::{#(#markers),*};
            }
        });
    }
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
