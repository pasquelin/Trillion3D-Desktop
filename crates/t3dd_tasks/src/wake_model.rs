//! A model of the protocol of sleep and wake (§3.9), explored by the model checker (`loom`)
//! as the queue of a participant is: a worker and an attached participant of one family, and
//! a poster. Each sleeps in two steps (its bit, a barrier, a last look, then `park`), is woken
//! by a post that finds nobody searching, searches, and stops searching by the one rule of
//! `crate::sleep::stop_searching`: the count given back, and the last searcher wakes another
//! when it found work, or when it leaves with work in the queue; one that declines to sleep
//! because it sees work counts again as searching, so that leaving after passes the wake on.
//! The model checks that a task posted is always taken while one participant stays: a lost
//! wake leaves every thread parked, which the checker reports.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, Ordering, fence};
use loom::thread::{self, Thread};

/// The two participants: the worker, and the attached participant.
const WORKER: u32 = 0;
const ATTACHED: u32 = 1;

/// What the participants share.
struct World {
    /// The tasks posted and not taken.
    queue: AtomicU32,
    /// The participants searching (counted).
    searching: AtomicU32,
    /// The participants asleep, one bit each.
    sleepers: AtomicU32,
    /// The tasks taken.
    taken: AtomicU32,
    /// Asked to leave: the worker (a departure), the attached participant (its task ended).
    leave: [AtomicBool; 2],
    /// The threads, to wake them.
    threads: loom::sync::Mutex<[Option<Thread>; 2]>,
    /// The thread that waits for the task to be taken.
    main: Thread,
}

impl World {
    /// Wakes participant `who`.
    fn unpark(&self, who: u32) {
        if let Ok(threads) = self.threads.lock()
            && let Some(Some(thread)) = threads.get(who as usize)
        {
            thread.unpark();
        }
    }

    /// One searcher stops; whether it was the last.
    fn end_search(&self) -> bool {
        self.searching
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                Some(count.saturating_sub(1))
            })
            .is_ok_and(|before| before == 1)
    }

    /// Wakes one sleeper: counted before its bit is taken; tries again when it gives the
    /// last count back and a sleeper came meanwhile.
    fn wake_one(&self) {
        if self.sleepers.load(Ordering::SeqCst) == 0 {
            return;
        }
        loop {
            self.searching.fetch_add(1, Ordering::SeqCst);
            let taken = self
                .sleepers
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |bits| {
                    (bits != 0).then(|| bits & (bits - 1))
                });
            if let Ok(bits) = taken {
                self.unpark(bits.trailing_zeros());
                return;
            }
            if !self.end_search() || self.sleepers.load(Ordering::SeqCst) == 0 {
                return;
            }
        }
    }

    /// A post: the task pushed, the barrier, then a wake when nobody searches.
    fn post(&self) {
        self.queue.fetch_add(1, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.searching.load(Ordering::SeqCst) == 0 {
            self.wake_one();
        }
    }

    /// Takes a task: whether one was there.
    fn take(&self) -> bool {
        self.queue
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                count.checked_sub(1)
            })
            .is_ok()
    }

    /// The one rule to stop searching, as `crate::sleep::stop_searching`: the count given
    /// back; the last searcher wakes another when it found work, or when it leaves with work
    /// in the queue (one that goes to sleep takes every task here: it wakes nobody).
    fn stop_searching(&self, why: Why) {
        if !self.end_search() {
            return;
        }
        match why {
            Why::Found => {
                fence(Ordering::SeqCst);
                if self.searching.load(Ordering::SeqCst) == 0 {
                    self.wake_one();
                }
            }
            Why::Sleeping => {}
            Why::Leaving => {
                fence(Ordering::SeqCst);
                if self.queue.load(Ordering::SeqCst) > 0 {
                    self.wake_one();
                }
            }
        }
    }
}

/// Why a participant stops searching.
#[derive(Clone, Copy)]
enum Why {
    Found,
    Sleeping,
    Leaving,
}

/// The loop of participant `me`: take, else stop searching and sleep in two steps; asked to
/// leave, it leaves at its rest.
fn participant(world: &World, me: u32) {
    let bit = 1 << me;
    let mut searching = false;
    let mut spun = false;
    loop {
        if world.leave[me as usize].load(Ordering::SeqCst) {
            break;
        }
        if world.take() {
            if searching {
                searching = false;
                world.stop_searching(Why::Found);
            }
            world.taken.fetch_add(1, Ordering::SeqCst);
            world.main.unpark();
            continue;
        }
        if !searching && !spun {
            // It spins before it sleeps: it counts as searching, and posts leave their wake
            // to it.
            spun = true;
            world.searching.fetch_add(1, Ordering::SeqCst);
            searching = true;
            continue;
        }
        spun = false;
        if searching {
            searching = false;
            world.stop_searching(Why::Sleeping);
        }
        world.sleepers.fetch_or(bit, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        let declines = world.queue.load(Ordering::SeqCst) > 0
            || world.leave[me as usize].load(Ordering::SeqCst);
        if !declines {
            thread::park();
        }
        let woken = world.sleepers.fetch_and(!bit, Ordering::SeqCst) & bit == 0;
        if woken {
            searching = true;
        } else if declines {
            // It saw work, or must leave: it counts again as searching, so that leaving
            // from here passes the wake on.
            world.searching.fetch_add(1, Ordering::SeqCst);
            searching = true;
        }
    }
    if searching {
        world.stop_searching(Why::Leaving);
    }
}

/// Runs the model: one task posted while participant `leaving` is asked to leave; the other
/// must take it.
fn run(leaving: u32) {
    let world = Arc::new(World {
        queue: AtomicU32::new(0),
        searching: AtomicU32::new(0),
        sleepers: AtomicU32::new(0),
        taken: AtomicU32::new(0),
        leave: [AtomicBool::new(false), AtomicBool::new(false)],
        threads: loom::sync::Mutex::new([None, None]),
        main: thread::current(),
    });
    let handles: Vec<_> = [WORKER, ATTACHED]
        .into_iter()
        .map(|me| {
            let world = Arc::clone(&world);
            thread::spawn(move || {
                if let Ok(mut threads) = world.threads.lock()
                    && let Some(place) = threads.get_mut(me as usize)
                {
                    *place = Some(thread::current());
                }
                participant(&world, me);
            })
        })
        .collect();
    world.post();
    world.leave[leaving as usize].store(true, Ordering::SeqCst);
    world.unpark(leaving);
    // The task is taken by the one that stays — or every thread is parked, which the
    // checker reports.
    while world.taken.load(Ordering::SeqCst) == 0 {
        thread::park();
    }
    let staying = 1 - leaving;
    world.leave[staying as usize].store(true, Ordering::SeqCst);
    world.unpark(staying);
    for handle in handles {
        assert!(handle.join().is_ok());
    }
}

/// How deep the checker explores; deeper: `LOOM_MAX_PREEMPTIONS=3 cargo test --release -p
/// t3dd_tasks wake_protocol`.
const PREEMPTION_BOUND: usize = 2;

fn checker() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    if model.preemption_bound.is_none() {
        model.preemption_bound = Some(PREEMPTION_BOUND);
    }
    model
}

/// The attached participant's task ends as a task is posted: the worker takes it.
#[test]
fn wake_protocol_loses_no_task_when_the_attached_leaves() {
    checker().check(|| run(ATTACHED));
}

/// The worker is asked to leave as a task is posted: the attached participant takes it.
#[test]
fn wake_protocol_loses_no_task_when_the_worker_leaves() {
    checker().check(|| run(WORKER));
}
