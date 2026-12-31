//! The expansions read as text: what each macro refuses, with its message, and what it writes
//! where (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9, precision 24). The refusals of the compiler itself (a type
//! that is not a parameter, a field without `SameBits`, a type `authored` without `Clone`) are
//! examples of the documentation of `t3dd_ecs::stage`, checked by their error code.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, File, Item};

/// The message of the refusal of `expansion`, or a panic when it was not refused.
pub(super) fn refused(expansion: syn::Result<TokenStream>) -> String {
    match expansion {
        Ok(tokens) => panic!("not refused: {tokens}"),
        Err(error) => error.to_string(),
    }
}

/// The expansion of `#[system(attr)]` on `item`.
fn system(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    crate::system::expand(attr, item)
}

/// The expansion of `#[derive(Component)]` on `input`.
pub(super) fn component(input: TokenStream) -> syn::Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    crate::component::derive(&input)
}

/// The items an expansion writes in the module of its author.
fn module_items(tokens: TokenStream) -> Vec<Item> {
    match syn::parse2::<File>(tokens) {
        Ok(file) => file.items,
        Err(error) => panic!("not a list of items: {error}"),
    }
}

#[test]
fn a_system_is_a_plain_function() {
    let module = quote!(module = "ai");
    let message = refused(system(
        module.clone(),
        quote!(
            async fn think() {}
        ),
    ));
    assert!(
        message.contains("plain function") && message.contains("async"),
        "{message}"
    );
    // A qualifier of safety, put on the function by its syntax tree (the source cannot write
    // the word, which the conformity refuses out of a comment), named by its own text.
    let mut function: syn::ItemFn = match syn::parse2(quote!(
        fn think() {}
    )) {
        Ok(function) => function,
        Err(error) => panic!("{error}"),
    };
    function.sig.safety = syn::Safety::Unsafe(Default::default());
    let qualifier = &function.sig.safety;
    let word = quote!(#qualifier).to_string();
    let message = refused(system(module.clone(), quote!(#function)));
    assert!(
        message.contains(&format!("plain function: no `{word}`")),
        "{message}"
    );
    let message = refused(system(
        module.clone(),
        quote!(
            extern "C" fn think() {}
        ),
    ));
    assert!(message.contains("extern"), "{message}");
    assert!(
        system(
            module,
            quote!(
                fn think() {}
            )
        )
        .is_ok()
    );
}

#[test]
fn a_system_writes_its_function_and_its_static_only() {
    // Two names that a body named after the function would make the same, and an author's own
    // type of the name such a body would take.
    for function in [
        quote!(
            fn move_1() {}
        ),
        quote!(
            fn move1() {}
        ),
    ] {
        let items = module_items(system(quote!(module = "flock"), function).unwrap_or_default());
        assert_eq!(items.len(), 2);
        assert!(matches!(items.first(), Some(Item::Fn(_))));
        assert!(matches!(items.get(1), Some(Item::Static(_))));
    }
    let exclusive = system(
        quote!(module = "flock", exclusive),
        quote!(
            fn tidy(world: &mut World) {}
        ),
    );
    assert_eq!(module_items(exclusive.unwrap_or_default()).len(), 2);
}

#[test]
fn a_raw_name_is_named_without_its_prefix() {
    let tokens = system(
        quote!(module = "physics", name = "physics.move_all"),
        quote!(
            fn r#move() {}
        ),
    );
    let items = module_items(tokens.unwrap_or_default());
    let Some(Item::Static(decl)) = items.get(1) else {
        panic!("no static");
    };
    assert_eq!(decl.ident, "MOVE");
    // Without a name, the stable name is made of the name without its prefix.
    let tokens = system(
        quote!(module = "physics"),
        quote!(
            fn r#move() {}
        ),
    );
    assert!(
        tokens
            .unwrap_or_default()
            .to_string()
            .contains("\"physics.move\"")
    );
}

#[test]
fn chunks_are_refused_on_authored_and_replicated() {
    for attrs in [
        quote!(#[component(role = "authored", tracking = "chunks")]),
        quote!(#[component(replicated, tracking = "chunks")]),
    ] {
        let message = refused(component(quote! {
            #attrs
            struct Health(u32);
        }));
        assert!(
            message.contains("`tracking = \"chunks\"` is refused"),
            "{message}"
        );
    }
}

#[test]
fn a_tracking_written_is_written_in_the_declaration() {
    // Written, the tracking by block is said in the declaration: a default the build changes
    // never changes it (`013-surface-de-commande.md` precision 25 point 6). Not written, the default of the build holds.
    // A derivation refused fails the test: an empty text would pass the case not written.
    let declared = |attrs: TokenStream| match component(quote! {
        #attrs
        struct Health(u32);
    }) {
        Ok(tokens) => tokens.to_string(),
        Err(error) => panic!("refused: {error}"),
    };
    let chunks = declared(quote!(#[component(tracking = "chunks")]));
    assert!(
        chunks.contains("with_tracking (:: t3dd_ecs :: Tracking :: Chunks)"),
        "{chunks}"
    );
    let rows = declared(quote!(#[component(tracking = "rows")]));
    assert!(
        rows.contains("with_tracking (:: t3dd_ecs :: Tracking :: Rows)"),
        "{rows}"
    );
    let unsaid = declared(quote!());
    assert!(!unsaid.contains("with_tracking"), "{unsaid}");
}

#[test]
fn every_event_attribute_is_read() {
    let input: DeriveInput = match syn::parse2(quote! {
        #[event()]
        #[event(anything)]
        struct Hit;
    }) {
        Ok(input) => input,
        Err(error) => panic!("{error}"),
    };
    let message = refused(crate::decls::derive_event(&input));
    assert!(message.contains("takes `presentation`"), "{message}");
}

#[test]
fn a_set_takes_any_word_for_its_module() {
    for module in [quote!(match), quote!(r#match)] {
        let tokens = crate::set::expand(quote!(#module: Level)).unwrap_or_default();
        assert!(tokens.to_string().contains("\"match\""), "{tokens}");
    }
}

#[test]
fn a_grouping_takes_two_lifetimes() {
    let input: DeriveInput = match syn::parse2(quote! {
        struct Spawning<'w, 'x> {
            writer: &'w mut DeferredWriter<'x>,
        }
    }) {
        Ok(input) => input,
        Err(error) => panic!("{error}"),
    };
    let tokens = crate::needs::derive(&input).unwrap_or_default().to_string();
    assert!(tokens.contains("Spawning < 'a , 'b >"), "{tokens}");
    let three: DeriveInput = match syn::parse2(quote! {
        struct Three<'a, 'b, 'c> {
            writer: &'a mut DeferredWriter<'b>,
        }
    }) {
        Ok(input) => input,
        Err(error) => panic!("{error}"),
    };
    let message = refused(crate::needs::derive(&three));
    let bound = format!("{} lifetimes at most", crate::needs::GROUPING_LIFETIMES);
    assert!(message.contains(&bound), "{message}");
}
