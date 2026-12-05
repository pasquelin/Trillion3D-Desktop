//! The deferred writer of a task: several blocks written with one borrow of the writer, and
//! what each record costs (docs/design/ecs.md §3.8).

use core::sync::atomic::Ordering;

use crate::deferred::SystemId;
use crate::deferred::lanes::{BlockSpan, Writer, WriterId};
use crate::deferred::writer::{KeyCache, ValueCache};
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
    let mut registry = TypeRegistry::new();
    registry.declare(&WRITE_TYPES);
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
                    cache.queue(lane, types, key)?;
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
