//! The mark of rest of a worker of service, and the stop (amendment 26 point 17): a worker of
//! service at rest runs no task before it takes its mark off and reads the stop again, so the
//! stop does not wait for it. Both sides have the one form the model checker verifies: a
//! write, a barrier, a read — the stop writes the stop, then reads the marks; the worker takes
//! its mark off, then reads the stop. Of the two, one always sees the other: the stop sees the
//! mark taken off and waits for the worker, or the worker sees the stop and leaves, having
//! run nothing. Written once over the atomics, for the engine and for its model.

use core::sync::atomic::Ordering;

use crate::atomics::{AtomicWord, Atomics};

/// The thread that stops says it waits, before it writes the stop: the barrier of
/// `write_stop`, which follows, orders it before every mark the stop reads, so that a worker
/// that sees the stop sees it waits.
#[inline]
pub(crate) fn begin_wait<A: Atomics>(waits: &A::Bool) {
    waits.store(true, Ordering::Release);
}

/// The stop writes the stop, then a barrier: every mark it reads after is read in the total
/// order of the barriers.
#[inline]
pub(crate) fn write_stop<A: Atomics>(stopping: &A::Bool) {
    stopping.store(true, Ordering::Release);
    A::fence(Ordering::SeqCst);
}

/// Whether the worker of `resting` is at rest, read by the stop after `write_stop`: a worker
/// seen at rest finished all it ran, and what it wrote is seen.
#[inline]
pub(crate) fn at_rest<A: Atomics>(resting: &A::Bool) -> bool {
    resting.load(Ordering::Acquire)
}

/// The worker goes to rest: its mark posed after all its work wrote, a barrier, then the stop
/// and the wait of the thread that stops read. Whether to wake that thread, which looks at the
/// marks again: only while a stop is written and its thread waits, never at the start. Of the
/// worker and the stop, one always sees the other: the stop reads the mark posed, or the
/// worker sees the stop and its wait, and wakes it.
#[inline]
pub(crate) fn go_to_rest<A: Atomics>(
    resting: &A::Bool,
    stopping: &A::Bool,
    waits: &A::Bool,
) -> bool {
    resting.store(true, Ordering::Release);
    A::fence(Ordering::SeqCst);
    stopping.load(Ordering::Relaxed) && waits.load(Ordering::Relaxed)
}

/// The look of a worker at the stop between two tasks, at work: one read, no barrier, never
/// a cost per task beyond it. It lets a worker at work leave at its next task. It takes no
/// mark off: a worker back from rest by this look alone would work under its mark, and a stop
/// that reads it still posed leaves a worker that runs, whatever the order of memory (the
/// model `the_look_at_work_never_stands_for_the_return_from_rest`). Every return from rest
/// goes through `back_from_rest` first.
#[inline]
pub(crate) fn stop_seen_at_work<A: Atomics>(stopping: &A::Bool) -> bool {
    stopping.load(Ordering::Acquire)
}

/// The worker goes back from rest to work: its mark taken off, a barrier, then the stop read.
/// Whether it must leave instead, having run nothing: the stop may not have waited for it.
#[inline]
pub(crate) fn back_from_rest<A: Atomics>(resting: &A::Bool, stopping: &A::Bool) -> bool {
    resting.store(false, Ordering::Relaxed);
    A::fence(Ordering::SeqCst);
    stopping.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use loom::sync::Arc;
    use loom::sync::atomic::{AtomicBool, Ordering};
    use loom::thread;

    use super::{at_rest, back_from_rest, begin_wait, go_to_rest, stop_seen_at_work, write_stop};
    use crate::atomics::{Explored, checker};

    /// The times a worker of the model goes from rest to work.
    const ROUNDS: usize = 2;

    /// The mark of one worker, the stop, the wait of the thread that stops, and what each
    /// task of the worker wrote.
    struct Marks {
        resting: AtomicBool,
        stopping: AtomicBool,
        waits: AtomicBool,
        ran: [AtomicBool; ROUNDS],
    }

    impl Marks {
        /// A worker at rest (`resting`) or at work, no stop, nobody waiting.
        fn new(resting: bool) -> Arc<Self> {
            Arc::new(Self {
                resting: AtomicBool::new(resting),
                stopping: AtomicBool::new(false),
                waits: AtomicBool::new(false),
                ran: core::array::from_fn(|_| AtomicBool::new(false)),
            })
        }

        /// The worker goes to rest: whether it wakes the thread that stops.
        fn go_to_rest(&self) -> bool {
            go_to_rest::<Explored>(&self.resting, &self.stopping, &self.waits)
        }
    }

    /// The model of every return from rest of the worker (`worker.rs`: its entry in its loop,
    /// the end of its spinning, its wake, the probe, a measure): each goes through
    /// `back_from_rest`, which this model shows is enough — its barrier and its read of the
    /// stop included, each of which it needs; the model below shows the look at work, which
    /// takes no mark off, is not, so none of these guards can be left out.
    ///
    /// A worker born at rest goes back to work twice — a task, then its rest, each time —
    /// while the stop is written and reads its mark, once, then once more as a wake makes it
    /// read again. Whenever the stop leaves the worker (reads it at rest), each task either
    /// never ran, or had ended and the stop sees what it wrote: never a task past a stop that
    /// left it — the second return from rest included, after the stop read the mark posed by
    /// the first — and never a deadline kept, a probe served or a measure joined, which pass
    /// through the same return from rest.
    #[test]
    fn a_worker_back_from_rest_never_runs_past_a_stop_that_left_it() {
        checker().check(|| {
            let marks = Marks::new(true);
            let worker = {
                let marks = Arc::clone(&marks);
                thread::spawn(move || {
                    for ran in &marks.ran {
                        if back_from_rest::<Explored>(&marks.resting, &marks.stopping) {
                            break;
                        }
                        ran.store(true, Ordering::Relaxed);
                        let _ = marks.go_to_rest();
                    }
                })
            };
            write_stop::<Explored>(&marks.stopping);
            let left = at_rest::<Explored>(&marks.resting) || at_rest::<Explored>(&marks.resting);
            let seen = marks.ran.each_ref().map(|ran| ran.load(Ordering::Relaxed));
            assert!(worker.join().is_ok());
            for (ran, seen) in marks.ran.iter().zip(seen) {
                assert!(
                    !left || !ran.load(Ordering::Relaxed) || seen,
                    "a worker the stop left ran a task past it"
                );
            }
        });
    }

    /// A worker at work goes to rest — its task ended, or as it leaves — while the thread
    /// that stops says it waits, writes the stop and reads the mark: the stop reads the mark
    /// posed, or the worker wakes it. Never both missed: no wake is lost, and a worker at work
    /// at the stop is waited for until its task ends, not until it leaves.
    #[test]
    fn the_stop_never_misses_a_worker_back_at_rest() {
        checker().check(|| {
            let marks = Marks::new(false);
            let worker = {
                let marks = Arc::clone(&marks);
                thread::spawn(move || marks.go_to_rest())
            };
            begin_wait::<Explored>(&marks.waits);
            write_stop::<Explored>(&marks.stopping);
            let seen = at_rest::<Explored>(&marks.resting);
            let woken = worker.join().unwrap_or(false);
            assert!(
                seen || woken,
                "the stop missed a worker back at rest, and nobody woke it"
            );
        });
    }

    /// A worker at rest that went back to work by the look at work alone — without
    /// `back_from_rest` — while the stop is written and reads its mark: the model finds a task
    /// run past a stop that left it. Not by an order of memory: the look takes no mark off, so
    /// the stop reads the mark still posed and leaves a worker that runs, in an order as plain
    /// as the worker reading the stop just before it is written. The guards of the returns
    /// from rest are needed for that reason; the barrier inside them is the other model's.
    #[test]
    #[should_panic(expected = "a worker the stop left ran a task past it")]
    fn the_look_at_work_never_stands_for_the_return_from_rest() {
        checker().check(|| {
            let marks = Marks::new(true);
            let worker = {
                let marks = Arc::clone(&marks);
                thread::spawn(move || {
                    if !stop_seen_at_work::<Explored>(&marks.stopping) {
                        marks.ran[0].store(true, Ordering::Relaxed);
                    }
                })
            };
            write_stop::<Explored>(&marks.stopping);
            let left = at_rest::<Explored>(&marks.resting);
            let seen = marks.ran[0].load(Ordering::Relaxed);
            assert!(worker.join().is_ok());
            assert!(
                !left || !marks.ran[0].load(Ordering::Relaxed) || seen,
                "a worker the stop left ran a task past it"
            );
        });
    }
}
