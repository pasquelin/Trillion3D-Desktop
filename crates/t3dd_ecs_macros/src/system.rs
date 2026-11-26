//! `#[system(…)]`: the declaration of a system (docs/design/ecs.md §3.9, §4). The function
//! stays as it is; beside it, a `static` of its name in capitals holds its `SystemDecl`. The
//! body of the system lives in the block that makes the `static`, out of sight of the module
//! (its names start with `__`, which an author does not write, so that they shadow none of
//! the author's names the parameters use): a type that builds each parameter through its trait `SystemNeed` (named by the type of the
//! parameter, every lifetime made `'static`), plans them, and takes them for a task to call
//! the function. The macro reads no meaning in the signature: what a parameter reads and
//! writes is said by its trait.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, LitStr, ReturnType, Signature, Type};

use crate::names::{
    canonical, check_module, engine_check, flag, is_segment, is_stable_name, refuse_twice,
};

/// What `#[system(…)]` says.
#[derive(Default)]
struct Attrs {
    module: Option<LitStr>,
    name: Option<LitStr>,
    phase: Option<LitStr>,
    after: Vec<LitStr>,
    before: Vec<LitStr>,
    exclusive: bool,
    always: bool,
}

/// Reads `= "…"`.
fn text(meta: &ParseNestedMeta) -> syn::Result<LitStr> {
    meta.value()?.parse()
}

/// Reads a text, refused twice.
fn once(slot: &mut Option<LitStr>, meta: &ParseNestedMeta) -> syn::Result<()> {
    refuse_twice(slot, meta)?;
    *slot = Some(text(meta)?);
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
                attrs.after.push(text(&meta)?);
                Ok(())
            } else if meta.path.is_ident("before") {
                attrs.before.push(text(&meta)?);
                Ok(())
            } else if meta.path.is_ident("exclusive") {
                flag(&mut attrs.exclusive, &meta)
            } else if meta.path.is_ident("always") {
                flag(&mut attrs.always, &meta)
            } else {
                Err(meta.error(
                    "a system takes `module`, `name`, `phase`, `after`, `before`, `exclusive` \
                     and `always`",
                ))
            }
        });
        syn::parse::Parser::parse2(parser, attr)?;
        Ok(attrs)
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
        if !is_stable_name(&value) && !is_segment(&value) {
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
            if !is_stable_name(&value) || !in_module {
                return Err(syn::Error::new(
                    name.span(),
                    "the stable name of a system is `module.system`, starting with its module",
                ));
            }
            value
        }
        None => {
            let value = format!("{module_text}.{plain}");
            if !is_stable_name(&value) {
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
    // A `cfg` that takes the function away takes its declaration with it.
    let conditions = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr"));
    let after = attrs.after.iter();
    let before = attrs.before.iter();
    let phase = attrs.phase.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |phase| quote!(::core::option::Option::Some(::t3dd_ecs::PhaseName(#phase))),
    );
    let exclusive = attrs.exclusive;
    let always = attrs.always;
    let (build, body) = if exclusive {
        exclusive_parts(&function, &name, module, fallible)?
    } else {
        parallel_parts(&function, &name, module, always, fallible)?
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
    let decl_doc = format!("The declaration of the system `{name}`.");
    Ok(quote! {
        #function

        #(#conditions)*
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
            }
        };
    })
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
    name: &str,
    module: &LitStr,
    always: bool,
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
            const NAME: &'static str = #name;
            const MODULE: &'static str = #module;
            const ALWAYS: bool = #always;
            type States = (#(<#types as #need>::State,)*);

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
    name: &str,
    module: &LitStr,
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
            #support::build_exclusive(setup, #name, #module, __run_exclusive)
        }

        fn __run_exclusive(world: &mut ::t3dd_ecs::World) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
            let _zone = #support::cpu_zone!(#name);
            #call
        }
    };
    Ok((build, body))
}
