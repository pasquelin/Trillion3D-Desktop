//! The deferred writer (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): what a task of a system that changes the
//! structure writes in, without any shared operation. It is obtained for one block (a system
//! of one element has one block and the row zero), and knows the row the task is at: the key
//! of each record is (rank of the system, rank of the block, row in the block, rank of the
//! record for the row), so that the order of application depends neither on the workers nor
//! on the cutting nor on the size of the chunks.
//!
//! The row is never said by the author of a system (`005-changements-de-structure-differes.md` precision 35 point 1): it is a cursor of
//! the task, read at each record, that the views of the rows of a cut node set (a row of
//! `for_each`, the rows of a run by `ChunkView::rows`; never a read by handle, `get` or
//! `get_mut`, precision 39 point 11); a record made in a cut node while no row is said is
//! refused. A node never cut keeps the order of its writing; the caller of a writer of a
//! block, a node of the engine or a test, says its rows itself (`DeferredWriter::at_row`).

use core::any::{Any, TypeId};
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};

use atomic_refcell::AtomicRefMut;
use t3dd_base::{FieldPath, StableId};
use t3dd_command::SystemSendable;
use t3dd_tasks::{BlockOutput, OutputError};

use crate::deferred::lanes::{
    BlockSpan, Item, Lane, LaneLog, Op, Record, Writer, WriterId, pending_handle_of, round,
};
use crate::deferred::sent::SentQueue;
use crate::deferred::values::{ValueQueue, Values};
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::entity::{BundleVisitor, ComponentBundle};
use crate::entity::{EntityHandle, PendingEntity};
use crate::event::{Event, EventKey, EventQueue};
use crate::query::ROW_UNSAID;
use crate::registry::ComponentKey;
use crate::registry::decl::{BundleValue, Component, ComponentDecl, GroupKey};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::settings::CACHED_TYPES_SETTING;

/// An entity a deferred change aims at: one that exists, or one created by the same writer
/// in the same block, not created yet.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EntityTarget {
    /// An entity of the world.
    Live(EntityHandle),
    /// An entity recorded for creation by this writer.
    Pending(PendingEntity),
}

impl From<EntityHandle> for EntityTarget {
    fn from(entity: EntityHandle) -> Self {
        Self::Live(entity)
    }
}

impl From<PendingEntity> for EntityTarget {
    fn from(entity: PendingEntity) -> Self {
        Self::Pending(entity)
    }
}

/// The pending entities of a creation of many (`DeferredWriter::create_n`): consecutive ranks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PendingRange {
    first: u32,
    count: u32,
}

impl PendingRange {
    /// The count of entities.
    pub const fn len(&self) -> u32 {
        self.count
    }

    /// Whether the range is empty.
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The pending entity of rank `at` in the range.
    pub fn get(&self, at: u32) -> Option<PendingEntity> {
        (at < self.count).then(|| PendingEntity(self.first.saturating_add(at)))
    }
}

/// A filter of entities, static: what an operation in bulk aims at (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md
/// §3.19). An entity matches when it has every type of `with` (dense, keyed, or the source of
/// a link) and none of `without`. Declared by the system when it is built, so that recording
/// allocates nothing.
#[derive(Clone, Copy, Debug)]
pub struct QueryFilter {
    /// The types an entity must have.
    pub with: &'static [&'static ComponentDecl],
    /// The types an entity must not have.
    pub without: &'static [&'static ComponentDecl],
}

impl QueryFilter {
    /// A filter.
    pub const fn new(
        with: &'static [&'static ComponentDecl],
        without: &'static [&'static ComponentDecl],
    ) -> Self {
        Self { with, without }
    }
}

/// What a task of a system writes its deferred changes in, for one block: the lane of its
/// participant, borrowed in exclusive mode without waiting.
pub struct DeferredWriter<'w> {
    log: &'w mut LaneLog,
    lane: &'w Lane,
    types: &'w FrozenTypes,
    sent: &'w AtomicBool,
    /// Whether this task has seen `sent` raised: the next commands of the task leave its
    /// line alone.
    sent_raised: bool,
    /// The row the task is at: a cursor of the task, read at each record, set by the views of
    /// the rows of a cut node or by `at_row`; `ROW_UNSAID` while no row is said.
    rows: &'w Cell<u32>,
    /// Whether the writer is lent to a system: `at_row` is refused, the row coming from the
    /// views alone.
    lent: bool,
    /// Whether a record made while no row is said is refused: a writer lent to a cut node.
    refuses_unsaid: bool,
    /// The row of the last record: a record at a lower row marks the block to sort.
    row: u32,
    seq: u32,
    unsorted: bool,
    /// The first pending entity of this block: a pending entity of another block is refused.
    pending_start: u32,
    /// The first types of value recorded and their queues, and the last new type in the last
    /// entry: the records of a bundle of several types, made again and again, search neither
    /// their keys nor their queues again.
    cache: ValueCache<'w>,
}

/// Setting (`ecs.deferred.cached_types`, a build setting): how many types of value a writer
/// keeps at hand, keys and queues. It changes no result, only how often a key and a queue are
/// searched again. A cache that holds every type of a bundle of creation made again and again
/// searches each key once per task and borrows each queue once per block; the whole cache is
/// scanned at each record, `CACHED_TYPES` comparisons of type identities before a hashed
/// search in the table of the types. Once the cache is full, a new type always takes the last
/// entry, without error: the first `CACHED_TYPES` − 1 types stay, whatever comes after them,
/// where replacing the oldest entry would make a bundle of one type more than the cache,
/// recorded in turn, chase out at each record the type the next one needs.
pub(crate) const CACHED_TYPES: usize = CACHED_TYPES_SETTING.value_usize();

/// The entry after `slot`, until the last: a full cache gives its last entry to each new type.
fn next_slot(slot: usize) -> usize {
    (slot + 1).min(CACHED_TYPES - 1)
}

/// The queue of the values of one type in a lane, borrowed in exclusive mode.
type HeldQueue<'w> = AtomicRefMut<'w, Option<Box<dyn ValueQueue>>>;

/// The keys of the first types of value a task recorded, and of the last new type in the last
/// entry, kept from one block to the next.
#[derive(Clone, Copy)]
pub(super) struct KeyCache {
    entries: [Option<(TypeId, ComponentKey)>; CACHED_TYPES],
    /// The entry the next type takes.
    next: usize,
}

impl KeyCache {
    /// A cache that holds no key.
    pub(super) const EMPTY: Self = Self {
        entries: [None; CACHED_TYPES],
        next: 0,
    };

    /// The key of the type `kind`, when the cache holds it.
    fn get(&self, kind: TypeId) -> Option<ComponentKey> {
        self.entries
            .iter()
            .flatten()
            .find(|(cached, _)| *cached == kind)
            .map(|(_, key)| *key)
    }
}

/// The first types of value a writer recorded, and the last new type in the last entry: their
/// keys, kept for the task, and their queues in the lane, held for the block (given back when
/// the block closes, or when a newer type takes the last entry).
pub(super) struct ValueCache<'w> {
    keys: KeyCache,
    held: [Option<(ComponentKey, HeldQueue<'w>)>; CACHED_TYPES],
    /// The entry of `held` the next queue takes.
    next_held: usize,
}

impl<'w> ValueCache<'w> {
    /// A cache of the keys `keys`, that holds no queue yet.
    pub(super) const fn new(keys: KeyCache) -> Self {
        Self {
            keys,
            held: [const { None }; CACHED_TYPES],
            next_held: 0,
        }
    }

    /// The keys of the cache, for the next block of the task.
    pub(super) const fn keys(&self) -> KeyCache {
        self.keys
    }

    /// The key of the type `kind`, searched by `search` only when it is not in the cache.
    pub(super) fn key(
        &mut self,
        kind: TypeId,
        search: impl FnOnce() -> Option<ComponentKey>,
    ) -> Option<ComponentKey> {
        if let Some(key) = self.keys.get(kind) {
            return Some(key);
        }
        let key = search()?;
        let slot = self.keys.next;
        if let Some(entry) = self.keys.entries.get_mut(slot) {
            *entry = Some((kind, key));
        }
        self.keys.next = next_slot(slot);
        Some(key)
    }

    /// The queue of the values of `key` in `lane`, made at its first use and noted then in
    /// `log`; borrowed only when it is not held already.
    pub(super) fn queue(
        &mut self,
        lane: &'w Lane,
        log: &mut LaneLog,
        types: &FrozenTypes,
        key: ComponentKey,
    ) -> Result<&mut dyn ValueQueue, EcsError> {
        let found = self
            .held
            .iter()
            .position(|entry| matches!(entry, Some((held, _)) if *held == key));
        let slot = match found {
            Some(slot) => slot,
            None => {
                let slot = self.next_held;
                let cell = lane.values.get(key.index()).ok_or(EcsError::UnknownType)?;
                let mut queue = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
                if queue.is_none() {
                    *queue = Some((types.decl(key)?.ops().queue)());
                    log.made_value_queues(1);
                }
                // Only a queue borrowed takes the entry: a refused borrow leaves the entry and
                // the queue it holds as they were. The queue held before is given back here.
                let entry = self.held.get_mut(slot).ok_or(EcsError::UnknownType)?;
                *entry = Some((key, queue));
                self.next_held = next_slot(slot);
                slot
            }
        };
        self.held
            .get_mut(slot)
            .and_then(Option::as_mut)
            .and_then(|(_, queue)| queue.as_deref_mut())
            .ok_or(EcsError::UnknownType)
    }
}

/// A creation staged by the writer: its first pending number, the place and count of its
/// items, its row, and whether it is valid.
struct Creation {
    pending: u32,
    items: u32,
    count: u32,
    row: u32,
    valid: bool,
}

impl<'w> DeferredWriter<'w> {
    /// The row of the block the task is at now: the third term of the key of what follows.
    /// Said by the caller of the writer of a block (`StorageShare::write_deferred`): a node of
    /// the engine, a test, which is the view of its block. Forbidden in a system
    /// (`RowSaidBySystem`, code `ecs.no_such_row`), the row left as it was: there, the views of
    /// the rows say it.
    ///
    /// # Errors
    ///
    /// `RowSaidBySystem` on a writer lent to a system.
    pub fn at_row(&mut self, row: u32) -> Result<(), EcsError> {
        if self.lent {
            return Err(EcsError::RowSaidBySystem);
        }
        self.rows.set(row);
        Ok(())
    }

    /// Lends the writer to the body of a system for its block (`cut`: a node cut into blocks
    /// by its first query), and gives the cursor of the row its views set. The row of a cut
    /// node is not said until a view says it; a node never cut keeps the order of its writing.
    pub(crate) fn lend_to_system(&mut self, cut: bool) -> &'w Cell<u32> {
        self.lent = true;
        self.refuses_unsaid = cut;
        if cut {
            self.rows.set(ROW_UNSAID);
        }
        self.rows
    }

    /// The row of the next record: the cursor, read once, the block marked to sort when it is
    /// below the row of the last record. `None` for a row not said in a cut node, counted in
    /// the log (`rows_unsaid`): the record is refused.
    fn said_row(&mut self) -> Option<u32> {
        let row = self.rows.get();
        if self.refuses_unsaid && row == ROW_UNSAID {
            self.log.rows_unsaid = self.log.rows_unsaid.saturating_add(1);
            return None;
        }
        if row < self.row {
            self.unsorted = true;
        }
        self.row = row;
        Some(row)
    }

    /// The row of the next record, or the record refused and counted: a row not said in a cut
    /// node (`said_row`).
    fn row_or_refuse(&mut self) -> Option<u32> {
        let row = self.said_row();
        if row.is_none() {
            self.refuse();
        }
        row
    }

    /// Records `op` at the row `row`.
    fn push(&mut self, row: u32, op: Op) {
        self.log.records.push(Record {
            row,
            seq: self.seq,
            op,
        });
        self.seq = self.seq.wrapping_add(1);
    }

    /// The handle a record aims at for `target`: a pending entity of this block stands as its
    /// rank; one of another block, or a handle not made by this writer, as
    /// `EntityHandle::DANGLING`, refused at the application.
    fn aim(&mut self, target: EntityTarget) -> EntityHandle {
        match target {
            EntityTarget::Live(entity) => entity,
            EntityTarget::Pending(pending) if self.of_this_block(pending) => {
                pending_handle_of(pending.rank())
            }
            EntityTarget::Pending(_) => EntityHandle::DANGLING,
        }
    }

    /// Whether `pending` was created by this writer in this block.
    fn of_this_block(&self, pending: PendingEntity) -> bool {
        pending.rank() >= self.pending_start && pending.rank() < self.log.next_pending
    }

    /// Whether the next record of `T` finds its key without searching it: what the tests of
    /// the cache count.
    #[cfg(test)]
    pub(super) fn keeps_key_of<T: Component>(&self) -> bool {
        self.cache.keys.get(TypeId::of::<T>()).is_some()
    }

    /// The key of `T` in this build.
    fn key_of<T: Component>(&mut self) -> Option<ComponentKey> {
        let types = self.types;
        self.cache.key(TypeId::of::<T>(), || types.key_of::<T>())
    }

    /// The queue of the values of `T` in the lane, and its key; a queue made is noted in the
    /// log of the lane.
    fn values_of<T: Component>(&mut self) -> Result<(ComponentKey, &mut Values<T>), EcsError> {
        let key = self.key_of::<T>().ok_or(EcsError::UnknownType)?;
        let queue = self.cache.queue(self.lane, self.log, self.types, key)?;
        let values = (queue as &mut dyn Any)
            .downcast_mut::<Values<T>>()
            .ok_or(EcsError::WrongType)?;
        Ok((key, values))
    }

    /// Pushes `value` in the queue of `T`; returns its key and its rank.
    fn push_value<T: Component>(&mut self, value: T) -> Result<(ComponentKey, u32), EcsError> {
        let (key, values) = self.values_of::<T>()?;
        let index = values.push(value)?;
        // A first value is noted in the log, whose queues the application empties.
        self.log.filled_value(key, index);
        Ok((key, index))
    }

    /// Counts a change refused when it was recorded.
    fn refuse(&mut self) {
        self.log.refused = self.log.refused.saturating_add(1);
    }

    /// Records the creation of an entity of the components of `values`: its handle is given
    /// at the point of application, in the order of application. Each value is converted
    /// and its bounds checked now; a value refused refuses the creation, at the plan.
    ///
    /// In a cut node, a creation made while no row is said is recorded refused, its values
    /// not taken: the pending entity is never born, and what names it is refused at the
    /// application.
    pub fn create(&mut self, values: &mut dyn ComponentBundle) -> PendingEntity {
        let Creation {
            pending,
            items,
            count,
            row,
            valid,
        } = self.creation(values, 1, false);
        self.push(
            row,
            Op::Create {
                pending,
                items,
                count,
                valid,
            },
        );
        PendingEntity(pending)
    }

    /// Records the creation of `n` entities of the components of `template`, each a copy of
    /// it (a type that does not copy refuses them, at the plan): one record.
    pub fn create_n(&mut self, template: &mut dyn ComponentBundle, n: u32) -> PendingRange {
        // Each entity takes a copy: a value that does not copy refuses the whole record here,
        // never at the replay of its store (`003-architecture-crates-identites-et-stockage.md` precision 23 point 3).
        let Creation {
            pending,
            items,
            count,
            row,
            valid,
        } = self.creation(template, n, true);
        self.push(
            row,
            Op::CreateMany {
                pending,
                n,
                items,
                count,
                valid,
            },
        );
        PendingRange {
            first: pending,
            count: n,
        }
    }

    /// A creation of `n` entities of `values` (`copied`: each takes a copy) staged: its first
    /// pending number taken, its items, its row and whether it is valid.
    fn creation(&mut self, values: &mut dyn ComponentBundle, n: u32, copied: bool) -> Creation {
        let pending = self.log.next_pending;
        self.log.next_pending = pending.saturating_add(n);
        let items = t3dd_base::saturated_u32(self.log.items.len());
        let (row, valid) = self.creation_row(values, copied);
        let count = t3dd_base::saturated_u32(self.log.items.len()).saturating_sub(items);
        Creation {
            pending,
            items,
            count,
            row,
            valid,
        }
    }

    /// The row of a creation and whether it is valid: its values staged at a row said; at a
    /// row not said in a cut node, refused at the row of the last record (the plan counts the
    /// creation refused), its values not taken.
    fn creation_row(&mut self, values: &mut dyn ComponentBundle, copied: bool) -> (u32, bool) {
        match self.said_row() {
            Some(row) => (row, self.stage(values, copied)),
            None => (self.row, false),
        }
    }

    /// Pushes the values of `values` in their queues and their items in the lane; whether
    /// every value was taken.
    fn stage(&mut self, values: &mut dyn ComponentBundle, copied: bool) -> bool {
        let mut stage = Stage {
            lane: self.lane,
            types: self.types,
            cache: &mut self.cache,
            log: self.log,
            copied,
            valid: true,
        };
        values.visit(&mut stage);
        stage.valid
    }

    /// Records `op` alone, its row taken; refused when no row is left.
    fn record(&mut self, op: Op) {
        if let Some(row) = self.row_or_refuse() {
            self.push(row, op);
        }
    }

    /// Records the destruction of `entity`, its links cleaned at the plan.
    pub fn destroy(&mut self, entity: EntityHandle) {
        self.record(Op::Destroy { entity });
    }

    /// Records `value` given to `target`; a component it already has is replaced.
    pub fn insert<T: Component>(&mut self, target: impl Into<EntityTarget>, value: T) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        let target = self.aim(target.into());
        match self.push_value(value) {
            Ok((key, index)) => self.push(
                row,
                Op::Insert {
                    target,
                    key,
                    index,
                    copy: false,
                },
            ),
            Err(_) => self.refuse(),
        }
    }

    /// Records the removal of the type `key` from `entity`.
    pub fn remove(&mut self, entity: EntityHandle, key: ComponentKey) {
        self.record(Op::Remove { entity, key });
    }

    /// Records the pending entity `pending` written in the field at `field` of the component
    /// `key` of `entity` (a field of the kind `entity_ref`): a reference to an entity not
    /// created yet.
    pub fn set_ref(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        field: FieldPath,
        pending: PendingEntity,
    ) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        let path = u32::try_from(self.log.paths.len());
        let (Ok(path), true) = (path, self.of_this_block(pending)) else {
            self.refuse();
            return;
        };
        self.log.paths.push(field);
        self.push(
            row,
            Op::SetRef {
                entity,
                key,
                path,
                pending: pending.rank(),
            },
        );
    }

    /// Records `source` linked to `target` by the type of link `R`, with `payload`: in the
    /// order of the key, at the point of application.
    pub fn relate<R: Component>(
        &mut self,
        source: impl Into<EntityTarget>,
        target: impl Into<EntityTarget>,
        payload: R,
    ) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        let source = self.aim(source.into());
        let target = self.aim(target.into());
        match self.push_value(payload) {
            Ok((key, index)) => self.push(
                row,
                Op::Relate {
                    source,
                    target,
                    key,
                    index,
                },
            ),
            Err(_) => self.refuse(),
        }
    }

    /// Records the link of `source` to `target` by the type of link `R` undone.
    pub fn unrelate<R: Component>(&mut self, source: EntityHandle, target: EntityHandle) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        match self.key_of::<R>() {
            Some(key) => self.push(
                row,
                Op::Unrelate {
                    source,
                    target,
                    key,
                },
            ),
            None => self.refuse(),
        }
    }

    /// Records the destruction of every entity of `filter`, unfolded at the plan in the order
    /// a query walks them: one record.
    pub fn destroy_matching(&mut self, filter: &'static QueryFilter) {
        self.record(Op::DestroyMatching { filter });
    }

    /// Records `value` given to every entity of `filter`, the same for all: one record.
    pub fn insert_matching<T: Component + Copy>(&mut self, filter: &'static QueryFilter, value: T) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        let pushed = self.values_of::<T>().and_then(|(key, values)| {
            values.copies_with(copy_of::<T>);
            Ok((key, values.push(value)?))
        });
        match pushed {
            Ok((key, index)) => {
                self.log.filled_value(key, index);
                self.push(row, Op::InsertMatching { filter, key, index });
            }
            Err(_) => self.refuse(),
        }
    }

    /// Records the removal of the type `key` from every entity of `filter`: one record.
    pub fn remove_matching(&mut self, filter: &'static QueryFilter, key: ComponentKey) {
        self.record(Op::RemoveMatching { filter, key });
    }

    /// Records `entity` moved to the group of `key`, the value of its group key: a change of
    /// structure, applied by the nodes of store as a move between two groups.
    pub fn regroup<K: Component + GroupKey>(&mut self, entity: EntityHandle, key: K) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        match self.push_value(key) {
            Ok((key, index)) => self.push(row, Op::Regroup { entity, key, index }),
            Err(_) => self.refuse(),
        }
    }

    /// Records the command `C` sent with `args`, applied at node 1 of the next step in the
    /// order of the key, without serialization. A command a system may not send does not
    /// compile: one of scope `global` (a setting, a file), even marked sendable by hand.
    ///
    /// ```compile_fail
    /// use t3dd_command::{NoArgs, SystemSendable, command_set};
    ///
    /// #[command_set(module = "files")]
    /// mod files {
    ///     use t3dd_command::{
    ///         Applied, CommandError, ControlCtx, HandlerResult, NoArgs, NoResult, ObserveCtx, Plan,
    ///     };
    ///
    ///     /// Clear the cache of the module.
    ///     #[command(name = "files.cache.clear", effect = control, scope = global,
    ///               example(args = "{}"))]
    ///     pub fn clear(
    ///         _args: &NoArgs,
    ///         _result: &mut NoResult,
    ///         _ctx: &mut ControlCtx<'_>,
    ///     ) -> HandlerResult {
    ///         Ok(Applied::Done)
    ///     }
    ///
    ///     /// What `files.cache.clear` would change.
    ///     #[plan]
    ///     pub fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    ///         Ok(Plan::default())
    ///     }
    /// }
    ///
    /// // Marked sendable by hand: the rule of `SystemSendable` holds all the same.
    /// impl SystemSendable for files::ClearCommand {}
    ///
    /// fn system(deferred: &mut t3dd_ecs::DeferredWriter<'_>) {
    ///     deferred.send::<files::ClearCommand>(NoArgs::default());
    /// }
    ///
    /// let _built: fn(&mut t3dd_ecs::DeferredWriter<'_>) = system;
    /// ```
    pub fn send<C: SystemSendable>(&mut self, args: C::Args) {
        const { <C as SystemSendable>::TRACK_ONLY };
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        let kind = TypeId::of::<C>();
        // The queue of the last command sent first: a system sends the same command row after
        // row; the others are searched only when it changes.
        let last = self.log.last_command;
        let slot = match self.log.commands.get(last) {
            Some(queue) if queue.kind() == kind => last,
            _ => match self
                .log
                .commands
                .iter()
                .position(|queue| queue.kind() == kind)
            {
                Some(slot) => slot,
                None => {
                    self.log.commands.push(SentQueue::of::<C>());
                    self.log.commands.len() - 1
                }
            },
        };
        self.log.last_command = slot;
        let pushed = self
            .log
            .commands
            .get_mut(slot)
            .ok_or(EcsError::NoSuchRow)
            .and_then(|queue| queue.push::<C>(args));
        match (pushed, u32::try_from(slot)) {
            (Ok(index), Ok(slot)) => {
                // Raised before the record, once per task: the line of the writer, which every
                // task of the node reads, is written only when it is not raised yet.
                if !self.sent_raised {
                    if !self.sent.load(Ordering::Relaxed) {
                        self.sent.store(true, Ordering::Relaxed);
                    }
                    self.sent_raised = true;
                }
                self.push(row, Op::Send { slot, index });
            }
            _ => self.refuse(),
        }
    }

    /// Records the event `value` emitted: copied into the queue of the step at the node of
    /// plan, in the order of the key.
    pub fn emit<E: Event>(&mut self, value: E) {
        let event = self.event_key::<E>();
        self.emit_held(event, &mut None, value, None, false);
    }

    /// `emit`, `value` coming from `source`, the stable identity of an entity or of an object:
    /// with the option `rollback`, an event of presentation takes it in its key
    /// (`EventInbox::for_each_keyed`). Everywhere else the source is left, at no cost.
    pub fn emit_from<E: Event>(&mut self, source: StableId, value: E) {
        let event = self.event_key::<E>();
        self.emit_held(event, &mut None, value, Some(source), false);
    }

    /// The key of the events of `E` in this build.
    pub(crate) fn event_key<E: Event>(&self) -> Option<EventKey> {
        self.types.events().key_of::<E>()
    }

    /// Records the event `value` of the key `event` (`None`: refused), pushed into `held`, the
    /// queue of `E` in the lane, borrowed at its first use and kept by the caller: an outbox
    /// borrows it once for its block, not once per event. It comes from `source`; `declared`
    /// says whether the emission is among the accesses of the system.
    pub(crate) fn emit_held<E: Event>(
        &mut self,
        event: Option<EventKey>,
        held: &mut Option<HeldEvents<'w, E>>,
        value: E,
        source: Option<StableId>,
        declared: bool,
    ) {
        let Some(row) = self.row_or_refuse() else {
            return;
        };
        let Some(event) = event else {
            self.refuse();
            return;
        };
        let queue = match held {
            Some(queue) => queue,
            empty => match self.borrow_events::<E>(event) {
                Ok(queue) => empty.insert(queue),
                Err(_) => {
                    self.refuse();
                    return;
                }
            },
        };
        match queue.push(value, source) {
            Ok(index) => {
                self.log.filled_event(event, index);
                let op = Op::Emit {
                    event,
                    index,
                    declared,
                };
                self.push(row, op);
            }
            Err(_) => self.refuse(),
        }
    }

    /// The queue of the events of `event` in the lane, borrowed in exclusive mode, made at its
    /// first use and noted then in the log.
    fn borrow_events<E: Event>(&mut self, event: EventKey) -> Result<HeldEvents<'w, E>, EcsError> {
        let cell = self
            .lane
            .events
            .get(event.index())
            .ok_or(EcsError::UnknownType)?;
        let mut queue = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        if queue.is_none() {
            let decl = self.types.events().decl(event);
            let presentation = decl.is_some_and(|decl| decl.presentation);
            *queue = Some(EventQueue::<E>::boxed(presentation));
            self.log.made_event_queue();
        }
        AtomicRefMut::filter_map(queue, |queue| {
            queue
                .as_mut()
                .and_then(|queue| (&mut **queue as &mut dyn Any).downcast_mut::<EventQueue<E>>())
        })
        .ok_or(EcsError::WrongType)
    }
}

/// The queue of the events of one type in a lane, borrowed in exclusive mode.
pub(crate) type HeldEvents<'w, E> = AtomicRefMut<'w, EventQueue<E>>;

/// The copy of a `Copy` value.
fn copy_of<T: Copy>(value: &T) -> T {
    *value
}

/// The walk of a bundle: each value pushed into the queue of its type.
struct Stage<'a, 'w> {
    lane: &'w Lane,
    types: &'w FrozenTypes,
    cache: &'a mut ValueCache<'w>,
    /// The log of the lane: the items of the creation, and the queues made and filled.
    log: &'a mut LaneLog,
    /// Whether each value is copied at the application: a creation of many.
    copied: bool,
    valid: bool,
}

impl BundleVisitor for Stage<'_, '_> {
    fn component(&mut self, decl: &'static ComponentDecl, value: BundleValue<'_>) {
        if !self.valid {
            return;
        }
        let types = self.types;
        let Some(key) = self
            .cache
            .key((decl.ops().type_id)(), || types.key_of_decl(decl))
        else {
            self.valid = false;
            return;
        };
        let copied = self.copied;
        let pushed = self
            .cache
            .queue(self.lane, self.log, types, key)
            .and_then(|queue| {
                if copied && !queue.copies() {
                    return Err(EcsError::NotCopyable);
                }
                queue.push_source(value)
            });
        match pushed {
            Ok(index) => {
                self.log.filled_value(key, index);
                self.log.items.push(Item { key, index });
            }
            Err(_) => self.valid = false,
        }
    }
}

impl WorldCells {
    /// Starts a round of the writer `writer` of `blocks` blocks (its plan): the cases of the
    /// round are reset, grown once past their capacity. `Busy` while the changes of its last
    /// round wait for their application, or the commands it sent for the boundary.
    pub(crate) fn begin_writes(&self, writer: WriterId, blocks: u32) -> Result<(), EcsError> {
        let table = self
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        // A writer retired, or its place given to another: `Stale`, never another's writer.
        let writer = table.live(writer)?;
        let points = self.deferred.points();
        if writer.waits(points) {
            return Err(EcsError::Busy);
        }
        let mut cases = writer.cases.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        if cases.capacity() < blocks {
            cases.grow(blocks, BlockSpan::default);
        }
        cases.begin(blocks).map_err(|_| EcsError::Busy)?;
        writer.round.fetch_add(1, Ordering::AcqRel);
        // Open, not written: a round that records nothing makes no work for the point of
        // application. A quiet point reads only `DeferredCells::waiting`; a point where
        // something waits passes this writer after one read of its state.
        writer.opened.store(points, Ordering::Release);
        writer.state.store(round::OPEN, Ordering::Release);
        Ok(())
    }

    /// Calls `f` with the deferred writer of `writer` for the block `block`, in the lane of
    /// `participant`, then writes where the records of the block are in its case.
    ///
    /// The case is claimed before `f` runs, then given back at once: it is marked with the
    /// round and the participant, and borrowed again only to close it when `f` returns. A
    /// block out of the plan of the round (`NoSuchRow`), or claimed this round by another
    /// participant or not just before on this lane (`Busy`), leaves nothing in the lane, and
    /// `f` is not called. What keeps two tasks out of the same block while `f` runs is that
    /// mark of the participant, and the lane borrowed in exclusive mode, not the case.
    pub(crate) fn write_deferred(
        &self,
        writer: WriterId,
        participant: u32,
        block: u32,
        f: &mut dyn FnMut(&mut DeferredWriter<'_>),
    ) -> Result<(), EcsError> {
        self.write_deferred_blocks(writer, participant, core::iter::once(block), &mut |_, w| {
            f(w);
            Ok(())
        })
    }

    /// Calls `f` with the deferred writer of `writer` for each block of `blocks` in turn, in
    /// the lane of `participant`: what one task of a node writes in. The table of the writers,
    /// the cases of the writer and the lane are borrowed once for all the blocks, never once
    /// per block. Stops at the first block refused or whose `f` fails. A block refused (out of
    /// the plan of the round, `NoSuchRow`; taken this round by another participant, or already
    /// written this round on this lane but not just before, `Busy`; this list is not the whole
    /// of it: any other error of the cases of the writer refuses the block as `Busy` too) is
    /// left as it was and `f` is not called for it. The block whose `f` fails has its case
    /// closed with what it wrote, and the failure of `f` is returned, unless that closing fails:
    /// its error is returned then.
    pub(crate) fn write_deferred_blocks(
        &self,
        writer: WriterId,
        participant: u32,
        blocks: impl IntoIterator<Item = u32>,
        f: &mut dyn FnMut(u32, &mut DeferredWriter<'_>) -> Result<(), EcsError>,
    ) -> Result<(), EcsError> {
        let table = self
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        // A writer retired, or its place given to another: `Stale`, never another's writer.
        let writer = table.live(writer)?;
        if !writer.in_round(self.deferred.points()) {
            return Err(EcsError::Busy);
        }
        let lane = writer
            .lanes
            .get(usize::try_from(participant).map_err(|_| EcsError::Full)?)
            .ok_or(EcsError::Full)?;
        let mut log = lane.log.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let cases = writer.cases.try_borrow().map_err(|_| EcsError::Busy)?;
        // The round moves only at `begin_writes`, which the cases borrowed above refuse: it is
        // read after them, so it holds for every block of the task.
        let current = writer.round.load(Ordering::Acquire);
        // The row the task is at, read at each record: set again for each block, by the case
        // of the block, then by the views of a cut node.
        let rows = Cell::new(0);
        let mut task = TaskLane {
            lane,
            rows: &rows,
            cases: &cases,
            types: &self.types,
            writer,
            waiting: &self.deferred.waiting,
            sent_raised: false,
            keys: KeyCache::EMPTY,
            participant,
            round: current,
        };
        blocks
            .into_iter()
            .try_for_each(|block| task.write_block(&mut log, block, f))
    }
}

/// What one task holds for all the blocks it writes: the lane of its participant, the cases
/// of its writer, the round they were begun at.
struct TaskLane<'t> {
    lane: &'t Lane,
    /// The row the task is at (`DeferredWriter::rows`).
    rows: &'t Cell<u32>,
    cases: &'t BlockOutput<BlockSpan>,
    types: &'t FrozenTypes,
    /// The writer: its mark of commands sent and its state.
    writer: &'t Writer,
    /// `DeferredCells::waiting`: whether something waits for a point of application.
    waiting: &'t AtomicBool,
    /// Whether a block of the task has seen the mark of commands sent raised.
    sent_raised: bool,
    /// The keys of the first types of value the blocks of the task recorded, and of the last
    /// new type in the last entry.
    keys: KeyCache,
    participant: u32,
    round: u64,
}

impl TaskLane<'_> {
    /// Calls `f` with the deferred writer of the block `block`, then writes where the records
    /// of the block are in its case.
    fn write_block(
        &mut self,
        log: &mut LaneLog,
        block: u32,
        f: &mut dyn FnMut(u32, &mut DeferredWriter<'_>) -> Result<(), EcsError>,
    ) -> Result<(), EcsError> {
        let (current, participant) = (self.round, self.participant);
        let start = u32::try_from(log.records.len()).map_err(|_| EcsError::Full)?;
        let next_pending = log.next_pending;
        let taken = self
            .cases
            .write(block, |span| {
                // A second writer of the same block in the same round, on the same lane and
                // just after the first, extends it, going on from its row and its rank; any
                // other is a defect of the system.
                if span.round == current && span.participant == participant && span.end == start {
                    Some(*span)
                } else if span.round == current {
                    None
                } else {
                    *span = BlockSpan {
                        round: current,
                        participant,
                        start,
                        end: start,
                        row: 0,
                        seq: 0,
                        pending: next_pending,
                    };
                    Some(*span)
                }
            })
            .map_err(|error| match error {
                OutputError::OutOfRange { .. } => EcsError::NoSuchRow,
                _ => EcsError::Busy,
            })?;
        let Some(taken) = taken else {
            return Err(EcsError::Busy);
        };
        let refused = log.refused;
        // The block goes on from the row its case kept: zero for a block not written yet.
        self.rows.set(taken.row);
        let mut deferred = DeferredWriter {
            log: &mut *log,
            lane: self.lane,
            types: self.types,
            sent: &self.writer.sent,
            sent_raised: self.sent_raised,
            rows: self.rows,
            lent: false,
            refuses_unsaid: false,
            row: taken.row,
            seq: taken.seq,
            unsorted: false,
            pending_start: taken.pending,
            cache: ValueCache::new(self.keys),
        };
        let ran = f(block, &mut deferred);
        // A second writer of the block goes on from the row said last, or, when none is said,
        // from the row of the last record.
        let row = match self.rows.get() {
            ROW_UNSAID => deferred.row,
            said => said,
        };
        let (unsorted, seq) = (deferred.unsorted, deferred.seq);
        self.sent_raised = deferred.sent_raised;
        self.keys = deferred.cache.keys();
        // The queues held are given back with the block.
        drop(deferred);
        let end_at = log.records.len();
        // A value, an argument or an event is queued only with its record, or counted refused:
        // a block that left neither left nothing. What it left waits for the next point of
        // application, said before anything below can fail: the writer is written, and the
        // world told. Each mark read before it is written: the tasks of a step share its line
        // without writing it more than once.
        if u32::try_from(end_at).map_or(true, |end| end > start) || log.refused != refused {
            if self.writer.state.load(Ordering::Acquire) != round::WRITTEN {
                self.writer.state.store(round::WRITTEN, Ordering::Release);
            }
            if !self.waiting.load(Ordering::Relaxed) {
                self.waiting.store(true, Ordering::Release);
            }
        }
        let end = u32::try_from(end_at).map_err(|_| EcsError::Full)?;
        // A block written out of the order of its rows is sorted once, here, for its two
        // readers: the node of plan and the drain of its commands (`003-architecture-crates-identites-et-stockage.md` precision 23 point 6); the
        // whole block, an extension included, whatever the cut of the calls: an extension
        // that goes on below the highest row of an earlier call is out of order too. The
        // earlier calls left their part sorted and this one's is in order unless `unsorted`:
        // one look where the two parts meet. (row, rank in the block) is unique: an unstable
        // sort, without allocation.
        let first = usize::try_from(taken.start).map_err(|_| EcsError::Full)?;
        let earlier =
            usize::try_from(start.saturating_sub(taken.start)).map_err(|_| EcsError::Full)?;
        if let Some(records) = log.records.get_mut(first..end_at)
            && (unsorted
                || (earlier > 0
                    && matches!(
                        records.get(earlier - 1..=earlier),
                        Some([last, next]) if (next.row, next.seq) < (last.row, last.seq)
                    )))
        {
            records.sort_unstable_by_key(|record| (record.row, record.seq));
        }
        self.cases
            .write(block, |span| {
                span.end = end;
                span.row = row;
                span.seq = seq;
            })
            .map_err(|_| EcsError::Busy)?;
        ran
    }
}

impl WriterId {
    /// The rank of the writer in the table.
    pub(crate) fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

impl StorageShare {
    /// Starts a round of the writer `writer` of `blocks` blocks: what the plan of a system
    /// that changes the structure calls before its tasks write. `Busy` while its last round
    /// waits for its application or the boundary.
    pub fn begin_writes(&self, writer: WriterId, blocks: u32) -> Result<(), EcsError> {
        self.cells.begin_writes(writer, blocks)
    }

    /// Calls `f` with the deferred writer of `writer` for the block `block`, in the lane of
    /// `participant` (`TaskContext::participant`): what a task of the system writes in.
    /// `Busy` when the lane is borrowed elsewhere, the round is not begun, or the block is
    /// claimed this round by another participant or not just before on this lane;
    /// `NoSuchRow` for a block out of the plan of the round. On a refusal `f` is not called
    /// and nothing is left in the lane.
    pub fn write_deferred(
        &self,
        writer: WriterId,
        participant: u32,
        block: u32,
        f: &mut dyn FnMut(&mut DeferredWriter<'_>),
    ) -> Result<(), EcsError> {
        self.cells.write_deferred(writer, participant, block, f)
    }
}

impl World {
    /// `StorageShare::begin_writes`, from the world (a system run alone, a test).
    pub fn begin_writes(&mut self, writer: WriterId, blocks: u32) -> Result<(), EcsError> {
        self.cells.begin_writes(writer, blocks)
    }

    /// `StorageShare::write_deferred`, from the world (a system run alone, a test).
    pub fn write_deferred(
        &mut self,
        writer: WriterId,
        participant: u32,
        block: u32,
        f: &mut dyn FnMut(&mut DeferredWriter<'_>),
    ) -> Result<(), EcsError> {
        self.cells.write_deferred(writer, participant, block, f)
    }
}
