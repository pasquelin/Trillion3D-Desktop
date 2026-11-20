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
        let mut bump = Bump::with_capacity(initial_bytes);
        if policy.prefault {
            let room = bump.chunk_capacity();
            let _written = bump.alloc_slice_fill_copy(room, 0_u8);
            bump.reset();
        }
        let counted_bytes = bump.allocated_bytes();
        account.block_taken(counted_bytes);
        let clock = MonotonicClock::start();
        Self {
            bump,
            account,
            initial_bytes,
            policy,
            clock,
            counted_bytes,
            window_started: clock.now(),
            peak_this_window: 0,
            peak_last_window: 0,
            resets: 0,
        }
    }

    /// Takes a new policy; it applies from the end of the next stage.
    pub fn set_policy(&mut self, policy: ArenaPolicy) {
        self.policy = policy;
    }

    /// Lends the arena to one task, for the time it runs.
    #[inline]
    pub fn lend(&self) -> TaskScratch<'_> {
        TaskScratch { bump: &self.bump }
    }

    /// Ends a stage: resets the arena as a whole, with exclusive access (no task holds a
    /// borrow), and records how much the stage used. With a trim that covers the arenas,
    /// or when a window ends under the retention `high_water`, the arena shrinks to its
    /// recent high-water mark. An arena the stage did not use costs one comparison.
    pub fn end_stage(&mut self, trim: Option<TrimScope>) -> ArenaStageReport {
        let capacity = self.bump.allocated_bytes();
        let used = capacity.saturating_sub(self.bump.chunk_capacity());
        let trim_arenas = trim.is_some_and(TrimScope::covers_arenas);
        if used == 0 && !trim_arenas {
            return ArenaStageReport {
                used_bytes: 0,
                capacity_bytes: capacity,
                given_back_bytes: 0,
            };
        }
        self.bump.reset();
        self.resets += 1;
        let window_ended = self.note_use(used);
        let shrink = trim_arenas
            || (window_ended && matches!(self.policy.retention, ArenaRetention::HighWater));
        let mut given_back_bytes = 0;
        if shrink {
            let target = self.recent_high_water().max(self.initial_bytes);
            if self.bump.allocated_bytes() > target {
                let before = self.bump.allocated_bytes();
                self.bump = Bump::with_capacity(target);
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
        let ended = now.saturating_since(self.window_started) >= self.policy.high_water_window;
        if ended {
            self.peak_last_window = self.peak_this_window;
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
pub struct TaskScratch<'t> {
    bump: &'t Bump,
}

impl<'t> TaskScratch<'t> {
    /// Places `value` in the arena, for the task only. Its destructor never runs: the arena
    /// is reset as a whole, so a value that owns memory elsewhere must not go here.
    #[inline]
    pub fn alloc<T>(&self, value: T) -> &'t mut T {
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

/// A growable vector in a task's arena. Growing copies into a larger place of the same
/// arena; the old place is reclaimed at the reset, with the rest.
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

    /// Empties the vector, keeping its room.
    #[inline]
    pub fn clear(&mut self) {
        self.inner.clear();
    }

    /// The values, as a slice that lives as long as the task.
    pub fn into_slice(self) -> &'t mut [T] {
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
mod tests {
    use super::*;
    use crate::account::{AccountsFull, declare_account};
    use t3dd_base::NanoDuration;

    fn keep(window: NanoDuration) -> ArenaPolicy {
        ArenaPolicy {
            retention: ArenaRetention::Keep,
            high_water_window: window,
            prefault: false,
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
        let policy = ArenaPolicy {
            retention: ArenaRetention::HighWater,
            high_water_window: NanoDuration(0),
            prefault: false,
        };
        let mut arena =
            WorkerArena::with_policy(declare_account("test.arena.high_water")?, 4096, policy);
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let _ = arena.end_stage(None);
        let _ = arena.lend().alloc(1_u8);
        let _ = arena.end_stage(None);
        let _ = arena.lend().alloc(1_u8);
        let shrunk = arena.end_stage(None);
        assert!(shrunk.given_back_bytes >= 2 << 20, "{shrunk:?}");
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
        assert!(account.stats().reserved_bytes >= 16 << 10);
        drop(arena);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }
}
