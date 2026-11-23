//! The queue of one participant, one per band (§3.6): a fixed ring of atomic words, its
//! owner pushes and takes back at the bottom (last in, first out), the others steal at the
//! top (the oldest, hence the largest half of a range). The algorithm of Chase and Lev in
//! its form for weak memory models (Lê, Pop, Cohen, Zappa Nardelli, PPoPP 2013), on a ring
//! that never grows: full, a push gives the task back, and the caller sends it to the global
//! queue of its band. Safe Rust: the slots are atomic words, never cells.
//!
//! The queue is generic over its atomics only so that the model checker explores it with
//! its own (`loom`); the engine uses the hardware's.

use core::sync::atomic::{AtomicI64, Ordering};

use t3dd_alloc::CacheAligned;

use super::task_ref::TaskRef;

/// An atomic word of the queue.
pub(crate) trait Word: Send + Sync {
    /// A word holding `value`.
    fn new(value: i64) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> i64;
    /// Stores it.
    fn store(&self, value: i64, order: Ordering);
    /// Compares and exchanges it.
    fn compare_exchange(
        &self,
        current: i64,
        new: i64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<i64, i64>;
}

/// The atomics a queue is built on.
pub(crate) trait Model {
    /// Its word.
    type Word: Word;
    /// A fence.
    fn fence(order: Ordering);
}

impl Word for AtomicI64 {
    #[inline]
    fn new(value: i64) -> Self {
        AtomicI64::new(value)
    }

    #[inline]
    fn load(&self, order: Ordering) -> i64 {
        AtomicI64::load(self, order)
    }

    #[inline]
    fn store(&self, value: i64, order: Ordering) {
        AtomicI64::store(self, value, order);
    }

    #[inline]
    fn compare_exchange(
        &self,
        current: i64,
        new: i64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<i64, i64> {
        AtomicI64::compare_exchange(self, current, new, success, failure)
    }
}

/// The atomics of the hardware.
pub(crate) struct Hardware;

impl Model for Hardware {
    type Word = AtomicI64;

    #[inline]
    fn fence(order: Ordering) {
        core::sync::atomic::fence(order);
    }
}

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
pub(crate) struct StealQueue<M: Model> {
    /// Where the thieves take: on its own line.
    top: CacheAligned<M::Word>,
    /// Where the owner pushes and takes back: on its own line.
    bottom: CacheAligned<M::Word>,
    /// The ring: a power of two, so that a position is masked into a slot.
    slots: Box<[M::Word]>,
    /// The slots less one.
    mask: i64,
}

impl<M: Model> StealQueue<M> {
    /// A queue of `slots` slots, rounded up to a power of two, all reserved now.
    pub(crate) fn new(slots: u32) -> Self {
        let slots = slots.max(1).next_power_of_two();
        Self {
            top: CacheAligned(M::Word::new(0)),
            bottom: CacheAligned(M::Word::new(0)),
            slots: (0..slots).map(|_| M::Word::new(0)).collect(),
            mask: i64::from(slots) - 1,
        }
    }

    /// The slot of position `at`.
    #[inline]
    fn slot(&self, at: i64) -> &M::Word {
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
        M::fence(Ordering::Release);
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
        M::fence(Ordering::SeqCst);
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
        M::fence(Ordering::SeqCst);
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

    use super::{Hardware, Model, StealQueue, Stolen, TaskRef, Word};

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
    const LIMIT: core::time::Duration = core::time::Duration::from_secs(60);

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

    /// The atomics of the model checker: every interleaving, and the values a relaxed load
    /// may see, are explored.
    struct Explored;

    impl Word for loom::sync::atomic::AtomicI64 {
        fn new(value: i64) -> Self {
            loom::sync::atomic::AtomicI64::new(value)
        }

        fn load(&self, order: Ordering) -> i64 {
            loom::sync::atomic::AtomicI64::load(self, order)
        }

        fn store(&self, value: i64, order: Ordering) {
            loom::sync::atomic::AtomicI64::store(self, value, order);
        }

        fn compare_exchange(
            &self,
            current: i64,
            new: i64,
            success: Ordering,
            failure: Ordering,
        ) -> Result<i64, i64> {
            loom::sync::atomic::AtomicI64::compare_exchange(self, current, new, success, failure)
        }
    }

    impl Model for Explored {
        type Word = loom::sync::atomic::AtomicI64;

        fn fence(order: Ordering) {
            loom::sync::atomic::fence(order);
        }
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
