//! The attributes of lot L6b read as text (docs/design/ecs.md §3.9, §3.17.1, §3.18 to §3.22,
//! amendment 24): what each writes in its declaration, and what each refuses, with its message.
//! The refusals of the compiler itself (a type `predicted` that is not `Copy`, a type of the
//! interface predicted, a name of a family too long) are examples of the documentation of
//! `t3dd_ecs::stage`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::DeriveInput;

/// The message of the refusal of `expansion`, or a panic when it was not refused.
fn refused(expansion: syn::Result<TokenStream>) -> String {
    match expansion {
        Ok(tokens) => panic!("not refused: {tokens}"),
        Err(error) => error.to_string(),
    }
}

/// The expansion of `#[derive(Component)]` on `input`.
fn component(input: TokenStream) -> syn::Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    crate::component::derive(&input)
}

/// The expansion of `#[derive(Component)]` on `input`, as text; a panic when it is refused.
fn component_text(input: TokenStream) -> String {
    match component(input) {
        Ok(tokens) => tokens.to_string(),
        Err(error) => panic!("refused: {error}"),
    }
}

/// The expansion of `#[system(attr)]` on `item`, as text; a panic when it is refused.
fn system_text(attr: TokenStream, item: TokenStream) -> String {
    match crate::system::expand(attr, item) {
        Ok(tokens) => tokens.to_string(),
        Err(error) => panic!("refused: {error}"),
    }
}

/// The input of a derivation.
fn input(tokens: TokenStream) -> DeriveInput {
    match syn::parse2(tokens) {
        Ok(input) => input,
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn each_attribute_of_a_component_is_written_in_its_declaration() {
    for (attrs, written) in [
        (quote!(#[component(predicted)]), ". predicted ()"),
        (quote!(#[component(cosmetic)]), ". cosmetic ()"),
        (
            quote!(#[component(derived)]),
            ". with_role (:: t3dd_ecs :: Role :: Derived)",
        ),
        (
            quote!(#[component(group_key)]),
            ". with_group_key :: < Zone > ()",
        ),
        (
            quote!(#[component(relation(targets = "many", on_target_destroyed = "keep_dangling"))]),
            "on_target_destroyed : :: t3dd_ecs :: OnTargetDestroyed :: KeepDangling",
        ),
        (
            quote!(#[component(relation(targets = "one", on_target_destroyed = "destroy_source", ordered))]),
            ". with_ordered_relation :: < Zone > (:: t3dd_ecs :: RelationTargets :: One , :: t3dd_ecs :: OnTargetDestroyed :: DestroySource)",
        ),
    ] {
        let text = component_text(quote! {
            #attrs
            struct Zone(u32);
        });
        assert!(text.contains(written), "{written}: {text}");
    }
    // A type `predicted` is checked at the type: `Copy`, and not of the interface.
    let predicted = component_text(quote! {
        #[component(predicted)]
        struct Zone(u32);
    });
    assert!(
        predicted.contains("require_predicted :: < Zone >"),
        "{predicted}"
    );
    assert!(predicted.contains("ecs.ui_type_predicted"), "{predicted}");
}

#[test]
fn the_attributes_of_a_component_refuse_what_cannot_hold() {
    for (attrs, said) in [
        (
            quote!(#[component(predicted, tracking = "chunks")]),
            "`tracking = \"chunks\"` is refused on a type `predicted`",
        ),
        (
            quote!(#[component(predicted, storage = "keyed")]),
            "a type `predicted` is photographed by its columns",
        ),
        (
            quote!(#[component(cosmetic, predicted)]),
            "a type `cosmetic` is local to each machine",
        ),
        (
            quote!(#[component(cosmetic, replicated)]),
            "a type `cosmetic` is local to each machine",
        ),
        (
            quote!(#[component(cosmetic, role = "authored")]),
            "a type `cosmetic` is local to each machine",
        ),
        (
            quote!(#[component(cosmetic, derived)]),
            "a type `cosmetic` is local to each machine",
        ),
        (
            quote!(#[component(derived, role = "runtime")]),
            "`derived` is the role `derived`",
        ),
        (
            quote!(#[component(group_key, storage = "keyed")]),
            "a group key orders the rows of an archetype",
        ),
        (
            quote!(#[component(relation(targets = "many"))]),
            "a link says its targets and its rule",
        ),
        (
            quote!(#[component(relation(targets = "all", on_target_destroyed = "remove"))]),
            "`all` is not one of one, many",
        ),
        (
            quote!(#[component(storage = "dense", relation(targets = "one", on_target_destroyed = "remove"))]),
            "a link lives in its store of pairs",
        ),
        (quote!(#[component(predicted, predicted)]), "given twice"),
        (quote!(#[component(group_key = "yes")]), "expected"),
    ] {
        let message = refused(component(quote! {
            #attrs
            struct Zone(u32);
        }));
        assert!(message.contains(said), "{said}: {message}");
    }
}

#[test]
fn each_attribute_of_a_system_is_written_in_its_declaration() {
    let text = system_text(
        quote!(
            module = "npc",
            predicted,
            derived,
            family = "npc_decide",
            touches(Body, Mind),
            destroys_with(Body)
        ),
        quote!(
            fn decide() {}
        ),
    );
    for written in [
        "predicted : true",
        "cosmetic : false",
        "derived : true",
        "family : :: core :: option :: Option :: Some (\"npc_decide\")",
        "touches : :: core :: option :: Option :: Some (& [< Body as :: t3dd_ecs :: Component > :: DECL , < Mind as :: t3dd_ecs :: Component > :: DECL ,])",
        "destroys_with : :: core :: option :: Option :: Some (& [< Body as :: t3dd_ecs :: Component > :: DECL ,])",
        // The name of the family checked again by the engine's own rule.
        "is_name_key (\"npc_decide\")",
    ] {
        assert!(text.contains(written), "{written}: {text}");
    }
    // Nothing said: no family, every type touched.
    let plain = system_text(
        quote!(module = "anim", cosmetic),
        quote!(
            fn wiggle() {}
        ),
    );
    for written in [
        "cosmetic : true",
        "family : :: core :: option :: Option :: None",
        "touches : :: core :: option :: Option :: None",
    ] {
        assert!(plain.contains(written), "{written}: {plain}");
    }
}

#[test]
fn the_name_of_a_family_follows_the_grammar_of_a_name_key() {
    for family in ["npc.decide", "Npc", "1st", ""] {
        let message = refused(crate::system::expand(
            quote!(module = "npc", family = #family),
            quote!(
                fn decide() {}
            ),
        ));
        assert!(message.contains("`base.name_key_invalid`"), "{message}");
    }
}

#[test]
fn the_classes_of_a_system_refuse_what_cannot_hold() {
    for (attrs, said) in [
        (
            quote!(module = "anim", predicted, cosmetic),
            "never both `cosmetic` and `predicted`",
        ),
        (
            quote!(module = "anim", derived, cosmetic),
            "never both `cosmetic` and `derived`",
        ),
        (quote!(module = "anim", touches = "Body"), "expected"),
        (
            quote!(module = "anim", family = "a", family = "b"),
            "given twice",
        ),
        (quote!(module = "anim", derived, derived), "given twice"),
    ] {
        let message = refused(crate::system::expand(
            attrs,
            quote!(
                fn pose() {}
            ),
        ));
        assert!(message.contains(said), "{said}: {message}");
    }
}

#[test]
fn a_predicted_system_calls_only_the_maths_of_the_engine() {
    for (body, called, instead) in [
        (
            quote!(
                fn turn(angle: f64) {
                    let _ = angle.sin();
                }
            ),
            "`.sin(…)`",
            "`t3dd_math::transcendental::sin`",
        ),
        (
            quote!(
                fn turn(a: f64) {
                    let _ = f64::mul_add(a, a, a);
                }
            ),
            "`f64::mul_add` is the maths of the platform",
            "`a * b + c`",
        ),
        (
            quote!(
                fn turn(a: f32) {
                    let f = |x: f32| x.powf(a);
                    let _ = f(a);
                }
            ),
            "`.powf(…)`",
            "`t3dd_math::transcendental::pow`",
        ),
        (
            quote!(
                fn turn(a: f64) {
                    let _ = vec![a.ln()];
                }
            ),
            "`.ln(…)`",
            "`t3dd_math::transcendental::ln`",
        ),
    ] {
        let message = refused(crate::system::expand(
            quote!(module = "physics", predicted),
            body,
        ));
        assert!(message.contains(called), "{called}: {message}");
        assert!(message.contains(instead), "{instead}: {message}");
    }
    // Not predicted, the same body passes; predicted, the maths of the engine and a field of
    // the same name pass.
    assert!(
        crate::system::expand(
            quote!(module = "physics"),
            quote!(
                fn turn(angle: f64) {
                    let _ = angle.sin();
                }
            )
        )
        .is_ok()
    );
    assert!(
        crate::system::expand(
            quote!(module = "physics", predicted),
            quote!(
                fn turn(angle: f64, wave: Wave) {
                    let _ = t3dd_math::transcendental::sin(angle) + wave.sin;
                }
            )
        )
        .is_ok()
    );
}

#[test]
fn the_attributes_of_resources_and_events_are_written() {
    let resource = input(quote! {
        #[resource(predicted)]
        struct Cursor(u32);
    });
    let text = match crate::decls::derive_resource(&resource) {
        Ok(tokens) => tokens.to_string(),
        Err(error) => panic!("refused: {error}"),
    };
    assert!(text.contains(". predicted ()"), "{text}");
    assert!(
        text.contains(
            "PredictedProbe :: < Cursor > (:: core :: marker :: PhantomData) . copies ()"
        ),
        "{text}"
    );
    assert!(text.contains("ecs.ui_type_predicted"), "{text}");
    let twice = input(quote! {
        #[resource(predicted, predicted)]
        struct Cursor(u32);
    });
    let message = refused(crate::decls::derive_resource(&twice));
    assert!(message.contains("given twice"), "{message}");
    let event = input(quote! {
        #[event(presentation)]
        struct Burst;
    });
    let text = match crate::decls::derive_event(&event) {
        Ok(tokens) => tokens.to_string(),
        Err(error) => panic!("refused: {error}"),
    };
    assert!(text.contains(". presentation ()"), "{text}");
    let twice = input(quote! {
        #[event(presentation, presentation)]
        struct Burst;
    });
    let message = refused(crate::decls::derive_event(&twice));
    assert!(message.contains("given twice"), "{message}");
}

#[test]
fn an_exclusive_system_is_neither_cosmetic_nor_derived() {
    for (class, said) in [
        (quote!(cosmetic), "never both `exclusive` and `cosmetic`"),
        (quote!(derived), "never both `exclusive` and `derived`"),
    ] {
        let message = refused(crate::system::expand(
            quote!(module = "anim", exclusive, #class),
            quote!(
                fn settle(world: &mut World) {}
            ),
        ));
        assert!(message.contains(said), "{said}: {message}");
    }
    // Predicted, it is admitted.
    assert!(
        crate::system::expand(
            quote!(module = "anim", exclusive, predicted),
            quote!(
                fn settle(world: &mut World) {}
            ),
        )
        .is_ok()
    );
}

#[test]
fn destroys_with_names_types() {
    for attrs in [
        quote!(module = "anim", destroys_with = "Body"),
        quote!(module = "anim", destroys_with(Body), destroys_with(Mind)),
    ] {
        let message = refused(crate::system::expand(
            attrs,
            quote!(
                fn cull() {}
            ),
        ));
        assert!(
            message.contains("expected") || message.contains("given twice"),
            "{message}"
        );
    }
}

#[test]
fn a_stable_name_of_one_segment_is_refused() {
    let message = refused(crate::system::expand(
        quote!(module = "physics", name = "physics"),
        quote!(
            fn step() {}
        ),
    ));
    assert!(
        message.contains("the stable name of a system is `module.system`"),
        "{message}"
    );
}

#[test]
fn a_method_whose_receiver_is_not_seen_is_said_both_ways() {
    let message = refused(crate::system::expand(
        quote!(module = "physics", predicted),
        quote!(
            fn note(journal: Journal) {
                journal.log(2.0);
            }
        ),
    ));
    for said in [
        "if its receiver is a float",
        "if the receiver is not a float, write the call by the path of its type",
        "`t3dd_math::transcendental::ln`",
    ] {
        assert!(message.contains(said), "{said}: {message}");
    }
    // Written by the path of a type that is not a float, the call passes.
    assert!(
        crate::system::expand(
            quote!(module = "physics", predicted),
            quote!(
                fn note(journal: Journal) {
                    Journal::log(&journal, 2.0);
                }
            ),
        )
        .is_ok()
    );
    // Written by the path of a float, it is the maths of the platform, said as a fact.
    let message = refused(crate::system::expand(
        quote!(module = "physics", predicted),
        quote!(
            fn turn(x: f64) {
                let _ = f64::sin(x);
            }
        ),
    ));
    assert!(
        message.contains("`f64::sin` is the maths of the platform"),
        "{message}"
    );
}

#[test]
fn an_empty_touches_names_no_type() {
    let text = system_text(
        quote!(module = "anim", touches(), destroys_with()),
        quote!(
            fn hold() {}
        ),
    );
    for written in [
        "touches : :: core :: option :: Option :: Some (& [])",
        "destroys_with : :: core :: option :: Option :: Some (& [])",
    ] {
        assert!(text.contains(written), "{written}: {text}");
    }
}
