//! The deferred writer of a task: several blocks written with one borrow of the writer, and
//! what each record costs (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8).

use core::any::TypeId;
use core::sync::atomic::Ordering;

use crate::test_support::reflected;

use crate::deferred::SystemId;
use crate::deferred::lanes::{BlockSpan, Lane, LaneLog, Writer, WriterId};
use crate::deferred::writer::{CACHED_TYPES, KeyCache, ValueCache};
use crate::entity::{BundleVisitor, ComponentBundle};
use crate::registry::decl::BundleValue;
use crate::settings::CACHED_TYPES_MOST;
use crate::test_support::type_key;
use crate::{
    Component, ComponentDecl, ComponentKey, ComponentSet, EcsError, ReflectedValues, World,
};

/// A position: a value of a column.
#[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "writes.spot")]
struct Spot(f32);

impl Component for Spot {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Spot>();
}

static WRITE_TYPES: ComponentSet = ComponentSet {
    module: "writes",
    components: &[Spot::DECL],
};

/// A world of the module `writes`, one lane per writer, and the writer of the node of rank 1.
fn writes_world() -> Result<(World, WriterId), EcsError> {
    world_of(&WRITE_TYPES)
}

/// A world of the types of `set`, one lane per writer, and the writer of the node of rank 1.
fn world_of(set: &'static ComponentSet) -> Result<(World, WriterId), EcsError> {
    let mut world = crate::test_support::world_of_sets(&[set])?;
    world.set_lanes(1)?;
    let writer = world.add_writer(SystemId(t3dd_tasks::NodeRank(1)))?;
    Ok((world, writer))
}

/// The mark a system sends.
#[t3dd_command::command_args]
#[reflect(name = "writes.mark_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MarkArgs {
    /// The mark.
    #[reflect(range(0..=9))]
    pub mark: u32,
}

/// The commands of the module `writes`.
#[t3dd_command::command_set(module = "writes")]
pub mod marks {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};

    use super::MarkArgs;

    /// Add a mark: nothing is run here, the commands are only recorded.
    #[command(name = "writes.mark.add", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"mark": 1}"#))]
    pub fn add_mark(_args: MarkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `writes.mark.add` would change.
    #[plan]
    pub fn add_mark_plan(_args: &MarkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// Calls `f` with the writer `writer` of `world`, its table borrowed for the call.
fn with_writer<R>(
    world: &World,
    writer: WriterId,
    f: impl FnOnce(&Writer) -> Result<R, EcsError>,
) -> Result<R, EcsError> {
    let table = world
        .cells
        .deferred
        .writers
        .try_borrow()
        .map_err(|_| EcsError::Busy)?;
    f(table.live(writer)?)
}

/// Calls `f` with the lane 0 of the writer `writer` of `world` and its log, borrowed for the
/// call.
fn with_first_lane<R>(
    world: &World,
    writer: WriterId,
    f: impl FnOnce(&Lane, &mut LaneLog) -> Result<R, EcsError>,
) -> Result<R, EcsError> {
    with_writer(world, writer, |writer| {
        let lane = writer.lanes.first().ok_or(EcsError::Full)?;
        let mut log = lane.log.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        f(lane, &mut log)
    })
}

/// Whether `writer` has sent a command this round.
fn sent(world: &World, writer: WriterId) -> Result<bool, EcsError> {
    with_writer(world, writer, |writer| {
        Ok(writer.sent.load(Ordering::Relaxed))
    })
}

/// Lowers the mark of `writer`, as a hand from outside would: what shows whether a command
/// writes it again.
fn lower(world: &World, writer: WriterId) -> Result<(), EcsError> {
    with_writer(world, writer, |writer| {
        writer.sent.store(false, Ordering::Relaxed);
        Ok(())
    })
}

/// The round after as many as 32 bits count still takes the cases never written for cases of
/// no round: a participant other than the first writes its block.
#[test]
fn a_round_past_32_bits_meets_no_case_of_its_own() -> Result<(), EcsError> {
    let (mut world, writer) = writes_world()?;
    world.set_lanes(2)?;
    with_writer(&world, writer, |writer| {
        writer.round.store(u64::from(u32::MAX), Ordering::Relaxed);
        Ok(())
    })?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 1, 0, &mut |deferred| {
        deferred.create(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]));
    })?;
    assert_eq!(world.write_queued_now()?.created, 1);
    Ok(())
}

/// The first command of a task raises the mark of its writer; the next ones of the task, in
/// its block or in its next blocks, do not write it again: the line of the writer is written
/// once per task, not once per command.
#[test]
fn a_task_raises_the_sent_mark_once() -> Result<(), EcsError> {
    let (mut world, writer) = writes_world()?;
    world.begin_writes(writer, 2)?;
    let mut seen = Vec::new();
    world
        .cells
        .write_deferred_blocks(writer, 0, 0..2, &mut |_, deferred| {
            deferred.send::<marks::AddMarkCommand>(MarkArgs { mark: 1 });
            seen.push(sent(&world, writer)?);
            lower(&world, writer)?;
            deferred.send::<marks::AddMarkCommand>(MarkArgs { mark: 2 });
            seen.push(sent(&world, writer)?);
            Ok(())
        })?;
    assert_eq!(seen, [true, false, false, false]);
    // A new task raises it again.
    world
        .cells
        .write_deferred_blocks(writer, 0, 1..2, &mut |_, deferred| {
            deferred.send::<marks::AddMarkCommand>(MarkArgs { mark: 3 });
            Ok(())
        })?;
    assert!(sent(&world, writer)?);
    Ok(())
}

/// The cases of the round of `writer`: (start, end) of each block, in the order of the blocks.
fn spans(world: &World, writer: WriterId) -> Result<Vec<(u32, u32)>, EcsError> {
    with_writer(world, writer, |writer| {
        let cases = writer.cases.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok(cases
            .read_in_order()
            .map(|case| {
                case.value()
                    .map_or((u32::MAX, u32::MAX), |span: &BlockSpan| {
                        (span.start, span.end)
                    })
            })
            .collect())
    })
}

/// Creates `count` entities of the block `block`.
fn create_in(deferred: &mut crate::DeferredWriter<'_>, block: u32, count: u32) {
    for _ in 0..count {
        deferred.create(&mut ReflectedValues(&[(
            Spot::DECL,
            &Spot(f32::from(u16::try_from(block).unwrap_or(0))),
        )]));
    }
}

/// One task writes three blocks with one borrow of its writer: each block has its own case,
/// where its records begin and end, as three calls of one block each would leave.
#[test]
fn a_task_writes_its_blocks_each_in_its_case() -> Result<(), EcsError> {
    let (mut world, writer) = writes_world()?;
    world.begin_writes(writer, 3)?;
    let mut called = Vec::new();
    world
        .cells
        .write_deferred_blocks(writer, 0, 0..3, &mut |block, deferred| {
            called.push(block);
            create_in(deferred, block, block + 1);
            Ok(())
        })?;
    assert_eq!(called, [0, 1, 2]);
    assert_eq!(spans(&world, writer)?, [(0, 1), (1, 3), (3, 6)]);
    assert_eq!(world.write_queued_now()?.created, 6);
    Ok(())
}

/// A block whose body fails stops the task: its case is closed with what it wrote, the
/// failure is returned, and the blocks after it are not called. A block out of the plan of
/// the round is refused (`NoSuchRow`) before its body runs.
#[test]
fn a_task_stops_at_the_first_block_that_fails() -> Result<(), EcsError> {
    let (mut world, writer) = writes_world()?;
    world.begin_writes(writer, 3)?;
    let mut called = Vec::new();
    let ran = world
        .cells
        .write_deferred_blocks(writer, 0, 0..3, &mut |block, deferred| {
            called.push(block);
            create_in(deferred, block, 1);
            if block == 1 {
                return Err(EcsError::WrongType);
            }
            Ok(())
        });
    assert_eq!(ran, Err(EcsError::WrongType));
    assert_eq!(called, [0, 1]);
    assert_eq!(spans(&world, writer)?[..2], [(0, 1), (1, 2)]);
    let mut called = Vec::new();
    let refused = world
        .cells
        .write_deferred_blocks(writer, 0, [2, 7], &mut |block, deferred| {
            called.push(block);
            create_in(deferred, block, 1);
            Ok(())
        });
    assert_eq!(refused, Err(EcsError::NoSuchRow));
    assert_eq!(called, [2]);
    assert_eq!(world.write_queued_now()?.created, 3);
    Ok(())
}

/// Whether the queue of the values of `T` in the lane 0 of `writer` is borrowed elsewhere.
fn queue_held<T: Component>(world: &World, writer: WriterId) -> Result<bool, EcsError> {
    let key = type_key::<T>(world)?;
    with_writer(world, writer, |writer| {
        let lane = writer.lanes.first().ok_or(EcsError::Full)?;
        let cell = lane.values.get(key.index()).ok_or(EcsError::UnknownType)?;
        Ok(cell.try_borrow().is_err())
    })
}

/// A type of value that holds a count: the types the tests of the cache take, as many as the
/// cache holds at most, and one more.
trait Count: Component + t3dd_reflect::Reflect + Copy {
    /// The value of the count `count`.
    fn of(count: u32) -> Self;
    /// The count of the value.
    fn count(&self) -> u32;
}

/// Declares each `$name`, a type of value that holds a count, reflected as `$reflected`; the
/// set of all of them, `COUNT_TYPES`; and their operations, in the same order, `COUNT_KINDS`.
macro_rules! counts {
    ($($name:ident = $reflected:tt),* $(,)?) => {
        $(
            /// A count of its own type.
            #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $reflected)]
            struct $name(u32);

            impl Component for $name {
                const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<$name>();
            }

            impl Count for $name {
                fn of(count: u32) -> Self {
                    Self(count)
                }

                fn count(&self) -> u32 {
                    self.0
                }
            }
        )*

        static COUNT_TYPES: ComponentSet = ComponentSet {
            module: "counts",
            components: &[$($name::DECL),*],
        };

        /// The operations of each type of `COUNT_TYPES`, in its order.
        static COUNT_KINDS: &[CountOps] = &[$(count_ops::<$name>()),*];
    };
}

counts!(
    Count0 = "counts.count0",
    Count1 = "counts.count1",
    Count2 = "counts.count2",
    Count3 = "counts.count3",
    Count4 = "counts.count4",
    Count5 = "counts.count5",
    Count6 = "counts.count6",
    Count7 = "counts.count7",
    Count8 = "counts.count8",
    Count9 = "counts.count9",
    Count10 = "counts.count10",
    Count11 = "counts.count11",
    Count12 = "counts.count12",
    Count13 = "counts.count13",
    Count14 = "counts.count14",
    Count15 = "counts.count15",
    Count16 = "counts.count16",
    Count17 = "counts.count17",
    Count18 = "counts.count18",
    Count19 = "counts.count19",
    Count20 = "counts.count20",
    Count21 = "counts.count21",
    Count22 = "counts.count22",
    Count23 = "counts.count23",
    Count24 = "counts.count24",
    Count25 = "counts.count25",
    Count26 = "counts.count26",
    Count27 = "counts.count27",
    Count28 = "counts.count28",
    Count29 = "counts.count29",
    Count30 = "counts.count30",
    Count31 = "counts.count31",
    Count32 = "counts.count32",
);

/// Every entity that holds a `Count0`: what the records in bulk of the tests aim at.
static WITH_COUNT0: crate::QueryFilter = crate::QueryFilter::new(&[Count0::DECL], &[]);

/// Records a value of one type given to an entity; whether its key was searched and its
/// queue borrowed by the record.
type RecordCount = fn(
    &mut crate::DeferredWriter<'_>,
    &World,
    WriterId,
    crate::EntityHandle,
    u32,
) -> Result<(bool, bool), EcsError>;

/// What the tests of the cache do with one of its types, whatever it is.
struct CountOps {
    /// The identity of the type.
    kind: fn() -> TypeId,
    /// Its key in a world.
    key: fn(&World) -> Result<ComponentKey, EcsError>,
    /// Records the count given to an entity.
    record: RecordCount,
    /// Records the count given to every entity that holds a `Count0`.
    record_matching: fn(&mut crate::DeferredWriter<'_>, u32),
    /// Gives the count, as a value of its type, to a walk of a bundle.
    visit: fn(&mut dyn BundleVisitor, u32),
    /// Whether the queue of the type in the lane 0 is borrowed elsewhere.
    held: fn(&World, WriterId) -> Result<bool, EcsError>,
    /// The count of the type of an entity.
    read: fn(&World, crate::EntityHandle) -> Result<u32, EcsError>,
}

/// The operations of the tests of the cache on `T`.
const fn count_ops<T: Count>() -> CountOps {
    CountOps {
        kind: TypeId::of::<T>,
        key: type_key::<T>,
        record: record_count::<T>,
        record_matching: record_count_matching::<T>,
        visit: visit_count::<T>,
        held: queue_held::<T>,
        read: read_count::<T>,
    }
}

/// Records `T::of(count)` given to `entity`; whether its key was searched and its queue
/// borrowed by the record.
fn record_count<T: Count>(
    deferred: &mut crate::DeferredWriter<'_>,
    world: &World,
    writer: WriterId,
    entity: crate::EntityHandle,
    count: u32,
) -> Result<(bool, bool), EcsError> {
    let searched = !deferred.keeps_key_of::<T>();
    let borrowed = !queue_held::<T>(world, writer)?;
    deferred.insert(entity, T::of(count));
    Ok((searched, borrowed))
}

/// Records `T::of(count)` given to every entity that holds a `Count0`.
fn record_count_matching<T: Count>(deferred: &mut crate::DeferredWriter<'_>, count: u32) {
    deferred.insert_matching(&WITH_COUNT0, T::of(count));
}

/// Gives `T::of(count)` to `visitor`.
fn visit_count<T: Count>(visitor: &mut dyn BundleVisitor, count: u32) {
    visitor.component(T::DECL, BundleValue::Reflected(&T::of(count)));
}

/// The count of `T` of `entity`.
fn read_count<T: Count>(world: &World, entity: crate::EntityHandle) -> Result<u32, EcsError> {
    reflected::<T>(world, entity).map(|value| value.count())
}

/// A bundle of one value of each type of `kinds`, all of the count `count`.
struct CountBundle<'a> {
    kinds: &'a [CountOps],
    count: u32,
}

impl ComponentBundle for CountBundle<'_> {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        for kind in self.kinds {
            (kind.visit)(visitor, self.count);
        }
    }
}

/// The first `count` types of the tests, past the cache at its largest refused.
fn first_kinds(count: usize) -> Result<&'static [CountOps], EcsError> {
    COUNT_KINDS.get(..count).ok_or(EcsError::Full)
}

/// The types of the tests are as many as the cache holds at most, and one more: each test
/// takes from them as many as the cache of this build holds, never a list written at the size
/// of the default.
#[test]
fn the_types_of_the_tests_pass_the_largest_cache() {
    assert_eq!(
        u64::try_from(COUNT_KINDS.len()).ok(),
        Some(CACHED_TYPES_MOST + 1)
    );
    assert_eq!(COUNT_TYPES.components.len(), COUNT_KINDS.len());
}

/// Values of one type more than the cache holds, recorded in turn by single records, by a
/// creation and in bulk, each go to the queue of its type: the queues kept from the last
/// records are the right ones. The first types stay held from one record of their type to the
/// next, the last one recorded is held, and all are given back with the block.
#[test]
fn records_of_types_in_turn_each_find_their_queue() -> Result<(), EcsError> {
    let kinds = first_kinds(CACHED_TYPES + 1)?;
    let (mut world, writer) = world_of(&COUNT_TYPES)?;
    let kept = world.create_now(&mut ReflectedValues(&[(Count0::DECL, &Count0(0))]))?;
    world.begin_writes(writer, 1)?;
    // The count given to `kept` by a single record of the type of rank `rank`, and by a record
    // in bulk; the count of the creation.
    let single = |rank: usize| t3dd_base::saturated_u32(rank + 1);
    let bulk = |rank: usize| t3dd_base::saturated_u32(rank + 100);
    let created = 1_000;
    let mut held = Vec::new();
    world
        .cells
        .write_deferred_blocks(writer, 0, 0..1, &mut |_, deferred| {
            for (rank, kind) in kinds.iter().enumerate() {
                (kind.record)(deferred, &world, writer, kept, single(rank))?;
                held.push((kind.held)(&world, writer)?);
            }
            for kind in kinds.iter().take(CACHED_TYPES - 1) {
                held.push((kind.held)(&world, writer)?);
            }
            deferred.create(&mut CountBundle {
                kinds,
                count: created,
            });
            // In bulk, the types of even rank only: the others keep their single record.
            for (rank, kind) in kinds.iter().enumerate().step_by(2) {
                (kind.record_matching)(deferred, bulk(rank));
            }
            Ok(())
        })?;
    assert!(held.iter().all(|held| *held), "{held:?}");
    for kind in kinds {
        assert!(!(kind.held)(&world, writer)?, "given back with the block");
    }
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (1, 0));
    for (rank, kind) in kinds.iter().enumerate() {
        let expected = if rank % 2 == 0 {
            bulk(rank)
        } else {
            single(rank)
        };
        assert_eq!((kind.read)(&world, kept)?, expected, "type of rank {rank}");
    }
    Ok(())
}

/// The records of a bundle of as many types as the cache holds, made again and again
/// (A, B, …, A, B, …), search each key once for the task and borrow each queue once per block:
/// every queue stays held to the end of the block, every key is kept for the next block.
#[test]
fn a_mixed_bundle_searches_each_type_once() -> Result<(), EcsError> {
    let kinds = first_kinds(CACHED_TYPES)?;
    let (world, writer) = world_of(&COUNT_TYPES)?;
    let types = world.types();
    let bundle = kinds
        .iter()
        .map(|kind| Ok(((kind.kind)(), (kind.key)(&world)?)))
        .collect::<Result<Vec<_>, EcsError>>()?;
    with_first_lane(&world, writer, |lane, log| {
        let held = |key: ComponentKey| {
            lane.values
                .get(key.index())
                .is_some_and(|cell| cell.try_borrow().is_err())
        };
        let mut searches = 0_usize;
        let mut keys = KeyCache::EMPTY;
        for _block in 0..2 {
            let mut cache = ValueCache::new(keys);
            let mut borrows = 0_usize;
            for _ in 0..4 {
                for &(kind, key) in &bundle {
                    let found = cache.key(kind, || {
                        searches += 1;
                        Some(key)
                    });
                    assert_eq!(found, Some(key));
                    // A queue not held before this record is borrowed by it.
                    borrows += usize::from(!held(key));
                    cache.queue(lane, log, types, key)?;
                }
            }
            assert_eq!(
                borrows, CACHED_TYPES,
                "each queue borrowed once in the block"
            );
            assert!(
                bundle.iter().all(|&(_, key)| held(key)),
                "held to the end of the block"
            );
            keys = cache.keys();
        }
        assert_eq!(
            searches, CACHED_TYPES,
            "each key searched once for the task"
        );
        assert!(
            bundle.iter().all(|&(_, key)| !held(key)),
            "given back with the block"
        );
        Ok(())
    })
}

/// A queue whose borrow is refused (held elsewhere) takes no entry of the cache: the types
/// recorded after it still fill every entry, none chased out of the last one.
#[test]
fn a_refused_borrow_takes_no_entry() -> Result<(), EcsError> {
    let kinds = first_kinds(CACHED_TYPES + 1)?;
    let (world, writer) = world_of(&COUNT_TYPES)?;
    let types = world.types();
    let keys = kinds
        .iter()
        .map(|kind| (kind.key)(&world))
        .collect::<Result<Vec<_>, _>>()?;
    let (refused, kept) = keys.split_last().ok_or(EcsError::Full)?;
    with_first_lane(&world, writer, |lane, log| {
        let cell_of = |key: ComponentKey| lane.values.get(key.index()).ok_or(EcsError::UnknownType);
        let mut cache = ValueCache::new(KeyCache::EMPTY);
        {
            let _elsewhere = cell_of(*refused)?
                .try_borrow()
                .map_err(|_| EcsError::Busy)?;
            assert!(matches!(
                cache.queue(lane, log, types, *refused),
                Err(EcsError::Busy)
            ));
        }
        for key in kept {
            cache.queue(lane, log, types, *key)?;
        }
        for key in kept {
            assert!(
                cell_of(*key)?.try_borrow().is_err(),
                "every type recorded after the refusal keeps its entry"
            );
        }
        Ok(())
    })
}

/// One type more than the cache holds, recorded in turn again and again, over two blocks of
/// one task: a full cache gives its last entry to each new type, so the first
/// `CACHED_TYPES` − 1 types keep their keys and their queues, and only the two that share the
/// last entry are searched and borrowed again; the queue one of them chases out is given back
/// at once. The keys go from the first block to the second: it searches only those two. Each
/// value goes to the queue of its type and reaches its entity.
#[test]
fn a_full_cache_keeps_its_first_types() -> Result<(), EcsError> {
    const ROUNDS: usize = 3;
    const BLOCKS: usize = 2;
    let kinds = first_kinds(CACHED_TYPES + 1)?;
    // The entry the two last types share.
    let last = CACHED_TYPES - 1;
    // The count of the type of rank `rank` given to the entity of rank `at`.
    let count_of = |at: usize, rank: usize| t3dd_base::saturated_u32(at * 100 + rank);
    let (mut world, writer) = world_of(&COUNT_TYPES)?;
    let entities = (0..BLOCKS * ROUNDS)
        .map(|_| world.create_now(&mut ReflectedValues(&[(Count0::DECL, &Count0(0))])))
        .collect::<Result<Vec<_>, _>>()?;
    world.begin_writes(writer, 2)?;
    let mut searched = [0_usize; BLOCKS];
    let mut borrowed = [0_usize; BLOCKS];
    world
        .cells
        .write_deferred_blocks(writer, 0, 0..2, &mut |block, deferred| {
            let block = usize::try_from(block).map_err(|_| EcsError::Full)?;
            for round in 0..ROUNDS {
                let at = block * ROUNDS + round;
                let entity = *entities.get(at).ok_or(EcsError::NoSuchRow)?;
                for (rank, kind) in kinds.iter().enumerate() {
                    let (search, borrow) =
                        (kind.record)(deferred, &world, writer, entity, count_of(at, rank))?;
                    *searched.get_mut(block).ok_or(EcsError::NoSuchRow)? += usize::from(search);
                    *borrowed.get_mut(block).ok_or(EcsError::NoSuchRow)? += usize::from(borrow);
                    // From the second round on: at the first, the type chased out was never
                    // borrowed in the block yet.
                    if round > 0 && rank >= last {
                        let chased = kinds.get(2 * last + 1 - rank).ok_or(EcsError::NoSuchRow)?;
                        assert!(
                            !(chased.held)(&world, writer)?,
                            "the queue chased out of the last entry is given back"
                        );
                    }
                }
            }
            for kind in kinds.iter().take(last) {
                assert!((kind.held)(&world, writer)?, "the first types stay held");
            }
            Ok(())
        })?;
    // First block: every type once, then the two of the last entry at each round. Second
    // block: the keys kept, only the two of the last entry searched; the queues given back
    // with the first block, all borrowed again once, then the two of the last entry.
    let again = 2 * (ROUNDS - 1);
    assert_eq!(searched, [kinds.len() + again, 2 * ROUNDS], "keys searched");
    assert_eq!(borrowed, [kinds.len() + again; BLOCKS], "queues borrowed");
    let report = world.write_queued_now()?;
    assert_eq!(report.refused, 0);
    for (at, entity) in entities.iter().enumerate() {
        for (rank, kind) in kinds.iter().enumerate() {
            assert_eq!((kind.read)(&world, *entity)?, count_of(at, rank));
        }
    }
    Ok(())
}
