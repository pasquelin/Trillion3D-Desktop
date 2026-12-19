//! The pool by blocks: a table of fixed-size blocks; a handle finds its block by a shift
//! and its slot by a mask.

use t3dd_base::RawHandle;

use super::PoolLimits;
use super::slot::{NO_SLOT, Slot, free_run, is_spent};
use crate::account::MemoryAccount;

/// One block of the table.
enum Block<T> {
    /// Held: its slots, the head of its free list, its free and retired slots.
    Held {
        slots: Box<[Slot<T>]>,
        free_head: u32,
        free: u32,
        retired: u32,
    },
    /// Given back to the global allocator: only the generations of its slots are kept.
    GivenBack { generations: Box<[u32]> },
}

/// The storage of a pool by blocks.
pub(super) struct BlockStore<T> {
    blocks: Vec<Block<T>>,
    /// The held blocks that have a free slot; never more than the blocks, its room
    /// reserved with theirs, so it never allocates on an insertion or a removal.
    with_room: Vec<u32>,
    /// The blocks given back, ready to be taken again before a new block is made.
    given_back: Vec<u32>,
    /// The held blocks, so that the capacity is read without a pass over the table.
    held: u32,
    shift: u32,
    mask: u32,
    slots_per_block: u32,
}

impl<T> BlockStore<T> {
    /// The store with its initial blocks, made now.
    pub(super) fn new(limits: &PoolLimits, account: MemoryAccount) -> Self {
        let initial = usize::try_from(limits.initial_blocks).unwrap_or(usize::MAX);
        let mut store = Self {
            blocks: Vec::with_capacity(initial),
            with_room: Vec::with_capacity(initial),
            given_back: Vec::new(),
            held: 0,
            shift: limits.slots_per_block.trailing_zeros(),
            mask: limits.slots_per_block - 1,
            slots_per_block: limits.slots_per_block,
        };
        // The blocks are made in order, then the stack of blocks with room is reversed, so
        // that the first block is on its top and fills first.
        for _ in 0..initial {
            store.push_new_block(account);
        }
        store.with_room.reverse();
        store
    }

    /// The bytes of one held block.
    fn block_bytes(&self) -> usize {
        usize::try_from(self.slots_per_block)
            .unwrap_or(usize::MAX)
            .saturating_mul(size_of::<Slot<T>>())
    }

    /// The bytes kept for a block given back: its generations.
    fn generations_bytes(&self) -> usize {
        usize::try_from(self.slots_per_block)
            .unwrap_or(usize::MAX)
            .saturating_mul(size_of::<u32>())
    }

    /// A free block of fresh slots.
    fn fresh_block(&self) -> Block<T> {
        Block::Held {
            slots: free_run(self.slots_per_block),
            free_head: 0,
            free: self.slots_per_block,
            retired: 0,
        }
    }

    /// Appends a new block and puts it on the stack of blocks with room.
    fn push_new_block(&mut self, account: MemoryAccount) {
        let Ok(index) = u32::try_from(self.blocks.len()) else {
            return;
        };
        let block = self.fresh_block();
        self.blocks.push(block);
        self.held += 1;
        self.reserve_stacks();
        self.with_room.push(index);
        account.block_taken(self.block_bytes());
    }

    /// Keeps the room of the stacks at least the number of blocks, so that pushing onto
    /// them never allocates.
    fn reserve_stacks(&mut self) {
        let blocks = self.blocks.len();
        self.with_room
            .reserve(blocks.saturating_sub(self.with_room.len()));
        self.given_back
            .reserve(blocks.saturating_sub(self.given_back.len()));
    }

    /// The blocks the table holds, given back or not.
    pub(super) fn block_count(&self) -> u32 {
        t3dd_base::saturated_u32(self.blocks.len())
    }

    /// Inserts into the block on top of the stack of blocks with room; hands the value
    /// back if none has room.
    #[inline]
    pub(super) fn insert(&mut self, value: T) -> Result<RawHandle, T> {
        let Some(&block_index) = self.with_room.last() else {
            return Err(value);
        };
        let Some(Block::Held {
            slots,
            free_head,
            free,
            ..
        }) = usize::try_from(block_index)
            .ok()
            .and_then(|at| self.blocks.get_mut(at))
        else {
            return Err(value);
        };
        let slot_index = *free_head;
        let Some(slot) = usize::try_from(slot_index)
            .ok()
            .and_then(|at| slots.get_mut(at))
        else {
            return Err(value);
        };
        let (generation, next) = slot.occupy(value)?;
        *free_head = next;
        *free -= 1;
        if *free == 0 {
            self.with_room.pop();
        }
        Ok(RawHandle::new(
            (block_index << self.shift) | slot_index,
            generation,
        ))
    }

    /// The block and the slot of `handle`.
    #[inline]
    fn place(&self, handle: RawHandle) -> (usize, usize) {
        let index = handle.index();
        (
            usize::try_from(index >> self.shift).unwrap_or(usize::MAX),
            usize::try_from(index & self.mask).unwrap_or(usize::MAX),
        )
    }

    #[inline]
    pub(super) fn get(&self, handle: RawHandle) -> Option<&T> {
        let (block, slot) = self.place(handle);
        match self.blocks.get(block)? {
            Block::Held { slots, .. } => slots.get(slot)?.get(handle.generation()),
            Block::GivenBack { .. } => None,
        }
    }

    #[inline]
    pub(super) fn get_mut(&mut self, handle: RawHandle) -> Option<&mut T> {
        let (block, slot) = self.place(handle);
        match self.blocks.get_mut(block)? {
            Block::Held { slots, .. } => slots.get_mut(slot)?.get_mut(handle.generation()),
            Block::GivenBack { .. } => None,
        }
    }

    #[inline]
    pub(super) fn remove(&mut self, handle: RawHandle) -> Option<T> {
        let (block_at, slot_at) = self.place(handle);
        let Block::Held {
            slots,
            free_head,
            free,
            retired,
        } = self.blocks.get_mut(block_at)?
        else {
            return None;
        };
        let slot_index = handle.index() & self.mask;
        let (value, reusable) = slots
            .get_mut(slot_at)?
            .vacate(handle.generation(), *free_head)?;
        if reusable {
            *free_head = slot_index;
            *free += 1;
            if *free == 1 {
                // Room is reserved for every block: this push never allocates.
                self.with_room.push(handle.index() >> self.shift);
            }
        } else {
            *retired += 1;
        }
        Some(value)
    }

    /// Makes room for one more value: takes a given-back block again, or appends a new one
    /// under the ceiling. Says whether it made room. Allocates, and is counted by the pool. A
    /// block on the stack of the blocks given back always has room: one of retired slots
    /// only is never put there.
    pub(super) fn grow(&mut self, max_blocks: u32, account: MemoryAccount) -> bool {
        while let Some(index) = self.given_back.pop() {
            if self.take_back(index, account) {
                return true;
            }
        }
        if self.block_count() >= max_blocks {
            return false;
        }
        self.push_new_block(account);
        true
    }

    /// Takes the given-back block `index` again, its slots rebuilt from their
    /// generations; says whether it has room (a block of retired slots only has none).
    fn take_back(&mut self, index: u32, account: MemoryAccount) -> bool {
        let at = usize::try_from(index).unwrap_or(usize::MAX);
        let (generations_bytes, block_bytes) = (self.generations_bytes(), self.block_bytes());
        let Some(entry) = self.blocks.get_mut(at) else {
            return false;
        };
        let Block::GivenBack { generations } = entry else {
            return false;
        };
        let held = Self::held_from(generations);
        let has_room = matches!(held, Block::Held { free, .. } if free > 0);
        *entry = held;
        self.held += 1;
        account.block_resized(generations_bytes, block_bytes);
        if has_room {
            // Room is reserved for every block: this push never allocates.
            self.with_room.push(index);
        }
        has_room
    }

    /// A held block rebuilt from the generations of its slots, in one pass: each free slot
    /// links to the free slot before it, the retired ones stay out of the list.
    fn held_from(generations: &[u32]) -> Block<T> {
        let mut free_head = NO_SLOT;
        let mut free = 0;
        let mut retired = 0;
        let slots: Box<[Slot<T>]> = generations
            .iter()
            .enumerate()
            .map(|(at, generation)| {
                let slot = Slot::with_generation(*generation, free_head);
                if slot.is_retired() {
                    retired += 1;
                } else {
                    free_head = u32::try_from(at).unwrap_or(NO_SLOT);
                    free += 1;
                }
                slot
            })
            .collect();
        Block::Held {
            slots,
            free_head,
            free,
            retired,
        }
    }

    /// The slots of the held blocks.
    pub(super) fn capacity_slots(&self) -> u64 {
        u64::from(self.held) * u64::from(self.slots_per_block)
    }

    /// Gives back every held block with no value; returns the bytes given back. A block whose
    /// slots are all retired never serves again: it is given back for good, never on the stack
    /// of the blocks to take again, so that no growth nor `take_back_all` makes it again for
    /// nothing.
    pub(super) fn release_free_blocks(&mut self, account: MemoryAccount) -> usize {
        let mut given = 0;
        let slots_per_block = self.slots_per_block;
        let (block_bytes, generations_bytes) = (self.block_bytes(), self.generations_bytes());
        for (at, block) in self.blocks.iter_mut().enumerate() {
            let Block::Held {
                slots,
                free,
                retired,
                ..
            } = block
            else {
                continue;
            };
            if *free + *retired != slots_per_block {
                continue;
            }
            let spent = *retired == slots_per_block;
            let generations: Box<[u32]> = slots.iter().map(Slot::generation).collect();
            *block = Block::GivenBack { generations };
            self.held -= 1;
            if !spent && let Ok(index) = u32::try_from(at) {
                self.given_back.push(index);
            }
            given += 1;
        }
        if given == 0 {
            return 0;
        }
        let blocks = &self.blocks;
        self.with_room.retain(|index| {
            usize::try_from(*index)
                .ok()
                .and_then(|at| blocks.get(at))
                .is_some_and(|block| matches!(block, Block::Held { .. }))
        });
        for _ in 0..given {
            account.block_resized(block_bytes, generations_bytes);
        }
        block_bytes
            .saturating_sub(generations_bytes)
            .saturating_mul(given)
    }

    /// The blocks held, the blocks given back, the retired slots.
    pub(super) fn counts(&self) -> (u32, u32, u64) {
        let mut held = 0;
        let mut given_back = 0;
        let mut retired = 0_u64;
        for block in &self.blocks {
            match block {
                Block::Held { retired: r, .. } => {
                    held += 1;
                    retired += u64::from(*r);
                }
                Block::GivenBack { generations } => {
                    given_back += 1;
                    let spent = generations
                        .iter()
                        .filter(|generation| is_spent(**generation))
                        .count();
                    retired += u64::try_from(spent).unwrap_or(u64::MAX);
                }
            }
        }
        (held, given_back, retired)
    }

    /// Every value and its handle. A block with no value, held or given back, is passed
    /// over without reading its slots.
    pub(super) fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)> {
        let (shift, slots_per_block) = (self.shift, self.slots_per_block);
        self.blocks
            .iter()
            .enumerate()
            .flat_map(move |(block_at, block)| {
                let slots: &[Slot<T>] = match block {
                    Block::Held { free, retired, .. } if free + retired == slots_per_block => &[],
                    Block::Held { slots, .. } => slots,
                    Block::GivenBack { .. } => &[],
                };
                let base = t3dd_base::saturated_u32(block_at) << shift;
                slots.iter().enumerate().filter_map(move |(slot_at, slot)| {
                    let (generation, value) = slot.occupant()?;
                    Some((
                        RawHandle::new(base | u32::try_from(slot_at).ok()?, generation),
                        value,
                    ))
                })
            })
    }

    /// Takes back every block given back: a pool that may no longer grow keeps the
    /// capacity it had. Off the frame (at the owner's `settings_changed`): it allocates.
    pub(super) fn take_back_all(&mut self, account: MemoryAccount) {
        while let Some(index) = self.given_back.pop() {
            let _room = self.take_back(index, account);
        }
    }

    /// Takes the whole store off its tag, when the pool goes.
    pub(super) fn give_back_all(&self, account: MemoryAccount) {
        for block in &self.blocks {
            match block {
                Block::Held { .. } => account.block_given_back(self.block_bytes()),
                Block::GivenBack { .. } => account.block_given_back(self.generations_bytes()),
            }
        }
    }

    /// Brings the occupant of `handle` to the last generation and returns its new handle,
    /// for the test of retired slots: two billion insertions would take too long.
    #[cfg(test)]
    pub(super) fn spend_generation_for_test(&mut self, handle: RawHandle) -> Option<RawHandle> {
        let last = core::num::NonZeroU32::new(u32::MAX)?;
        let (block, slot) = self.place(handle);
        let Block::Held { slots, .. } = self.blocks.get_mut(block)? else {
            return None;
        };
        let Slot::Occupied { generation, .. } = slots.get_mut(slot)? else {
            return None;
        };
        *generation = last;
        Some(RawHandle::new(handle.index(), last))
    }
}
