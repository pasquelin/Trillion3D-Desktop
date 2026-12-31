//! The classes of the systems and of the types (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1, §3.20, §3.22.3,
//! `011-api-publique.md` precision 24 points 9, 27 and 35): what a system `predicted`, `cosmetic` or `derived` may
//! read, filter on and write, checked when it is built and over its graph; the systems of the
//! authority left out of a world whose authority is elsewhere; the filter of the entities
//! predicted the queries that write receive; the types of the interface never predicted.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::__support::ShapeRule;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentDecl, ComponentSet, EcsError, GraphSystems,
    OnTargetDestroyed, Predicted, RelationDecl, RelationTargets, ResourceDecl, ResourceSet, Role,
    SystemSetup, TypeRegistry,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::support::{
    BEND, BURST, Body, BornIn, Burst, Cell, ChildOf, Cursor, DIM, FADE_HEALTH, FLUTTER, FRAY,
    Footstep, GLIMMER, GLOW, GUST, Glow, HEAL, HIDE, Health, LEAN, LISTEN, LOOSE, PACE, PEEK,
    RECKON, RIPPLE, Reach, Roster, SERVE, SHED, SHED_GLOW, SHED_HEALTH, SHED_MIXED, SHED_SWAY,
    SHOW, SPROUT, SPROUT_BODY, SPROUT_REACH, STILL, STRETCH, SWAY, SWING, Sway, TINT_HEALTH,
    Tether, UNRAVEL, WAVE, WITHER_BODY, create, duel, values,
};

#[test]
fn cosmetic_never_reaches_predicted() -> Outcome {
    let mut world = duel()?;
    // A system `predicted` that reads a type `cosmetic`: refused when it is built, naming both.
    assert_eq!(
        world.run(&PEEK).err(),
        Some(EcsError::CosmeticReadByPredicted {
            system: "duel.peek",
            ty: "duel.sway",
        })
    );
    // A system `cosmetic` that writes a type `predicted`, or a local type that is not
    // `cosmetic`: it writes only types `cosmetic`.
    assert_eq!(
        world.run(&RIPPLE).err(),
        Some(EcsError::CosmeticWrite {
            system: "duel.ripple",
            ty: "duel.body",
        })
    );
    assert_eq!(
        world.run(&GLIMMER).err(),
        Some(EcsError::CosmeticWrite {
            system: "duel.glimmer",
            ty: "duel.glow",
        })
    );
    // A system `predicted` that reads an event a system `cosmetic` of its graph emits: each
    // alone is admitted, the graph of both is refused, by the compiler of the graph...
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    let sway = SWAY.build_for(&setup(1))?;
    let listen = LISTEN.build_for(&setup(2))?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(1), &SWAY, &sway)?;
    systems.check()?;
    systems.add(NodeRank(2), &LISTEN, &listen)?;
    assert_eq!(
        systems.check().err(),
        Some(EcsError::CosmeticSourceReadByPredicted {
            system: "duel.listen",
            ty: "duel.footstep",
        })
    );
    // ...and by the test world, which keeps its systems as one graph, and keeps it as it was:
    // the system refused is not kept, and refused again. The count of the systems kept stays
    // the same, and the run of `SWAY` after it, which prepares the world again for the graph
    // and checks it, would be refused if an entry of `LISTEN` had stayed.
    world.run(&SWAY)?;
    let kept = format!("{world:?}");
    for _ in 0..2 {
        assert_eq!(
            world.run(&LISTEN).err(),
            Some(EcsError::CosmeticSourceReadByPredicted {
                system: "duel.listen",
                ty: "duel.footstep",
            })
        );
        assert_eq!(format!("{world:?}"), kept);
    }
    world.run(&SWAY)?;
    // The class B reads the class A: the cloth follows the body.
    let body = Body { x: 3.0 };
    create(
        &mut world,
        1,
        &[(Body::DECL, &body), (Sway::DECL, &Sway(0.0))],
    )?;
    world.run(&SWAY)?;
    assert_eq!(values::<Sway>(&mut world)?, vec![Sway(3.0)]);
    Ok(())
}

#[test]
fn a_cosmetic_emitter_is_seen_whatever_its_place() -> Outcome {
    let world = duel()?;
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    // The reader added first, the system `cosmetic` after it: refused all the same, naming the
    // same system and the same event or resource.
    for (reader, writer, refused) in [
        (
            &LISTEN,
            &SWAY,
            EcsError::CosmeticSourceReadByPredicted {
                system: "duel.listen",
                ty: "duel.footstep",
            },
        ),
        (
            &LEAN,
            &GUST,
            EcsError::CosmeticSourceReadByPredicted {
                system: "duel.lean",
                ty: "duel.wind",
            },
        ),
    ] {
        let mut systems = GraphSystems::new(world.id(), &types);
        systems.add(NodeRank(1), reader, &reader.build_for(&setup(1))?)?;
        systems.check()?;
        systems.add(NodeRank(2), writer, &writer.build_for(&setup(2))?)?;
        assert_eq!(systems.check().err(), Some(refused));
    }
    Ok(())
}

#[test]
fn a_cosmetic_system_that_records_changes_says_cosmetic_types() -> Outcome {
    let mut world = duel()?;
    // The deferred writer without `touches(…)`, or without `destroys_with(…)`: refused when it
    // is built, saying what to declare.
    for (system, name) in [(&SHED, "duel.shed"), (&SHED_SWAY, "duel.shed_sway")] {
        let unsaid = world.run(system).err();
        assert_eq!(
            unsaid,
            Some(EcsError::CosmeticWriterUnsaid { system: name })
        );
        let message = unsaid.map(|error| error.to_string()).unwrap_or_default();
        assert!(
            message.contains("declare `touches(…)` and `destroys_with(…)` of `cosmetic` types"),
            "{message}"
        );
    }
    // Written by hand (the derivation refuses them at compile time): a replicated type, a local
    // type that is not `cosmetic`, a list that mixes one of its class and one of another, and
    // the entities it destroys carrying a replicated type, are refused alike, naming the type.
    for (system, name, ty) in [
        (&SHED_HEALTH, "duel.shed_health", "duel.health"),
        (&SHED_GLOW, "duel.shed_glow", "duel.glow"),
        (&SHED_MIXED, "duel.shed_mixed", "duel.glow"),
        (&FADE_HEALTH, "duel.fade_health", "duel.health"),
        // Without the writer too: what it says it touches is of its class all the same.
        (&TINT_HEALTH, "duel.tint_health", "duel.health"),
    ] {
        assert_eq!(
            world.run(system).err(),
            Some(EcsError::CosmeticWrite { system: name, ty })
        );
    }
    // Saying types `cosmetic`, or none: admitted, and what it creates is there once applied.
    world.run(&FRAY)?;
    assert_eq!(values::<Sway>(&mut world)?, vec![Sway(1.0)]);
    world.run(&STILL)?;
    world.run(&UNRAVEL)?;
    // The same for a system `derived`, with types of the role `derived`.
    for (system, name) in [
        (&SPROUT, "duel.sprout"),
        (&SPROUT_REACH, "duel.sprout_reach"),
    ] {
        assert_eq!(
            world.run(system).err(),
            Some(EcsError::DerivedWriterUnsaid { system: name })
        );
    }
    for (system, name) in [
        (&SPROUT_BODY, "duel.sprout_body"),
        (&WITHER_BODY, "duel.wither_body"),
    ] {
        assert_eq!(
            world.run(system).err(),
            Some(EcsError::DerivedWrite {
                system: name,
                ty: "duel.body",
            })
        );
    }
    world.run(&RECKON)?;
    assert_eq!(values::<Reach>(&mut world)?, vec![Reach { x: 1.0 }]);
    Ok(())
}

#[test]
fn a_predicted_system_filters_on_no_cosmetic_type() -> Outcome {
    let mut world = duel()?;
    // A filter by presence or by change of a type `cosmetic`: the rows it walks would depend on
    // what is local to each machine.
    for (system, name) in [
        (&HIDE, "duel.hide"),
        (&SHOW, "duel.show"),
        (&FLUTTER, "duel.flutter"),
    ] {
        assert_eq!(
            world.run(system).err(),
            Some(EcsError::CosmeticReadByPredicted {
                system: name,
                ty: "duel.sway",
            })
        );
    }
    // A type that is not `cosmetic`, or a system that is not `predicted`: admitted.
    create(&mut world, 1, &[(Body::DECL, &Body { x: 0.0 })])?;
    world.run(&DIM)?;
    assert_eq!(values::<Body>(&mut world)?, vec![Body { x: 1.0 }]);
    world.run(&LOOSE)?;
    Ok(())
}

#[test]
fn derived_writes_only_derived_types() -> Outcome {
    let mut world = duel()?;
    assert_eq!(
        world.run(&BEND).err(),
        Some(EcsError::DerivedWrite {
            system: "duel.bend",
            ty: "duel.body",
        })
    );
    // A system `predicted` and `derived` writes its deduced type.
    let body = Body { x: 2.0 };
    create(
        &mut world,
        1,
        &[(Body::DECL, &body), (Reach::DECL, &Reach::default())],
    )?;
    world.run(&STRETCH)?;
    assert_eq!(values::<Reach>(&mut world)?, vec![Reach { x: 3.0 }]);
    Ok(())
}

#[test]
fn remote_world_runs_no_authority_only_system() -> Outcome {
    let mut world = duel()?;
    create(
        &mut world,
        2,
        &[(Health::DECL, &Health(1)), (Glow::DECL, &Glow(0.0))],
    )?;
    // Its own authority: both run.
    world.run(&HEAL)?;
    world.run(&GLOW)?;
    assert_eq!(values::<Health>(&mut world)?, vec![Health(2); 2]);
    assert_eq!(world.left_out().count(), 0);
    // The authority elsewhere: the system that writes a type `replicated` is out of the graph
    // and listed, the one that writes a local type runs.
    let mut remote = duel()?;
    remote.set_authority_check(AuthorityCheck::Remote)?;
    create(
        &mut remote,
        2,
        &[(Health::DECL, &Health(1)), (Glow::DECL, &Glow(0.0))],
    )?;
    let healed = remote.run_alone_at(&HEAL, NodeRank(0))?;
    assert_eq!(healed.blocks, 0);
    remote.run(&GLOW)?;
    assert_eq!(values::<Health>(&mut remote)?, vec![Health(1); 2]);
    assert_eq!(values::<Glow>(&mut remote)?, vec![Glow(1.0); 2]);
    assert_eq!(remote.left_out().collect::<Vec<_>>(), vec!["duel.heal"]);
    // What the compiler of a graph sees: the built system says it, and the graph places it
    // nowhere.
    let types = remote.types().clone();
    let setup = SystemSetup::new(remote.id(), &types, NodeRank(3));
    let built = HEAL.build_for(&setup.with_authority(AuthorityCheck::Remote))?;
    assert!(built.authority_only && built.left_out());
    let here = HEAL.build_for(&setup)?;
    assert!(here.authority_only && !here.left_out());
    let glow = GLOW.build_for(&setup.with_authority(AuthorityCheck::Remote))?;
    assert!(!glow.authority_only && !glow.left_out());
    // A system `predicted` that writes a type `replicated` is never of the authority alone.
    let swing = SWING.build_for(&setup.with_authority(AuthorityCheck::Remote))?;
    assert!(!swing.authority_only);
    let mut systems = GraphSystems::new(remote.id(), &types);
    systems.add(NodeRank(3), &HEAL, &built)?;
    assert_eq!(systems.left_out().collect::<Vec<_>>(), vec!["duel.heal"]);
    Ok(())
}

/// Two players received, without `Predicted`, made first so that their archetype is walked
/// first; then bodies, half of those predicted here switched on, the other half off.
fn half_predicted(world: &mut t3dd_ecs::TestWorld) -> Outcome {
    let body = Body { x: 0.0 };
    let reach = Reach::default();
    let switch = world
        .types()
        .key_of::<Predicted>()
        .ok_or(EcsError::UnknownType)?;
    create(world, 2, &[(Body::DECL, &body), (Reach::DECL, &reach)])?;
    for at in 0..8_u32 {
        let handle = world.create_now(&mut t3dd_ecs::ReflectedValues(&[
            (Body::DECL, &body),
            (Reach::DECL, &reach),
            (Predicted::DECL, &Predicted),
        ]))?;
        if at % 2 == 1 {
            world.set_enabled_now(handle, switch, false)?;
        }
    }
    Ok(())
}

#[test]
fn resim_setup_filters_predicted() -> Outcome {
    let mut world = duel()?;
    half_predicted(&mut world)?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    // Built for a resimulation, the query of a system `predicted` that writes keeps the rows
    // of `Predicted`, and reads its switch.
    let resim = SWING.build_for(&setup.with_resim(true))?;
    let step = SWING.build_for(&setup)?;
    let predicted = types.key_of::<Predicted>().ok_or(EcsError::UnknownType)?;
    let reads = |built: &t3dd_ecs::BuiltSystem| {
        built
            .accesses
            .iter()
            .any(|access| access.key == t3dd_ecs::AccessKey::Component(predicted))
    };
    assert!(reads(&resim) && !reads(&step));
    // A query that only reads is given no filter; nor is a system `derived`, nor a system that
    // is not predicted.
    assert!(!reads(&BURST.build_for(&setup.with_resim(true))?));
    assert!(!reads(&STRETCH.build_for(&setup.with_resim(true))?));
    assert!(!reads(&GLOW.build_for(&setup.with_resim(true))?));
    // The step of a world whose authority is elsewhere filters as a resimulation does: only
    // the bodies predicted here move, neither those switched off nor the players received (their
    // archetype walked first).
    world.set_authority_check(AuthorityCheck::Remote)?;
    world.run(&SWING)?;
    world.run(&STRETCH)?;
    let moved: Vec<f32> = values::<Body>(&mut world)?
        .iter()
        .map(|body| body.x)
        .collect();
    assert_eq!(moved, [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
    // The system `derived` deduces the reach of every entity, those received as well.
    let reached: Vec<f32> = values::<Reach>(&mut world)?
        .iter()
        .map(|reach| reach.x)
        .collect();
    assert_eq!(reached, [1.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0]);
    Ok(())
}

#[test]
fn each_attribute_of_a_component_is_declared() -> Outcome {
    let body = Body::DECL;
    assert!(body.predicted && !body.cosmetic);
    let reach = Reach::DECL;
    assert!(reach.predicted && reach.role == Role::Derived);
    assert!(Sway::DECL.cosmetic && Sway::DECL.role == Role::Runtime);
    assert!(Cell::DECL.group_key);
    let tether = Tether::DECL.relation.ok_or("a link")?;
    assert_eq!(tether.targets, RelationTargets::Many);
    assert_eq!(tether.on_target_destroyed, OnTargetDestroyed::Remove);
    assert!(!tether.ordered);
    let child = ChildOf::DECL.relation.ok_or("a link")?;
    assert_eq!(child.on_target_destroyed, OnTargetDestroyed::DestroySource);
    assert!(child.ordered);
    assert!(<Cursor as t3dd_ecs::Resource>::DECL.predicted);
    assert!(<Roster as t3dd_ecs::Resource>::DECL.predicted);
    assert!(<Burst as t3dd_ecs::Event>::DECL.presentation);
    assert!(!<Footstep as t3dd_ecs::Event>::DECL.presentation);
    // Every one of them freezes and lives in a world.
    let world = duel()?;
    assert!(world.types().key_of::<ChildOf>().is_some());
    Ok(())
}

#[test]
fn each_attribute_of_a_system_is_declared() -> Outcome {
    assert!(SWING.classes.predicted && !SWING.classes.derived);
    assert!(STRETCH.classes.predicted && STRETCH.classes.derived);
    assert!(SWAY.classes.cosmetic);
    assert_eq!(SERVE.family, Some("duel_serve"));
    assert_eq!(SWING.family, None);
    let touched: Vec<&str> = WAVE
        .touches
        .ok_or("touches")?
        .iter()
        .map(|decl| decl.stable_name())
        .collect();
    assert_eq!(touched, ["duel.body", "duel.born_in"]);
    assert!(SWING.touches.is_none());
    // Built, what it touches and destroys is in its accesses, by the keys of the world.
    let world = duel()?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    let wave = WAVE.build_for(&setup)?;
    let body = types.key_of::<Body>().ok_or(EcsError::UnknownType)?;
    let born = types.key_of::<BornIn>().ok_or(EcsError::UnknownType)?;
    assert_eq!(wave.accesses.touches(), Some(&[body, born][..]));
    assert_eq!(wave.accesses.destroys_with(), Some(&[body][..]));
    let pace = PACE.build_for(&setup)?;
    assert!(pace.is_exclusive() && pace.classes.predicted);
    assert_eq!(pace.accesses.touches(), Some(&[body][..]));
    assert_eq!(SWING.build_for(&setup)?.accesses.touches(), None);
    Ok(())
}

/// A type of the interface, written by hand.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "ui.focus")]
pub struct Focus(pub u32);

static FOCUS_PREDICTED: ComponentSet = ComponentSet {
    module: "ui",
    components: &[&ComponentDecl::of_cloneable::<Focus>().predicted::<Focus>()],
};

static FOCUS: ComponentSet = ComponentSet {
    module: "ui",
    components: &[&ComponentDecl::of_cloneable::<Focus>()],
};

static FOCUS_RESOURCE_PREDICTED: ResourceSet = ResourceSet {
    module: "ui",
    resources: &[
        &ResourceDecl::of::<Focus>().predicted_with(t3dd_ecs::resource::copy_of_copy::<Focus>)
    ],
    events: &[],
};

/// A cloth written by hand, against the classes in one way or another.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "duel.fold")]
pub struct Fold(pub f32);

/// The cloth declared by hand `decl`, alone in its module.
macro_rules! fold {
    ($name:ident, $decl:expr) => {
        static $name: ComponentSet = ComponentSet {
            module: "duel",
            components: &[&$decl],
        };
    };
}

fold!(
    FOLD_PREDICTED,
    ComponentDecl::of_cloneable::<Fold>()
        .cosmetic()
        .predicted::<Fold>()
);
fold!(
    FOLD_REPLICATED,
    ComponentDecl::of_cloneable::<Fold>()
        .cosmetic()
        .replicated()
);
fold!(
    FOLD_AUTHORED,
    ComponentDecl::of_cloneable::<Fold>()
        .cosmetic()
        .with_role(Role::Authored)
);
fold!(
    FOLD_DERIVED,
    ComponentDecl::of_cloneable::<Fold>()
        .cosmetic()
        .with_role(Role::Derived)
);
fold!(
    FOLD_LINK_PREDICTED,
    ComponentDecl::of_cloneable::<Fold>()
        .predicted::<Fold>()
        .with_relation(RelationDecl::unordered(
            RelationTargets::One,
            OnTargetDestroyed::Remove,
        ))
);
fold!(
    FOLD_COSMETIC,
    ComponentDecl::of_cloneable::<Fold>()
        .cosmetic()
        .with_role(Role::Runtime)
);

#[test]
fn the_freeze_refuses_what_a_hand_declares_against_the_classes() -> Outcome {
    let freeze = |sets: &[&'static ComponentSet], resources: &[&'static ResourceSet]| {
        let mut registry = TypeRegistry::new();
        for set in sets {
            registry.declare(set);
        }
        for set in resources {
            registry.declare_resources(set);
        }
        registry.freeze().err()
    };
    assert_eq!(
        freeze(&[&FOCUS_PREDICTED], &[]),
        Some(EcsError::UiTypePredicted { ty: "ui.focus" })
    );
    assert_eq!(
        freeze(&[], &[&FOCUS_RESOURCE_PREDICTED]),
        Some(EcsError::UiTypePredicted { ty: "ui.focus" })
    );
    assert_eq!(freeze(&[&FOCUS], &[]), None);
    // Each refused with the words of the rule the derivation asserts too: one source.
    for (set, rule) in [
        (&FOLD_PREDICTED, ShapeRule::CosmeticNotLocal),
        (&FOLD_REPLICATED, ShapeRule::CosmeticNotLocal),
        (&FOLD_AUTHORED, ShapeRule::CosmeticNotLocal),
        (&FOLD_DERIVED, ShapeRule::CosmeticNotLocal),
    ] {
        assert_eq!(
            freeze(&[set], &[]),
            Some(EcsError::DeclarationRefused {
                ty: "duel.fold",
                reason: rule.reason(),
            })
        );
    }
    // A link `predicted`: admitted, the going back keeps its pairs.
    assert_eq!(freeze(&[&FOLD_LINK_PREDICTED], &[]), None);
    // A type `cosmetic` of the role `runtime`: admitted.
    assert_eq!(freeze(&[&FOLD_COSMETIC], &[]), None);
    Ok(())
}

#[test]
fn a_predicted_system_emits_events_of_presentation() -> Outcome {
    let mut world = duel()?;
    let body = Body { x: 5.0 };
    create(&mut world, 3, &[(Body::DECL, &body)])?;
    world.run(&BURST)?;
    let key = world
        .types()
        .events()
        .key_of::<Burst>()
        .ok_or(EcsError::UnknownType)?;
    assert!(
        world
            .types()
            .events()
            .decl(key)
            .is_some_and(|decl| decl.presentation)
    );
    let mut ranged = 0_u32;
    world.read_events(key, 0, &mut |_, _| ranged += 1)?;
    assert_eq!(ranged, 3);
    Ok(())
}
