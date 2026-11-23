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
use crate::registry::detached::made_from_reflected;
use crate::registry::error::EcsError;

/// What the world calls on a keyed store, without knowing its type.
pub(crate) trait KeyedColumn: Any + Send + Sync {
    /// Whether `source` holds a value the store accepts.
    fn accepts(&self, source: &BundleValue<'_>) -> Result<(), EcsError>;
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
    })
}

impl<T: Reflected> KeyedStore<T> {
    /// The rank in the dense array of the value of `entity`.
    fn rank(&self, entity: EntityHandle) -> Option<usize> {
        let rank = rank_of_entry(self.index.get(entity.raw().index()))?;
        (self.dense.get(rank)?.0 == entity).then_some(rank)
    }

    /// The value of `source` as a `T`.
    fn value_of(source: BundleValue<'_>) -> Result<T, EcsError> {
        match source {
            BundleValue::Moved(any) => any
                .downcast_mut::<Option<T>>()
                .and_then(Option::take)
                .ok_or(EcsError::WrongType),
            BundleValue::Reflected(value) => made_from_reflected::<T>(value),
        }
    }
}

impl<T: Reflected> KeyedColumn for KeyedStore<T> {
    fn accepts(&self, source: &BundleValue<'_>) -> Result<(), EcsError> {
        match source {
            BundleValue::Moved(any) => match any.downcast_ref::<Option<T>>() {
                Some(Some(_)) => Ok(()),
                _ => Err(EcsError::WrongType),
            },
            BundleValue::Reflected(value) => made_from_reflected::<T>(*value).map(drop),
        }
    }

    fn insert(&mut self, entity: EntityHandle, source: BundleValue<'_>) -> Result<bool, EcsError> {
        let value = Self::value_of(source)?;
        if let Some(rank) = self.rank(entity) {
            if let Some(slot) = self.dense.get_mut(rank) {
                slot.1 = value;
            }
            return Ok(true);
        }
        let entry = entry_of_rank(self.dense.len()).ok_or(EcsError::Full)?;
        self.index.set(entity.raw().index(), entry);
        self.dense.push((entity, value));
        Ok(false)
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
