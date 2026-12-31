//! The replay of the changes of structure of one store (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8, the nodes
//! "stores"): the node of plan has already decided every row of every archetype; it leaves,
//! for each store of columns, the list of what its columns do, in order. A node of store takes
//! its store in exclusive mode, without waiting, and replays its list: a chunk made, a row
//! moved from one column to another or dropped (the last row of its group taking its place), a
//! value recorded pushed or assigned, a reference to an entity written in a field. Every store
//! replays the same moves for an archetype, so the rows stay aligned.

use core::any::Any;

use t3dd_base::FieldPath;
use t3dd_reflect::{Reflect, resolve_mut};

use crate::deferred::hooks::RemovedRowSink;
use crate::deferred::values::swap_entity;
use crate::entity::EntityHandle;
use crate::registry::detached::DetachedColumn;
use crate::registry::error::EcsError;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::column::ErasedColumns;
use crate::storage::{Change, Row, Stores, held_store};

/// Where a value recorded by a deferred writer is: its writer, its lane (the participant that
/// wrote it) and its rank in the queue of its type in that lane. A creation batch names its
/// own rows the same way: the section, its column, its row.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct ValueAt {
    /// The writer, or the section of a batch.
    pub(crate) writer: u32,
    /// The lane of the writer.
    pub(crate) lane: u32,
    /// The rank in the queue.
    pub(crate) index: u32,
}

/// One step of the replay of one store.
#[derive(Clone, Copy, Debug)]
pub(crate) enum StoreOp {
    /// The chunk `slot` of the column of `archetype` is made, or refilled, with the room of a
    /// whole chunk: a row of the archetype took a new slot.
    Ensure {
        /// The archetype.
        archetype: ArchetypeId,
        /// The slot.
        slot: u32,
    },
    /// The row `hole` of `from` leaves, the row `last` of its group taking its place; its value
    /// goes to `to` (the next row of its chunk) when given, otherwise it is dropped (handed to
    /// the sink of removed rows first, if the store has one).
    Take {
        /// The archetype the row leaves.
        from: ArchetypeId,
        /// The row that leaves.
        hole: Row,
        /// The last row of its group.
        last: Row,
        /// Where its value goes.
        to: Option<(ArchetypeId, Row)>,
        /// The entity of the row that leaves.
        entity: EntityHandle,
    },
    /// The value recorded at `value` is pushed at `row`, the next row of its chunk.
    Push {
        /// The archetype.
        archetype: ArchetypeId,
        /// The row.
        row: Row,
        /// The value.
        value: ValueAt,
    },
    /// A copy of the value recorded at `value` is pushed at `row`.
    PushCopy {
        /// The archetype.
        archetype: ArchetypeId,
        /// The row.
        row: Row,
        /// The model.
        value: ValueAt,
    },
    /// The value at `row` is replaced by the value recorded at `value`.
    Assign {
        /// The archetype.
        archetype: ArchetypeId,
        /// The row.
        row: Row,
        /// The value.
        value: ValueAt,
    },
    /// A copy of the value recorded at `value` replaces the value at `row`.
    AssignCopy {
        /// The archetype.
        archetype: ArchetypeId,
        /// The row.
        row: Row,
        /// The model.
        value: ValueAt,
    },
    /// The field at the path recorded at `path` of the value at `row` takes the entity
    /// `handle`.
    SetRef {
        /// The archetype.
        archetype: ArchetypeId,
        /// The row.
        row: Row,
        /// The path, in the lane of its writer.
        path: ValueAt,
        /// The entity.
        handle: EntityHandle,
    },
    /// The column of `archetype` is emptied at once: the whole archetype destroyed.
    Clear {
        /// The archetype.
        archetype: ArchetypeId,
    },
    /// The columns of `a` and `b` swap: a marker added to or removed from a whole archetype
    /// whose archetype of arrival was empty.
    Swap {
        /// One archetype.
        a: ArchetypeId,
        /// The other.
        b: ArchetypeId,
    },
}

/// Where a store being replayed finds what its steps name: the values recorded (their pending
/// entities replaced), the paths of the fields, and the sink of its removed rows.
pub(crate) trait ReplaySource {
    /// The value recorded at `at` for the type `key`: an `Option<T>` the store takes.
    fn value(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn Any, EcsError>;
    /// A copy of the value recorded at `at`: an `Option<T>` the store takes. `NotCopyable`
    /// unless the type copies.
    fn copy(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn Any, EcsError>;
    /// The path recorded at `at`.
    fn path(&self, at: ValueAt) -> Result<FieldPath, EcsError>;
    /// The sink of the removed rows of the store, and the detached column it reads them in;
    /// `Busy` when its cell is borrowed elsewhere, so that a row is never dropped past it.
    fn sink(&mut self) -> Result<Option<SinkParts<'_>>, EcsError>;
}

/// A sink of removed rows and the detached column it reads one row in.
pub(crate) type SinkParts<'a> = (&'a mut dyn RemovedRowSink, &'a mut dyn DetachedColumn);

impl Stores {
    /// Replays `ops` on the store of `key`, taken in exclusive mode without waiting (`Busy`
    /// otherwise), its rows changed at `version`: a node of store of an application.
    /// `done` counts the steps replayed: a replay that fails resumes at the first step not
    /// done (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1).
    ///
    /// A reference written raises the version of the type, once; one the value has no field
    /// for now is counted in `skipped`, never raising it.
    pub(crate) fn replay(
        &self,
        key: ComponentKey,
        version: u64,
        ops: &[StoreOp],
        source: &mut dyn ReplaySource,
        done: &mut usize,
        skipped: &mut u32,
    ) -> Result<(), EcsError> {
        if ops.is_empty() {
            return Ok(());
        }
        let mut refs = RefTally::default();
        let mut store = self.store_mut(key)?;
        let mut outcome = Ok(());
        for &op in ops {
            if let Err(error) = replay_op(&mut **store, key, version, op, source, &mut refs) {
                outcome = Err(error);
                break;
            }
            *done += 1;
        }
        drop(store);
        if refs.written > 0 {
            self.raise_type_version(key, version);
        }
        *skipped = skipped.saturating_add(refs.skipped);
        outcome
    }
}

impl Change<'_> {
    /// Replays `op` at once on the store of `key`, held by the change: the stores the plan
    /// reads while it plans (the stable identities, and the authority of the entities in a
    /// world in `remote`), kept in step with the layouts.
    /// Returns what it did of the references it was to set: those left, for the plan to count
    /// refused, and those written that named another entity than the one held.
    pub(crate) fn replay_now(
        &mut self,
        key: ComponentKey,
        op: StoreOp,
        source: &mut dyn ReplaySource,
    ) -> Result<RefTally, EcsError> {
        let version = self.version;
        let store = held_store(&mut self.held, self.stores, key)?;
        let mut refs = RefTally::default();
        replay_op(store, key, version, op, source, &mut refs)?;
        if refs.written > 0 {
            self.touch(&[key]);
        }
        Ok(refs)
    }
}

/// The references a replay was to set: written, or left because the value has no such field
/// now; and those written that named another entity than the one held.
#[derive(Clone, Copy, Default)]
pub(crate) struct RefTally {
    written: u32,
    /// Left, the value without such a field now.
    pub(crate) skipped: u32,
    /// Written, naming another entity than the one held.
    pub(crate) changed: u32,
}

/// Replays `op` on `store`, the store of `key`.
fn replay_op(
    store: &mut dyn ErasedColumns,
    key: ComponentKey,
    version: u64,
    op: StoreOp,
    source: &mut dyn ReplaySource,
    refs: &mut RefTally,
) -> Result<(), EcsError> {
    match op {
        StoreOp::Ensure { archetype, slot } => store.ensure_chunk(archetype, slot),
        StoreOp::Take {
            from,
            hole,
            last,
            to,
            entity,
        } => match (to, source.sink()?) {
            (None, Some((sink, scratch))) => {
                // The switch of the row read here, where the row really is at the replay, and
                // told with it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft); a type without one has
                // none to tell.
                let switch = match store.switch(from, hole) {
                    Ok(on) => Some(on),
                    Err(EcsError::NotToggle) => None,
                    Err(error) => return Err(error),
                };
                scratch.clear();
                store.take_detached(from, hole, last, scratch)?;
                sink.take_row(entity, scratch, 0);
                if let Some(on) = switch {
                    sink.take_switch(entity, on);
                }
                scratch.clear();
            }
            _ => store.take_into(from, hole, last, to)?,
        },
        StoreOp::Push {
            archetype,
            row,
            value,
        } => {
            let value = source.value(key, value)?;
            store.push_value(archetype, row, version, value)?;
        }
        StoreOp::PushCopy {
            archetype,
            row,
            value,
        } => {
            let value = source.copy(key, value)?;
            store.push_value(archetype, row, version, value)?;
        }
        StoreOp::Assign {
            archetype,
            row,
            value,
        } => {
            let value = source.value(key, value)?;
            store.assign_value(archetype, row, version, value)?;
        }
        StoreOp::AssignCopy {
            archetype,
            row,
            value,
        } => {
            let value = source.copy(key, value)?;
            store.assign_value(archetype, row, version, value)?;
        }
        StoreOp::SetRef {
            archetype,
            row,
            path,
            handle,
        } => {
            let path = source.path(path)?;
            let value = store.value_mut(archetype, row).ok_or(EcsError::NoSuchRow)?;
            // The plan checked the path on the type; a field the value does not have now (an
            // enumeration in another variant, a list too short, an optional value empty) is
            // left, the row unchanged, and counted refused at the end of the application.
            match set_entity(value, &path, handle) {
                Some(held) => {
                    store.mark_row(archetype, row, version)?;
                    refs.written = refs.written.saturating_add(1);
                    refs.changed = refs.changed.saturating_add(u32::from(held != handle));
                }
                None => refs.skipped = refs.skipped.saturating_add(1),
            }
        }
        StoreOp::Clear { archetype } => store.clear_column(archetype),
        StoreOp::Swap { a, b } => store.swap_columns(a, b)?,
    }
    Ok(())
}

/// Writes `handle` in the field at `path` of `value`, a field of the kind `entity_ref` (the
/// plan checked the path on the type: `leads_to_entity`), an `EntityHandle` or a `RawHandle`,
/// and returns the entity it held: one walk of the path to compare and to write. `None` when
/// the value does not have that field now (an enumeration in another variant, a list too
/// short, an optional value empty): nothing is written.
pub(crate) fn set_entity(
    value: &mut dyn Reflect,
    path: &FieldPath,
    handle: EntityHandle,
) -> Option<EntityHandle> {
    swap_entity(resolve_mut(value, path).ok()?, &mut |_| handle)
}

/// A sink of removed rows and the detached column it reads them in: the slot of one store.
pub(crate) struct SinkSlot {
    /// The sink.
    pub(crate) sink: SlotSink,
    /// The column of one row it reads each row in, of the type of the store.
    pub(crate) scratch: Box<dyn DetachedColumn>,
}

/// The sink of a slot: one a host plugged, or the graveyard of the going back, owned by the
/// slot of its store alone (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
pub(crate) enum SlotSink {
    /// A sink of a host (`World::set_removed_row_sink`).
    Host(Box<dyn RemovedRowSink>),
    /// The graveyard of the store, while the window of the going back is open.
    #[cfg(feature = "rollback")]
    Grave(Box<dyn crate::rollback::grave::GraveRows>),
}

impl SinkSlot {
    /// The sink and its column, as a replay hands them.
    pub(crate) fn parts(&mut self) -> SinkParts<'_> {
        (self.sink.as_sink(), &mut *self.scratch)
    }
}

impl SlotSink {
    /// The sink, whichever it is.
    pub(crate) fn as_sink(&mut self) -> &mut dyn RemovedRowSink {
        match self {
            Self::Host(sink) => &mut **sink,
            #[cfg(feature = "rollback")]
            Self::Grave(grave) => &mut **grave,
        }
    }

    /// The graveyard, when the sink is one.
    #[cfg(feature = "rollback")]
    pub(crate) fn grave(&self) -> Option<&(dyn crate::rollback::grave::GraveRows + 'static)> {
        match self {
            Self::Grave(grave) => Some(&**grave),
            Self::Host(_) => None,
        }
    }

    /// The graveyard, when the sink is one, to change.
    #[cfg(feature = "rollback")]
    pub(crate) fn grave_mut(
        &mut self,
    ) -> Option<&mut (dyn crate::rollback::grave::GraveRows + 'static)> {
        match self {
            Self::Grave(grave) => Some(&mut **grave),
            Self::Host(_) => None,
        }
    }
}
