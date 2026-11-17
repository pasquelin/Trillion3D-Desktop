//! The worlds of each candidate, filled with the same population in the same order. Which
//! components an entity carries is one of three shapes.

use crate::components::{Health, Position, Tag, TagVisitor, Velocity, with_tag};
use crate::data::Population;
use crate::t1::{self, ChunkRule, Handle};

/// The components of the entities of a load.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// `Position`, `Velocity` (A1, A7, B1 A1).
    Moving,
    /// `Position`, `Velocity`, `Health` (A4, A5, A6, A8).
    Living,
    /// `Position`, `Velocity`, `Health` and one of 64 tags (A2, A3): 64 archetypes.
    Tagged,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Moving => "Position, Velocity",
            Shape::Living => "Position, Velocity, Health",
            Shape::Tagged => "Position, Velocity, Health, one tag of 64",
        }
    }
}

/// The world of T1, `Position` and `Health` tracked by row, `Velocity` read only.
pub fn t1(
    pop: &Population,
    shape: Shape,
    rule: ChunkRule,
) -> Result<(t1::World, Vec<Handle>), String> {
    let mut w = t1::World::new(rule);
    w.register::<Position>(true);
    w.register::<Velocity>(false);
    w.register::<Health>(true);
    w.register::<crate::components::Mass>(true);
    let mut handles = Vec::with_capacity(pop.len());
    for i in 0..pop.len() {
        let (p, v, h) = (pop.positions[i], pop.velocities[i], pop.healths[i]);
        let handle = match shape {
            Shape::Moving => w.spawn((p, v), 0),
            Shape::Living => w.spawn((p, v, h), 0),
            Shape::Tagged => w.spawn((p, v, h), t1::tag_bit(pop.tags[i])),
        };
        handles.push(handle.ok_or("the witness T1 refused to create an entity")?);
    }
    Ok((w, handles))
}

struct BevyTagged<'a> {
    world: &'a mut bevy_ecs::world::World,
    p: Position,
    v: Velocity,
    h: Health,
}

impl TagVisitor for BevyTagged<'_> {
    type Out = bevy_ecs::entity::Entity;
    fn visit<T: Tag>(self, tag: T) -> Self::Out {
        self.world.spawn((self.p, self.v, self.h, tag)).id()
    }
}

/// The world of `bevy_ecs`.
pub fn bevy(
    pop: &Population,
    shape: Shape,
) -> Result<(bevy_ecs::world::World, Vec<bevy_ecs::entity::Entity>), String> {
    let mut w = bevy_ecs::world::World::new();
    let mut entities = Vec::with_capacity(pop.len());
    for i in 0..pop.len() {
        let (p, v, h) = (pop.positions[i], pop.velocities[i], pop.healths[i]);
        let e = match shape {
            Shape::Moving => w.spawn((p, v)).id(),
            Shape::Living => w.spawn((p, v, h)).id(),
            Shape::Tagged => with_tag(
                pop.tags[i],
                BevyTagged {
                    world: &mut w,
                    p,
                    v,
                    h,
                },
            )
            .ok_or("a tag past 64")?,
        };
        entities.push(e);
    }
    Ok((w, entities))
}

struct HecsTagged<'a> {
    world: &'a mut hecs::World,
    p: Position,
    v: Velocity,
    h: Health,
}

impl TagVisitor for HecsTagged<'_> {
    type Out = hecs::Entity;
    fn visit<T: Tag>(self, tag: T) -> Self::Out {
        self.world.spawn((self.p, self.v, self.h, tag))
    }
}

/// The world of `hecs`.
pub fn hecs(pop: &Population, shape: Shape) -> Result<(hecs::World, Vec<hecs::Entity>), String> {
    let mut w = hecs::World::new();
    let mut entities = Vec::with_capacity(pop.len());
    for i in 0..pop.len() {
        let (p, v, h) = (pop.positions[i], pop.velocities[i], pop.healths[i]);
        let e = match shape {
            Shape::Moving => w.spawn((p, v)),
            Shape::Living => w.spawn((p, v, h)),
            Shape::Tagged => with_tag(
                pop.tags[i],
                HecsTagged {
                    world: &mut w,
                    p,
                    v,
                    h,
                },
            )
            .ok_or("a tag past 64")?,
        };
        entities.push(e);
    }
    Ok((w, entities))
}

/// Witness T0, "one `Vec<T>` per type, one archetype": the upper bound of a traversal, no
/// table and no chunk. Tags do not exist in it.
pub struct T0 {
    pub positions: Vec<Position>,
    pub velocities: Vec<Velocity>,
    pub healths: Vec<Health>,
}

pub fn t0(pop: &Population, shape: Shape) -> T0 {
    T0 {
        positions: pop.positions.clone(),
        velocities: pop.velocities.clone(),
        healths: if shape == Shape::Moving {
            Vec::new()
        } else {
            pop.healths.clone()
        },
    }
}
