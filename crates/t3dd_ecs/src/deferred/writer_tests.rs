//! The deferred writer of a task: several blocks written with one borrow of the writer, and
//! what each record costs (docs/design/ecs.md §3.8).

use core::sync::atomic::Ordering;

use crate::deferred::SystemId;
use crate::deferred::lanes::{BlockSpan, Writer, WriterId};
use crate::deferred::writer::{CACHED_TYPES, KeyCache, ValueCache};
use crate::{
    Component, ComponentDecl, ComponentSet, EcsError, EcsFacts, EcsRules, ReflectedValues,
    TypeRegistry, World,
};

/// A position: a value of a column.
#[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "writes.spot")]
struct Spot(f32);

impl Component for Spot {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Spot>();
}

/// A weight: a value of another type.
#[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "writes.weight")]
struct Weight(u32);

impl Component for Weight {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Weight>();
}

static WRITE_TYPES: ComponentSet = ComponentSet {
    module: "writes",
    components: &[Spot::DECL, Weight::DECL],
};

/// A world of the module `writes`, one lane per writer, and the writer of the node of rank 1.
fn writes_world() -> Result<(World, WriterId), EcsError> {
    world_of(&WRITE_TYPES)
}

/// A world of the types of `set`, one lane per writer, and the writer of the node of rank 1.
fn world_of(set: &'static ComponentSet) -> Result<(World, WriterId), EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(set);
    let facts = EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    };
    let mut world = World::new(&registry.freeze()?, &EcsRules::with_rules(facts))?;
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

/// The value of `T` of `entity`.
fn read<T: Component + t3dd_reflect::Reflect + Copy>(
    world: &World,
    entity: crate::EntityHandle,
) -> Result<T, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    let value = world.read_reflected(entity, key)?;
    t3dd_reflect::value_as::<T>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}

/// Whether the queue of the values of `T` in the lane 0 of `writer` is borrowed elsewhere.
fn queue_held<T: Component>(world: &World, writer: WriterId) -> Result<bool, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    with_writer(world, writer, |writer| {
        let lane = writer.lanes.first().ok_or(EcsError::Full)?;
        let cell = lane.values.get(key.index()).ok_or(EcsError::UnknownType)?;
        Ok(cell.try_borrow().is_err())
    })
}

/// Values of two types recorded in turn, by single records, by a creation and in bulk, each
/// go to the queue of its type: the queues kept from the last records are the right ones, and
/// are all held from one record of their type to the next, given back with the block.
#[test]
fn records_of_types_in_turn_each_find_their_queue() -> Result<(), EcsError> {
    static ALL: crate::QueryFilter = crate::QueryFilter::new(&[Spot::DECL], &[]);
    let (mut world, writer) = writes_world()?;
    let kept = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(0.0))]))?;
    world.begin_writes(writer, 1)?;
    let mut held = Vec::new();
    world
        .cells
        .write_deferred_blocks(writer, 0, 0..1, &mut |_, deferred| {
            deferred.insert(kept, Spot(1.0));
            held.push(queue_held::<Spot>(&world, writer)?);
            deferred.insert(kept, Weight(2));
            held.push(queue_held::<Spot>(&world, writer)?);
            held.push(queue_held::<Weight>(&world, writer)?);
            deferred.insert(kept, Spot(3.0));
            deferred.create(&mut ReflectedValues(&[
                (Weight::DECL, &Weight(4)),
                (Spot::DECL, &Spot(5.0)),
            ]));
            deferred.insert_matching(&ALL, Weight(7));
            Ok(())
        })?;
    assert_eq!(held, [true, true, true]);
    assert!(
        !queue_held::<Spot>(&world, writer)? && !queue_held::<Weight>(&world, writer)?,
        "given back with the block"
    );
    let report = world.write_queued_now()?;
    assert_eq!((report.created, report.refused), (1, 0));
    assert_eq!(read::<Spot>(&world, kept)?, Spot(3.0));
    assert_eq!(read::<Weight>(&world, kept)?, Weight(7));
    Ok(())
}

/// The records of a bundle of two types made again and again (A, B, A, B…) search each key
/// once for the task and borrow each queue once per block: both queues stay held to the end
/// of the block, both keys are kept for the next block.
#[test]
fn a_mixed_bundle_searches_each_type_once() -> Result<(), EcsError> {
    let (world, writer) = writes_world()?;
    let types = world.types();
    let spot = types.key_of::<Spot>().ok_or(EcsError::UnknownType)?;
    let weight = types.key_of::<Weight>().ok_or(EcsError::UnknownType)?;
    let both = [
        (core::any::TypeId::of::<Spot>(), spot),
        (core::any::TypeId::of::<Weight>(), weight),
    ];
    with_writer(&world, writer, |writer| {
        let lane = writer.lanes.first().ok_or(EcsError::Full)?;
        let mut log = lane.log.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let held = |key: crate::ComponentKey| {
            lane.values
                .get(key.index())
                .is_some_and(|cell| cell.try_borrow().is_err())
        };
        let mut searches = 0_u32;
        let mut keys = KeyCache::EMPTY;
        for _block in 0..2 {
            let mut cache = ValueCache::new(keys);
            let mut borrows = 0_u32;
            for _ in 0..4 {
                for (kind, key) in both {
                    let found = cache.key(kind, || {
                        searches += 1;
                        Some(key)
                    });
                    assert_eq!(found, Some(key));
                    // A queue not held before this record is borrowed by it.
                    borrows += u32::from(!held(key));
                    cache.queue(lane, &mut log, types, key)?;
                }
            }
            assert_eq!(borrows, 2, "each queue borrowed once in the block");
            assert!(held(spot) && held(weight), "held to the end of the block");
            keys = cache.keys();
        }
        assert_eq!(searches, 2, "each key searched once for the task");
        assert!(!held(spot) && !held(weight), "given back with the block");
        Ok(())
    })
}

/// A type of value that holds a count: the nine types of the test of a full cache.
trait Count: Component + t3dd_reflect::Reflect + Copy {
    /// The value of the count `count`.
    fn of(count: u32) -> Self;
    /// The count of the value.
    fn count(&self) -> u32;
}

/// Declares each `$name`, a type of value that holds a count, reflected as `$reflected`.
macro_rules! counts {
    ($($name:ident = $reflected:tt),* $(,)?) => {$(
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
    )*};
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
);

static COUNT_TYPES: ComponentSet = ComponentSet {
    module: "counts",
    components: &[
        Count0::DECL,
        Count1::DECL,
        Count2::DECL,
        Count3::DECL,
        Count4::DECL,
        Count5::DECL,
        Count6::DECL,
        Count7::DECL,
        Count8::DECL,
    ],
};

/// Records a value of one type given to an entity; whether its key was searched and its
/// queue borrowed by the record.
type RecordCount = fn(
    &mut crate::DeferredWriter<'_>,
    &World,
    WriterId,
    crate::EntityHandle,
    u32,
) -> Result<(bool, bool), EcsError>;

/// What the test of a full cache does with one of its types, whatever it is.
struct CountOps {
    /// Records the count given to an entity.
    record: RecordCount,
    /// Whether the queue of the type in the lane 0 is borrowed elsewhere.
    held: fn(&World, WriterId) -> Result<bool, EcsError>,
    /// The count of the type of an entity.
    read: fn(&World, crate::EntityHandle) -> Result<u32, EcsError>,
}

/// The operations of the test of a full cache on `T`.
const fn count_ops<T: Count>() -> CountOps {
    CountOps {
        record: record_count::<T>,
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

/// The count of `T` of `entity`.
fn read_count<T: Count>(world: &World, entity: crate::EntityHandle) -> Result<u32, EcsError> {
    read::<T>(world, entity).map(|value| value.count())
}

/// A queue whose borrow is refused (held elsewhere) takes no entry of the cache: the types
/// recorded after it still fill every entry, none chased out of the last one.
#[test]
fn a_refused_borrow_takes_no_entry() -> Result<(), EcsError> {
    let (world, writer) = world_of(&COUNT_TYPES)?;
    let types = world.types();
    let keys = [
        types.key_of::<Count0>(),
        types.key_of::<Count1>(),
        types.key_of::<Count2>(),
        types.key_of::<Count3>(),
        types.key_of::<Count4>(),
        types.key_of::<Count5>(),
        types.key_of::<Count6>(),
        types.key_of::<Count7>(),
    ]
    .into_iter()
    .map(|key| key.ok_or(EcsError::UnknownType))
    .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(keys.len(), CACHED_TYPES);
    let refused = types.key_of::<Count8>().ok_or(EcsError::UnknownType)?;
    with_writer(&world, writer, |writer| {
        let lane = writer.lanes.first().ok_or(EcsError::Full)?;
        let mut log = lane.log.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let cell_of =
            |key: crate::ComponentKey| lane.values.get(key.index()).ok_or(EcsError::UnknownType);
        let mut cache = ValueCache::new(KeyCache::EMPTY);
        {
            let _elsewhere = cell_of(refused)?.try_borrow().map_err(|_| EcsError::Busy)?;
            assert!(matches!(
                cache.queue(lane, &mut log, types, refused),
                Err(EcsError::Busy)
            ));
        }
        for key in &keys {
            cache.queue(lane, &mut log, types, *key)?;
        }
        for key in &keys {
            assert!(
                cell_of(*key)?.try_borrow().is_err(),
                "every type recorded after the refusal keeps its entry"
            );
        }
        Ok(())
    })
}

/// One type more than the cache holds, recorded in turn again and again, over two blocks of
/// one task: a full cache gives its last entry to each new type, so the first seven types keep
/// their keys and their queues, and only the two that share the last entry are searched and
/// borrowed again; the queue one of them chases out is given back at once. The keys go from
/// the first block to the second: it searches only those two. Each value goes to the queue of
/// its type and reaches its entity.
#[test]
fn a_full_cache_keeps_its_first_types() -> Result<(), EcsError> {
    const ROUNDS: usize = 3;
    const BLOCKS: usize = 2;
    let kinds = [
        count_ops::<Count0>(),
        count_ops::<Count1>(),
        count_ops::<Count2>(),
        count_ops::<Count3>(),
        count_ops::<Count4>(),
        count_ops::<Count5>(),
        count_ops::<Count6>(),
        count_ops::<Count7>(),
        count_ops::<Count8>(),
    ];
    assert_eq!(kinds.len(), CACHED_TYPES + 1);
    // The entry the two last types share.
    let last = CACHED_TYPES - 1;
    // The count of the type of rank `rank` given to the entity of rank `at`.
    let count_of = |at: usize, rank: usize| u32::try_from(at * 10 + rank).unwrap_or(u32::MAX);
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
    // First block: the nine types once, then the two of the last entry at each round. Second
    // block: the keys kept, only the two of the last entry searched; the queues given back
    // with the first block, all nine borrowed again once, then the two of the last entry.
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
