//! The tests of the resources of the simulation
//! (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
//! each world makes its own by a pure function of its seed, they are compared and those of the
//! session are not, and a graph of the simulation alone leaves out what only watches the world and
//! refuses a system of simulation that reads the session.

#[path = "common/machine.rs"]
mod machine;

use t3dd_base::test_support::Outcome;
use t3dd_ecs::{
    EcsError, Resource, ResourceFacts, ResourceRead, ResourceSet, ResourceWrite, SystemDecl,
    SystemSetup, TestWorld, WorldSeed, system,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The rules of the game: of the simulation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "fair.rules")]
#[resource(simulation = rules_of)]
struct Rules {
    draw: u64,
}

fn rules_of(facts: &ResourceFacts<'_>) -> Rules {
    Rules {
        draw: facts.seed().0[0],
    }
}

/// What a system saw of its world: each world's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "fair.seen")]
#[resource(per_world = seen_of)]
struct Seen {
    count: u64,
}

fn seen_of(_facts: &ResourceFacts<'_>) -> Seen {
    Seen { count: 7 }
}

/// What the session holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "fair.screen")]
struct Screen {
    width: u64,
}

static FAIR: ResourceSet = ResourceSet {
    module: "fair",
    resources: &[Rules::DECL, Seen::DECL, Screen::DECL],
    events: &[],
};

/// Simulates: writes the rules.
#[system(module = "fair")]
fn draw(mut rules: ResourceWrite<'_, Rules>) {
    rules.draw = rules.draw.wrapping_add(1);
}

/// Watches: writes what the session holds.
#[system(module = "fair")]
fn show(rules: ResourceRead<'_, Rules>, mut screen: ResourceWrite<'_, Screen>) {
    screen.width = rules.draw;
}

/// Simulates by what the session holds.
#[system(module = "fair")]
fn cheat(screen: ResourceRead<'_, Screen>, mut rules: ResourceWrite<'_, Rules>) {
    rules.draw = screen.width;
}

fn fair(seed: u64) -> Result<TestWorld, EcsError> {
    let mut world = TestWorld::new(&[], &[&FAIR], &machine::rules_with_chunk(0, 1))?;
    world.set_world_seed(WorldSeed([seed, 0]))?;
    world.make_resources()?;
    Ok(world)
}

#[test]
fn each_world_makes_the_resources_of_its_simulation() -> Outcome {
    let world = fair(3)?;
    assert_eq!(*world.resource::<Rules>()?, Rules { draw: 3 });
    assert_eq!(*world.resource::<Seen>()?, Seen { count: 7 });
    assert!(
        world.resource::<Screen>().is_err(),
        "what the session holds is placed by the installation of its module alone"
    );
    // The module switched on again starts from its own resources again, no other module's do.
    let mut world = fair(3)?;
    world.insert_resource(Rules { draw: 9 })?;
    world.make_resources_of("other")?;
    assert_eq!(*world.resource::<Rules>()?, Rules { draw: 9 });
    world.make_resources_of("fair")?;
    assert_eq!(*world.resource::<Rules>()?, Rules { draw: 3 });
    Ok(())
}

#[test]
fn only_the_resources_of_the_simulation_are_compared() -> Outcome {
    let prints = |world: &TestWorld| {
        let mut out = Vec::new();
        world.fingerprint_resources(&mut out).map(|()| out)
    };
    let (one, mut two) = (fair(3)?, fair(3)?);
    assert_eq!(prints(&one)?, prints(&two)?, "one seed, one value");
    // Of each world, or of the session: two worlds may differ by them.
    two.insert_resource(Seen { count: 8 })?;
    two.insert_resource(Screen { width: 4 })?;
    assert_eq!(prints(&one)?, prints(&two)?);
    let other = prints(&fair(4)?)?;
    assert_eq!(other.len(), 1);
    assert_eq!(other.first().map(|(name, _)| *name), Some("fair.rules"));
    assert_ne!(prints(&one)?, other, "another value, another fingerprint");
    Ok(())
}

#[test]
fn a_graph_of_the_simulation_alone_refuses_the_session() -> Outcome {
    let world = fair(3)?;
    let types = world.types().clone();
    let build = |decl: &'static SystemDecl, alone: bool| {
        decl.build_for(
            &SystemSetup::new(world.id(), &types, NodeRank(1)).with_simulation_alone(alone),
        )
    };
    assert!(!build(&DRAW, true)?.left_out());
    assert!(build(&SHOW, true)?.left_out(), "it only watches the world");
    assert_eq!(
        build(&CHEAT, true).err(),
        Some(EcsError::SessionResourceInSimulation {
            system: "fair.cheat",
            ty: "fair.screen",
            module: "fair",
        })
    );
    // Every other graph holds the three of them.
    for decl in [&DRAW, &SHOW, &CHEAT] {
        assert!(!build(decl, false)?.left_out());
    }
    Ok(())
}
