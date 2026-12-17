//! The graveyard (docs/design/ecs.md §3.17.2, amendment 75 points 4, 5 and 14): when the window
//! is open, every store, of columns or keyed, has a sink of removed rows (`GraveSink`) that keeps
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
use std::sync::Arc;

use atomic_refcell::AtomicRefCell;
use t3dd_reflect::Reflected;

use crate::deferred::{IndexFate, RemovedRowSink};
use crate::entity::EntityHandle;
use crate::entity::keyed::KeyedColumn;
use crate::registry::decl::{BundleValue, GroupOf};
use crate::registry::detached::{DetachedColumn, DetachedVec, detached_moved_for};
use crate::registry::error::EcsError;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{Change, Row};

/// Fixed (format): the label of a value not yet closed by the photo of its step.
pub(crate) const OPEN: u64 = u64::MAX;

/// The values one type kept by the graveyard, behind a trait.
pub(crate) trait GraveRows: Send + Sync {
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
    /// Drops the open values of `entity`: an entity the going back does not follow.
    fn drop_open(&mut self, entity: EntityHandle);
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
    /// The bytes the values kept hold, by their count.
    fn kept_bytes(&self) -> u64;
    /// The bytes their room holds.
    fn room_bytes(&self) -> u64;
}

/// The graveyard of `T`, made for every type with its declaration.
pub(crate) fn grave_for<T: Reflected>() -> Box<dyn GraveRows> {
    Box::new(TypedGrave::<T> {
        kept: VecDeque::new(),
        top: 0,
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
        for kept in self.kept.iter_mut().rev() {
            if kept.label != OPEN {
                break;
            }
            kept.label = label;
        }
    }

    fn drop_open(&mut self, entity: EntityHandle) {
        for kept in self.kept.iter_mut().rev() {
            if kept.label != OPEN {
                break;
            }
            if kept.entity == entity {
                kept.value = None;
            }
        }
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
            self.kept.pop_back();
        }
        self.top = self.top.min(self.kept.len());
    }

    fn drop_through(&mut self, floor: u64) {
        while self
            .kept
            .front()
            .is_some_and(|kept| kept.label != OPEN && kept.label <= floor)
        {
            self.kept.pop_front();
            self.top = self.top.saturating_sub(1);
        }
    }

    fn kept_bytes(&self) -> u64 {
        u64::try_from(self.kept.len().saturating_mul(size_of::<Kept<T>>())).unwrap_or(u64::MAX)
    }

    fn room_bytes(&self) -> u64 {
        u64::try_from(self.kept.capacity().saturating_mul(size_of::<Kept<T>>())).unwrap_or(u64::MAX)
    }
}

/// The graveyard of one store, shared by the rollback and the sink the store hands its rows to:
/// the sink writes it in the node of its store, the rollback reads it at its exclusive nodes,
/// never both at once. Not a datum of the game: a list of the engine, behind an `Arc` so that
/// the sink, boxed in the cells of the world, and the state of the rollback reach the same.
pub(crate) type GraveCell = Arc<AtomicRefCell<Box<dyn GraveRows>>>;

/// The sink of removed rows of one store that keeps them in its graveyard, and holds the index
/// of every entity destroyed: the rollback gives back those it does not follow, and those whose
/// step passed under the floor.
pub(crate) struct GraveSink {
    pub(crate) grave: GraveCell,
}

impl RemovedRowSink for GraveSink {
    fn take_row(&mut self, entity: EntityHandle, row: &mut dyn DetachedColumn, at: u32) {
        // Borrowed elsewhere only by a defect of order: the value is lost, the going back then
        // finds no value and refuses to bring the entity back, never a wrong one.
        if let Ok(mut grave) = self.grave.try_borrow_mut() {
            let _kept = grave.take(entity, row, at);
        }
    }

    fn take_switch(&mut self, entity: EntityHandle, on: bool) {
        if let Ok(mut grave) = self.grave.try_borrow_mut() {
            grave.note_switch(entity, on);
        }
    }

    fn on_destroy(&mut self, _entity: EntityHandle) -> IndexFate {
        IndexFate::Hold
    }
}
