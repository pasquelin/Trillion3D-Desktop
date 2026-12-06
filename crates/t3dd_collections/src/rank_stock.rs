//! The ranks of a table of fixed capacity (`docs/design/core.md` amendment 33 point 2): which
//! cases are free, without a lock, and without anything at the making that follows the capacity.
//!
//! **The form.** A counter of the fresh ranks, never taken before, which only rises, bounded by
//! the capacity: each fresh rank has one taker. A stack of the ranks given back, in one word of 64
//! bits: its top (the rank plus one, 0 for an empty stack) on the bits that `capacity + 1` asks,
//! and a mark against reuse on all the rest, which rises at each push and at each pop. The link of
//! each rank, the rank under it plus one (0 for the bottom), in an array of atomics made at zero
//! by the allocator: an array at zero is an empty stack, and the making writes nothing that
//! follows the capacity.
//!
//! **The orders.** A pop reads the head word with acquire before it reads the link of the top
//! (relaxed), and its compare-exchange is acquire, on success as on failure (the failure gives
//! the next word to try). A push writes the link before its compare-exchange with release. Every
//! write of the head word is a compare-exchange, which continues the release sequence of each
//! push: a pop that reads a push, or a word written after it, sees the link that push wrote. The
//! counter of the fresh ranks is relaxed: a fresh rank has nothing to publish.
//!
//! **The mark.** A compare-exchange of the head word that read the top `r` succeeds only if no
//! other thread pushed or popped since, whatever the top is now: an ABA would come back only after
//! as many pushes and pops of other threads as the mark counts (at least 2^37 for the tables of
//! the engine), between the read and the compare-exchange of one thread.
//!
//! **No refusal by mistake.** `take` pops first, then takes a fresh rank, and, finding the counter
//! at its end, looks at the stack a second time: it gives `None` only when that second look finds
//! it empty. The counter only rises, so at the instant of that second look the stack is empty and
//! every fresh rank taken: every rank is held.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_alloc::{CacheAligned, ZeroedRefused, zeroed_atomics_u32};

/// An atomic word of 64 bits of a memory model.
trait Word64: Send + Sync {
    fn new(value: u64) -> Self;
    fn load(&self, order: Ordering) -> u64;
    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64>;
}

/// An atomic word of 32 bits of a memory model.
trait Word32: Send + Sync {
    fn new(value: u32) -> Self;
    fn load(&self, order: Ordering) -> u32;
    fn store(&self, value: u32, order: Ordering);
    fn compare_exchange(
        &self,
        current: u32,
        new: u32,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u32, u32>;
    fn fetch_add(&self, value: u32, order: Ordering) -> u32;
    fn fetch_sub(&self, value: u32, order: Ordering) -> u32;
}

/// The atomics the stock is written with: the machine's, or, in the tests, a model checker's
/// that explores every interleaving.
trait MemoryModel {
    type Wide: Word64;
    type Narrow: Word32;
}

/// The machine's atomics.
struct Hardware;

impl Word64 for AtomicU64 {
    #[inline]
    fn new(value: u64) -> Self {
        AtomicU64::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> u64 {
        AtomicU64::load(self, order)
    }

    #[inline]
    fn compare_exchange(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64> {
        AtomicU64::compare_exchange(self, current, new, success, failure)
    }
}

impl Word32 for AtomicU32 {
    #[inline]
    fn new(value: u32) -> Self {
        AtomicU32::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> u32 {
        AtomicU32::load(self, order)
    }

    #[inline]
    fn store(&self, value: u32, order: Ordering) {
        AtomicU32::store(self, value, order);
    }

    #[inline]
    fn compare_exchange(
        &self,
        current: u32,
        new: u32,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u32, u32> {
        AtomicU32::compare_exchange(self, current, new, success, failure)
    }

    #[inline]
    fn fetch_add(&self, value: u32, order: Ordering) -> u32 {
        AtomicU32::fetch_add(self, value, order)
    }

    #[inline]
    fn fetch_sub(&self, value: u32, order: Ordering) -> u32 {
        AtomicU32::fetch_sub(self, value, order)
    }
}

impl MemoryModel for Hardware {
    type Wide = AtomicU64;
    type Narrow = AtomicU32;
}

/// The words every taker and giver writes, alone on their cache line.
struct Shared<M: MemoryModel> {
    /// The head of the stack of the ranks given back: its top on the low `top_bits`, the mark on
    /// the rest.
    head: M::Wide,
    /// The fresh ranks taken, which only rises, at most the capacity.
    fresh: M::Narrow,
    /// The ranks held.
    held: M::Narrow,
}

/// The stock, on the atomics of `M`.
struct Stock<M: MemoryModel> {
    /// The words written by every taker and giver.
    shared: CacheAligned<Shared<M>>,
    /// The link of each rank in the stack: the rank under it plus one, 0 for the bottom.
    links: Box<[M::Narrow]>,
    /// The ranks.
    capacity: u32,
    /// The bits of the top in the head word.
    top_bits: u32,
}

/// The bits a top of a stock of `capacity` takes: those of `capacity + 1` values, 0 to
/// `capacity`.
const fn top_bits_of(capacity: u32) -> u32 {
    u32::BITS - capacity.leading_zeros()
}

impl<M: MemoryModel> Stock<M> {
    /// A stock of `capacity` ranks over `links`, one per rank.
    fn over(capacity: u32, links: Box<[M::Narrow]>) -> Self {
        Self {
            shared: CacheAligned(Shared {
                head: M::Wide::new(0),
                fresh: M::Narrow::new(0),
                held: M::Narrow::new(0),
            }),
            links,
            capacity,
            top_bits: top_bits_of(capacity),
        }
    }

    /// The mask of the top in the head word.
    #[inline]
    const fn top_mask(&self) -> u64 {
        (1 << self.top_bits) - 1
    }

    /// The head word that follows `head`: its mark one higher, its top `top`.
    #[inline]
    const fn next_head(&self, head: u64, top: u64) -> u64 {
        (head & !self.top_mask()).wrapping_add(1 << self.top_bits) | top
    }

    /// The link of `rank`.
    #[inline]
    fn link(&self, rank: u64) -> Option<&M::Narrow> {
        self.links.get(usize::try_from(rank).ok()?)
    }

    /// Pops the top of the stack of the ranks given back, if any.
    fn pop(&self) -> Option<u32> {
        // Acquire: the link of a top read here was written before the push that put it there
        // (release), or before a push earlier in the release sequence of the head.
        let mut head = self.shared.head.load(Ordering::Acquire);
        loop {
            let top = head & self.top_mask();
            let rank = top.checked_sub(1)?;
            // Relaxed: ordered after the acquire load of the head word that showed this top.
            let next = self.link(rank)?.load(Ordering::Relaxed);
            debug_assert!(
                next <= self.capacity,
                "a link of the stack is a rank plus one"
            );
            match self.shared.head.compare_exchange(
                head,
                self.next_head(head, u64::from(next)),
                Ordering::Acquire,
                Ordering::Acquire,
            ) {
                Ok(_) => return u32::try_from(rank).ok(),
                Err(now) => head = now,
            }
        }
    }

    /// Takes a fresh rank, if the counter is not at its end.
    fn fresh(&self) -> Option<u32> {
        let mut taken = self.shared.fresh.load(Ordering::Relaxed);
        while taken < self.capacity {
            // Relaxed: a fresh rank was never written by anyone; it has nothing to publish.
            match self.shared.fresh.compare_exchange(
                taken,
                taken + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(taken),
                Err(now) => taken = now,
            }
        }
        None
    }

    /// Takes a rank: a rank given back first, else a fresh one; `None` when every rank is held.
    fn take(&self) -> Option<u32> {
        let rank = self
            .pop()
            .or_else(|| self.fresh())
            // The counter at its end: a second look at the stack, which a give-back between the
            // first look and the counter may have filled.
            .or_else(|| self.pop())?;
        self.shared.held.fetch_add(1, Ordering::Relaxed);
        Some(rank)
    }

    /// Gives back `rank`, held by the caller.
    fn give_back(&self, rank: u32) {
        let Some(link) = self.link(u64::from(rank)) else {
            debug_assert!(false, "a rank given back is a rank of the stock");
            return;
        };
        self.shared.held.fetch_sub(1, Ordering::Relaxed);
        let mut head = self.shared.head.load(Ordering::Relaxed);
        loop {
            // The top is at most the capacity, which fits 32 bits.
            let under = u32::try_from(head & self.top_mask()).unwrap_or(0);
            link.store(under, Ordering::Relaxed);
            // Release: the link written above is seen by the pop that reads this push.
            match self.shared.head.compare_exchange(
                head,
                self.next_head(head, u64::from(rank) + 1),
                Ordering::Release,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(now) => head = now,
            }
        }
    }

    /// The ranks held.
    fn held(&self) -> u32 {
        self.shared.held.load(Ordering::Relaxed)
    }

    /// The fresh ranks taken.
    fn fresh_taken(&self) -> u32 {
        self.shared.fresh.load(Ordering::Relaxed)
    }
}

/// The ranks of a table of fixed capacity, `0..capacity`: which are free, taken and given back
/// from any thread, without a lock and without an allocation after its making. Its making writes
/// nothing that follows the capacity: a rank never taken costs nothing. The last rank given back
/// is the first taken again, its case still in the cache. It knows nothing of what the table
/// keeps: a case its caller must not serve again is simply never given back.
pub struct RankStock(Stock<Hardware>);

impl RankStock {
    /// A stock of `capacity` ranks, none held: its links asked of the allocator at zero.
    ///
    /// # Errors
    ///
    /// [`ZeroedRefused`] when the allocator refuses the links.
    pub fn new(capacity: u32) -> Result<Self, ZeroedRefused> {
        let links = zeroed_atomics_u32(usize::try_from(capacity).unwrap_or(usize::MAX))?;
        Ok(Self(Stock::over(capacity, links)))
    }

    /// Takes a free rank: the last one given back, else the next fresh one; `None` when every
    /// rank is held, never while one is free at the instant of its refusal.
    #[inline]
    pub fn take(&self) -> Option<u32> {
        self.0.take()
    }

    /// Gives back `rank`, which the caller held: it may be taken again at once.
    #[inline]
    pub fn give_back(&self, rank: u32) {
        self.0.give_back(rank);
    }

    /// The ranks held, a reading of the state: it may count for an instant a rank being given
    /// back or being taken.
    pub fn held(&self) -> u32 {
        self.0.held()
    }

    /// The fresh ranks taken since the making: the ranks ever taken once.
    pub fn fresh_taken(&self) -> u32 {
        self.0.fresh_taken()
    }
}

impl core::fmt::Debug for RankStock {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RankStock")
            .field("capacity", &self.0.capacity)
            .field("held", &self.held())
            .field("fresh_taken", &self.fresh_taken())
            .finish()
    }
}

#[cfg(test)]
mod tests;
