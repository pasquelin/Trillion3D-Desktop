//! The table of the entities: one entry of 12 bytes per index (generation, archetype, row),
//! in blocks of `ecs.entity.block_entries` entries; the table of the blocks is reserved for
//! `ecs.entity.max` when the world is made and never reallocates (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.3).
//! It is the one truth of where an entity is, for the rest of the crate.
//!
//! A destroyed index goes to a free list threaded through the entries themselves (no
//! allocation), its generation one higher; at `u32::MAX` the index is retired instead, never
//! handed out again, so that no handle becomes valid again. Indices are taken from the free
//! list, then at the end of the table, in an order that depends only on the state of the
//! table.

use core::num::NonZeroU32;

use t3dd_alloc::MemoryAccount;
use t3dd_base::RawHandle;

use crate::entity::EntityHandle;
use crate::registry::ArchetypeId;
use crate::registry::error::EcsError;
use crate::storage::Row;

/// The archetype of an entry whose index is free (in the free list) or retired.
const FREE: u32 = u32::MAX;
/// The archetype of an entry reserved in advance, its entity not created yet.
const RESERVED: u32 = u32::MAX - 1;
/// The archetype of an entry whose entity is destroyed and whose index a sink of removed rows
/// holds (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1): not live, not free, until the sink gives it back. The
/// value just under `RESERVED`.
const HELD: u32 = RESERVED - 1;
/// The end of the free list.
const NO_INDEX: u32 = u32::MAX;

/// One entry: the generation of the occupant, and where it is.
#[derive(Clone, Copy, Debug)]
struct Entry {
    generation: u32,
    archetype: u32,
    /// The row of a live entity; the next free index for a free one.
    row: u32,
}

/// Where a live entity is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Location {
    pub(crate) archetype: ArchetypeId,
    pub(crate) row: Row,
}

/// The table of the entities of a world.
#[derive(Debug)]
pub(crate) struct EntityTable {
    blocks: Vec<Box<[Entry]>>,
    block_entries: u32,
    /// Indices handed out so far (the end of the table).
    end: u32,
    max: u32,
    free_head: u32,
    live: u32,
    reserved: u32,
    /// The memory account the blocks are counted in, one block each.
    account: MemoryAccount,
}

impl EntityTable {
    /// An empty table for at most `max` entities, in blocks of `block_entries` counted in
    /// `account`.
    pub(crate) fn new(max: u32, block_entries: u32, account: MemoryAccount) -> Self {
        let block_entries = block_entries.max(1);
        let blocks = usize::try_from(max.div_ceil(block_entries)).unwrap_or(0);
        Self {
            blocks: Vec::with_capacity(blocks),
            block_entries,
            end: 0,
            max,
            free_head: NO_INDEX,
            live: 0,
            reserved: 0,
            account,
        }
    }

    /// The live entities.
    pub(crate) fn live(&self) -> u32 {
        self.live
    }

    /// The handles reserved, their entity not created yet.
    pub(crate) fn reserved(&self) -> u32 {
        self.reserved
    }

    /// The indices handed out so far: every index below is live, reserved, free or retired.
    pub(crate) fn end(&self) -> u32 {
        self.end
    }

    /// The indices its blocks hold: every index handed out is below, until the next block.
    pub(crate) fn room(&self) -> usize {
        self.blocks
            .len()
            .saturating_mul(usize::try_from(self.block_entries).unwrap_or(0))
    }

    /// The bytes of the table.
    pub(crate) fn bytes(&self) -> u64 {
        let bytes = self
            .room()
            .saturating_mul(size_of::<Entry>())
            .saturating_add(
                self.blocks
                    .capacity()
                    .saturating_mul(size_of::<Box<[Entry]>>()),
            );
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    /// Whether `count` more entities can be made before the table is full. The free indexes are
    /// counted one by one only when the end of the table alone does not hold them.
    pub(crate) fn has_room(&self, count: u32) -> bool {
        let Some(missing) = count.checked_sub(self.max.saturating_sub(self.end)) else {
            return true;
        };
        let missing = usize::try_from(missing).unwrap_or(usize::MAX);
        let mut free = self.free_head;
        // Each index of the list is free once: the walk ends with the list.
        (0..missing).all(|_| match self.entry(free) {
            Some(entry) => {
                free = entry.row;
                true
            }
            None => false,
        })
    }

    /// The block and the place of `index`.
    fn place(&self, index: u32) -> (usize, usize) {
        super::part_and_place(index, self.block_entries)
    }

    /// The entry of `index`.
    fn entry(&self, index: u32) -> Option<&Entry> {
        let (block, at) = self.place(index);
        self.blocks.get(block).and_then(|block| block.get(at))
    }

    /// The entry of `index`, to write.
    fn entry_mut(&mut self, index: u32) -> Option<&mut Entry> {
        let (block, at) = self.place(index);
        self.blocks
            .get_mut(block)
            .and_then(|block| block.get_mut(at))
    }

    /// Where the entity of `handle` is: `Stale` when it is not that entity any more (or
    /// never was), `Reserved` when it is reserved and not created yet.
    pub(crate) fn locate(&self, handle: EntityHandle) -> Result<Location, EcsError> {
        let raw = handle.raw();
        let entry = self.entry(raw.index()).ok_or(EcsError::Stale)?;
        if entry.generation != raw.generation().get() {
            return Err(EcsError::Stale);
        }
        match entry.archetype {
            FREE | HELD => Err(EcsError::Stale),
            RESERVED => Err(EcsError::Reserved),
            archetype => Ok(Location {
                archetype: ArchetypeId(archetype),
                row: Row::from_raw(entry.row),
            }),
        }
    }

    /// The live entity at `index`, if any: what a walk by index reads.
    pub(crate) fn live_at(&self, index: u32) -> Option<(EntityHandle, Location)> {
        let entry = self.entry(index)?;
        // Free, reserved or held: the three states past the archetypes.
        if entry.archetype >= HELD {
            return None;
        }
        let generation = NonZeroU32::new(entry.generation)?;
        Some((
            EntityHandle::from_raw(RawHandle::new(index, generation)),
            Location {
                archetype: ArchetypeId(entry.archetype),
                row: Row::from_raw(entry.row),
            },
        ))
    }

    /// Takes an index (the free list first, then the end of the table) and marks it
    /// reserved; returns its handle.
    pub(crate) fn reserve(&mut self) -> Result<EntityHandle, EcsError> {
        let (index, generation) = if self.free_head != NO_INDEX {
            let index = self.free_head;
            let entry = self.entry_mut(index).ok_or(EcsError::Full)?;
            let next = entry.row;
            entry.archetype = RESERVED;
            let generation = entry.generation;
            self.free_head = next;
            (index, generation)
        } else {
            if self.end >= self.max {
                return Err(EcsError::Full);
            }
            let index = self.end;
            let (block, _) = self.place(index);
            if block >= self.blocks.len() {
                let entries =
                    usize::try_from(self.block_entries).map_err(|_| EcsError::NoMemoryAccount)?;
                self.account
                    .block_taken(entries.saturating_mul(size_of::<Entry>()));
                self.blocks.push(
                    vec![
                        Entry {
                            generation: 1,
                            archetype: FREE,
                            row: NO_INDEX,
                        };
                        entries
                    ]
                    .into_boxed_slice(),
                );
            }
            let entry = self.entry_mut(index).ok_or(EcsError::Full)?;
            entry.archetype = RESERVED;
            let generation = entry.generation;
            self.end += 1;
            (index, generation)
        };
        let generation = NonZeroU32::new(generation).ok_or(EcsError::Full)?;
        self.reserved += 1;
        Ok(EntityHandle::from_raw(RawHandle::new(index, generation)))
    }

    /// The entry of `handle`, of its generation and in a state `fits` accepts (read from its
    /// archetype field); `Stale` otherwise.
    fn entry_of(
        &mut self,
        handle: EntityHandle,
        fits: impl Fn(u32) -> bool,
    ) -> Result<&mut Entry, EcsError> {
        let raw = handle.raw();
        let entry = self.entry_mut(raw.index()).ok_or(EcsError::Stale)?;
        if entry.generation != raw.generation().get() || !fits(entry.archetype) {
            return Err(EcsError::Stale);
        }
        Ok(entry)
    }

    /// Places the reserved entity of `handle` at `location`: it is live from now on.
    pub(crate) fn place_reserved(
        &mut self,
        handle: EntityHandle,
        location: Location,
    ) -> Result<(), EcsError> {
        let entry = self.entry_of(handle, |archetype| archetype == RESERVED)?;
        entry.archetype = location.archetype.0;
        entry.row = location.row.raw();
        self.reserved -= 1;
        self.live += 1;
        Ok(())
    }

    /// Moves the live entity `handle` to `location`.
    pub(crate) fn relocate(
        &mut self,
        handle: EntityHandle,
        location: Location,
    ) -> Result<(), EcsError> {
        let entry = self.entry_of(handle, |archetype| archetype < HELD)?;
        entry.archetype = location.archetype.0;
        entry.row = location.row.raw();
        Ok(())
    }

    /// Ends the life of the live or reserved entity `handle`: its generation moves on, and its
    /// index goes to the free list, or is retired at the end of the counter.
    pub(crate) fn release(&mut self, handle: EntityHandle) -> Result<(), EcsError> {
        let free_head = self.free_head;
        let entry = self.entry_of(handle, |archetype| archetype != FREE && archetype != HELD)?;
        let was_reserved = entry.archetype == RESERVED;
        if free_entry(entry, free_head) {
            self.free_head = handle.raw().index();
        }
        if was_reserved {
            self.reserved -= 1;
        } else {
            self.live -= 1;
        }
        Ok(())
    }

    /// Ends the life of the live entity `handle` without freeing its index: a sink of removed
    /// rows holds it (`release_held` gives it back). Its handle reads `Stale` from now on.
    pub(crate) fn hold(&mut self, handle: EntityHandle) -> Result<(), EcsError> {
        let entry = self.entry_of(handle, |archetype| archetype < HELD)?;
        entry.archetype = HELD;
        entry.row = NO_INDEX;
        self.live -= 1;
        Ok(())
    }

    /// Gives back the index `index` a sink held: its generation moves on and it goes to the
    /// free list (or is retired at the end of the counter). `Stale` when it is not held.
    pub(crate) fn release_held(&mut self, index: u32) -> Result<(), EcsError> {
        let free_head = self.free_head;
        let entry = self.entry_mut(index).ok_or(EcsError::Stale)?;
        if entry.archetype != HELD {
            return Err(EcsError::Stale);
        }
        if free_entry(entry, free_head) {
            self.free_head = index;
        }
        Ok(())
    }

    /// Makes the index `index` a sink held live again, with its own generation, at
    /// `location`: the entity it held comes back with its handle (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 5,
    /// the graveyard of the rollback). `Stale` when it is not held.
    #[cfg(feature = "rollback")]
    pub(crate) fn revive_held(
        &mut self,
        index: u32,
        location: Location,
    ) -> Result<EntityHandle, EcsError> {
        let entry = self.entry_mut(index).ok_or(EcsError::Stale)?;
        if entry.archetype != HELD {
            return Err(EcsError::Stale);
        }
        let generation = NonZeroU32::new(entry.generation).ok_or(EcsError::Stale)?;
        entry.archetype = location.archetype.0;
        entry.row = location.row.raw();
        self.live += 1;
        Ok(EntityHandle::from_raw(RawHandle::new(index, generation)))
    }

    /// Whether the index of `handle` is held by a sink with the generation of `handle`: its
    /// entity left the world, its rows given to the sink.
    #[cfg(feature = "rollback")]
    pub(crate) fn is_held(&self, handle: EntityHandle) -> bool {
        let raw = handle.raw();
        self.entry(raw.index()).is_some_and(|entry| {
            entry.archetype == HELD && entry.generation == raw.generation().get()
        })
    }

    /// Sets the generation of the free index `index` to `generation`, for a test of the end
    /// of the counter: the index is then handed out with it.
    #[cfg(test)]
    pub(crate) fn set_free_generation(&mut self, index: u32, generation: u32) {
        if let Some(entry) = self.entry_mut(index)
            && entry.archetype == FREE
        {
            entry.generation = generation;
        }
    }
}

/// Frees `entry`: its generation moves on and it goes to the free list ahead of `free_head`
/// (true: its index is the new head), or it is retired at the end of the counter (false).
fn free_entry(entry: &mut Entry, free_head: u32) -> bool {
    entry.archetype = FREE;
    if entry.generation == u32::MAX {
        entry.row = NO_INDEX;
        false
    } else {
        entry.generation += 1;
        entry.row = free_head;
        true
    }
}

impl Drop for EntityTable {
    /// The blocks go back to the account with the table.
    fn drop(&mut self) {
        for block in &self.blocks {
            self.account
                .block_given_back(block.len().saturating_mul(size_of::<Entry>()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A memory account of the tests of the table.
    fn account() -> Result<MemoryAccount, EcsError> {
        t3dd_alloc::declare_account("test.ecs.entity_table").map_err(|_| EcsError::NoMemoryAccount)
    }

    fn location(row: u32) -> Location {
        Location {
            archetype: ArchetypeId(0),
            row: Row::from_raw(row),
        }
    }

    #[test]
    fn handles_go_stale_and_indices_come_back() -> Result<(), EcsError> {
        let mut table = EntityTable::new(1 << 10, 1 << 10, account()?);
        let first = table.reserve()?;
        assert_eq!(table.locate(first), Err(EcsError::Reserved));
        table.place_reserved(first, location(0))?;
        assert_eq!(table.locate(first), Ok(location(0)));
        table.release(first)?;
        assert_eq!(table.locate(first), Err(EcsError::Stale));
        // The index comes back, one generation higher: the old handle stays stale.
        let second = table.reserve()?;
        assert_eq!(second.raw().index(), first.raw().index());
        assert_eq!(second.raw().generation().get(), 2);
        table.place_reserved(second, location(3))?;
        assert_eq!(table.locate(first), Err(EcsError::Stale));
        assert_eq!(table.locate(EntityHandle::DANGLING), Err(EcsError::Stale));
        Ok(())
    }

    #[test]
    fn generation_retired_at_the_end_of_the_counter() -> Result<(), EcsError> {
        let mut table = EntityTable::new(1 << 10, 1 << 10, account()?);
        let first = table.reserve()?;
        table.release(first)?;
        table.set_free_generation(first.raw().index(), u32::MAX);
        let last = table.reserve()?;
        assert_eq!(last.raw().index(), first.raw().index());
        assert_eq!(last.raw().generation().get(), u32::MAX);
        table.place_reserved(last, location(0))?;
        table.release(last)?;
        // Retired: never handed out again, and the stale handle stays stale.
        let next = table.reserve()?;
        assert_ne!(next.raw().index(), last.raw().index());
        assert_eq!(table.locate(last), Err(EcsError::Stale));
        Ok(())
    }

    #[test]
    fn full_at_the_maximum() -> Result<(), EcsError> {
        let mut table = EntityTable::new(3, 2, account()?);
        for _ in 0..3 {
            table.reserve()?;
        }
        assert_eq!(table.reserve(), Err(EcsError::Full));
        Ok(())
    }

    #[test]
    fn blocks_counted_in_their_account() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.entity_blocks")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let mut table = EntityTable::new(1 << 12, 1 << 10, account);
        assert_eq!(account.stats().blocks, 0);
        for _ in 0..1500 {
            table.reserve()?;
        }
        let block_bytes = (1_u64 << 10) * u64::try_from(size_of::<Entry>()).unwrap_or(0);
        assert_eq!(account.stats().blocks, 2);
        assert_eq!(account.stats().reserved_bytes, 2 * block_bytes);
        drop(table);
        assert_eq!(account.stats().blocks, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }
}
