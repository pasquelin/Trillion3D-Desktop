//! The two witnesses of part C, in safe Rust: a pool of generational handles over one flat
//! vector, and the same slots stored in blocks of fixed size. Reference loops of the bench,
//! not code of the engine.

/// A handle: the index of a slot and the generation it was given at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle {
    index: u32,
    generation: u32,
}

/// A slot: free (with the next free slot), or holding a value.
enum Slot<T> {
    Free { next: u32 },
    Taken(T),
}

/// A slot and its generation, bumped at each removal.
struct Entry<T> {
    generation: u32,
    slot: Slot<T>,
}

/// The end of the list of free slots.
const NONE: u32 = u32::MAX;

/// The flat witness: one `Vec` of slots, which moves when it grows.
pub struct FlatPool<T> {
    entries: Vec<Entry<T>>,
    free: u32,
}

impl<T> FlatPool<T> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            free: NONE,
        }
    }

    pub fn insert(&mut self, value: T) -> Handle {
        if let Some(entry) = self.entries.get_mut(self.free as usize) {
            let index = self.free;
            if let Slot::Free { next } = entry.slot {
                self.free = next;
            }
            entry.slot = Slot::Taken(value);
            return Handle {
                index,
                generation: entry.generation,
            };
        }
        // A pool past u32::MAX slots is out of the bench's sizes.
        let index = self.entries.len() as u32;
        self.entries.push(Entry {
            generation: 0,
            slot: Slot::Taken(value),
        });
        Handle {
            index,
            generation: 0,
        }
    }

    pub fn get(&self, handle: Handle) -> Option<&T> {
        match self.entries.get(handle.index as usize) {
            Some(Entry {
                generation,
                slot: Slot::Taken(value),
            }) if *generation == handle.generation => Some(value),
            _ => None,
        }
    }

    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let entry = self.entries.get_mut(handle.index as usize)?;
        if entry.generation != handle.generation || matches!(entry.slot, Slot::Free { .. }) {
            return None;
        }
        entry.generation = entry.generation.wrapping_add(1);
        let old = std::mem::replace(&mut entry.slot, Slot::Free { next: self.free });
        self.free = handle.index;
        match old {
            Slot::Taken(value) => Some(value),
            Slot::Free { .. } => None,
        }
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.entries.iter().filter_map(|e| match &e.slot {
            Slot::Taken(value) => Some(value),
            Slot::Free { .. } => None,
        })
    }

    pub fn capacity(&self) -> usize {
        self.entries.capacity()
    }
}

/// The witness by blocks: the same slots in blocks of `1 << shift` slots each, reached by a
/// shift and a mask; growing adds a block and moves nothing. The table of the blocks is
/// reserved at creation.
pub struct BlockPool<T> {
    blocks: Vec<Vec<Entry<T>>>,
    shift: u32,
    mask: usize,
    free: u32,
    slots: usize,
}

impl<T> BlockPool<T> {
    /// Blocks of the largest power of two of slots that fits in `block_bytes` (at least one
    /// slot), and a table reserved for `reserved_slots`.
    pub fn new(block_bytes: usize, reserved_slots: usize) -> Self {
        let per_block = (block_bytes / std::mem::size_of::<Entry<T>>().max(1)).max(1);
        let shift = usize::BITS - 1 - per_block.leading_zeros();
        let block_len = 1usize << shift;
        Self {
            blocks: Vec::with_capacity(reserved_slots.div_ceil(block_len)),
            shift,
            mask: block_len - 1,
            free: NONE,
            slots: 0,
        }
    }

    pub fn slots_per_block(&self) -> usize {
        self.mask + 1
    }

    fn entry_mut(&mut self, index: u32) -> Option<&mut Entry<T>> {
        let i = index as usize;
        self.blocks.get_mut(i >> self.shift)?.get_mut(i & self.mask)
    }

    pub fn insert(&mut self, value: T) -> Handle {
        let free = self.free;
        if let Some(entry) = self.entry_mut(free) {
            let next = match entry.slot {
                Slot::Free { next } => next,
                Slot::Taken(_) => NONE,
            };
            entry.slot = Slot::Taken(value);
            let generation = entry.generation;
            self.free = next;
            return Handle {
                index: free,
                generation,
            };
        }
        if self.slots & self.mask == 0 {
            self.blocks.push(Vec::with_capacity(self.mask + 1));
        }
        // A pool past u32::MAX slots is out of the bench's sizes.
        let index = self.slots as u32;
        self.slots += 1;
        if let Some(block) = self.blocks.last_mut() {
            block.push(Entry {
                generation: 0,
                slot: Slot::Taken(value),
            });
        }
        Handle {
            index,
            generation: 0,
        }
    }

    pub fn get(&self, handle: Handle) -> Option<&T> {
        let i = handle.index as usize;
        match self.blocks.get(i >> self.shift)?.get(i & self.mask) {
            Some(Entry {
                generation,
                slot: Slot::Taken(value),
            }) if *generation == handle.generation => Some(value),
            _ => None,
        }
    }

    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let free = self.free;
        let entry = self.entry_mut(handle.index)?;
        if entry.generation != handle.generation || matches!(entry.slot, Slot::Free { .. }) {
            return None;
        }
        entry.generation = entry.generation.wrapping_add(1);
        let old = std::mem::replace(&mut entry.slot, Slot::Free { next: free });
        self.free = handle.index;
        match old {
            Slot::Taken(value) => Some(value),
            Slot::Free { .. } => None,
        }
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.blocks.iter().flatten().filter_map(|e| match &e.slot {
            Slot::Taken(value) => Some(value),
            Slot::Free { .. } => None,
        })
    }

    /// The slots it holds without allocating.
    pub fn capacity(&self) -> usize {
        self.blocks.len() << self.shift
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_witnesses_reuse_slots_and_refuse_stale_handles() {
        let mut flat = FlatPool::new();
        let mut blocks = BlockPool::new(4 * std::mem::size_of::<Entry<u64>>(), 1000);
        assert_eq!(blocks.slots_per_block(), 4);
        let a: Vec<Handle> = (0..10u64).map(|i| flat.insert(i)).collect();
        let b: Vec<Handle> = (0..10u64).map(|i| blocks.insert(i)).collect();
        assert_eq!(a, b);
        assert_eq!(flat.remove(a[3]), Some(3));
        assert_eq!(blocks.remove(b[3]), Some(3));
        assert_eq!(flat.remove(a[3]), None);
        assert_eq!(blocks.remove(b[3]), None);
        assert_eq!(flat.get(a[3]), None);
        assert_eq!(blocks.get(b[3]), None);
        let again_flat = flat.insert(30);
        let again_blocks = blocks.insert(30);
        assert_eq!(again_flat.index, 3);
        assert_eq!(again_blocks, again_flat);
        assert_eq!(flat.get(a[3]), None);
        assert_eq!(blocks.get(b[3]), None);
        assert_eq!(flat.get(again_flat), Some(&30));
        assert_eq!(blocks.get(again_blocks), Some(&30));
        assert_eq!(flat.values().sum::<u64>(), blocks.values().sum::<u64>());
        assert_eq!(flat.values().count(), 10);
        assert_eq!(blocks.values().count(), 10);
        assert_eq!(blocks.capacity(), 12);
    }
}
