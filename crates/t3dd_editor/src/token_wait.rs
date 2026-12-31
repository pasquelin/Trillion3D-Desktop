//! The wait of the threads of presentation for the submission token of the queue they share
//! (`009-editeur`).
//!
//! Every window of the editor submits through one queue, whose token only one submission holds at
//! a time; another is refused at once by `gpu.queue_busy` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §10, invariant 6).
//! A thread refused does not turn in place: it waits on a word, the count of the submissions
//! accepted, parked, and the thread whose submission was accepted, the token given back, raises
//! the word and wakes **one** thread that waits, each in turn: the token serves one at a time,
//! and waking them all would have all but one refused again, as many sendings as the square of
//! the windows. A
//! wait that ends on the token given back or at its bound is always followed by a sending, which
//! serves any wake the thread took; a thread woken that gives way instead passes the wake on.
//! Each wait is bounded (`editor.present.busy_wait_most_us`, and the deadline of the image): a wake
//! that never comes (a holder that is no thread of presentation) costs one sending again per bound,
//! never a spin.
//!
//! No wake is lost: a thread reads the word before it submits; refused, it says it waits, then
//! reads the word again before it parks. The thread that gave the token back raises the word, then
//! reads who waits. Either the waiter sees the word raised, or the giver sees a waiter, and an
//! `unpark` made before the `park` makes it return at once. All four are sequentially consistent.
//! A waiter the giver did not pick sleeps on: the one it picked sends, and gives the token back
//! in turn, or wakes the next.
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
    /// Where the next wake starts its search in the list: past the thread woken last, so that the
    /// threads that wait are served in turn, none left to its bound while the others are woken.
    next: AtomicUsize,
    /// Every thread of presentation of the queue.
    threads: ArcSwap<Vec<Arc<Waiter>>>,
    /// The longest one wait lasts before the thread sends again without a wake
    /// (`editor.present.busy_wait_most_us`).
    most: Duration,
    /// The threads woken so far, for the tests.
    #[cfg(test)]
    woken: AtomicUsize,
}

/// A thread of presentation among those of its queue: it leaves them when it is dropped, its
/// thread ended or not (a panic included), so that none is woken for a thread gone.
#[derive(Debug)]
pub(crate) struct Joined {
    wait: Arc<TokenWait>,
    waiter: Arc<Waiter>,
}

impl Joined {
    /// The thread, as it waits for the token.
    pub(crate) fn waiter(&self) -> &Waiter {
        &self.waiter
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        self.wait.leave(&self.waiter);
    }
}

/// How a wait for the token ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waited {
    /// The token was given back since the word was read: send again.
    GivenBack,
    /// The bound of the wait came first: send again all the same.
    Bound,
    /// The thread is asked something else (to end, to lend its surface): send no more;
    /// `reserved`, whether a wake was given to it meanwhile, which it passes on
    /// ([`TokenWait::pass_on`]).
    GaveWay { reserved: bool },
}

impl TokenWait {
    /// The wait of the threads of one queue, each wait bounded by `most`.
    pub(crate) fn new(most: Duration) -> Self {
        Self {
            given_back: AtomicU64::new(0),
            waiting: AtomicUsize::new(0),
            next: AtomicUsize::new(0),
            threads: ArcSwap::from_pointee(Vec::new()),
            most,
            #[cfg(test)]
            woken: AtomicUsize::new(0),
        }
    }

    /// The calling thread joins the threads of the queue, until the place given is dropped. Off
    /// the images: the list is made again, and the first read of the list on this thread is made
    /// here.
    pub(crate) fn join(self: &Arc<Self>) -> Joined {
        let waiter = Arc::new(Waiter {
            thread: std::thread::current(),
            waits: AtomicBool::new(false),
        });
        self.threads.rcu(|threads| {
            let mut threads = Vec::clone(threads);
            threads.push(Arc::clone(&waiter));
            threads
        });
        Joined {
            wait: Arc::clone(self),
            waiter,
        }
    }

    /// `waiter` leaves the threads of the queue; a thread that waits is woken, should the wake
    /// given to the one leaving have been its; the word is not raised, no token was given back.
    /// Off the images: the list is made again.
    fn leave(&self, waiter: &Arc<Waiter>) {
        self.threads.rcu(|threads| {
            threads
                .iter()
                .filter(|other| !Arc::ptr_eq(other, waiter))
                .cloned()
                .collect::<Vec<_>>()
        });
        self.pass_on();
    }

    /// The longest one wait lasts (`editor.present.busy_wait_most_us`).
    pub(crate) fn most(&self) -> Duration {
        self.most
    }

    /// The word, read before a submission: a wait after its refusal ends once the word moved.
    ///
    /// Cost: one atomic read.
    #[inline]
    pub(crate) fn word(&self) -> u64 {
        self.given_back.load(Ordering::SeqCst)
    }

    /// A submission was accepted, the token given back: the word raised, and one thread that
    /// waits woken ([`Self::pass_on`]).
    ///
    /// Cost: one atomic addition and one read; when a thread waits, the list read without a lock
    /// from where the last wake stopped up to the first that waits, and one `unpark`. No
    /// allocation.
    pub(crate) fn give_back(&self) {
        self.given_back.fetch_add(1, Ordering::SeqCst);
        self.pass_on();
    }

    /// Wakes one thread that waits, if one does: after a token given back, or by a thread
    /// reserved that gave way without sending, so that the wake goes on to the next. The search
    /// starts past the thread woken last and wraps around the list: the threads that wait are
    /// served in turn, never the first ones of the list alone while a later one waits out its
    /// bound. The thread is reserved first (its flag taken down), so that two wakes never go to
    /// one thread while another sleeps on; a thread woken whose word has not moved raises its flag
    /// again and parks again.
    ///
    /// Cost: one atomic read; when a thread waits, the list read without a lock from where the
    /// last wake stopped up to the first that waits, one atomic read per thread tried, one
    /// compare-and-swap for each found waiting, one atomic write and one `unpark`. No allocation.
    pub(crate) fn pass_on(&self) {
        if self.waiting.load(Ordering::SeqCst) == 0 {
            return;
        }
        let threads = self.threads.load();
        let count = threads.len();
        if count == 0 {
            return;
        }
        let start = self.next.load(Ordering::Relaxed) % count;
        let found = threads
            .iter()
            .enumerate()
            .cycle()
            .skip(start)
            .take(count)
            .find(|(_, waiter)| {
                waiter.waits.load(Ordering::SeqCst)
                    && waiter
                        .waits
                        .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
            });
        if let Some((rank, waiter)) = found {
            // Only where the next search starts: a race between two givers costs a turn, never
            // a wake.
            self.next.store(rank + 1, Ordering::Relaxed);
            #[cfg(test)]
            self.woken.fetch_add(1, Ordering::SeqCst);
            waiter.thread.unpark();
        }
    }

    /// Waits, parked, for the token, refused after the word read `seen`: until `give_way` says
    /// the thread is asked something else (read first, so that it never sends again then), until
    /// the word moves, or until `until` or the bound of one wait (`most`) from now, whichever is
    /// first; at once when `until` is past. A wake for anything else parks again, and costs no
    /// sending; the caller reads every source of its thread after this, a wake meant for them
    /// being taken here. A wait that ends [`Waited::GivenBack`] or [`Waited::Bound`] is always
    /// followed by a sending, which serves any wake it took; one that gives way says whether it
    /// was reserved, its wake then passed on by the caller.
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
        let end = until.min(now.checked_add(self.most).unwrap_or(now));
        self.waiting.fetch_add(1, Ordering::SeqCst);
        // Whether its flag was raised: taken down since by another, it was reserved.
        let mut raised = false;
        let waited = loop {
            if give_way() {
                break Waited::GaveWay { reserved: false };
            }
            if self.word() != seen {
                break Waited::GivenBack;
            }
            // Raised, the word not moved, then the word read again before the park: no wake is
            // lost, and a wake that reserved it for a token not given back leaves it waiting
            // again. A thread reserved as it leaves, on the token given back or at its bound,
            // sends again next, which serves the wake.
            waiter.waits.store(true, Ordering::SeqCst);
            raised = true;
            if self.word() != seen {
                break Waited::GivenBack;
            }
            let now = Instant::now();
            if now >= end {
                break Waited::Bound;
            }
            std::thread::park_timeout(end - now);
        };
        let reserved = raised && !waiter.waits.swap(false, Ordering::SeqCst);
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        match waited {
            Waited::GaveWay { .. } => Waited::GaveWay { reserved },
            other => other,
        }
    }

    /// The threads that wait now, for the tests.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    /// The threads of the queue, for the tests.
    #[cfg(test)]
    pub(crate) fn threads_count(&self) -> usize {
        self.threads.load().len()
    }

    /// The wakes given so far, for the tests.
    #[cfg(test)]
    pub(crate) fn woken(&self) -> usize {
        self.woken.load(Ordering::SeqCst)
    }

    /// Whether each thread of the queue, in the order they joined, has its flag raised, for the
    /// tests.
    #[cfg(test)]
    pub(crate) fn raised(&self) -> Vec<bool> {
        self.threads
            .load()
            .iter()
            .map(|waiter| waiter.waits.load(Ordering::SeqCst))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::until;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    /// Fixed (time): a bound of one wait short enough for a test that waits it out.
    const SHORT: Duration = Duration::from_millis(5);

    /// The fault: a thread refused by a busy queue turned in place until the token came back,
    /// a core burnt. A thread waiting is woken by the one that gives the token back, once.
    #[test]
    fn a_waiter_is_woken_by_the_token_given_back() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let joined = wait.join();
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
        let waited = wait.wait(joined.waiter(), seen, began + TEST_WAIT_LIMIT, || false);
        assert_eq!(waited, Waited::GivenBack);
        assert!(began.elapsed() < TEST_WAIT_LIMIT, "the wake was lost");
        assert!(giver.join().is_ok());
        assert_eq!(wait.waiting.load(Ordering::SeqCst), 0);
        assert!(!joined.waiter.waits.load(Ordering::SeqCst));
    }

    /// A token given back between the read of the word and the wait: no park at all.
    #[test]
    fn a_token_given_back_before_the_wait_is_not_waited_for() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let joined = wait.join();
        let seen = wait.word();
        wait.give_back();
        let began = Instant::now();
        assert_eq!(
            wait.wait(joined.waiter(), seen, began + TEST_WAIT_LIMIT, || false),
            Waited::GivenBack
        );
        assert!(began.elapsed() < SHORT * 100);
    }

    /// No wake: the wait ends at its bound, or at the deadline when it comes first; a deadline
    /// past ends it at once.
    #[test]
    fn a_wait_never_outlasts_its_bound_nor_the_deadline() {
        let wait = Arc::new(TokenWait::new(SHORT));
        let joined = wait.join();
        let seen = wait.word();
        let began = Instant::now();
        assert_eq!(
            wait.wait(joined.waiter(), seen, began + TEST_WAIT_LIMIT, || false),
            Waited::Bound
        );
        let waited = began.elapsed();
        assert!(waited >= SHORT && waited < TEST_WAIT_LIMIT, "{waited:?}");
        let long = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let long_joined = long.join();
        let began = Instant::now();
        assert_eq!(
            long.wait(long_joined.waiter(), long.word(), began + SHORT, || false),
            Waited::Bound
        );
        assert!(began.elapsed() < TEST_WAIT_LIMIT);
        let began = Instant::now();
        assert_eq!(
            long.wait(long_joined.waiter(), long.word(), began, || false),
            Waited::Bound
        );
        assert!(began.elapsed() < TEST_WAIT_LIMIT, "a deadline past waited");
    }

    /// The fault: a thread asked to end or to lend as the token was given back sent again before
    /// it gave way. Asked something else, it gives way first, the token given back or not.
    #[test]
    fn a_wait_gives_way_before_it_sends_again() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let joined = wait.join();
        let seen = wait.word();
        wait.give_back();
        assert_eq!(
            wait.wait(
                joined.waiter(),
                seen,
                Instant::now() + TEST_WAIT_LIMIT,
                || true
            ),
            Waited::GaveWay { reserved: false }
        );
    }

    /// A thread asked to end or to lend, woken for it, gives way at once.
    #[test]
    fn a_wait_gives_way_when_the_thread_is_asked_something_else() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let asked = Arc::new(AtomicBool::new(false));
        let (ready, ready_end) = std::sync::mpsc::sync_channel(1);
        let waiting = {
            let (wait, asked) = (Arc::clone(&wait), Arc::clone(&asked));
            std::thread::spawn(move || {
                let joined = wait.join();
                let seen = wait.word();
                let _ = ready.send(());
                let began = Instant::now();
                let waited = wait.wait(joined.waiter(), seen, began + TEST_WAIT_LIMIT, || {
                    asked.load(Ordering::Acquire)
                });
                (waited, began.elapsed())
            })
        };
        assert!(ready_end.recv_timeout(TEST_WAIT_LIMIT).is_ok());
        let thread = waiting.thread().clone();
        asked.store(true, Ordering::Release);
        thread.unpark();
        let Ok((waited, took)) = waiting.join() else {
            panic!("the waiting thread stopped");
        };
        assert!(matches!(waited, Waited::GaveWay { .. }), "{waited:?}");
        assert!(took < TEST_WAIT_LIMIT, "{took:?}");
    }

    /// A wake given to a thread that leaves would be lost with it: leaving passes a wake on to a
    /// thread that waits, which, the word not moved, sleeps on.
    #[test]
    fn a_thread_that_leaves_passes_a_wake_on() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let leaving = wait.join();
        let seen = wait.word();
        let waiting = {
            let wait = Arc::clone(&wait);
            std::thread::spawn(move || {
                let joined = wait.join();
                let waited = wait.wait(
                    joined.waiter(),
                    seen,
                    Instant::now() + TEST_WAIT_LIMIT,
                    || false,
                );
                (waited, joined)
            })
        };
        assert!(
            until(|| wait.raised() == [false, true]),
            "the other thread waits"
        );
        drop(leaving);
        assert_eq!(wait.woken(), 1, "no wake passed on");
        wait.give_back();
        assert!(matches!(waiting.join(), Ok((Waited::GivenBack, _))));
    }

    /// A thread that leaves, its place dropped, is no longer woken, and gives back no token.
    #[test]
    fn a_thread_that_leaves_is_forgotten() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let first = wait.join();
        let second = wait.join();
        assert_eq!(wait.threads_count(), 2);
        let seen = wait.word();
        drop(second);
        assert_eq!(wait.threads_count(), 1);
        assert_eq!(
            wait.word(),
            seen,
            "a token given back by a thread that left"
        );
        assert!(Arc::ptr_eq(&wait.threads.load()[0], &first.waiter));
    }

    /// One thread woken at most per token given back: the others sleep on.
    #[test]
    fn a_token_given_back_wakes_one_thread_at_most() {
        /// Fixed (count): the threads that wait.
        const THREADS: usize = 3;
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let seen = wait.word();
        let threads: Vec<_> = (0..THREADS)
            .map(|_| {
                let wait = Arc::clone(&wait);
                std::thread::spawn(move || {
                    let joined = wait.join();
                    let waited = wait.wait(
                        joined.waiter(),
                        seen,
                        Instant::now() + TEST_WAIT_LIMIT,
                        || false,
                    );
                    // Its place kept: a thread that leaves passes a wake on.
                    (waited, joined)
                })
            })
            .collect();
        // Every thread joined and waiting, its flag raised: the wakes given are counted, not
        // timed, whatever the load of the machine. A thread may still be between its flag and
        // its last read of the word, and leave on its own: tokens are given back until every
        // thread is done, never more than one wake for each.
        let all_wait = || {
            let threads = wait.threads.load();
            threads.len() == THREADS
                && threads
                    .iter()
                    .all(|waiter| waiter.waits.load(Ordering::SeqCst))
        };
        assert!(until(all_wait), "all wait");
        let all_done = until(|| {
            let before = wait.woken();
            wait.give_back();
            let woken = wait.woken() - before;
            assert!(woken <= 1, "{woken} threads woken for one token given back");
            threads.iter().all(std::thread::JoinHandle::is_finished)
        });
        assert!(all_done, "a thread waiting never woken");
        for thread in threads {
            assert!(matches!(thread.join(), Ok((Waited::GivenBack, _))));
        }
    }

    /// Three threads in continuous contention, each back to wait as soon as it is served: the
    /// wakes go to each in turn. Fault caught: every wake went to the first thread of the list
    /// that waited, the last one served only at the bound of its wait, an image late.
    #[test]
    fn the_threads_that_wait_are_woken_in_turn() {
        /// Fixed (count): the threads that wait.
        const THREADS: usize = 3;
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        // Joined from this thread: the wakes are read off the flags, not off the threads.
        let joined: Vec<Joined> = (0..THREADS).map(|_| wait.join()).collect();
        wait.waiting.fetch_add(THREADS, Ordering::SeqCst);
        for waiter in &joined {
            waiter.waiter.waits.store(true, Ordering::SeqCst);
        }
        for served in 0..THREADS * 2 {
            wait.give_back();
            let rank = served % THREADS;
            let mut expected = [true; THREADS];
            expected[rank] = false;
            assert_eq!(wait.raised(), expected, "wake {served}");
            // Served, it sends, then comes back to wait at once.
            joined[rank].waiter.waits.store(true, Ordering::SeqCst);
        }
        wait.waiting.fetch_sub(THREADS, Ordering::SeqCst);
    }

    /// The token given back, a thread waiting, and a wait to its bound: no allocation.
    #[test]
    fn giving_the_token_back_and_a_wait_allocate_nothing() {
        let wait = Arc::new(TokenWait::new(SHORT));
        let joined = wait.join();
        joined.waiter.waits.store(true, Ordering::SeqCst);
        wait.waiting.fetch_add(1, Ordering::SeqCst);
        // The first read of the list on this thread was made by `join`.
        let counted = allocation_counter::measure(|| {
            wait.give_back();
            wait.give_back();
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        let counted = allocation_counter::measure(|| {
            let _ = wait.wait(joined.waiter(), wait.word(), Instant::now() + SHORT, || {
                false
            });
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}
