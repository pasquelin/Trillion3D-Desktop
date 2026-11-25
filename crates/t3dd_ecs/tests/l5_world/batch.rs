//! The creation batches (docs/design/ecs.md §3.8, §3.22.3): a batch of the game and the
//! content of a cell cut by counts, the same on any machine, never inside a group; a batch of a
//! service by the clock; the origin and the births given to the observers.

use std::sync::{Arc, RwLock};

use t3dd_base::{ModuleName, StableId};
use t3dd_collections::ContentHash;
use t3dd_ecs::deferred::SectionId;
use t3dd_ecs::{
    AppliedFrom, BatchOrigin, BatchProgress, CellKey, ComponentKey, CreationBatch, EcsError,
    EcsRules, EntityHandle, StableIdentity, StructureKind, StructureObserver, StructureRecord,
    World,
};

use crate::machine;
use crate::support::{
    Aims, CHUNK_SIZES, Health, Heavy, Outcome, PartOf, Position, Velocity, key, layout, read, types,
};

/// What the observers of a world received: the origin of each application and its creations.
#[derive(Clone, Default)]
pub struct Seen {
    applied: Arc<RwLock<Vec<(AppliedFrom, u32)>>>,
}

impl Seen {
    /// The applications seen, and an observer to register.
    pub fn new() -> (Self, Box<dyn StructureObserver>) {
        let seen = Self::default();
        (seen.clone(), Box::new(seen.clone()))
    }

    /// What was seen so far.
    pub fn applied(&self) -> Vec<(AppliedFrom, u32)> {
        self.applied
            .read()
            .map(|applied| applied.clone())
            .unwrap_or_default()
    }
}

impl StructureObserver for Seen {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], from: &AppliedFrom) {
        let created = records
            .iter()
            .filter(|record| record.kind() == StructureKind::Create)
            .count();
        if let Ok(mut applied) = self.applied.write() {
            applied.push((*from, u32::try_from(created).unwrap_or(u32::MAX)));
        }
    }
}

/// A world of the module `game` made with `rules`.
fn world_with(rules: EcsRules) -> Result<World, EcsError> {
    World::new(&types()?, &rules)
}

/// Rules of chunks of `chunk` bytes, a batch of the game cut at `rows` rows and `bytes`
/// bytes per step, a step of `step_nanos`.
/// The length of one step on the test machine, read from its facts rather than written here.
fn machine_step() -> u64 {
    machine::facts(None).step_nanos
}

fn batch_rules(chunk: u32, rows: u32, bytes: u64, step_nanos: u64) -> EcsRules {
    let mut rules = machine::rules_with_chunk(chunk, 64);
    rules.world_batch_rows_per_step = rows;
    rules.world_batch_bytes_per_step = bytes;
    rules.facts.step_nanos = step_nanos;
    rules
}

/// A batch of `rows` rows of 16 bytes (a position, a velocity, a count of life), in groups of
/// `group` rows.
fn light_batch(world: &World, rows: u32, group: u32) -> Result<CreationBatch, EcsError> {
    let mut batch = CreationBatch::new(world.types());
    let keys = [
        key::<Position>(world)?,
        key::<Velocity>(world)?,
        key::<Health>(world)?,
    ];
    let section = batch.section(&keys)?;
    for row in 0..rows {
        let x = row as f32;
        batch
            .column(section, keys[0])?
            .push_reflected(&Position { x, y: -x })?;
        batch
            .column(section, keys[1])?
            .push_reflected(&Velocity { x })?;
        batch
            .column(section, keys[2])?
            .push_reflected(&Health(row))?;
    }
    group_rows(&mut batch, section, rows, &mut |_| group)?;
    Ok(batch)
}

/// Cuts the rows of `section` into groups of the sizes `size` gives, in order.
fn group_rows(
    batch: &mut CreationBatch,
    section: SectionId,
    rows: u32,
    size: &mut dyn FnMut(u32) -> u32,
) -> Result<(), EcsError> {
    let mut first = 0;
    let mut rank = 0;
    while first < rows {
        let count = size(rank).max(1).min(rows - first);
        batch.group(&[(section, first, count)])?;
        first += count;
        rank += 1;
    }
    Ok(())
}

/// A batch of `rows` rows of 512 bytes, in groups of `group` rows.
fn heavy_batch(world: &World, rows: u32, group: u32) -> Result<CreationBatch, EcsError> {
    let mut batch = CreationBatch::new(world.types());
    let heavy = key::<Heavy>(world)?;
    let section = batch.section(&[heavy])?;
    for row in 0..rows {
        let mut value = Heavy::default();
        value.words[0] = u64::from(row);
        batch.column(section, heavy)?.push_reflected(&value)?;
    }
    group_rows(&mut batch, section, rows, &mut |_| group)?;
    Ok(batch)
}

/// Applies `batch` call after call until it is done: what each call did.
fn apply_all(
    world: &mut World,
    batch: &mut CreationBatch,
    origin: BatchOrigin,
) -> Result<Vec<BatchProgress>, EcsError> {
    let mut calls = Vec::new();
    loop {
        let progress = world.apply_creation_batch(batch, origin)?;
        calls.push(progress);
        if progress.done() {
            return Ok(calls);
        }
        assert!(calls.len() < 10_000, "a batch that never ends");
    }
}

/// The rows of each call.
fn rows_per_call(calls: &[BatchProgress]) -> Vec<u32> {
    calls.iter().map(|call| call.rows_applied).collect()
}

/// The fingerprint `layout` and the cuts of a batch of the game of `rows` light rows in
/// groups of `group`, in a world of chunks of `chunk` bytes, of a step of `step_nanos`.
fn light_cuts(
    chunk: u32,
    rows: u32,
    group: u32,
    rows_per_step: u32,
    step_nanos: u64,
) -> Result<(ContentHash, Vec<BatchProgress>), EcsError> {
    let mut world = world_with(batch_rules(chunk, rows_per_step, 1 << 30, step_nanos))?;
    let mut batch = light_batch(&world, rows, group)?;
    let calls = apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    Ok((layout(&world)?, calls))
}

#[test]
fn world_batch_cut_by_rows() -> Outcome {
    // 10⁵ rows of 16 bytes, groups of 100, 16 384 rows per step: 163 whole groups per call.
    let (expected, calls) = light_cuts(CHUNK_SIZES[0], 100_000, 100, 16_384, machine_step())?;
    assert_eq!(
        rows_per_call(&calls),
        [16_300, 16_300, 16_300, 16_300, 16_300, 16_300, 2_200]
    );
    assert!(calls.iter().all(|call| call.oversized_groups == 0));
    // The same cuts and the same world with other chunks, and with a step of 1 ns, which every
    // call overruns: the cut never reads the clock.
    let (other, slow) = light_cuts(CHUNK_SIZES[1], 100_000, 100, 16_384, 1)?;
    assert_eq!(other, expected);
    assert_eq!(rows_per_call(&slow), rows_per_call(&calls));
    // Past its part of the step: counted and warned, the cut unchanged.
    assert!(slow.iter().all(|call| call.over_budget));

    // 10⁴ rows of 512 bytes at 2 MiB per step: the bytes are the smaller bound, 4 096 rows,
    // so 40 whole groups of 100.
    let mut world = world_with(batch_rules(CHUNK_SIZES[0], 16_384, 2 << 20, machine_step()))?;
    let mut batch = heavy_batch(&world, 10_000, 100)?;
    let calls = apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    assert_eq!(rows_per_call(&calls), [4_000, 4_000, 2_000]);
    assert_eq!(world.status()?.entities, 10_000);

    let mut slow = world_with(batch_rules(CHUNK_SIZES[0], 16_384, 2 << 20, 1))?;
    let mut batch = heavy_batch(&slow, 10_000, 100)?;
    let calls = apply_all(&mut slow, &mut batch, BatchOrigin::World)?;
    assert_eq!(rows_per_call(&calls), [4_000, 4_000, 2_000]);
    assert_eq!(slow.status()?.world_batch_over_budget, 3);
    assert_eq!(layout(&slow)?, layout(&world)?);
    Ok(())
}

#[test]
fn creation_batch_never_cuts_groups() -> Outcome {
    let mut world = world_with(batch_rules(CHUNK_SIZES[0], 500, 1 << 30, machine_step()))?;
    let (seen, observer) = Seen::new();
    world.add_structure_observer(observer);
    let mut batch = CreationBatch::new(world.types());
    let position = key::<Position>(&world)?;
    let section = batch.section(&[position])?;
    let rows = 5_000;
    for row in 0..rows {
        batch.column(section, position)?.push_reflected(&Position {
            x: row as f32,
            y: 0.0,
        })?;
    }
    // Groups of 1 to 299 rows, and one of 1 000 rows, past the bound.
    let mut sizes = Vec::new();
    group_rows(&mut batch, section, rows, &mut |rank| {
        let size = if rank == 7 {
            1_000
        } else {
            1 + (rank * 37) % 299
        };
        sizes.push(size);
        size
    })?;
    let calls = apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    // Each call ends on the end of a group.
    let mut ends = Vec::new();
    let mut end = 0;
    for size in &sizes {
        end += size.min(&rows);
        ends.push(end.min(rows));
    }
    let mut applied = 0;
    for call in &calls {
        applied += call.rows_applied;
        assert!(
            ends.contains(&applied),
            "a call ended inside a group: {applied}"
        );
        assert!(
            call.rows_applied <= 500 || call.oversized_groups == 1,
            "{call:?}"
        );
    }
    assert_eq!(applied, rows);
    // The group past the bound was applied whole, alone in its call, and counted.
    assert_eq!(
        calls.iter().map(|call| call.oversized_groups).sum::<u32>(),
        1
    );
    assert!(calls.iter().any(|call| call.rows_applied == 1_000));
    assert_eq!(world.status()?.oversized_groups, 1);
    // The births of each call follow each other, each call one application.
    let mut next = 0;
    for ((from, created), call) in seen.applied().iter().zip(&calls) {
        let AppliedFrom::Batch { origin, births } = from else {
            return Err(format!("{from:?}").into());
        };
        assert_eq!(*origin, BatchOrigin::World);
        assert_eq!(births.0, next);
        assert_eq!(births.1 - births.0, call.rows_applied);
        assert_eq!(*created, call.rows_applied);
        next = births.1;
    }
    assert_eq!(seen.applied().len(), calls.len());
    Ok(())
}

/// A world and its observer, a batch of `rows` light rows applied by `origin`, then a point of
/// application of a step that creates one entity.
fn origins(origin: BatchOrigin, rows: u32) -> Result<Vec<(AppliedFrom, u32)>, EcsError> {
    let mut world = world_with(batch_rules(CHUNK_SIZES[0], 100, 1 << 30, machine_step()))?;
    let (seen, observer) = Seen::new();
    world.add_structure_observer(observer);
    let mut batch = light_batch(&world, rows, 10)?;
    apply_all(&mut world, &mut batch, origin)?;
    let writer = world.add_writer(t3dd_ecs::SystemId(t3dd_tasks::NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.create(&mut crate::support::Bundle::at(1.0));
    })?;
    world.write_queued_now()?;
    Ok(seen.applied())
}

#[test]
fn batch_origin_reaches_observer() -> Outcome {
    let applied = origins(BatchOrigin::World, 250)?;
    assert_eq!(
        applied,
        [
            (
                AppliedFrom::Batch {
                    origin: BatchOrigin::World,
                    births: (0, 100)
                },
                100
            ),
            (
                AppliedFrom::Batch {
                    origin: BatchOrigin::World,
                    births: (100, 200)
                },
                100
            ),
            (
                AppliedFrom::Batch {
                    origin: BatchOrigin::World,
                    births: (200, 250)
                },
                50
            ),
            // An ordinary point of application: no batch.
            (AppliedFrom::StepPoint, 1),
        ]
    );
    // A batch of a service names its owner; its cut follows the clock: one call may take it
    // all.
    let owner = ModuleName("scene");
    let applied = origins(BatchOrigin::Service { owner }, 250)?;
    let (first, created) = applied.first().ok_or("nothing seen")?;
    assert_eq!(
        *first,
        AppliedFrom::Batch {
            origin: BatchOrigin::Service { owner },
            births: (0, *created)
        }
    );
    let created: u32 = applied
        .iter()
        .filter(|(from, _)| matches!(from, AppliedFrom::Batch { .. }))
        .map(|(_, created)| created)
        .sum();
    assert_eq!(created, 250);
    Ok(())
}

/// The origin of the content of the cell (3, 4, 5) at level 2.
fn cell_origin(version: u8) -> Result<BatchOrigin, Box<dyn std::error::Error>> {
    Ok(BatchOrigin::Cell {
        cell: CellKey::new(2, 3, 4, 5)?,
        version: ContentHash::of(&[version]),
    })
}

#[test]
fn cell_batch_origin_reaches_observer() -> Outcome {
    let origin = cell_origin(1)?;
    let applied = origins(origin, 150)?;
    assert_eq!(
        applied,
        [
            (
                AppliedFrom::Batch {
                    origin,
                    births: (0, 100)
                },
                100
            ),
            (
                AppliedFrom::Batch {
                    origin,
                    births: (100, 150)
                },
                50
            ),
            (AppliedFrom::StepPoint, 1),
        ]
    );
    Ok(())
}

#[test]
fn cell_batch_cut_by_counts_same_any_machine() -> Outcome {
    let origin = cell_origin(2)?;
    let mut seen: Option<(ContentHash, Vec<u32>)> = None;
    // Two sizes of chunk, a fast and a very slow step: the same cuts, the same world.
    for chunk in CHUNK_SIZES {
        for step_nanos in [machine_step(), 1] {
            let mut world = world_with(batch_rules(chunk, 1_000, 1 << 30, step_nanos))?;
            let mut batch = light_batch(&world, 10_000, 30)?;
            let calls = apply_all(&mut world, &mut batch, origin)?;
            let sight = (layout(&world)?, rows_per_call(&calls));
            assert_eq!(sight.1.first(), Some(&990));
            match &seen {
                None => seen = Some(sight),
                Some(expected) => assert_eq!(&sight, expected),
            }
        }
    }
    Ok(())
}

#[test]
fn batch_rows_reference_each_other_and_link() -> Outcome {
    let mut world = world_with(batch_rules(CHUNK_SIZES[0], 2, 1 << 30, machine_step()))?;
    let (census, observer) = crate::script::Census::new();
    world.add_structure_observer(observer);
    let mut batch = CreationBatch::new(world.types());
    let (position, aims, part_of) = (
        key::<Position>(&world)?,
        key::<Aims>(&world)?,
        key::<PartOf>(&world)?,
    );
    let whole = batch.section(&[position])?;
    let parts = batch.section(&[position, aims])?;
    batch
        .column(whole, position)?
        .push_reflected(&Position { x: 1.0, y: 1.0 })?;
    for row in 0..3 {
        batch.column(parts, position)?.push_reflected(&Position {
            x: 2.0,
            y: row as f32,
        })?;
        let target = batch.local_reference(whole, 0)?;
        batch
            .column(parts, aims)?
            .push_reflected(&Aims { target })?;
    }
    for row in 0..3 {
        batch.link(part_of, (parts, row), (whole, 0), &PartOf)?;
    }
    batch.group(&[(parts, 0, 3)])?;
    batch.group(&[(whole, 0, 1)])?;
    // Cut after the parts: their target is not created yet, their links wait for it.
    let calls = apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    assert_eq!(rows_per_call(&calls), [3, 1]);
    let mut whole_entity = EntityHandle::DANGLING;
    let mut sources = Vec::new();
    // The whole is the one entity without aims.
    for entity in census.live() {
        if !world.has(entity, aims)? {
            whole_entity = entity;
        }
    }
    world.for_each_source(part_of, whole_entity, &mut |source, _| sources.push(source))?;
    assert_eq!(sources.len(), 3);
    for source in sources {
        assert_eq!(read::<Aims>(&world, source)?.target, whole_entity);
    }
    // Destroying the whole destroys its parts.
    world.destroy_now(whole_entity)?;
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

#[test]
fn batch_refuses_an_identity_already_held() -> Outcome {
    let mut world = world_with(batch_rules(CHUNK_SIZES[0], 100, 1 << 30, machine_step()))?;
    let stable = key::<StableIdentity>(&world)?;
    let held = StableIdentity(StableId::from_parts(1, 1));
    world.create_now(&mut crate::support::Bundle {
        identity: Some(held),
        ..crate::support::Bundle::at(0.0)
    })?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[stable])?;
    for id in 0..3 {
        batch
            .column(section, stable)?
            .push_reflected(&StableIdentity(StableId::from_parts(1, id)))?;
    }
    batch.group(&[(section, 0, 3)])?;
    let calls = apply_all(&mut world, &mut batch, BatchOrigin::World)?;
    assert_eq!(calls[0].identities_refused, 1);
    assert_eq!(world.status()?.entities, 3);
    assert_eq!(world.status()?.identities_refused, 1);
    Ok(())
}

/// A link is not a column of a section: it is made by `CreationBatch::link`.
#[test]
fn batch_section_refuses_a_link() -> Outcome {
    let world = world_with(batch_rules(CHUNK_SIZES[0], 100, 1 << 30, machine_step()))?;
    let mut batch = CreationBatch::new(world.types());
    let part_of: ComponentKey = key::<PartOf>(&world)?;
    assert_eq!(batch.section(&[part_of]).err(), Some(EcsError::WrongType));
    Ok(())
}
