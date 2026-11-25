//! A script of changes of structure, the same on every machine: what each item of a step
//! does is decided by a mix of the step and of the item alone. Recorded in a deferred writer,
//! it is applied by the world in the order of the key; applied at once, item after item, it is
//! the naive model the deferred application must match.

use std::sync::{Arc, RwLock};

use t3dd_base::{FieldPath, StableId, TickIndex};
use t3dd_ecs::{
    AppliedFrom, ComponentKey, DeferredWriter, EcsError, EntityHandle, Random, StableIdentity,
    StructureKind, StructureObserver, StructureRecord, World,
};

use crate::support::{
    Aims, Bundle, Cell, Heavy, Holds, Mood, PartOf, Remembers, Velocity, key, mix,
};

/// The keys and the path a script needs.
#[derive(Clone, Copy)]
pub struct Keys {
    pub velocity: ComponentKey,
    pub mood: ComponentKey,
    pub aims: ComponentKey,
    pub holds: ComponentKey,
    pub part_of: ComponentKey,
    pub remembers: ComponentKey,
    pub cell: ComponentKey,
    /// The path of `Aims::target`.
    pub target: FieldPath,
}

impl Keys {
    /// The keys of `world`.
    pub fn of(world: &World) -> Result<Self, Box<dyn std::error::Error>> {
        let mut target = FieldPath::EMPTY;
        target.push(0)?;
        Ok(Self {
            velocity: key::<Velocity>(world)?,
            mood: key::<Mood>(world)?,
            aims: key::<Aims>(world)?,
            holds: key::<Holds>(world)?,
            part_of: key::<PartOf>(world)?,
            remembers: key::<Remembers>(world)?,
            cell: key::<Cell>(world)?,
            target,
        })
    }
}

/// One change of a script.
#[derive(Clone, Copy, Debug)]
pub enum Act {
    /// An entity created.
    Create(Bundle),
    /// Entities created from one template.
    CreateMany(Bundle, u32),
    /// An entity destroyed.
    Destroy(EntityHandle),
    /// A velocity given.
    Speed(EntityHandle, f32),
    /// The velocity taken away.
    Slow(EntityHandle),
    /// A cell given: the row changes group, or the entity archetype.
    Move(EntityHandle, u32),
    /// The cell of an entity that has one changed: its row changes group.
    Regroup(EntityHandle, u32),
    /// A mood given, kept by key.
    Feel(EntityHandle, f32),
    /// The mood taken away.
    Calm(EntityHandle),
    /// A link `Holds` made.
    Hold(EntityHandle, EntityHandle),
    /// A link `Holds` undone.
    Release(EntityHandle, EntityHandle),
    /// A link `PartOf` made: the source dies with its target.
    Join(EntityHandle, EntityHandle),
    /// A link `Remembers` made: it dangles once its target is gone.
    Remember(EntityHandle, EntityHandle),
    /// An entity created, and the entity given aims at it.
    AimNew(EntityHandle),
}

/// The bundle of a creation decided by `r`; with a stable identity `id` when given.
fn bundle(r: u32, id: Option<u64>) -> Bundle {
    let x = (r % 1000) as f32;
    let mut bundle = Bundle::at(x);
    bundle.aims = Some(Aims::default());
    if r & (1 << 10) != 0 {
        bundle.velocity = Some(Velocity { x: -x });
    }
    if r & (1 << 11) != 0 {
        bundle.cell = Some(Cell((r >> 12) % 4));
    }
    if r & (1 << 14) != 0 {
        bundle.mood = Some(Mood { level: x });
    }
    if r & (0b111 << 15) == 0 {
        let mut heavy = Heavy::default();
        heavy.words[0] = u64::from(r);
        bundle.heavy = Some(heavy);
    }
    if r & (1 << 18) != 0 {
        bundle.frozen = Some(crate::support::Frozen);
    }
    bundle.identity = id.map(|id| StableIdentity(StableId::from_parts(5, id)));
    bundle
}

/// The word the generator of the world draws for the item `item` of the step `step`.
pub fn drawn(random: &Random<'_>, step: u64, item: u32) -> u32 {
    random.draw(u64::from(item), TickIndex(step), 0)[0]
}

/// The kinds of changes a script makes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mix {
    /// Every kind.
    All,
    /// Creations in cells, and rows that change cell: by `regroup` and by `insert`.
    Groups,
    /// Creations, links of the three rules, destructions: the cleanup of links and its
    /// cascades.
    Links,
    /// As many creations as destructions of distinct entities, values given and rows moved:
    /// a population that keeps its size, for the tests of allocation.
    Steady,
}

/// What the item `item` of the step `step` does in a script of `mix`, `known` the entities
/// live at the start of the step, `drawn` the word the world drew for it (`drawn`).
pub fn act(mix_of: Mix, step: u64, item: u32, known: &[EntityHandle], drawn: u32) -> Act {
    let r = mix((step << 32) | u64::from(item));
    let id = (step << 32) | u64::from(item);
    let len = known.len();
    if len == 0 {
        return Act::Create(bundle(r, Some(id)));
    }
    let k = known[(r >> 8) as usize % len];
    let m = known[(r >> 20) as usize % len];
    match mix_of {
        Mix::All => match r % 16 {
            0..=3 => Act::Create(bundle(r, Some(id))),
            4 => Act::CreateMany(bundle(r, None), 1 + (r >> 24) % 4),
            5 | 6 => Act::Destroy(k),
            7 => Act::Speed(k, (drawn >> 8) as f32),
            8 => Act::Slow(k),
            9 if r & (1 << 28) != 0 => Act::Regroup(k, (r >> 24) % 4),
            9 => Act::Move(k, (r >> 24) % 4),
            10 => Act::Feel(k, (drawn >> 8) as f32),
            11 => Act::Calm(k),
            12 => Act::Hold(k, m),
            13 => Act::Release(k, m),
            14 => Act::Join(k, m),
            _ => Act::AimNew(k),
        },
        Mix::Groups => match r % 8 {
            0 | 1 => {
                let mut bundle = bundle(r, Some(id));
                bundle.cell = Some(Cell(drawn % 16));
                Act::Create(bundle)
            }
            2 => Act::Destroy(k),
            3 => Act::Move(k, drawn % 16),
            _ => Act::Regroup(k, drawn % 16),
        },
        Mix::Links => match r % 8 {
            0 | 1 => Act::Create(bundle(r, Some(id))),
            2 => Act::Destroy(k),
            3 => Act::Hold(k, m),
            4 => Act::Release(k, m),
            5 => Act::Join(k, m),
            6 => Act::Remember(k, m),
            _ => Act::Destroy(m),
        },
        Mix::Steady => {
            // A distinct entity per item and per system (the system is the millions of the
            // item): a destruction, a speed and a move never aim at the same one.
            let (system, at) = ((item / 1_000_000) as usize, (item % 1_000_000) as usize);
            let distinct = known[(at * 2 + system + step as usize * 3) % len];
            match item % 4 {
                0 => Act::Create(bundle(r, None)),
                1 => Act::Destroy(distinct),
                2 => Act::Speed(distinct, (drawn >> 8) as f32),
                _ => Act::Move(distinct, drawn % 4),
            }
        }
    }
}

/// Records `act` in `writer`, at the row it is at.
pub fn record(writer: &mut DeferredWriter<'_>, keys: &Keys, act: Act) {
    match act {
        Act::Create(mut bundle) => {
            writer.create(&mut bundle);
        }
        Act::CreateMany(mut bundle, n) => {
            writer.create_n(&mut bundle, n);
        }
        Act::Destroy(entity) => writer.destroy(entity),
        Act::Speed(entity, x) => writer.insert(entity, Velocity { x }),
        Act::Slow(entity) => writer.remove(entity, keys.velocity),
        Act::Move(entity, cell) => writer.insert(entity, Cell(cell)),
        Act::Regroup(entity, cell) => writer.regroup(entity, Cell(cell)),
        Act::Feel(entity, level) => writer.insert(entity, Mood { level }),
        Act::Calm(entity) => writer.remove(entity, keys.mood),
        Act::Hold(source, target) => writer.relate(source, target, Holds),
        Act::Release(source, target) => writer.unrelate::<Holds>(source, target),
        Act::Join(source, target) => writer.relate(source, target, PartOf),
        Act::Remember(source, target) => writer.relate(source, target, Remembers),
        Act::AimNew(entity) => {
            let made = writer.create(&mut Bundle {
                aims: Some(Aims::default()),
                ..Bundle::at(7.0)
            });
            writer.set_ref(entity, keys.aims, keys.target, made);
        }
    }
}

/// The entities `act` creates.
pub fn creations(act: Act) -> u32 {
    match act {
        Act::Create(_) | Act::AimNew(_) => 1,
        Act::CreateMany(_, n) => n,
        _ => 0,
    }
}

/// Applies `act` at once to `world`, the handles of its creations taken from `reserved`:
/// what the deferred application must give. A change the world refuses (a stale entity, a
/// link to itself) is skipped, as the deferred application skips it.
pub fn apply_now(
    world: &mut World,
    keys: &Keys,
    act: Act,
    reserved: &mut dyn Iterator<Item = EntityHandle>,
) -> Result<(), EcsError> {
    let mut next = || reserved.next().ok_or(EcsError::Full);
    let outcome = match act {
        Act::Create(mut bundle) => world.create_reserved_now(next()?, &mut bundle).map(drop),
        Act::CreateMany(bundle, n) => {
            for _ in 0..n {
                world.create_reserved_now(next()?, &mut bundle.clone())?;
            }
            Ok(())
        }
        Act::Destroy(entity) => world.destroy_now(entity),
        Act::Speed(entity, x) => world.insert_now(entity, Velocity { x }),
        Act::Slow(entity) => world.remove_now(entity, keys.velocity),
        Act::Move(entity, cell) => world.insert_now(entity, Cell(cell)),
        Act::Regroup(entity, cell) => {
            if world.contains(entity) && world.has(entity, keys.cell)? {
                world.insert_now(entity, Cell(cell))
            } else {
                Ok(())
            }
        }
        Act::Feel(entity, level) => world.insert_now(entity, Mood { level }),
        Act::Calm(entity) => world.remove_now(entity, keys.mood),
        Act::Hold(source, target) => world.relate_now(keys.holds, source, target, &Holds),
        Act::Release(source, target) => world.unrelate_now(keys.holds, source, target).map(drop),
        Act::Join(source, target) => world.relate_now(keys.part_of, source, target, &PartOf),
        Act::Remember(source, target) => {
            world.relate_now(keys.remembers, source, target, &Remembers)
        }
        Act::AimNew(entity) => {
            let made = world.create_reserved_now(
                next()?,
                &mut Bundle {
                    aims: Some(Aims::default()),
                    ..Bundle::at(7.0)
                },
            )?;
            world.insert_now(entity, Aims { target: made })
        }
    };
    match outcome {
        Err(EcsError::Stale | EcsError::NoComponent) => Ok(()),
        other => other,
    }
}

/// The entities live in a world, in the order of their creation, kept by an observer of its
/// structure: what a script picks from.
#[derive(Clone, Default)]
pub struct Census {
    lists: Arc<RwLock<Lists>>,
}

/// The entities live, and the room to note those destroyed by one application.
#[derive(Default)]
struct Lists {
    live: Vec<EntityHandle>,
    gone: Vec<EntityHandle>,
}

impl Census {
    /// A census, and its observer, to register with a world.
    pub fn new() -> (Self, Box<dyn StructureObserver>) {
        let census = Self::default();
        let observer = Box::new(census.clone());
        (census, observer)
    }

    /// The lists, read; a lock left poisoned by a failed test fails the next.
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Lists> {
        self.lists
            .read()
            .unwrap_or_else(|_| panic!("the census is poisoned"))
    }

    /// The entities live now.
    pub fn live(&self) -> Vec<EntityHandle> {
        self.read().live.clone()
    }

    /// Calls `f` with the entities live now, without a copy.
    pub fn with_live<R>(&self, f: impl FnOnce(&[EntityHandle]) -> R) -> R {
        f(&self.read().live)
    }

    /// Copies the entities live now into `out`, its room kept.
    pub fn live_into(&self, out: &mut Vec<EntityHandle>) {
        out.clear();
        out.extend_from_slice(&self.read().live);
    }
}

impl StructureObserver for Census {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        let mut lists = self
            .lists
            .write()
            .unwrap_or_else(|_| panic!("the census is poisoned"));
        let Lists { live, gone } = &mut *lists;
        gone.clear();
        for record in records {
            match record.kind() {
                StructureKind::Create => live.push(record.entity()),
                StructureKind::Destroy => gone.push(record.entity()),
                _ => {}
            }
        }
        // The destroyed taken out in one pass, the order of the others kept: never a search
        // per destruction.
        if !gone.is_empty() {
            gone.sort_unstable();
            live.retain(|entity| gone.binary_search(entity).is_err());
        }
    }
}
