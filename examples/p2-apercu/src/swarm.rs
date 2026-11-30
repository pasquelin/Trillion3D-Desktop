//! A swarm of entities in a world of the engine's ECS (`t3dd_ecs`): each has a position in space
//! (three coordinates, in metres), a velocity and a colour; it moves by one fixed step of the
//! world per image and bounces on the walls of a box of the world. The world plays one step per
//! image, as the track of a game would, on the rate of the screen, unless paused. A world is made
//! off the image (on a thread of its own, by the loop of events), never during an image.
//!
//! The flat patterns draw each entity as a small square, seen from the side (across, and its
//! height); the view in space (`space.rs`) draws it as a cube.
//!
//! The step is one walk on one thread (an exclusive node): the preview does not run the engine's
//! scheduler, which would spread the walk over the workers. The drawing is done on the processor,
//! one entity after the other: past some ten thousand entities, it costs more than the world.

use std::time::{Duration, Instant};

use t3dd_alloc::rules::memory_budget_rule;
use t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES;
use t3dd_base::{Rate, RateAnchor, TickIndex};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, ReflectedValues,
    StepTime, TypeRegistry, World, component_set,
};
use t3dd_math::Vec3;
use t3dd_reflect::Reflect;

use crate::canvas::{Canvas, Pixel, rgb};

/// The entities of the swarm at the start.
pub(crate) const BASE_ENTITIES: u64 = 400;

/// The side of the square of an entity, in points, for [`BASE_ENTITIES`] entities: with more, the
/// squares shrink so that they cover about the same area, down to one pixel.
const SQUARE_POINTS: f64 = 6.0;

/// Fixed (unit): milliseconds in a second.
const MILLIS_PER_SECOND: f64 = 1000.0;

/// The fastest an entity moves on an axis, in shares of the side of the box per step.
const MAX_SPEED: f32 = 0.004;

/// The slowest an entity moves on an axis, in shares of the side of the box per step.
const MIN_SPEED: f32 = 0.0005;

/// Half the side of the cube of an entity, in metres.
pub(crate) const CUBE_HALF: f32 = 0.25;

/// The corner of the box the centres of the entities keep within, lowest on every axis, in
/// metres: the floor is at height zero, a cube rests on it.
pub(crate) const BOX_MIN: Vec3 = Vec3::new(-10.0, CUBE_HALF, -10.0);

/// The opposite corner of the box, highest on every axis, in metres.
pub(crate) const BOX_MAX: Vec3 = Vec3::new(10.0, 6.0, 10.0);

/// The colours an entity takes at its birth, one drawn from the seed.
const PALETTE: [[u8; 3]; 8] = [
    [255, 196, 40],
    [80, 200, 255],
    [255, 96, 96],
    [110, 220, 120],
    [200, 130, 255],
    [255, 150, 60],
    [70, 230, 210],
    [240, 240, 240],
];

/// The seed of the starting places and speeds: the swarm is the same at each launch.
const SEED: u32 = 0x5EED_1234;

/// Fixed (format): the steps of the generator of the starting values (a linear congruential
/// generator, the constants of Numerical Recipes).
const GENERATOR_MULTIPLIER: u32 = 1_664_525;

/// See [`GENERATOR_MULTIPLIER`].
const GENERATOR_INCREMENT: u32 = 1_013_904_223;

/// The rate the world's steps are numbered at when the screen gives none, in steps a second.
const ASSUMED_RATE_HZ: u32 = 60;

/// The steps of the world that may wait to be played at once: one, the preview plays one step
/// per image and never catches up.
const MAX_BACKLOG_TICKS: u32 = 1;

/// Fixed (unit): nanoseconds in a second.
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// Where the centre of an entity is, in metres: x across, y up, z towards the viewer at the start.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "apercu.position")]
pub(crate) struct Position {
    /// The point.
    pub(crate) at: Vec3,
}

/// How far an entity moves at each step, in metres.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "apercu.velocity")]
pub(crate) struct Velocity {
    /// The move of a step.
    pub(crate) per_step: Vec3,
}

/// The colour of an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "apercu.tint")]
pub(crate) struct Tint {
    /// Its red, green and blue, 0 to 255.
    pub(crate) red: u8,
    pub(crate) green: u8,
    pub(crate) blue: u8,
}

impl Tint {
    /// The pixel of this colour.
    pub(crate) const fn pixel(self) -> Pixel {
        rgb(self.red, self.green, self.blue)
    }
}

/// The types of the swarm.
static SWARM: ComponentSet = component_set!(apercu: Position, Velocity, Tint);

/// The swarm: its world, the walks it runs at each step, and the count of its steps.
pub(crate) struct Swarm {
    world: World,
    entities: u64,
    /// Whether the world stands still: drawn, not stepped.
    paused: bool,
    /// The time of the steps and of the drawings since the last reading, and their count.
    step_time: Duration,
    draw_time: Duration,
    timed: u32,
    /// The same, over the whole life of the world.
    all_step_time: Duration,
    all_draw_time: Duration,
    all_timed: u32,
    movement: QueryState<(&'static mut Position, &'static mut Velocity)>,
    reading: QueryState<(&'static Position, &'static Tint)>,
    /// The nodes of a step: none, the walks run as one exclusive node; made once.
    no_nodes: NodeSet,
    anchor: RateAnchor,
    steps: u64,
}

impl Swarm {
    /// A world of `entities` entities, at places and speeds drawn from [`SEED`], its steps
    /// numbered at `rate_hz` steps a second (the rate of the screen). Off the image: it
    /// allocates, and takes a while for millions of entities.
    pub(crate) fn new(entities: u64, rate_hz: Option<u32>) -> Result<Self, String> {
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
        let side = BOX_MAX - BOX_MIN;
        for _ in 0..entities {
            let share = Vec3::new(draw(), draw(), draw());
            let position = Position {
                at: BOX_MIN + side * share,
            };
            let mut speed = || {
                let magnitude = MIN_SPEED + (MAX_SPEED - MIN_SPEED) * draw();
                if draw() < 0.5 { -magnitude } else { magnitude }
            };
            let velocity = Velocity {
                per_step: side * Vec3::new(speed(), speed(), speed()),
            };
            let [red, green, blue] =
                PALETTE[((draw() * PALETTE.len() as f32) as usize).min(PALETTE.len() - 1)];
            let tint = Tint { red, green, blue };
            let values: [(&ComponentDecl, &dyn Reflect); 3] = [
                (Position::DECL, &position),
                (Velocity::DECL, &velocity),
                (Tint::DECL, &tint),
            ];
            world
                .create_now(&mut ReflectedValues(&values))
                .map_err(failed)?;
        }
        let movement = QueryState::new(world.types()).map_err(failed)?;
        let reading = QueryState::new(world.types()).map_err(failed)?;
        Ok(Self {
            world,
            entities,
            paused: false,
            step_time: Duration::ZERO,
            draw_time: Duration::ZERO,
            timed: 0,
            all_step_time: Duration::ZERO,
            all_draw_time: Duration::ZERO,
            all_timed: 0,
            movement,
            reading,
            no_nodes: NodeSet::with_capacity(0),
            anchor: RateAnchor::at_birth(Rate::whole(rate_hz)),
            steps: 0,
        })
    }

    /// The entities of the world.
    pub(crate) fn entities(&self) -> u64 {
        self.entities
    }

    /// The steps the world played.
    pub(crate) fn steps(&self) -> u64 {
        self.steps
    }

    /// Whether the world stands still.
    pub(crate) fn paused(&self) -> bool {
        self.paused
    }

    /// Stops the world, or starts it again.
    pub(crate) fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    /// The mean time of a step of the world and of the drawing of its squares since the last
    /// reading, in milliseconds; the times start again.
    pub(crate) fn take_times_ms(&mut self) -> (f64, f64) {
        let count = f64::from(self.timed.max(1));
        let times = (
            self.step_time.as_secs_f64() * MILLIS_PER_SECOND / count,
            self.draw_time.as_secs_f64() * MILLIS_PER_SECOND / count,
        );
        self.step_time = Duration::ZERO;
        self.draw_time = Duration::ZERO;
        self.timed = 0;
        times
    }

    /// The mean time of a step of the world and of the drawing of its squares over its whole
    /// life, in milliseconds.
    pub(crate) fn mean_times_ms(&self) -> (f64, f64) {
        let count = f64::from(self.all_timed.max(1));
        (
            self.all_step_time.as_secs_f64() * MILLIS_PER_SECOND / count,
            self.all_draw_time.as_secs_f64() * MILLIS_PER_SECOND / count,
        )
    }

    /// Plays one step of the world, unless paused: every entity moves by its velocity, and
    /// bounces on the walls of the box. Then draws the world by `draw` (the squares of a flat
    /// pattern, or the view in space), whose time it counts.
    ///
    /// Cost: one step of the world, one walk that writes over every row; the drawing; four reads
    /// of the clock. No allocation once the walks have run once.
    pub(crate) fn step_and_draw(
        &mut self,
        draw: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let began = Instant::now();
        if !self.paused {
            self.step()?;
        }
        let stepped = Instant::now();
        draw(self)?;
        let (step_time, draw_time) = (stepped - began, stepped.elapsed());
        self.step_time += step_time;
        self.draw_time += draw_time;
        self.timed += 1;
        self.all_step_time += step_time;
        self.all_draw_time += draw_time;
        self.all_timed += 1;
        Ok(())
    }

    /// One step of the world.
    fn step(&mut self) -> Result<(), String> {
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
                    let (at, per_step) =
                        bounced(position.at + velocity.per_step, velocity.per_step);
                    position.at = at;
                    velocity.per_step = per_step;
                })
            });
        self.world.written_in(step, &self.no_nodes);
        moved.map_err(failed)?;
        self.steps += 1;
        Ok(())
    }

    /// Calls `visit` with the position and the colour of every entity, in the order of the world.
    /// One walk that reads; no allocation once it has run once.
    pub(crate) fn visit(&mut self, mut visit: impl FnMut(Vec3, Tint)) -> Result<(), String> {
        let failed = |error: EcsError| format!("a reading of the swarm: {error:?}");
        self.world
            .query(&mut self.reading, WorldVersion(0))
            .and_then(|mut query| query.for_each(|(position, tint)| visit(position.at, *tint)))
            .map_err(failed)
    }

    /// Draws every entity as a square seen from the side (across, and its height), within the
    /// `free` width and height of the top left of `canvas`, `scale` pixels to the point.
    pub(crate) fn draw_flat(
        &mut self,
        canvas: &mut Canvas,
        scale: f64,
        free: (i64, i64),
    ) -> Result<(), String> {
        // Ten times the entities, squares of a third of the side: about the same area covered.
        let shrink = (self.entities as f64 / BASE_ENTITIES as f64)
            .sqrt()
            .max(1.0);
        let side = (SQUARE_POINTS * scale / shrink).round().max(1.0) as i64;
        // The squares stay inside the edge of the image, which the pattern frames.
        let room = |length: i64| (length - side - 2).max(0) as f64;
        let (width, height) = (
            room(free.0.clamp(0, i64::from(canvas.width()))),
            room(free.1.clamp(0, i64::from(canvas.height()))),
        );
        let span = BOX_MAX - BOX_MIN;
        self.visit(|at, tint| {
            let across = f64::from((at.x - BOX_MIN.x) / span.x);
            let down = f64::from((BOX_MAX.y - at.y) / span.y);
            let x = 1 + (across * width) as i64;
            let y = 1 + (down * height) as i64;
            canvas.fill(x, y, side, side, tint.pixel());
        })
    }
}

/// A point `at` reached by a step of `per_step`, kept within the box: on an axis where it went
/// past a wall, it is brought back to the wall and its move on that axis turns back.
fn bounced(at: Vec3, per_step: Vec3) -> (Vec3, Vec3) {
    let kept = at.max(BOX_MIN).min(BOX_MAX);
    let turn = |reached: f32, kept: f32, step: f32| if reached == kept { step } else { -step };
    (
        kept,
        Vec3::new(
            turn(at.x, kept.x, per_step.x),
            turn(at.y, kept.y, per_step.y),
            turn(at.z, kept.z, per_step.z),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swarm_moves_and_is_drawn() -> Result<(), String> {
        let mut swarm = Swarm::new(BASE_ENTITIES, Some(120))?;
        let mut canvas = Canvas::with_capacity(200 * 100);
        canvas.resize(200, 100);
        for _ in 0..3 {
            swarm.step_and_draw(|swarm| swarm.draw_flat(&mut canvas, 1.0, (200, 100)))?;
        }
        assert_eq!(swarm.steps, 3);
        swarm.toggle_pause();
        swarm.step_and_draw(|swarm| swarm.draw_flat(&mut canvas, 1.0, (120, 70)))?;
        assert_eq!(swarm.steps, 3, "a paused world does not step");
        assert!(swarm.paused());
        let (step_ms, draw_ms) = swarm.take_times_ms();
        assert!(step_ms >= 0.0 && draw_ms > 0.0);
        assert_eq!(swarm.timed, 0);
        let colors = PALETTE.map(|[red, green, blue]| rgb(red, green, blue));
        let drawn = canvas
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| colors.contains(pixel))
            .count();
        assert!(drawn > 0, "the entities are drawn");
        // The last drawing kept to the 120 by 70 pixels of the top left.
        let mut canvas = Canvas::with_capacity(200 * 100);
        canvas.resize(200, 100);
        swarm.step_and_draw(|swarm| swarm.draw_flat(&mut canvas, 1.0, (120, 70)))?;
        for y in 0..100 {
            for x in 0..200 {
                let drawn = colors
                    .iter()
                    .any(|color| canvas.pixel(x, y) == Some(*color));
                assert!(!drawn || (x < 120 && y < 70));
            }
        }
        Ok(())
    }

    #[test]
    fn every_entity_stays_in_its_box() -> Result<(), String> {
        let mut swarm = Swarm::new(BASE_ENTITIES, Some(120))?;
        for _ in 0..2000 {
            swarm.step_and_draw(|_| Ok(()))?;
        }
        let mut seen = 0_u64;
        swarm.visit(|at, _| {
            seen += 1;
            assert_eq!(at.max(BOX_MIN).min(BOX_MAX), at, "{at:?} out of the box");
        })?;
        assert_eq!(seen, BASE_ENTITIES);
        Ok(())
    }

    #[test]
    fn a_wall_turns_the_move_back_on_its_axis_alone() {
        let step = Vec3::new(0.5, -0.5, 0.25);
        let (at, turned) = bounced(Vec3::new(BOX_MAX.x + 0.1, 1.0, 0.0), step);
        assert_eq!(at, Vec3::new(BOX_MAX.x, 1.0, 0.0));
        assert_eq!(turned, Vec3::new(-0.5, -0.5, 0.25));
        let (at, turned) = bounced(Vec3::new(0.0, BOX_MIN.y - 1.0, 0.0), step);
        assert_eq!(at.y, BOX_MIN.y);
        assert_eq!(turned, Vec3::new(0.5, 0.5, 0.25));
    }
}
