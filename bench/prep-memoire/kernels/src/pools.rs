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

impl<T> Entry<T> {
    /// A new entry holding `value`, at the first generation.
    fn holding(value: T) -> Self {
        Self {
            generation: 0,
            slot: Slot::Taken(value),
        }
    }

    /// The value it holds, whatever its generation.
    #[inline]
    fn value(&self) -> Option<&T> {
        match &self.slot {
            Slot::Taken(value) => Some(value),
            Slot::Free { .. } => None,
        }
    }

    /// The value it holds at `generation`.
    #[inline]
    fn value_at(&self, generation: u32) -> Option<&T> {
        self.value().filter(|_| self.generation == generation)
    }

    /// Puts `value` in this free slot: the next free slot it named ([`NONE`] when it held a
    /// value), and the generation of the handle.
    #[inline]
    fn fill(&mut self, value: T) -> (u32, u32) {
        let next = match self.slot {
            Slot::Free { next } => next,
            Slot::Taken(_) => NONE,
        };
        self.slot = Slot::Taken(value);
        (next, self.generation)
    }

    /// Takes the value it holds at `generation`, the slot freed and its generation bumped,
    /// `next` the free slot after it; `None`, nothing changed, when it holds none at
    /// `generation`.
    #[inline]
    fn release(&mut self, generation: u32, next: u32) -> Option<T> {
        if self.generation != generation || matches!(self.slot, Slot::Free { .. }) {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        match std::mem::replace(&mut self.slot, Slot::Free { next }) {
            Slot::Taken(value) => Some(value),
            Slot::Free { .. } => None,
        }
    }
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
        let index = self.free;
        if let Some(entry) = self.entries.get_mut(index as usize) {
            let (next, generation) = entry.fill(value);
            self.free = next;
            return Handle { index, generation };
        }
        // A pool past u32::MAX slots is out of the bench's sizes.
        let index = self.entries.len() as u32;
        self.entries.push(Entry::holding(value));
        Handle {
            index,
            generation: 0,
        }
    }

    pub fn get(&self, handle: Handle) -> Option<&T> {
        self.entries
            .get(handle.index as usize)?
            .value_at(handle.generation)
    }

    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let free = self.free;
        let value = self
            .entries
            .get_mut(handle.index as usize)?
            .release(handle.generation, free)?;
        self.free = handle.index;
        Some(value)
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.entries.iter().filter_map(Entry::value)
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
        let index = self.free;
        if let Some(entry) = self.entry_mut(index) {
            let (next, generation) = entry.fill(value);
            self.free = next;
            return Handle { index, generation };
        }
        if self.slots & self.mask == 0 {
            self.blocks.push(Vec::with_capacity(self.mask + 1));
        }
        // A pool past u32::MAX slots is out of the bench's sizes.
        let index = self.slots as u32;
        self.slots += 1;
        if let Some(block) = self.blocks.last_mut() {
            block.push(Entry::holding(value));
        }
        Handle {
            index,
            generation: 0,
        }
    }

    pub fn get(&self, handle: Handle) -> Option<&T> {
        let i = handle.index as usize;
        self.blocks
            .get(i >> self.shift)?
            .get(i & self.mask)?
            .value_at(handle.generation)
    }

    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let free = self.free;
        let value = self
            .entry_mut(handle.index)?
            .release(handle.generation, free)?;
        self.free = handle.index;
        Some(value)
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.blocks.iter().flatten().filter_map(Entry::value)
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
