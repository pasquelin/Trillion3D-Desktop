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
//! the next lot, once, never lost nor doubled); a work that falls during its post (B5: the post
//! pushes its end once when the scheduler took it, gives its case back when it refused it, never
//! both nor neither); the close of the host against an end pushed (B6: no end stays on the board);
//! the drain of the end of a life against an end pushed (B7: every end is dropped once, its case
//! given back, at the drain or at the first pass of the next life); a list that holds a case
//! against the end of a life (B8: the work of the case is cancelled all the same); a cancel at
//! rest against the first step of the work (B9, `docs/design/core.md` amendment 100 point 5: one
//! of the two wins the gate of the case, never both); a cancel at rest against a job that falls
//! without its end, during its post or out of it (B10, amendment 100 point 1: a cancel at rest that
//! answers true always ends `Cancelled` with the work). B1 calls the look of `BoardEntry::publish`
//! itself (`look_at_ends_on`).

use std::collections::VecDeque;
use std::num::NonZeroUsize;

use loom::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use loom::sync::{Arc, Mutex};
use loom::thread;
use t3dd_base::Nanos;
use t3dd_command::JobPriority;
use t3dd_tasks::JobTraits;

use super::{
    BackgroundContext, BackgroundEnd, BackgroundStep, BackgroundTicket, BackgroundWork, Ended,
    Fall, GATE_OPEN, GATE_PASSED, KitFlag, KitGate, KitLock, KitQueue, KitWord, ModuleLook, Shelf,
    ShelfKit, TakenEnd, look_at_ends_on,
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

    fn load(&self, order: Ordering) -> u64 {
        Self::load(self, order)
    }

    fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
        Self::fetch_add(self, value, order)
    }

    fn compare_exchange(&self, current: u64, new: u64, order: Ordering) -> Result<u64, u64> {
        Self::compare_exchange(self, current, new, order, Ordering::Relaxed)
    }
}

impl KitGate for AtomicU8 {
    fn new(value: u8) -> Self {
        Self::new(value)
    }

    fn store(&self, value: u8, order: Ordering) {
        Self::store(self, value, order);
    }

    fn compare_exchange(&self, current: u8, new: u8, order: Ordering) -> Result<u8, u8> {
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
    type Gate = AtomicU8;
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
    /// BF5: a work that fell during its post, its mark written, pushes its end as well.
    FallPushedTwice,
    /// BF6: the pusher of an end does not read the close of the host.
    CloseNotRead,
    /// BF7: the walk of the end of a life passes a case a list holds, never tried again.
    HeldCasePassed,
    /// BF8: the first step reads the gate of its case, then writes it passed, instead of one
    /// compare-and-exchange.
    GateReadNotExchanged,
    /// BF9: a job that falls reads the flag of its case before it passes the gate, then passes
    /// it at its push, its answer left out.
    FallBeforeGate,
}

/// The module of a game: its state on, its living life, its flag of ends.
struct Module {
    on: AtomicBool,
    alive: AtomicU32,
    ends: AtomicBool,
}

impl Module {
    /// A module whose living life is 1, `on` or not.
    fn new(on: bool) -> Self {
        Self {
            on: AtomicBool::new(on),
            alive: AtomicU32::new(1),
            ends: AtomicBool::new(false),
        }
    }

    /// Whether the life 1 lives.
    fn lives(&self) -> bool {
        self.alive.load(Ordering::SeqCst) == 1
    }
}

impl ModuleLook for Module {
    fn running_life(&self) -> Option<u32> {
        let life = self.alive.load(Ordering::SeqCst);
        (life != 0 && self.on.load(Ordering::SeqCst)).then_some(life)
    }

    fn ask_ends(&self, instance: u32) {
        if self.alive.load(Ordering::SeqCst) == instance {
            self.ends.store(true, Ordering::SeqCst);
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
    preparation: false,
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
            (|| false, drop),
        )
        .ok()
        .map(|()| ticket)
}

/// What the thread `handle` gave back once it ended; its panic carried on in the game, never
/// taken for an answer.
fn joined<T>(handle: thread::JoinHandle<T>) -> T {
    match handle.join() {
        Ok(value) => value,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// The checker, at its default bound of switches or the one `LOOM_MAX_PREEMPTIONS` asks.
fn checker() -> loom::model::Builder {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(model.preemption_bound.unwrap_or(PREEMPTIONS));
    model
}

/// Fixed (model): the switches of the checker each game is explored at.
const PREEMPTIONS: usize = 2;

/// B1: a work pushes its end while its module is published on — the state written, then the
/// look of `BoardEntry::publish` (`look_at_ends_on`) —: once both are done, the flag of the ends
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
        if fault != Fault::OnWithoutLook {
            look_at_ends_on(
                || Some(&*shelf),
                || module.ends.store(true, Ordering::Release),
            );
        }
        let _ = pusher.join();
        assert!(
            module.ends.load(Ordering::SeqCst),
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
        let flagged = shelf.case_of(ticket.case).cancelled.load(Ordering::Acquire);
        shelf.push_end(end_of(ticket, flagged), &*module);
        let told = joined(canceller);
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

/// B3: the life ends while a post runs — the window where the walk finds the case free, or its
/// word `posting` at 0, then a post takes the lock — : once both are done and the next pass has
/// tried again what the walk left, the job posted is cancelled — by the walk, or by the post that
/// read the life again. The walk never waits.
fn the_end_of_a_life_crosses_a_post(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let cancelled = Arc::new(AtomicU32::new(0));
        let ender = {
            let (module, shelf, cancelled) = (
                Arc::clone(&module),
                Arc::clone(&shelf),
                Arc::clone(&cancelled),
            );
            thread::spawn(move || {
                module.alive.store(0, Ordering::SeqCst);
                loom::sync::atomic::fence(Ordering::SeqCst);
                shelf.end_lives(0, |job| cancelled.store(job, Ordering::SeqCst), drop)
            })
        };
        // The post reads the life first: a life ended already posts nothing.
        let posted = module.lives() && post(&shelf, &module, fault, &cancelled).is_some();
        let left = joined(ender);
        if left {
            // The next pass.
            shelf.end_lives(0, |job| cancelled.store(job, Ordering::SeqCst), drop);
        }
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
            (|| false, drop),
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

/// B5: a work falls during its post, on another thread, its job taken by the scheduler (`ok`) or
/// refused: taken, one end is pushed, by the post or by the work; refused, no end, its case free.
fn a_work_falls_during_its_post(ok: bool, fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        // Two cases: room for an end pushed twice, which the game must see.
        let shelf = Arc::new(shelf(2));
        let Some(ticket) = shelf.reserve() else {
            panic!("a shelf of one case gives a ticket");
        };
        let mut fall = None;
        let posted = shelf.post(
            ticket,
            (1, "piece", TRAITS, Nanos(0)),
            || {
                // The job falls as `BackgroundJob::drop` does: its mark in the post, or its end
                // pushed once the post is over. Taken, on another thread, at any moment; refused,
                // inside the scheduler's call, before it answers.
                let falls = {
                    let (shelf, module) = (Arc::clone(&shelf), Arc::clone(&module));
                    move || {
                        let marked = shelf.fell_in_post(ticket);
                        if !marked || fault == Fault::FallPushedTwice {
                            let end = Ended {
                                case: ticket.case,
                                sequence: ticket.sequence,
                                instance: 1,
                                end: Some(BackgroundEnd::Interrupted),
                            };
                            shelf.push_end(end, &*module);
                        }
                    }
                };
                if ok {
                    fall = Some(thread::spawn(falls));
                    thread::yield_now();
                    Ok::<u32, ()>(JOB)
                } else {
                    falls();
                    Err(())
                }
            },
            (|| module.lives(), drop),
            &*module,
            (|| false, drop),
        );
        if let Some(fall) = fall {
            let _ = fall.join();
        }
        let (taken, ended) = shelf.counts();
        if posted.is_ok() {
            assert_eq!(ended, 1, "an end is pushed once for a work that fell");
        } else {
            assert_eq!((taken, ended), (0, 0), "a post refused gives its case back");
        }
    });
}

/// B6: the host closes while a work pushes its end: once both are done, no end stays on the
/// board.
fn the_close_crosses_an_end_pushed(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let closed = Arc::new(AtomicBool::new(false));
        let Some(ticket) = shelf.reserve() else {
            panic!("a shelf of one case gives a ticket");
        };
        let pusher = {
            let (module, shelf, closed) =
                (Arc::clone(&module), Arc::clone(&shelf), Arc::clone(&closed));
            thread::spawn(move || {
                shelf.push_end_unless_closed(
                    end_of(ticket, false),
                    &*module,
                    || fault != Fault::CloseNotRead && closed.load(Ordering::SeqCst),
                    drop,
                );
            })
        };
        closed.store(true, Ordering::SeqCst);
        shelf.drop_ends_after_close(drop);
        let _ = pusher.join();
        assert_eq!(
            shelf.counts().1,
            0,
            "no end stays on a board whose host is gone"
        );
    });
}

/// B7: the life ends while a work of it pushes its end: the end is dropped once — by the drain,
/// or by the first pass of the next life — and its case comes back.
fn the_drain_crosses_an_end_pushed() {
    checker().check(|| {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let dropped = Arc::new(AtomicU32::new(0));
        let Some(ticket) = shelf.reserve() else {
            panic!("a shelf of one case gives a ticket");
        };
        let pusher = {
            let (module, shelf) = (Arc::clone(&module), Arc::clone(&shelf));
            thread::spawn(move || shelf.push_end(end_of(ticket, false), &*module))
        };
        module.alive.store(0, Ordering::SeqCst);
        loom::sync::atomic::fence(Ordering::SeqCst);
        let left = shelf.end_lives(0, drop, |_| {
            dropped.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!left, "nothing holds a case here");
        let _ = pusher.join();
        // The next life runs: its first pass gives back what the drain did not see.
        module.alive.store(2, Ordering::SeqCst);
        if let TakenEnd::Dropped(_) = shelf.take_end(2) {
            dropped.fetch_add(1, Ordering::SeqCst);
        }
        assert_eq!(dropped.load(Ordering::SeqCst), 1, "an end is dropped once");
        assert_eq!(shelf.counts(), (0, 0), "its case comes back");
    });
}

/// B8: a list or a cancel holds the case of a work of the life while the life ends: the walk,
/// which never
/// waits, leaves the case to the next pass, which cancels the work.
fn a_list_crosses_the_end_of_a_life(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let cancelled = AtomicU32::new(0);
        if post(&shelf, &module, Fault::None, &cancelled).is_none() {
            panic!("the post of the game is taken");
        }
        let lister = {
            let shelf = Arc::clone(&shelf);
            thread::spawn(move || {
                // The copy of a list, its case held, the checker free to switch meanwhile.
                shelf.case_of(0).held.with(|_| thread::yield_now());
            })
        };
        module.alive.store(0, Ordering::SeqCst);
        loom::sync::atomic::fence(Ordering::SeqCst);
        if fault == Fault::HeldCasePassed {
            // Reconstruction: the walk of the first writing, which passed a case held.
            let job = shelf
                .case_of(0)
                .held
                .try_with(|held| held.map(|work| work.job));
            if let Some(Some(job)) = job {
                cancelled.store(job, Ordering::SeqCst);
            }
            let _ = lister.join();
        } else {
            let left = shelf.end_lives(0, |job| cancelled.store(job, Ordering::SeqCst), drop);
            let _ = lister.join();
            if left {
                // The next pass.
                shelf.end_lives(0, |job| cancelled.store(job, Ordering::SeqCst), drop);
            }
        }
        assert_eq!(
            cancelled.load(Ordering::SeqCst),
            JOB,
            "a list never keeps the end of a life from its work"
        );
    });
}

/// B9: a cancel at rest crosses the first step of the work: the cancel answers true only when
/// the work is never stepped — one of the two wins the gate, never both.
fn a_cancel_at_rest_crosses_the_first_step(fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let cancelled_job = AtomicU32::new(0);
        let Some(ticket) = post(&shelf, &module, Fault::None, &cancelled_job) else {
            panic!("the post of the game is taken");
        };
        let canceller = {
            let shelf = Arc::clone(&shelf);
            thread::spawn(move || shelf.cancel_idle(ticket, 1).is_some())
        };
        let stepped = if fault == Fault::GateReadNotExchanged {
            // Reconstruction: the gate read, then written.
            let gate = &shelf.case_of(ticket.case).gate;
            let open = gate.load(Ordering::Acquire) == GATE_OPEN;
            if open {
                gate.store(GATE_PASSED, Ordering::Release);
            }
            open
        } else {
            shelf.pass_gate(ticket)
        };
        let told = joined(canceller);
        assert!(
            told != stepped,
            "a cancel at rest and a first step never both win the gate"
        );
    });
}

/// B10: a job falls without its end — during its post on another thread when `in_post`, after it
/// otherwise —, as `BackgroundJob::drop` does, while a cancel at rest comes once the post is over:
/// when the cancel answers true, node S3 hands `Cancelled` with the work.
fn a_cancel_at_rest_crosses_a_fall(in_post: bool, fault: Fault) {
    checker().check(move || {
        let module = Arc::new(Module::new(true));
        let shelf = Arc::new(shelf(1));
        let Some(ticket) = shelf.reserve() else {
            panic!("a shelf of one case gives a ticket");
        };
        let falls = {
            let (shelf, module) = (Arc::clone(&shelf), Arc::clone(&module));
            move || {
                let fall = if fault == Fault::FallBeforeGate {
                    // Reconstruction: the post asked and the flag read, the gate not passed.
                    if shelf.fell_in_post(ticket) {
                        Fall::InPost
                    } else {
                        let cancelled =
                            shelf.case_of(ticket.case).cancelled.load(Ordering::Acquire);
                        Fall::Out { cancelled }
                    }
                } else {
                    shelf.fall(ticket, false)
                };
                let Fall::Out { cancelled } = fall else {
                    return;
                };
                if fault == Fault::FallBeforeGate {
                    let _ = shelf.pass_gate(ticket);
                }
                let work: Box<dyn BackgroundWork> = Box::new(Piece);
                let end = Ended {
                    case: ticket.case,
                    sequence: ticket.sequence,
                    instance: 1,
                    end: Some(if cancelled {
                        BackgroundEnd::Cancelled(work)
                    } else {
                        BackgroundEnd::Interrupted
                    }),
                };
                shelf.push_end(end, &*module);
            }
        };
        let mut fall = None;
        let mut falls = Some(falls);
        let posted = shelf.post(
            ticket,
            (1, "piece", TRAITS, Nanos(0)),
            || {
                if in_post {
                    fall = falls.take().map(thread::spawn);
                }
                thread::yield_now();
                Ok::<u32, ()>(JOB)
            },
            (|| module.lives(), drop),
            &*module,
            (|| false, drop),
        );
        assert!(posted.is_ok(), "the post of the game is taken");
        let canceller = {
            let shelf = Arc::clone(&shelf);
            thread::spawn(move || shelf.cancel_idle(ticket, 1).is_some())
        };
        if let Some(falls) = falls.take() {
            falls();
        }
        if let Some(fall) = fall {
            joined(fall);
        }
        let told = joined(canceller);
        let end = match shelf.take_end(1) {
            TakenEnd::Handed(done) => Some(done.end),
            TakenEnd::Empty | TakenEnd::Retry | TakenEnd::Dropped(_) => None,
        };
        if told {
            assert!(
                matches!(end, Some(BackgroundEnd::Cancelled(_))),
                "a cancel at rest that answers true ends Cancelled with the work"
            );
        }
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
fn b5_a_work_falls_during_its_post() {
    a_work_falls_during_its_post(true, Fault::None);
    a_work_falls_during_its_post(false, Fault::None);
}

#[test]
fn b6_the_close_crosses_an_end_pushed() {
    the_close_crosses_an_end_pushed(Fault::None);
}

#[test]
fn b7_the_drain_crosses_an_end_pushed() {
    the_drain_crosses_an_end_pushed();
}

#[test]
fn b8_a_list_crosses_the_end_of_a_life() {
    a_list_crosses_the_end_of_a_life(Fault::None);
}

#[test]
fn b9_a_cancel_at_rest_crosses_the_first_step() {
    a_cancel_at_rest_crosses_the_first_step(Fault::None);
}

#[test]
fn b10_a_cancel_at_rest_crosses_a_fall() {
    a_cancel_at_rest_crosses_a_fall(true, Fault::None);
    a_cancel_at_rest_crosses_a_fall(false, Fault::None);
}

#[test]
#[should_panic(expected = "a cancel at rest that answers true ends Cancelled with the work")]
fn a_fall_in_its_post_before_its_gate_is_found() {
    a_cancel_at_rest_crosses_a_fall(true, Fault::FallBeforeGate);
}

#[test]
#[should_panic(expected = "a cancel at rest that answers true ends Cancelled with the work")]
fn a_fall_out_of_its_post_before_its_gate_is_found() {
    a_cancel_at_rest_crosses_a_fall(false, Fault::FallBeforeGate);
}

#[test]
#[should_panic(expected = "a cancel at rest and a first step never both win the gate")]
fn a_gate_read_instead_of_exchanged_is_found() {
    a_cancel_at_rest_crosses_the_first_step(Fault::GateReadNotExchanged);
}

#[test]
#[should_panic(expected = "an end is pushed once for a work that fell")]
fn a_fall_that_pushes_twice_is_found() {
    a_work_falls_during_its_post(true, Fault::FallPushedTwice);
}

#[test]
#[should_panic(expected = "no end stays on a board whose host is gone")]
fn a_close_not_read_by_the_pusher_is_found() {
    the_close_crosses_an_end_pushed(Fault::CloseNotRead);
}

#[test]
#[should_panic(expected = "a list never keeps the end of a life from its work")]
fn a_case_held_by_a_list_passed_is_found() {
    a_list_crosses_the_end_of_a_life(Fault::HeldCasePassed);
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
