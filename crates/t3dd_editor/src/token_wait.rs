//! The wait of the threads of presentation for the submission token of the queue they share
//! (`docs/design/editeur.md`, amendment 6).
//!
//! Every window of the editor submits through one queue, whose token only one submission holds at
//! a time; another is refused at once by `gpu.queue_busy` (`docs/design/gpu.md` §10, invariant 6).
//! A thread refused does not turn in place: it waits on a word, the count of the submissions
//! accepted, parked, and the thread whose submission was accepted, the token given back, raises
//! the word and wakes the threads that wait. Each wait is bounded (`editor.present.busy_wait_most_us`,
//! and the deadline of the image): a wake that never comes (a holder that is no thread of
//! presentation) costs one sending again per bound, never a spin.
//!
//! No wake is lost: a thread reads the word before it submits; refused, it says it waits, then
//! reads the word again before it parks. The thread that gave the token back raises the word, then
//! reads who waits. Either the waiter sees the word raised, or the giver sees the waiter, and an
//! `unpark` made before the `park` makes it return at once. All four are sequentially consistent.
//!
//! No lock: the list of the threads is replaced whole when a thread joins or leaves (off the
//! images), and read without a lock by the giver, only when a thread waits.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::Thread;
use std::time::Instant;

use arc_swap::ArcSwap;

/// One thread of presentation of the queue, and whether it waits for the token now.
#[derive(Debug)]
pub(crate) struct Waiter {
    thread: Thread,
    waits: AtomicBool,
}

/// What the threads of presentation of one queue share to wait for its token.
#[derive(Debug)]
pub(crate) struct TokenWait {
    /// The submissions accepted so far, each raised once the token is given back: the word the
    /// threads refused wait on.
    given_back: AtomicU64,
    /// The threads that wait now: the giver reads the list only when one does.
    waiting: AtomicUsize,
    /// Every thread of presentation of the queue.
    threads: ArcSwap<Vec<Arc<Waiter>>>,
    /// The longest one wait lasts before the thread sends again without a wake
    /// (`editor.present.busy_wait_most_us`).
    most: Duration,
}

/// How a wait for the token ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waited {
    /// The token was given back since the word was read: send again.
    GivenBack,
    /// The bound of the wait came first: send again all the same.
    Bound,
    /// The thread is asked something else (to end, to lend its surface): send no more.
    GaveWay,
}

impl TokenWait {
    /// The wait of the threads of one queue, each wait bounded by `most`.
    pub(crate) fn new(most: Duration) -> Self {
        Self {
            given_back: AtomicU64::new(0),
            waiting: AtomicUsize::new(0),
            threads: ArcSwap::from_pointee(Vec::new()),
            most,
        }
    }

    /// The calling thread joins the threads of the queue. Off the images: the list is made again,
    /// and the first read of the list on this thread is made here.
    pub(crate) fn join(&self) -> Arc<Waiter> {
        let waiter = Arc::new(Waiter {
            thread: std::thread::current(),
            waits: AtomicBool::new(false),
        });
        self.threads.rcu(|threads| {
            let mut threads = Vec::clone(threads);
            threads.push(Arc::clone(&waiter));
            threads
        });
        waiter
    }

    /// `waiter` leaves the threads of the queue; the threads waiting are woken, so that none waits
    /// on a thread gone. Off the images: the list is made again.
    pub(crate) fn leave(&self, waiter: &Arc<Waiter>) {
        self.threads.rcu(|threads| {
            threads
                .iter()
                .filter(|other| !Arc::ptr_eq(other, waiter))
                .cloned()
                .collect::<Vec<_>>()
        });
        self.give_back();
    }

    /// The word, read before a submission: a wait after its refusal ends once the word moved.
    ///
    /// Cost: one atomic read.
    #[inline]
    pub(crate) fn word(&self) -> u64 {
        self.given_back.load(Ordering::SeqCst)
    }

    /// A submission was accepted, the token given back: the word raised, and the threads that
    /// wait woken.
    ///
    /// Cost: one atomic addition and one read; when a thread waits, the list read without a lock
    /// and one `unpark` per thread that waits. No allocation.
    pub(crate) fn give_back(&self) {
        self.given_back.fetch_add(1, Ordering::SeqCst);
        if self.waiting.load(Ordering::SeqCst) == 0 {
            return;
        }
        for waiter in self.threads.load().iter() {
            if waiter.waits.load(Ordering::SeqCst) {
                waiter.thread.unpark();
            }
        }
    }

    /// Waits, parked, for the token, refused after the word read `seen`: until the word moves,
    /// until `until` or the bound of one wait (`most`) from now, whichever is first, or until
    /// `give_way` says the thread is asked something else. A wake for anything else parks again,
    /// and costs no sending; the caller reads every source of its thread after this, a wake meant
    /// for them being taken here.
    ///
    /// Cost: a few atomic operations; one `park` per wake. No allocation.
    pub(crate) fn wait(
        &self,
        waiter: &Waiter,
        seen: u64,
        until: Instant,
        give_way: impl Fn() -> bool,
    ) -> Waited {
        let now = Instant::now();
        let bound = now.checked_add(self.most).unwrap_or(now);
        // A deadline past (a late update still sending): the bound alone.
        let end = if until > now { until.min(bound) } else { bound };
        waiter.waits.store(true, Ordering::SeqCst);
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let waited = loop {
            if self.word() != seen {
                break Waited::GivenBack;
            }
            if give_way() {
                break Waited::GaveWay;
            }
            let now = Instant::now();
            if now >= end {
                break Waited::Bound;
            }
            std::thread::park_timeout(end - now);
        };
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        waiter.waits.store(false, Ordering::SeqCst);
        waited
    }

    /// The threads that wait now, for the tests.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (time): how long a test waits for a thread, at most, on a machine under load.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// Fixed (time): a bound of one wait short enough for a test that waits it out.
    const SHORT: Duration = Duration::from_millis(5);

    /// The fault: a thread refused by a busy queue turned in place until the token came back,
    /// a core burnt. A thread waiting is woken by the one that gives the token back, once.
    #[test]
    fn a_waiter_is_woken_by_the_token_given_back() {
        let wait = Arc::new(TokenWait::new(PATIENCE));
        let waiter = wait.join();
        let seen = wait.word();
        let giver = {
            let wait = Arc::clone(&wait);
            std::thread::spawn(move || {
                // Given back once the waiter is parked, or before: no wake is lost either way.
                std::thread::sleep(SHORT);
                wait.give_back();
            })
        };
        let began = Instant::now();
        let waited = wait.wait(&waiter, seen, began + PATIENCE, || false);
        assert_eq!(waited, Waited::GivenBack);
        assert!(began.elapsed() < PATIENCE, "the wake was lost");
        assert!(giver.join().is_ok());
        assert_eq!(wait.waiting.load(Ordering::SeqCst), 0);
        assert!(!waiter.waits.load(Ordering::SeqCst));
    }

    /// A token given back between the read of the word and the wait: no park at all.
    #[test]
    fn a_token_given_back_before_the_wait_is_not_waited_for() {
        let wait = TokenWait::new(PATIENCE);
        let waiter = wait.join();
        let seen = wait.word();
        wait.give_back();
        let began = Instant::now();
        assert_eq!(
            wait.wait(&waiter, seen, began + PATIENCE, || false),
            Waited::GivenBack
        );
        assert!(began.elapsed() < SHORT * 100);
    }

    /// No wake: the wait ends at its bound, or at the deadline when it comes first; a deadline
    /// past waits the bound alone.
    #[test]
    fn a_wait_never_outlasts_its_bound_nor_the_deadline() {
        let wait = TokenWait::new(SHORT);
        let waiter = wait.join();
        let seen = wait.word();
        let began = Instant::now();
        assert_eq!(
            wait.wait(&waiter, seen, began + PATIENCE, || false),
            Waited::Bound
        );
        let waited = began.elapsed();
        assert!(waited >= SHORT && waited < PATIENCE, "{waited:?}");
        let long = TokenWait::new(PATIENCE);
        let waiter = long.join();
        let began = Instant::now();
        assert_eq!(
            long.wait(&waiter, long.word(), began + SHORT, || false),
            Waited::Bound
        );
        assert!(began.elapsed() < PATIENCE);
        let began = Instant::now();
        assert_eq!(
            wait.wait(&waiter, wait.word(), began, || false),
            Waited::Bound
        );
        assert!(began.elapsed() >= SHORT);
    }

    /// A thread asked to end or to lend, woken for it, gives way at once.
    #[test]
    fn a_wait_gives_way_when_the_thread_is_asked_something_else() {
        let wait = Arc::new(TokenWait::new(PATIENCE));
        let asked = Arc::new(AtomicBool::new(false));
        let (ready, ready_end) = std::sync::mpsc::sync_channel(1);
        let waiting = {
            let (wait, asked) = (Arc::clone(&wait), Arc::clone(&asked));
            std::thread::spawn(move || {
                let waiter = wait.join();
                let seen = wait.word();
                let _ = ready.send(());
                let began = Instant::now();
                let waited = wait.wait(&waiter, seen, began + PATIENCE, || {
                    asked.load(Ordering::Acquire)
                });
                (waited, began.elapsed())
            })
        };
        assert!(ready_end.recv_timeout(PATIENCE).is_ok());
        let thread = waiting.thread().clone();
        asked.store(true, Ordering::Release);
        thread.unpark();
        let Ok((waited, took)) = waiting.join() else {
            panic!("the waiting thread stopped");
        };
        assert_eq!(waited, Waited::GaveWay);
        assert!(took < PATIENCE, "{took:?}");
    }

    /// A thread that leaves wakes those that wait, and is no longer woken.
    #[test]
    fn a_thread_that_leaves_wakes_the_waiters_and_is_forgotten() {
        let wait = TokenWait::new(PATIENCE);
        let first = wait.join();
        let second = wait.join();
        assert_eq!(wait.threads.load().len(), 2);
        let seen = wait.word();
        wait.leave(&second);
        assert_eq!(wait.threads.load().len(), 1);
        assert_ne!(wait.word(), seen, "the waiters woken");
        assert!(Arc::ptr_eq(&wait.threads.load()[0], &first));
    }

    /// The token given back, a thread waiting, and a wait to its bound: no allocation.
    #[test]
    fn giving_the_token_back_and_a_wait_allocate_nothing() {
        let wait = TokenWait::new(SHORT);
        let waiter = wait.join();
        waiter.waits.store(true, Ordering::SeqCst);
        wait.waiting.fetch_add(1, Ordering::SeqCst);
        // The first read of the list on this thread was made by `join`.
        let counted = allocation_counter::measure(|| {
            wait.give_back();
            wait.give_back();
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        let counted = allocation_counter::measure(|| {
            let _ = wait.wait(&waiter, wait.word(), Instant::now(), || false);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}
