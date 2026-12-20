//! The tasks of the reserve (§3.5): a task of fixed payload (a static `TaskKind` and four
//! words) and a boxed task (a closure, allocated by its poster, off the frame), each in a
//! slot of a reserve allocated at start. A task carries no reference: what it reads, it
//! reaches by a handle or an index, which makes it `'static` and runnable by any worker
//! without `unsafe`. Full, the reserve refuses (`task.pool_full`); nothing grows.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::CacheAligned;
use t3dd_collections::BoundedQueue;

use crate::participant::{Family, TaskContext};

/// What a task of fixed payload runs: a name, for the profiler and the diagnostics, and a
/// compiled function.
pub struct TaskKind {
    /// The name of the task.
    pub name: &'static str,
    /// The function run, with the payload posted.
    pub run: fn(&TaskContext<'_>, TaskPayload),
}

/// The payload of a task of fixed payload: four words (handles, indices, small numbers),
/// never a reference. Four words: an invariant of the structure of the reserve (§9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TaskPayload(pub [u64; PAYLOAD_WORDS]);

/// Fixed (structure): the words of the payload of a task of fixed payload: an invariant of
/// the structure of the reserve (§9).
pub(crate) const PAYLOAD_WORDS: usize = 4;

/// What a boxed task declares of itself (§3.10, §3.13).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TaskTraits {
    /// It blocks in the system (reads or writes a file): taken by the service family only,
    /// at most `task.service.max_blocking` at once, refused in the bands of a frame.
    pub blocking: bool,
    /// `Some(Family::Frame)`: a step of background work, on the shelf of steps — the frame
    /// workers take it too, between two runs, and the service family always (amendment 21
    /// point 7); otherwise, the service family alone takes it.
    pub family: Option<Family>,
    /// A person waits for its end — a module switched on, an application of settings —: in a
    /// band of the service, it goes to the shelf of the waited steps while a waited worker
    /// lives, played at `task.waited_class` and never on a thread that plays images (amendment
    /// 51); there it holds a place of `task.service.max_blocking` only when it is `blocking`.
    /// Otherwise, or when that shelf is full, it goes where `blocking` and `family` say.
    pub waited: bool,
}

/// The body of a boxed task.
pub(crate) type BoxedBody = Box<dyn FnOnce(&TaskContext<'_>) + Send>;

/// A task, on its way into or out of the reserve.
pub(crate) enum PooledTask {
    /// A static kind and its payload.
    Fixed {
        /// What it runs.
        kind: &'static TaskKind,
        /// With what.
        payload: TaskPayload,
    },
    /// A closure.
    Boxed(BoxedBody),
}

/// Fixed (structure): the mark of a slot nobody cancelled; a cancel writes the generation
/// cancelled, plus one.
const NOT_CANCELLED: u64 = 0;

/// Fixed (structure): the bits of the mark of a waiter that hold the participant, plus one; the
/// bits above hold the low bits of the generation waited for.
const WAITER_PARTICIPANT_BITS: u32 = 32;

/// The low bits of a mark of a waiter: its participant, plus one.
const WAITER_PARTICIPANT_MASK: u64 = (1_u64 << WAITER_PARTICIPANT_BITS) - 1;

/// The mark a participant writes to wait for the task of `generation`: its generation tells a
/// mark left by a waiter of an older task of the slot from the mark of a true waiter.
#[inline]
fn waiter_mark(generation: u64, participant: usize) -> u64 {
    let participant = u64::from(u32::try_from(participant).unwrap_or(u32::MAX - 1)) + 1;
    (generation << WAITER_PARTICIPANT_BITS) | participant
}

/// Whether the mark `mark` waits for the task of `generation`.
#[inline]
fn waits_for(mark: u64, generation: u64) -> bool {
    mark >> WAITER_PARTICIPANT_BITS == generation & WAITER_PARTICIPANT_MASK
}

/// The participant a mark names, if the mark names one.
#[inline]
fn waiter_participant(mark: u64) -> Option<usize> {
    let participant = mark & WAITER_PARTICIPANT_MASK;
    usize::try_from(participant.checked_sub(1)?).ok()
}

/// What a slot of fixed payload holds.
type FixedTask = (&'static TaskKind, TaskPayload);

/// One slot of the reserve.
struct PoolSlot {
    /// The task of fixed payload, from its post to its run.
    fixed: AtomicRefCell<Option<FixedTask>>,
    /// Moved by each task that finishes: a handle of an older generation reads finished.
    generation: AtomicU64,
    /// The highest generation cancelled, plus one; `NOT_CANCELLED` when none. It only grows: a
    /// stale handle never takes back the cancel of a later task of the slot.
    cancelled: AtomicU64,
    /// The mark of the participant that waits for the task (`waiter_mark`); 0 when none.
    waiter: AtomicU64,
    /// The generation of the last task of this slot that panicked, plus one; 0 when none. It
    /// only grows, written on the way of a panic only, before the generation moves; held in
    /// the margin of the line of the slot.
    panicked: AtomicU64,
}

/// How a task of the reserve ended, as its wait reads it once the task finished.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum TaskOutcome {
    /// It returned (or was dropped without running).
    Returned,
    /// It panicked.
    Panicked,
    /// A later task of its slot panicked before this reading: whether it did is not kept.
    Lost,
}

/// What registering a waiter gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum WaitFor {
    /// It is the waiter: the end of the task wakes it.
    Wait,
    /// The task finished.
    Finished,
    /// Another participant waits for it already.
    Taken,
}

/// A task of the reserve, posted.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Posted {
    /// Its slot.
    pub(crate) slot: u32,
    /// Its generation.
    pub(crate) generation: u64,
}

/// The reserve of tasks: a fixed table of slots and the lists of the free ones. The first
/// slots carry a boxed task, each in a queue of one place: a closure is `Send`, not `Sync`;
/// it moves between threads and is never shared, which a queue gives without a lock. The
/// other slots carry a task of fixed payload.
pub(crate) struct TaskPool {
    /// Each alone on its line: two tasks finishing at once never share one.
    slots: Box<[CacheAligned<PoolSlot>]>,
    free_fixed: BoundedQueue<u32>,
    boxes: Box<[BoundedQueue<BoxedBody>]>,
    free_boxed: BoundedQueue<u32>,
}

/// A list of the free places of `range`, all in it: the free slots of the pool, and the free
/// places of the jobs (`job.rs`).
pub(crate) fn free_list(range: core::ops::Range<u32>) -> BoundedQueue<u32> {
    let count = usize::try_from(range.end.saturating_sub(range.start)).unwrap_or(1);
    let free = BoundedQueue::new(NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN));
    for slot in range {
        // The queue holds one place per slot: none is refused.
        let _ = free.push(slot);
    }
    free
}

/// Fixed (structure): the slots of one reserve whose count does not hold in the numbers of a
/// slot: half of them, so that the two reserves hold together.
const HALF_THE_SLOTS: u32 = u32::MAX / 2;

impl TaskPool {
    /// A reserve of `fixed` slots of fixed payload and `boxed` slots of boxed tasks, all
    /// reserved now.
    pub(crate) fn new(fixed: NonZeroUsize, boxed: NonZeroUsize) -> Self {
        let boxed_count = u32::try_from(boxed.get()).unwrap_or(HALF_THE_SLOTS);
        let fixed_count = u32::try_from(fixed.get()).unwrap_or(HALF_THE_SLOTS);
        let total = boxed_count.saturating_add(fixed_count);
        Self {
            slots: (0..total)
                .map(|_| {
                    CacheAligned(PoolSlot {
                        fixed: AtomicRefCell::new(None),
                        generation: AtomicU64::new(0),
                        cancelled: AtomicU64::new(NOT_CANCELLED),
                        waiter: AtomicU64::new(0),
                        panicked: AtomicU64::new(0),
                    })
                })
                .collect(),
            free_fixed: free_list(boxed_count..total),
            boxes: (0..boxed_count)
                .map(|_| BoundedQueue::new(NonZeroUsize::MIN))
                .collect(),
            free_boxed: free_list(0..boxed_count),
        }
    }

    /// The place of `slot`.
    #[inline]
    fn place(&self, slot: u32) -> Option<&PoolSlot> {
        self.slots
            .get(usize::try_from(slot).ok()?)
            .map(|place| &place.0)
    }

    /// The queue of one place of a boxed slot.
    #[inline]
    fn boxed(&self, slot: u32) -> Option<&BoundedQueue<BoxedBody>> {
        self.boxes.get(usize::try_from(slot).ok()?)
    }

    /// Puts `task` in a free slot; the reserve full, the task comes back.
    #[inline]
    pub(crate) fn put(&self, task: PooledTask) -> Result<Posted, PooledTask> {
        let slot = match task {
            PooledTask::Fixed { kind, payload } => {
                let Some(slot) = self.free_fixed.pop() else {
                    return Err(PooledTask::Fixed { kind, payload });
                };
                // A free slot is held by nobody: its cell is never borrowed. Were it, the task
                // would be lost: the slot goes back and the task with it.
                match self.place(slot).map(|place| place.fixed.try_borrow_mut()) {
                    Some(Ok(mut cell)) => *cell = Some((kind, payload)),
                    _ => {
                        let _ = self.free_fixed.push(slot);
                        return Err(PooledTask::Fixed { kind, payload });
                    }
                }
                slot
            }
            PooledTask::Boxed(body) => {
                let Some(slot) = self.free_boxed.pop() else {
                    return Err(PooledTask::Boxed(body));
                };
                // A free slot's queue is empty: its one place is free.
                if let Some(cell) = self.boxed(slot)
                    && let Err(body) = cell.push(body)
                {
                    let _ = self.free_boxed.push(slot);
                    return Err(PooledTask::Boxed(body));
                }
                slot
            }
        };
        let generation = self
            .place(slot)
            .map_or(0, |place| place.generation.load(Ordering::Acquire));
        Ok(Posted { slot, generation })
    }

    /// Takes the task of `slot` out, for the participant that runs it.
    #[inline]
    pub(crate) fn take(&self, slot: u32) -> Option<PooledTask> {
        if let Some(cell) = self.boxed(slot) {
            return cell.pop().map(PooledTask::Boxed);
        }
        let (kind, payload) = self.place(slot)?.fixed.try_borrow_mut().ok()?.take()?;
        Some(PooledTask::Fixed { kind, payload })
    }

    /// Ends the task of `slot`: its generation moves, the slot is free again; the
    /// participant that waits for it, if any.
    #[inline]
    pub(crate) fn finish(&self, slot: u32) -> Option<usize> {
        let place = self.place(slot)?;
        let ended = place.generation.fetch_add(1, Ordering::SeqCst);
        let waiter = place.waiter.swap(0, Ordering::SeqCst);
        // The slot came out of its free list: there is room for it.
        let _ = if self.boxed(slot).is_some() {
            self.free_boxed.push(slot)
        } else {
            self.free_fixed.push(slot)
        };
        // A mark left by a waiter of an older task waits for nothing here.
        if !waits_for(waiter, ended) {
            return None;
        }
        waiter_participant(waiter)
    }

    /// The task of `slot`, running, panicked: its generation, plus one, is written before
    /// `finish` moves the generation, whose ordered add publishes it. On the way of a panic only.
    pub(crate) fn mark_panicked(&self, slot: u32) {
        if let Some(place) = self.place(slot) {
            let generation = place.generation.load(Ordering::Relaxed);
            place
                .panicked
                .store(generation.wrapping_add(1), Ordering::Relaxed);
        }
    }

    /// How the task posted as `posted`, read finished before, ended: read once, at the end of a
    /// wait, never on the path of a task. The mark is read after the generation that said the
    /// task finished, and only grows: it holds the generation of `posted` only if that task
    /// panicked.
    pub(crate) fn outcome(&self, posted: Posted) -> TaskOutcome {
        let Some(place) = self.place(posted.slot) else {
            return TaskOutcome::Returned;
        };
        let own = posted.generation.wrapping_add(1);
        let mark = place.panicked.load(Ordering::Acquire);
        match mark.cmp(&own) {
            core::cmp::Ordering::Equal => TaskOutcome::Panicked,
            core::cmp::Ordering::Greater => TaskOutcome::Lost,
            core::cmp::Ordering::Less => TaskOutcome::Returned,
        }
    }

    /// Whether the task posted as `posted` finished.
    #[inline]
    pub(crate) fn is_finished(&self, posted: Posted) -> bool {
        self.place(posted.slot)
            .is_none_or(|place| place.generation.load(Ordering::SeqCst) != posted.generation)
    }

    /// Marks `posted` cancelled: it reads so, if it has not finished. The mark only grows: the
    /// cancel of a stale handle never takes back that of a later task of the slot.
    pub(crate) fn cancel(&self, posted: Posted) {
        if let Some(place) = self.place(posted.slot) {
            place
                .cancelled
                .fetch_max(posted.generation.wrapping_add(1), Ordering::Relaxed);
        }
    }

    /// Whether the task in `slot`, of the generation running now, was cancelled.
    #[inline]
    pub(crate) fn is_cancelled(&self, slot: u32) -> bool {
        self.place(slot).is_some_and(|place| {
            place.cancelled.load(Ordering::Relaxed)
                == place.generation.load(Ordering::Relaxed).wrapping_add(1)
        })
    }

    /// Registers `participant` as the one waiting for `posted`: one waiter per task, and
    /// nothing written once the task finished.
    pub(crate) fn wait_for(&self, posted: Posted, participant: usize) -> WaitFor {
        let Some(place) = self.place(posted.slot) else {
            return WaitFor::Finished;
        };
        if place.generation.load(Ordering::SeqCst) != posted.generation {
            return WaitFor::Finished;
        }
        let mark = waiter_mark(posted.generation, participant);
        let mut seen = 0;
        loop {
            match place
                .waiter
                .compare_exchange(seen, mark, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => break,
                Err(other) if other == mark => break,
                // Refused: the task finished meanwhile and its slot has another waiter.
                Err(_) if place.generation.load(Ordering::SeqCst) != posted.generation => {
                    return WaitFor::Finished;
                }
                // Another thread waits for this very task.
                Err(other) if waits_for(other, posted.generation) => return WaitFor::Taken,
                // The mark of a waiter of an older task, put after that task finished: that
                // waiter reads its task finished and leaves; the true waiter takes its place.
                Err(other) => seen = other,
            }
        }
        // Finished while it registered: its mark is taken back, unless the finisher took it.
        if place.generation.load(Ordering::SeqCst) != posted.generation {
            let _ = place
                .waiter
                .compare_exchange(mark, 0, Ordering::SeqCst, Ordering::SeqCst);
            return WaitFor::Finished;
        }
        WaitFor::Wait
    }

    /// Drops every boxed task still queued, once the workers left the scheduler that stops:
    /// a body may hold what holds the scheduler, and falls now rather than never. Each task
    /// dropped ends as a task refused does: its slot finishes, so that its handle reads it
    /// finished, and `wake` is given the participant that waits for it, if one does. A task of
    /// fixed payload holds only words. At the stop only: one walk of the boxed slots.
    pub(crate) fn drop_left(&self, mut wake: impl FnMut(usize)) {
        for (slot, cell) in (0_u32..).zip(self.boxes.iter()) {
            let Some(body) = cell.pop() else {
                continue;
            };
            drop(body);
            if let Some(waiter) = self.finish(slot) {
                wake(waiter);
            }
        }
    }

    /// The slots in use now: a reading for the status.
    pub(crate) fn in_use(&self) -> usize {
        self.slots
            .len()
            .saturating_sub(self.free_fixed.len() + self.free_boxed.len())
    }

    /// The slots of the reserve.
    pub(crate) fn capacity(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use t3dd_alloc::CacheAligned;

    use core::sync::atomic::Ordering;

    use super::{PoolSlot, PooledTask, TaskPayload, TaskPool, WaitFor, waiter_mark};

    /// The mark of a panic lives in the margin of the line of a slot: a slot is still one line.
    #[test]
    fn reserve_slot_size_unchanged() {
        assert_eq!(
            core::mem::size_of::<CacheAligned<PoolSlot>>(),
            usize::try_from(t3dd_alloc::CACHE_ALIGNMENT_BYTES).unwrap_or(usize::MAX)
        );
    }

    #[test]
    fn the_reserve_refuses_when_full_and_generations_move() {
        let pool = TaskPool::new(NonZeroUsize::MIN, NonZeroUsize::MIN);
        let fixed = || PooledTask::Fixed {
            kind: &crate::test_support::DOES_NOTHING,
            payload: TaskPayload([1, 2, 3, 4]),
        };
        let posted = pool.put(fixed()).ok();
        assert!(posted.is_some());
        assert!(pool.put(fixed()).is_err());
        assert_eq!(pool.in_use(), 1);
        let boxed = pool.put(PooledTask::Boxed(Box::new(|_| {}))).ok();
        assert!(boxed.is_some_and(|boxed| boxed.slot == 0));
        assert!(pool.put(PooledTask::Boxed(Box::new(|_| {}))).is_err());
        assert!(matches!(pool.take(0), Some(PooledTask::Boxed(_))));
        assert_eq!(pool.finish(0), None);
        let Some(posted) = posted else { return };
        assert!(!pool.is_finished(posted));
        pool.cancel(posted);
        assert!(pool.is_cancelled(posted.slot));
        assert_eq!(pool.wait_for(posted, 3), WaitFor::Wait);
        assert_eq!(pool.wait_for(posted, 3), WaitFor::Wait);
        assert_eq!(pool.wait_for(posted, 4), WaitFor::Taken);
        assert!(matches!(
            pool.take(posted.slot),
            Some(PooledTask::Fixed { payload, .. }) if payload == TaskPayload([1, 2, 3, 4])
        ));
        assert_eq!(pool.finish(posted.slot), Some(3));
        assert!(pool.is_finished(posted));
        assert!(!pool.is_cancelled(posted.slot));
        assert_eq!(pool.wait_for(posted, 3), WaitFor::Finished);
        // A wait on a generation gone writes nothing: the next task of the slot has no waiter.
        let again = pool.put(fixed()).ok();
        assert!(again.is_some_and(|again| again.slot == posted.slot));
        assert!(pool.take(posted.slot).is_some());
        assert_eq!(pool.finish(posted.slot), None);
        assert_eq!(pool.capacity(), 2);
        assert_eq!(pool.in_use(), 0);
    }

    /// A boxed task dropped at the stop ends: its body falls, its handle reads it finished,
    /// and the participant that waits for it is the one given to wake; a task of fixed payload
    /// stays, and a boxed slot left empty wakes nobody.
    #[test]
    fn a_boxed_task_dropped_at_the_stop_ends_and_wakes_its_waiter() {
        let pool = TaskPool::new(NonZeroUsize::MIN, NonZeroUsize::MIN.saturating_add(1));
        let held = std::sync::Arc::new(());
        let kept = std::sync::Arc::clone(&held);
        let Ok(boxed) = pool.put(PooledTask::Boxed(Box::new(move |_| drop(kept)))) else {
            panic!("a boxed slot is free");
        };
        let Ok(fixed) = pool.put(PooledTask::Fixed {
            kind: &crate::test_support::DOES_NOTHING,
            payload: TaskPayload([0; 4]),
        }) else {
            panic!("a fixed slot is free");
        };
        assert_eq!(pool.wait_for(boxed, 3), WaitFor::Wait);
        let mut woken = Vec::new();
        pool.drop_left(|waiter| woken.push(waiter));
        assert_eq!(
            std::sync::Arc::strong_count(&held),
            1,
            "the body did not fall"
        );
        assert!(pool.is_finished(boxed), "the boxed task dropped never ends");
        assert_eq!(woken, [3]);
        assert!(!pool.is_finished(fixed));
        assert_eq!(pool.in_use(), 1);
    }

    /// A fixed slot, its first task finished and the next one posted.
    fn a_slot_reused() -> (TaskPool, super::Posted, super::Posted) {
        let pool = TaskPool::new(NonZeroUsize::MIN, NonZeroUsize::MIN);
        let fixed = || PooledTask::Fixed {
            kind: &crate::test_support::DOES_NOTHING,
            payload: TaskPayload([0; 4]),
        };
        let Ok(first) = pool.put(fixed()) else {
            panic!("a fixed slot is free");
        };
        assert!(pool.take(first.slot).is_some());
        assert_eq!(pool.finish(first.slot), None);
        let Ok(next) = pool.put(fixed()) else {
            panic!("the slot came back");
        };
        assert_eq!(next.slot, first.slot);
        (pool, first, next)
    }

    /// The cancel of a stale handle never takes back the cancel of the next task of its slot.
    #[test]
    fn a_stale_cancel_keeps_the_cancel_of_the_next_task() {
        let (pool, first, next) = a_slot_reused();
        pool.cancel(next);
        pool.cancel(first);
        assert!(
            pool.is_cancelled(next.slot),
            "the stale cancel took it back"
        );
    }

    /// A waiter of the older task, put on the slot after that task finished (it was preempted
    /// between its reading and its mark), never steals the wait of the next task.
    #[test]
    fn a_stale_waiter_mark_leaves_the_true_waiter_its_place() {
        let (pool, first, next) = a_slot_reused();
        let Some(place) = pool.place(next.slot) else {
            panic!("the slot exists");
        };
        place
            .waiter
            .store(waiter_mark(first.generation, 7), Ordering::SeqCst);
        assert_eq!(pool.wait_for(next, 3), WaitFor::Wait);
        assert!(pool.take(next.slot).is_some());
        assert_eq!(pool.finish(next.slot), Some(3));
        // A stale mark left alone wakes nobody when the task finishes.
        let Ok(third) = pool.put(PooledTask::Fixed {
            kind: &crate::test_support::DOES_NOTHING,
            payload: TaskPayload([0; 4]),
        }) else {
            panic!("the slot came back");
        };
        place
            .waiter
            .store(waiter_mark(next.generation, 7), Ordering::SeqCst);
        assert!(pool.take(third.slot).is_some());
        assert_eq!(pool.finish(third.slot), None);
    }
}
