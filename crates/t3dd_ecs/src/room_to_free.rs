//! The memory a trim gives up without freeing it (`World::trim_after_store_nodes`): the blocks
//! leave the world whole, and whoever holds them frees them where they fall, so that the steps of
//! a track never wait for the system to take them back.
//!
//! Only room leaves, never a value: what a list still holds is moved to its new block or dropped
//! by the trim itself, so that the code a value runs when it is dropped never runs elsewhere.

use core::any::Any;
use std::collections::VecDeque;

use t3dd_alloc::MemoryAccount;
use t3dd_collections::BitSet;

use crate::held::{BYTE_BITS, bytes_of, held_by};

/// Fixed (math): a list moves to a new block only when its room kept is at most the block it
/// leaves divided by this: the copy then never takes more than the trim gives up, and the memory
/// held while both blocks live never passes one and a half of the former one.
pub(crate) const MOVE_DIVISOR: usize = 2;

/// Blocks a trim gave up, their types erased: freed when it is dropped, on the thread that drops
/// it. Made and filled off the steps: each list it takes allocates one small box.
#[derive(Default)]
pub struct RoomToFree {
    blocks: Vec<Box<dyn Any + Send>>,
}

impl RoomToFree {
    /// Takes `block` as it is, boxed by the caller: one box, as a typed form would make, without
    /// a generic in the interface. What it holds is dropped with it, on another thread perhaps:
    /// give it room only, never a value whose drop runs code the simulation sees.
    pub fn add(&mut self, block: Box<dyn Any + Send>) {
        self.blocks.push(block);
    }

    /// `add` for a block of this crate, boxed here.
    pub(crate) fn keep(&mut self, block: impl Any + Send) {
        self.add(Box::new(block));
    }

    /// Drops the values of `list` here and takes its block; returns the bytes given up.
    pub(crate) fn empty<T: Send + 'static>(&mut self, list: &mut Vec<T>) -> u64 {
        list.clear();
        let bytes = held_by(list);
        if bytes > 0 {
            self.keep(core::mem::take(list));
        }
        bytes
    }

    /// Takes the block of `set`, left empty; returns the bytes given up.
    pub(crate) fn empty_set(&mut self, set: &mut BitSet) -> u64 {
        let bytes = bytes_of(set.capacity() / BYTE_BITS, 1);
        if bytes > 0 {
            self.keep(core::mem::take(set));
        }
        bytes
    }

    /// Brings the room of `list` down to `room` values, never under those it holds; returns the
    /// bytes given up. When the room kept is at most half of the block, the values move to a
    /// block of that room and the former one is taken whole: the move never copies more than it
    /// gives up. Above half, the block is cut in place. Memory refused for the new block: the
    /// list stays as it is, and nothing is given up.
    pub(crate) fn shrink<T: Send + 'static>(&mut self, list: &mut Vec<T>, room: usize) -> u64 {
        let room = room.max(list.len());
        if list.capacity() <= room || size_of::<T>() == 0 {
            return 0;
        }
        if room == 0 {
            return self.empty(list);
        }
        let before = held_by(list);
        if room <= list.capacity() / MOVE_DIVISOR {
            let mut made = Vec::new();
            if made.try_reserve_exact(room).is_err() {
                return 0;
            }
            made.append(list);
            self.keep(core::mem::replace(list, made));
        } else {
            list.shrink_to(room);
        }
        before.saturating_sub(held_by(list))
    }

    /// `shrink` for a queue, its values kept in their order.
    pub(crate) fn shrink_queue<T: Send + 'static>(&mut self, queue: &mut VecDeque<T>, room: usize) {
        let room = room.max(queue.len());
        if queue.capacity() <= room || size_of::<T>() == 0 {
            return;
        }
        if room > queue.capacity() / MOVE_DIVISOR {
            queue.shrink_to(room);
            return;
        }
        let mut made = VecDeque::new();
        if made.try_reserve_exact(room).is_ok() {
            made.append(queue);
            self.keep(core::mem::replace(queue, made));
        }
    }

    /// Keeps `bytes` counted in `account` until what it holds is freed, for an owner that
    /// counts its room again at once (`MemoryAccount::block_resized`) after it gave blocks up:
    /// the memory of the process says what it holds. The room cut in place is counted the same
    /// short while.
    pub(crate) fn count_until_freed(&mut self, account: MemoryAccount, bytes: u64) {
        let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        if bytes > 0 && !self.blocks.is_empty() {
            account.block_resized(0, bytes);
            self.keep(StillCounted { account, bytes });
        }
    }

    /// Whether it holds nothing to free.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}

/// Bytes an owner no longer counts, counted again until the blocks given up before them are
/// freed (`RoomToFree::count_until_freed`): dropped after them, in the order of the list.
struct StillCounted {
    account: MemoryAccount,
    bytes: usize,
}

impl Drop for StillCounted {
    fn drop(&mut self) {
        self.account.block_resized(self.bytes, 0);
    }
}

/// A block given up whose account counts it until it is freed: the memory of the process says
/// what it holds, not what was promised.
pub(crate) struct Counted<B> {
    _block: B,
    account: MemoryAccount,
    bytes: usize,
}

impl<B> Counted<B> {
    /// `block`, of `bytes` bytes that `account` counts as one block taken.
    pub(crate) fn new(block: B, account: MemoryAccount, bytes: usize) -> Self {
        Self {
            _block: block,
            account,
            bytes,
        }
    }
}

impl<B> Drop for Counted<B> {
    fn drop(&mut self) {
        self.account.block_given_back(self.bytes);
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use allocation_counter::measure;

    use super::*;

    /// A value whose drop is counted.
    struct Told(Arc<AtomicUsize>);

    impl Drop for Told {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The code a value runs when it is dropped runs in the trim, or not at all for a value kept:
    /// never when the blocks are freed.
    #[test]
    fn no_value_is_dropped_with_the_blocks() {
        let drops = Arc::new(AtomicUsize::new(0));
        let told = |count: usize, room: usize| {
            let mut list = Vec::with_capacity(room);
            list.extend((0..count).map(|_| Told(Arc::clone(&drops))));
            list
        };
        let (mut emptied, mut kept) = (told(3, 100), told(2, 100));
        let mut gone = RoomToFree::default();
        assert!(gone.empty(&mut emptied) > 0);
        assert_eq!(drops.load(Ordering::Relaxed), 3, "dropped by the trim");
        assert!(gone.shrink(&mut kept, 0) > 0);
        assert!(!gone.is_empty());
        drop(gone);
        assert_eq!(drops.load(Ordering::Relaxed), 3, "freed without a value");
        assert_eq!((kept.len(), kept.capacity()), (2, 2));
        drop(kept);
        assert_eq!(drops.load(Ordering::Relaxed), 5);
    }

    /// A list brought down frees nothing itself, and takes for its new block at most half of what
    /// it held; one with nothing to give, or kept above half of its block, gives nothing aside.
    #[test]
    fn a_list_brought_down_leaves_its_block_whole() {
        let mut gone = RoomToFree::default();
        let mut list: Vec<u64> = Vec::with_capacity(10_000);
        list.extend(0..5_000);
        let held = i64::try_from(held_by(&list)).unwrap_or(i64::MAX);
        let moved = measure(|| assert_eq!(gone.shrink(&mut list, 0), 40_000));
        assert!(moved.bytes_current >= held / 2, "nothing freed");
        assert!(moved.bytes_max <= 41_000, "{} bytes", moved.bytes_max);
        assert!(list.iter().copied().eq(0..5_000));
        assert!(measure(|| drop(gone)).bytes_current <= -held);
        let mut gone = RoomToFree::default();
        let again = measure(|| assert_eq!(gone.shrink(&mut list, 0), 0));
        assert_eq!(again.count_total, 0);
        list.pop();
        gone.shrink(&mut list, 0);
        assert!(gone.is_empty(), "cut in place");
        let mut nothing: Vec<()> = vec![(); 3];
        assert_eq!(gone.shrink(&mut nothing, 0), 0);
        assert_eq!(nothing.len(), 3);
    }

    /// Bytes an owner stopped counting stay counted until what was given up falls, and only
    /// when something was.
    #[test]
    fn bytes_stay_counted_until_freed() -> Result<(), t3dd_alloc::AccountsFull> {
        let account = t3dd_alloc::declare_account("test.ecs.room_to_free")?;
        let reserved = || account.stats().reserved_bytes;
        let mut nothing = RoomToFree::default();
        nothing.count_until_freed(account, 64);
        assert!(nothing.is_empty());
        assert_eq!(reserved(), 0);
        let mut gone = RoomToFree::default();
        gone.add(Box::new(vec![0_u8; 64]));
        gone.count_until_freed(account, 64);
        assert_eq!(reserved(), 64);
        drop(gone);
        assert_eq!(reserved(), 0);
        Ok(())
    }

    /// A queue brought down keeps the order of its values, wrapped or not.
    #[test]
    fn a_queue_brought_down_keeps_its_order() {
        let mut queue: VecDeque<u32> = VecDeque::with_capacity(100);
        queue.extend(0..100);
        queue.drain(..80);
        queue.extend(100..110);
        let mut gone = RoomToFree::default();
        gone.shrink_queue(&mut queue, 0);
        assert!(!gone.is_empty());
        assert!(queue.iter().copied().eq(80..110));
        assert!(queue.capacity() < 100);
    }
}
