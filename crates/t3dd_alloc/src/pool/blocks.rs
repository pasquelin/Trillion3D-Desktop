//! The pool by blocks: a table of fixed-size blocks; a handle finds its block by a shift
//! and its slot by a mask.

use t3dd_base::RawHandle;

use super::slot::{NO_SLOT, Slot};
use super::{PoolLimits, handle};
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
            shift: limits.slots_per_block.trailing_zeros(),
            mask: limits.slots_per_block - 1,
            slots_per_block: limits.slots_per_block,
        };
        // The blocks are made in reverse, so that the first block is on top of the stack
        // of blocks with room and fills first.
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
        let slots: Box<[Slot<T>]> = (1..=self.slots_per_block)
            .map(|next| {
                Slot::new_free(if next == self.slots_per_block {
                    NO_SLOT
                } else {
                    next
                })
            })
            .collect();
        Block::Held {
            slots,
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
        u32::try_from(self.blocks.len()).unwrap_or(u32::MAX)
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
        Ok(handle((block_index << self.shift) | slot_index, generation))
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
    /// under the ceiling. Says whether it made room. Allocates, and is counted by the pool.
    pub(super) fn grow(&mut self, max_blocks: u32, account: MemoryAccount) -> bool {
        if let Some(index) = self.given_back.pop() {
            let at = usize::try_from(index).unwrap_or(usize::MAX);
            if let Some(Block::GivenBack { generations }) = self.blocks.get(at) {
                let slots: Box<[Slot<T>]> = generations
                    .iter()
                    .map(|generation| Slot::with_generation(*generation, NO_SLOT))
                    .collect();
                let held = Self::held_from(slots);
                let has_room = matches!(held, Block::Held { free, .. } if free > 0);
                if let Some(entry) = self.blocks.get_mut(at) {
                    *entry = held;
                }
                account.block_resized(self.generations_bytes(), self.block_bytes());
                if has_room {
                    self.with_room.push(index);
                    return true;
                }
                return self.grow(max_blocks, account);
            }
        }
        if self.block_count() >= max_blocks {
            return false;
        }
        self.push_new_block(account);
        true
    }

    /// A held block from slots rebuilt from their generations: the retired ones stay out
    /// of the free list.
    fn held_from(mut slots: Box<[Slot<T>]>) -> Block<T> {
        let mut free_head = NO_SLOT;
        let mut free = 0;
        let mut retired = 0;
        for at in (0..slots.len()).rev() {
            let Some(slot) = slots.get_mut(at) else {
                continue;
            };
            if slot.is_retired() {
                retired += 1;
            } else {
                *slot = Slot::with_generation(slot.generation(), free_head);
                free_head = u32::try_from(at).unwrap_or(NO_SLOT);
                free += 1;
            }
        }
        Block::Held {
            slots,
            free_head,
            free,
            retired,
        }
    }

    /// The slots of the held blocks.
    pub(super) fn capacity_slots(&self) -> u64 {
        let held = self
            .blocks
            .iter()
            .filter(|block| matches!(block, Block::Held { .. }))
            .count();
        u64::try_from(held)
            .unwrap_or(u64::MAX)
            .saturating_mul(u64::from(self.slots_per_block))
    }

    /// Gives back every held block with no value; returns the bytes given back.
    pub(super) fn release_free_blocks(&mut self, account: MemoryAccount) -> usize {
        let mut given = 0;
        let slots_per_block = self.slots_per_block;
        for (at, block) in self.blocks.iter_mut().enumerate() {
            let empty = matches!(block, Block::Held { free, retired, .. } if *free + *retired == slots_per_block);
            if !empty {
                continue;
            }
            let Block::Held { slots, .. } = block else {
                continue;
            };
            let generations: Box<[u32]> = slots.iter().map(Slot::generation).collect();
            *block = Block::GivenBack { generations };
            if let Ok(index) = u32::try_from(at) {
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
        let per_block = self.block_bytes().saturating_sub(self.generations_bytes());
        for _ in 0..given {
            account.block_resized(self.block_bytes(), self.generations_bytes());
        }
        per_block.saturating_mul(given)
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
                    retired +=
                        u64::try_from(generations.iter().filter(|g| **g == u32::MAX).count())
                            .unwrap_or(u64::MAX);
                }
            }
        }
        (held, given_back, retired)
    }

    /// Every value and its handle.
    pub(super) fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)> {
        let shift = self.shift;
        self.blocks
            .iter()
            .enumerate()
            .flat_map(move |(block_at, block)| {
                let slots: &[Slot<T>] = match block {
                    Block::Held { slots, .. } => slots,
                    Block::GivenBack { .. } => &[],
                };
                let base = u32::try_from(block_at).unwrap_or(u32::MAX) << shift;
                slots.iter().enumerate().filter_map(move |(slot_at, slot)| {
                    let (generation, value) = slot.occupant()?;
                    Some((
                        handle(base | u32::try_from(slot_at).ok()?, generation),
                        value,
                    ))
                })
            })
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
}
