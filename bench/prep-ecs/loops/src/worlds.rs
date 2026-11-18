//! The worlds of each candidate, filled with the same population in the same order. Which
//! components an entity carries is one of three shapes.

use crate::components::{Health, Mass, Position, Tag, TagVisitor, Velocity, with_tag};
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

    /// The bytes of one row of its archetype in T1: one column per component, none for a tag.
    pub fn row_bytes(self) -> usize {
        let moving = size_of::<Position>() + size_of::<Velocity>();
        match self {
            Shape::Moving => moving,
            Shape::Living | Shape::Tagged => moving + size_of::<Health>(),
        }
    }
}

/// The chunks that `rule` really gives to the archetype of `shape` in T1 (and in T1-B and the
/// arrangement by segments, converted from it), for the configuration of a case: its rows per
/// chunk (`null` without chunks), which the settings only bound, and the bytes of its row.
pub fn chunk_config(rule: ChunkRule, shape: Shape) -> serde_json::Value {
    chunk_config_of_row(rule, shape.row_bytes())
}

/// The same for an archetype whose row takes `row_bytes`.
pub fn chunk_config_of_row(rule: ChunkRule, row_bytes: usize) -> serde_json::Value {
    serde_json::json!({
        "rows_per_chunk": rule.rows(row_bytes),
        "row_bytes": row_bytes,
    })
}

/// The empty world of T1, `Position` and `Health` tracked by row, `Velocity` read only.
fn t1_world(rule: ChunkRule) -> t1::World {
    let mut w = t1::World::new(rule);
    w.register::<Position>(true);
    w.register::<Velocity>(false);
    w.register::<Health>(true);
    w.register::<Mass>(true);
    w
}

/// The world of T1.
pub fn t1(
    pop: &Population,
    shape: Shape,
    rule: ChunkRule,
) -> Result<(t1::World, Vec<Handle>), String> {
    fill_t1(t1_world(rule), pop, shape)
}

/// The world of T1 of living entities, its room reserved once, exactly, before they are
/// created one by one (`World::reserve`: A8, beside the batches of `bevy_ecs` and `hecs`).
pub fn t1_reserved(pop: &Population, rule: ChunkRule) -> Result<(t1::World, Vec<Handle>), String> {
    let mut w = t1_world(rule);
    w.reserve::<(Position, Velocity, Health)>(0, pop.len())
        .ok_or("the witness T1 refused a reserve")?;
    fill_t1(w, pop, Shape::Living)
}

/// `pop` created in `w`, one entity at a time.
fn fill_t1(
    mut w: t1::World,
    pop: &Population,
    shape: Shape,
) -> Result<(t1::World, Vec<Handle>), String> {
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

struct BevyTagged<'a, H> {
    world: &'a mut bevy_ecs::world::World,
    p: Position,
    v: Velocity,
    h: H,
}

impl<H: bevy_ecs::component::Component> TagVisitor for BevyTagged<'_, H> {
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
    bevy_with(pop, shape, |h| h)
}

/// The world of `bevy_ecs`, the health of each entity given as `health` makes it (the same
/// value in another type: A6's type with a summary tick).
pub fn bevy_with<H: bevy_ecs::component::Component>(
    pop: &Population,
    shape: Shape,
    health: impl Fn(Health) -> H,
) -> Result<(bevy_ecs::world::World, Vec<bevy_ecs::entity::Entity>), String> {
    let mut w = bevy_ecs::world::World::new();
    let mut entities = Vec::with_capacity(pop.len());
    for i in 0..pop.len() {
        let (p, v) = (pop.positions[i], pop.velocities[i]);
        let e = match shape {
            Shape::Moving => w.spawn((p, v)).id(),
            Shape::Living => w.spawn((p, v, health(pop.healths[i]))).id(),
            Shape::Tagged => with_tag(
                pop.tags[i],
                BevyTagged {
                    world: &mut w,
                    p,
                    v,
                    h: health(pop.healths[i]),
                },
            )
            .ok_or("a tag past 64")?,
        };
        entities.push(e);
    }
    Ok((w, entities))
}

/// The world of `bevy_ecs` of living entities, made by `World::spawn_batch` (its columns
/// reserved once, exactly: A8).
pub fn bevy_batch(pop: &Population) -> (bevy_ecs::world::World, Vec<bevy_ecs::entity::Entity>) {
    let mut w = bevy_ecs::world::World::new();
    let entities = w
        .spawn_batch((0..pop.len()).map(|i| (pop.positions[i], pop.velocities[i], pop.healths[i])))
        .collect();
    (w, entities)
}

/// The world of `hecs` of living entities, made by `World::spawn_batch` (A8).
pub fn hecs_batch(pop: &Population) -> (hecs::World, Vec<hecs::Entity>) {
    let mut w = hecs::World::new();
    let entities = w
        .spawn_batch((0..pop.len()).map(|i| (pop.positions[i], pop.velocities[i], pop.healths[i])))
        .collect();
    (w, entities)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows per chunk of every column of `T` in `w`.
    fn rows_of<T: t1::Stored>(w: &t1::World) -> Vec<usize> {
        w.store::<T>()
            .map(|s| s.columns.iter().map(t1::Column::rows_per_chunk).collect())
            .unwrap_or_default()
    }

    #[test]
    fn the_published_chunk_is_the_one_built() {
        let pop = Population::draw(300, 3, "t");
        // The least rounded up (100 gives 128), the target rounded down, the most kept.
        for (target, least) in [(1024, 8), (4096, 100), (64, 3)] {
            let rule = ChunkRule {
                target_bytes: Some(target),
                min_rows: least,
                max_rows: 1024,
                spare_per_column: 1,
                segment_blocks: 4,
            };
            for shape in [Shape::Moving, Shape::Living, Shape::Tagged] {
                let built = t1(&pop, shape, rule);
                assert!(built.is_ok());
                let Ok((mut w, handles)) = built else { return };
                let published = chunk_config(rule, shape)["rows_per_chunk"].as_u64();
                let rows = rows_of::<Position>(&w);
                assert!(!rows.is_empty());
                assert!(
                    rows.iter().all(|&r| Some(r as u64) == published),
                    "{shape:?}: {rows:?} built, {published:?} published"
                );
                // A component added (A4's `Mass`): its archetype's row, one column more.
                assert!(w.insert(handles[0], Mass(1.0)).is_some());
                let with_mass = rule.rows(shape.row_bytes() + size_of::<Mass>());
                assert_eq!(
                    rows_of::<Mass>(&w),
                    with_mass.into_iter().collect::<Vec<_>>()
                );
            }
        }
        let none = ChunkRule {
            target_bytes: None,
            min_rows: 8,
            max_rows: 1024,
            spare_per_column: 1,
            segment_blocks: 4,
        };
        assert!(chunk_config(none, Shape::Moving)["rows_per_chunk"].is_null());
    }
}
