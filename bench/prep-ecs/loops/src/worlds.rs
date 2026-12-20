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
}

/// The chunks T1 really gives an archetype (and T1-B and the arrangement by segments,
/// converted from it): its rows per chunk, which the settings only bound (`None` without
/// chunks), and the bytes of its row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ChunkLayout {
    pub rows_per_chunk: Option<usize>,
    pub row_bytes: usize,
}

impl ChunkLayout {
    /// As the configuration of a case publishes it.
    pub fn json(self) -> serde_json::Value {
        serde_json::json!({ "rows_per_chunk": self.rows_per_chunk, "row_bytes": self.row_bytes })
    }
}

/// The chunks that `rule` gives the archetype of `shape` in T1 (with `Mass` as well, when
/// `with_mass`: the archetype A4 moves its changed entities to), read from a world of T1 built
/// with one entity of that shape: what the result publishes comes from the code that makes the
/// chunks, never from a formula of its own.
pub fn chunk_layout(rule: ChunkRule, shape: Shape, with_mass: bool) -> Result<ChunkLayout, String> {
    // One entity, whose values do not matter: only its archetype is read.
    let pop = Population::draw(1, 0, "chunk layout");
    let (mut w, handles) = t1(&pop, shape, rule)?;
    let h = *handles.first().ok_or("the chunk layout: no entity")?;
    if with_mass {
        w.insert(h, Mass(1.0))
            .ok_or("the chunk layout: Mass refused")?;
    }
    let (a, _) = w
        .locate(h)
        .ok_or("the chunk layout: the entity is not alive")?;
    let ps = w
        .store::<Position>()
        .ok_or("the chunk layout: no positions")?;
    let column = ps
        .column_index(a)
        .and_then(|c| ps.columns.get(c))
        .ok_or("the chunk layout: no column")?;
    Ok(ChunkLayout {
        // A column without chunks is one `Vec` that grows: no rows per chunk.
        rows_per_chunk: (column.shift() != t1::CONTIGUOUS_SHIFT).then(|| column.rows_per_chunk()),
        row_bytes: w.row_bytes(a).ok_or("the chunk layout: no archetype")?,
    })
}

/// A fraction as the name of a case writes it, in percent (`0.07` → `7%`): 15 significant
/// digits, all that a decimal keeps through an `f64`, so that the rounding of the product
/// (`0.07 * 100.0` is 7.000000000000001) never shows.
pub(crate) fn percent(fraction: f64) -> String {
    let percent = fraction * 100.0;
    let shown = format!("{percent:.14e}").parse().unwrap_or(percent);
    format!("{shown}%")
}

/// The empty world of T1, `Position`, `Health` and `Mass` tracked by row, `Velocity` read only.
pub(crate) fn t1_world(rule: ChunkRule) -> t1::World {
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

    #[test]
    fn a_fraction_is_named_by_the_decimal_a_person_wrote() {
        for (fraction, name) in [
            (0.07, "7%"),
            (0.29, "29%"),
            (0.01, "1%"),
            (0.0, "0%"),
            (1.0, "100%"),
            (0.0001, "0.01%"),
            (0.12345, "12.345%"),
        ] {
            assert_eq!(percent(fraction), name);
        }
    }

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
            // The bytes of a row, counted here apart from the code: one column per component,
            // none for a tag.
            let moving = size_of::<Position>() + size_of::<Velocity>();
            for (shape, row_bytes) in [
                (Shape::Moving, moving),
                (Shape::Living, moving + size_of::<Health>()),
                (Shape::Tagged, moving + size_of::<Health>()),
            ] {
                let built = t1(&pop, shape, rule);
                assert!(built.is_ok());
                let Ok((mut w, handles)) = built else { return };
                let published = chunk_layout(rule, shape, false);
                assert_eq!(
                    published,
                    Ok(ChunkLayout {
                        rows_per_chunk: rule.rows(row_bytes),
                        row_bytes,
                    }),
                    "{shape:?}"
                );
                let published = published.ok().and_then(|p| p.rows_per_chunk);
                // Every archetype of a whole world (the 64 of the tagged one) has the same.
                let rows = rows_of::<Position>(&w);
                assert!(!rows.is_empty());
                assert!(
                    rows.iter().all(|&r| Some(r) == published),
                    "{shape:?}: {rows:?} built, {published:?} published"
                );
                // A component added (A4's `Mass`): its archetype's row, one column more.
                assert!(w.insert(handles[0], Mass(1.0)).is_some());
                let with_mass = chunk_layout(rule, shape, true);
                let mass_bytes = row_bytes + size_of::<Mass>();
                assert_eq!(
                    with_mass,
                    Ok(ChunkLayout {
                        rows_per_chunk: rule.rows(mass_bytes),
                        row_bytes: mass_bytes,
                    })
                );
                assert_eq!(
                    rows_of::<Mass>(&w),
                    with_mass
                        .ok()
                        .and_then(|l| l.rows_per_chunk)
                        .into_iter()
                        .collect::<Vec<_>>()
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
        let none = chunk_layout(none, Shape::Moving, false);
        assert_eq!(none.map(|l| l.rows_per_chunk), Ok(None));
    }
}
