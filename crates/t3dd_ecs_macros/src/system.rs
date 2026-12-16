//! `#[system(…)]`: the declaration of a system (docs/design/ecs.md §3.9, §4). The function
//! stays as it is; beside it, a `static` of its name in capitals holds its `SystemDecl`. The
//! body of the system lives in the block that makes the `static`, out of sight of the module
//! (its names start with `__`, which an author does not write, so that they shadow none of
//! the author's names the parameters use): a type that builds each parameter through its
//! trait `SystemNeed` (named by the type of the parameter, every lifetime made `'static`),
//! plans them, and takes them for a task to call the function. The macro reads no meaning in
//! the signature: what a parameter reads and writes is said by its trait.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, LitStr, Path, ReturnType, Signature, Token, Type};

use crate::names::{
    both, canonical, check_module, engine_check, flag, flag_at, is_segment, refuse_twice,
    segments_follow_grammar, text_of,
};
use crate::platform_math;

/// What `ecs.passes_refused` says of an exclusive system.
const PASSES_ON_EXCLUSIVE: &str = "an exclusive system is a barrier, one node: never in passes; \
                                   make it a parallel system, or take `passes` off";

/// What `ecs.passes_refused` says of a member of a family.
const PASSES_IN_FAMILY: &str = "a member of a family is cut by the passes of its family, with \
                                their budget: never in passes of its own; take it out of the \
                                family, or take `passes` off";

/// What `ecs.passes_refused` says of a key that breaks the grammar.
const PASSES_KEY_INVALID: &str = "the key of a setting is segments `[a-z][a-z0-9_]*` joined by \
                                  dots, a module and a name at least \
                                  (`ecs.spatial.depth_passes`)";

/// What `ecs.passes_refused` says of a key that breaks the grammar, with its code.
fn passes_key_refusal() -> String {
    format!("`passes` names the key of a setting (`ecs.passes_refused`): {PASSES_KEY_INVALID}")
}

/// What `ecs.family_on_exclusive` says.
const FAMILY_ON_EXCLUSIVE: &str = "an exclusive node is a barrier, never cut by a quota; take \
                                   it out of the family, or make it a parallel system";

/// The texts of the refusals that this derivation and a declaration written by hand both say,
/// by their names: written here once, read by the derivation and, through `refusal_text!`, by
/// `t3dd_ecs`.
const REFUSAL_TEXTS: &[(&str, &str)] = &[
    ("passes_on_exclusive", PASSES_ON_EXCLUSIVE),
    ("passes_in_family", PASSES_IN_FAMILY),
    ("passes_key_invalid", PASSES_KEY_INVALID),
    ("family_on_exclusive", FAMILY_ON_EXCLUSIVE),
];

/// `refusal_text!(<name>)`: the text of the refusal `name` of `REFUSAL_TEXTS`, as a literal.
pub(crate) fn refusal_text(input: TokenStream) -> syn::Result<TokenStream> {
    let name: syn::Ident = syn::parse2(input)?;
    let text = REFUSAL_TEXTS
        .iter()
        .find(|(known, _)| name == known)
        .map(|&(_, text)| text)
        .ok_or_else(|| {
            let known: Vec<String> = REFUSAL_TEXTS
                .iter()
                .map(|(known, _)| format!("`{known}`"))
                .collect();
            syn::Error::new(
                name.span(),
                format!("no refusal of this name; the names: {}", known.join(", ")),
            )
        })?;
    let text = LitStr::new(text, name.span());
    Ok(quote!(#text))
}

/// What `#[system(…)]` says.
#[derive(Default)]
struct Attrs {
    module: Option<LitStr>,
    name: Option<LitStr>,
    phase: Option<LitStr>,
    after: Vec<LitStr>,
    before: Vec<LitStr>,
    exclusive: Option<Span>,
    always: bool,
    predicted: Option<Span>,
    cosmetic: Option<Span>,
    derived: Option<Span>,
    family: Option<LitStr>,
    touches: Option<Vec<Path>>,
    destroys_with: Option<Vec<Path>>,
    /// The key of the setting of the count of passes.
    passes: Option<PassesKey>,
}

/// The key of the setting of the count of passes: written, or the path of the constant that
/// declares it (`passes = EcsSpatialSettings::DEPTH_PASSES_NAME`), so that the name is written
/// once, by its declaration.
enum PassesKey {
    Text(LitStr),
    Declared(Path),
}

impl PassesKey {
    fn span(&self) -> Span {
        match self {
            Self::Text(text) => text.span(),
            Self::Declared(path) => path.span(),
        }
    }
}

/// Reads the key of the passes, a text or a path, refused twice.
fn passes_key(slot: &mut Option<PassesKey>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot.is_some(), meta)?;
    if meta.input.peek(Token![=]) {
        let value = meta.value()?;
        if value.peek(LitStr) {
            *slot = Some(PassesKey::Text(value.parse()?));
            return Ok(());
        }
        if let Ok(path) = value.parse::<Path>() {
            *slot = Some(PassesKey::Declared(path));
            return Ok(());
        }
    }
    Err(meta.error(
        "`passes` takes a text or the path of its constant: write `passes = \"…\"` or \
         `passes = Settings::NAME`",
    ))
}

/// Reads `(A, B, …)`, the paths of types, refused twice; `()` is admitted and names no type.
fn types(slot: &mut Option<Vec<Path>>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot.is_some(), meta)?;
    if !meta.input.peek(syn::token::Paren) {
        let key = meta.path.require_ident()?;
        return Err(meta.error(format!(
            "`{key}` names types between parentheses: write `{key}(A, B)`, or `{key}()` for none"
        )));
    }
    let content;
    syn::parenthesized!(content in meta.input);
    let paths = Punctuated::<Path, Token![,]>::parse_terminated(&content)?;
    *slot = Some(paths.into_iter().collect());
    Ok(())
}

/// Reads a text, refused twice.
fn once(slot: &mut Option<LitStr>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot.is_some(), meta)?;
    *slot = Some(text_of(meta)?);
    Ok(())
}

impl Attrs {
    /// The attributes of the system.
    fn read(attr: TokenStream) -> syn::Result<Self> {
        let mut attrs = Self::default();
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("module") {
                once(&mut attrs.module, &meta)
            } else if meta.path.is_ident("name") {
                once(&mut attrs.name, &meta)
            } else if meta.path.is_ident("phase") {
                once(&mut attrs.phase, &meta)
            } else if meta.path.is_ident("after") {
                attrs.after.push(text_of(&meta)?);
                Ok(())
            } else if meta.path.is_ident("before") {
                attrs.before.push(text_of(&meta)?);
                Ok(())
            } else if meta.path.is_ident("exclusive") {
                flag_at(&mut attrs.exclusive, &meta)
            } else if meta.path.is_ident("always") {
                flag(&mut attrs.always, &meta)
            } else if meta.path.is_ident("predicted") {
                flag_at(&mut attrs.predicted, &meta)
            } else if meta.path.is_ident("cosmetic") {
                flag_at(&mut attrs.cosmetic, &meta)
            } else if meta.path.is_ident("derived") {
                flag_at(&mut attrs.derived, &meta)
            } else if meta.path.is_ident("family") {
                once(&mut attrs.family, &meta)
            } else if meta.path.is_ident("touches") {
                types(&mut attrs.touches, &meta)
            } else if meta.path.is_ident("destroys_with") {
                types(&mut attrs.destroys_with, &meta)
            } else if meta.path.is_ident("passes") {
                passes_key(&mut attrs.passes, &meta)
            } else {
                Err(meta.error(
                    "a system takes `module`, `name`, `phase`, `after`, `before`, `exclusive`, \
                     `always`, `predicted`, `cosmetic`, `derived`, `family`, `touches`, \
                     `destroys_with` and `passes`",
                ))
            }
        });
        syn::parse::Parser::parse2(parser, attr)?;
        attrs.check()?;
        Ok(attrs)
    }

    /// The classes that cannot hold together, an exclusive system in a family, and the name
    /// of the family: each refused on the keys in cause, both underlined.
    fn check(&self) -> syn::Result<()> {
        let classes = |(first, here): (&str, Span), (second, there): (&str, Span), why: &str| {
            let message = format!("a system is never both `{first}` and `{second}`: {why}");
            Err(both(here, there, &message))
        };
        if let (Some(cosmetic), Some(predicted)) = (self.cosmetic, self.predicted) {
            return classes(
                ("cosmetic", cosmetic),
                ("predicted", predicted),
                "what is local to each machine is never replayed; take one of the two off",
            );
        }
        if let (Some(cosmetic), Some(derived)) = (self.cosmetic, self.derived) {
            return classes(
                ("cosmetic", cosmetic),
                ("derived", derived),
                "a type `cosmetic` is of the role `runtime`, so it would write no type; take one \
                 of the two off",
            );
        }
        // What an exclusive system writes is not declared: no rule of a class could be checked.
        let undeclared = "what an exclusive system writes is not declared, so no rule of its \
                          class could be checked; make it a parallel system, or take the class off";
        if let (Some(exclusive), Some(cosmetic)) = (self.exclusive, self.cosmetic) {
            return classes(("exclusive", exclusive), ("cosmetic", cosmetic), undeclared);
        }
        if let (Some(exclusive), Some(derived)) = (self.exclusive, self.derived) {
            return classes(("exclusive", exclusive), ("derived", derived), undeclared);
        }
        if let (Some(exclusive), Some(family)) = (self.exclusive, &self.family) {
            let message = format!(
                "an exclusive system is never in a family (`ecs.family_on_exclusive`): \
                 {FAMILY_ON_EXCLUSIVE}"
            );
            return Err(both(exclusive, family.span(), &message));
        }
        self.check_passes()?;
        if let Some(family) = &self.family
            && !is_segment(&family.value())
        {
            return Err(syn::Error::new(
                family.span(),
                "the name of a family is a name key (`base.name_key_invalid`): one segment \
                 `[a-z][a-z0-9_]*`, without a dot (`npc_decide`, never `npc.decide`)",
            ));
        }
        Ok(())
    }
}

impl Attrs {
    /// A system in passes (`ecs.passes_refused`): never exclusive nor in a family, its key a
    /// key of setting; the setting itself is judged when the graph is compiled.
    fn check_passes(&self) -> syn::Result<()> {
        let Some(passes) = &self.passes else {
            return Ok(());
        };
        if let Some(exclusive) = self.exclusive {
            let message = format!("{PASSES_ON_EXCLUSIVE} (`ecs.passes_refused`)");
            return Err(both(exclusive, passes.span(), &message));
        }
        if let Some(family) = &self.family {
            let message = format!("{PASSES_IN_FAMILY} (`ecs.passes_refused`)");
            return Err(both(family.span(), passes.span(), &message));
        }
        // A key written is judged here; a key declared elsewhere, by the constant the expansion
        // writes, with the same words.
        if let PassesKey::Text(text) = passes
            && !t3dd_base::is_dotted_name(&text.value())
        {
            return Err(syn::Error::new(text.span(), passes_key_refusal()));
        }
        Ok(())
    }
}

/// Refuses what makes a function more than a plain one: a system is called, and its call is
/// its work (an `async` function would make a task that nothing runs).
fn check_plain(sig: &Signature) -> syn::Result<()> {
    let refused = |span, what: &str| {
        Err(syn::Error::new(
            span,
            format!("a system is a plain function: no `{what}`"),
        ))
    };
    if let Some(token) = &sig.asyncness {
        return refused(token.span(), "async");
    }
    // The qualifier is named by its own text: `safe` or the other.
    if let syn::Safety::Safe(_) | syn::Safety::Unsafe(_) = &sig.safety {
        let qualifier = &sig.safety;
        return refused(qualifier.span(), &quote!(#qualifier).to_string());
    }
    if let Some(abi) = &sig.abi {
        return refused(abi.span(), "extern");
    }
    if let Some(variadic) = &sig.variadic {
        return refused(variadic.span(), "...");
    }
    Ok(())
}

/// The name of a constraint of order or of a phase: a stable name, or a segment for a set.
fn check_order(names: &[LitStr]) -> syn::Result<()> {
    for name in names {
        let value = name.value();
        if !segments_follow_grammar(&value) {
            return Err(syn::Error::new(
                name.span(),
                "a constraint of order names a system (`module.system`) or a set (one segment \
                 `[a-z][a-z0-9_]*`)",
            ));
        }
    }
    Ok(())
}

/// The expansion.
pub(crate) fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let attrs = Attrs::read(attr)?;
    let function: ItemFn = syn::parse2(item)?;
    check_plain(&function.sig)?;
    let ident = &function.sig.ident;
    // A raw name (`r#move`) is named without its prefix.
    let plain = ident.unraw().to_string();
    let module = attrs.module.as_ref().ok_or_else(|| {
        syn::Error::new(
            Span::call_site(),
            "a system names its module: `#[system(module = \"physics\")]`",
        )
    })?;
    let module_text = module.value();
    check_module(&module_text, module.span())?;
    let name = match &attrs.name {
        Some(name) => {
            let value = name.value();
            let in_module = value
                .strip_prefix(module_text.as_str())
                .is_some_and(|rest| rest.starts_with('.'));
            if !segments_follow_grammar(&value) || !in_module {
                return Err(syn::Error::new(
                    name.span(),
                    "the stable name of a system is `module.system`, starting with its module",
                ));
            }
            value
        }
        None => {
            let value = format!("{module_text}.{plain}");
            if !segments_follow_grammar(&value) {
                return Err(syn::Error::new(
                    ident.span(),
                    "the name of the function makes the stable name `module.function`: one \
                     segment `[a-z][a-z0-9_]*`",
                ));
            }
            value
        }
    };
    check_order(&attrs.after)?;
    check_order(&attrs.before)?;
    if let Some(phase) = &attrs.phase
        && !is_segment(&phase.value())
    {
        return Err(syn::Error::new(
            phase.span(),
            "a phase is one segment `[a-z][a-z0-9_]*`, named by the template of the step",
        ));
    }
    if !function.sig.generics.params.is_empty() {
        return Err(syn::Error::new(
            function.sig.generics.span(),
            "a system has no parameter of type nor of lifetime: its lifetimes are elided",
        ));
    }
    let fallible = !matches!(function.sig.output, ReturnType::Default);
    let vis = &function.vis;
    let decl = format_ident!("{}", plain.to_uppercase(), span = ident.span());
    let after = attrs.after.iter();
    let before = attrs.before.iter();
    let phase = attrs.phase.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |phase| quote!(::core::option::Option::Some(::t3dd_ecs::PhaseName(#phase))),
    );
    let exclusive = attrs.exclusive.is_some();
    let always = attrs.always;
    if attrs.predicted.is_some() {
        platform_math::refuse_in(&function.block)?;
    }
    let (build, body) = if exclusive {
        exclusive_parts(&function, &decl, &name, fallible)?
    } else {
        parallel_parts(&function, &decl, &name, fallible)?
    };
    // The names checked again in constants, with the engine's grammar.
    let support = quote!(::t3dd_ecs::__support);
    let mut checks = engine_check(
        module.span(),
        &quote!(#support::is_name_segment(#module)),
        "the name of a module is one segment of the engine's grammar",
    );
    let name_span = attrs.name.as_ref().map_or(ident.span(), LitStr::span);
    checks.extend(engine_check(
        name_span,
        &quote!(#support::is_stable_name(#name)),
        "the stable name of a system follows the engine's grammar",
    ));
    for order in attrs.after.iter().chain(&attrs.before) {
        checks.extend(engine_check(
            order.span(),
            &quote!(#support::is_stable_name(#order) || #support::is_name_segment(#order)),
            "a constraint of order follows the engine's grammar",
        ));
    }
    if let Some(phase) = &attrs.phase {
        checks.extend(engine_check(
            phase.span(),
            &quote!(#support::is_name_segment(#phase)),
            "a phase is one segment of the engine's grammar",
        ));
    }
    if let Some(family) = &attrs.family {
        checks.extend(engine_check(
            family.span(),
            &quote!(#support::is_name_key(#family)),
            "the name of a family is a name key (`base.name_key_invalid`): one segment of the \
             engine's grammar, of `NAME_KEY_MAX_BYTES` bytes at most",
        ));
    }
    let predicted = attrs.predicted.is_some();
    let cosmetic = attrs.cosmetic.is_some();
    let derived = attrs.derived.is_some();
    // What a system `cosmetic` or `derived` touches and destroys with is of its class: each
    // type where it is written, by the rule its building reads too (amendment 24 point 39 (a),
    // (b)). Nothing is written for a system of neither class.
    if cosmetic || derived {
        let classes = quote! {
            ::t3dd_ecs::SystemClasses {
                predicted: #predicted,
                cosmetic: #cosmetic,
                derived: #derived,
            }
        };
        let reached = attrs.touches.iter().chain(&attrs.destroys_with).flatten();
        for path in reached {
            checks.extend(quote_spanned! {path.span()=>
                const _: () = ::t3dd_ecs::__support::refuse_reach(
                    #classes,
                    <#path as ::t3dd_ecs::Component>::DECL,
                );
            });
        }
    }
    let family = attrs.family.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |family| quote!(::core::option::Option::Some(#family)),
    );
    let touches = declared_types(attrs.touches.as_deref());
    let destroys_with = declared_types(attrs.destroys_with.as_deref());
    let passes = match &attrs.passes {
        None => quote!(::core::option::Option::None),
        Some(PassesKey::Text(text)) => quote!(::core::option::Option::Some(#text)),
        Some(PassesKey::Declared(path)) => {
            checks.extend(engine_check(
                path.span(),
                &quote!(#support::is_dotted_name(#path)),
                &passes_key_refusal(),
            ));
            quote!(::core::option::Option::Some(#path))
        }
    };
    let decl_doc = format!("The declaration of the system `{name}`.");
    Ok(quote! {
        #function

        #[doc = #decl_doc]
        #vis static #decl: ::t3dd_ecs::SystemDecl = {
            #checks
            #body

            ::t3dd_ecs::SystemDecl {
                name: #name,
                module: #module,
                build: #build,
                exclusive: #exclusive,
                always: #always,
                order: &[
                    #(::t3dd_ecs::SystemOrder::After(#after),)*
                    #(::t3dd_ecs::SystemOrder::Before(#before),)*
                ],
                phase: #phase,
                classes: ::t3dd_ecs::SystemClasses {
                    predicted: #predicted,
                    cosmetic: #cosmetic,
                    derived: #derived,
                },
                family: #family,
                touches: #touches,
                destroys_with: #destroys_with,
                passes: #passes,
            }
        };
    })
}

/// The declarations of the types of `paths`, each checked a component where it is written;
/// `None` when the attribute is not given.
fn declared_types(paths: Option<&[Path]>) -> TokenStream {
    match paths {
        None => quote!(::core::option::Option::None),
        Some(paths) => {
            let decls = paths.iter().map(|path| {
                quote_spanned! {path.span()=> <#path as ::t3dd_ecs::Component>::DECL }
            });
            quote!(::core::option::Option::Some(&[#(#decls,)*]))
        }
    }
}

/// The call of the function on `arguments`: its result when it returns one, `Ok(())` after it
/// otherwise. A result of another type is named at the type the function returns.
fn call_function(function: &ItemFn, arguments: &TokenStream, fallible: bool) -> TokenStream {
    let ident = &function.sig.ident;
    match &function.sig.output {
        ReturnType::Type(_, ty) if fallible => quote_spanned! {ty.span()=>
            #ident(#arguments)
        },
        _ => quote!({
            #ident(#arguments);
            ::core::result::Result::Ok(())
        }),
    }
}

/// The build and the body of a parallel system: a type, in the block of the `static`, whose
/// states are those of its parameters.
fn parallel_parts(
    function: &ItemFn,
    decl: &syn::Ident,
    name: &str,
    fallible: bool,
) -> syn::Result<(TokenStream, TokenStream)> {
    let mut types: Vec<Type> = Vec::new();
    for input in &function.sig.inputs {
        match input {
            FnArg::Typed(typed) => types.push(canonical(&typed.ty)),
            FnArg::Receiver(receiver) => {
                return Err(syn::Error::new(
                    receiver.span(),
                    "a system is a free function: no `self`",
                ));
            }
        }
    }
    let need = quote!(::t3dd_ecs::SystemNeed);
    let support = quote!(::t3dd_ecs::__support);
    let ranks: Vec<_> = (0..types.len()).map(syn::Index::from).collect();
    let takes: Vec<_> = (0..types.len())
        .map(|at| format_ident!("need_{at}"))
        .collect();
    // Each type checked where it is written: a type that is not a parameter is named there.
    let builds = types.iter().map(|ty| {
        quote_spanned! {ty.span()=> <#ty as #need>::build(need)? }
    });
    let call = call_function(function, &quote!(#(#takes),*), fallible);
    let build = quote!(#support::build_system::<__SystemBody>);
    let body = quote! {
        struct __SystemBody;

        impl #support::SystemBody for __SystemBody {
            type States = (#(<#types as #need>::State,)*);

            fn decl() -> &'static ::t3dd_ecs::SystemDecl {
                &#decl
            }

            fn build(
                need: &mut #support::NeedBuild<'_>,
            ) -> ::core::result::Result<Self::States, ::t3dd_ecs::EcsError> {
                let _ = &need;
                ::core::result::Result::Ok((#(#builds,)*))
            }

            fn plan(
                states: &mut Self::States,
                plan: &mut #support::NeedPlan<'_>,
            ) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
                #(<#types as #need>::plan(&mut states.#ranks, plan)?;)*
                let _ = (states, plan);
                ::core::result::Result::Ok(())
            }

            fn gate(states: &Self::States, plan: &#support::NeedPlan<'_>) -> bool {
                let _ = (states, plan);
                true #(&& <#types as #need>::gate(&states.#ranks, plan))*
            }

            fn open_or_on_cadence(
                states: &Self::States,
                plan: &#support::NeedPlan<'_>,
            ) -> bool {
                let _ = (states, plan);
                true #(&& <#types as #need>::open_or_on_cadence(&states.#ranks, plan))*
            }

            fn reopens_at(
                states: &Self::States,
                plan: &#support::NeedPlan<'_>,
            ) -> ::core::option::Option<#support::SimInstant> {
                let _ = (states, plan);
                #support::latest_reopening(&[#((
                    <#types as #need>::gate(&states.#ranks, plan),
                    <#types as #need>::reopens_at(&states.#ranks, plan),
                )),*])
            }

            fn asks_run(states: &Self::States, plan: &#support::NeedPlan<'_>) -> bool {
                let _ = (states, plan);
                false #(|| <#types as #need>::asks_run(&states.#ranks, plan))*
            }

            fn run(
                states: &Self::States,
                ctx: &#support::RunCtx<'_, '_>,
            ) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
                let _zone = #support::cpu_zone!(#name);
                let _ = (states, ctx);
                #(let #takes = <#types as #need>::fetch(&states.#ranks, ctx)?;)*
                #call
            }
        }
    };
    Ok((build, body))
}

/// The build of an exclusive system: it takes `&mut World` alone.
fn exclusive_parts(
    function: &ItemFn,
    decl: &syn::Ident,
    name: &str,
    fallible: bool,
) -> syn::Result<(TokenStream, TokenStream)> {
    let world_ty = match function.sig.inputs.first() {
        Some(FnArg::Typed(typed)) if function.sig.inputs.len() == 1 => &typed.ty,
        _ => {
            return Err(syn::Error::new(
                function.sig.inputs.span(),
                "an exclusive system takes the world alone: `world: &mut World`",
            ));
        }
    };
    let support = quote!(::t3dd_ecs::__support);
    // The world given where the parameter is written: a parameter of another type is named
    // there.
    let world = quote_spanned! {world_ty.span()=> world};
    let call = call_function(function, &world, fallible);
    let build = quote!(__build_exclusive);
    let body = quote! {
        fn __build_exclusive(
            setup: &::t3dd_ecs::SystemSetup<'_>,
        ) -> ::core::result::Result<::t3dd_ecs::BuiltSystem, ::t3dd_ecs::EcsError> {
            #support::build_exclusive(setup, &#decl, __run_exclusive)
        }

        fn __run_exclusive(world: &mut ::t3dd_ecs::World) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
            let _zone = #support::cpu_zone!(#name);
            #call
        }
    };
    Ok((build, body))
}
