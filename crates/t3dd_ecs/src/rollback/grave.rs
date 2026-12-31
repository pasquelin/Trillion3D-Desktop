//! The graveyard (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75 points 4, 5 and 14): when the window
//! is open, every store, of columns or keyed, has a sink of removed rows (its graveyard, owned by
//! the slot of the sink of the store, `SlotSink::Grave`, never shared) that keeps
//! each value an entity leaves the world with, whatever the path, in the order it left, and holds
//! the index of a destroyed entity, so that the entity can come back with its handle. Each value
//! is kept typed (`grave_for::<T>`, made for every type with its declaration), moved and never
//! copied by the reflection; the going back takes it back into the world by the detached column
//! of the type (`Change::push_detached`) or the keyed store (`insert_detached`).
//!
//! A value is kept *open* until the photo of its step closes it under the label of the step
//! (`settle`); the going back takes the values of a label from the newest; the floor drops the
//! older ones. The room is kept from one step to the next.

use core::any::Any;
use std::collections::VecDeque;

use atomic_refcell::{AtomicRef, AtomicRefMut};
use t3dd_reflect::Reflected;

use crate::deferred::{IndexFate, RemovedRowSink};
use crate::entity::EntityHandle;
use crate::entity::keyed::KeyedColumn;
use crate::entity::world::{WorldCells, index_of};
use crate::registry::decl::{BundleValue, GroupOf};
use crate::registry::detached::{DetachedColumn, DetachedVec, detached_moved_for};
use crate::registry::error::EcsError;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{Change, Row, SinkSlot, SlotSink};

/// Fixed (format): the label of a value not yet closed by the photo of its step.
pub(crate) const OPEN: u64 = u64::MAX;

/// The values one type kept by the graveyard, behind a trait: the sink of removed rows of its
/// store (`take_row` keeps the row, `on_destroy` holds the index).
pub(crate) trait GraveRows: RemovedRowSink {
    /// Keeps the row `at` of `from` (a detached column of the type), the value `entity` leaves
    /// with, open; `from` keeps its other rows.
    fn take(
        &mut self,
        entity: EntityHandle,
        from: &mut dyn DetachedColumn,
        at: u32,
    ) -> Result<(), EcsError>;
    /// The switch the row of the newest open value of `entity` had (`RemovedRowSink::
    /// take_switch`), kept with it.
    fn note_switch(&mut self, entity: EntityHandle, on: bool);
    /// The switch kept with the value at `at`, if its type has one.
    fn switch_at(&self, at: usize) -> Option<bool>;
    /// The values kept under `label` and not given back yet, read from `passed` values from the
    /// newest on: the values walked are added to `passed`, so that a count of the older labels,
    /// asked next, starts where this one stopped (each value is read once by a walk of the
    /// labels from the newest).
    fn count_label(&self, label: u64, passed: &mut usize) -> u32;
    /// Closes the open values under `label`.
    fn settle(&mut self, label: u64);
    /// Judges the values taken since the last judgement: one of an entity whose index `drop`
    /// says (an entity the going back does not follow in the change judged) goes.
    fn judge(&mut self, drop: &dyn Fn(usize) -> bool);
    /// The bytes the values kept and their room hold, each less what was said at the last
    /// call (wrapping): what the counters of the world add.
    fn account(&mut self) -> (u64, u64);
    /// The place of the newest value of `entity` kept under `label` and not given back yet: the
    /// newest value not given back first, so that values given back from the newest are each
    /// found at once.
    fn find(&self, entity: EntityHandle, label: u64) -> Option<usize>;
    /// Moves the value at `at` into the row `row` of the column of `key` in `archetype`, through
    /// `change`.
    fn push_into(
        &mut self,
        at: usize,
        change: &mut Change<'_>,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(), EcsError>;
    /// Moves the value at `at` into the keyed store `store`, to `entity`.
    fn give_keyed(
        &mut self,
        at: usize,
        entity: EntityHandle,
        store: &mut dyn KeyedColumn,
    ) -> Result<(), EcsError>;
    /// The group value of the value at `at`, for a group key.
    fn group(&self, at: usize, group_of: GroupOf) -> Option<u128>;
    /// Calls `f` with the value at `at`, moved out (`BundleValue::Moved`).
    fn give_value(
        &mut self,
        at: usize,
        f: &mut dyn FnMut(BundleValue<'_>) -> Result<(), EcsError>,
    ) -> Result<(), EcsError>;
    /// Drops the values of `label`, the newest ones, given back or not.
    fn pop_label(&mut self, label: u64);
    /// Drops the values of the labels at or under `floor`.
    fn drop_through(&mut self, floor: u64);
}

/// The graveyard of `T`, made for every type with its declaration.
pub(crate) fn grave_for<T: Reflected>() -> Box<dyn GraveRows> {
    Box::new(TypedGrave::<T> {
        kept: VecDeque::new(),
        top: 0,
        judged: 0,
        live: 0,
        said: (0, 0),
        scratch: detached_moved_for::<T>(),
    })
}

/// One value kept: the entity, the label of its step, the value (none once given back), and
/// the switch of its row for a type that has one.
struct Kept<T> {
    entity: EntityHandle,
    label: u64,
    value: Option<T>,
    switch: Option<bool>,
}

/// The graveyard of `T`.
struct TypedGrave<T> {
    kept: VecDeque<Kept<T>>,
    /// Every value at or past this place is given back (or dropped): `find` starts below it.
    top: usize,
    /// The values before this place are judged (`judge`).
    judged: usize,
    /// The values kept and not given back nor dropped.
    live: usize,
    /// The bytes said at the last `account`: the values kept, their room.
    said: (u64, u64),
    /// The column of one row of `T` a value goes back through.
    scratch: Box<dyn DetachedColumn>,
}

impl<T: Reflected> TypedGrave<T> {
    /// The value at `at`, taken out.
    fn take_at(&mut self, at: usize) -> Result<T, EcsError> {
        let value = self
            .kept
            .get_mut(at)
            .and_then(|kept| kept.value.take())
            .ok_or(EcsError::NoComponent)?;
        self.live = self.live.saturating_sub(1);
        // The values given back at the top leave it.
        while self.top > 0
            && self
                .kept
                .get(self.top - 1)
                .is_some_and(|kept| kept.value.is_none())
        {
            self.top -= 1;
        }
        Ok(value)
    }

    /// Hands the value at `at`, taken out into the column of one row, to `give`; the column
    /// emptied after, whatever the outcome.
    fn give_through_scratch(
        &mut self,
        at: usize,
        give: impl FnOnce(&mut dyn DetachedColumn) -> Result<(), EcsError>,
    ) -> Result<(), EcsError> {
        let value = self.take_at(at)?;
        self.scratch.clear();
        DetachedVec::<T>::of(&mut *self.scratch)?.push_row(value)?;
        let given = give(&mut *self.scratch);
        self.scratch.clear();
        given
    }
}

impl<T: Reflected> GraveRows for TypedGrave<T> {
    fn take(
        &mut self,
        entity: EntityHandle,
        from: &mut dyn DetachedColumn,
        at: u32,
    ) -> Result<(), EcsError> {
        let value = DetachedVec::<T>::of(from)?.take_row(at)?;
        self.kept.push_back(Kept {
            entity,
            label: OPEN,
            value: Some(value),
            switch: None,
        });
        self.top = self.kept.len();
        self.live = self.live.saturating_add(1);
        Ok(())
    }

    fn note_switch(&mut self, entity: EntityHandle, on: bool) {
        if let Some(kept) = self.kept.back_mut()
            && kept.label == OPEN
            && kept.entity == entity
        {
            kept.switch = Some(on);
        }
    }

    fn switch_at(&self, at: usize) -> Option<bool> {
        self.kept.get(at)?.switch
    }

    fn count_label(&self, label: u64, passed: &mut usize) -> u32 {
        let mut count = 0_u32;
        let start = self.kept.len().saturating_sub(*passed);
        for kept in self.kept.range(..start).rev() {
            // `OPEN` is above every label: the open values are skipped too.
            if kept.label < label {
                break;
            }
            *passed += 1;
            if kept.label == label && kept.value.is_some() {
                count = count.saturating_add(1);
            }
        }
        count
    }

    fn settle(&mut self, label: u64) {
        // The open values, the newest ones: those dropped by a judgement leave for good, the
        // others close under `label`, in their order.
        let open = self
            .kept
            .iter()
            .rev()
            .take_while(|kept| kept.label == OPEN)
            .count();
        let start = self.kept.len() - open;
        let mut to = start;
        for from in start..self.kept.len() {
            if self.kept.get(from).is_some_and(|kept| kept.value.is_some()) {
                self.kept.swap(to, from);
                if let Some(kept) = self.kept.get_mut(to) {
                    kept.label = label;
                }
                to += 1;
            }
        }
        self.kept.truncate(to);
        self.judged = self.kept.len();
        self.top = self.kept.len();
    }

    fn judge(&mut self, drop: &dyn Fn(usize) -> bool) {
        let from = self.judged.min(self.kept.len());
        for kept in self.kept.range_mut(from..) {
            if kept.value.is_some() && drop(index_of(kept.entity)) {
                kept.value = None;
                self.live = self.live.saturating_sub(1);
            }
        }
        self.judged = self.kept.len();
    }

    fn account(&mut self) -> (u64, u64) {
        let now = (
            bytes_of::<Kept<T>>(self.live),
            bytes_of::<Kept<T>>(self.kept.capacity()),
        );
        let said = core::mem::replace(&mut self.said, now);
        (now.0.wrapping_sub(said.0), now.1.wrapping_sub(said.1))
    }

    fn find(&self, entity: EntityHandle, label: u64) -> Option<usize> {
        let mut at = self.top.min(self.kept.len());
        for kept in self.kept.range(..at).rev() {
            at -= 1;
            if kept.label != label && kept.label != OPEN {
                if kept.label < label {
                    return None;
                }
                continue;
            }
            if kept.label == label && kept.entity == entity && kept.value.is_some() {
                return Some(at);
            }
        }
        None
    }

    fn push_into(
        &mut self,
        at: usize,
        change: &mut Change<'_>,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(), EcsError> {
        self.give_through_scratch(at, |scratch| {
            change.push_detached(key, archetype, row, scratch, 0)
        })
    }

    fn give_keyed(
        &mut self,
        at: usize,
        entity: EntityHandle,
        store: &mut dyn KeyedColumn,
    ) -> Result<(), EcsError> {
        self.give_through_scratch(at, |scratch| {
            store.insert_detached(entity, scratch, 0).map(|_| ())
        })
    }

    fn group(&self, at: usize, group_of: GroupOf) -> Option<u128> {
        let value = self.kept.get(at)?.value.as_ref()?;
        group_of(value as &dyn Any)
    }

    fn give_value(
        &mut self,
        at: usize,
        f: &mut dyn FnMut(BundleValue<'_>) -> Result<(), EcsError>,
    ) -> Result<(), EcsError> {
        let mut value = Some(self.take_at(at)?);
        f(BundleValue::Moved(&mut value))
    }

    fn pop_label(&mut self, label: u64) {
        while self.kept.back().is_some_and(|kept| kept.label == label) {
            if self
                .kept
                .pop_back()
                .is_some_and(|kept| kept.value.is_some())
            {
                self.live = self.live.saturating_sub(1);
            }
        }
        self.top = self.top.min(self.kept.len());
        self.judged = self.judged.min(self.kept.len());
    }

    fn drop_through(&mut self, floor: u64) {
        while self
            .kept
            .front()
            .is_some_and(|kept| kept.label != OPEN && kept.label <= floor)
        {
            if self
                .kept
                .pop_front()
                .is_some_and(|kept| kept.value.is_some())
            {
                self.live = self.live.saturating_sub(1);
            }
            self.top = self.top.saturating_sub(1);
            self.judged = self.judged.saturating_sub(1);
        }
    }
}

/// The bytes of `count` values of `K`.
fn bytes_of<K>(count: usize) -> u64 {
    u64::try_from(count.saturating_mul(size_of::<K>())).unwrap_or(u64::MAX)
}

impl<T: Reflected> RemovedRowSink for TypedGrave<T> {
    fn take_row(&mut self, entity: EntityHandle, row: &mut dyn DetachedColumn, at: u32) {
        // A row of another type only by a defect: the value is lost, the going back then
        // finds no value and refuses to bring the entity back, never a wrong one.
        let _kept = self.take(entity, row, at);
    }

    fn take_switch(&mut self, entity: EntityHandle, on: bool) {
        self.note_switch(entity, on);
    }

    fn on_destroy(&mut self, _entity: EntityHandle) -> IndexFate {
        IndexFate::Hold
    }
}

impl WorldCells {
    /// The graveyard of the store of `key`, to read: none for a store without one, or whose
    /// slot is borrowed elsewhere.
    pub(crate) fn grave(
        &self,
        key: ComponentKey,
    ) -> Option<AtomicRef<'_, dyn GraveRows + 'static>> {
        let slot = self.deferred.sinks.get(key.index())?.try_borrow().ok()?;
        AtomicRef::filter_map(slot, |slot| slot.as_ref()?.sink.grave())
    }

    /// The graveyard of the store of `key`, to change: none for a store without one; `Busy`
    /// when its slot is borrowed elsewhere.
    pub(crate) fn grave_mut(
        &self,
        key: ComponentKey,
    ) -> Result<Option<AtomicRefMut<'_, dyn GraveRows + 'static>>, EcsError> {
        let Some(cell) = self.deferred.sinks.get(key.index()) else {
            return Ok(None);
        };
        let slot = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        Ok(AtomicRefMut::filter_map(slot, |slot| {
            slot.as_mut()?.sink.grave_mut()
        }))
    }

    /// Takes the slot of the graveyard of `key` out of its cell, for a going back that changes
    /// the world while it reads it; `put_grave` puts it back. None for a store without one.
    /// Called only while a going back runs, when no change hands a row to a sink (`World::
    /// rollback_to` turns the sinks off for it).
    pub(crate) fn take_grave(
        &self,
        key: ComponentKey,
        any_sink: bool,
    ) -> Result<Option<SinkSlot>, EcsError> {
        debug_assert!(
            !any_sink,
            "a graveyard taken out while a change may need it"
        );
        let Some(cell) = self.deferred.sinks.get(key.index()) else {
            return Ok(None);
        };
        let mut slot = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        if !slot
            .as_ref()
            .is_some_and(|slot| matches!(slot.sink, SlotSink::Grave(_)))
        {
            return Ok(None);
        }
        Ok(slot.take())
    }

    /// Puts the slot `slot` of `key` back in its cell.
    pub(crate) fn put_grave(&self, key: ComponentKey, slot: SinkSlot) -> Result<(), EcsError> {
        let cell = self
            .deferred
            .sinks
            .get(key.index())
            .ok_or(EcsError::UnknownType)?;
        *cell.try_borrow_mut().map_err(|_| EcsError::Busy)? = Some(slot);
        Ok(())
    }
}
