//! The world of the bench: bodies that fall and bounce on a floor, a share of them predicted, and the
//! one system that moves them.

use t3dd_ecs::{
    Component, ComponentSet, EcsError, EcsFacts, EcsRules, Predicted, Query, ReflectedValues,
    TypeRegistry, World, component_set, system,
};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem};
use t3dd_reflect::Reflect;

/// Where a body is, in metres.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "resimulation.place")]
#[component(predicted)]
struct Place {
    x: f64,
    y: f64,
    z: f64,
}

/// Where a body goes, in metres per second.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "resimulation.speed")]
#[component(predicted)]
struct Speed {
    x: f32,
    y: f32,
    z: f32,
}

static TYPES: ComponentSet = component_set!(resimulation: Place, Speed);

/// Fixed (structure): the seconds a step moves the bodies by: the work of a step is what is timed,
/// whatever the rate of the track.
const STEP_SECONDS: f32 = 0.01;

/// Fixed (standard): the pull of the ground, in metres per second squared.
const GRAVITY: f32 = -9.81;

/// Fixed (structure): the heights the bodies start from, one metre apart, so that they do not
/// bounce at the same step.
const HEIGHTS: u32 = 8;

/// Fixed (structure): what a bounce keeps of the speed: all of it, so that the bodies never rest.
const KEPT: f32 = -1.0;

/// Fixed (structure): the bodies of a row of the grid the world is filled by.
const ROW: u32 = 256;

/// Moves every body.
#[system(module = "resimulation", always, predicted)]
fn fall(mut bodies: Query<'_, (&mut Place, &mut Speed)>) -> Result<(), EcsError> {
    bodies.for_each(|(mut place, mut speed)| {
        speed.y += GRAVITY * STEP_SECONDS;
        place.x += f64::from(speed.x * STEP_SECONDS);
        place.y += f64::from(speed.y * STEP_SECONDS);
        place.z += f64::from(speed.z * STEP_SECONDS);
        if place.y < 0.0 {
            place.y = -place.y;
            speed.y *= KEPT;
        }
    })
}

/// The systems of a step.
pub const SYSTEMS: [StepSystem; 1] = [StepSystem::core(&FALL)];

/// A world of `entities` bodies, of which the first `predicted` are marked, for a track whose step
/// lasts `step_ns`.
pub fn world(entities: u32, predicted: u32, step_ns: u64) -> Result<World, String> {
    let memory =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let rules = EcsRules::with_rules(EcsFacts {
        // Unread here: the world takes the rule of an unread cache.
        l1d_bytes: None,
        page_bytes: memory.page_bytes,
        allowed_bytes: memory.allowed_bytes,
        returns_to_system: true,
        memory_budget_bytes: memory.allowed_bytes,
        // Fixed (structure): the steps are asked one by one.
        max_backlog_ticks: 1,
        step_nanos: step_ns,
    });
    let failed = |error: EcsError| format!("the world: {error}");
    let mut types = TypeRegistry::new();
    types.declare(&TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut world = World::new(&types.freeze().map_err(failed)?, &rules).map_err(failed)?;
    for rank in 0..entities {
        let (column, row) = (rank % ROW, rank / ROW);
        let place = Place {
            x: f64::from(column),
            y: f64::from(1 + column % HEIGHTS),
            z: f64::from(row),
        };
        let speed = Speed {
            x: 1.0,
            ..Speed::default()
        };
        let made = if rank < predicted {
            world.create_now(&mut ReflectedValues(&[
                (Place::DECL, &place),
                (Speed::DECL, &speed),
                (Predicted::DECL, &Predicted),
            ]))
        } else {
            world.create_now(&mut ReflectedValues(&[
                (Place::DECL, &place),
                (Speed::DECL, &speed),
            ]))
        };
        made.map_err(failed)?;
    }
    Ok(world)
}
