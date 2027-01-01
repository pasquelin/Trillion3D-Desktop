//! A swarm of entities in a world of the engine's ECS (`t3dd_ecs`): each has a position in space
//! (three coordinates, in metres), a velocity and a colour; it moves by one fixed step of the
//! world per image and bounces on the walls of a box of the world. The world plays one step per
//! image, as the track of a game would, on the rate of the screen, unless paused. A world is made
//! off the image (on a thread of its own, by the loop of events), never during an image.
//!
//! The view in space (`space.rs`) draws each entity as a cube.
//!
//! The step is one walk on one thread (an exclusive node): the editor does not run the engine's
//! scheduler, which would spread the walk over the workers. The drawing is done on the processor,
//! one entity after the other: past some ten thousand entities, it costs more than the world.

use std::time::{Duration, Instant};

use t3dd_alloc::rules::memory_budget_rule;
use t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES;
use t3dd_base::{NanoDuration, Rate, RateAnchor, StableId, TickIndex};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::query::Without;
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, EntityHandle,
    ReflectedValues, StepTime, TypeRegistry, World, component_set,
};
use t3dd_math::{Quat, Vec3};
use t3dd_reflect::Reflect;

use t3dd_controls::canvas::{Pixel, rgb};

use crate::pose::{Pose, Solid};

/// Fixed (structure): data of example: the entities of the swarm at the start.
pub(crate) const BASE_ENTITIES: u64 = 400;

/// Fixed (structure): data of example: the fastest an entity of the swarm moves on an axis, in shares of the side of the box per step.
const MAX_SPEED: f32 = 0.004;

/// Fixed (structure): data of example: the slowest an entity of the swarm moves on an axis, in shares of the side of the box per step.
const MIN_SPEED: f32 = 0.0005;

/// Fixed (structure): data of example: half the side of the cube of an entity, in metres.
pub(crate) const CUBE_HALF: f32 = 0.25;

/// Fixed (structure): data of example: the corner of the box the centres of the entities keep within, lowest on every axis, in
/// metres: the floor is at height zero, a cube rests on it.
pub(crate) const BOX_MIN: Vec3 = Vec3::new(-10.0, CUBE_HALF, -10.0);

/// Fixed (structure): data of example: the opposite corner of the box, highest on every axis, in
/// metres.
pub(crate) const BOX_MAX: Vec3 = Vec3::new(10.0, 6.0, 10.0);

/// Fixed (structure): data of example: the colours an entity of the swarm takes at its birth, one
/// drawn from the seed.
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

/// Fixed (structure): data of example: the seed of the starting places and speeds: the swarm is the same at each launch.
const SEED: u32 = 0x5EED_1234;

/// Fixed (format): the steps of the generator of the starting values (a linear congruential
/// generator, the constants of Numerical Recipes).
const GENERATOR_MULTIPLIER: u32 = 1_664_525;

/// Fixed (format): the increment of the generator ([`GENERATOR_MULTIPLIER`]).
const GENERATOR_INCREMENT: u32 = 1_013_904_223;

/// The rate the world's steps are numbered at when none is given, in steps a second: the default
/// of `editor.present.assumed_rate_hz` (the editor gives the setting's value, resolved once).
const ASSUMED_RATE_HZ: u32 = crate::settings::PresentSettings::ASSUMED_RATE_HZ_DEFAULT;

/// Fixed (structure): the steps of the world that may wait to be played at once: one, the editor
/// plays one step
/// per image and never catches up.
const MAX_BACKLOG_TICKS: u32 = 1;

/// Fixed (structure): the number the first box of the swarm is named with, after the box of the
/// scene (« Box 1 »).
const FIRST_NUMBER: u64 = 2;

/// Where the centre of an entity is, in metres: x across, y up, z towards the viewer at the start.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.position")]
pub(crate) struct Position {
    /// The point.
    pub(crate) at: Vec3,
}

/// How far an entity moves at each step, in metres.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.velocity")]
pub(crate) struct Velocity {
    /// The move of a step.
    pub(crate) per_step: Vec3,
}

/// The colour of an entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.tint")]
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

/// What an entity is: its shape, or the light or the point of view it stands for. Its icon in
/// the tree of the scene says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.kind")]
pub(crate) struct Kind {
    /// One of [`EntityKind`], by its number.
    pub(crate) kind: u8,
}

/// The kinds of entities.
#[t3dd_command::command_args]
#[reflect(name = "editor.entity_kind", default)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EntityKind {
    /// A flat box the others rest on.
    Plane,
    /// A box.
    #[default]
    Cube,
    /// The light from infinity that shades the boxes: it shines from its position towards
    /// the origin.
    Sun,
    /// The light of everywhere, which lights what the other does not reach.
    Ambient,
    /// A point of view.
    Camera,
}

t3dd_base::define_choice_table!(pub(crate) EntityKind {
    Plane,
    Cube,
    Sun,
    Ambient,
    Camera
} read byte);

impl EntityKind {
    /// The kind of `kind`; a box for a number of no kind.
    pub(crate) fn of(kind: Kind) -> Self {
        Self::from_byte(kind.kind).unwrap_or(Self::Cube)
    }

    /// Its component: its rank, which `of` reads back.
    pub(crate) fn component(self) -> Kind {
        Kind { kind: self.byte() }
    }

    /// Whether it has a shape the view draws and a click chooses.
    pub(crate) fn has_shape(self) -> bool {
        matches!(self, Self::Plane | Self::Cube)
    }

    /// Whether it is a light.
    pub(crate) fn is_light(self) -> bool {
        matches!(self, Self::Sun | Self::Ambient)
    }
}

/// Half the size of the shape of an entity on each axis, in metres.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.extent")]
pub(crate) struct Extent {
    pub(crate) half: Vec3,
}

/// How an entity is turned about its centre, a unit quaternion.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.rotation")]
pub(crate) struct Rotation {
    pub(crate) turn: Quat,
}

/// The scale of an entity on each of its own axes, over the size of its shape ([`Extent`]).
#[derive(Clone, Copy, PartialEq, Debug, Reflect, Component)]
#[reflect(name = "editor.scale")]
pub(crate) struct Scale {
    pub(crate) by: Vec3,
}

impl Default for Scale {
    fn default() -> Self {
        Self { by: Vec3::ONE }
    }
}

/// The name of an entity: one of the names of the scene ([`NAMES`]) or one given by a rename (past
/// them, among the names given), and a number after it when it is not zero ("Box 3"). The words
/// of a name are kept once, however many entities wear it: an entity keeps a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.naming")]
pub(crate) struct Naming {
    pub(crate) name: u32,
    pub(crate) number: u32,
}

/// Fixed (format): what parts the stem of the name of an entity from its number (« Box 3 »).
pub(crate) const NUMBER_SPACE: char = ' ';

/// Fixed (structure): the place of the name « Box » among [`NAMES`]: what a box made by a command
/// is named, with its number.
pub(crate) const BOX_NAME: u32 = 1;

/// Fixed (format): the longest name a rename gives an entity, in bytes.
pub(crate) const NAME_BYTES: usize = 48;

/// Fixed (structure): the names of the entities of the scene: data of the scene, as a project would hold them,
/// not words of the window.
pub(crate) const NAMES: [&str; 5] = ["Floor", "Box", "DirectionalLight", "AmbientLight", "Camera"];

impl Naming {
    /// Its name without its number, `given` the names given by a rename.
    pub(crate) fn stem(self, given: &[String]) -> &str {
        let at = usize::try_from(self.name).unwrap_or(usize::MAX);
        NAMES
            .get(at)
            .copied()
            .or_else(|| {
                let at = at.checked_sub(NAMES.len())?;
                given.get(at).map(String::as_str)
            })
            .unwrap_or(NAMES[1])
    }
}

/// The names given by a rename, past the names of the scene: each kept once, never forgotten
/// (an undo gives an entity its name back). Off the images: a name new allocates once.
#[derive(Debug, Default)]
pub(crate) struct GivenNames {
    names: Vec<String>,
}

impl GivenNames {
    /// The names given.
    pub(crate) fn all(&self) -> &[String] {
        &self.names
    }

    /// The naming of the name `words`, alone (no number after it): one of the scene's, one
    /// given before, or a new one kept here; none when no more names can be kept.
    pub(crate) fn naming(&mut self, words: &str) -> Option<Naming> {
        let known = NAMES.iter().position(|name| *name == words).or_else(|| {
            let at = self.names.iter().position(|name| name == words)?;
            Some(NAMES.len() + at)
        });
        let name = match known {
            Some(at) => u32::try_from(at).ok()?,
            None => {
                let name = u32::try_from(NAMES.len() + self.names.len()).ok()?;
                self.names.push(words.to_owned());
                name
            }
        };
        Some(Naming { name, number: 0 })
    }
}

/// The stable identity of the object of the scene an entity stands for (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md):
/// what its file names it by, from one saving to the next. Carried by what
/// the history keeps of an entity removed: an undo gives back the same object.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.identity")]
pub(crate) struct Identity {
    /// The session part of the identity, its high 64 bits.
    pub(crate) session: u64,
    /// Its rank, its low 64 bits.
    pub(crate) rank: u64,
}

impl Identity {
    /// The identity `id`.
    pub(crate) const fn of(id: StableId) -> Self {
        Self {
            session: id.session_part(),
            rank: id.rank(),
        }
    }

    /// The stable identity it holds.
    pub(crate) const fn id(self) -> StableId {
        StableId::from_parts(self.session, self.rank)
    }
}

/// Fixed (structure): data of example: the session part of the identities of the entities of the
/// scene of example, drawn once for it: the example is the same object at each launch.
const EXAMPLE_SESSION: u64 = 0x2a6e_51c3_9d07_b48f;

/// The mark of an entity that moves at the steps of the world (a box of the swarm): its own
/// archetype, so that what reads the scene that stays still passes over the swarm whole, chunk by
/// chunk, never entity by entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.moving")]
pub(crate) struct Moving {
    pub(crate) moves: bool,
}

/// Fixed (structure): the mark every moving entity carries.
const MOVING: Moving = Moving { moves: true };

/// Whether the view draws an entity (the eye of its row in the tree).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "editor.visibility")]
pub(crate) struct Visibility {
    pub(crate) shown: bool,
}

/// The components of one entity: what the history keeps of an entity removed, to make it again.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct EntityValues {
    pub(crate) position: Position,
    pub(crate) velocity: Velocity,
    pub(crate) tint: Tint,
    pub(crate) kind: Kind,
    pub(crate) extent: Extent,
    pub(crate) rotation: Rotation,
    pub(crate) scale: Scale,
    pub(crate) naming: Naming,
    pub(crate) visibility: Visibility,
    pub(crate) identity: Identity,
}

/// Fixed (structure): data of example: half the side of a box made by a command, in metres.
const BOX_HALF: f32 = 0.5;

/// Fixed (structure): data of example: the colour of a box made by a command.
const BOX_TINT: Tint = Tint {
    red: 0xca,
    green: 0xb4,
    blue: 0x8c,
};
/// Fixed (structure): data of example: the colour of the floor of the scene.
const FLOOR_TINT: Tint = Tint {
    red: 0x86,
    green: 0x8a,
    blue: 0x91,
};

/// Fixed (structure): data of example: the entities of the scene at the opening: the floor, a box on it, the light of the sun and
/// the light of everywhere, a camera. Their kind, place, half size and colour.
const SCENE: [(EntityKind, Vec3, Vec3, Tint); 5] = [
    (
        EntityKind::Plane,
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(10.0, 0.05, 10.0),
        FLOOR_TINT,
    ),
    (
        EntityKind::Cube,
        Vec3::new(0.0, BOX_HALF, 0.0),
        Vec3::new(BOX_HALF, BOX_HALF, BOX_HALF),
        BOX_TINT,
    ),
    (
        EntityKind::Sun,
        Vec3::new(4.0, 8.0, 3.0),
        Vec3::ZERO,
        Tint {
            red: 0xff,
            green: 0xf4,
            blue: 0xd6,
        },
    ),
    (
        EntityKind::Ambient,
        Vec3::new(0.0, 6.0, 0.0),
        Vec3::ZERO,
        Tint {
            red: 0x80,
            green: 0x86,
            blue: 0x90,
        },
    ),
    (
        EntityKind::Camera,
        Vec3::new(0.0, 1.7, 8.0),
        Vec3::ZERO,
        Tint {
            red: 0xff,
            green: 0xff,
            blue: 0xff,
        },
    ),
];

impl EntityValues {
    /// How it stands: where, how it is turned, its scale.
    pub(crate) fn pose(&self) -> Pose {
        Pose {
            at: self.position.at,
            turn: self.rotation.turn,
            scale: self.scale.by,
        }
    }

    /// Its box as it stands, for one that has a shape.
    pub(crate) fn solid(&self) -> Option<Solid> {
        EntityKind::of(self.kind).has_shape().then(|| self.stands())
    }

    /// Its box as it stands, of no size for one that has no shape.
    pub(crate) fn stands(&self) -> Solid {
        Solid {
            at: self.position.at,
            half: self.extent.half * self.scale.by,
            turn: self.rotation.turn,
        }
    }

    /// Whether these are the values of a sun: an edit of one makes the light sought again.
    fn is_sun(&self) -> bool {
        EntityKind::of(self.kind) == EntityKind::Sun
    }

    /// Whether these are the values of a light, counted as the world makes and removes them.
    fn is_light(&self) -> bool {
        EntityKind::of(self.kind).is_light()
    }

    /// The values of an object of `kind` made by a command: a box as [`Self::newborn`] makes it,
    /// any other as the scene of example holds its own.
    pub(crate) fn newborn_of(kind: EntityKind, number: u32, id: StableId) -> Self {
        let born = Self::newborn(number, id);
        let example = SCENE.iter().zip(0..).find(|((of, ..), _)| *of == kind);
        match example {
            Some(((_, at, half, tint), name)) if kind != EntityKind::Cube => Self {
                position: Position { at: *at },
                tint: *tint,
                kind: kind.component(),
                extent: Extent { half: *half },
                naming: Naming { name, number },
                ..born
            },
            _ => born,
        }
    }

    /// The values of a box made by a command: still, over the middle of the floor, numbered
    /// `number` after the box of the scene, the object `id` of the scene.
    pub(crate) fn newborn(number: u32, id: StableId) -> Self {
        Self {
            position: Position {
                at: Vec3::new(0.0, NEWBORN_HEIGHT, 0.0),
            },
            velocity: Velocity::default(),
            tint: BOX_TINT,
            kind: EntityKind::Cube.component(),
            extent: Extent {
                half: Vec3::splat(BOX_HALF),
            },
            rotation: Rotation::default(),
            scale: Scale::default(),
            naming: Naming {
                name: BOX_NAME,
                number,
            },
            visibility: Visibility { shown: true },
            identity: Identity::of(id),
        }
    }

    /// The entities of the scene of example, as the editor opens on it without a file: the floor,
    /// a box on it, the light of the sun and the light of everywhere, a camera.
    pub(crate) fn example() -> Vec<Self> {
        (0..)
            .zip(SCENE)
            .map(|(rank, (kind, at, half, tint))| Self {
                position: Position { at },
                velocity: Velocity::default(),
                tint,
                kind: kind.component(),
                extent: Extent { half },
                rotation: Rotation::default(),
                scale: Scale::default(),
                naming: Naming {
                    name: rank,
                    number: 0,
                },
                visibility: Visibility { shown: true },
                identity: Identity::of(StableId::from_parts(EXAMPLE_SESSION, u64::from(rank) + 1)),
            })
            .collect()
    }
}

/// Fixed (structure): data of example: the height a box made by a command is born at, in metres.
const NEWBORN_HEIGHT: f32 = 2.0;

/// The number of an entity: its index in the table of the entities.
#[cfg(feature = "self-test")]
pub(crate) fn number(entity: EntityHandle) -> u32 {
    entity.raw().index()
}

/// What the view and the tree read of an entity.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Seen {
    pub(crate) at: Vec3,
    pub(crate) tint: Tint,
    pub(crate) kind: EntityKind,
    /// Half its size along its own axes, its scale counted.
    pub(crate) half: Vec3,
    pub(crate) turn: Quat,
    pub(crate) naming: Naming,
    pub(crate) shown: bool,
    /// Whether it moves at the steps of the world (a box of the swarm).
    pub(crate) moves: bool,
}

impl Seen {
    /// Its box as it stands.
    pub(crate) fn solid(&self) -> Solid {
        Solid {
            at: self.at,
            half: self.half,
            turn: self.turn,
        }
    }
}

/// The types of the world.
static SWARM: ComponentSet = component_set!(
    editor: Position,
    Velocity,
    Tint,
    Kind,
    Extent,
    Rotation,
    Scale,
    Naming,
    Visibility,
    Identity,
    Moving
);

/// The reading of how an entity stands ([`Pose`]).
type Standing = (&'static Position, &'static Rotation, &'static Scale);

/// The reading of an entity whole: for the view and the tree, and to keep or make it again.
type Reading = (
    Standing,
    &'static Velocity,
    &'static Tint,
    &'static Kind,
    &'static Extent,
    &'static Naming,
    &'static Visibility,
    &'static Identity,
);

/// The worlds made so far: the rank the next one is given ([`Swarm::birth`]).
static BIRTHS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The world of the scene: its entities, the walks it runs at each step, and the count of its
/// steps.
pub(crate) struct Swarm {
    world: World,
    entities: u64,
    /// The lights among the entities, counted as they are made and removed: never a walk of the
    /// world to count them.
    lights: u64,
    /// The boxes of the swarm, which move: none in the scene of the opening.
    swarm: u64,
    /// The entities that do not move, in the order they were made: what a name is sought among, with
    /// the boxes that move ([`Self::named`]), by a reading that writes nothing.
    objects: Vec<EntityHandle>,
    /// The first box of the swarm, made with the world, and how many were: the others follow it, and
    /// the number of the name of each tells which it is ([`Self::named`]).
    drawn: Option<(EntityHandle, u64)>,
    /// The boxes that move and that their number no longer finds: named again, or made since.
    apart: Vec<EntityHandle>,
    /// Whether the world stands still: drawn, not stepped.
    paused: bool,
    /// Whether its project is paused among the editors open: no step, whatever the person set.
    held: bool,
    /// The time of the steps and of the drawings over the whole life of the world, and their
    /// count.
    all_step_time: Duration,
    all_draw_time: Duration,
    all_timed: u32,
    movement: QueryState<(&'static mut Position, &'static mut Velocity)>,
    /// The query that reads the entities whole, all of them or one by its handle.
    reading: QueryState<Reading>,
    /// The query that reads the entities that do not move, whole: what a saving writes.
    still_reading: QueryState<Reading, Without<Moving>>,
    /// The queries that write the position, the rotation and the scale, the colour, the visibility
    /// or the name of one entity.
    placing: QueryState<&'static mut Position>,
    posing: QueryState<(&'static mut Rotation, &'static mut Scale)>,
    painting: QueryState<&'static mut Tint>,
    showing: QueryState<&'static mut Visibility>,
    naming: QueryState<&'static mut Naming>,
    /// The nodes of a step: none, the walks run as one exclusive node; made once.
    no_nodes: NodeSet,
    anchor: RateAnchor,
    steps: u64,
    /// The edits made to what the view shows (a place, a colour, a visibility, an entity made or
    /// removed), counted: the view is drawn again only when it changed.
    changes: u64,
    /// The names given, counted: what lists the entities by their names reads them again.
    renames: u64,
    /// The rank of this world among those the editor made: a world made again is told apart from
    /// the one before, whatever it holds and however it was edited.
    birth: u64,
    /// The direction of the sun last sought (none: to seek again, after an edit of a sun).
    sun: Option<Option<Vec3>>,
    /// For the tests: the walks that sought the sun.
    #[cfg(test)]
    sun_walks: u32,
    /// For the tests: the walks of the whole world.
    #[cfg(test)]
    pub(crate) visits: u32,
}

impl Swarm {
    /// A world of the scene of example and `swarm` boxes more, at places and speeds drawn from
    /// [`SEED`], its steps numbered at `rate_hz` steps a second (the rate of the screen). Off the
    /// image: it allocates, and takes a while for millions of boxes.
    pub(crate) fn new(swarm: u64, rate_hz: Option<u32>) -> Result<Self, String> {
        Self::carrying(&EntityValues::example(), swarm, rate_hz).map(|(world, _)| world)
    }

    /// A world of the entities `kept` (none: an empty scene) and `swarm` boxes more, and the
    /// handles of the entities kept, in their order.
    pub(crate) fn carrying(
        kept: &[EntityValues],
        swarm: u64,
        rate_hz: Option<u32>,
    ) -> Result<(Self, Vec<EntityHandle>), String> {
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
            step_nanos: t3dd_base::NS_PER_SECOND / u64::from(rate_hz),
        };
        let failed = |error: EcsError| format!("the world of the scene: {error:?}");
        let mut registry = TypeRegistry::new();
        registry.declare(&SWARM);
        let types = registry.freeze().map_err(failed)?;
        let mut world = World::new(&types, &EcsRules::with_rules(facts)).map_err(failed)?;
        let mut handles = Vec::with_capacity(kept.len());
        for values in kept {
            handles.push(create(&mut world, values).map_err(failed)?);
        }
        let mut state = SEED;
        let mut draw = || {
            state = state
                .wrapping_mul(GENERATOR_MULTIPLIER)
                .wrapping_add(GENERATOR_INCREMENT);
            (state >> 8) as f32 / (1u32 << 24) as f32
        };
        let side = BOX_MAX - BOX_MIN;
        let mut drawn = None;
        for rank in 0..swarm {
            let share = Vec3::new(draw(), draw(), draw());
            let mut speed = || {
                let magnitude = MIN_SPEED + (MAX_SPEED - MIN_SPEED) * draw();
                if draw() < crate::numbers::HALF {
                    -magnitude
                } else {
                    magnitude
                }
            };
            let velocity = Velocity {
                per_step: side * Vec3::new(speed(), speed(), speed()),
            };
            let [red, green, blue] =
                PALETTE[((draw() * PALETTE.len() as f32) as usize).min(PALETTE.len() - 1)];
            let values = EntityValues {
                position: Position {
                    at: BOX_MIN + side * share,
                },
                velocity,
                tint: Tint { red, green, blue },
                kind: EntityKind::Cube.component(),
                extent: Extent {
                    half: Vec3::splat(CUBE_HALF),
                },
                rotation: Rotation::default(),
                scale: Scale::default(),
                naming: Naming {
                    name: BOX_NAME,
                    number: t3dd_base::saturated_u32_of(rank + FIRST_NUMBER),
                },
                visibility: Visibility { shown: true },
                // Never written in a file: an identity derived, which no drawn one meets.
                identity: Identity::of(StableId::derived_from_bits(u128::from(rank))),
            };
            let entity = create(&mut world, &values).map_err(failed)?;
            drawn.get_or_insert((entity, swarm));
        }
        let still = kept.len() as u64;
        Ok((
            Self {
                movement: QueryState::new(world.types()).map_err(failed)?,
                reading: QueryState::new(world.types()).map_err(failed)?,
                still_reading: QueryState::new(world.types()).map_err(failed)?,
                placing: QueryState::new(world.types()).map_err(failed)?,
                posing: QueryState::new(world.types()).map_err(failed)?,
                painting: QueryState::new(world.types()).map_err(failed)?,
                showing: QueryState::new(world.types()).map_err(failed)?,
                naming: QueryState::new(world.types()).map_err(failed)?,
                world,
                entities: still + swarm,
                lights: kept.iter().filter(|values| values.is_light()).count() as u64,
                swarm,
                objects: handles.clone(),
                drawn,
                apart: Vec::new(),
                paused: false,
                held: false,
                all_step_time: Duration::ZERO,
                all_draw_time: Duration::ZERO,
                all_timed: 0,
                no_nodes: NodeSet::with_capacity(0),
                anchor: RateAnchor::at_birth(Rate::whole(rate_hz)),
                steps: 0,
                changes: 0,
                birth: BIRTHS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                renames: 0,
                sun: None,
                #[cfg(test)]
                sun_walks: 0,
                #[cfg(test)]
                visits: 0,
            },
            handles,
        ))
    }

    /// The entities that do not move (all but the boxes of the swarm), with their handles: what a
    /// world made again carries over.
    pub(crate) fn still(&mut self) -> Result<Vec<(EntityHandle, EntityValues)>, String> {
        let mut still = Vec::new();
        self.each_still(|entity, values| still.push((entity, values)))?;
        Ok(still)
    }

    /// The entities of the world.
    pub(crate) fn entities(&self) -> u64 {
        self.entities
    }

    /// The lights of the world.
    pub(crate) fn lights(&self) -> u64 {
        self.lights
    }

    /// The boxes of the swarm, which move.
    pub(crate) fn swarm(&self) -> u64 {
        self.swarm
    }

    /// Whether something in the world moves at its steps: the swarm, unless paused. When
    /// nothing does, the view is drawn again only when something else changes.
    pub(crate) fn moving(&self) -> bool {
        self.swarm > 0 && !self.paused
    }

    /// The steps the world played.
    #[cfg(any(test, feature = "self-test"))]
    pub(crate) fn steps(&self) -> u64 {
        self.steps
    }

    /// Numbers the steps not played yet at `rate_hz` steps a second (`editor.present.
    /// assumed_rate_hz` written, on a screen that gives no rate): the length of a step the world
    /// knows, and the instant of each, from the next step on; the steps played keep theirs.
    /// Nothing when the rate is the world's already. Between two images, never inside a step.
    pub(crate) fn follow_rate(&mut self, rate_hz: u32) -> Result<(), String> {
        let rate_hz = rate_hz.max(1);
        let step_nanos = t3dd_base::NS_PER_SECOND / u64::from(rate_hz);
        if step_nanos == self.world.rules().facts.step_nanos {
            return Ok(());
        }
        self.world
            .apply_step_facts(NanoDuration(step_nanos), MAX_BACKLOG_TICKS)
            .map_err(|error| format!("the rate of the world: {error:?}"))?;
        self.anchor = self
            .anchor
            .moved_to(TickIndex(self.steps), Rate::whole(rate_hz));
        Ok(())
    }

    /// Opens a step and never ends it: the world then refuses the next one, and a rate.
    #[cfg(test)]
    pub(crate) fn leave_step_open(&mut self) {
        let step = VersionRange::after(self.world.version(), 1);
        let time = StepTime {
            tick: TickIndex(self.steps),
            anchor: self.anchor,
            variable_step: false,
        };
        assert!(self.world.open_step(step, time).is_ok());
    }

    /// The length of a step of the world, in nanoseconds, and the rate the next step is
    /// numbered at.
    #[cfg(test)]
    pub(crate) fn step_rate(&self) -> (u64, Rate) {
        (self.world.rules().facts.step_nanos, self.anchor.rate)
    }

    /// Whether `entity` is in the world, read without walking it.
    pub(crate) fn holds(&self, entity: EntityHandle) -> bool {
        self.world.contains(entity)
    }

    /// Whether `entity` is carried over to a world made again: one that does not move.
    pub(crate) fn carries_over(&self, entity: EntityHandle) -> bool {
        self.objects.contains(&entity)
    }

    /// The edits made to what the view shows since the world was made.
    pub(crate) fn changes(&self) -> u64 {
        self.changes
    }

    /// `done`, an edit of what the view shows, counted when it was made; the sun sought again if
    /// it edited one (`sun`): an edit of anything else never makes the world walked for it.
    fn changed(&mut self, done: bool, sun: bool) -> bool {
        self.changes += u64::from(done);
        if done && sun {
            self.sun = None;
        }
        done
    }

    /// Whether `entity` is a sun.
    fn is_sun(&mut self, entity: EntityHandle) -> bool {
        self.read(entity).is_some_and(|values| values.is_sun())
    }

    /// Whether the world stands still.
    pub(crate) fn paused(&self) -> bool {
        self.paused
    }

    /// Stops the world, or starts it again.
    pub(crate) fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    /// The mean time of a step of the world and of its drawing over its whole life, in
    /// milliseconds.
    pub(crate) fn mean_times_ms(&self) -> (f64, f64) {
        let count = f64::from(self.all_timed.max(1));
        (
            self.all_step_time.as_secs_f64() * crate::readout::MILLI / count,
            self.all_draw_time.as_secs_f64() * crate::readout::MILLI / count,
        )
    }

    /// Holds the world where it is while its project is paused among the editors open (`held`): an
    /// image asked meanwhile plays no step. The pause of the person stays as she set it.
    pub(crate) fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Plays one step of the world when something in it moves and nothing holds it, then draws the world by `draw`
    /// (the view in space), whose time it counts.
    ///
    /// Cost: one step of the world, one walk that writes over every row that moves; the
    /// drawing; four reads of the clock. No allocation once the walks have run once. A step that
    /// fails pauses the world, which is drawn all the same: what it holds can still be saved.
    pub(crate) fn step_and_draw(
        &mut self,
        draw: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let began = Instant::now();
        let played = if self.moving() && !self.held {
            self.step()
        } else {
            Ok(())
        };
        if played.is_err() {
            self.paused = true;
        }
        let stepped = Instant::now();
        let drawn = draw(self);
        played.and(drawn)?;
        let (step_time, draw_time) = (stepped - began, stepped.elapsed());
        self.all_step_time += step_time;
        self.all_draw_time += draw_time;
        self.all_timed += 1;
        Ok(())
    }

    /// One step of the world: what has a velocity moves by it and bounces on the walls of the
    /// box; what has none stays.
    fn step(&mut self) -> Result<(), String> {
        let failed = |error: EcsError| format!("a step of the world: {error:?}");
        let step = VersionRange::after(self.world.version(), 1);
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
                    if velocity.per_step == Vec3::ZERO {
                        return;
                    }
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

    /// Calls `visit` with the handle and what is seen of every entity, in the order of the
    /// world. One walk that reads; no allocation once it has run once.
    pub(crate) fn visit(
        &mut self,
        mut visit: impl FnMut(EntityHandle, Seen),
    ) -> Result<(), String> {
        #[cfg(test)]
        {
            self.visits += 1;
        }
        self.visit_from(0, |entity, seen| {
            visit(entity, seen);
            true
        })
    }

    /// Calls `visit` with the handle and what is seen of the entities from the `skip`-th on, in
    /// the order of the world, while it asks for more (it says `true`). The chunks wholly before
    /// `skip`, and those after it asked for no more, are passed over by their length alone.
    fn visit_from(
        &mut self,
        skip: usize,
        mut visit: impl FnMut(EntityHandle, Seen) -> bool,
    ) -> Result<(), String> {
        let failed = |error: EcsError| format!("a reading of the world: {error:?}");
        let (mut passed, mut more) = (0_usize, true);
        self.world
            .query(&mut self.reading, WorldVersion(0))
            .and_then(|mut query| {
                query.for_each_chunk(|chunk| {
                    let entities = chunk.entities();
                    let first = skip.saturating_sub(passed);
                    passed += entities.len();
                    if !more || first >= entities.len() {
                        return;
                    }
                    let (stand, velocities, tints, kinds, extents, namings, visibilities, _) =
                        chunk.split();
                    let (positions, rotations, scales) = stand;
                    for (index, entity) in entities.iter().enumerate().skip(first) {
                        more = visit(
                            *entity,
                            Seen {
                                at: positions[index].at,
                                tint: tints[index],
                                kind: EntityKind::of(kinds[index]),
                                half: extents[index].half * scales[index].by,
                                turn: rotations[index].turn,
                                naming: namings[index],
                                shown: visibilities[index].shown,
                                moves: velocities[index].per_step != Vec3::ZERO,
                            },
                        );
                        if !more {
                            return;
                        }
                    }
                })
            })
            .map_err(failed)
    }

    /// The handles and what is seen of the entities from the `skip`-th on, in the order of the
    /// world, into `out`: how many it holds. The chunks wholly before, and those past what `out`
    /// holds, are passed over by their length alone.
    pub(crate) fn rows(
        &mut self,
        skip: usize,
        out: &mut [(EntityHandle, Seen)],
    ) -> Result<usize, String> {
        let mut filled = 0_usize;
        self.visit_from(skip, |entity, look| {
            let Some(slot) = out.get_mut(filled) else {
                return false;
            };
            *slot = (entity, look);
            filled += 1;
            filled < out.len()
        })?;
        Ok(filled)
    }

    /// The components of every entity that does not move (all but the boxes of the swarm), into
    /// `out` (emptied first): the chunks of the swarm passed over whole (their mark,
    /// [`Moving`]), the columns of the others read in place, no reading of an entity by its
    /// handle. What a saving of the scene writes.
    pub(crate) fn still_values(&mut self, out: &mut Vec<EntityValues>) -> Result<(), String> {
        out.clear();
        self.each_still(|_, values| out.push(values))
    }

    /// Adds to `out` the next `most` entities that do not move, those it holds passed over: what
    /// [`Self::still_values`] gives, a part at a time. The world is the same from one part to the
    /// next, which the caller sees to.
    pub(crate) fn still_values_after(
        &mut self,
        out: &mut Vec<EntityValues>,
        most: usize,
    ) -> Result<(), String> {
        let from = out.len();
        self.each_still_in(from..from.saturating_add(most), |_, values| {
            out.push(values);
        })
    }

    /// How many entities do not move: what [`Self::still_values`] gives.
    pub(crate) fn still_count(&self) -> usize {
        usize::try_from(self.entities().saturating_sub(self.swarm())).unwrap_or(usize::MAX)
    }

    /// Gives `each` every entity that does not move, with its components: the chunks of the swarm
    /// passed over whole (their mark, [`Moving`], alone tells what moves: a still entity never
    /// gets a speed), the columns of the others read in place.
    fn each_still(&mut self, each: impl FnMut(EntityHandle, EntityValues)) -> Result<(), String> {
        self.each_still_in(0..usize::MAX, each)
    }

    /// [`Self::each_still`], of those whose rank, in the order of the world, is in `ranks`: the
    /// chunks out of it are passed over by their length alone.
    fn each_still_in(
        &mut self,
        ranks: std::ops::Range<usize>,
        mut each: impl FnMut(EntityHandle, EntityValues),
    ) -> Result<(), String> {
        let mut passed = 0_usize;
        let failed = |error: EcsError| format!("a reading of the world: {error:?}");
        self.world
            .query(&mut self.still_reading, WorldVersion(0))
            .and_then(|mut query| {
                query.for_each_chunk(|chunk| {
                    let entities = chunk.entities();
                    let first = ranks.start.saturating_sub(passed);
                    let end = ranks.end.saturating_sub(passed).min(entities.len());
                    passed += entities.len();
                    if first >= end {
                        return;
                    }
                    let (stand, velocities, tints, kinds, extents, namings, visibilities, ids) =
                        chunk.split();
                    let (positions, rotations, scales) = stand;
                    for (at, velocity) in velocities.iter().enumerate().take(end).skip(first) {
                        each(
                            entities[at],
                            EntityValues {
                                position: positions[at],
                                velocity: *velocity,
                                tint: tints[at],
                                kind: kinds[at],
                                extent: extents[at],
                                rotation: rotations[at],
                                scale: scales[at],
                                naming: namings[at],
                                visibility: visibilities[at],
                                identity: ids[at],
                            },
                        );
                    }
                })
            })
            .map_err(failed)
    }

    /// The components of `entity`, if it lives.
    pub(crate) fn read(&mut self, entity: EntityHandle) -> Option<EntityValues> {
        let query = self.world.query(&mut self.reading, WorldVersion(0)).ok()?;
        let (stand, velocity, tint, kind, extent, naming, visibility, identity) =
            query.get(entity).ok()?;
        let (position, rotation, scale) = stand;
        Some(EntityValues {
            position: *position,
            velocity: *velocity,
            tint: *tint,
            kind: *kind,
            extent: *extent,
            rotation: *rotation,
            scale: *scale,
            naming: *naming,
            visibility: *visibility,
            identity: *identity,
        })
    }

    /// The components of `entity`, if it lives, read without the queries of the world: for a
    /// command that only reads. Ten reads by reflection: never for a walk of the swarm.
    pub(crate) fn look(&self, entity: EntityHandle) -> Option<EntityValues> {
        Some(EntityValues {
            position: self.component(entity)?,
            velocity: self.component(entity)?,
            tint: self.component(entity)?,
            kind: self.component(entity)?,
            extent: self.component(entity)?,
            rotation: self.component(entity)?,
            scale: self.component(entity)?,
            naming: self.component(entity)?,
            visibility: self.component(entity)?,
            identity: self.component(entity)?,
        })
    }

    /// The component of type `T` of `entity`, if it has one.
    fn component<T: Component + Reflect + Copy>(&self, entity: EntityHandle) -> Option<T> {
        let key = self.world.types().key_of::<T>()?;
        let value = self.world.read_reflected(entity, key).ok()?;
        t3dd_reflect::value_as::<T>(&*value).copied()
    }

    /// The entities named `name` as the tree writes it, `given` the names given by a rename. No walk
    /// of the swarm, which may hold millions of boxes: the number in the name finds its box.
    pub(crate) fn named(&self, name: &str, given: &[String]) -> Vec<EntityHandle> {
        let mut words = String::new();
        let mut wears = |entity: EntityHandle| {
            let Some(naming) = self.component::<Naming>(entity) else {
                return false;
            };
            crate::panels::write_name(&mut words, naming, given);
            words == name
        };
        let numbered = self
            .drawn_box(name)
            .filter(|entity| !self.apart.contains(entity));
        self.objects
            .iter()
            .chain(&self.apart)
            .copied()
            .chain(numbered)
            .filter(|entity| wears(*entity))
            .collect()
    }

    /// The box of the swarm that was named `name` as the world was made, which may be gone since.
    fn drawn_box(&self, name: &str) -> Option<EntityHandle> {
        let (first, count) = self.drawn?;
        let (_, number) = name.rsplit_once(NUMBER_SPACE)?;
        let rank = number.parse::<u64>().ok()?.checked_sub(FIRST_NUMBER)?;
        if rank >= count {
            return None;
        }
        // The boxes are made one after the other in a world where nothing was removed.
        let index = first.raw().index().checked_add(u32::try_from(rank).ok()?)?;
        let raw = t3dd_base::RawHandle::new(index, first.raw().generation());
        Some(EntityHandle::from_raw(raw))
    }

    /// Puts `entity` at `at`; whether it lives. A box of the swarm is kept within the walls it
    /// bounces on.
    pub(crate) fn place(&mut self, entity: EntityHandle, at: Vec3) -> bool {
        let (moves, sun) = self.read(entity).map_or((false, false), |values| {
            (values.velocity.per_step != Vec3::ZERO, values.is_sun())
        });
        let kept = if moves {
            at.max(BOX_MIN).min(BOX_MAX)
        } else {
            at
        };
        let placed = self
            .world
            .query(&mut self.placing, WorldVersion(0))
            .and_then(|mut query| query.get_mut(entity, |mut position| position.at = kept))
            .is_ok();
        self.changed(placed, sun)
    }

    /// Makes `entity` stand as `pose` says, its place kept as [`Self::place`] does; whether it
    /// lives.
    pub(crate) fn stand(&mut self, entity: EntityHandle, pose: Pose) -> bool {
        let turned = self
            .world
            .query(&mut self.posing, WorldVersion(0))
            .and_then(|mut query| {
                query.get_mut(entity, |(mut rotation, mut scale)| {
                    rotation.turn = pose.turn;
                    scale.by = pose.scale;
                })
            })
            .is_ok();
        turned && self.place(entity, pose.at)
    }

    /// Gives `entity` the colour `tint`; whether it lives.
    pub(crate) fn paint(&mut self, entity: EntityHandle, tint: Tint) -> bool {
        let painted = self
            .world
            .query(&mut self.painting, WorldVersion(0))
            .and_then(|mut query| query.get_mut(entity, |mut colour| *colour = tint))
            .is_ok();
        // The colour of a sun is not where its light comes from.
        self.changed(painted, false)
    }

    /// Shows `entity` in the view, or hides it; whether it lives.
    pub(crate) fn show(&mut self, entity: EntityHandle, shown: bool) -> bool {
        let sun = self.is_sun(entity);
        let set = self
            .world
            .query(&mut self.showing, WorldVersion(0))
            .and_then(|mut query| query.get_mut(entity, |mut seen| seen.shown = shown))
            .is_ok();
        self.changed(set, sun)
    }

    /// Gives `entity` the name `naming`; whether it lives.
    pub(crate) fn name(&mut self, entity: EntityHandle, naming: Naming) -> bool {
        let named = self
            .world
            .query(&mut self.naming, WorldVersion(0))
            .and_then(|mut query| query.get_mut(entity, |mut name| *name = naming))
            .is_ok();
        // A name is not seen in the view: counted apart from its edits.
        self.renames += u64::from(named);
        if named && !self.objects.contains(&entity) && !self.apart.contains(&entity) {
            self.apart.push(entity);
        }
        named
    }

    /// The names given since the world was made.
    pub(crate) fn renames(&self) -> u64 {
        self.renames
    }

    /// The rank of this world among those the editor made: another world, made again, has
    /// another, whatever it holds.
    pub(crate) fn birth(&self) -> u64 {
        self.birth
    }

    /// Makes an entity of `values`, at once; its handle.
    pub(crate) fn create(&mut self, values: &EntityValues) -> Result<EntityHandle, String> {
        let entity = create(&mut self.world, values)
            .map_err(|error| format!("an entity made: {error:?}"))?;
        self.entities += 1;
        self.lights += u64::from(values.is_light());
        // One with a speed is a box of the swarm: it moves at each step.
        if values.velocity.per_step == Vec3::ZERO {
            self.objects.push(entity);
        } else {
            self.swarm += 1;
            self.apart.push(entity);
        }
        self.changed(true, values.is_sun());
        Ok(entity)
    }

    /// Removes `entity`, at once: its components, to make it again; `None` if it was gone.
    pub(crate) fn remove(&mut self, entity: EntityHandle) -> Result<Option<EntityValues>, String> {
        let Some(values) = self.read(entity) else {
            return Ok(None);
        };
        self.world
            .destroy_now(entity)
            .map_err(|error| format!("an entity removed: {error:?}"))?;
        self.entities = self.entities.saturating_sub(1);
        self.lights = self.lights.saturating_sub(u64::from(values.is_light()));
        if values.velocity.per_step == Vec3::ZERO {
            self.objects.retain(|object| *object != entity);
        } else {
            self.swarm = self.swarm.saturating_sub(1);
            self.apart.retain(|moving| *moving != entity);
        }
        self.changed(true, values.is_sun());
        Ok(Some(values))
    }

    /// The direction the light of the sun comes from (towards it, from the origin), if the
    /// scene has a sun: the walk stops at the first sun shown. Sought again only after a sun was
    /// placed, shown or hidden, made or removed (a sun has no speed: a step never moves it), never
    /// at each image, nor for an edit of anything else (an entity dragged, image after image).
    pub(crate) fn towards_sun(&mut self) -> Option<Vec3> {
        if let Some(towards) = self.sun {
            return towards;
        }
        #[cfg(test)]
        {
            self.sun_walks += 1;
        }
        let mut found = None;
        let _ = self.visit_from(0, |_, seen| {
            let sun = seen.kind == EntityKind::Sun && seen.shown;
            if sun {
                found = Some(seen.at);
            }
            !sun
        });
        let towards = found.filter(|at| at.length() > 0.0).map(Vec3::normalize);
        self.sun = Some(towards);
        towards
    }
}

/// Makes an entity of `values` in `world`, at once: one that moves carries the mark of those that
/// move.
fn create(world: &mut World, values: &EntityValues) -> Result<EntityHandle, EcsError> {
    let components: [(&ComponentDecl, &dyn Reflect); _] = [
        (Position::DECL, &values.position),
        (Velocity::DECL, &values.velocity),
        (Tint::DECL, &values.tint),
        (Kind::DECL, &values.kind),
        (Extent::DECL, &values.extent),
        (Rotation::DECL, &values.rotation),
        (Scale::DECL, &values.scale),
        (Naming::DECL, &values.naming),
        (Visibility::DECL, &values.visibility),
        (Identity::DECL, &values.identity),
        // Last: the one a still entity goes without.
        (Moving::DECL, &MOVING),
    ];
    let used = match components.split_last() {
        Some((_, still)) if values.velocity.per_step == Vec3::ZERO => still,
        _ => &components[..],
    };
    world.create_now(&mut ReflectedValues(used))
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

/// An identity of the tests, of rank `rank`.
#[cfg(test)]
pub(crate) fn test_id(rank: u64) -> StableId {
    StableId::from_parts(1, rank)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step that fails pauses the world, draws it all the same and says why; nothing it holds is
    /// lost. The fault: the failure closed the editor, and the changes not saved were lost.
    #[test]
    fn a_step_that_fails_pauses_the_world_and_draws_it() {
        let Ok(mut swarm) = Swarm::new(3, None) else {
            panic!("a world of the test");
        };
        let entities = swarm.entities();
        swarm.leave_step_open();
        let mut drawn = 0;
        let mut image = |swarm: &mut Swarm| {
            swarm.step_and_draw(|_| {
                drawn += 1;
                Ok(())
            })
        };
        assert!(image(&mut swarm).is_err(), "said");
        assert!(swarm.paused(), "no step is tried at each image");
        assert_eq!(image(&mut swarm), Ok(()));
        assert_eq!(drawn, 2, "the view is drawn all the same");
        assert_eq!(swarm.entities(), entities);
    }

    #[test]
    fn the_swarm_moves_unless_paused() -> Result<(), String> {
        let mut swarm = Swarm::new(BASE_ENTITIES, Some(120))?;
        for _ in 0..3 {
            swarm.step_and_draw(|_| Ok(()))?;
        }
        assert_eq!(swarm.steps, 3);
        swarm.toggle_pause();
        swarm.step_and_draw(|_| Ok(()))?;
        assert_eq!(swarm.steps, 3, "a paused world does not step");
        assert!(swarm.paused());
        // Held for another project: no step, though the person did not pause it.
        swarm.toggle_pause();
        for (held, steps) in [(true, 3), (false, 4)] {
            swarm.hold(held);
            swarm.step_and_draw(|_| Ok(()))?;
            assert_eq!((swarm.steps, swarm.paused()), (steps, false));
        }
        let (step_ms, draw_ms) = swarm.mean_times_ms();
        assert!(step_ms >= 0.0 && draw_ms >= 0.0);
        Ok(())
    }

    #[test]
    fn every_box_of_the_swarm_stays_in_its_box_and_the_scene_stays_still() -> Result<(), String> {
        let mut swarm = Swarm::new(BASE_ENTITIES, Some(120))?;
        let mut scene = Vec::new();
        swarm.visit(|_, seen| {
            if !seen.moves {
                scene.push(seen.at);
            }
        })?;
        assert_eq!(scene.len(), SCENE.len());
        assert!(swarm.moving());
        for _ in 0..2000 {
            swarm.step_and_draw(|_| Ok(()))?;
        }
        let (mut seen_boxes, mut still) = (0_u64, Vec::new());
        swarm.visit(|_, seen| {
            if seen.moves {
                seen_boxes += 1;
                assert_eq!(seen.at.max(BOX_MIN).min(BOX_MAX), seen.at, "out of the box");
            } else {
                still.push(seen.at);
            }
        })?;
        assert_eq!(seen_boxes, BASE_ENTITIES);
        assert_eq!(still, scene, "what has no velocity does not move");
        Ok(())
    }

    #[test]
    fn an_entity_is_made_read_listed_and_removed() -> Result<(), String> {
        let mut swarm = Swarm::new(0, Some(120))?;
        assert!(!swarm.moving(), "the scene alone does not move");
        let values = EntityValues::newborn(3, test_id(3));
        let made = swarm.create(&values)?;
        let total = SCENE.len() as u64 + 1;
        assert_eq!(swarm.entities(), total);
        assert_eq!(swarm.read(made), Some(values));
        let blank = (made, unreachable_seen());
        let mut rows = [blank; 4];
        assert_eq!(
            swarm.rows(SCENE.len() - 1, &mut rows)?,
            2,
            "the last two rows"
        );
        assert!(rows[..2].iter().any(|(entity, _)| *entity == made));
        assert!(swarm.place(made, Vec3::new(1.0, 2.0, 3.0)));
        let placed = swarm.read(made).map(|values| values.position.at);
        assert_eq!(placed, Some(Vec3::new(1.0, 2.0, 3.0)));
        let other = Tint {
            red: values.tint.red.wrapping_add(1),
            ..values.tint
        };
        assert!(swarm.paint(made, other));
        assert!(swarm.show(made, false));
        assert_eq!(
            swarm
                .read(made)
                .map(|values| (values.tint, values.visibility.shown)),
            Some((other, false))
        );
        let still = swarm.still()?;
        assert_eq!(still.len(), SCENE.len() + 1);
        let (carried, handles) = Swarm::carrying(
            &still.iter().map(|(_, values)| *values).collect::<Vec<_>>(),
            0,
            Some(120),
        )?;
        assert_eq!(carried.entities(), total);
        assert_eq!(handles.len(), still.len());
        let values = swarm.read(made).ok_or("alive")?;
        assert_eq!(swarm.remove(made)?, Some(values));
        assert_eq!(swarm.read(made), None, "gone");
        assert_eq!(swarm.remove(made)?, None);
        assert_eq!(swarm.entities(), SCENE.len() as u64);
        assert!(swarm.towards_sun().is_some(), "the scene has a sun");
        Ok(())
    }

    /// A box that moves is found by the name the tree shows, the first and the last of the swarm as
    /// one named again, removed, or made again by an undo; no other name finds one.
    /// Fault caught: the boxes that move were left out of what a name is sought among.
    #[test]
    fn a_box_that_moves_is_found_by_its_name() -> Result<(), String> {
        let boxes = 5_000;
        let mut swarm = Swarm::new(boxes, Some(120))?;
        let mut names = GivenNames::default();
        let mut shown = Vec::new();
        swarm.visit(|entity, seen| {
            if seen.moves {
                let mut words = String::new();
                crate::panels::write_name(&mut words, seen.naming, &[]);
                shown.push((entity, words));
            }
        })?;
        assert_eq!(shown.len() as u64, boxes);
        for (entity, name) in &shown {
            assert_eq!(swarm.named(name, &[]), [*entity], "{name}");
        }
        for nobody in ["Box 5002", "Floor 2", "Box 02", "Box x"] {
            assert_eq!(swarm.named(nobody, &[]), [], "{nobody}");
        }
        let (entity, name) = shown.swap_remove(7);
        let naming = names.naming("Runner").ok_or("a name is kept")?;
        swarm.name(entity, naming);
        assert_eq!(swarm.named("Runner", names.all()), [entity]);
        assert_eq!(swarm.named(&name, names.all()), []);
        let values = swarm.remove(entity)?.ok_or("it lives")?;
        assert_eq!(swarm.named("Runner", names.all()), []);
        let again = swarm.create(&values)?;
        assert_eq!(swarm.named("Runner", names.all()), [again]);
        Ok(())
    }

    /// A box of the swarm removed, or one with a speed made, changes the count of those that
    /// move: once none is left, the world no longer moves (nor is the view drawn at each image).
    #[test]
    fn the_boxes_that_move_are_counted_as_they_are_made_and_removed() -> Result<(), String> {
        let mut swarm = Swarm::new(2, Some(120))?;
        assert_eq!(swarm.swarm(), 2);
        let mut moving = Vec::new();
        swarm.visit(|entity, seen| {
            if seen.moves {
                moving.push(entity);
            }
        })?;
        assert_eq!(moving.len(), 2);
        let mut taken = Vec::new();
        for entity in moving {
            taken.push(swarm.remove(entity)?.ok_or("alive")?);
        }
        assert_eq!(swarm.swarm(), 0);
        assert!(!swarm.moving(), "no box left that moves");
        // Made again (an undo): moving again; a box made still does not count.
        swarm.create(&taken[0])?;
        assert_eq!(swarm.swarm(), 1);
        assert!(swarm.moving());
        swarm.create(&EntityValues::newborn(3, test_id(3)))?;
        assert_eq!(swarm.swarm(), 1);
        Ok(())
    }

    /// The lights are counted as they are made and removed, as a walk of the world would count
    /// them: the properties of the scene read the count, never walk the world.
    #[test]
    fn the_lights_are_counted_as_they_are_made_and_removed() -> Result<(), String> {
        let mut swarm = Swarm::new(3, Some(120))?;
        let walked = |swarm: &mut Swarm| -> Result<(u64, Vec<EntityHandle>), String> {
            let mut lights = Vec::new();
            swarm.visit(|entity, seen| {
                if seen.kind.is_light() {
                    lights.push(entity);
                }
            })?;
            Ok((lights.len() as u64, lights))
        };
        let (count, lights) = walked(&mut swarm)?;
        assert!(count > 0, "the scene holds lights");
        assert_eq!(swarm.lights(), count);
        let first = lights.first().copied().ok_or("a light")?;
        let taken = swarm.remove(first)?.ok_or("alive")?;
        assert_eq!(swarm.lights(), walked(&mut swarm)?.0);
        swarm.create(&taken)?;
        swarm.create(&EntityValues::newborn(4, test_id(4)))?;
        assert_eq!(swarm.lights(), count);
        assert_eq!(swarm.lights(), walked(&mut swarm)?.0);
        Ok(())
    }

    /// The sun is sought once, then again only after an edit of a sun: never at each image, nor
    /// at each image of another entity dragged, even when the scene has none.
    #[test]
    fn the_sun_is_sought_again_only_after_an_edit_of_a_sun() -> Result<(), String> {
        let mut swarm = Swarm::new(0, Some(120))?;
        let sun = swarm.towards_sun();
        assert!(sun.is_some());
        for _ in 0..10 {
            assert_eq!(swarm.towards_sun(), sun);
        }
        assert_eq!(swarm.sun_walks, 1, "sought once");
        let (mut suns, mut others) = (Vec::new(), Vec::new());
        swarm.visit(|entity, seen| {
            if seen.kind == EntityKind::Sun {
                suns.push(entity);
            } else {
                others.push(entity);
            }
        })?;
        // The sun hidden: sought again, none.
        for entity in &suns {
            assert!(swarm.show(*entity, false));
        }
        assert_eq!(swarm.towards_sun(), None);
        assert_eq!(swarm.sun_walks, 2, "sought again after the edit of the sun");
        // Another entity dragged, placed at each image, painted, hidden: no walk more.
        let other = *others.first().ok_or("an entity other than the sun")?;
        for step in 0..10 {
            assert!(swarm.place(other, Vec3::new(step as f32, 0.0, 0.0)));
            assert_eq!(swarm.towards_sun(), None);
        }
        assert!(swarm.paint(other, Tint::default()));
        assert!(swarm.show(other, false));
        assert_eq!(swarm.towards_sun(), None);
        assert_eq!(swarm.sun_walks, 2, "never sought for another entity");
        // The sun shown and placed again: sought again, each time.
        for entity in &suns {
            assert!(swarm.show(*entity, true));
        }
        assert!(swarm.towards_sun().is_some());
        let first = *suns.first().ok_or("a sun")?;
        assert!(swarm.place(first, Vec3::new(0.0, 0.0, 5.0)));
        assert_eq!(swarm.towards_sun(), Some(Vec3::Z));
        assert_eq!(swarm.sun_walks, 4);
        Ok(())
    }

    /// A row of no entity, to fill a room of rows.
    fn unreachable_seen() -> Seen {
        Seen {
            at: Vec3::ZERO,
            tint: Tint::default(),
            kind: EntityKind::Cube,
            half: Vec3::ZERO,
            turn: Quat::IDENTITY,
            naming: Naming::default(),
            shown: true,
            moves: false,
        }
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
