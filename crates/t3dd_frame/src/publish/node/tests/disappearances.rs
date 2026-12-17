//! What is gone is said (`docs/design/frame.md` amendment 21 points 2, 13, 14 and 23): the
//! disappearances and the exits by removal read in the removals of the structure log, at the
//! head of the first case, which node 10 hands over before every other; a gap of the log that
//! makes the publication complete; a refused borrow of the log, a fault; the consumer that
//! forgets an entity gone.

use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::BTreeMap;

use t3dd_ecs::change::{LogRead, VersionRange};
use t3dd_ecs::{StorageShare, StructureRecord};

use super::*;
use crate::interp::{CpuInterpolation, DisplayInstant, InterpolationMode};

/// The flags of a record that say what an instance lost.
const NOTICES: u32 = flags::VANISHED | flags::LATE_OUT | flags::CPU_OUT;

/// The fewest steps the structure log may keep: the least of `ecs.log.retained_ticks`.
const LEAST_WINDOW: u32 = *t3dd_ecs::settings::EcsLogSettings::RETAINED_TICKS_RANGE.start();

/// The rows of the display sets born at one lot and destroyed at the next.
const CHURN: u32 = 16;

/// The lots of the scene of the churn: births and destructions come and go several times.
const CHURN_ROUNDS: u32 = 12;

/// The entities born then destroyed in the scene of a mass birth.
const BIRTHS: u32 = 4_096;

/// How many records of `records` carry each instance with exactly `flags`.
fn told(records: &[TransformRecord], flags: u32) -> BTreeMap<u32, usize> {
    let mut told = BTreeMap::new();
    for record in records.iter().filter(|record| record.flags == flags) {
        *told.entry(record.instance).or_default() += 1;
    }
    told
}

/// Each instance of `entities`, once.
fn once(entities: &[EntityHandle]) -> BTreeMap<u32, usize> {
    entities
        .iter()
        .map(|entity| (entity.raw().index(), 1))
        .collect()
}

/// Whether no record of `seen` says a loss.
fn says_no_loss(seen: &Seen) -> bool {
    seen.transforms
        .iter()
        .chain(&seen.sets)
        .all(|record| record.flags & NOTICES == 0)
}

/// A consumer on the processor of the track of the bench, and the buffer it writes.
fn consumer() -> Outcome<(CpuInterpolation, t3dd_alloc::FrameBuffer<InterpolatedAt>)> {
    let account = t3dd_alloc::declare_account("test.frame.publish.vanished")?;
    Ok((
        CpuInterpolation::new(TrackId::MAIN, account, 8, 8),
        t3dd_alloc::FrameBuffer::new(account, 8),
    ))
}

/// What the consumer writes for an image.
type InterpolatedAt = crate::interp::InterpolatedTransform;

/// The last state the consumer holds after the slot of the last lot of `bench`: the instance
/// and the first coordinate of each entity it follows.
fn shown_after(
    bench: &mut Bench,
    consumer: &mut CpuInterpolation,
    out: &mut t3dd_alloc::FrameBuffer<InterpolatedAt>,
) -> Outcome<Vec<(u32, f64)>> {
    consumer.apply(bench.lot()?.slot.as_ref().ok_or("the slot")?);
    let latest = DisplayInstant {
        tau: SimInstant(0),
        fraction: 0.0,
    };
    consumer.sample(latest, InterpolationMode::Latest, out);
    Ok(positions(out))
}

/// The instance and the first coordinate of each entity `out` shows.
fn positions(out: &t3dd_alloc::FrameBuffer<InterpolatedAt>) -> Vec<(u32, f64)> {
    out.iter()
        .map(|shown| (shown.instance, shown.position.to_array()[0]))
        .collect()
}

#[test]
fn publish_says_destroyed_rows_once() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let followed = spawn(&mut world, placed(-5.0, [1.0; 3], 0.0), None, false, true)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    // The run opens complete: nothing gone is said, the log is not read.
    let first = bench.step(|_| Ok(()))?;
    assert!(first.complete && says_no_loss(&first));
    // A seventh of the rows and the entity followed destroyed between two steps.
    let mut gone: Vec<EntityHandle> = rows.iter().copied().step_by(7).collect();
    gone.push(followed);
    let seen = bench.step(|world| {
        for entity in &gone {
            world.destroy_now(*entity)?;
        }
        Ok(())
    })?;
    assert!(!seen.complete);
    // Each disappearance once in each family, at the head, before every record of a row.
    assert_eq!(told(&seen.transforms, flags::VANISHED), once(&gone));
    assert_eq!(told(&seen.sets, flags::VANISHED), once(&gone));
    let (notices, walked) = seen.transforms.split_at(gone.len());
    assert!(notices.iter().all(|record| record.flags == flags::VANISHED));
    assert!(walked.iter().all(|record| !record.has(flags::VANISHED)));
    // Never again.
    for _ in 0..3 {
        assert_eq!(bench.step(|_| Ok(()))?, Seen::default());
    }
    Ok(())
}

#[test]
fn publish_says_a_set_left_by_removal() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, 40)?;
    let presented = spawn(&mut world, placed(100.0, [1.0; 3], 0.0), None, true, false)?;
    let followed = spawn(&mut world, placed(200.0, [1.0; 3], 0.0), None, false, true)?;
    let unplaced = spawn(&mut world, placed(300.0, [1.0; 3], 0.0), None, true, true)?;
    let late = world.types().key_of::<LatePresented>().ok_or("late")?;
    let cpu = world.types().key_of::<CpuInterpolated>().ok_or("cpu")?;
    let global = world.types().key_of::<GlobalPlacement>().ok_or("global")?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let (mut consumer, mut out) = consumer()?;
    let _ = bench.step(|_| Ok(()))?;
    let shown = shown_after(&mut bench, &mut consumer, &mut out)?;
    assert_eq!(shown.len(), 2, "the two entities followed: {shown:?}");
    // Each loses a component: a set, the other set, its global placement.
    let seen = bench.step(|world| {
        world.remove_now(presented, late)?;
        world.remove_now(followed, cpu)?;
        world.remove_now(unplaced, global)?;
        Ok(())
    })?;
    // The exit of a set is said in the lanes of the sets alone; the loss of the placement is a
    // disappearance, in both families.
    let index = |entity: EntityHandle| entity.raw().index();
    assert_eq!(
        told(&seen.sets, flags::LATE_OUT),
        BTreeMap::from([(index(presented), 1)])
    );
    assert_eq!(
        told(&seen.sets, flags::CPU_OUT),
        BTreeMap::from([(index(followed), 1)])
    );
    assert_eq!(told(&seen.sets, flags::VANISHED), once(&[unplaced]));
    assert_eq!(told(&seen.transforms, flags::VANISHED), once(&[unplaced]));
    assert!(told(&seen.transforms, flags::LATE_OUT).is_empty());
    assert!(told(&seen.transforms, flags::CPU_OUT).is_empty());
    // The consumer follows neither any more.
    assert_eq!(shown_after(&mut bench, &mut consumer, &mut out)?, []);
    Ok(())
}

#[test]
fn a_vanished_index_comes_before_its_new_owner() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, 40)?;
    let old = spawn(&mut world, placed(1.0, [1.0; 3], 0.0), None, false, true)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let (mut consumer, mut out) = consumer()?;
    let _ = bench.step(|_| Ok(()))?;
    assert_eq!(
        shown_after(&mut bench, &mut consumer, &mut out)?,
        [(old.raw().index(), 1.0)]
    );
    // The entity destroyed, another born at its index, far away, in the same step.
    let mut new = None;
    let seen = bench.step(|world| {
        world.destroy_now(old)?;
        new = Some(spawn(
            world,
            placed(80.0, [1.0; 3], 0.0),
            None,
            false,
            true,
        )?);
        Ok(())
    })?;
    let new = new.ok_or("the new owner")?;
    let index = new.raw().index();
    assert_eq!(index, old.raw().index(), "the index is taken again");
    // In both families, the disappearance first, then the record of the new owner.
    for records in [&seen.transforms, &seen.sets] {
        let at: Vec<u32> = records
            .iter()
            .filter(|record| record.instance == index)
            .map(|record| record.flags & (flags::VANISHED | flags::CPU_MEMBER))
            .collect();
        assert_eq!(at, [flags::VANISHED, flags::CPU_MEMBER]);
    }
    // Half the step in, the new owner is at its place, never slid from that of the one gone.
    consumer.apply(bench.lot()?.slot.as_ref().ok_or("the slot")?);
    let step = bench
        .lot()?
        .slot
        .as_ref()
        .ok_or("the slot")?
        .steps()
        .next()
        .ok_or("a step")?
        .clock;
    let half = DisplayInstant {
        tau: SimInstant(step.start.0 + (step.end.0 - step.start.0) / 2),
        fraction: 0.5,
    };
    consumer.sample(half, InterpolationMode::Interpolate, &mut out);
    assert_eq!(positions(&out), [(index, 80.0)]);
    Ok(())
}

/// Why the processor's interpolation searches the entities it holds for a record of a member
/// without an entry: such a record comes for an entity it does not hold, whose disappearance
/// queued behind it must be kept (`frame.md` amendment 45 point 5).
#[test]
fn a_member_without_entry_comes_for_an_entity_not_held() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, 40)?;
    let placed_again = spawn(&mut world, placed(5.0, [1.0; 3], 0.0), None, false, true)?;
    let global = world.types().key_of::<GlobalPlacement>().ok_or("global")?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let (mut consumer, mut out) = consumer()?;
    let _ = bench.step(|_| Ok(()))?;
    let _ = shown_after(&mut bench, &mut consumer, &mut out)?;
    // Its global placement removed: it is said gone, and the consumer lets it go.
    let _ = bench.step(|world| Ok(world.remove_now(placed_again, global)?))?;
    assert_eq!(shown_after(&mut bench, &mut consumer, &mut out)?, []);
    // Placed again: published a member of the set without an entry, its switch never flipped,
    // and the consumer does not hold it.
    let seen =
        bench.step(|world| Ok(world.insert_now(placed_again, GlobalPlacement::default())?))?;
    let index = placed_again.raw().index();
    let record = seen
        .sets
        .iter()
        .find(|record| record.instance == index)
        .ok_or("its record")?;
    assert!(record.has(flags::CPU_MEMBER), "a member");
    assert!(!record.has(flags::CPU_IN), "without an entry");
    // Taken for held, its record would go uncounted, and a disappearance queued behind it
    // thrown: the consumer searches the entities it holds, and takes it in.
    assert_eq!(
        shown_after(&mut bench, &mut consumer, &mut out)?,
        [(index, 0.0)]
    );
    Ok(())
}

#[test]
fn a_log_gap_makes_the_publication_complete() -> Outcome {
    // A log that keeps the fewest steps it may, and a publication at the last step of each lot
    // only: a lot longer than the window loses the destructions made before it to the cursor.
    let mut rules = t3dd_ecs::test_support::test_rules_with_l1d(SMALL_L1D);
    rules.log_retained_ticks = Some(LEAST_WINDOW);
    let mut world = World::new(&freeze(true)?, &rules)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let variant = StepVariant {
        publish: PublishPolicy::LastOfLot,
        ..StepVariant::default()
    };
    let mut bench = Bench::new(world, StepTemplate::new(variant), &[], None)?;
    let _ = bench.play(1, |_| Ok(()))?;
    let (gone, kept) = rows.split_at(rows.len() / 2);
    let gaps = bench.lot()?.world.status()?.log_gaps;
    let seen = bench.play(LEAST_WINDOW * 3, |lot| {
        for entity in gone {
            lot.world.destroy_now(*entity)?;
        }
        Ok(())
    })?;
    // The log gave the publication a gap indeed.
    assert_eq!(bench.lot()?.world.status()?.log_gaps, gaps + 1);
    let last = seen.last().ok_or("the last step")?;
    // Nothing guessed: a complete publication of every row left, no disappearance said.
    assert!(last.complete);
    assert!(says_no_loss(last));
    assert_eq!(told(&last.transforms, 0), once(kept));
    Ok(())
}

#[test]
fn a_publication_without_removal_writes_no_notice() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let _ = bench.step(|_| Ok(()))?;
    // A tenth moves: its records alone, in the lanes of the parts.
    let moved: BTreeSet<EntityHandle> = rows.iter().copied().step_by(10).collect();
    let seen = bench.step(|world| shift(world, &moved, 0.5))?;
    assert_eq!(seen.transforms.len(), moved.len());
    assert!(says_no_loss(&seen));
    let parts = seen.lanes;
    // The same tenth moves, and one row is destroyed: no lane more, the disappearance at the
    // head of the first.
    let gone = rows.get(1).copied().ok_or("a row")?;
    let seen = bench.step(|world| {
        world.destroy_now(gone)?;
        shift(world, &moved, 0.5)
    })?;
    assert_eq!(seen.lanes, parts);
    assert_eq!(
        seen.transforms.first().map(|record| record.flags),
        Some(flags::VANISHED)
    );
    // Moved again without a removal: no notice any more.
    let seen = bench.step(|world| shift(world, &moved, 0.5))?;
    assert_eq!(seen.lanes, parts);
    assert!(says_no_loss(&seen));
    Ok(())
}

#[test]
fn cpu_interpolation_drops_a_vanished_entity() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, 40)?;
    let followed = spawn(&mut world, placed(7.0, [1.0; 3], 0.0), None, false, true)?;
    let stays = spawn(&mut world, placed(9.0, [1.0; 3], 0.0), None, false, true)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let (mut consumer, mut out) = consumer()?;
    let _ = bench.step(|_| Ok(()))?;
    assert_eq!(shown_after(&mut bench, &mut consumer, &mut out)?.len(), 2);
    let _ = bench.step(|world| Ok(world.destroy_now(followed)?))?;
    assert_eq!(
        shown_after(&mut bench, &mut consumer, &mut out)?,
        [(stays.raw().index(), 9.0)]
    );
    assert_eq!(consumer.members(), 1);
    Ok(())
}

/// The records the removals the plan reads gave, every read of the counted reader together.
static REMOVALS_READ: AtomicU64 = AtomicU64::new(0);

/// The reader of the removals of the share, the records it gave counted.
fn counted(
    share: &StorageShare,
    since: WorldVersion,
    f: &mut dyn FnMut(WorldVersion, &StructureRecord),
) -> Result<LogRead, EcsError> {
    let read = share.removals_since(since, f)?;
    REMOVALS_READ.fetch_add(read.records, Ordering::Relaxed);
    Ok(read)
}

/// A reader of the removals whose borrow of the log is refused, as a log held elsewhere.
fn refused(
    _: &StorageShare,
    _: WorldVersion,
    _: &mut dyn FnMut(WorldVersion, &StructureRecord),
) -> Result<LogRead, EcsError> {
    Err(EcsError::Busy)
}

/// Plays node 9 of `node` in the step `tick` of `world`, then node 10 of `feed` in that step:
/// the records of the transforms it handed over.
fn publish_by(
    node: &PublishNode,
    feed: &PublishFeed,
    world: &mut World,
    tick: u64,
) -> Outcome<Vec<TransformRecord>> {
    let mut planned: Outcome<u64> = Err("the step was not played".into());
    one_step(world, tick, |_, boundary| {
        let version = boundary.0 + 1;
        let parts = node.plan_at(WorldVersion(version)).blocks;
        planned = match node.run_parts(0..parts) {
            Ok(()) => Ok(version),
            Err(fault) => Err(format!("{:?}", fault.code).into()),
        };
    })?;
    let version = planned?;
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let step = VersionRange {
        start: WorldVersion(version),
        end: WorldVersion(version + 2),
    };
    let _ = feed.hand_over(
        Some(&mut slot),
        Some(step),
        &mut crate::publish::PublishReserves::default(),
    )?;
    slot.close_tick(crate::clock::SimClock::default())
        .map_err(|_| "the index of the slot")?;
    Ok(transforms_in(&slot))
}

#[test]
fn a_mass_birth_reads_no_removal() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let (mut node, feed) = bound_node(&world, 1)?;
    node.removals = counted;
    // The run opened by a complete publication of an empty world, the log not read.
    assert_eq!(publish_by(&node, &feed, &mut world, 0)?, []);
    assert_eq!(REMOVALS_READ.load(Ordering::Relaxed), 0);
    // A mass birth: every entity published, not one removal read.
    let born = row_of(&mut world, BIRTHS)?;
    let published = publish_by(&node, &feed, &mut world, 1)?;
    assert_eq!(published.len(), born.len());
    assert!(published.iter().all(|record| record.flags & NOTICES == 0));
    assert_eq!(REMOVALS_READ.load(Ordering::Relaxed), 0);
    // Then every one destroyed: each removal read once, each disappearance said once.
    for entity in &born {
        world.destroy_now(*entity)?;
    }
    let published = publish_by(&node, &feed, &mut world, 2)?;
    assert_eq!(told(&published, flags::VANISHED), once(&born));
    assert_eq!(REMOVALS_READ.load(Ordering::Relaxed), u64::from(BIRTHS));
    Ok(())
}

#[test]
fn a_refused_log_borrow_is_a_fault() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let (mut node, feed) = bound_node(&world, 1)?;
    // The run opened, then a row destroyed while the log refuses its borrow.
    let _ = publish_by(&node, &feed, &mut world, 0)?;
    let cursor = feed.cursor();
    node.removals = refused;
    world.destroy_now(rows[0])?;
    // The plan gives one block, whose task gives the fault: never a log skipped, never a wait.
    let next = WorldVersion(world.version().0 + 1);
    assert_eq!(node.plan_at(next).blocks, 1);
    let fault = node.run_parts(0..1).err().map(|fault| fault.code);
    assert_eq!(fault, Some(t3dd_base::HasErrorCode::code(&EcsError::Busy)));
    // No round opened, the cursor where it was: the next publication says it all.
    assert_eq!(feed.output.cases(), 0);
    assert_eq!(feed.cursor(), cursor);
    node.removals = StorageShare::removals_since;
    let published = publish_by(&node, &feed, &mut world, 2)?;
    assert_eq!(told(&published, flags::VANISHED), once(&rows[..1]));
    Ok(())
}

#[test]
fn a_world_emptied_of_placed_rows_says_every_disappearance() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let mut rows = row_of(&mut world, ENTITIES)?;
    for at in 0..4_u32 {
        rows.push(spawn(
            &mut world,
            placed(-f64::from(at), [1.0; 3], 0.0),
            None,
            false,
            true,
        )?);
    }
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let (mut consumer, mut out) = consumer()?;
    let _ = bench.step(|_| Ok(()))?;
    assert_eq!(shown_after(&mut bench, &mut consumer, &mut out)?.len(), 4);
    // A level unloaded: every placed row destroyed. No row to walk, yet every disappearance is
    // handed over, in the first case alone.
    let seen = bench.step(|world| {
        for entity in &rows {
            world.destroy_now(*entity)?;
        }
        Ok(())
    })?;
    assert!(!seen.complete);
    assert_eq!(seen.lanes, 1);
    assert_eq!(told(&seen.transforms, flags::VANISHED), once(&rows));
    assert_eq!(seen.transforms.len(), rows.len());
    assert_eq!(shown_after(&mut bench, &mut consumer, &mut out)?, []);
    assert_eq!(consumer.members(), 0);
    // Said once: nothing after.
    assert_eq!(bench.step(|_| Ok(()))?, Seen::default());
    Ok(())
}

#[test]
fn disappearances_allocate_nothing_once_warm() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let (copies, settings) = born_with_threads(3)?;
    world.install_settings(copies, settings.decl_index())?;
    let mut test = scheduler()?;
    let bound = cased(3)
        .assemble(&StepTarget::of(&world), &[])?
        .compile(&test.0, None)?
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let ticks = 4;
    // At each lot, rows of every part move; one lot in two, a few rows of the display sets
    // born, and at the next lot destroyed: destructions that come and go, their disappearances
    // read, said at the head of the first case and handed over.
    let moved: BTreeSet<EntityHandle> = rows.iter().copied().step_by(10).collect();
    let mut churn: Vec<EntityHandle> = Vec::with_capacity(CHURN as usize);
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        if churn.is_empty() {
            for at in 0..CHURN {
                churn.push(spawn(
                    &mut lot.world,
                    placed(f64::from(at), [1.0; 3], 0.0),
                    None,
                    true,
                    true,
                )?);
            }
        } else {
            for entity in churn.drain(..) {
                lot.world.destroy_now(entity)?;
            }
        }
        shift(&mut lot.world, &moved, 0.5)?;
        arm(lot, TickIndex(u64::from(round) * u64::from(ticks)), ticks);
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, round: u32| -> Outcome {
        let slot = lot.slot.as_ref().ok_or("the slot")?;
        let said = transforms_in(slot)
            .iter()
            .filter(|record| record.has(flags::VANISHED))
            .count();
        assert_eq!(
            said,
            if round % 2 == 1 { CHURN as usize } else { 0 },
            "round {round}"
        );
        Ok(())
    };
    let _ = counted_rounds(
        &mut test,
        bound,
        Box::new(step_lot(world)),
        CHURN_ROUNDS,
        &mut before,
        &mut after,
    )?;
    Ok(())
}
