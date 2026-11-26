//! The same world on every architecture (lot L5 of `docs/design/ecs.md`): a hundred steps
//! of a world whose system computes with the maths of `t3dd_math` only and draws from the
//! generator of the world, positions in `f64`, its fingerprints by component compared with
//! fingerprints of reference kept in the repository. A bit apart fails, and the message
//! names the component and the step.
//!
//! The same bits from one architecture to the next come only from the portable path of
//! `t3dd_math` (its option `deterministic`): the test is built with it alone
//! (`required-features`), as `cargo test -p t3dd_ecs --features t3dd_math/deterministic`.
//! It runs on one thread and reads no file at run time (its reference enters by
//! `include_str!`): it builds for `wasm32-wasip1` as for the native targets.

use std::fmt::Write as _;
use std::sync::{Arc, RwLock};

use t3dd_base::TickIndex;
use t3dd_collections::ContentHash;
use t3dd_ecs::deferred::SystemId;
use t3dd_ecs::{
    AppliedFrom, BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl,
    ComponentFilter, ComponentSet, EcsError, EcsFacts, EcsRules, EntityHandle, IdentityKeys,
    StructureKind, StructureObserver, StructureRecord, TypeRegistry, World, WriterId,
};
use t3dd_math::transcendental::{atan2, cos, exp, ln, sin, sin_cos};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The fingerprints of reference: `step name fingerprint` on each line, `#` before a note.
const REFERENCE: &str = include_str!("l5_architectures/reference.txt");

/// The steps played.
const STEPS: u64 = 100;

/// Every how many steps the fingerprints are compared.
const COMPARED_EVERY: u64 = 25;

/// Every how many steps the system makes a body.
const BORN_EVERY: u64 = 3;

/// The glow under which a body is destroyed.
const DIM: f64 = 0.35;

/// The time of a step.
const STEP_SECONDS: f64 = 1.0 / 60.0;

/// The bodies the world starts with.
const FIRST_BODIES: u32 = 24;

/// A body on its orbit.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "orbit.orbit")]
pub struct Orbit {
    /// The distance to the centre.
    pub radius: f64,
    /// The angle on the orbit, in radians.
    pub angle: f64,
    /// The speed on the orbit, in radians per second.
    pub speed: f64,
}

/// The place of a body.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "orbit.place")]
pub struct Place {
    /// Along the first axis of the plane of the orbit.
    pub x: f64,
    /// Along the second axis of the plane of the orbit.
    pub y: f64,
    /// Off the plane of the orbit.
    pub z: f64,
}

/// The glow of a body: it fades, and the body goes when it is dim.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "orbit.glow")]
pub struct Glow {
    /// How bright the body is.
    pub level: f64,
}

impl Component for Orbit {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Orbit>();
}

impl Component for Place {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Place>();
}

impl Component for Glow {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Glow>();
}

/// The module `orbit`.
static ORBIT_TYPES: ComponentSet = ComponentSet {
    module: "orbit",
    components: &[Orbit::DECL, Place::DECL, Glow::DECL],
};

/// A body, moved into the world.
#[derive(Clone, Copy, Debug)]
struct Body {
    orbit: Option<Orbit>,
    place: Option<Place>,
    glow: Option<Glow>,
}

impl ComponentBundle for Body {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        if self.orbit.is_some() {
            visitor.component(Orbit::DECL, BundleValue::Moved(&mut self.orbit));
        }
        if self.place.is_some() {
            visitor.component(Place::DECL, BundleValue::Moved(&mut self.place));
        }
        if self.glow.is_some() {
            visitor.component(Glow::DECL, BundleValue::Moved(&mut self.glow));
        }
    }
}

/// The entities live, in the order of their creation, kept by an observer of the structure of
/// the world and read by the test between two steps.
#[derive(Clone, Default)]
struct Census {
    live: Arc<RwLock<Vec<EntityHandle>>>,
}

impl Census {
    /// The entities live now, copied into `out`.
    fn live_into(&self, out: &mut Vec<EntityHandle>) -> Result<(), String> {
        let live = self.live.read().map_err(|_| "the census is poisoned")?;
        out.clear();
        out.extend_from_slice(&live);
        Ok(())
    }
}

impl StructureObserver for Census {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        let mut live = self
            .live
            .write()
            .unwrap_or_else(|_| panic!("the census is poisoned"));
        for record in records {
            match record.kind() {
                StructureKind::Create => live.push(record.entity()),
                StructureKind::Destroy => live.retain(|entity| *entity != record.entity()),
                _ => {}
            }
        }
    }
}

/// A world of the module `orbit`, on a machine of a cache of 128 KiB and pages of 4 KiB,
/// its census, and the writer of its one system.
fn orbit_world() -> Result<(World, Census, WriterId), EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&ORBIT_TYPES);
    let types = registry.freeze()?;
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    let mut world = World::new(&types, &rules)?;
    let census = Census::default();
    world.add_structure_observer(Box::new(census.clone()));
    world.set_lanes(1)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    Ok((world, census, writer))
}

/// The value of `T` of `entity`, read through the reflection.
fn read<T: Component + Reflect + Copy>(world: &World, entity: EntityHandle) -> Result<T, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    let value = world.read_reflected(entity, key)?;
    t3dd_reflect::value_as::<T>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}

/// A mix of 32 bits of `value`, the same on every machine.
fn mix(value: u64) -> u32 {
    let mut x = value.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    u32::try_from(x & u64::from(u32::MAX)).unwrap_or(0)
}

/// A fraction in [0, 1] the same on every machine, drawn from `seed`.
fn fraction(seed: u64) -> f64 {
    f64::from(mix(seed)) / f64::from(u32::MAX)
}

/// The body made from `seed`.
fn body(seed: u64) -> Body {
    let radius = 1.0 + 9.0 * fraction(seed);
    let angle = 6.0 * fraction(seed ^ 0x51);
    let (s, c) = sin_cos(angle);
    Body {
        orbit: Some(Orbit {
            radius,
            angle,
            speed: 0.5 + 2.0 * fraction(seed ^ 0xA7),
        }),
        place: Some(Place {
            x: radius * c,
            y: radius * s,
            z: 0.0,
        }),
        glow: Some(Glow {
            level: 0.4 + fraction(seed ^ 0x3C),
        }),
    }
}

/// The body `orbit`, `glow` one step later: where it is, and how it glows.
fn moved(orbit: Orbit, glow: Glow) -> (Orbit, Place, Glow) {
    let angle = orbit.angle + orbit.speed * STEP_SECONDS;
    let (s, c) = sin_cos(angle);
    let radius = orbit.radius * (1.0 + 0.002 * cos(3.0 * angle));
    let place = Place {
        x: radius * c,
        y: radius * s,
        z: 0.25 * sin(atan2(s, c) * 2.0) * exp(-0.1 * radius),
    };
    let level = glow.level * exp(-0.01 * ln(1.0 + radius));
    (
        Orbit {
            radius,
            angle,
            speed: orbit.speed,
        },
        place,
        Glow { level },
    )
}

/// A body and what it becomes: its values one step later, or nothing when it goes.
type Next = (EntityHandle, Option<(Orbit, Place, Glow)>);

/// The system of the step `step`: each body moves and fades, the dim ones go, and a body is
/// made every `BORN_EVERY` steps, from a draw of the generator of the world. Written as
/// deferred changes, applied at the end.
fn play_step(
    world: &mut World,
    writer: WriterId,
    step: u64,
    live: &[EntityHandle],
    next: &mut Vec<Next>,
) -> Result<(), EcsError> {
    next.clear();
    for &entity in live {
        let (orbit, place, glow) =
            moved(read::<Orbit>(world, entity)?, read::<Glow>(world, entity)?);
        next.push((entity, (glow.level >= DIM).then_some((orbit, place, glow))));
    }
    let seed = u64::from(world.random().draw(0, TickIndex(step), 0)[0]);
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        for (row, &(entity, values)) in (0_u32..).zip(next.iter()) {
            deferred.at_row(row);
            match values {
                Some((orbit, place, glow)) => {
                    deferred.insert(entity, orbit);
                    deferred.insert(entity, place);
                    deferred.insert(entity, glow);
                }
                None => deferred.destroy(entity),
            }
        }
        if step.is_multiple_of(BORN_EVERY) {
            deferred.at_row(u32::try_from(next.len()).unwrap_or(u32::MAX));
            deferred.create(&mut body(seed));
        }
    })?;
    world.write_queued_now()?;
    Ok(())
}

/// The components the system writes, by their stable names.
const WRITTEN: [&str; 3] = ["orbit.glow", "orbit.orbit", "orbit.place"];

/// The fingerprint of each component the system writes, by name.
fn by_component(world: &World) -> Result<Vec<(&'static str, ContentHash)>, EcsError> {
    let mut out = [("", ContentHash::of(b"")); WRITTEN.len()];
    let filter = ComponentFilter::Named(&WRITTEN);
    let count = world.fingerprint_components(&filter, IdentityKeys::Layout, &mut out)?;
    assert_eq!((count.written, count.total), (WRITTEN.len(), WRITTEN.len()));
    Ok(out
        .get(..count.written)
        .map(<[_]>::to_vec)
        .unwrap_or_default())
}

/// The fingerprints of reference, `(step, name, fingerprint)`: a line not of that form is
/// an error, never a line passed over.
fn references() -> Result<Vec<(u64, &'static str, ContentHash)>, String> {
    REFERENCE
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let wrong =
                || format!("a line of the reference is not `step name fingerprint`: {line}");
            let mut words = line.split_whitespace();
            let step = words.next().and_then(|word| word.parse::<u64>().ok());
            let name = words.next();
            let fingerprint = words.next().and_then(|word| ContentHash::parse(word).ok());
            match (step, name, fingerprint, words.next()) {
                (Some(step), Some(name), Some(fingerprint), None) => Ok((step, name, fingerprint)),
                _ => Err(wrong()),
            }
        })
        .collect()
}

#[test]
fn a_hundred_steps_of_the_maths_of_t3dd_math_give_the_fingerprints_of_reference() -> Outcome {
    let (mut world, census, writer) = orbit_world()?;
    for seed in 0..FIRST_BODIES {
        world.create_now(&mut body(u64::from(seed) + 1_000))?;
    }
    let references = references()?;
    let mut live = Vec::new();
    let mut next = Vec::new();
    let mut table = String::new();
    let mut first_apart: Option<String> = None;
    let mut compared = 0_usize;
    for step in 1..=STEPS {
        census.live_into(&mut live)?;
        play_step(&mut world, writer, step, &live, &mut next)?;
        if !step.is_multiple_of(COMPARED_EVERY) {
            continue;
        }
        for (name, fingerprint) in by_component(&world)? {
            writeln!(table, "{step} {name} {fingerprint}")?;
            compared += 1;
            let expected = references
                .iter()
                .find(|&&(at, named, _)| at == step && named == name)
                .map(|&(_, _, hash)| hash);
            if first_apart.is_none() && expected != Some(fingerprint) {
                first_apart = Some(format!(
                    "the component {name} at the step {step}: {fingerprint}, the reference {}",
                    expected.map_or_else(|| "has none".to_owned(), |hash| hash.to_string())
                ));
            }
        }
    }
    // The first fingerprint apart is told first: the component and the step, whatever else
    // differs.
    if let Some(apart) = first_apart {
        return Err(format!("{apart}\nthe fingerprints of this build:\n{table}").into());
    }
    // The world lived: bodies came, and some went.
    census.live_into(&mut live)?;
    let alive = u64::try_from(live.len())?;
    let made = u64::from(FIRST_BODIES) + STEPS / BORN_EVERY;
    assert!(
        alive > 10 && alive < made,
        "{alive} bodies alive of {made} made"
    );
    assert_eq!(
        references.len(),
        compared,
        "the reference holds other lines"
    );
    Ok(())
}
