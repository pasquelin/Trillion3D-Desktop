//! A swarm of a few hundred entities in a world of the engine's ECS (`t3dd_ecs`): each has a
//! position and a velocity, moves by one fixed step of the world per image, bounces on the edges
//! of the image, and is drawn as a small square. The world plays one step per image, as the
//! track of a game would, on the rate of the screen.

use t3dd_alloc::rules::memory_budget_rule;
use t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES;
use t3dd_base::{Rate, RateAnchor, TickIndex};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, ReflectedValues,
    StepTime, TypeRegistry, World, component_set,
};
use t3dd_reflect::Reflect;

use crate::canvas::{Canvas, Pixel, rgb};

/// The entities of the swarm.
pub(crate) const ENTITIES: u32 = 400;

/// The side of the square of an entity, in points.
const SQUARE_POINTS: f64 = 6.0;

/// The fastest an entity moves, in widths (or heights) of the image per step.
const MAX_SPEED: f32 = 0.004;

/// The slowest an entity moves on an axis, in widths (or heights) of the image per step.
const MIN_SPEED: f32 = 0.0005;

/// The seed of the starting places and speeds: the swarm is the same at each launch.
const SEED: u32 = 0x5EED_1234;

/// Fixed (format): the steps of the generator of the starting values (a linear congruential
/// generator, the constants of Numerical Recipes).
const GENERATOR_MULTIPLIER: u32 = 1_664_525;

/// See [`GENERATOR_MULTIPLIER`].
const GENERATOR_INCREMENT: u32 = 1_013_904_223;

/// The color of an entity going right, and of one going left.
const COLORS: [Pixel; 2] = [rgb(255, 210, 40), rgb(80, 200, 255)];

/// The rate the world's steps are numbered at when the screen gives none, in steps a second.
const ASSUMED_RATE_HZ: u32 = 60;

/// The steps of the world that may wait to be played at once: one, the preview plays one step
/// per image and never catches up.
const MAX_BACKLOG_TICKS: u32 = 1;

/// Fixed (unit): nanoseconds in a second.
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// Where an entity is, in shares of the width and of the height of the image (0 to 1).
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "apercu.position")]
struct Position {
    /// Across.
    x: f32,
    /// Down.
    y: f32,
}

/// How far an entity moves at each step, in the same shares.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "apercu.velocity")]
struct Velocity {
    /// Across.
    x: f32,
    /// Down.
    y: f32,
}

/// The types of the swarm.
static SWARM: ComponentSet = component_set!(apercu: Position, Velocity);

/// The swarm: its world, the walks it runs at each step, and the count of its steps.
pub(crate) struct Swarm {
    world: World,
    movement: QueryState<(&'static mut Position, &'static mut Velocity)>,
    reading: QueryState<(&'static Position, &'static Velocity)>,
    /// The nodes of a step: none, the walks run as one exclusive node; made once.
    no_nodes: NodeSet,
    anchor: RateAnchor,
    steps: u64,
}

impl Swarm {
    /// A world of [`ENTITIES`] entities, at places and speeds drawn from [`SEED`], its steps
    /// numbered at `rate_hz` steps a second (the rate of the screen). Off the image: it
    /// allocates.
    pub(crate) fn new(rate_hz: Option<u32>) -> Result<Self, String> {
        let rate_hz = rate_hz.filter(|hz| *hz > 0).unwrap_or(ASSUMED_RATE_HZ);
        let memory = t3dd_alloc::read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES);
        let facts = EcsFacts {
            // Unread here: the world takes the rule of an unread cache.
            l1d_bytes: None,
            page_bytes: memory.page_bytes,
            allowed_bytes: memory.allowed_bytes,
            returns_to_system: true,
            memory_budget_bytes: memory_budget_rule(memory.allowed_bytes, None),
            max_backlog_ticks: MAX_BACKLOG_TICKS,
            step_nanos: NANOS_PER_SECOND / u64::from(rate_hz),
        };
        let failed = |error: EcsError| format!("the world of the swarm: {error:?}");
        let mut registry = TypeRegistry::new();
        registry.declare(&SWARM);
        let types = registry.freeze().map_err(failed)?;
        let mut world = World::new(&types, &EcsRules::with_rules(facts)).map_err(failed)?;
        let mut state = SEED;
        let mut draw = || {
            state = state
                .wrapping_mul(GENERATOR_MULTIPLIER)
                .wrapping_add(GENERATOR_INCREMENT);
            (state >> 8) as f32 / (1u32 << 24) as f32
        };
        for _ in 0..ENTITIES {
            let position = Position {
                x: draw(),
                y: draw(),
            };
            let mut speed = || {
                let magnitude = MIN_SPEED + (MAX_SPEED - MIN_SPEED) * draw();
                if draw() < 0.5 { -magnitude } else { magnitude }
            };
            let velocity = Velocity {
                x: speed(),
                y: speed(),
            };
            let values: [(&ComponentDecl, &dyn Reflect); 2] =
                [(Position::DECL, &position), (Velocity::DECL, &velocity)];
            world
                .create_now(&mut ReflectedValues(&values))
                .map_err(failed)?;
        }
        let movement = QueryState::new(world.types()).map_err(failed)?;
        let reading = QueryState::new(world.types()).map_err(failed)?;
        Ok(Self {
            world,
            movement,
            reading,
            no_nodes: NodeSet::with_capacity(0),
            anchor: RateAnchor::at_birth(Rate::whole(rate_hz)),
            steps: 0,
        })
    }

    /// The entities of the world.
    pub(crate) fn entities(&self) -> u64 {
        u64::from(ENTITIES)
    }

    /// Plays one step of the world: every entity moves by its velocity, and bounces on the
    /// edges. Then draws every entity on `canvas`, `scale` pixels to the point.
    ///
    /// Cost: one step of the world, one walk that writes and one that reads, over
    /// [`ENTITIES`] rows; one square per entity. No allocation once the walks have run once.
    pub(crate) fn step_and_draw(&mut self, canvas: &mut Canvas, scale: f64) -> Result<(), String> {
        let failed = |error: EcsError| format!("a step of the swarm: {error:?}");
        let start = self.world.version().0 + 1;
        let step = VersionRange {
            start: WorldVersion(start),
            end: WorldVersion(start + 1),
        };
        let time = StepTime {
            tick: TickIndex(self.steps),
            anchor: self.anchor,
            variable_step: false,
        };
        self.world.open_step(step, time).map_err(failed)?;
        let moved = self
            .world
            .query(&mut self.movement, WorldVersion(0))
            .and_then(|mut query| {
                query.for_each(|(mut position, mut velocity)| {
                    position.x += velocity.x;
                    position.y += velocity.y;
                    if !(0.0..=1.0).contains(&position.x) {
                        velocity.x = -velocity.x;
                        position.x = position.x.clamp(0.0, 1.0);
                    }
                    if !(0.0..=1.0).contains(&position.y) {
                        velocity.y = -velocity.y;
                        position.y = position.y.clamp(0.0, 1.0);
                    }
                })
            });
        self.world.written_in(step, &self.no_nodes);
        moved.map_err(failed)?;
        self.steps += 1;

        let side = (SQUARE_POINTS * scale).round().max(1.0) as i64;
        // The squares stay inside the edge of the image, which the pattern frames.
        let room = |length: u32| (i64::from(length) - side - 2).max(0) as f64;
        let (width, height) = (room(canvas.width()), room(canvas.height()));
        self.world
            .query(&mut self.reading, WorldVersion(0))
            .and_then(|mut query| {
                query.for_each(|(position, velocity)| {
                    let x = 1 + (f64::from(position.x) * width) as i64;
                    let y = 1 + (f64::from(position.y) * height) as i64;
                    let color = COLORS[usize::from(velocity.x < 0.0)];
                    canvas.fill(x, y, side, side, color);
                })
            })
            .map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swarm_moves_and_is_drawn() -> Result<(), String> {
        let mut swarm = Swarm::new(Some(120))?;
        let mut canvas = Canvas::with_capacity(200 * 100);
        canvas.resize(200, 100);
        for _ in 0..3 {
            swarm.step_and_draw(&mut canvas, 1.0)?;
        }
        assert_eq!(swarm.steps, 3);
        let drawn = canvas
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| COLORS.contains(pixel))
            .count();
        assert!(drawn > 0, "the entities are drawn");
        Ok(())
    }
}
