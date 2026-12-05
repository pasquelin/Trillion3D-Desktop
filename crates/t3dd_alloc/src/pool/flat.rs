//! The flat pool: one array, its capacity fixed at creation; a handle's index is its slot.

use t3dd_base::RawHandle;

use super::PoolLimits;
use super::slot::{NO_SLOT, Slot, free_run};
use crate::account::MemoryAccount;

/// The storage of a flat pool.
pub(super) struct FlatStore<T> {
    slots: Box<[Slot<T>]>,
    free_head: u32,
    retired: u64,
}

impl<T> FlatStore<T> {
    /// The array, made now: `initial_blocks × slots_per_block` slots, which the limits keep
    /// under the end mark of the free list.
    pub(super) fn new(limits: &PoolLimits, account: MemoryAccount) -> Self {
        let count = u64::from(limits.initial_blocks) * u64::from(limits.slots_per_block);
        let slots = free_run(u32::try_from(count).unwrap_or(NO_SLOT));
        account.block_taken(slots.len().saturating_mul(size_of::<Slot<T>>()));
        Self {
            slots,
            free_head: 0,
            retired: 0,
        }
    }

    #[inline]
    pub(super) fn insert(&mut self, value: T) -> Result<RawHandle, T> {
        let index = self.free_head;
        let Some(slot) = usize::try_from(index)
            .ok()
            .and_then(|at| self.slots.get_mut(at))
        else {
            return Err(value);
        };
        let (generation, next) = slot.occupy(value)?;
        self.free_head = next;
        Ok(RawHandle::new(index, generation))
    }

    #[inline]
    fn slot(&self, handle: RawHandle) -> Option<&Slot<T>> {
        self.slots.get(usize::try_from(handle.index()).ok()?)
    }

    #[inline]
    pub(super) fn get(&self, handle: RawHandle) -> Option<&T> {
        self.slot(handle)?.get(handle.generation())
    }

    #[inline]
    pub(super) fn get_mut(&mut self, handle: RawHandle) -> Option<&mut T> {
        self.slots
            .get_mut(usize::try_from(handle.index()).ok()?)?
            .get_mut(handle.generation())
    }

    #[inline]
    pub(super) fn remove(&mut self, handle: RawHandle) -> Option<T> {
        let slot = self.slots.get_mut(usize::try_from(handle.index()).ok()?)?;
        let (value, reusable) = slot.vacate(handle.generation(), self.free_head)?;
        if reusable {
            self.free_head = handle.index();
        } else {
            self.retired += 1;
        }
        Some(value)
    }

    pub(super) fn capacity_slots(&self) -> u64 {
        u64::try_from(self.slots.len()).unwrap_or(u64::MAX)
    }

    pub(super) fn retired_slots(&self) -> u64 {
        self.retired
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)> {
        self.slots.iter().enumerate().filter_map(|(at, slot)| {
            let (generation, value) = slot.occupant()?;
            Some((RawHandle::new(u32::try_from(at).ok()?, generation), value))
        })
    }

    pub(super) fn give_back_all(&self, account: MemoryAccount) {
        account.block_given_back(self.slots.len().saturating_mul(size_of::<Slot<T>>()));
    }

    /// Brings the occupant of `handle` to the last generation and returns its new handle,
    /// for the test of retired slots: two billion insertions would take too long.
    #[cfg(test)]
    pub(super) fn spend_generation_for_test(&mut self, handle: RawHandle) -> Option<RawHandle> {
        let last = core::num::NonZeroU32::new(u32::MAX)?;
        let slot = self.slots.get_mut(usize::try_from(handle.index()).ok()?)?;
        let Slot::Occupied { generation, .. } = slot else {
            return None;
        };
        *generation = last;
        Some(RawHandle::new(handle.index(), last))
    }
}
