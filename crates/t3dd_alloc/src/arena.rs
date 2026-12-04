//! The arena of a task: the memory of a task's working data, owned by the loop of the
//! worker that runs the task, lent to the task for the time it runs, reset as a whole at
//! the end of the stage.
//!
//! A reference into the arena cannot outlive the task: the compiler refuses it. A task is
//! run as `for<'t> FnOnce(&TaskScratch<'t>)`; keeping what it allocated after it returns
//! does not compile:
//!
//! ```compile_fail,E0521
//! use t3dd_alloc::{TaskScratch, WorkerArena, declare_account};
//!
//! fn run_task(arena: &WorkerArena, task: impl for<'t> FnOnce(&TaskScratch<'t>)) {
//!     task(&arena.lend());
//! }
//!
//! let arena = WorkerArena::new(declare_account("doc.arena")?, 4096);
//! let mut kept: Option<&mut u32> = None;
//! run_task(&arena, |scratch| kept = Some(scratch.alloc(7)));
//! # Ok::<(), t3dd_alloc::AccountsFull>(())
//! ```
//!
//! The same task, using what it allocated while it runs, compiles:
//!
//! ```
//! use t3dd_alloc::{TaskScratch, WorkerArena, declare_account};
//!
//! fn run_task(arena: &WorkerArena, task: impl for<'t> FnOnce(&TaskScratch<'t>)) {
//!     task(&arena.lend());
//! }
//!
//! let arena = WorkerArena::new(declare_account("doc.arena")?, 4096);
//! let mut seen = 0;
//! run_task(&arena, |scratch| seen = *scratch.alloc(7_u32));
//! assert_eq!(seen, 7);
//! # Ok::<(), t3dd_alloc::AccountsFull>(())
//! ```
//!
//! Nothing here takes a lock, and no allocation does an atomic operation: the arena
//! belongs to one worker. Data passed from one task to another goes into a
//! `FrameBuffer` owned by its producer, never into an arena.

use core::ops::{Deref, DerefMut};

use bumpalo::Bump;
use t3dd_base::{MonotonicClock, Nanos};

use crate::account::MemoryAccount;
use crate::settings::{ArenaPolicy, ArenaRetention, arena_policy_in_force};
use crate::trim::TrimScope;

/// The arena of one worker: a bump allocator, its tag, and its recent high-water mark.
/// After warm-up, a reset keeps the largest chunk, so a task asks nothing more of the
/// global allocator, whatever the size of its data.
pub struct WorkerArena {
    bump: Bump,
    account: MemoryAccount,
    initial_bytes: usize,
    policy: ArenaPolicy,
    clock: MonotonicClock,
    /// The chunk bytes last counted under the tag.
    counted_bytes: usize,
    /// The chunk bytes from which a shrink to `initial_bytes` is worth it: at or under this
    /// size, an unused arena costs one comparison at the end of a stage, whatever its
    /// retention. Set with the policy, whose page it reads.
    shrink_threshold: usize,
    window_started: Nanos,
    peak_this_window: usize,
    peak_last_window: usize,
    resets: u64,
}

impl WorkerArena {
    /// An arena of `initial_bytes` (a whole number of pages: `memory.arena.initial_bytes`)
    /// under `account`, with the policy in force. Made by the worker that will use it, so
    /// that, when the policy says so, its first chunk is written by that thread.
    pub fn new(account: MemoryAccount, initial_bytes: usize) -> Self {
        Self::with_policy(account, initial_bytes, arena_policy_in_force())
    }

    /// An arena with a policy of its own.
    pub fn with_policy(account: MemoryAccount, initial_bytes: usize, policy: ArenaPolicy) -> Self {
        let bump = fresh_chunk(initial_bytes, policy.prefault);
        let counted_bytes = bump.allocated_bytes();
        // The arena counts as one block under its tag, from now to its drop, whatever its
        // size; its changes of size never touch the count of blocks.
        account.block_taken(counted_bytes);
        let clock = MonotonicClock::start();
        Self {
            bump,
            account,
            initial_bytes,
            policy,
            clock,
            counted_bytes,
            shrink_threshold: worth_shrinking_above(initial_bytes, policy.page_bytes),
            window_started: clock.now(),
            peak_this_window: 0,
            peak_last_window: 0,
            resets: 0,
        }
    }

    /// Takes a new policy; it applies from the end of the next stage.
    pub fn set_policy(&mut self, policy: ArenaPolicy) {
        self.policy = policy;
        self.shrink_threshold = worth_shrinking_above(self.initial_bytes, policy.page_bytes);
    }

    /// Lends the arena to one task, for the time it runs.
    #[inline]
    pub fn lend(&self) -> TaskScratch<'_> {
        TaskScratch { bump: &self.bump }
    }

    /// Ends a stage: resets the arena as a whole, with exclusive access (no task holds a
    /// borrow), and records how much the stage used. With a trim that covers the arenas,
    /// or when a window ends under the retention `high_water`, the arena shrinks to its
    /// recent high-water mark. An arena the stage did not use costs one comparison, unless,
    /// under `high_water`, it holds more than a shrink to its start would leave: it then
    /// watches its window too.
    ///
    /// The bytes used are the bytes of the chunks less the free room of the last one: the
    /// unused tail of an earlier chunk of the same stage counts as used. A stage that
    /// outgrows its chunk thus reads a little high, once; the reset that follows keeps the
    /// largest chunk only, and the next stages read exactly.
    ///
    /// No reset while a task still holds what it placed: the compiler refuses it.
    ///
    /// ```compile_fail,E0502
    /// let mut arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.reset")?, 4096);
    /// let scratch = arena.lend();
    /// let kept = scratch.alloc(1_u32);
    /// let _ = arena.end_stage(None);
    /// *kept = 2;
    /// # Ok::<(), t3dd_alloc::AccountsFull>(())
    /// ```
    pub fn end_stage(&mut self, trim: Option<TrimScope>) -> ArenaStageReport {
        let capacity = self.bump.allocated_bytes();
        let used = capacity.saturating_sub(self.bump.chunk_capacity());
        let trim_arenas = trim.is_some_and(TrimScope::covers_arenas);
        let high_water = matches!(self.policy.retention, ArenaRetention::HighWater);
        let watches_window = high_water && capacity > self.shrink_threshold;
        if used == 0 && !trim_arenas && !watches_window {
            return ArenaStageReport {
                used_bytes: 0,
                capacity_bytes: capacity,
                given_back_bytes: 0,
            };
        }
        if used > 0 {
            self.bump.reset();
            self.resets += 1;
        }
        let window_ended = self.note_use(used);
        let shrink = trim_arenas || (window_ended && high_water);
        let mut given_back_bytes = 0;
        if shrink {
            let target = self.recent_high_water().max(self.initial_bytes);
            let before = self.bump.allocated_bytes();
            if before > worth_shrinking_above(target, self.policy.page_bytes) {
                // The old chunk goes first, so that under pressure both are never held at
                // once.
                self.bump = Bump::new();
                self.bump = fresh_chunk(target, self.policy.prefault);
                given_back_bytes = before.saturating_sub(self.bump.allocated_bytes());
            }
        }
        let now_bytes = self.bump.allocated_bytes();
        self.account.block_resized(self.counted_bytes, now_bytes);
        self.counted_bytes = now_bytes;
        ArenaStageReport {
            used_bytes: used,
            capacity_bytes: now_bytes,
            given_back_bytes,
        }
    }

    /// Records the use of a stage in the current window; says whether a window ended.
    fn note_use(&mut self, used: usize) -> bool {
        let now = self.clock.now();
        let elapsed = now.saturating_since(self.window_started);
        let window = self.policy.high_water_window;
        let ended = elapsed >= window;
        if ended {
            // Two windows or more without a stage: the last window saw nothing.
            let skipped = elapsed.0 >= window.0.saturating_mul(WINDOWS_HELD);
            self.peak_last_window = if skipped { 0 } else { self.peak_this_window };
            self.peak_this_window = 0;
            self.window_started = now;
        }
        self.peak_this_window = self.peak_this_window.max(used);
        ended
    }

    /// The most a stage used, over the running window and the one before.
    fn recent_high_water(&self) -> usize {
        self.peak_this_window.max(self.peak_last_window)
    }

    /// What `memory.arena.list` shows of this arena.
    pub fn stats(&self) -> ArenaStats {
        ArenaStats {
            account: self.account,
            capacity_bytes: self.bump.allocated_bytes(),
            high_water_bytes: self.recent_high_water(),
            resets: self.resets,
        }
    }
}

/// Fixed (standard): the step by which the arena's chunk allocator sizes a chunk; bumpalo
/// rounds a chunk of a page or more up to a multiple of 4 KiB, whatever the system's page
/// (bumpalo 3.20.4, `TYPICAL_PAGE_SIZE` in `new_chunk_memory_details`).
const CHUNK_STEP_BYTES: usize = 4096;

/// Fixed (structure): the windows the recent high-water mark spans, the running one and the
/// one before; once this many have passed without a stage, the last one saw nothing.
const WINDOWS_HELD: u64 = 2;

/// The chunk bytes above which shrinking to `target` is worth it: the target rounded to the
/// page, plus one chunk step. The chunk allocator rounds a capacity up to its step, so a
/// chunk within a step of the rounded target is already the right size, and stays.
fn worth_shrinking_above(target: usize, page_bytes: u32) -> usize {
    crate::rules::round_size_to_pages(target, page_bytes).saturating_add(CHUNK_STEP_BYTES)
}

/// A chunk of `capacity` bytes; with `prefault`, written once by the calling thread, so
/// that no page fault comes later in a frame.
fn fresh_chunk(capacity: usize, prefault: bool) -> Bump {
    let mut bump = Bump::with_capacity(capacity);
    if prefault {
        let room = bump.chunk_capacity();
        let _written = bump.alloc_slice_fill_copy(room, 0_u8);
        bump.reset();
    }
    bump
}

impl Drop for WorkerArena {
    fn drop(&mut self) {
        self.account.block_given_back(self.counted_bytes);
    }
}

/// What a stage did to an arena.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArenaStageReport {
    /// The bytes the stage used.
    pub used_bytes: usize,
    /// The bytes of the arena's chunks after the reset.
    pub capacity_bytes: usize,
    /// The bytes given back to the global allocator by a trim.
    pub given_back_bytes: usize,
}

/// What `memory.arena.list` shows of one arena.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArenaStats {
    /// Its tag.
    pub account: MemoryAccount,
    /// The bytes of its chunks.
    pub capacity_bytes: usize,
    /// The most a recent stage used.
    pub high_water_bytes: usize,
    /// The resets since its creation.
    pub resets: u64,
}

/// The arena of a worker, lent to one task for the time it runs (`'t`). Neither `Send`
/// nor `Sync`: it never leaves the worker's thread.
///
/// ```compile_fail,E0277
/// fn to_another_thread(_: impl Send) {}
/// let arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.send")?, 4096);
/// to_another_thread(arena.lend());
/// # Ok::<(), t3dd_alloc::AccountsFull>(())
/// ```
///
/// ```compile_fail,E0277
/// fn shared_between_threads(_: &impl Sync) {}
/// let arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.sync")?, 4096);
/// shared_between_threads(&arena.lend());
/// # Ok::<(), t3dd_alloc::AccountsFull>(())
/// ```
///
/// # Panics
///
/// Each placement, and each growth of a [`ScratchVec`], panics when the size asked
/// overflows what an allocation can name or the system refuses the memory, as the global
/// heap's collections do.
pub struct TaskScratch<'t> {
    bump: &'t Bump,
}

impl<'t> TaskScratch<'t> {
    /// Places `value` in the arena, for the task only. Its destructor would never run (the
    /// arena is reset as a whole), so a type with one is refused at compile time:
    ///
    /// ```compile_fail,E0080
    /// let arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.drop")?, 4096);
    /// let _ = arena.lend().alloc(String::from("owns memory elsewhere"));
    /// # Ok::<(), t3dd_alloc::AccountsFull>(())
    /// ```
    ///
    /// A value that owns nothing is placed:
    ///
    /// ```
    /// let arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.drop")?, 4096);
    /// let placed = arena.lend().alloc(*b"owns nothing");
    /// assert_eq!(placed, b"owns nothing");
    /// # Ok::<(), t3dd_alloc::AccountsFull>(())
    /// ```
    #[inline]
    pub fn alloc<T>(&self, value: T) -> &'t mut T {
        const {
            assert!(
                !core::mem::needs_drop::<T>(),
                "a value placed in a task arena is never dropped: it may not own anything"
            );
        }
        self.bump.alloc(value)
    }

    /// A slice of `len` copies of `value`, for the task only.
    #[inline]
    pub fn alloc_slice_fill_copy<T: Copy>(&self, len: usize, value: T) -> &'t mut [T] {
        self.bump.alloc_slice_fill_copy(len, value)
    }

    /// An empty growable vector in the arena, for the task only.
    #[inline]
    pub fn vec<T>(&self) -> ScratchVec<'t, T> {
        ScratchVec {
            inner: bumpalo::collections::Vec::new_in(self.bump),
        }
    }

    /// A growable vector with room for `capacity` values.
    #[inline]
    pub fn vec_with_capacity<T>(&self, capacity: usize) -> ScratchVec<'t, T> {
        ScratchVec {
            inner: bumpalo::collections::Vec::with_capacity_in(capacity, self.bump),
        }
    }
}

/// A growable vector in a task's arena. It grows in place while it is the last allocation
/// of its chunk and the chunk has room; else it copies into a larger place of the same
/// arena, and the old place is reclaimed only at the reset: grown so, step by step, without
/// its capacity asked up front (`TaskScratch::vec_with_capacity`), it may hold up to twice
/// its size until the end of the stage.
pub struct ScratchVec<'t, T> {
    inner: bumpalo::collections::Vec<'t, T>,
}

impl<'t, T> ScratchVec<'t, T> {
    /// Appends a value.
    #[inline]
    pub fn push(&mut self, value: T) {
        self.inner.push(value);
    }

    /// Removes and returns the last value.
    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        self.inner.pop()
    }

    /// Empties the vector, keeping its room; the destructor of each value runs.
    #[inline]
    pub fn clear(&mut self) {
        self.inner.clear();
    }

    /// The values, as a slice that lives as long as the task. Their destructors would never
    /// run, so a type with one is refused at compile time:
    ///
    /// ```compile_fail,E0080
    /// let arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.drop")?, 4096);
    /// let scratch = arena.lend();
    /// let mut names = scratch.vec();
    /// names.push(String::from("owns memory elsewhere"));
    /// let _ = names.into_slice();
    /// # Ok::<(), t3dd_alloc::AccountsFull>(())
    /// ```
    ///
    /// Values that own nothing are kept:
    ///
    /// ```
    /// let arena = t3dd_alloc::WorkerArena::new(t3dd_alloc::declare_account("doc.drop")?, 4096);
    /// let scratch = arena.lend();
    /// let mut names = scratch.vec();
    /// names.push("owns nothing");
    /// assert_eq!(names.into_slice(), ["owns nothing"]);
    /// # Ok::<(), t3dd_alloc::AccountsFull>(())
    /// ```
    pub fn into_slice(self) -> &'t mut [T] {
        const {
            assert!(
                !core::mem::needs_drop::<T>(),
                "values kept in a task arena are never dropped: they may not own anything"
            );
        }
        self.inner.into_bump_slice_mut()
    }
}

impl<T> Deref for ScratchVec<'_, T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        &self.inner
    }
}

impl<T> DerefMut for ScratchVec<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.inner
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::account::{AccountsFull, declare_account};
    use t3dd_base::{KIB, NanoDuration};

    fn keep(window: NanoDuration) -> ArenaPolicy {
        ArenaPolicy {
            retention: ArenaRetention::Keep,
            high_water_window: window,
            prefault: false,
            page_bytes: PAGE,
        }
    }

    /// The page of the policies of these tests.
    const PAGE: u32 = 4096;

    fn high_water(window: NanoDuration) -> ArenaPolicy {
        ArenaPolicy {
            retention: ArenaRetention::HighWater,
            ..keep(window)
        }
    }

    #[test]
    fn a_reset_keeps_the_largest_chunk() -> Result<(), AccountsFull> {
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.keep")?,
            4096,
            keep(NanoDuration(u64::MAX)),
        );
        {
            let scratch = arena.lend();
            let mut values = scratch.vec();
            for at in 0..100_000_u32 {
                values.push(at);
            }
            assert_eq!(
                values.iter().copied().map(u64::from).sum::<u64>(),
                4_999_950_000
            );
        }
        let first = arena.end_stage(None);
        assert!(first.used_bytes >= 400_000);
        assert_eq!(first.given_back_bytes, 0);
        // Warm: the same work again does not grow the arena.
        let _ = arena.lend().alloc_slice_fill_copy(100_000, 0_u32);
        let second = arena.end_stage(None);
        assert_eq!(second.capacity_bytes, first.capacity_bytes);
        assert_eq!(arena.stats().resets, 2);
        Ok(())
    }

    #[test]
    fn a_trim_brings_the_arena_to_its_recent_high_water() -> Result<(), AccountsFull> {
        let account = declare_account("test.arena.trim")?;
        let mut arena = WorkerArena::with_policy(account, 4096, keep(NanoDuration(u64::MAX)));
        let _ = arena.lend().alloc_slice_fill_copy(8 << 20, 0_u8);
        let peak = arena.end_stage(None);
        assert!(peak.capacity_bytes >= 8 << 20);
        // A trim keeps the recent peak.
        let _ = arena.lend().alloc(1_u8);
        let kept = arena.end_stage(Some(TrimScope::All));
        assert!(kept.capacity_bytes >= 8 << 20, "{kept:?}");
        // Once the peak has left the window, a trim gives back down to what is used now.
        arena.set_policy(keep(NanoDuration(0)));
        let _ = arena.lend().alloc_slice_fill_copy(1000, 0_u8);
        let _ = arena.end_stage(None);
        let _ = arena.lend().alloc_slice_fill_copy(1000, 0_u8);
        let trimmed = arena.end_stage(Some(TrimScope::Arenas));
        assert!(trimmed.given_back_bytes >= 4 << 20, "{trimmed:?}");
        assert!(trimmed.capacity_bytes < 1 << 20);
        assert_eq!(
            account.stats().reserved_bytes,
            trimmed.capacity_bytes as u64
        );
        // A scope that does not cover the arenas leaves them be.
        let _ = arena.lend().alloc(1_u8);
        assert_eq!(arena.end_stage(Some(TrimScope::Pools)).given_back_bytes, 0);
        Ok(())
    }

    #[test]
    fn high_water_retention_shrinks_by_itself() -> Result<(), AccountsFull> {
        let policy = high_water(NanoDuration(0));
        let mut arena =
            WorkerArena::with_policy(declare_account("test.arena.high_water")?, 4096, policy);
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let _ = arena.end_stage(None);
        let mut given_back = 0;
        for _ in 0..2 {
            let _ = arena.lend().alloc(1_u8);
            given_back += arena.end_stage(None).given_back_bytes;
        }
        assert!(given_back >= 2 << 20, "{given_back}");
        Ok(())
    }

    #[test]
    fn a_warm_arena_is_not_freed_and_taken_again_at_each_window() -> Result<(), AccountsFull> {
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.warm_window")?,
            4096,
            high_water(NanoDuration(0)),
        );
        let stage = |arena: &mut WorkerArena| {
            let _ = arena.lend().alloc_slice_fill_copy(1 << 20, 0_u8);
            arena.end_stage(None)
        };
        let _ = stage(&mut arena);
        let _ = stage(&mut arena);
        let settled = arena.stats().capacity_bytes;
        // Every stage ends a window; the chunk, within a page of its need, stays.
        for _ in 0..10 {
            let report = stage(&mut arena);
            assert_eq!(report.given_back_bytes, 0, "{report:?}");
            assert_eq!(report.capacity_bytes, settled);
        }
        Ok(())
    }

    #[test]
    fn an_unused_arena_above_its_start_still_watches_its_window() -> Result<(), AccountsFull> {
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.idle_high_water")?,
            4096,
            high_water(NanoDuration(0)),
        );
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let _ = arena.end_stage(None);
        // No more use at all: the windows end all the same, and the arena comes down.
        let mut given_back = 0;
        for _ in 0..3 {
            given_back += arena.end_stage(None).given_back_bytes;
        }
        assert!(given_back >= 2 << 20, "{given_back}");
        assert_eq!(arena.stats().resets, 1);
        Ok(())
    }

    #[test]
    fn the_peak_of_the_last_window_is_kept_through_the_next() -> Result<(), AccountsFull> {
        // 200 ms, and a second stage 1.1 windows later: a loaded machine of the CI still
        // sees it within two windows of the first.
        let window = NanoDuration(200_000_000);
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.peak_kept")?,
            4096,
            high_water(window),
        );
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let peak = arena.end_stage(None);
        // A small stage 1.1 windows later ends the first window: its peak is still recent.
        std::thread::sleep(std::time::Duration::from_nanos(window.0 / 10 * 11));
        let _ = arena.lend().alloc(1_u8);
        let report = arena.end_stage(None);
        assert!(report.capacity_bytes >= 4 << 20, "{peak:?} {report:?}");
        assert!(arena.stats().high_water_bytes >= 4 << 20);
        Ok(())
    }

    #[test]
    fn an_unused_arena_at_its_start_never_shrinks() -> Result<(), AccountsFull> {
        assert_eq!(worth_shrinking_above(4096, PAGE), 2 * 4096);
        assert_eq!(worth_shrinking_above(4097, PAGE), 3 * 4096);
        // On 16 KiB pages, the margin is still the chunk step, not a page.
        assert_eq!(
            worth_shrinking_above(4096, 16_384),
            16_384 + CHUNK_STEP_BYTES
        );
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.idle_start")?,
            4096,
            high_water(NanoDuration(0)),
        );
        let start = arena.stats().capacity_bytes;
        assert!(start <= worth_shrinking_above(4096, PAGE), "{start}");
        for _ in 0..100 {
            let report = arena.end_stage(None);
            assert_eq!((report.used_bytes, report.given_back_bytes), (0, 0));
            assert_eq!(report.capacity_bytes, start);
        }
        assert_eq!(arena.stats().resets, 0);
        Ok(())
    }

    #[test]
    fn a_window_without_a_stage_forgets_the_old_peak() -> Result<(), AccountsFull> {
        let window = NanoDuration(5_000_000);
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.skipped_window")?,
            4096,
            high_water(window),
        );
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let _ = arena.end_stage(None);
        // More than two windows pass with no stage: the peak of 4 MiB is not recent.
        std::thread::sleep(std::time::Duration::from_nanos(window.0 * 3));
        let _ = arena.lend().alloc(1_u8);
        let report = arena.end_stage(None);
        assert!(report.given_back_bytes >= 2 << 20, "{report:?}");
        Ok(())
    }

    #[test]
    fn a_shrunk_arena_with_prefault_keeps_working() -> Result<(), AccountsFull> {
        let policy = ArenaPolicy {
            prefault: true,
            ..keep(NanoDuration(0))
        };
        let mut arena = WorkerArena::with_policy(
            declare_account("test.arena.shrink_prefault")?,
            16 << 10,
            policy,
        );
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let _ = arena.end_stage(None);
        let _ = arena.lend().alloc(1_u8);
        let _ = arena.end_stage(None);
        let _ = arena.lend().alloc(1_u8);
        let trimmed = arena.end_stage(Some(TrimScope::Arenas));
        assert!(trimmed.given_back_bytes >= 2 << 20, "{trimmed:?}");
        assert!(trimmed.capacity_bytes >= 16 << 10 && trimmed.capacity_bytes < 64 << 10);
        assert_eq!(*arena.lend().alloc(9_u32), 9);
        Ok(())
    }

    #[test]
    fn an_unused_arena_moves_no_counter() -> Result<(), AccountsFull> {
        let account = declare_account("test.arena.unused")?;
        let mut arena = WorkerArena::with_policy(account, 4096, keep(NanoDuration(u64::MAX)));
        let events = account.stats().events;
        for _ in 0..1000 {
            let report = arena.end_stage(None);
            assert_eq!(report.used_bytes, 0);
        }
        assert_eq!(account.stats().events, events);
        assert_eq!(arena.stats().resets, 0);
        Ok(())
    }

    #[test]
    fn prefault_writes_the_first_chunk_and_keeps_its_size() -> Result<(), AccountsFull> {
        let policy = ArenaPolicy {
            prefault: true,
            ..keep(NanoDuration(u64::MAX))
        };
        let arena =
            WorkerArena::with_policy(declare_account("test.arena.prefault")?, 64 << 10, policy);
        assert!(arena.stats().capacity_bytes >= 64 << 10);
        assert!(arena.stats().capacity_bytes < 128 << 10);
        Ok(())
    }

    #[test]
    fn a_dropped_arena_gives_its_tag_back() -> Result<(), AccountsFull> {
        let account = declare_account("test.arena.drop")?;
        let arena = WorkerArena::with_policy(account, 16 << 10, keep(NanoDuration(u64::MAX)));
        assert!(account.stats().reserved_bytes >= 16 * KIB);
        assert_eq!(account.stats().blocks, 1);
        drop(arena);
        assert_eq!(
            (account.stats().reserved_bytes, account.stats().blocks),
            (0, 0)
        );
        // An arena born with no chunk counts as one block all the same.
        let mut empty = WorkerArena::with_policy(account, 0, keep(NanoDuration(0)));
        assert_eq!(account.stats().blocks, 1);
        let _ = empty.lend().alloc_slice_fill_copy(1 << 16, 0_u8);
        let _ = empty.end_stage(None);
        let _ = empty.lend().alloc(1_u8);
        let _ = empty.end_stage(Some(TrimScope::Arenas));
        assert_eq!(account.stats().blocks, 1);
        drop(empty);
        assert_eq!(
            (account.stats().reserved_bytes, account.stats().blocks),
            (0, 0)
        );
        Ok(())
    }

    #[test]
    fn odd_shapes_are_placed_as_asked() -> Result<(), AccountsFull> {
        let arena = WorkerArena::with_policy(
            declare_account("test.arena.shapes")?,
            4096,
            keep(NanoDuration(u64::MAX)),
        );
        let scratch = arena.lend();
        // A value of no size, and a slice of none.
        let () = *scratch.alloc(());
        assert!(scratch.alloc_slice_fill_copy(0, 1_u64).is_empty());
        let mut nothing = scratch.vec::<()>();
        nothing.push(());
        nothing.push(());
        assert_eq!(nothing.len(), 2);
        assert!(nothing.pop().is_some());
        assert_eq!(nothing.len(), 1);
        // A value aligned on 128 bytes, after one that is not.
        let _ = scratch.alloc(1_u8);
        let aligned = scratch.alloc(crate::cache::CacheAligned(7_u8));
        assert_eq!(core::ptr::from_mut(aligned).addr() % 128, 0);
        assert_eq!(aligned.0, 7);
        Ok(())
    }

    #[test]
    fn a_scratch_vector_pops_the_last_and_clears_all() -> Result<(), AccountsFull> {
        let arena = WorkerArena::with_policy(
            declare_account("test.arena.pop_clear")?,
            4096,
            keep(NanoDuration(u64::MAX)),
        );
        let scratch = arena.lend();
        let mut values = scratch.vec_with_capacity(4);
        for value in 1..=4_u32 {
            values.push(value);
        }
        assert_eq!(values.pop(), Some(4));
        assert_eq!(&*values, [1, 2, 3]);
        values.clear();
        assert!(values.is_empty());
        assert_eq!(values.pop(), None);
        values.push(9);
        assert_eq!(values.into_slice(), [9]);
        // Emptied, its values are dropped.
        let drops = core::cell::Cell::new(0_u32);
        let mut counted = scratch.vec();
        counted.push(Dropped(&drops));
        counted.push(Dropped(&drops));
        counted.clear();
        assert_eq!(drops.get(), 2);
        Ok(())
    }

    /// A value that counts its drops; the pools' tests use it too.
    pub(crate) struct Dropped<'a>(pub(crate) &'a core::cell::Cell<u32>);

    impl Drop for Dropped<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
}
