//! The removals of the structure log (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md amendment 31 point 45): written a second
//! time in a ring of their own, read by `removals_since` alone — the destructions and the
//! components removed, never the creations, the additions or the links —, with the gap of the
//! log, by the world and by a share of the storage in a step, and nothing allocated once the
//! rings hold their room.

use t3dd_base::test_support::allocations_of;
use t3dd_base::{Rate, RateAnchor, TickIndex};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::test_support::{One, close_step, type_key, world_of_sets};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, EntityHandle, StepTime, StructureKind,
    StructureRecord, World,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use t3dd_base::test_support::Outcome;

/// A mark an entity is born with, and may lose.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "leave.mark")]
struct Mark(u32);

impl Component for Mark {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Mark>();
}

/// The types of the module `leave`.
static LEAVE_TYPES: ComponentSet = ComponentSet {
    module: "leave",
    components: &[Mark::DECL],
};

/// The nodes of each step of these tests.
const NODES: u64 = 4;

/// The rate of the steps of these tests: that of the machine of the tests (1/120 s).
const RATE: Rate = Rate::whole(120);

/// A world of the module `leave`.
fn world() -> Result<World, EcsError> {
    world_of_sets(&[&LEAVE_TYPES])
}

/// Opens the next step of `world`, past its boundary, and enters its node of rank `rank`;
/// the versions of the step.
fn in_node(world: &mut World, rank: u64) -> Result<VersionRange, EcsError> {
    let step = VersionRange::after(world.version(), NODES);
    let base = step.start.0;
    let time = StepTime {
        tick: TickIndex(base),
        anchor: RateAnchor::at_birth(RATE),
        variable_step: false,
    };
    world.open_step(step, time)?;
    world.enter_node(WorldVersion(base + rank))?;
    Ok(step)
}

/// `count` entities born with a mark.
fn born(world: &mut World, count: u32) -> Result<Vec<EntityHandle>, EcsError> {
    (0..count)
        .map(|at| world.create_now(&mut One(Some(Mark(at)))))
        .collect()
}

/// Records read, each with its version.
type Said = Vec<(WorldVersion, StructureRecord)>;

/// The removals after `since`, each with its version, and the gap.
fn removals(world: &World, since: WorldVersion) -> Result<(Said, Option<VersionRange>), EcsError> {
    let mut seen = Vec::new();
    let read = world.removals_since(since, &mut |version, record| seen.push((version, *record)))?;
    assert_eq!(read.records, u64::try_from(seen.len()).unwrap_or(u64::MAX));
    Ok((seen, read.gap))
}

/// The records of the whole log after `since` that say a removal: what `removals_since` gives.
fn removals_walked(world: &World, since: WorldVersion) -> Result<Said, EcsError> {
    let mut seen = Vec::new();
    world.log_since(since, &mut |version, record| {
        if matches!(
            record.kind(),
            StructureKind::Destroy | StructureKind::Remove
        ) {
            seen.push((version, *record));
        }
    })?;
    Ok(seen)
}

#[test]
fn removals_since_skips_births() -> Outcome {
    let mut world = world()?;
    let mark = type_key::<Mark>(&world)?;
    let cursor = world.version();
    // A step of a thousand births, two destructions and a mark removed, at its node 2; then,
    // at the boundary, a birth and a destruction.
    let step = in_node(&mut world, 2)?;
    let made = born(&mut world, 1000)?;
    let [first, second, third] = [made[10], made[500], made[999]];
    world.destroy_now(first)?;
    world.remove_now(third, mark)?;
    world.destroy_now(second)?;
    close_step(&mut world, step);
    let boundary = world.version();
    let late = born(&mut world, 1)?;
    world.destroy_now(late[0])?;
    let (seen, gap) = removals(&world, cursor)?;
    assert_eq!(gap, None);
    let said: Vec<_> = seen
        .iter()
        .map(|(version, record)| (*version, record.entity(), record.kind(), record.key()))
        .collect();
    let at_node = WorldVersion(step.start.0 + 2);
    assert_eq!(
        said,
        [
            (at_node, first, StructureKind::Destroy, None),
            (at_node, third, StructureKind::Remove, Some(mark)),
            (at_node, second, StructureKind::Destroy, None),
            (boundary, late[0], StructureKind::Destroy, None),
        ]
    );
    // The same records as the removals among every record of the log, from every version.
    for since in [cursor, step.start, at_node, boundary] {
        assert_eq!(removals(&world, since)?.0, removals_walked(&world, since)?);
    }
    // A step of births alone: nothing after its start, the callback never called.
    let after = world.version();
    let step = in_node(&mut world, 1)?;
    born(&mut world, 1000)?;
    close_step(&mut world, step);
    let (seen, gap) = removals(&world, after)?;
    assert_eq!((seen.len(), gap), (0, None));
    Ok(())
}

#[test]
fn removals_since_reports_a_gap() -> Outcome {
    let mut world = world()?;
    let cursor = world.version();
    let step = in_node(&mut world, 1)?;
    let made = born(&mut world, 4)?;
    world.destroy_now(made[0])?;
    close_step(&mut world, step);
    let removed = WorldVersion(step.start.0 + 1);
    let after = world.version();
    // Births only after the removal, then steps past the window of the log: the segment of the
    // removal goes.
    let births = in_node(&mut world, 1)?;
    born(&mut world, 4)?;
    close_step(&mut world, births);
    let window = world.rules().log_window();
    for _ in 0..=window {
        let empty = in_node(&mut world, 0)?;
        close_step(&mut world, empty);
    }
    let gaps = world.status()?.log_gaps;
    // A reader from before the removal is told the versions lost, the removal among them,
    // never a silence; the gap is counted.
    let (seen, gap) = removals(&world, cursor)?;
    assert!(seen.is_empty());
    let gap = gap.ok_or("no gap")?;
    assert!(gap.contains(removed), "{gap:?}");
    assert_eq!(world.status()?.log_gaps, gaps + 1);
    // A reader from after the removal lost only births: no removal to miss, no gap.
    assert_eq!(removals(&world, after)?, (Vec::new(), None));
    assert_eq!(world.status()?.log_gaps, gaps + 1);
    Ok(())
}

/// Fills `made` with entities born with a mark, each its rank in `made`.
fn create_marked(world: &mut World, made: &mut [EntityHandle]) -> Result<(), EcsError> {
    for (at, slot) in (0_u32..).zip(made.iter_mut()) {
        *slot = world.create_now(&mut One(Some(Mark(at))))?;
    }
    Ok(())
}

#[test]
fn removals_allocate_nothing_once_warm() -> Outcome {
    let mut world = world()?;
    let mark = type_key::<Mark>(&world)?;
    let mut cursor = world.version();
    let mut made = [EntityHandle::DANGLING; 32];
    // The node that ran, made once: `close_step` makes its own at each call.
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    // Each step creates entities, removes the mark of half of them, destroys them all, and the
    // removals are read: written in both rings and read, without a reserve of the log.
    let mut frame = |world: &mut World, cursor: &mut WorldVersion| -> Result<u64, EcsError> {
        let step = in_node(world, 2)?;
        create_marked(world, &mut made)?;
        for &entity in made.iter().step_by(2) {
            world.remove_now(entity, mark)?;
        }
        for &entity in &made {
            world.destroy_now(entity)?;
        }
        world.written_in(step, &ran);
        let read = world.removals_since(*cursor, &mut |_, _| {})?;
        *cursor = world.version();
        Ok(read.records)
    };
    // Once the window of the log is full, its rings keep their room.
    for _ in 0..=2 * world.rules().log_window() {
        frame(&mut world, &mut cursor)?;
    }
    let mut outcome = Ok(0);
    let allocations = allocations_of!(|| outcome = frame(&mut world, &mut cursor));
    // Each step reads its 32 destructions and 16 marks removed.
    assert_eq!(outcome?, 48);
    assert_eq!(allocations, 0);
    Ok(())
}

#[test]
fn a_share_reads_the_removals_in_a_step() -> Outcome {
    let mut world = world()?;
    // A share of the storage, kept from one step to the next as a node keeps it.
    let share = world.storage_binding()?.share();
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    let mut made = [EntityHandle::DANGLING; 16];
    let mut cursor = world.version();
    // Each step creates and destroys entities at its node 2; its node 3 reads the removals by
    // the share, in the step, from the version it read last.
    let mut frame = |world: &mut World, cursor: &mut WorldVersion| -> Result<u64, EcsError> {
        let step = in_node(world, 2)?;
        create_marked(world, &mut made)?;
        for &entity in &made {
            world.destroy_now(entity)?;
        }
        world.enter_node(WorldVersion(step.start.0 + 3))?;
        let read = share.removals_since(*cursor, &mut |_, _| {})?;
        assert_eq!(read.gap, None);
        *cursor = world.version();
        world.written_in(step, &ran);
        Ok(read.records)
    };
    // Once the window of the log is full, a read by the share allocates nothing.
    for _ in 0..=2 * world.rules().log_window() {
        frame(&mut world, &mut cursor)?;
    }
    let before = cursor;
    let mut outcome = Ok(0);
    let allocations = allocations_of!(|| outcome = frame(&mut world, &mut cursor));
    assert_eq!(outcome?, 16);
    assert_eq!(allocations, 0);
    // Steps without a change past the window: a reader from before the last destructions is
    // told the versions it lost, by the share as by the world.
    for _ in 0..=world.rules().log_window() {
        let empty = in_node(&mut world, 0)?;
        close_step(&mut world, empty);
    }
    let read = share.removals_since(before, &mut |_, _| {})?;
    assert_eq!(read.records, 0);
    let gap = read.gap.ok_or("no gap")?;
    assert!(gap.contains(WorldVersion(before.0 + 1)), "{gap:?}");
    Ok(())
}
