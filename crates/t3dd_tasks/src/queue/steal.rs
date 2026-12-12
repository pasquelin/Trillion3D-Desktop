//! The queue of one participant, one per band (§3.6): a fixed ring of atomic words, its
//! owner pushes and takes back at the bottom (last in, first out), the others steal at the
//! top (the oldest, hence the largest half of a range). The algorithm of Chase and Lev in
//! its form for weak memory models (Lê, Pop, Cohen, Zappa Nardelli, PPoPP 2013), on a ring
//! that never grows: full, a push gives the task back, and the caller sends it to the global
//! queue of its band. Safe Rust: the slots are atomic words, never cells.
//!
//! The queue is generic over its atomics (`crate::atomics`) only so that the model checker
//! explores it with its own (`loom`); the engine uses the hardware's.

use core::sync::atomic::Ordering;

use t3dd_alloc::CacheAligned;

use super::task_ref::TaskRef;
use crate::atomics::{AtomicWord, Atomics};

/// What a steal gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Stolen {
    /// The queue looked empty.
    Empty,
    /// Another thread took the same task first: try again, or elsewhere.
    Retry,
    /// The oldest task.
    Taken(TaskRef),
}

/// The queue of one participant for one band.
pub(crate) struct StealQueue<A: Atomics> {
    /// Where the thieves take: on its own line.
    top: CacheAligned<A::I64>,
    /// Where the owner pushes and takes back: on its own line.
    bottom: CacheAligned<A::I64>,
    /// The ring: a power of two, so that a position is masked into a slot.
    slots: Box<[A::I64]>,
    /// The slots less one.
    mask: i64,
}

impl<A: Atomics> StealQueue<A> {
    /// A queue of `slots` slots, all reserved now. Fixed (structure): the mask of the slots
    /// needs a power of two; `task.local_queue_slots` is refused at start otherwise, so a
    /// count that is none is a fault of the caller, said in a test build.
    pub(crate) fn new(slots: u32) -> Self {
        debug_assert!(slots.is_power_of_two(), "{slots} slots: a power of two");
        Self {
            top: CacheAligned(A::I64::new(0)),
            bottom: CacheAligned(A::I64::new(0)),
            slots: (0..slots).map(|_| A::I64::new(0)).collect(),
            mask: i64::from(slots) - 1,
        }
    }

    /// The slot of position `at`.
    #[inline]
    fn slot(&self, at: i64) -> &A::I64 {
        // `at & mask` is within the ring: the index cannot fail.
        let index = usize::try_from(at & self.mask).unwrap_or(0);
        &self.slots[index]
    }

    /// The owner pushes `task` at the bottom; full, the task comes back.
    #[inline]
    pub(crate) fn push(&self, task: TaskRef) -> Result<(), TaskRef> {
        let bottom = self.bottom.load(Ordering::Relaxed);
        let top = self.top.load(Ordering::Acquire);
        if bottom - top > self.mask {
            return Err(task);
        }
        self.slot(bottom)
            .store(task.to_bits().cast_signed(), Ordering::Relaxed);
        A::fence(Ordering::Release);
        self.bottom.store(bottom + 1, Ordering::Relaxed);
        Ok(())
    }

    /// The owner takes back the newest task.
    #[inline]
    pub(crate) fn pop(&self) -> Option<TaskRef> {
        // An empty queue costs two plain reads, no fence: the top only grows, and only the
        // owner moves the bottom, so a top at or past the bottom is an empty queue.
        if self.top.load(Ordering::Relaxed) >= self.bottom.load(Ordering::Relaxed) {
            return None;
        }
        let bottom = self.bottom.load(Ordering::Relaxed) - 1;
        self.bottom.store(bottom, Ordering::Relaxed);
        A::fence(Ordering::SeqCst);
        let top = self.top.load(Ordering::Relaxed);
        if top > bottom {
            self.bottom.store(bottom + 1, Ordering::Relaxed);
            return None;
        }
        let task = TaskRef::from_bits(self.slot(bottom).load(Ordering::Relaxed).cast_unsigned());
        if top == bottom {
            // The last task: the owner races the thieves for it.
            let won = self
                .top
                .compare_exchange(top, top + 1, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok();
            self.bottom.store(bottom + 1, Ordering::Relaxed);
            return won.then_some(task);
        }
        Some(task)
    }

    /// Another participant takes the oldest task.
    #[inline]
    pub(crate) fn steal(&self) -> Stolen {
        let top = self.top.load(Ordering::Acquire);
        A::fence(Ordering::SeqCst);
        let bottom = self.bottom.load(Ordering::Acquire);
        if top >= bottom {
            return Stolen::Empty;
        }
        let task = TaskRef::from_bits(self.slot(top).load(Ordering::Relaxed).cast_unsigned());
        match self
            .top
            .compare_exchange(top, top + 1, Ordering::SeqCst, Ordering::Relaxed)
        {
            Ok(_) => Stolen::Taken(task),
            Err(_) => Stolen::Retry,
        }
    }

    /// The tasks it holds now: a reading others may already have changed.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        let bottom = self.bottom.load(Ordering::Acquire);
        let top = self.top.load(Ordering::Acquire);
        usize::try_from(bottom - top).unwrap_or(0)
    }

    /// The slots of the ring.
    pub(crate) fn capacity(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;
    use std::collections::HashSet;
    use std::sync::Barrier;

    use super::{StealQueue, Stolen, TaskRef};
    use crate::atomics::{Explored, Hardware};

    #[test]
    fn the_owner_takes_back_last_in_first_out_and_a_full_ring_refuses() {
        let queue = StealQueue::<Hardware>::new(4);
        assert_eq!(queue.capacity(), 4);
        assert_eq!(queue.pop(), None);
        for slot in 0..4 {
            assert_eq!(queue.push(TaskRef::pooled(slot)), Ok(()));
        }
        assert_eq!(queue.push(TaskRef::pooled(9)), Err(TaskRef::pooled(9)));
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.steal(), Stolen::Taken(TaskRef::pooled(0)));
        assert_eq!(queue.pop(), Some(TaskRef::pooled(3)));
        assert_eq!(queue.pop(), Some(TaskRef::pooled(2)));
        assert_eq!(queue.pop(), Some(TaskRef::pooled(1)));
        assert_eq!(queue.pop(), None);
        assert_eq!(queue.steal(), Stolen::Empty);
    }

    /// The tasks of the test of the eight thieves.
    const TASKS: u32 = 200_000;
    /// Its bound of time: past it, it fails instead of hanging.
    const LIMIT: core::time::Duration = t3dd_base::test_support::TEST_WAIT_LIMIT;

    /// Each task is run exactly once under eight thieves and an owner that pushes and
    /// takes back, through many wrap-arounds of a small ring (INV-1).
    #[test]
    fn every_task_is_taken_exactly_once_under_eight_thieves() {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(eight_thieves());
        });
        let Ok((owner_taken, stolen)) = receiver.recv_timeout(LIMIT) else {
            panic!("the thieves did not end within {LIMIT:?}");
        };
        let mut seen = HashSet::new();
        let mut count = 0_usize;
        for task in owner_taken.iter().chain(stolen.iter().flatten()) {
            assert!(seen.insert(*task), "{task:?} taken twice");
            count += 1;
        }
        assert_eq!(Some(count), usize::try_from(TASKS).ok());
    }

    /// Eight thieves and an owner on a ring of 64: what the owner took, what each thief took.
    fn eight_thieves() -> (Vec<TaskRef>, Vec<Vec<TaskRef>>) {
        const THIEVES: usize = 8;
        let queue = StealQueue::<Hardware>::new(64);
        let start = Barrier::new(THIEVES + 1);
        let done = core::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            let thieves: Vec<_> = (0..THIEVES)
                .map(|_| {
                    let (queue, start, done) = (&queue, &start, &done);
                    scope.spawn(move || {
                        let mut taken = Vec::new();
                        start.wait();
                        loop {
                            match queue.steal() {
                                Stolen::Taken(task) => taken.push(task),
                                Stolen::Retry => {}
                                Stolen::Empty if done.load(Ordering::Acquire) => break,
                                Stolen::Empty => core::hint::spin_loop(),
                            }
                        }
                        taken
                    })
                })
                .collect();
            start.wait();
            let mut taken = Vec::new();
            for slot in 0..TASKS {
                let mut task = TaskRef::pooled(slot);
                while let Err(back) = queue.push(task) {
                    task = back;
                    if let Some(mine) = queue.pop() {
                        taken.push(mine);
                    }
                }
                if slot % 3 == 0
                    && let Some(mine) = queue.pop()
                {
                    taken.push(mine);
                }
            }
            while let Some(mine) = queue.pop() {
                taken.push(mine);
            }
            done.store(true, Ordering::Release);
            let stolen: Vec<Vec<TaskRef>> = thieves
                .into_iter()
                .map(|thief| thief.join().unwrap_or_default())
                .collect();
            (taken, stolen)
        })
    }

    /// How many times the model checker may switch threads where one could have gone on;
    /// a deeper exploration is `LOOM_MAX_PREEMPTIONS=3 cargo test --release -p t3dd_tasks
    /// queue_under_the_model_checker`.
    const PREEMPTION_BOUND: usize = 2;

    /// An owner pushes two tasks into a ring of two and takes back what it can, while two
    /// thieves steal: in every interleaving explored, each task is taken exactly once.
    #[test]
    fn queue_under_the_model_checker_loses_and_doubles_nothing() {
        let mut model = loom::model::Builder::new();
        if model.preemption_bound.is_none() {
            model.preemption_bound = Some(PREEMPTION_BOUND);
        }
        model.check(|| {
            let queue = loom::sync::Arc::new(StealQueue::<Explored>::new(2));
            let thieves: Vec<_> = (0..2)
                .map(|_| {
                    let queue = loom::sync::Arc::clone(&queue);
                    loom::thread::spawn(move || match queue.steal() {
                        Stolen::Taken(task) => task.pool_slot(),
                        Stolen::Empty | Stolen::Retry => None,
                    })
                })
                .collect();
            let mut taken: Vec<u32> = Vec::new();
            for slot in 1..=2 {
                if queue.push(TaskRef::pooled(slot)).is_err() {
                    taken.push(u32::MAX);
                }
            }
            while let Some(task) = queue.pop() {
                taken.extend(task.pool_slot());
            }
            for thief in thieves {
                taken.extend(thief.join().ok().flatten());
            }
            taken.sort_unstable();
            let mut whole = taken.clone();
            whole.dedup();
            assert_eq!(whole, taken, "a task taken twice");
            assert!(taken.iter().all(|slot| (1..=2).contains(slot)));
            // Every task pushed is taken by someone: the owner empties the queue last, and
            // a thief that lost a race left the task to the winner.
            assert_eq!(taken.len(), 2, "a task lost");
        });
    }
}
