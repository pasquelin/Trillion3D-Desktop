//! The store keyed by entity (docs/design/ecs.md §3.5, Q-11): a component declared `keyed` is
//! not part of the archetype. Its store is a sparse set: a dense array of `(entity, value)`,
//! and a table of index pages indexed by the index of the entity, one memory page of the
//! machine each, made at the first entity of the page. Adding or removing costs O(1) and moves
//! no entity; walking is linear on the dense array.

use core::any::Any;

use t3dd_alloc::MemoryAccount;
use t3dd_reflect::{Reflect, Reflected};

use crate::entity::EntityHandle;
use crate::entity::pages::{PageTable, entry_of_rank, rank_of_entry};
use crate::registry::decl::BundleValue;
use crate::registry::detached::{DetachedColumn, DetachedVec, value_from_source};
use crate::registry::error::EcsError;

/// What the world calls on a keyed store, without knowing its type.
pub(crate) trait KeyedColumn: Any + Send + Sync {
    /// Takes the value of `source`, converted and its bounds checked once, and keeps it for
    /// the change being made; a value staged before is dropped.
    fn stage(&mut self, source: BundleValue<'_>) -> Result<(), EcsError>;
    /// Drops the value staged, if any.
    fn unstage(&mut self);
    /// Gives `entity` the value staged; returns whether it replaced one.
    fn insert_staged(&mut self, entity: EntityHandle) -> Result<bool, EcsError>;
    /// Gives `entity` the value of `source`; returns whether it replaced one.
    fn insert(&mut self, entity: EntityHandle, source: BundleValue<'_>) -> Result<bool, EcsError>;
    /// Removes the value of `entity`; returns whether it had one.
    fn remove(&mut self, entity: EntityHandle) -> bool;
    /// The value of `entity`.
    fn value(&self, entity: EntityHandle) -> Option<&dyn Reflect>;
    /// The value of `entity`, to write.
    fn value_mut(&mut self, entity: EntityHandle) -> Option<&mut dyn Reflect>;
    /// The count of values.
    fn len(&self) -> usize;
    /// Gives `entity` the row `source` of the detached column `from` (of `T`), the last row
    /// of `from` taking its place there; returns whether it replaced one.
    fn insert_detached(
        &mut self,
        entity: EntityHandle,
        from: &mut dyn DetachedColumn,
        source: u32,
    ) -> Result<bool, EcsError>;
    /// Takes the value of `entity` out into the detached column `out` (of `T`), last; returns
    /// whether it had one.
    fn take_into(
        &mut self,
        entity: EntityHandle,
        out: &mut dyn DetachedColumn,
    ) -> Result<bool, EcsError>;
    /// Gives back the index pages left empty and the spare room of the dense array; returns
    /// the bytes given back.
    fn trim(&mut self) -> u64;
    /// The bytes the store holds.
    fn bytes(&self) -> u64;
}

/// The keyed store of `T`.
struct KeyedStore<T> {
    dense: Vec<(EntityHandle, T)>,
    index: PageTable,
    /// The value of a creation being made, kept until every value of it is accepted.
    staged: Option<T>,
}

/// An empty keyed store of `T`, whose index pages are `page_bytes` long, counted in
/// `account`.
pub(crate) fn keyed_column_for<T: Reflected>(
    page_bytes: u32,
    account: MemoryAccount,
) -> Box<dyn KeyedColumn> {
    Box::new(KeyedStore::<T> {
        dense: Vec::new(),
        index: PageTable::new(page_bytes, account),
        staged: None,
    })
}

impl<T: Reflected> KeyedStore<T> {
    /// The rank in the dense array of the value of `entity`.
    fn rank(&self, entity: EntityHandle) -> Option<usize> {
        let rank = rank_of_entry(self.index.get(entity.raw().index()))?;
        (self.dense.get(rank)?.0 == entity).then_some(rank)
    }

    /// Gives `entity` the value `value`; returns whether it replaced one.
    fn put(&mut self, entity: EntityHandle, value: T) -> Result<bool, EcsError> {
        if let Some(rank) = self.rank(entity) {
            if let Some(slot) = self.dense.get_mut(rank) {
                slot.1 = value;
            }
            return Ok(true);
        }
        let entry = entry_of_rank(self.dense.len()).ok_or(EcsError::ColumnFull)?;
        self.index.set(entity.raw().index(), entry);
        self.dense.push((entity, value));
        Ok(false)
    }
}

impl<T: Reflected> KeyedColumn for KeyedStore<T> {
    fn stage(&mut self, source: BundleValue<'_>) -> Result<(), EcsError> {
        // A value left waiting goes first: a refused conversion leaves nothing staged.
        self.staged = None;
        self.staged = Some(value_from_source::<T>(source)?);
        Ok(())
    }

    fn unstage(&mut self) {
        self.staged = None;
    }

    fn insert_staged(&mut self, entity: EntityHandle) -> Result<bool, EcsError> {
        let value = self.staged.take().ok_or(EcsError::NoComponent)?;
        self.put(entity, value)
    }

    fn insert(&mut self, entity: EntityHandle, source: BundleValue<'_>) -> Result<bool, EcsError> {
        let value = value_from_source::<T>(source)?;
        self.put(entity, value)
    }

    fn remove(&mut self, entity: EntityHandle) -> bool {
        let Some(rank) = self.rank(entity) else {
            return false;
        };
        drop(self.dense.swap_remove(rank));
        self.index.set(entity.raw().index(), 0);
        if let (Some(&(moved, _)), Some(entry)) = (self.dense.get(rank), entry_of_rank(rank)) {
            self.index.set(moved.raw().index(), entry);
        }
        true
    }

    fn take_into(
        &mut self,
        entity: EntityHandle,
        out: &mut dyn DetachedColumn,
    ) -> Result<bool, EcsError> {
        let out = (out as &mut dyn Any)
            .downcast_mut::<DetachedVec<T>>()
            .ok_or(EcsError::WrongType)?;
        let Some(rank) = self.rank(entity) else {
            return Ok(false);
        };
        let (_, value) = self.dense.swap_remove(rank);
        self.index.set(entity.raw().index(), 0);
        if let (Some(&(moved, _)), Some(entry)) = (self.dense.get(rank), entry_of_rank(rank)) {
            self.index.set(moved.raw().index(), entry);
        }
        out.push_row(value)?;
        Ok(true)
    }

    fn value(&self, entity: EntityHandle) -> Option<&dyn Reflect> {
        let rank = self.rank(entity)?;
        self.dense.get(rank).map(|(_, value)| value as &dyn Reflect)
    }

    fn value_mut(&mut self, entity: EntityHandle) -> Option<&mut dyn Reflect> {
        let rank = self.rank(entity)?;
        self.dense
            .get_mut(rank)
            .map(|(_, value)| value as &mut dyn Reflect)
    }

    fn len(&self) -> usize {
        self.dense.len()
    }

    fn insert_detached(
        &mut self,
        entity: EntityHandle,
        from: &mut dyn DetachedColumn,
        source: u32,
    ) -> Result<bool, EcsError> {
        let from = (from as &mut dyn Any)
            .downcast_mut::<DetachedVec<T>>()
            .ok_or(EcsError::WrongType)?;
        let value = from.take_row(source)?;
        self.put(entity, value)
    }

    fn trim(&mut self) -> u64 {
        let spare = self.dense.capacity() - self.dense.len();
        self.dense.shrink_to_fit();
        let spare_bytes = spare.saturating_mul(size_of::<(EntityHandle, T)>());
        self.index
            .trim()
            .saturating_add(u64::try_from(spare_bytes).unwrap_or(u64::MAX))
    }

    fn bytes(&self) -> u64 {
        let dense = self
            .dense
            .capacity()
            .saturating_mul(size_of::<(EntityHandle, T)>());
        u64::try_from(dense)
            .unwrap_or(u64::MAX)
            .saturating_add(self.index.bytes())
    }
}
