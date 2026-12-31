//! The commands systems send (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): `DeferredWriter::send` ranges the
//! arguments in the queue of the command, in the lane of the participant, and notes its place
//! among the records of the block; the point of application leaves them there. At node 1 of
//! the next step, `World::drain_sent_commands` walks the systems by rank, then their blocks in
//! order, and for each command calls its drain function, monomorphized for its type, with
//! `&C::Args`: it runs the command on `&mut World`, without serialization and without erasing
//! the type of a value. Then the queues of the writers whose changes are applied empty without
//! giving back their capacity.

use core::any::{Any, TypeId};
use core::marker::PhantomData;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use atomic_refcell::AtomicRefMut;
use t3dd_command::{SentCommandSink, SystemSendable, run_sent};

use crate::deferred::lanes::{DeferredCells, Op, WriterTable, round};
use crate::deferred::plan::Ending;
use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::room_to_free::RoomToFree;

/// The queue of the arguments of one command, in one lane.
pub(crate) struct SentQueue {
    kind: TypeId,
    args: Box<dyn SentArgs>,
}

/// The arguments of one command, behind `Any`.
trait SentArgs: Any + Send + Sync {
    /// Runs the command with the arguments `index` on `world`.
    fn run(&self, index: u32, world: &mut World, sink: &mut dyn SentCommandSink);
    /// Empties the queue, its capacity kept.
    fn clear(&mut self);
    /// The bytes the queue holds.
    fn held(&self) -> u64;
    /// Gives back the capacity of the queue; returns the bytes given back.
    fn trim(&mut self, gone: &mut RoomToFree) -> u64;
}

/// The arguments of `C`.
struct Args<C: SystemSendable> {
    args: Vec<C::Args>,
    _command: PhantomData<fn() -> C>,
}

impl<C: SystemSendable> SentArgs for Args<C> {
    fn run(&self, index: u32, world: &mut World, sink: &mut dyn SentCommandSink) {
        if let Some(args) = self.args.get(usize::try_from(index).unwrap_or(usize::MAX)) {
            run_sent::<C>(args, world, sink);
        }
    }

    fn clear(&mut self) {
        self.args.clear();
    }

    fn held(&self) -> u64 {
        crate::held::held_by(&self.args)
    }

    fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        gone.empty(&mut self.args)
    }
}

impl SentQueue {
    /// The empty queue of `C`.
    pub(crate) fn of<C: SystemSendable>() -> Self {
        Self {
            kind: TypeId::of::<C>(),
            args: Box::new(Args::<C> {
                args: Vec::new(),
                _command: PhantomData,
            }),
        }
    }

    /// The command of the queue.
    pub(crate) fn kind(&self) -> TypeId {
        self.kind
    }

    /// Pushes `args`, of the command `C` of the queue; returns its rank.
    pub(crate) fn push<C: SystemSendable>(&mut self, args: C::Args) -> Result<u32, EcsError> {
        let queue = (&mut *self.args as &mut dyn Any)
            .downcast_mut::<Args<C>>()
            .ok_or(EcsError::WrongType)?;
        crate::registry::detached::push_ranked(&mut queue.args, args)
    }

    /// The bytes the queue holds.
    pub(crate) fn held(&self) -> u64 {
        self.args.held()
    }

    /// Gives back the capacity of the queue; returns the bytes given back.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        self.args.trim(gone)
    }

    /// Empties the queue, its capacity kept.
    pub(crate) fn clear(&mut self) {
        self.args.clear();
    }
}

impl World {
    /// Whether a system sent a command that the boundary has not run yet
    /// (`drain_sent_commands`): what keeps its track awake at the node that closes the step
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10). One read of the mark of each writer; false while the
    /// table of the writers is lent.
    pub fn sent_commands_pending(&self) -> bool {
        self.cells
            .deferred
            .writers
            .try_borrow()
            .is_ok_and(|table| any_sent(&table))
    }

    /// Node 1 of the step k + 1 (the boundary, exclusive): runs every command the systems
    /// sent at the step k, system by system in the order of their ranks, then block by block
    /// in the order of the blocks, then in the order the task sent them, on this world; then
    /// empties the queues of the writers whose changes are applied, their capacity kept.
    /// Whether it ran one. When no system sent any, the borrow of the table and one read of the
    /// mark of each writer: the point of application already put those writers at rest.
    /// Allocates nothing of its own.
    ///
    /// The table of the writers stays in the world, borrowed for writing, while the commands
    /// run. A command that reaches the table again finds it lent: a call that needs it is
    /// refused as `Busy` (a rekey says that a change waits); a call that only reports on it or
    /// tidies it passes it by (`sent_commands_pending` says none waits; the bytes held count
    /// none of the lanes, and a trim gives none back).
    /// Whatever way the drain ends, a command that panics included, the mark `sent` of every
    /// writer is cleared, and each writer whose changes are applied has its lanes emptied and
    /// is at rest; a writer whose changes still wait keeps its lanes for its point of
    /// application. The commands not run yet are dropped, and none runs twice. A command that
    /// abandons the step (`World::abandon_step`) is the last one run: the drain ends there, and
    /// every change and every command that waits is dropped, those of every writer.
    ///
    /// An application a failed call left unfinished is ended first, so that a command never
    /// meets the world half changed: `Busy`, nothing run, while a store it needs is read
    /// elsewhere.
    pub fn drain_sent_commands(
        &mut self,
        sink: &mut dyn SentCommandSink,
    ) -> Result<bool, EcsError> {
        // The table is shared with the nodes bound to the world, so `&mut self` does not reach
        // it without a borrow. A shared borrow reads the marks first: a step without a command
        // sent ends there, without the second handle of the cells below and its count.
        match self.cells.deferred.writers.try_borrow() {
            Ok(table) if !any_sent(&table) => return Ok(false),
            Ok(_) => {}
            Err(_) => return Err(EcsError::Busy),
        }
        self.end_application(Ending::Boundary)?;
        // A command reaches the whole world: the table, left in place, is borrowed through a
        // second handle of the cells, which leaves `&mut self` to the commands; the round ends
        // when the guard drops.
        let cells = Arc::clone(&self.cells);
        let mut held = SentRound {
            table: cells
                .deferred
                .writers
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?,
            deferred: &cells.deferred,
        };
        self.run_sent_commands(&mut held.table, sink).map(|()| true)
    }

    /// Runs the commands of `table` in the order of the key. The drain holds the table alone:
    /// its writers, their output by block and the records of their lanes are reached
    /// without a borrow of their own; only the output still borrows each case it reads.
    fn run_sent_commands(
        &mut self,
        table: &mut WriterTable,
        sink: &mut dyn SentCommandSink,
    ) -> Result<(), EcsError> {
        for &id in &table.order {
            let Some(writer) = table
                .writers
                .get_mut(usize::try_from(id).unwrap_or(usize::MAX))
            else {
                continue;
            };
            if !*writer.sent.get_mut() {
                continue;
            }
            let current = *writer.round.get_mut();
            // `read_in_order` still borrows each case on its own and gives no value for a case
            // lent; none can be while the drain holds the table. Were one met all the same, a
            // fault of construction, it is refused as `Busy`, what this read has always given.
            for case in writer.cases.get_mut().read_in_order() {
                if !case.written {
                    continue;
                }
                let Some(span) = case.value().copied() else {
                    return Err(EcsError::Busy);
                };
                if span.round != current {
                    continue;
                }
                let log = writer
                    .lanes
                    .get_mut(usize::try_from(span.participant).unwrap_or(usize::MAX))
                    .ok_or(EcsError::NoSuchRow)?
                    .log
                    .get_mut();
                let start = usize::try_from(span.start).map_err(|_| EcsError::Full)?;
                let end = usize::try_from(span.end).map_err(|_| EcsError::Full)?;
                for record in log.records.get(start..end).unwrap_or(&[]) {
                    if let Op::Send { slot, index } = record.op
                        && let Some(queue) = log
                            .commands
                            .get(usize::try_from(slot).unwrap_or(usize::MAX))
                    {
                        queue.args.run(index, self, sink);
                        // The command abandoned the step: those left are dropped with it.
                        if self.cells.deferred.drop_owed.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// The table of the writers held while their commands run. Dropped on every way out of the
/// drain, an unwinding panic included: it leaves the writers as `World::drain_sent_commands`
/// says, their lanes' capacity kept, then gives the table back.
struct SentRound<'t> {
    table: AtomicRefMut<'t, WriterTable>,
    /// The cells the table is of.
    deferred: &'t DeferredCells,
}

impl Drop for SentRound<'_> {
    fn drop(&mut self) {
        // A step abandoned meanwhile drops all that waits: done here, where the table is held.
        if self.deferred.drop_owed.swap(false, Ordering::AcqRel) {
            self.deferred.drop_rounds(&self.table);
        }
        for writer in &mut self.table.writers {
            // Written only where set: a writer that sent nothing keeps its cache line clean.
            let sent = writer.sent.get_mut();
            if *sent {
                *sent = false;
            }
            let state = writer.state.get_mut();
            if *state == round::APPLIED {
                for lane in &mut writer.lanes {
                    lane.log.get_mut().clear();
                }
                *state = round::IDLE;
            }
        }
    }
}

/// Whether a writer of `table` sent a command the boundary has not run yet: one read of the
/// mark of each writer. Relaxed: the order comes from the borrow of the table, taken with
/// acquire after the tasks that set the marks gave their own borrows back with release.
fn any_sent(table: &WriterTable) -> bool {
    table
        .writers
        .iter()
        .any(|writer| writer.sent.load(Ordering::Relaxed))
}
