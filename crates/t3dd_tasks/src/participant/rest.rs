//! The mark of rest of a worker of service, and the stop (amendment 26 point 17): a worker of
//! service at rest runs no task before it takes its mark off and reads the stop again, so the
//! stop does not wait for it. Both sides have the one form the model checker verifies: a
//! write, a barrier, a read — the stop writes the stop, then reads the marks; the worker takes
//! its mark off, then reads the stop. Of the two, one always sees the other: the stop sees the
//! mark taken off and waits for the worker, or the worker sees the stop and leaves, having
//! run nothing. Written once over the atomics, for the engine and for its model.

use core::sync::atomic::Ordering;

use crate::atomics::{AtomicWord, Atomics};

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

/// The worker goes to rest: its mark posed after all its work wrote.
#[inline]
pub(crate) fn go_to_rest<A: Atomics>(resting: &A::Bool) {
    resting.store(true, Ordering::Release);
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

    use super::{at_rest, back_from_rest, go_to_rest, write_stop};
    use crate::atomics::{Explored, checker};

    /// The mark of one worker, the stop, and what the worker's task wrote.
    struct Marks {
        resting: AtomicBool,
        stopping: AtomicBool,
        ran: AtomicBool,
    }

    /// A worker born at rest goes back to work while the stop is written and reads its mark,
    /// once, then once more as a wake makes it read again. Whenever the stop leaves the worker
    /// (reads it at rest), either the worker ran nothing, or its task had ended and the stop
    /// sees what it wrote: never a task past a stop that left it, deadline kept included (the
    /// same return from rest).
    #[test]
    fn a_worker_back_from_rest_never_runs_past_a_stop_that_left_it() {
        checker().check(|| {
            let marks = Arc::new(Marks {
                resting: AtomicBool::new(true),
                stopping: AtomicBool::new(false),
                ran: AtomicBool::new(false),
            });
            let worker = {
                let marks = Arc::clone(&marks);
                thread::spawn(move || {
                    if !back_from_rest::<Explored>(&marks.resting, &marks.stopping) {
                        // Its task, then its rest.
                        marks.ran.store(true, Ordering::Relaxed);
                        go_to_rest::<Explored>(&marks.resting);
                    }
                })
            };
            write_stop::<Explored>(&marks.stopping);
            let left = at_rest::<Explored>(&marks.resting) || at_rest::<Explored>(&marks.resting);
            let seen = marks.ran.load(Ordering::Relaxed);
            assert!(worker.join().is_ok());
            let ran = marks.ran.load(Ordering::Relaxed);
            assert!(
                !left || !ran || seen,
                "a worker the stop left ran a task past it"
            );
        });
    }
}
