//! The reservoirs of command pools (`docs/design/gpu.md` §3.10; F15 of the audit: P114, P115,
//! P152).
//!
//! - A worker of a frame holds a [`FramePool`]. At the start of each image,
//!   [`crate::BridgeDevice::reserve_frame_pools`] looks at every one, without touching it: a pool
//!   still busy (a batch open, its parts out, or its parts not free to reopen: under Metal 4, the
//!   feedback of their last commit not come; under Metal 3, their last value not reached) is
//!   exchanged for a free pool of the **spare reservoir** (`gpu.pools.spare`), else of the
//!   **background reservoir** (`gpu.pools.background`) of the same family, and goes to the way back
//!   of the device; a take that fails undoes the exchanges made, in reverse order, and refuses the
//!   image (`gpu.pool_exhausted`), the array as it was. No allocation, no lock, no wait.
//! - A batch of loading or of background work takes a [`BackgroundPool`], never a spare one.
//! - Under Metal, the family of a pool is the rank of its native queue: each queue has its two
//!   reservoirs.
//! - Each reservoir is an `ArrayQueue` of `crossbeam-queue`, reserved at the opening of the device
//!   at its bound of growth (its starting size times `gpu.pools.max_growth_factor`), the background
//!   one with the places of the reserves of presentation besides; the way back holds the sum of the
//!   bounds and of those places, times the queues. A pool taken from a reservoir and let go (a thread that dies
//!   unwinds its stack) goes back by the way back; the service point puts every pool back once it
//!   is free, and grows a reservoir by its refusals since the last service point, up to its
//!   bound, off the image; a growth refused (a queue at `gpu.pools.max_per_queue`, under Metal 4)
//!   forgets the refusals it did not serve, which the counts of `gpu.status` keep. A pool on the
//!   way back comes back with its parts: those of a spent batch let go come home by its box, which
//!   it takes from when it is looked at.
//! - **The reserves of presentation** of a queue ([`PresentReserves`]): pools a surface adds to the
//!   background reservoir of the queue it is given, at its making, off the image, so that a
//!   presentation in steady state is never refused for want of a pool. They have places of their
//!   own, apart from the growth: P = `gpu.pools.max_per_queue` − (`spare` + `background`) ×
//!   `max_growth_factor`, saturated at zero, on each path (under Metal 3 too, where it sizes these
//!   places alone). The background reservoir of each family and the way back are reserved with P
//!   places more, so that a reserve coming back always finds its place. A count of their own
//!   ([`ReserveBook`]: per family, the reserves alive and those left to withdraw, one atomic word)
//!   bounds them by P, past which the making of the surface is refused
//!   (`BridgeError::PoolExhausted`), nothing made; the growth never sees them. The end of a surface
//!   adds its reserves to withdraw (one atomic addition, from any thread); the service point takes
//!   them out of the reservoir, each free since only free pools enter it, and only its surplus:
//!   while it holds more free pools than `background_made` (one read of its length, without a
//!   lock), so that the withdrawal never takes the part of the background work; without a
//!   surplus, the withdrawal waits for a later service point. A surface made before that service
//!   point takes back reserves left to withdraw instead of making new ones.

use core::num::{NonZeroU32, NonZeroUsize};
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use crossbeam_queue::ArrayQueue;

use crate::BridgeError;
use crate::device::BridgeDevice;
use crate::encode::{AwaitedParts, CommandPool};
use crate::queue::NativeQueue;

/// A reservoir of command pools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reservoir {
    /// The spare pools of the workers of a frame (`gpu.pools.spare`).
    Spare,
    /// The pools of the batches of loading and of background work (`gpu.pools.background`).
    Background,
}

/// Nothing free where a pool was needed (`gpu.pool_exhausted`): the image is skipped, or the
/// background work waits for the next service point, which grows the reservoir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolExhausted {
    /// The reservoir found empty last.
    pub reservoir: Reservoir,
    /// Its starting size, the value of its setting.
    pub size: usize,
}

impl PoolExhausted {
    /// The stable code of the refusal; constant: the one the layer declares.
    pub const fn code(&self) -> &'static str {
        t3dd_gpu_words::codes::POOL_EXHAUSTED.as_str()
    }
}

/// What a take of a pool of a background reservoir refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundRefusal {
    /// The background reservoir of the family is empty (`gpu.pool_exhausted`): counted, the
    /// reservoir grown at the next service point.
    Exhausted(PoolExhausted),
    /// Never: a queue past the queues of the device (`gpu.unknown_queue`); nothing counted.
    Refused(BridgeError),
}

impl BackgroundRefusal {
    /// The stable code of the refusal.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Exhausted(exhausted) => exhausted.code(),
            Self::Refused(refused) => refused.code(),
        }
    }
}

/// The counts of the reservoirs, for `gpu.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PoolCounts {
    /// Refusals of the spare reservoirs (images skipped).
    pub spare_refused: u64,
    /// Refusals of the background reservoirs (background work put off).
    pub background_refused: u64,
    /// Pools added by the growth of a reservoir (`gpu.pools.grown`).
    pub grown: u64,
    /// Sets of parts of batches let go in play while the GPU or Metal may still use them, held by
    /// the guard of the parts awaiting their return of the device until a service point finds
    /// them free and gives them back (`gpu.pool_dropped_in_flight`); what parts keep once the
    /// destruction of the device began counts in [`crate::kept_at_close`].
    pub dropped_in_flight: u64,
}

/// The pools of the background reservoir of one family, read without a call to Metal (F1), for
/// `gpu.status` and the tests: its free pools now, and its places, the pools made by its starting
/// size and its growth (`background_made`) plus the reserves of presentation alive of the family,
/// those waiting to be withdrawn included. Exact at rest only: the length of a queue without a
/// lock promises nothing while another thread takes or gives back; only `free == places` read at
/// rest says every pool came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundPools {
    /// The free pools of the reservoir.
    pub free: u32,
    /// The pools the reservoir holds when every one is back.
    pub places: u32,
}

/// Where a pool goes back once let go or replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// The worker's own pool: replaced, it becomes a spare one.
    Own,
    Spare,
    Background,
}

/// One reservoir of a family, as its growth reads it.
struct ReservoirOf<'f> {
    /// Its pools.
    pools: &'f ArrayQueue<CommandPool>,
    /// The pools it made so far.
    made: &'f AtomicUsize,
    /// Its refusals since the last service point.
    refused: &'f AtomicUsize,
    /// The bound of its growth.
    bound: usize,
}

/// The two reservoirs of one family, its counts, and its bounds.
#[derive(Debug)]
struct Family {
    spare: ArrayQueue<CommandPool>,
    background: ArrayQueue<CommandPool>,
    /// The pools of each reservoir made so far, starting size and growth: at most its bound.
    spare_made: AtomicUsize,
    background_made: AtomicUsize,
    /// The refusals since the last service point, which grows the reservoir by them.
    spare_refused: AtomicUsize,
    background_refused: AtomicUsize,
}

/// The reservoirs of a device, shared by the device and every pool taken from them.
#[derive(Debug)]
pub(crate) struct PoolHome {
    families: Box<[Family]>,
    /// The pools replaced or let go, until the service point puts them back, free.
    returning: ArrayQueue<(CommandPool, Origin)>,
    /// The count of the reserves of presentation of each family, shared with every surface that
    /// holds reserves (by its [`ReserveLease`]); a lease never holds this home nor its reservoirs.
    reserves: Arc<ReserveBook>,
    spare_start: usize,
    background_start: usize,
    spare_bound: usize,
    background_bound: usize,
    spare_refused: AtomicU64,
    background_refused: AtomicU64,
    grown: AtomicU64,
    /// The guard of the parts let go in flight, and its counts; shared with each set of parts,
    /// not with the pools, so that no pool on the way back holds the home that holds it.
    in_flight_parts: Arc<InFlightParts>,
}

/// What the parts of a device let go while the GPU or Metal may still use them become (§3.10, P4):
/// in play, a fault, the **guard of the parts awaiting their return** holds them, their native
/// objects with their place, until a service point finds them free and gives them back, and they
/// are counted as sets (`gpu.pool_dropped_in_flight`, read by `gpu.status` while the device
/// lives); once the destruction of the device began, never a fault, what is not free is kept until
/// the end of the process, its native objects counted in the count of the process
/// ([`crate::kept_at_close`]), which outlives the device. Shared, by one `Arc`, by the reservoirs
/// and each set of parts; it holds neither a pool nor a home, so no cycle.
#[derive(Debug)]
pub(crate) struct InFlightParts {
    /// The guard: parts let go in play before they were free. Reserved at the opening at the sum,
    /// over the queues of the device, of `gpu.pools.max_per_queue`: under Metal 4, parts keep
    /// their place, so it never holds more sets than there are places; under Metal 3, which has no
    /// places, its size alone bounds the sets it holds. Full, on either path, a set is kept until
    /// the end of the process, counted at close.
    awaiting: ArrayQueue<AwaitedParts>,
    /// The sets of parts let go in flight, in play.
    sets: AtomicU64,
    /// Raised by the destruction of the device, as it begins.
    closing: AtomicBool,
    /// A set the tests have [`InFlightParts::serve`] push into the guard between its reading of a
    /// set not free and the push back of that set, as another thread would: the point the tests
    /// fill the guard at, during a service (§12).
    #[cfg(test)]
    pushed_before_push_back: ArrayQueue<AwaitedParts>,
    /// Raised by the destruction of the device just before its one wait, in the tests alone: the
    /// fact a test lets the GPU go on, so that what the guard holds is not free before that wait.
    #[cfg(test)]
    wait_begun: AtomicBool,
}

impl InFlightParts {
    /// The guard of a device of `places` places of command pools, empty. Off the image: it
    /// allocates, once.
    fn new(places: NonZeroUsize) -> Self {
        Self {
            awaiting: ArrayQueue::new(places.get()),
            sets: AtomicU64::new(0),
            closing: AtomicBool::new(false),
            #[cfg(test)]
            pushed_before_push_back: ArrayQueue::new(NonZeroUsize::MIN.get()),
            #[cfg(test)]
            wait_begun: AtomicBool::new(false),
        }
    }

    /// Parts let go before they were free, from any thread: in play, into the guard, counted once
    /// as a set (the guard full, under Metal 4 by defense, under Metal 3 past its size: kept until
    /// the end of the process, their objects counted at close); once the destruction began, what is
    /// not free kept until the end of the process and counted at close. One atomic read, one atomic
    /// addition and one push on a queue without a lock; no wait, no allocation.
    pub(crate) fn hold(&self, parts: AwaitedParts) {
        // `Relaxed`: the flag publishes nothing; it only says where the parts go.
        if self.closing.load(Ordering::Relaxed) {
            crate::device::count_kept(parts.keep_what_is_busy());
            return;
        }
        // Read by `gpu.status` alone: `Relaxed`.
        self.sets.fetch_add(1, Ordering::Relaxed);
        if let Err(refused) = self.awaiting.push(parts) {
            crate::device::count_kept(refused.keep_what_is_busy());
        }
    }

    /// At a service point: each set the guard holds now is read once; free, it is given back, its
    /// place with it; else it goes back into the guard (full meanwhile, under Metal 4 by defense,
    /// under Metal 3 past its size: kept until the end of the process, counted at close). An empty
    /// guard costs the reading of its length; each set held, a pop, its reading (under Metal 4
    /// three atomic reads, under Metal 3 one message) and a push while it awaits. No allocation of
    /// its own.
    pub(crate) fn serve(&self) {
        for _ in 0..self.awaiting.len() {
            let Some(parts) = self.awaiting.pop() else {
                break;
            };
            if parts.free() {
                parts.let_go();
                continue;
            }
            #[cfg(test)]
            self.push_before_push_back();
            if let Err(refused) = self.awaiting.push(parts) {
                crate::device::count_kept(refused.keep_what_is_busy());
            }
        }
    }

    /// For the tests: the set they gave, pushed into the guard as by another thread, as
    /// [`InFlightParts::hold`] pushes it (the guard full: kept and counted).
    #[cfg(test)]
    fn push_before_push_back(&self) {
        if let Some(parts) = self.pushed_before_push_back.pop()
            && let Err(refused) = self.awaiting.push(parts)
        {
            crate::device::count_kept(refused.keep_what_is_busy());
        }
    }

    /// The destruction of the device begins: from now, what parts let go keep is counted among the
    /// objects kept at close. One store.
    pub(crate) fn close(&self) {
        self.closing.store(true, Ordering::Relaxed);
    }

    /// Empties the guard, after the one wait of the destruction of the device, by the rule of the
    /// service point: what is free is given back, the rest kept until the end of the process. The
    /// objects kept.
    pub(crate) fn empty_at_close(&self) -> usize {
        let mut kept = 0;
        while let Some(parts) = self.awaiting.pop() {
            kept += parts.keep_what_is_busy();
        }
        kept
    }

    /// The sets of parts let go in flight, in play.
    pub(crate) fn sets(&self) -> u64 {
        self.sets.load(Ordering::Relaxed)
    }
}

impl Drop for InFlightParts {
    /// The last count of the guard, with its device and every set of parts: what a set let go
    /// after the destruction emptied the guard left in it is given back if free, else kept until
    /// the end of the process and counted, never given back under the GPU or under Metal.
    fn drop(&mut self) {
        crate::device::count_kept(self.empty_at_close());
    }
}

/// The sizes of the reservoirs, from the settings (`gpu.pools.spare`, `gpu.pools.background`,
/// `gpu.pools.max_growth_factor`), and the bound of the pools of a queue alive
/// (`gpu.pools.max_per_queue`), given at the opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSizes {
    /// The starting size of the spare reservoir of each family.
    pub spare: NonZeroUsize,
    /// The starting size of the background reservoir of each family.
    pub background: NonZeroUsize,
    /// The bound of growth of a reservoir, times its starting size.
    pub max_growth_factor: NonZeroUsize,
    /// The command pools a native queue may have alive at once, and the places of the array of its
    /// submission token (`gpu.pools.max_per_queue`; Metal 4): a creation past it is refused
    /// (`gpu.table_full`), and so is an opening whose reservoirs start past it. On both paths, it
    /// also gives the places of the reserves of presentation of a queue, P = this bound −
    /// (`spare` + `background`) × `max_growth_factor`, saturated at zero: a surface whose reserves
    /// go past P is refused at its making (`BridgeError::PoolExhausted`), nothing made.
    pub max_per_queue: NonZeroUsize,
}

/// The reserves of presentation a surface brings (F21 `create_surface`, F15): `count` pools of
/// background work added to the background reservoir of `queue` at the making of the surface, off
/// the image, and withdrawn at the service point after its end. The boundary does not know which
/// queue presents: the caller gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentReserves {
    /// The queue whose background reservoir receives the reserves.
    pub queue: NativeQueue,
    /// The number of reserves.
    pub count: NonZeroU32,
}

/// Fixed (structure): the shift of the half of the word of a family of [`ReserveBook`] that holds
/// the reserves alive; the low half holds those left to withdraw.
const ALIVE_SHIFT: u32 = u32::BITS;

/// Fixed (structure): the low half of the word of a family of [`ReserveBook`], the reserves left to
/// withdraw.
const WITHDRAW_MASK: u64 = u32::MAX as u64;

/// The two halves of the word of a family: the reserves alive, and those left to withdraw.
#[inline]
fn split(word: u64) -> (u32, u32) {
    // The shift keeps the high half alone, the mask the low half: neither cast drops a bit.
    ((word >> ALIVE_SHIFT) as u32, (word & WITHDRAW_MASK) as u32)
}

/// The word of a family from its two halves.
#[inline]
fn join(alive: u32, to_withdraw: u32) -> u64 {
    (u64::from(alive) << ALIVE_SHIFT) | u64::from(to_withdraw)
}

/// The count of the reserves of presentation of a device, per family, at the rank of its queue:
/// one atomic word each, its high half the reserves made and not yet withdrawn (`alive`, those
/// waiting to be withdrawn included), its low half those that ended surfaces leave to withdraw
/// (`to_withdraw`, never more than `alive` while every push of [`MadeReserves::publish`] is kept,
/// which the places make sure of). Both change together, by one `try_update`, so that no reader
/// ever sees one without the other. Held by the home of the reservoirs and by the leases of the
/// surfaces; it holds no pool.
#[derive(Debug)]
pub(crate) struct ReserveBook {
    families: Box<[AtomicU64]>,
    /// P, the places of the reserves of a queue.
    places: u32,
}

impl ReserveBook {
    /// The word of the family of `queue`; the queue was checked against the families.
    fn word(&self, queue: usize) -> Option<&AtomicU64> {
        self.families.get(queue)
    }

    /// Takes back at most `count` reserves left to withdraw on `queue`: those of a surface ended
    /// before the service point, still in the reservoir. The number taken back.
    fn take_back(&self, queue: usize, count: u32) -> u32 {
        let Some(word) = self.word(queue) else {
            return 0;
        };
        let mut taken = 0;
        // `Relaxed`: the pair says counts only; the pools are published by their queue.
        let _ = word.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            let (alive, to_withdraw) = split(current);
            taken = to_withdraw.min(count);
            (taken > 0).then(|| join(alive, to_withdraw - taken))
        });
        taken
    }

    /// Counts `made` reserves more on `queue`, if they stay within P: whether they do.
    fn claim(&self, queue: usize, made: u32) -> bool {
        let Some(word) = self.word(queue) else {
            return false;
        };
        word.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            let (alive, to_withdraw) = split(current);
            let within = alive
                .checked_add(made)
                .filter(|&alive| alive <= self.places)?;
            Some(join(within, to_withdraw))
        })
        .is_ok()
    }

    /// Gives back what a refused making counted: `made` reserves alive fewer, `taken` left to
    /// withdraw again.
    fn undo(&self, queue: usize, made: u32, taken: u32) {
        if made == 0 && taken == 0 {
            return;
        }
        if let Some(word) = self.word(queue) {
            let _ = word.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                let (alive, to_withdraw) = split(current);
                Some(join(
                    alive.saturating_sub(made),
                    to_withdraw.saturating_add(taken),
                ))
            });
        }
    }

    /// `count` reserves of an ended surface left to withdraw on `queue`: one atomic addition to the
    /// low half, which never carries: it stays below `alive` but for a push refused at the making,
    /// which the places make impossible, and far below the high half in any case.
    fn leave(&self, queue: usize, count: u32) {
        if let Some(word) = self.word(queue) {
            word.fetch_add(u64::from(count), Ordering::Relaxed);
        }
    }

    /// Whether reserves are left to withdraw on `queue`: one atomic read.
    fn pending(&self, queue: usize) -> bool {
        self.word(queue)
            .is_some_and(|word| split(word.load(Ordering::Relaxed)).1 > 0)
    }

    /// Withdraws one reserve of `queue`, if one is left to withdraw: one unit taken from
    /// `to_withdraw` and one from `alive`, together. Whether one was.
    fn withdraw_one(&self, queue: usize) -> bool {
        self.word(queue).is_some_and(|word| {
            word.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                let (alive, to_withdraw) = split(current);
                (to_withdraw > 0).then(|| join(alive.saturating_sub(1), to_withdraw - 1))
            })
            .is_ok()
        })
    }

    /// The reserves alive and left to withdraw of `queue`, for the tests.
    #[cfg(test)]
    fn pair(&self, queue: usize) -> (u32, u32) {
        self.word(queue)
            .map_or((0, 0), |word| split(word.load(Ordering::Relaxed)))
    }
}

/// The reserves of a surface, held by it for its life: its end leaves them to withdraw at the next
/// service point. It holds the count, never the reservoirs, so that the device closes without
/// waiting for its surfaces (P194); after the device, the count it adds to is served by no one,
/// and freed with its last holder.
#[derive(Debug)]
pub(crate) struct ReserveLease {
    book: Arc<ReserveBook>,
    queue: usize,
    count: u32,
}

impl Drop for ReserveLease {
    /// One atomic addition, from any thread, without allocation or wait.
    fn drop(&mut self) {
        self.book.leave(self.queue, self.count);
    }
}

/// The reserves made for a surface while it is made, not yet published: out of every reservoir.
/// Let go before [`MadeReserves::publish`] (a refusal of a later step of the making), it undoes
/// what it did: its pools are let go (new, never submitted, free), the reserves it counted alive
/// are given back, and those it took back are left to withdraw again; nothing is made.
#[derive(Debug)]
pub(crate) struct MadeReserves {
    book: Arc<ReserveBook>,
    queue: NativeQueue,
    count: u32,
    pools: Vec<CommandPool>,
    /// The reserves it counted alive: its pools.
    made: u32,
    /// The reserves it took back from those left to withdraw.
    taken: u32,
}

impl Drop for MadeReserves {
    fn drop(&mut self) {
        self.pools.clear();
        self.book.undo(self.queue.index(), self.made, self.taken);
    }
}

impl MadeReserves {
    /// The end of the making of the surface: its pools pushed into the background reservoir of
    /// their queue (never full, by its places; a push refused, which the places make impossible,
    /// lets the pool go and counts one reserve alive fewer), and the lease the surface keeps.
    pub(crate) fn publish(mut self, home: &PoolHome) -> ReserveLease {
        let queue = self.queue.index();
        let family = home.family(self.queue);
        for pool in self.pools.drain(..) {
            let kept = family.is_some_and(|family| family.background.push(pool).is_ok());
            if !kept {
                self.book.undo(queue, 1, 0);
            }
        }
        self.made = 0;
        self.taken = 0;
        ReserveLease {
            book: Arc::clone(&self.book),
            queue,
            count: self.count,
        }
    }
}

impl PoolHome {
    /// The reserves of presentation of a surface, before its layer (F21 `create_surface`; §3.10):
    /// (a) the queue checked (`gpu.unknown_queue`); (b) at most `count` reserves taken back from
    /// those left to withdraw; (c) the rest counted within P, else `BridgeError::PoolExhausted`;
    /// (d) the rest made, out of every reservoir (under Metal 4, a place refused,
    /// `gpu.table_full`, reads `BridgeError::PoolExhausted`). Any refusal undoes what came before
    /// (the `Drop` of [`MadeReserves`]). Off the image: it allocates.
    pub(crate) fn make_reserves(
        &self,
        device: &BridgeDevice,
        reserves: PresentReserves,
    ) -> Result<MadeReserves, BridgeError> {
        let queue = reserves.queue;
        if queue.index() >= device.queue_count() || self.family(queue).is_none() {
            return Err(BridgeError::UnknownQueue);
        }
        let count = reserves.count.get();
        let mut made = MadeReserves {
            book: Arc::clone(&self.reserves),
            queue,
            count,
            pools: Vec::new(),
            made: 0,
            taken: 0,
        };
        made.taken = self.reserves.take_back(queue.index(), count);
        let new = count - made.taken;
        if !self.reserves.claim(queue.index(), new) {
            return Err(BridgeError::PoolExhausted);
        }
        made.made = new;
        made.pools.reserve_exact(new as usize);
        for _ in 0..new {
            match device.ready_pool(queue) {
                Ok(pool) => made.pools.push(pool),
                Err(BridgeError::TableFull) => return Err(BridgeError::PoolExhausted),
                Err(refused) => return Err(refused),
            }
        }
        Ok(made)
    }

    /// Withdraws the reserves left to withdraw, family by family, at the service point: while some
    /// are left, and only while the background reservoir holds more free pools than
    /// `background_made` (the surplus: fewer pools out of it than reserves alive), a pool comes out
    /// of the reservoir first, then one `try_update` takes one unit of the pair; none to take, the
    /// pool goes back to its place; else it is let go, free, as every pool in the reservoir is.
    /// The withdrawal never takes the part of the background work, so no refusal of
    /// `take_background_pool` nor of `reserve_frame_pools` comes from it. No surplus (its pools in
    /// flight, on the way back, or kept by a worker), nothing is taken and the withdrawal waits
    /// for the next service point; meanwhile the reserves stay counted alive, and a surface made
    /// again takes them back. Cost: without a surface ended, one atomic read per family; while
    /// reserves wait, one read of the length of the reservoir (without a lock) per family; per
    /// reserve withdrawn, that read, a take from a queue without a lock and one atomic exchange.
    fn withdraw_reserves(&self) {
        for (index, family) in self.families.iter().enumerate() {
            while self.reserves.pending(index) {
                // `Relaxed`: a count of pools made, read against the length of the reservoir.
                let base = family.background_made.load(Ordering::Relaxed);
                if family.background.len() <= base {
                    break;
                }
                let Some(pool) = family.background.pop() else {
                    break;
                };
                if self.reserves.withdraw_one(index) {
                    drop(pool);
                } else {
                    let _ = family.background.push(pool);
                    break;
                }
            }
        }
    }

    /// The empty reservoirs of `queues` families, each queue reserved at its bound, the background
    /// reservoir of each family and the way back with the places of the reserves of presentation
    /// too (P per family, apart from the growth). Off the image: it allocates, once.
    pub(crate) fn new(queues: usize, sizes: PoolSizes) -> Result<Arc<Self>, BridgeError> {
        let factor = sizes.max_growth_factor;
        let spare_bound = sizes
            .spare
            .checked_mul(factor)
            .ok_or(BridgeError::InvalidDescription)?;
        let background_bound = sizes
            .background
            .checked_mul(factor)
            .ok_or(BridgeError::InvalidDescription)?;
        let queues_counted = NonZeroUsize::new(queues).ok_or(BridgeError::InvalidDescription)?;
        let bounds = spare_bound
            .checked_add(background_bound.get())
            .ok_or(BridgeError::InvalidDescription)?;
        // P, the places of the reserves of presentation of a queue: what the bound of the pools of
        // a queue leaves past the growth of its reservoirs, none if it leaves nothing; held in a
        // half of the word of a family, so no more than a half holds (the bounds of the setting
        // keep it far below).
        let reserve_places = sizes.max_per_queue.get().saturating_sub(bounds.get());
        let reserve_places = u32::try_from(reserve_places).unwrap_or(u32::MAX);
        let reserve_room = reserve_places as usize;
        let background_room = background_bound
            .checked_add(reserve_room)
            .ok_or(BridgeError::InvalidDescription)?;
        let returning = bounds
            .checked_add(reserve_room)
            .and_then(|room| room.checked_mul(queues_counted))
            .ok_or(BridgeError::InvalidDescription)?;
        // The guard of the parts awaiting their return: a place for every pool the queues may
        // have alive.
        let places = sizes
            .max_per_queue
            .checked_mul(queues_counted)
            .ok_or(BridgeError::InvalidDescription)?;
        Ok(Arc::new(Self {
            families: (0..queues)
                .map(|_| Family {
                    spare: ArrayQueue::new(spare_bound.get()),
                    background: ArrayQueue::new(background_room.get()),
                    spare_made: AtomicUsize::new(0),
                    background_made: AtomicUsize::new(0),
                    spare_refused: AtomicUsize::new(0),
                    background_refused: AtomicUsize::new(0),
                })
                .collect(),
            returning: ArrayQueue::new(returning.get()),
            reserves: Arc::new(ReserveBook {
                families: (0..queues).map(|_| AtomicU64::new(0)).collect(),
                places: reserve_places,
            }),
            spare_start: sizes.spare.get(),
            background_start: sizes.background.get(),
            spare_bound: spare_bound.get(),
            background_bound: background_bound.get(),
            spare_refused: AtomicU64::new(0),
            background_refused: AtomicU64::new(0),
            grown: AtomicU64::new(0),
            in_flight_parts: Arc::new(InFlightParts::new(places)),
        }))
    }

    /// A count of the guard of the parts let go in flight, for a set of parts: off the image.
    pub(crate) fn in_flight_parts(&self) -> Arc<InFlightParts> {
        Arc::clone(&self.in_flight_parts)
    }

    /// The destruction of the device begins ([`InFlightParts::close`]).
    pub(crate) fn close(&self) {
        self.in_flight_parts.close();
    }

    /// For the tests: the one wait of the destruction of the device begins.
    #[cfg(test)]
    pub(crate) fn wait_begins(&self) {
        self.in_flight_parts
            .wait_begun
            .store(true, Ordering::SeqCst);
    }

    /// The parts the guard holds that are free given back ([`InFlightParts::serve`]): the first
    /// step of the service of the reservoirs.
    pub(crate) fn serve_guard(&self) {
        self.in_flight_parts.serve();
    }

    /// The guard of the parts let go in flight emptied, after the one wait of the destruction of
    /// the device ([`InFlightParts::empty_at_close`]). The objects kept.
    pub(crate) fn empty_guard_at_close(&self) -> usize {
        self.in_flight_parts.empty_at_close()
    }

    /// Fills the reservoirs of every family to their starting sizes, each pool with its parts
    /// made, so that its first batch allocates nothing. At the opening, off the image.
    pub(crate) fn fill(&self, device: &BridgeDevice) -> Result<(), BridgeError> {
        for (index, family) in self.families.iter().enumerate() {
            let queue = NativeQueue::from_index(index);
            for _ in 0..self.spare_start {
                self.add(family, Reservoir::Spare, device, queue)?;
            }
            for _ in 0..self.background_start {
                self.add(family, Reservoir::Background, device, queue)?;
            }
        }
        Ok(())
    }

    /// One more pool of `queue` for the reservoir `which` of `family`, counted; its parts made.
    /// Refused past the pools its queue may have alive (`gpu.table_full`). Whether it was kept: a
    /// reservoir full lets it go, not counted.
    fn add(
        &self,
        family: &Family,
        which: Reservoir,
        device: &BridgeDevice,
        queue: NativeQueue,
    ) -> Result<bool, BridgeError> {
        let reservoir = self.reservoir(family, which);
        let pool = device.ready_pool(queue)?;
        let kept = reservoir.pools.push(pool).is_ok();
        if kept {
            reservoir.made.fetch_add(1, Ordering::Relaxed);
        }
        Ok(kept)
    }

    /// The reservoir `which` of `family`: the one match on the sort of a reservoir.
    fn reservoir<'f>(&self, family: &'f Family, which: Reservoir) -> ReservoirOf<'f> {
        match which {
            Reservoir::Spare => ReservoirOf {
                pools: &family.spare,
                made: &family.spare_made,
                refused: &family.spare_refused,
                bound: self.spare_bound,
            },
            Reservoir::Background => ReservoirOf {
                pools: &family.background,
                made: &family.background_made,
                refused: &family.background_refused,
                bound: self.background_bound,
            },
        }
    }

    fn family(&self, queue: NativeQueue) -> Option<&Family> {
        self.families.get(queue.index())
    }

    /// The free pools and the places of the background reservoir of the family of `queue`; a
    /// queue outside the families has none. Three atomic reads and the length of a queue without
    /// a lock: no allocation, no wait.
    fn background_pools(&self, queue: NativeQueue) -> BackgroundPools {
        let Some(family) = self.family(queue) else {
            return BackgroundPools { free: 0, places: 0 };
        };
        // `Relaxed`: counts read for a report, exact at rest only.
        let made = family.background_made.load(Ordering::Relaxed);
        let alive = self
            .reserves
            .word(queue.index())
            .map_or(0, |word| split(word.load(Ordering::Relaxed)).0);
        BackgroundPools {
            free: u32::try_from(family.background.len()).unwrap_or(u32::MAX),
            places: u32::try_from(made)
                .unwrap_or(u32::MAX)
                .saturating_add(alive),
        }
    }

    /// A pool goes back to its reservoir: its own one, or the spare one for a worker's pool, which
    /// then counts among the pools the spare reservoir made, so that its growth stops at its bound.
    /// A reservoir full lets the pool go, its parts that are not free going to the guard (P38).
    fn put_back(&self, pool: CommandPool, origin: Origin) {
        if let Some(family) = self.family(pool.queue()) {
            let reservoir = match origin {
                Origin::Own | Origin::Spare => &family.spare,
                Origin::Background => &family.background,
            };
            if reservoir.push(pool).is_ok() && origin == Origin::Own {
                family.spare_made.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// A pool replaced or let go, to the way back. The way back holds every pool the reservoirs
    /// may make and every reserve of presentation (P places per family), but not the own pools of
    /// the workers replaced: full, the pool is let go, its parts that are not free going to the
    /// guard (P38).
    fn send_back(&self, pool: CommandPool, origin: Origin) {
        let _ = self.returning.push((pool, origin));
    }

    /// At a service point (§3.10): the parts the guard holds that are free are given back
    /// ([`InFlightParts::serve`]); every pool on the way back that is free goes back to its
    /// reservoir, the others wait for the next point; the reserves of presentation that ended
    /// surfaces left are withdrawn from the surplus of each background reservoir alone, past its
    /// `background_made` pools, one read of its length per family that waits
    /// ([`PoolHome::withdraw_reserves`]); then each reservoir grows by
    /// its refusals since the last point, up to its bound. The growths allocate (off the image);
    /// the rest does not.
    pub(crate) fn serve(&self, device: &BridgeDevice) {
        self.serve_guard();
        for _ in 0..self.returning.len() {
            let Some((mut pool, origin)) = self.returning.pop() else {
                break;
            };
            if pool.is_free() {
                self.put_back(pool, origin);
            } else {
                self.send_back(pool, origin);
            }
        }
        self.withdraw_reserves();
        for (index, family) in self.families.iter().enumerate() {
            let queue = NativeQueue::from_index(index);
            self.grow(family, Reservoir::Spare, device, queue);
            self.grow(family, Reservoir::Background, device, queue);
        }
    }

    /// Grows the reservoir `which` of `family` by its refusals since the last service point, up
    /// to its bound. A creation refused (its queue at its bound of pools alive, or Metal refusing)
    /// stops the growth; the refusals not served are forgotten, the growth no longer able to
    /// succeed, and the counts of the refusals of `gpu.status` keep them.
    fn grow(&self, family: &Family, which: Reservoir, device: &BridgeDevice, queue: NativeQueue) {
        let reservoir = self.reservoir(family, which);
        let asked = reservoir.refused.swap(0, Ordering::Relaxed);
        let room = reservoir
            .bound
            .saturating_sub(reservoir.made.load(Ordering::Relaxed));
        for _ in 0..asked.min(room) {
            match self.add(family, which, device, queue) {
                Ok(true) => {
                    self.grown.fetch_add(1, Ordering::Relaxed);
                }
                Ok(false) => {}
                Err(_) => return,
            }
        }
    }

    /// The counts of the reservoirs.
    pub(crate) fn counts(&self) -> PoolCounts {
        PoolCounts {
            spare_refused: self.spare_refused.load(Ordering::Relaxed),
            background_refused: self.background_refused.load(Ordering::Relaxed),
            grown: self.grown.load(Ordering::Relaxed),
            dropped_in_flight: self.in_flight_parts.sets(),
        }
    }

    /// A refusal of a reservoir of `family`, counted for the report and for the growth.
    fn refuse(&self, family: &Family, reservoir: Reservoir) -> PoolExhausted {
        match reservoir {
            Reservoir::Spare => {
                family.spare_refused.fetch_add(1, Ordering::Relaxed);
                self.spare_refused.fetch_add(1, Ordering::Relaxed);
                PoolExhausted {
                    reservoir,
                    size: self.spare_start,
                }
            }
            Reservoir::Background => {
                family.background_refused.fetch_add(1, Ordering::Relaxed);
                self.background_refused.fetch_add(1, Ordering::Relaxed);
                PoolExhausted {
                    reservoir,
                    size: self.background_start,
                }
            }
        }
    }
}

/// The pool of a worker of a frame (F15): a command pool, which [`crate::BridgeDevice::reserve_frame_pools`]
/// may exchange, at the start of an image, for a free one. Let go, a pool taken from a
/// reservoir goes back to it, once free.
#[derive(Debug)]
pub struct FramePool {
    pool: CommandPool,
    origin: Origin,
    /// The pool it replaced during a reservation, until the reservation is done.
    displaced: Option<(CommandPool, Origin)>,
    home: Arc<PoolHome>,
}

/// The pool of a batch of loading or of background work (F15, P114): taken from the background
/// reservoir of its family, back to it once let go and free.
#[derive(Debug)]
pub struct BackgroundPool {
    pool: CommandPool,
    home: Arc<PoolHome>,
}

impl Deref for FramePool {
    type Target = CommandPool;

    fn deref(&self) -> &CommandPool {
        &self.pool
    }
}

impl DerefMut for FramePool {
    fn deref_mut(&mut self) -> &mut CommandPool {
        &mut self.pool
    }
}

impl Deref for BackgroundPool {
    type Target = CommandPool;

    fn deref(&self) -> &CommandPool {
        &self.pool
    }
}

impl DerefMut for BackgroundPool {
    fn deref_mut(&mut self) -> &mut CommandPool {
        &mut self.pool
    }
}

impl Drop for FramePool {
    /// A pool of a reservoir goes back by the way back (a thread that dies unwinds here); the
    /// worker's own pool is let go, its parts that are not free going to the guard (P38).
    fn drop(&mut self) {
        if let Some((displaced, origin)) = self.displaced.take() {
            self.home.send_back(displaced, origin);
        }
        if self.origin != Origin::Own {
            self.home.send_back(self.pool.split_off(), self.origin);
        }
    }
}

impl Drop for BackgroundPool {
    /// Back to its reservoir by the way back, once free.
    fn drop(&mut self) {
        self.home
            .send_back(self.pool.split_off(), Origin::Background);
    }
}

impl FramePool {
    /// Whether it keeps its pool for this image: free, and not borrowed from the background
    /// reservoir (a borrowed pool goes back to it as soon as a spare one replaces it).
    fn keeps(&mut self) -> bool {
        self.origin != Origin::Background && self.pool.is_free()
    }

    /// Undoes an exchange: the pool taken goes back to its reservoir, the one held comes back.
    fn undo(&mut self) {
        if let Some((held, origin)) = self.displaced.take() {
            let taken = core::mem::replace(&mut self.pool, held);
            let taken_origin = core::mem::replace(&mut self.origin, origin);
            self.home.put_back(taken, taken_origin);
        }
    }

    /// The pool replaced, to the way back, once the reservation holds.
    fn settle(&mut self) {
        if let Some((held, origin)) = self.displaced.take() {
            self.home.send_back(held, origin);
        }
    }
}

impl BridgeDevice {
    /// The own pool of a worker of a frame, for batches of `queue`, its parts made (F15). Off the
    /// image.
    pub fn create_frame_pool(&self, queue: NativeQueue) -> Result<FramePool, BridgeError> {
        Ok(FramePool {
            pool: self.ready_pool(queue)?,
            origin: Origin::Own,
            displaced: None,
            home: Arc::clone(self.pool_home()),
        })
    }

    /// Takes the pools of an image, at its start, before any recording (F15, P115; §3.10): each
    /// pool of `pools` still busy is exchanged for a free pool of its family, of the spare
    /// reservoir, else of the background one, and goes to the way back of the device; a pool
    /// borrowed from the background reservoir goes back as soon as a spare one replaces it. A
    /// take that fails undoes the exchanges already made, in reverse order, and refuses the image
    /// (`gpu.pool_exhausted`, counted, the reservoir grown at the next service point): `pools` is
    /// as it was.
    ///
    /// Cost per pool: one atomic read; for a pool whose parts came home by its box (a spent batch
    /// let go, not given back by `recycle`), the take from the box, two atomic reads, a
    /// compare-and-swap and a store; for a pool whose parts are home, under Metal 4 one atomic
    /// read (and one message to its event for parts that presented), under Metal 3 one message;
    /// per exchange, a take and a push on queues without a lock, and no count of the reservoirs
    /// taken. No allocation, no wait.
    pub fn reserve_frame_pools(&self, pools: &mut [FramePool]) -> Result<(), PoolExhausted> {
        for index in 0..pools.len() {
            if let Err(refused) = Self::reserve_one(&mut pools[index]) {
                for done in pools[..index].iter_mut().rev() {
                    done.undo();
                }
                return Err(refused);
            }
        }
        for pool in pools.iter_mut() {
            pool.settle();
        }
        Ok(())
    }

    /// The reservation of one pool: kept, or exchanged for a pool of its family, the one it held
    /// waiting for the end of the reservation. The fields borrowed apart: the reservoirs are read
    /// through the pool's own count of them, never counted again.
    fn reserve_one(slot: &mut FramePool) -> Result<(), PoolExhausted> {
        if slot.keeps() {
            return Ok(());
        }
        let FramePool {
            pool,
            origin,
            displaced,
            home,
        } = slot;
        let Some(family) = home.family(pool.queue()) else {
            return Ok(());
        };
        let (taken, taken_origin) = match family.spare.pop() {
            Some(spare) => (spare, Origin::Spare),
            // No spare: a borrowed pool that is free stays for this image.
            None if *origin == Origin::Background && pool.is_free() => return Ok(()),
            None => match family.background.pop() {
                Some(borrowed) => (borrowed, Origin::Background),
                None => return Err(home.refuse(family, Reservoir::Spare)),
            },
        };
        let held = core::mem::replace(pool, taken);
        let held_origin = core::mem::replace(origin, taken_origin);
        *displaced = Some((held, held_origin));
        Ok(())
    }

    /// A pool of the background reservoir of the family of `queue` (F15, P114): refused, counted,
    /// when it is empty (`gpu.pool_exhausted`), the reservoir grown at the next service point;
    /// refused, nothing counted, for a queue past the queues of the device (`gpu.unknown_queue`).
    /// One take on a queue without a lock; no allocation, no wait.
    pub fn take_background_pool(
        &self,
        queue: NativeQueue,
    ) -> Result<BackgroundPool, BackgroundRefusal> {
        let home = self.pool_home();
        let family = home
            .family(queue)
            .ok_or(BackgroundRefusal::Refused(BridgeError::UnknownQueue))?;
        match family.background.pop() {
            Some(pool) => Ok(BackgroundPool {
                pool,
                home: Arc::clone(home),
            }),
            None => Err(BackgroundRefusal::Exhausted(
                home.refuse(family, Reservoir::Background),
            )),
        }
    }

    /// The counts of the reservoirs (`gpu.status`, `gpu.pools.grown`).
    pub fn pool_counts(&self) -> PoolCounts {
        self.pool_home().counts()
    }

    /// The free pools and the places of the background reservoir of the family of `queue`
    /// ([`BackgroundPools`]; F1, a read without a call to Metal); a queue outside the families
    /// gives `{ free: 0, places: 0 }`. No allocation, no lock, no wait; exact at rest only.
    pub fn count_background_pools(&self, queue: NativeQueue) -> BackgroundPools {
        self.pool_home().background_pools(queue)
    }

    /// P, the places of the reserves of presentation of each queue: `gpu.pools.max_per_queue` −
    /// (`spare` + `background`) × `max_growth_factor`, saturated at zero, read at the opening. The
    /// size the refusal `BridgeError::PoolExhausted` of `create_surface` names. One read.
    pub fn present_reserve_places(&self) -> usize {
        self.pool_home().reserves.places as usize
    }
}

#[cfg(test)]
impl PoolHome {
    /// The pools in a reservoir of the family of `queue` now, for the tests.
    pub(crate) fn len(&self, queue: NativeQueue, reservoir: Reservoir) -> usize {
        self.family(queue).map_or(0, |family| match reservoir {
            Reservoir::Spare => family.spare.len(),
            Reservoir::Background => family.background.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{FAULT_DELAY, allocations, options, paths};
    use crate::device::{OpenOptions, open};
    use crate::epoch::BatchKind;
    use crate::queue::ApiPath;
    use crate::test_support::{Must, metal4_adapter, wait_until};
    use core::time::Duration;
    use objc2_metal::MTLSharedEvent;

    /// `pools_are_reserved_without_allocation` (F15, P115): two workers whose
    /// pools are busy take, at the start of an image, a spare pool, then a pool of the background
    /// reservoir of the family, without an allocation, and open their batches; the busy pools come
    /// back as spares once free. A reservation that fails half way undoes what it took, the array
    /// as it was, and is counted; the busy pools came back as spares and count among its pools, so
    /// the next service point, the reservoir at its bound, grows nothing, and the reservation
    /// passes. On each path.
    #[test]
    fn pools_are_reserved_without_allocation() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let queue = device.queue(0).must();
            let mut frames = [
                device.create_frame_pool(queue).must(),
                device.create_frame_pool(queue).must(),
            ];
            let first = device.open_batch(&mut frames[0], BatchKind::Image).must();
            let second = device.open_batch(&mut frames[1], BatchKind::Image).must();
            crate::prime_this_thread();
            let (counted, reserved) = allocations(|| device.reserve_frame_pools(&mut frames));
            assert_eq!(reserved, Ok(()), "{api:?}");
            assert_eq!(counted, 0, "{api:?}: the reservation allocated");
            let home = device.pool_home();
            assert_eq!(home.len(queue, Reservoir::Spare), 0, "{api:?}");
            assert_eq!(home.len(queue, Reservoir::Background), 0, "{api:?}");
            let third = device.open_batch(&mut frames[0], BatchKind::Image).must();
            let fourth = device.open_batch(&mut frames[1], BatchKind::Image).must();
            drop((first, second));
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let home = device.pool_home();
            assert_eq!(
                home.len(queue, Reservoir::Spare),
                2,
                "{api:?}: the pools replaced, free, are spares"
            );
            // Another worker takes one spare: the next reservation fails half way.
            let mut other = [device.create_frame_pool(queue).must()];
            let fifth = device.open_batch(&mut other[0], BatchKind::Image).must();
            device.reserve_frame_pools(&mut other).must();
            let refused = device.pool_counts().spare_refused;
            assert_eq!(
                device.reserve_frame_pools(&mut frames),
                Err(PoolExhausted {
                    reservoir: Reservoir::Spare,
                    size: 1,
                }),
                "{api:?}"
            );
            assert_eq!(device.pool_counts().spare_refused, refused + 1, "{api:?}");
            assert_eq!(
                home.len(queue, Reservoir::Spare),
                1,
                "{api:?}: the exchange undone, the spare back"
            );
            assert!(
                frames.iter_mut().all(|frame| !frame.is_free()),
                "{api:?}: the pools as they were"
            );
            drop((third, fourth, fifth));
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            assert_eq!(
                device.pool_counts().grown,
                0,
                "{api:?}: the own pools replaced filled the spare reservoir to its bound: nothing grown"
            );
            assert_eq!(device.reserve_frame_pools(&mut frames), Ok(()), "{api:?}");
        }
    }

    /// A pool whose parts are out, in a batch submitted and not given back yet, is busy even once
    /// the GPU reached its value: it opens no batch, which would make other parts on the path of an
    /// image, and the reservation exchanges it, without an allocation. The spent batch, on another
    /// thread, is let go, or given to the pool that replaced it and refused: its parts come home by
    /// the box of their pool, which the service point puts back with the spares, holding the same
    /// set of parts, its only one, which its next opening takes again. On each path.
    #[test]
    fn pool_with_parts_out_is_swapped_without_allocating() {
        for (adapter, api) in paths() {
            for refused in [false, true] {
                let mut opened = open(adapter, &options(api)).must();
                let device = &opened.device;
                let queue = device.queue(0).must();
                let mut frames = [device.create_frame_pool(queue).must()];
                let mut batches = vec![device.open_batch(&mut frames[0], BatchKind::Image).must()];
                let mut spent = Vec::with_capacity(batches.len());
                let value = device.submit(&mut batches, &[], &mut spent).must();
                let spent = spent.pop().must();
                let parts = spent.parts_address();
                let began = std::time::Instant::now();
                // The GPU done, and, under Metal 4, Metal too: the parts are then free once home.
                while device.completed(queue) < value
                    || !device.timelines().feedback_up_to(queue, value)
                {
                    assert!(began.elapsed() < FAULT_DELAY, "{api:?}: never reached");
                    std::thread::yield_now();
                }
                assert!(!frames[0].is_free(), "{api:?}: its parts are out");
                assert_eq!(
                    device
                        .open_batch(&mut frames[0], BatchKind::Image)
                        .map(|_| ())
                        .err(),
                    Some(BridgeError::PoolBusy),
                    "{api:?}"
                );
                crate::prime_this_thread();
                let (counted, reserved) = allocations(|| device.reserve_frame_pools(&mut frames));
                assert_eq!(reserved, Ok(()), "{api:?}");
                assert_eq!(counted, 0, "{api:?}: the reservation allocated");
                assert!(frames[0].is_free(), "{api:?}: exchanged for a free pool");
                let spares = device.pool_home().len(queue, Reservoir::Spare);
                let replacing = &mut frames[0];
                std::thread::scope(|scope| {
                    scope.spawn(move || {
                        if refused {
                            assert_eq!(
                                replacing.recycle(spent).err(),
                                Some(BridgeError::PoolMismatch),
                                "{api:?}"
                            );
                        } else {
                            drop(spent);
                        }
                    });
                });
                opened.service.service(&opened.device).must();
                let device = &opened.device;
                assert_eq!(
                    device.pool_home().len(queue, Reservoir::Spare),
                    spares + 1,
                    "{api:?}: back with the spares"
                );
                // A worker whose own pool is busy takes the spare: the pool that came home.
                let mut others = [device.create_frame_pool(queue).must()];
                let busy = device.open_batch(&mut others[0], BatchKind::Image).must();
                device.reserve_frame_pools(&mut others).must();
                assert_eq!(
                    others[0].parts_address(),
                    Some(parts),
                    "{api:?}: home with its parts"
                );
                let again = device.open_batch(&mut others[0], BatchKind::Image).must();
                assert_eq!(
                    others[0].sets_made(),
                    1,
                    "{api:?}: its only set, taken again"
                );
                others[0].discard(again).must();
                drop(busy);
            }
        }
    }

    /// `pool_creation_never_takes_the_submission_token` (§3.11): under Metal 4, the token of a
    /// queue held, as by a submission running, pools are made on another thread (`create_pool`,
    /// then `create_frame_pool`): they are made, the token still held; then a submission of a
    /// batch of each passes, neither `gpu.queue_busy` nor `gpu.invalid_description`.
    #[test]
    fn pool_creation_never_takes_the_submission_token() {
        let Some(adapter) = metal4_adapter() else {
            return;
        };
        let opened = open(adapter, &options(ApiPath::Metal4)).must();
        let device = &opened.device;
        let queue = device.queue(0).must();
        let held = device.timelines().take_token(queue).must();
        let (pool, frame) = std::thread::scope(|scope| {
            scope
                .spawn(|| (device.create_pool(queue), device.create_frame_pool(queue)))
                .join()
                .must()
        });
        let (mut pool, mut frame) = (pool.must(), frame.must());
        assert_eq!(
            device.timelines().take_token(queue).map(|_| ()).err(),
            Some(BridgeError::QueueBusy),
            "the token stays held"
        );
        drop(held);
        let mut batches = vec![
            device.open_batch(&mut pool, BatchKind::Image).must(),
            device.open_batch(&mut frame, BatchKind::Image).must(),
        ];
        let mut spent = Vec::with_capacity(batches.len());
        assert!(device.submit(&mut batches, &[], &mut spent).is_ok());
    }

    /// `pools_past_their_bound_are_refused` (§3.11): under Metal 4, with a bound of the test, the
    /// pool of too many is refused (`gpu.table_full`), a pool let go gives its place back, once,
    /// and a pool that goes back to its reservoir keeps it; another queue counts its own. A growth
    /// of a reservoir refused at the bound forgets the refusals it did not serve, and does not
    /// grow once a place is free; the count of the refusals of `gpu.status` keeps them. An opening
    /// whose reservoirs start past the bound is refused (`gpu.table_full`).
    #[test]
    fn pools_past_their_bound_are_refused() {
        let Some(adapter) = metal4_adapter() else {
            return;
        };
        let bounded = |bound| OpenOptions {
            pools: PoolSizes {
                max_per_queue: NonZeroUsize::new(bound).must(),
                ..options(ApiPath::Metal4).pools
            },
            ..options(ApiPath::Metal4)
        };
        // The two pools the reservoirs start with, and one more.
        let mut opened = open(adapter, &bounded(3)).must();
        let device = &opened.device;
        let queue = device.queue(0).must();
        let extra = device.create_pool(queue).must();
        assert_eq!(
            device.create_pool(queue).err(),
            Some(BridgeError::TableFull)
        );
        assert_eq!(
            device.create_frame_pool(queue).map(|_| ()).err(),
            Some(BridgeError::TableFull)
        );
        assert!(device.create_pool(device.queue(1).must()).is_ok());
        let background = device.take_background_pool(queue).must();
        let exhausted = device.take_background_pool(queue).map(|_| ()).err();
        assert!(
            matches!(exhausted, Some(BackgroundRefusal::Exhausted(_))),
            "refused once"
        );
        assert_eq!(
            exhausted.map(|refused| refused.code()),
            Some(t3dd_gpu_words::codes::POOL_EXHAUSTED.as_str())
        );
        assert_eq!(device.pool_counts().background_refused, 1);
        drop(background);
        assert_eq!(
            device.create_pool(queue).err(),
            Some(BridgeError::TableFull),
            "the pool gone back to its reservoir keeps its place"
        );
        opened.service.service(&opened.device).must();
        assert_eq!(opened.device.pool_counts().grown, 0, "refused at the bound");
        drop(extra);
        opened.service.service(&opened.device).must();
        let device = &opened.device;
        assert_eq!(
            device.pool_counts(),
            PoolCounts {
                spare_refused: 0,
                background_refused: 1,
                grown: 0,
                dropped_in_flight: 0,
            },
            "the refusal counted, not served again"
        );
        assert_eq!(device.pool_home().len(queue, Reservoir::Background), 1);
        assert_eq!(
            open(adapter, &bounded(1)).map(|_| ()).err(),
            Some(BridgeError::TableFull)
        );
    }

    /// `own_pool_let_go_by_a_full_way_back_keeps_nothing_past_its_feedback` (§3.10, P4, P209):
    /// under Metal 3, a worker's own pool, busy with its parts home from a batch the GPU holds,
    /// exchanged by the reservation while the way back is full, is let go: its parts go to the
    /// guard of the device, counted once, nothing kept until the end of the process, their objects
    /// alive. The GPU let go, the next service point gives them back: their objects go. Under
    /// Metal 4 the way back is never full: it has a place for every place of the queues of the
    /// device (the places of the reserves of presentation included), and every pool alive takes
    /// one of them.
    #[test]
    fn own_pool_let_go_by_a_full_way_back_keeps_nothing_past_its_feedback() {
        let Some((adapter, api)) = paths().into_iter().find(|&(_, api)| api == ApiPath::Metal3)
        else {
            return;
        };
        let mut opened = open(adapter, &options(api)).must();
        let device = &opened.device;
        let queue = device.queue(0).must();
        let mut frames = [device.create_frame_pool(queue).must()];
        let batch = device.open_batch(&mut frames[0], BatchKind::Image).must();
        let held = batch.hold_on_gpu(device);
        let mut batches = vec![batch];
        let mut spent = Vec::with_capacity(batches.len());
        let value = device.submit(&mut batches, &[], &mut spent).must();
        let spent = spent.pop().must();
        let watched = spent.watch();
        frames[0].recycle(spent).must();
        let home = device.pool_home();
        while !home.returning.is_full() {
            home.send_back(device.create_pool(queue).must(), Origin::Spare);
        }
        let commands = crate::encode::commands_kept_on_this_thread();
        device.reserve_frame_pools(&mut frames).must();
        assert_eq!(
            (
                device.pool_counts().dropped_in_flight,
                crate::encode::commands_kept_on_this_thread() - commands
            ),
            (1, 0),
            "held by the guard, counted once"
        );
        assert!(watched.iter().all(|object| object.load().is_some()));
        held.setSignaledValue(1);
        wait_until("never done", || device.completed(queue) >= value);
        opened.service.service(&opened.device).must();
        for object in &watched {
            wait_until("kept past their value", || object.load().is_none());
        }
    }

    /// A device of the tests of the guard, opened with `close_wait`, whose guard holds one set of
    /// parts let go in flight: its guard, the event that holds the GPU on their batch, and their
    /// objects.
    struct LetGoInFlight {
        opened: crate::device::OpenedDevice,
        guard: Arc<InFlightParts>,
        held: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn MTLSharedEvent>>,
        watched: Vec<objc2::rc::Weak<objc2::runtime::AnyObject>>,
    }

    /// A set of parts let go in flight by [`let_one_go`]: the event that holds the GPU on their
    /// batch, their objects, and the value of their submission.
    struct OneLetGo {
        held: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn MTLSharedEvent>>,
        watched: Vec<objc2::rc::Weak<objc2::runtime::AnyObject>>,
        value: u64,
    }

    /// Makes a pool of `queue`, sends a batch of it that the GPU holds, and lets the pool go with
    /// its parts home: they die while the GPU runs, so they go to the guard of the device.
    fn let_one_go(device: &BridgeDevice, queue: NativeQueue) -> OneLetGo {
        let mut pool = device.create_pool(queue).must();
        let batch = device.open_batch(&mut pool, BatchKind::Image).must();
        let held = batch.hold_on_gpu(device);
        let mut batches = vec![batch];
        let mut spent = Vec::with_capacity(batches.len());
        let value = device.submit(&mut batches, &[], &mut spent).must();
        let spent = spent.pop().must();
        let watched = spent.watch();
        pool.recycle(spent).must();
        drop(pool);
        OneLetGo {
            held,
            watched,
            value,
        }
    }

    /// Opens a device on `api` with `close_wait` and lets one set of parts go in flight
    /// ([`let_one_go`]): into the guard, counted once.
    fn let_go_in_flight(adapter: u64, api: ApiPath, close_wait: Duration) -> LetGoInFlight {
        let opened = open(
            adapter,
            &OpenOptions {
                close_wait,
                ..options(api)
            },
        )
        .must();
        let device = &opened.device;
        let queue = device.queue(0).must();
        let guard = device.pool_home().in_flight_parts();
        let OneLetGo { held, watched, .. } = let_one_go(device, queue);
        assert_eq!(guard.sets(), 1, "{api:?}: let go in flight, into the guard");
        LetGoInFlight {
            opened,
            guard,
            held,
            watched,
        }
    }

    /// `guard_emptied_at_the_destruction` (§3.10, P4, P209): the destruction of a device empties
    /// its guard of the parts awaiting their return after its one wait, and nothing of it twice.
    /// The wait reached (the GPU let go by another thread only once the destruction raised, in the
    /// tests alone, the fact that its one wait begins: the parts are so not free before that wait,
    /// by construction): what the guard held is given back, nothing kept. The
    /// deadline passed: what it held is kept until the end of the process, once, and the last
    /// count of the guard keeps nothing more. A set pushed after the emptying (a push that read
    /// the destruction not begun yet; the test puts one back by hand): the last count of the
    /// guard keeps it. Each counted once in play as a set let go in flight, never at close. Each
    /// wait for a fact, bounded only by the delay of a fault. On each path.
    #[test]
    fn guard_emptied_at_the_destruction() {
        use crate::encode::commands_kept_on_this_thread;
        for (adapter, api) in paths() {
            // The wait reached.
            let LetGoInFlight {
                opened,
                guard,
                held,
                watched,
            } = let_go_in_flight(adapter, api, FAULT_DELAY);
            let crate::device::OpenedDevice {
                device,
                watcher,
                service,
            } = opened;
            let commands = commands_kept_on_this_thread();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    wait_until("the wait of the destruction never began", || {
                        guard.wait_begun.load(Ordering::SeqCst)
                    });
                    held.setSignaledValue(1);
                });
                drop(device);
            });
            assert_eq!(
                commands_kept_on_this_thread() - commands,
                0,
                "{api:?}: kept by a close whose wait was reached"
            );
            for object in &watched {
                wait_until("held by the guard past the destruction", || {
                    object.load().is_none()
                });
            }
            assert_eq!(guard.sets(), 1, "{api:?}: a close counted as a fault");
            drop((watcher, service, held));

            // The deadline passed.
            let LetGoInFlight {
                opened,
                guard,
                held,
                watched,
            } = let_go_in_flight(adapter, api, Duration::ZERO);
            let commands = commands_kept_on_this_thread();
            drop(opened);
            assert_eq!(
                commands_kept_on_this_thread() - commands,
                1,
                "{api:?}: what the guard held, kept at close"
            );
            assert!(watched.iter().all(|object| object.load().is_some()));
            assert_eq!(guard.sets(), 1, "{api:?}: a close counted as a fault");
            assert_eq!(Arc::strong_count(&guard), 1, "the last count of the guard");
            drop(guard);
            assert_eq!(
                commands_kept_on_this_thread() - commands,
                1,
                "{api:?}: kept twice"
            );
            held.setSignaledValue(1);
            // Nothing written says a queue retains the event it waits on, and the device that
            // would await it is gone: the event is kept.
            let _kept = objc2::rc::Retained::into_raw(held);

            // A set pushed after the emptying.
            let LetGoInFlight {
                opened,
                guard,
                held,
                watched,
            } = let_go_in_flight(adapter, api, Duration::ZERO);
            let late = guard.awaiting.pop().must();
            let commands = commands_kept_on_this_thread();
            drop(opened);
            assert_eq!(
                commands_kept_on_this_thread() - commands,
                0,
                "{api:?}: the guard, emptied at close, held nothing"
            );
            assert!(guard.awaiting.push(late).is_ok());
            assert_eq!(Arc::strong_count(&guard), 1, "the last count of the guard");
            drop(guard);
            assert_eq!(
                commands_kept_on_this_thread() - commands,
                1,
                "{api:?}: the set pushed late, kept by the last count of the guard"
            );
            assert!(watched.iter().all(|object| object.load().is_some()));
            held.setSignaledValue(1);
            // As above: the event is kept.
            let _kept = objc2::rc::Retained::into_raw(held);
        }
    }

    /// Under Metal 3, a device of one queue opened with `gpu.pools.max_per_queue` at the low bound
    /// of its declaration, one (the least its type holds): its guard holds one set. `None` on a
    /// machine without an adapter at the floor, said by [`paths`].
    fn one_set_guard() -> Option<crate::device::OpenedDevice> {
        let (adapter, api) = paths()
            .into_iter()
            .find(|(_, api)| *api == ApiPath::Metal3)?;
        let lowest = OpenOptions {
            queues: NonZeroUsize::MIN,
            pools: PoolSizes {
                max_per_queue: NonZeroUsize::MIN,
                ..options(api).pools
            },
            ..options(api)
        };
        Some(open(adapter, &lowest).must())
    }

    /// `full_guard_keeps_the_set_it_refuses` (§3.10, P4): under Metal 3, which has no places of
    /// pools, a device of one queue opened with `gpu.pools.max_per_queue` at the low bound of its
    /// declaration, one (the least its type holds), has a guard of one set. One pool more than the
    /// guard holds, its size read on it, let go in flight: the guard takes the first sets; the
    /// last, refused by the guard full, is kept until the end of the process, its commands counted;
    /// every one is counted as a set let go in flight. The GPU let go, the next service point gives
    /// the guarded sets back; the last stays kept. Metal 3 is the path of every adapter at the
    /// floor; on a machine without one, said skipped.
    #[test]
    fn full_guard_keeps_the_set_it_refuses() {
        let Some(mut opened) = one_set_guard() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let guard = device.pool_home().in_flight_parts();
        // The pools let go in flight: one more than the guard holds.
        let let_go = guard.awaiting.capacity() + 1;
        let commands = crate::encode::commands_kept_on_this_thread();
        let mut held = Vec::with_capacity(let_go);
        let mut watched = Vec::with_capacity(let_go);
        let mut last = 0;
        for _ in 0..let_go {
            let one = let_one_go(device, queue);
            held.push(one.held);
            watched.push(one.watched);
            last = one.value;
        }
        assert_eq!(
            (
                guard.sets(),
                crate::encode::commands_kept_on_this_thread() - commands
            ),
            (u64::try_from(let_go).must(), 1),
            "each counted as let go in flight, the one the guard refused kept"
        );
        for event in &held {
            event.setSignaledValue(1);
        }
        wait_until("the GPU never reached the last value", || {
            device.completed(queue) >= last
        });
        opened.service.service(&opened.device).must();
        let (guarded, refused) = watched.split_at(let_go - 1);
        for object in guarded.iter().flatten() {
            wait_until("held by the guard past the service point", || {
                object.load().is_none()
            });
        }
        assert!(
            refused
                .iter()
                .flatten()
                .all(|object| object.load().is_some()),
            "the set the guard refused given back"
        );
        assert_eq!(
            crate::encode::commands_kept_on_this_thread() - commands,
            1,
            "kept again"
        );
        drop(opened);
        drop(held);
    }

    /// `push_back_refused_by_a_full_guard_keeps_the_set` (§3.10, P4): under Metal 3, a guard of one
    /// set ([`one_set_guard`]); a set taken out of it by hand, a second let go into it; the
    /// service point reads the second not free and, before it pushes it back, the test has the
    /// first pushed in, as another thread would: the guard full, the push back is refused, and
    /// the second set is kept until the end of the process, its commands counted, while the
    /// first stays guarded. The GPU let go, the next service point gives the first back; the
    /// second stays kept. One thread, no wait but for a fact.
    #[test]
    fn push_back_refused_by_a_full_guard_keeps_the_set() {
        use crate::encode::commands_kept_on_this_thread;
        let Some(mut opened) = one_set_guard() else {
            return;
        };
        let device = &opened.device;
        let queue = device.queue(0).must();
        let guard = device.pool_home().in_flight_parts();
        let first = let_one_go(device, queue);
        let taken = guard.awaiting.pop().must();
        let second = let_one_go(device, queue);
        assert!(guard.pushed_before_push_back.push(taken).is_ok());
        let commands = commands_kept_on_this_thread();
        opened.service.service(&opened.device).must();
        assert_eq!(
            (
                commands_kept_on_this_thread() - commands,
                guard.awaiting.len()
            ),
            (1, 1),
            "the set whose push back the full guard refused, kept; the other, guarded"
        );
        for event in [&first.held, &second.held] {
            event.setSignaledValue(1);
        }
        let device = &opened.device;
        wait_until("the GPU never reached the last value", || {
            device.completed(queue) >= second.value
        });
        opened.service.service(&opened.device).must();
        for object in &first.watched {
            wait_until("held by the guard past the service point", || {
                object.load().is_none()
            });
        }
        assert!(
            second.watched.iter().all(|object| object.load().is_some()),
            "the set whose push back was refused given back"
        );
        assert_eq!(commands_kept_on_this_thread() - commands, 1, "kept again");
        drop(opened);
        drop((first, second));
    }

    /// `pool_of_a_dead_thread_returns_to_its_reservoir` (§3.10): a thread that dies
    /// holding a background pool, and a frame pool that took a spare one, lets them go as it
    /// unwinds; the service point after puts them back in their reservoirs, and the worker's own
    /// pool, replaced, with the spares. On each path.
    #[test]
    fn pool_of_a_dead_thread_returns_to_its_reservoir() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let queue = device.queue(0).must();
            let died = std::thread::scope(|scope| {
                scope
                    .spawn(|| {
                        let _background = device.take_background_pool(queue).must();
                        let mut frames = [device.create_frame_pool(queue).must()];
                        let _open = device.open_batch(&mut frames[0], BatchKind::Image).must();
                        device.reserve_frame_pools(&mut frames).must();
                        panic!("the thread dies with its pools in hand");
                    })
                    .join()
                    .is_err()
            });
            assert!(died, "{api:?}");
            let home = device.pool_home();
            assert_eq!(home.len(queue, Reservoir::Spare), 0, "{api:?}");
            assert_eq!(home.len(queue, Reservoir::Background), 0, "{api:?}");
            opened.service.service(&opened.device).must();
            let home = opened.device.pool_home();
            assert_eq!(home.len(queue, Reservoir::Background), 1, "{api:?}");
            assert_eq!(home.len(queue, Reservoir::Spare), 2, "{api:?}");
        }
    }

    /// `unknown_queue_is_refused_by_name_and_not_counted` (F15): a queue past the queues of the
    /// device, as a queue of a device of more queues would be, is refused by `gpu.unknown_queue`,
    /// and nothing is counted: it is not a want of pools. On each path.
    #[test]
    fn unknown_queue_is_refused_by_name_and_not_counted() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let past = NativeQueue::from_index(options(api).queues.get());
            let counts = device.pool_counts();
            let refused = device.take_background_pool(past).map(|_| ()).err();
            assert_eq!(
                refused,
                Some(BackgroundRefusal::Refused(BridgeError::UnknownQueue)),
                "{api:?}"
            );
            assert_eq!(
                refused.map(|refused| refused.code()),
                Some(t3dd_gpu_words::codes::UNKNOWN_QUEUE.as_str()),
                "{api:?}"
            );
            assert_eq!(device.pool_counts(), counts, "{api:?}: nothing counted");
        }
    }

    /// The places of the reserves of a book of one family in the tests.
    const BOOK_PLACES: u32 = 3;

    /// `reserve_book_counts_within_its_places` (F15, F21): the count of the reserves of a family,
    /// without a native pool. Reserves past the places are refused, nothing counted; those an
    /// ended surface leaves to withdraw are taken back before any new one is counted; a making
    /// undone gives back what it counted and took back; a withdrawal takes one unit of each half
    /// together, and none once nothing is left to withdraw.
    #[test]
    fn reserve_book_counts_within_its_places() {
        let book = ReserveBook {
            families: Box::new([AtomicU64::new(0)]),
            places: BOOK_PLACES,
        };
        assert!(book.claim(0, BOOK_PLACES), "the places, all of them");
        assert!(!book.claim(0, 1), "one past the places");
        assert_eq!(
            book.pair(0),
            (BOOK_PLACES, 0),
            "nothing counted by a refusal"
        );
        book.leave(0, 2);
        assert!(book.pending(0));
        assert_eq!(book.take_back(0, 1), 1, "one taken back");
        assert_eq!(book.pair(0), (BOOK_PLACES, 1));
        book.undo(0, 0, 1);
        assert_eq!(
            book.pair(0),
            (BOOK_PLACES, 2),
            "the one taken back left again"
        );
        assert!(book.withdraw_one(0));
        assert_eq!(book.pair(0), (BOOK_PLACES - 1, 1), "both halves, together");
        assert!(book.withdraw_one(0));
        assert!(!book.withdraw_one(0), "nothing left to withdraw");
        assert!(!book.pending(0));
        assert_eq!(book.pair(0), (1, 0));
        assert!(book.claim(0, 2), "the places withdrawn are free again");
        book.undo(0, 2, 0);
        assert_eq!(book.pair(0), (1, 0), "a making undone");
    }

    /// `a_lease_does_not_hold_the_reservoirs` (F21, P194): a weak reference to the reservoirs of a
    /// device, taken before it closes, no longer upgrades once the device is closed, while a lease
    /// of reserves of a surface still lives; letting the lease go then does not panic (what is
    /// kept at close is read by the test of the surface, whose binary runs one test at a time).
    /// On each path.
    #[test]
    fn a_lease_does_not_hold_the_reservoirs() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let reserves = PresentReserves {
                queue: device.queue(0).must(),
                count: NonZeroU32::MIN,
            };
            let home = device.pool_home();
            let lease = home.make_reserves(device, reserves).must().publish(home);
            let weak = Arc::downgrade(home);
            drop(opened);
            assert!(weak.upgrade().is_none(), "{api:?}: the reservoirs are gone");
            // The count it adds to is served by no one: no fault.
            drop(lease);
        }
    }

    /// `background_pools_count_free_and_places` (F1, `docs/design/gpu.md` amendment 30 line 5):
    /// at rest after the opening, the background reservoir of the family is full, its places its
    /// starting size; a pool taken is one free fewer, the places unchanged, and it is free again
    /// once the service point put it back; the reserves of a surface add as many places and free
    /// pools; a queue outside the families has none. On each path.
    #[test]
    fn background_pools_count_free_and_places() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let queue = device.queue(0).must();
            let start = device.count_background_pools(queue);
            assert_eq!(start.free, start.places, "{api:?}: full at rest");
            assert!(start.places > 0, "{api:?}: its starting size");
            let taken = device.take_background_pool(queue).must();
            assert_eq!(
                device.count_background_pools(queue),
                BackgroundPools {
                    free: start.places - 1,
                    places: start.places,
                },
                "{api:?}: one taken"
            );
            drop(taken);
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            assert_eq!(device.count_background_pools(queue), start, "{api:?}: back");
            let reserves = PresentReserves {
                queue,
                count: NonZeroU32::MIN,
            };
            let home = device.pool_home();
            let lease = home.make_reserves(device, reserves).must().publish(home);
            assert_eq!(
                device.count_background_pools(queue),
                BackgroundPools {
                    free: start.free + 1,
                    places: start.places + 1,
                },
                "{api:?}: the reserve of a surface"
            );
            let outside = NativeQueue::from_index(device.queue_count());
            assert_eq!(
                device.count_background_pools(outside),
                BackgroundPools { free: 0, places: 0 },
                "{api:?}: a queue outside the families"
            );
            drop(lease);
        }
    }

    /// `present_reserve_place_sizes` (F15): the size of a place of the reserves of presentation,
    /// in the background reservoir and on the way back, said for the report; the way back holds the
    /// origin of the pool besides.
    #[test]
    fn present_reserve_place_sizes() {
        let reservoir = size_of::<CommandPool>();
        let way_back = size_of::<(CommandPool, Origin)>();
        println!(
            "a place of a reserve: {reservoir} bytes in the reservoir, {way_back} on the way back"
        );
        assert!(way_back >= reservoir);
    }
}
