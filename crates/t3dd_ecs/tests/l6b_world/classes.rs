//! The classes of the systems and of the types (docs/design/ecs.md §3.17.1, §3.20, §3.22.3,
//! amendment 24 point 9): what a system `predicted`, `cosmetic` or `derived` may read and
//! write, checked when it is built and over its graph; the systems of the authority left out
//! of a world whose authority is elsewhere; the filter of the entities predicted a
//! resimulation adds; the types of the interface never predicted.

use t3dd_ecs::{
    AuthorityCheck, Component, ComponentDecl, ComponentSet, EcsError, GraphSystems, Predicted,
    ResourceDecl, ResourceSet, Role, SystemSetup, TypeRegistry,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::support::{
    BEND, Body, Cell, ChildOf, GLOW, Glow, HEAL, Health, LISTEN, Outcome, PACE, PEEK, RIPPLE,
    Reach, STRETCH, SWAY, SWING, Sway, Tether, WAVE, create, duel, values,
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
    // A system `cosmetic` that writes a type `predicted`.
    assert_eq!(
        world.run(&RIPPLE).err(),
        Some(EcsError::CosmeticWrite {
            system: "duel.ripple",
            ty: "duel.body",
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
        Some(EcsError::CosmeticReadByPredicted {
            system: "duel.listen",
            ty: "duel.footstep",
        })
    );
    // ...and by the test world, which keeps its systems as one graph, and keeps it as it was.
    world.run(&SWAY)?;
    assert_eq!(
        world.run(&LISTEN).err(),
        Some(EcsError::CosmeticReadByPredicted {
            system: "duel.listen",
            ty: "duel.footstep",
        })
    );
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
    remote.set_authority_check(AuthorityCheck::Remote);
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

/// Bodies, half of them predicted here (their switch on), the other half not.
fn half_predicted(world: &mut t3dd_ecs::TestWorld) -> Outcome {
    let body = Body { x: 0.0 };
    let reach = Reach::default();
    let switch = world
        .types()
        .key_of::<Predicted>()
        .ok_or(EcsError::UnknownType)?;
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
    // Built for a resimulation, the queries of a system `predicted` keep the rows of
    // `Predicted`, and read its switch.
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
    // A system `derived` never receives the filter, nor a system that is not predicted.
    assert!(!reads(&STRETCH.build_for(&setup.with_resim(true))?));
    assert!(!reads(&GLOW.build_for(&setup.with_resim(true))?));
    // The step of a world whose authority is elsewhere filters as a resimulation does: only
    // the bodies predicted here move.
    world.set_authority_check(AuthorityCheck::Remote);
    world.run(&SWING)?;
    world.run(&STRETCH)?;
    let moved: Vec<f32> = values::<Body>(&mut world)?
        .iter()
        .map(|body| body.x)
        .collect();
    assert_eq!(moved, [1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
    // The system `derived` deduces the reach of every entity, those received as well.
    let reached: Vec<f32> = values::<Reach>(&mut world)?
        .iter()
        .map(|reach| reach.x)
        .collect();
    assert_eq!(reached, [2.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0]);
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
    assert_eq!(tether.targets, t3dd_ecs::RelationTargets::Many);
    assert_eq!(
        tether.on_target_destroyed,
        t3dd_ecs::OnTargetDestroyed::Remove
    );
    assert!(!tether.ordered);
    let child = ChildOf::DECL.relation.ok_or("a link")?;
    assert_eq!(
        child.on_target_destroyed,
        t3dd_ecs::OnTargetDestroyed::DestroySource
    );
    assert!(child.ordered);
    assert!(<crate::support::Cursor as t3dd_ecs::Resource>::DECL.predicted);
    assert!(<crate::support::Roster as t3dd_ecs::Resource>::DECL.predicted);
    assert!(<crate::support::Burst as t3dd_ecs::Event>::DECL.presentation);
    assert!(!<crate::support::Footstep as t3dd_ecs::Event>::DECL.presentation);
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
    assert_eq!(crate::support::SERVE.family, Some("duel_serve"));
    assert_eq!(SWING.family, None);
    let touched: Vec<&str> = WAVE
        .touches
        .ok_or("touches")?
        .iter()
        .map(|decl| decl.stable_name())
        .collect();
    assert_eq!(touched, ["duel.body", "duel.born_in"]);
    assert_eq!(SWING.touches.map(<[_]>::len), None);
    // Built, what it touches and destroys is in its accesses, by the keys of the world.
    let world = duel()?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    let wave = WAVE.build_for(&setup)?;
    let body = types.key_of::<Body>().ok_or(EcsError::UnknownType)?;
    let born = types
        .key_of::<crate::support::BornIn>()
        .ok_or(EcsError::UnknownType)?;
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
    components: &[&ComponentDecl::of_cloneable::<Focus>().predicted()],
};

static FOCUS: ComponentSet = ComponentSet {
    module: "ui",
    components: &[&ComponentDecl::of_cloneable::<Focus>()],
};

static FOCUS_RESOURCE_PREDICTED: ResourceSet = ResourceSet {
    module: "ui",
    resources: &[&ResourceDecl::of::<Focus>().predicted()],
    events: &[],
};

/// A cloth written by hand, predicted though cosmetic.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "duel.fold")]
pub struct Fold(pub f32);

static FOLD: ComponentSet = ComponentSet {
    module: "duel",
    components: &[&ComponentDecl::of_cloneable::<Fold>().cosmetic().predicted()],
};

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
    assert!(matches!(
        freeze(&[&FOLD], &[]),
        Some(EcsError::DeclarationRefused {
            ty: "duel.fold",
            ..
        })
    ));
    Ok(())
}

#[test]
fn a_predicted_system_emits_events_of_presentation() -> Outcome {
    let mut world = duel()?;
    let body = Body { x: 5.0 };
    create(&mut world, 3, &[(Body::DECL, &body)])?;
    world.run(&crate::support::BURST)?;
    let key = world
        .types()
        .events()
        .key_of::<crate::support::Burst>()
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
