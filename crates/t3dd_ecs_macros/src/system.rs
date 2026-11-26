//! `#[system(…)]`: the declaration of a system (docs/design/ecs.md §3.9, §4). The function
//! stays as it is; beside it, a `static` of its name in capitals holds its `SystemDecl`, and a
//! hidden type is its body: it builds each parameter through its trait `SystemNeed` (named by
//! the type of the parameter, every lifetime made `'static`), plans them, and takes them for a
//! task to call the function. The macro reads no meaning in the signature: what a parameter
//! reads and writes is said by its trait.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, LitStr, ReturnType, Type};

use crate::names::{canonical, is_segment, is_stable_name};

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

/// Reads a flag, refused twice.
fn flag(slot: &mut bool, meta: &ParseNestedMeta) -> syn::Result<()> {
    if *slot {
        return Err(meta.error("this key is given twice"));
    }
    *slot = true;
    Ok(())
}

/// Reads a text, refused twice.
fn once(slot: &mut Option<LitStr>, meta: &ParseNestedMeta) -> syn::Result<()> {
    if slot.is_some() {
        return Err(meta.error("this key is given twice"));
    }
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

/// `snake_case` as `CamelCase`: the name of the hidden body of a system.
fn camel(snake: &str) -> String {
    snake
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect()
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
    let ident = &function.sig.ident;
    let module = attrs.module.as_ref().ok_or_else(|| {
        syn::Error::new(
            Span::call_site(),
            "a system names its module: `#[system(module = \"physics\")]`",
        )
    })?;
    let module_text = module.value();
    if !is_segment(&module_text) {
        return Err(syn::Error::new(
            module.span(),
            "the name of a module is one segment `[a-z][a-z0-9_]*`",
        ));
    }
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
            let value = format!("{module_text}.{ident}");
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
    let fallible = match &function.sig.output {
        ReturnType::Default => false,
        ReturnType::Type(_, _) => true,
    };
    let vis = &function.vis;
    let decl = format_ident!("{}", ident.to_string().to_uppercase());
    let body = format_ident!("{}System", camel(&ident.to_string()));
    let after = attrs.after.iter();
    let before = attrs.before.iter();
    let phase = attrs.phase.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |phase| quote!(::core::option::Option::Some(::t3dd_ecs::PhaseName(#phase))),
    );
    let exclusive = attrs.exclusive;
    let always = attrs.always;
    let (build, extra) = if exclusive {
        exclusive_parts(&function, &name, module, fallible)?
    } else {
        parallel_parts(&function, &name, module, always, &body, fallible)?
    };
    let decl_doc = format!("The declaration of the system `{name}`.");
    Ok(quote! {
        #function

        #[doc = #decl_doc]
        #vis static #decl: ::t3dd_ecs::SystemDecl = ::t3dd_ecs::SystemDecl {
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
        };

        #extra
    })
}

/// The build and the body of a parallel system: a hidden type whose states are those of its
/// parameters.
fn parallel_parts(
    function: &ItemFn,
    name: &str,
    module: &LitStr,
    always: bool,
    body: &syn::Ident,
    fallible: bool,
) -> syn::Result<(TokenStream, TokenStream)> {
    let ident = &function.sig.ident;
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
    let call = if fallible {
        quote!(#ident(#(#takes),*))
    } else {
        quote!({
            #ident(#(#takes),*);
            ::core::result::Result::Ok(())
        })
    };
    let build = quote!(#support::build_system::<#body>);
    let extra = quote! {
        #[doc(hidden)]
        struct #body;

        impl #support::SystemBody for #body {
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
    Ok((build, extra))
}

/// The build of an exclusive system: it takes `&mut World` alone.
fn exclusive_parts(
    function: &ItemFn,
    name: &str,
    module: &LitStr,
    fallible: bool,
) -> syn::Result<(TokenStream, TokenStream)> {
    let ident = &function.sig.ident;
    if function.sig.inputs.len() != 1 {
        return Err(syn::Error::new(
            function.sig.inputs.span(),
            "an exclusive system takes the world alone: `world: &mut World`",
        ));
    }
    let support = quote!(::t3dd_ecs::__support);
    let run = format_ident!("{}_exclusive_run", ident);
    let build_fn = format_ident!("{}_exclusive_build", ident);
    let call = if fallible {
        quote!(#ident(world))
    } else {
        quote!({
            #ident(world);
            ::core::result::Result::Ok(())
        })
    };
    let build = quote!(#build_fn);
    let extra = quote! {
        #[doc(hidden)]
        fn #build_fn(
            setup: &::t3dd_ecs::SystemSetup<'_>,
        ) -> ::core::result::Result<::t3dd_ecs::BuiltSystem, ::t3dd_ecs::EcsError> {
            #support::build_exclusive(setup, #name, #module, #run)
        }

        #[doc(hidden)]
        fn #run(world: &mut ::t3dd_ecs::World) -> ::core::result::Result<(), ::t3dd_ecs::EcsError> {
            let _zone = #support::cpu_zone!(#name);
            #call
        }
    };
    Ok((build, extra))
}
