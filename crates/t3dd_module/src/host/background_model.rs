//! The model of the shelf of the works of the background, explored by the model checker (`loom`):
//! it calls the engine's own protocol (`Shelf` of `background.rs`) over the checker's atomics,
//! locks and queues; what a fault does instead is a reconstruction, written here and named so,
//! kept to show the checker finds it (`docs/design/core.md` amendment 86 point 13).
//!
//! The games: an end pushed against the publication of the state on (B1: no end waits without
//! its service); a cancel against the end of the work (B2: a ticket cancelled never gives
//! `Finished`); the end of a life against a post (B3: no case kept by a life that ended past its
//! step: the work posted is cancelled, by the walk or by the post itself); a post that holds the
//! lock of its case against the take of node S3 (B4: node S3 never waits; the end is handed at
//! the next lot, once, never lost nor doubled).

use std::collections::VecDeque;
use std::num::NonZeroUsize;

use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::sync::{Arc, Mutex};
use loom::thread;
use t3dd_base::Nanos;
use t3dd_command::JobPriority;
use t3dd_tasks::JobTraits;

use super::{
    BackgroundContext, BackgroundEnd, BackgroundStep, BackgroundTicket, BackgroundWork, Ended,
    KitFlag, KitLock, KitQueue, KitWord, ModuleLook, Shelf, ShelfKit, TakenEnd,
};

/// The atomics, locks and queues of the model checker.
struct Explored;

impl KitFlag for AtomicBool {
    fn new(value: bool) -> Self {
        Self::new(value)
    }

    fn load(&self, order: Ordering) -> bool {
        Self::load(self, order)
    }

    fn store(&self, value: bool, order: Ordering) {
        Self::store(self, value, order);
    }
}

impl KitWord for AtomicU64 {
    fn new(value: u64) -> Self {
        Self::new(value)
    }

    fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
        Self::fetch_add(self, value, order)
    }

    fn compare_exchange(&self, current: u64, new: u64, order: Ordering) -> Result<u64, u64> {
        Self::compare_exchange(self, current, new, order, Ordering::Relaxed)
    }
}

impl<T: Send> KitLock<T> for Mutex<T> {
    fn new(value: T) -> Self {
        Self::new(value)
    }

    fn with<R>(&self, with: impl FnOnce(&mut T) -> R) -> R {
        match self.lock() {
            Ok(mut held) => with(&mut held),
            Err(poisoned) => with(&mut poisoned.into_inner()),
        }
    }

    fn try_with<R>(&self, with: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.try_lock().ok().map(|mut held| with(&mut held))
    }
}

/// A queue of the shelf under a lock of the checker, which gives one total order to its pushes
/// and pops.
struct LockedQueue<T> {
    values: Mutex<VecDeque<T>>,
    capacity: usize,
}

impl<T: Send> KitQueue<T> for LockedQueue<T> {
    fn with_capacity(capacity: NonZeroUsize) -> Self {
        Self {
            values: Mutex::new(VecDeque::with_capacity(capacity.get())),
            capacity: capacity.get(),
        }
    }

    fn push(&self, value: T) -> Result<(), T> {
        let Ok(mut values) = self.values.lock() else {
            return Err(value);
        };
        if values.len() == self.capacity {
            return Err(value);
        }
        values.push_back(value);
        Ok(())
    }

    fn pop(&self) -> Option<T> {
        self.values.lock().ok()?.pop_front()
    }

    fn len(&self) -> usize {
        self.values.lock().map_or(0, |values| values.len())
    }
}

impl ShelfKit for Explored {
    type Flag = AtomicBool;
    type Word = AtomicU64;
    type Lock<T: Send> = Mutex<T>;
    type Queue<T: Send> = LockedQueue<T>;
    type Job = u32;

    fn fence(order: Ordering) {
        loom::sync::atomic::fence(order);
    }
}

/// What a fault of the model does instead of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    /// None: the engine's code.
    None,
    /// BF1: the publication of the state on does not look at the ends.
    OnWithoutLook,
    /// BF2: node S3 hands the end as the work pushed it, the cancel its case read left out.
    CancelNotRead,
    /// BF3: the post does not read the life again once its handle is written.
    LifeNotReadAgain,
    /// BF4: node S3, finding the lock of the case held, drops the end.
    EndDroppedOnHeldLock,
}

/// The module of a game: its state on, its living life, its flag of service.
struct Module {
    on: AtomicBool,
    alive: AtomicU32,
    service: AtomicBool,
}

impl Module {
    /// A module whose living life is 1, `on` or not.
    fn new(on: bool) -> Self {
        Self {
            on: AtomicBool::new(on),
            alive: AtomicU32::new(1),
            service: AtomicBool::new(false),
        }
    }

    /// Whether the life 1 lives.
    fn lives(&self) -> bool {
        self.alive.load(Ordering::SeqCst) == 1
    }
}

impl ModuleLook for Module {
    fn runs(&self, instance: u32) -> bool {
        self.alive.load(Ordering::SeqCst) == instance && self.on.load(Ordering::SeqCst)
    }

    fn ask_service(&self, instance: u32) {
        if self.alive.load(Ordering::SeqCst) == instance {
            self.service.store(true, Ordering::SeqCst);
        }
    }
}

/// A work of the games: never stepped by the checker.
struct Piece;

impl BackgroundWork for Piece {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        BackgroundStep::Done
    }
}

/// Fixed (model): the traits of a work of the games.
const TRAITS: JobTraits = JobTraits {
    priority: JobPriority::Normal,
    blocking: false,
    indivisible: true,
};

/// Fixed (model): the job the scheduler of the games gives every post.
const JOB: u32 = 7;

/// A shelf of `cases` cases.
fn shelf(cases: usize) -> Shelf<Explored> {
    Shelf::new(NonZeroUsize::new(cases).unwrap_or(NonZeroUsize::MIN))
}

/// The end of the work of `ticket`, of the life 1, finished or cancelled as `cancelled` says.
fn end_of(ticket: BackgroundTicket, cancelled: bool) -> Ended {
    let work: Box<dyn BackgroundWork> = Box::new(Piece);
    Ended {
        case: ticket.case,
        sequence: ticket.sequence,
        instance: 1,
        end: Some(if cancelled {
            BackgroundEnd::Cancelled(work)
        } else {
            BackgroundEnd::Finished(work)
        }),
    }
}

/// Posts on `shelf` for the life 1 of `module`, the scheduler of the game taking the job: the
/// ticket, or `None` when the post was refused.
fn post(
    shelf: &Shelf<Explored>,
    module: &Module,
    fault: Fault,
    cancelled: &AtomicU32,
) -> Option<BackgroundTicket> {
    let ticket = shelf.reserve()?;
    let lives = || fault == Fault::LifeNotReadAgain || module.lives();
    let cancel = |job: u32| {
        cancelled.store(job, Ordering::SeqCst);
    };
    shelf
        .post(
            ticket,
            (1, "piece", TRAITS, Nanos(0)),
            || {
                // The checker sees no switch at the release of a lock: the post yields with its
                // case held, so that a walk of the cases may find it held.
                thread::yield_now();
                Ok::<u32, ()>(JOB)
            },
            (lives, cancel),
            module,
        )
        .ok()
        .map(|()| ticket)
}

/// The checker, at its default bound of switches or the one `LOOM_MAX_PREEMPTIONS` asks.
fn checker() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(model.preemption_bound.unwrap_or(PREEMPTIONS));
    model
}

/// Fixed (model): the switches of the checker each game is explored at.
const PREEMPTIONS: usize = 2;

/// B1: a work pushes its end while its module is published on: once both are done, the service
/// of the module is up whenever an end waits.
fn an_end_crosses_the_state_on(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(false));
        let shelf = Arc::new(shelf(1));
        let Some(ticket) = shelf.reserve() else {
            panic!("a shelf of one case gives a ticket");
        };
        let pusher = {
            let (module, shelf) = (Arc::clone(&module), Arc::clone(&shelf));
            thread::spawn(move || shelf.push_end(end_of(ticket, false), &*module))
        };
        module.on.store(true, Ordering::Release);
        if fault != Fault::OnWithoutLook && shelf.ends_wait() {
            module.service.store(true, Ordering::SeqCst);
        }
        let _ = pusher.join();
        assert!(
            module.service.load(Ordering::SeqCst),
            "no end waits without its service"
        );
    });
}

/// B2: a cancel of the ticket crosses the end of its work: when the cancel answers that the
/// ticket was held, node S3 hands `Cancelled`.
fn a_cancel_crosses_the_done(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let cancelled_job = AtomicU32::new(0);
        let Some(ticket) = post(&shelf, &module, Fault::None, &cancelled_job) else {
            panic!("the post of the game is taken");
        };
        let canceller = {
            let shelf = Arc::clone(&shelf);
            thread::spawn(move || shelf.cancel(ticket, 1).is_some())
        };
        // The work ends: it reads the flag of its case as the job does at `Done`, then pushes
        // its end.
        let flagged = shelf
            .case(ticket.case)
            .is_some_and(|case| case.cancelled.load(Ordering::Acquire));
        shelf.push_end(end_of(ticket, flagged), &*module);
        let told = canceller.join().unwrap_or(false);
        let end = if fault == Fault::CancelNotRead {
            // Reconstruction: the end as the work pushed it, its case given back without a
            // look at its flag.
            shelf.ended.pop().and_then(|ended| ended.end)
        } else {
            match shelf.take_end(1) {
                TakenEnd::Handed(done) => Some(done.end),
                TakenEnd::Empty | TakenEnd::Retry | TakenEnd::Dropped(_) => None,
            }
        };
        if told {
            assert!(
                matches!(end, Some(BackgroundEnd::Cancelled(_))),
                "a ticket cancelled never gives Finished"
            );
        }
    });
}

/// B3: the life ends while a post runs: once both are done, the job posted is cancelled — by
/// the walk of the end of the life, or by the post that read the life again.
fn the_end_of_a_life_crosses_a_post(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let cancelled = Arc::new(AtomicU32::new(0));
        let ender = {
            let (module, shelf, cancelled) =
                (Arc::clone(&module), Arc::clone(&shelf), Arc::clone(&cancelled));
            thread::spawn(move || {
                module.alive.store(0, Ordering::SeqCst);
                loom::sync::atomic::fence(Ordering::SeqCst);
                shelf.end_life(
                    1,
                    |job| cancelled.store(job, Ordering::SeqCst),
                    drop,
                );
            })
        };
        // The post reads the life first: a life ended already posts nothing.
        let posted = module.lives() && post(&shelf, &module, fault, &cancelled).is_some();
        let _ = ender.join();
        let held = shelf.counts().0 > 0;
        if posted || held {
            assert_eq!(
                cancelled.load(Ordering::SeqCst),
                JOB,
                "a case is never kept by a life that ended"
            );
        }
    });
}

/// B4: a work ends before its post wrote its handle, the take of node S3 crossing the post: node
/// S3 never waits; the end is handed once, at that take or at the next one.
fn a_post_holds_its_case_against_the_take(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let handed = Arc::new(AtomicU32::new(0));
        let take = {
            let (shelf, handed) = (Arc::clone(&shelf), Arc::clone(&handed));
            move || match shelf.take_end(1) {
                TakenEnd::Handed(_) => {
                    handed.fetch_add(1, Ordering::SeqCst);
                }
                TakenEnd::Retry if fault == Fault::EndDroppedOnHeldLock => {
                    // Reconstruction: the end put back by the engine is dropped instead.
                    drop(shelf.ended.pop());
                }
                TakenEnd::Retry | TakenEnd::Empty | TakenEnd::Dropped(_) => {}
            }
        };
        let Some(ticket) = shelf.reserve() else {
            panic!("a shelf of one case gives a ticket");
        };
        let mut s3 = None;
        let posted = shelf.post(
            ticket,
            (1, "piece", TRAITS, Nanos(0)),
            || {
                // The job ends at once, on another thread, before the post writes its handle;
                // node S3 takes the end while the post goes on.
                shelf.push_end(end_of(ticket, false), &*module);
                s3 = Some(thread::spawn(take.clone()));
                // The checker sees no switch at the release of a lock: the post yields here,
                // its case held, so that the take may cross it.
                thread::yield_now();
                Ok::<u32, ()>(JOB)
            },
            (|| module.lives(), drop),
            &*module,
        );
        assert!(posted.is_ok(), "the post of the game is taken");
        if let Some(s3) = s3 {
            let _ = s3.join();
        }
        // The next lot.
        take();
        assert_eq!(
            handed.load(Ordering::SeqCst),
            1,
            "an end is handed once, never lost nor doubled"
        );
    });
}

#[test]
fn b1_an_end_crosses_the_state_on() {
    an_end_crosses_the_state_on(Fault::None);
}

#[test]
fn b2_a_cancel_crosses_the_done() {
    a_cancel_crosses_the_done(Fault::None);
}

#[test]
fn b3_the_end_of_a_life_crosses_a_post() {
    the_end_of_a_life_crosses_a_post(Fault::None);
}

#[test]
fn b4_a_post_holds_its_case_against_the_take() {
    a_post_holds_its_case_against_the_take(Fault::None);
}

#[test]
#[should_panic(expected = "no end waits without its service")]
fn a_state_on_without_its_look_is_found() {
    an_end_crosses_the_state_on(Fault::OnWithoutLook);
}

#[test]
#[should_panic(expected = "a ticket cancelled never gives Finished")]
fn a_cancel_not_read_at_the_take_is_found() {
    a_cancel_crosses_the_done(Fault::CancelNotRead);
}

#[test]
#[should_panic(expected = "a case is never kept by a life that ended")]
fn a_post_that_does_not_read_its_life_again_is_found() {
    the_end_of_a_life_crosses_a_post(Fault::LifeNotReadAgain);
}

#[test]
#[should_panic(expected = "an end is handed once, never lost nor doubled")]
fn an_end_dropped_on_a_held_lock_is_found() {
    a_post_holds_its_case_against_the_take(Fault::EndDroppedOnHeldLock);
}
