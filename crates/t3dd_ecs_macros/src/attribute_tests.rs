//! The attributes of lot L6b read as text (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9, §3.17.1, §3.18 to §3.22,
//! `004-monde-entites-et-composants` 24.1): what each writes in its declaration, and what each refuses, with its message.
//! The refusals of the compiler itself (a type `predicted` that is not `Copy`, a type of the
//! interface predicted, a name of a family too long, a rule of shape asserted from the engine)
//! are examples of the documentation of `t3dd_ecs::stage`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::DeriveInput;

use crate::tests::{component, refused};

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

/// The message of the refusal of `#[system(attr)]` on `item`.
fn system_refused(attr: TokenStream, item: TokenStream) -> String {
    refused(crate::system::expand(attr, item))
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
        (
            quote!(#[component(predicted)]),
            ". predicted :: < Zone > ()",
        ),
        (quote!(#[component(cosmetic)]), ". cosmetic ()"),
        // A type `cosmetic` of the role `runtime`, said: admitted.
        (
            quote!(#[component(cosmetic, role = "runtime")]),
            ". cosmetic ()",
        ),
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
            ". with_relation (:: t3dd_ecs :: RelationDecl :: unordered (:: t3dd_ecs :: RelationTargets :: Many , :: t3dd_ecs :: OnTargetDestroyed :: KeepDangling))",
        ),
        (
            quote!(#[component(relation(targets = "one", on_target_destroyed = "destroy_source", ordered))]),
            ". with_ordered_relation :: < Zone > (:: t3dd_ecs :: RelationTargets :: One , :: t3dd_ecs :: OnTargetDestroyed :: DestroySource)",
        ),
        (
            quote!(#[component(relation(targets = "many", on_target_destroyed = "remove", setting_key = "zone_links"))]),
            ". with_relation (:: t3dd_ecs :: RelationDecl :: unordered (:: t3dd_ecs :: RelationTargets :: Many , :: t3dd_ecs :: OnTargetDestroyed :: Remove)) . with_relation_setting_key (\"zone_links\")",
        ),
        (
            quote!(#[component(replace_recorded)]),
            ". replace_recorded :: < Zone > ()",
        ),
        (
            quote!(#[component(companion = Mark)]),
            ". with_companion :: < Mark > ()",
        ),
        (
            quote!(#[component(toggle, switched_off_at_birth)]),
            ". toggled () . switched_off_at_birth ()",
        ),
        (
            quote!(#[component(companion = crate::zone::Mark)]),
            ". with_companion :: < crate :: zone :: Mark > ()",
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
fn the_rules_of_shape_are_asserted_from_the_engine_on_their_key() {
    let rule = |name: &str| format!(":: t3dd_ecs :: __support :: ShapeRule :: {name}");
    let assertion = |rules: &[String]| {
        format!(
            "refuse_shape (< Zone as :: t3dd_ecs :: Component > :: DECL , & [{}] ,)",
            rules.join(" , ")
        )
    };
    for (attrs, asserted) in [
        (
            quote!(#[component(predicted)]),
            vec![assertion(&[
                rule("PredictedLink"),
                rule("PredictedNotDense"),
            ])],
        ),
        (
            quote!(#[component(toggle)]),
            vec![assertion(&[rule("ToggleNotDense")])],
        ),
        (
            quote!(#[component(cosmetic)]),
            vec![assertion(&[rule("CosmeticNotLocal")])],
        ),
        (
            quote!(#[component(group_key)]),
            vec![assertion(&[rule("GroupKeyNotDense")])],
        ),
        // The combinations the freeze refuses too: asserted, never refused by a text of the
        // derivation's own, so that the two never part.
        (
            quote!(#[component(predicted, relation(targets = "one", on_target_destroyed = "remove"))]),
            vec![assertion(&[
                rule("PredictedLink"),
                rule("PredictedNotDense"),
            ])],
        ),
        (
            quote!(#[component(toggle, storage = "keyed")]),
            vec![assertion(&[rule("ToggleNotDense")])],
        ),
        (
            quote!(#[component(predicted, storage = "keyed")]),
            vec![assertion(&[
                rule("PredictedLink"),
                rule("PredictedNotDense"),
            ])],
        ),
        (
            quote!(#[component(cosmetic, replicated)]),
            vec![assertion(&[rule("CosmeticNotLocal")])],
        ),
        (
            quote!(#[component(group_key, storage = "keyed")]),
            vec![assertion(&[rule("GroupKeyNotDense")])],
        ),
    ] {
        let text = component_text(quote! {
            #attrs
            struct Zone(u32);
        });
        for asserted in asserted {
            assert!(text.contains(&asserted), "{asserted}: {text}");
        }
    }
    // A key that takes part in no rule of shape asserts nothing.
    let plain = component_text(quote! {
        #[component(replicated)]
        struct Zone(u32);
    });
    assert!(!plain.contains("refuse_shape"), "{plain}");
}

#[test]
fn the_attributes_of_a_component_refuse_what_cannot_hold() {
    for (attrs, said) in [
        (
            quote!(#[component(predicted, tracking = "chunks")]),
            "`tracking = \"chunks\"` is refused on a type `predicted`",
        ),
        (
            quote!(#[component(derived, role = "runtime")]),
            "`derived` is the role `derived`: write `derived` or a `role`, not both",
        ),
        (
            quote!(#[component(relation(targets = "many"))]),
            "a link says its targets and its rule",
        ),
        (
            quote!(#[component(relation(targets = "all", on_target_destroyed = "remove"))]),
            "`all` is not `one` or `many`",
        ),
        (
            quote!(#[component(storage = "dense", relation(targets = "one", on_target_destroyed = "remove"))]),
            "it has no column, so no `storage`",
        ),
        (
            quote!(#[component(tracking = "chunks", relation(targets = "many", on_target_destroyed = "remove"))]),
            "it has no column, so no `tracking`",
        ),
        (
            quote!(#[component(relation(targets = "one", on_target_destroyed = "remove", order = "x"))]),
            "a link takes `targets`, `on_target_destroyed`, `ordered` and `setting_key`",
        ),
        (
            quote!(#[component(relation(targets = "one", targets = "many", on_target_destroyed = "remove"))]),
            "this key is given twice",
        ),
        (
            quote!(#[component(relation(targets = "one", on_target_destroyed = "remove", setting_key = "bond.ties"))]),
            "is a name key (`base.name_key_invalid`)",
        ),
        (
            quote!(#[component(predicted, predicted)]),
            "this key is given twice",
        ),
        (
            quote!(#[component(group_key = "yes")]),
            "`group_key` takes no value: write `group_key` alone",
        ),
        (
            quote!(#[component(predicted = true)]),
            "`predicted` takes no value: write `predicted` alone",
        ),
        (
            quote!(#[component(relation = "one")]),
            "`relation` takes its rules between parentheses",
        ),
        (
            quote!(#[component(relation)]),
            "`relation` takes its rules between parentheses",
        ),
        (
            quote!(#[component(storage(keyed))]),
            "`storage` takes a text: write `storage = \"…\"`",
        ),
        (
            quote!(#[component(replace_recorded, relation(targets = "one", on_target_destroyed = "remove"))]),
            "a link is made and undone by records of its own",
        ),
        (
            quote!(#[component(replace_recorded = "yes")]),
            "`replace_recorded` takes no value: write `replace_recorded` alone",
        ),
        (
            quote!(#[component(companion)]),
            "`companion` names a type: write `companion = Type`",
        ),
        (
            quote!(#[component(switched_off_at_birth)]),
            "a switch off at birth is a switch: write `toggle` too",
        ),
        (
            quote!(#[component(companion = Mark, companion = Mark)]),
            "this key is given twice",
        ),
        (
            quote!(#[component(companion = Mark, storage = "keyed")]),
            "a keyed type moves no row, so it has none",
        ),
        (
            quote!(#[component(companion = Mark, relation(targets = "one", on_target_destroyed = "remove"))]),
            "a link lives outside the archetypes and moves no row: it has no companion",
        ),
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
        "classes : :: t3dd_ecs :: SystemClasses {",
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
    // The body carries the declaration alone: its name, its module and `always` are read there.
    assert!(!text.contains("const NAME"), "{text}");
    assert!(!text.contains("const ALWAYS"), "{text}");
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
fn what_a_cosmetic_or_derived_system_touches_is_of_its_class() {
    // Each type of `touches` and of `destroys_with`, asserted by the rule the building of the
    // system reads too (`SystemClasses::reach_refusal`), with the classes of the system.
    let reached = |classes: &str, ty: &str| {
        format!(
            ":: t3dd_ecs :: __support :: refuse_reach (:: t3dd_ecs :: SystemClasses {{ {classes} }} , < {ty} as :: t3dd_ecs :: Component > :: DECL ,)"
        )
    };
    let cosmetic_classes = "predicted : false , cosmetic : true , derived : false ,";
    let cosmetic = system_text(
        quote!(
            module = "anim",
            cosmetic,
            touches(Sway, Health),
            destroys_with(Glow)
        ),
        quote!(
            fn shed() {}
        ),
    );
    for ty in ["Sway", "Health", "Glow"] {
        let asserted = reached(cosmetic_classes, ty);
        assert!(cosmetic.contains(&asserted), "{asserted}: {cosmetic}");
    }
    let derived = system_text(
        quote!(module = "anim", derived, destroys_with(Reach)),
        quote!(
            fn reach() {}
        ),
    );
    let asserted = reached(
        "predicted : false , cosmetic : false , derived : true ,",
        "Reach",
    );
    assert!(derived.contains(&asserted), "{asserted}: {derived}");
    // Of no class, or without `touches` and `destroys_with`, nothing is asserted.
    for (attrs, name) in [
        (
            quote!(module = "anim", touches(Health), destroys_with(Health)),
            "breed",
        ),
        (quote!(module = "anim", cosmetic), "sparkle"),
    ] {
        let ident = quote::format_ident!("{name}");
        let text = system_text(attrs, quote!(fn #ident() {}));
        assert!(!text.contains("refuse_reach"), "{text}");
    }
}

#[test]
fn the_name_of_a_family_follows_the_grammar_of_a_name_key() {
    for family in ["npc.decide", "Npc", "1st", ""] {
        let message = system_refused(
            quote!(module = "npc", family = #family),
            quote!(
                fn decide() {}
            ),
        );
        assert!(message.contains("`base.name_key_invalid`"), "{message}");
    }
}

#[test]
fn the_classes_of_a_system_refuse_what_cannot_hold() {
    for (attrs, said) in [
        (
            quote!(module = "anim", predicted, cosmetic),
            "never both `cosmetic` and `predicted`: what is local to each machine is never replayed",
        ),
        (
            quote!(module = "anim", derived, cosmetic),
            "never both `cosmetic` and `derived`",
        ),
        (
            quote!(module = "anim", touches = "Body"),
            "`touches` names types between parentheses: write `touches(A, B)`",
        ),
        (
            quote!(module = "anim", family(npc)),
            "`family` takes a text: write `family = \"…\"`",
        ),
        (
            quote!(module = "anim", predicted = true),
            "`predicted` takes no value: write `predicted` alone",
        ),
        (
            quote!(module = "anim", family = "a", family = "b"),
            "this key is given twice",
        ),
        (
            quote!(module = "anim", derived, derived),
            "this key is given twice",
        ),
        (
            quote!(module = "anim", family = "npc", passes = "anim.passes"),
            "a member of a family is cut by the passes of its family",
        ),
        (
            quote!(module = "anim", passes = "passes"),
            "`passes` names the key of a setting (`ecs.passes_refused`)",
        ),
        (
            quote!(module = "anim", passes = "Anim.Passes"),
            "`passes` names the key of a setting (`ecs.passes_refused`)",
        ),
        (
            quote!(module = "anim", passes(anim)),
            "`passes` takes a text or the path of its constant: write `passes = \"…\"`",
        ),
    ] {
        let message = system_refused(
            attrs,
            quote!(
                fn pose() {}
            ),
        );
        assert!(message.contains(said), "{said}: {message}");
    }
}

#[test]
fn a_system_in_passes_writes_its_setting() {
    let text = system_text(
        quote!(module = "anim", passes = "anim.depth_passes"),
        quote!(
            fn pose() {}
        ),
    );
    assert!(
        text.contains("passes : :: core :: option :: Option :: Some (\"anim.depth_passes\")"),
        "{text}"
    );
    // A key declared elsewhere: its constant, and the check of its grammar at compile time.
    let text = system_text(
        quote!(module = "anim", passes = AnimSettings::DEPTH_PASSES_NAME),
        quote!(
            fn pose() {}
        ),
    );
    assert!(
        text.contains(
            "passes : :: core :: option :: Option :: Some (AnimSettings :: DEPTH_PASSES_NAME)"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            ":: t3dd_ecs :: __support :: is_dotted_name (AnimSettings :: DEPTH_PASSES_NAME)"
        ),
        "{text}"
    );
    let text = system_text(
        quote!(module = "anim"),
        quote!(
            fn pose() {}
        ),
    );
    assert!(
        text.contains("passes : :: core :: option :: Option :: None"),
        "{text}"
    );
    let message = system_refused(
        quote!(module = "anim", exclusive, passes = "anim.passes"),
        quote!(
            fn settle(world: &mut World) {}
        ),
    );
    assert!(
        message.contains("an exclusive system is a barrier, one node: never in passes"),
        "{message}"
    );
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
        // The type of the float between angle brackets is its path, not a trait.
        (
            quote!(
                fn turn(x: f64) {
                    let _ = <f64>::sin(x);
                }
            ),
            "`f64::sin` is the maths of the platform",
            "`t3dd_math::transcendental::sin`",
        ),
        (
            quote!(
                fn turn(x: f32) {
                    let _ = core::primitive::f32::cos(x);
                }
            ),
            "`f32::cos` is the maths of the platform",
            "`t3dd_math::transcendental::cos`",
        ),
        // Between angle brackets wherever it is written: after the colon of a field, after a
        // keyword, after a label, and named by its path.
        (
            quote!(
                fn turn(a: f64) {
                    let _ = Wave {
                        phase: <f64>::sin(a),
                    };
                }
            ),
            "`f64::sin` is the maths of the platform",
            "`t3dd_math::transcendental::sin`",
        ),
        (
            quote!(
                fn turn(a: f64) -> f64 {
                    return <f64>::sin(a);
                }
            ),
            "`f64::sin` is the maths of the platform",
            "`t3dd_math::transcendental::sin`",
        ),
        (
            quote!(
                fn turn(a: f64) {
                    match <f64>::cos(a) {
                        _ => {}
                    }
                }
            ),
            "`f64::cos` is the maths of the platform",
            "`t3dd_math::transcendental::cos`",
        ),
        (
            quote!(
                fn turn(x: f64) {
                    let _ = &mut <f64>::exp(x);
                }
            ),
            "`f64::exp` is the maths of the platform",
            "`t3dd_math::transcendental::exp`",
        ),
        (
            quote!(
                fn turn(x: f64) {
                    let _ = 'a: loop {
                        break 'a <f64>::sin(x);
                    };
                }
            ),
            "`f64::sin` is the maths of the platform",
            "`t3dd_math::transcendental::sin`",
        ),
        (
            quote!(
                fn turn(x: f64) {
                    let _ = <core::primitive::f64>::sin(x);
                }
            ),
            "`f64::sin` is the maths of the platform",
            "`t3dd_math::transcendental::sin`",
        ),
        (
            quote!(
                fn turn(x: f32) {
                    let _ = <std::primitive::f32>::cos(x);
                }
            ),
            "`f32::cos` is the maths of the platform",
            "`t3dd_math::transcendental::cos`",
        ),
        // In a block `async` or `const` of the body.
        (
            quote!(
                fn turn(x: f64) {
                    let _ = async move { x.exp() };
                }
            ),
            "`.exp(…)`",
            "`t3dd_math::transcendental::exp`",
        ),
        (
            quote!(
                fn turn() {
                    let _ = const { 2.0_f64.cbrt() };
                }
            ),
            "`.cbrt(…)`",
            "the negative of `pow(-x, 1/3)` for a negative `x`",
        ),
        (
            quote!(
                fn turn(x: f64, y: f64) {
                    let _ = x.hypot(y);
                }
            ),
            "`.hypot(…)`",
            "divided by the larger of the two",
        ),
    ] {
        let message = system_refused(quote!(module = "physics", predicted), body);
        assert!(message.contains(called), "{called}: {message}");
        assert!(message.contains(instead), "{instead}: {message}");
    }
    // Not predicted, the same body passes; predicted, the maths of the engine, a field of the
    // same name, and a call through a trait pass.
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
    for body in [
        // The function of a generic type whose parameter is a float is the generic type's.
        quote!(
            fn turn(angle: Angle<f64>, z: Complex<f32>) {
                let _ = Angle::<f64>::sin(angle);
                let _ = <Complex<f32>>::exp(z);
            }
        ),
        quote!(
            fn turn(angle: f64, wave: Wave) {
                let _ = t3dd_math::transcendental::sin(angle) + wave.sin;
            }
        ),
        quote!(
            fn turn(angle: f64) {
                let _ = <f64 as Wave>::sin(angle);
            }
        ),
    ] {
        let expanded = crate::system::expand(quote!(module = "physics", predicted), body);
        assert!(expanded.is_ok(), "{expanded:?}");
    }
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
    // The copy into the reserve of the photo, by a function that asks the probe
    // (`004-monde-entites-et-composants` 75.13).
    assert!(text.contains(". predicted_with (| src , dst |"), "{text}");
    assert!(text.contains(". probe () . copy (src , dst)"), "{text}");
    assert!(
        text.contains(
            "PredictedProbe :: < Cursor > (:: core :: marker :: PhantomData) . copies ()"
        ),
        "{text}"
    );
    assert!(text.contains("ecs.ui_type_predicted"), "{text}");
    for (attrs, said) in [
        (
            quote!(#[resource(predicted, predicted)]),
            "this key is given twice",
        ),
        (
            quote!(#[resource(predicted = "yes")]),
            "`predicted` takes no value: write `predicted` alone",
        ),
    ] {
        let resource = input(quote! {
            #attrs
            struct Cursor(u32);
        });
        let message = refused(crate::decls::derive_resource(&resource));
        assert!(message.contains(said), "{said}: {message}");
    }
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
    assert!(message.contains("this key is given twice"), "{message}");
}

#[test]
fn an_exclusive_system_is_neither_cosmetic_nor_derived_nor_in_a_family() {
    for (class, said) in [
        (quote!(cosmetic), "never both `exclusive` and `cosmetic`"),
        (quote!(derived), "never both `exclusive` and `derived`"),
        (
            quote!(family = "duel_tidy"),
            "an exclusive system is never in a family (`ecs.family_on_exclusive`)",
        ),
    ] {
        let message = system_refused(
            quote!(module = "anim", exclusive, #class),
            quote!(
                fn settle(world: &mut World) {}
            ),
        );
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
    for (attrs, said) in [
        (
            quote!(module = "anim", destroys_with = "Body"),
            "`destroys_with` names types between parentheses: write `destroys_with(A, B)`",
        ),
        (
            quote!(module = "anim", destroys_with(Body), destroys_with(Mind)),
            "this key is given twice",
        ),
    ] {
        let message = system_refused(
            attrs,
            quote!(
                fn cull() {}
            ),
        );
        assert!(message.contains(said), "{said}: {message}");
    }
}

#[test]
fn a_stable_name_of_one_segment_is_refused() {
    let message = system_refused(
        quote!(module = "physics", name = "physics"),
        quote!(
            fn step() {}
        ),
    );
    assert!(
        message.contains("the stable name of a system is `module.system`"),
        "{message}"
    );
}

#[test]
fn a_method_whose_receiver_is_not_seen_is_said_both_ways() {
    let message = system_refused(
        quote!(module = "physics", predicted),
        quote!(
            fn note(journal: Journal) {
                journal.log(2.0);
            }
        ),
    );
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
    let message = system_refused(
        quote!(module = "physics", predicted),
        quote!(
            fn turn(x: f64) {
                let _ = f64::sin(x);
            }
        ),
    );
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

/// The messages of `refused`, one per place it underlines.
fn messages(refused: syn::Result<TokenStream>) -> Vec<String> {
    match refused {
        Ok(tokens) => panic!("not refused: {tokens}"),
        Err(error) => error.into_iter().map(|error| error.to_string()).collect(),
    }
}

#[test]
fn a_refusal_that_holds_to_two_keys_underlines_both() {
    // One message, at each of the two keys: either may be taken off.
    for (attrs, said) in [
        (
            quote!(module = "anim", cosmetic, predicted),
            "never both `cosmetic` and `predicted`",
        ),
        (
            quote!(module = "anim", exclusive, family = "anim_tidy"),
            "an exclusive system is never in a family",
        ),
    ] {
        let underlined = messages(crate::system::expand(
            attrs,
            quote!(
                fn settle(world: &mut World) {}
            ),
        ));
        assert_eq!(underlined.len(), 2, "{underlined:?}");
        assert!(
            underlined.iter().all(|message| message.contains(said)),
            "{underlined:?}"
        );
    }
    for (attrs, said) in [
        (
            quote!(#[component(derived, role = "derived")]),
            "`derived` is the role `derived`",
        ),
        (
            quote!(#[component(storage = "dense", relation(targets = "one", on_target_destroyed = "remove"))]),
            "so no `storage`",
        ),
    ] {
        let underlined = messages(component(quote! {
            #attrs
            struct Zone(u32);
        }));
        assert_eq!(underlined.len(), 2, "{underlined:?}");
        assert!(
            underlined.iter().all(|message| message.contains(said)),
            "{underlined:?}"
        );
    }
}
