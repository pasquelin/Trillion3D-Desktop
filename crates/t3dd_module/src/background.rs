//! A work of the background a module posts in a box, and takes back at its service point
//! (`docs/design/core.md` amendment 86): a calculation that owns its data — the compilation of a
//! shape of the graph of the images, the building of a batch of meshes —, played by the scheduler
//! off every image and off the service lot, whose end asks the service of its module again.
//!
//! The module posts it through its opener (`ModuleOpener::spawn_background`), anywhere out of a
//! step: at its service point, on one of its threads. The work receives what it was given and the
//! little of its task it may use (`BackgroundContext`), nothing of the module: not the world, not
//! its settings, not its state. At its end the work is pushed on the shelf of its module, made once
//! at its first post, and the service of the module is asked — at rest too: nobody asks a work
//! whether it ended. Node S3 hands each end to the module (`RunningModule::background_done`)
//! before its `serve`, the work itself being the result: the module takes it back in its own type
//! by a comparison of the identity of its type, without a second box and without a copy:
//!
//! ```
//! use t3dd_module::{BackgroundContext, BackgroundEnd, BackgroundStep, BackgroundWork};
//!
//! struct Sum {
//!     values: Vec<u64>,
//!     total: u64,
//! }
//!
//! impl BackgroundWork for Sum {
//!     fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
//!         self.total = self.values.iter().sum();
//!         BackgroundStep::Done
//!     }
//! }
//!
//! fn total_of(end: BackgroundEnd) -> Option<u64> {
//!     let BackgroundEnd::Finished(work) = end else {
//!         return None;
//!     };
//!     let work: Box<dyn core::any::Any> = work;
//!     work.downcast::<Sum>().ok().map(|sum| sum.total)
//! }
//! ```
//!
//! A work opens nothing (G1): it must be `Sync`, and neither the opener nor the outbox of a module
//! is — a work played between two runs by a frame worker could otherwise open a lane, which
//! allocates, or a thread. The compiler refuses a work that holds either
//! (`a_work_cannot_hold_the_opener`, `a_work_cannot_hold_the_outbox`):
//!
//! ```compile_fail,E0277
//! // A work that holds the opener of its module.
//! struct Holds {
//!     opener: t3dd_module::ModuleOpener,
//! }
//!
//! impl t3dd_module::BackgroundWork for Holds {
//!     fn step(
//!         &mut self,
//!         _ctx: &t3dd_module::BackgroundContext<'_>,
//!     ) -> t3dd_module::BackgroundStep {
//!         t3dd_module::BackgroundStep::Done
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0277
//! // A work that holds the outbox of the facts of its module.
//! struct Holds {
//!     outbox: t3dd_module::FactOutbox,
//! }
//!
//! impl t3dd_module::BackgroundWork for Holds {
//!     fn step(
//!         &mut self,
//!         _ctx: &t3dd_module::BackgroundContext<'_>,
//!     ) -> t3dd_module::BackgroundStep {
//!         t3dd_module::BackgroundStep::Done
//!     }
//! }
//! ```
//!
//! A shelf: `module.background_per_module` cases, a queue of the free cases and a queue of the
//! ends, of that capacity both, made at the first post of the module and never again. A case is
//! taken by the post and given back by the host alone, at node S3, once it took the end of the
//! case — but for a post the scheduler refused, whose work fell before it held a ticket: the post
//! gives its case back itself, and no end is owed. The posted and the ended not yet given back
//! never pass the capacity: the queue of the ends is never full. The lock of a case is never
//! waited for by node S3, which tries it (`try_lock`): held by a post — an end can come before the
//! post wrote the handle of its job —, the end goes back to its queue, the flag of service of the
//! module stays up, and the next lot takes it.

use core::any::Any;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex};

use t3dd_alloc::TaskScratch;
use t3dd_base::Nanos;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_collections::BoundedQueue;
use t3dd_command::JobStep;
use t3dd_tasks::{JobHandle, JobTraits, SteppedJob, TaskContext};

use crate::host::{BoardEntry, ModuleBoard};

/// The names of the settings this crate cites under their declaration by the facade, which checks
/// each against it (`t3dd_base::named_below!`).
pub mod names {
    /// `module.background_per_module`.
    pub const BACKGROUND_PER_MODULE: &str = "module.background_per_module";
}

/// A work of the background of a module (`docs/design/core.md` amendment 86): each step does a
/// piece and answers `Continue` or `Done`; a work that gives way reads `should_yield` often and
/// resumes from a cursor in its own data at the next step; a work declared indivisible
/// (`JobTraits::indivisible`) does everything in one step. It owns what it reads and writes — a
/// copy, or a value frozen and shared to read by an `Arc` —, never the running state of its
/// module behind a lock. It is `Sync`, so it never holds the opener nor the outbox of its module:
/// what it gives back goes through its end alone, which the module takes back in
/// `RunningModule::background_done`.
pub trait BackgroundWork: Any + Send + Sync {
    /// One step.
    fn step(&mut self, ctx: &BackgroundContext<'_>) -> BackgroundStep;

    /// Its name, which `module.background.list` shows.
    fn name(&self) -> &'static str {
        core::any::type_name::<Self>()
    }
}

/// What a step of a work of the background answers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BackgroundStep {
    /// It goes on at its next step.
    Continue,
    /// It ended: its end goes to its module.
    Done,
}

/// What a step of a work of the background receives, and nothing else: whether it was
/// cancelled, whether it should give its worker back, where it says how far it went, and the
/// arena of its worker.
pub struct BackgroundContext<'a> {
    task: &'a TaskContext<'a>,
    /// The flag of its case, raised by a cancel of its ticket or by the end of its life.
    cancelled: &'a AtomicBool,
    /// The entry of its module, and the life that posted it.
    entry: &'a BoardEntry,
    instance: u32,
}

impl<'a> BackgroundContext<'a> {
    /// Whether the work was cancelled — by the scheduler, by its ticket, or because the life of
    /// the module that posted it ended —: it answers `Done` soon after, its module receiving
    /// `BackgroundEnd::Cancelled` with what it holds. A few atomic loads.
    pub fn is_cancelled(&self) -> bool {
        self.task.is_cancelled()
            || self.cancelled.load(Ordering::Acquire)
            || !self.entry.lives(self.instance)
    }

    /// Whether the work should give its worker back soon: work of an image waits. An
    /// indivisible work does not read it.
    pub fn should_yield(&self) -> bool {
        self.task.should_yield()
    }

    /// Says how far the work went (`ratio`, from 0 to 1) and at which stage, as
    /// `module.background.list` shows it.
    pub fn publish_progress(&self, ratio: f32, stage: &'static str) {
        self.task.publish_progress(ratio, stage);
    }

    /// The arena of the worker, lent for the time of the step: what is allocated there cannot
    /// outlive it.
    pub fn scratch(&self) -> &TaskScratch<'a> {
        self.task.scratch()
    }
}

/// A work of the background posted: its case on the shelf of its module and its number of post.
/// Compared only.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BackgroundTicket {
    case: u32,
    sequence: u32,
}

impl BackgroundTicket {
    /// The ticket of the post `sequence` in the case `case`.
    pub(crate) const fn new(case: u32, sequence: u32) -> Self {
        Self { case, sequence }
    }

    /// Its case on the shelf of its module, as `module.background.list` shows it and
    /// `module.background.cancel` takes it.
    pub const fn case(self) -> u32 {
        self.case
    }

    /// Its number of post, as `module.background.list` shows it and `module.background.cancel`
    /// takes it.
    pub const fn sequence(self) -> u32 {
        self.sequence
    }
}

/// The end of a work of the background, as its module receives it at node S3.
#[derive(Debug)]
pub struct BackgroundDone {
    /// The ticket its post gave.
    pub ticket: BackgroundTicket,
    /// How it ended.
    pub end: BackgroundEnd,
}

/// How a work of the background ended.
pub enum BackgroundEnd {
    /// It answered `Done`, never cancelled: the work is its result.
    Finished(Box<dyn BackgroundWork>),
    /// Its ticket was cancelled — before its first step, while it ran, or after its last step
    /// but before its end was taken —, or a step of a work cancelled panicked: the work gives
    /// back what it holds, possibly half done.
    Cancelled(Box<dyn BackgroundWork>),
    /// A step panicked (written to the journal, `task.job_panicked`), or the scheduler let it go
    /// unplayed as it stopped: the work is dropped.
    Interrupted,
}

impl core::fmt::Debug for BackgroundEnd {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Finished(work) => f.debug_tuple("Finished").field(&work.name()).finish(),
            Self::Cancelled(work) => f.debug_tuple("Cancelled").field(&work.name()).finish(),
            Self::Interrupted => f.write_str("Interrupted"),
        }
    }
}

/// A flag of the shelf.
pub(crate) trait KitFlag: Send + Sync {
    /// A flag holding `value`.
    fn new(value: bool) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> bool;
    /// Stores it.
    fn store(&self, value: bool, order: Ordering);
}

/// A word of the shelf.
pub(crate) trait KitWord: Send + Sync {
    /// A word holding `value`.
    fn new(value: u64) -> Self;
    /// Loads it.
    fn load(&self, order: Ordering) -> u64;
    /// Adds `value`: the word before.
    fn fetch_add(&self, value: u64, order: Ordering) -> u64;
    /// Exchanges `current` for `new`: the word seen.
    fn compare_exchange(&self, current: u64, new: u64, order: Ordering) -> Result<u64, u64>;
}

/// The gate of a case: open, passed by the first step, or closed by a cancel at rest.
pub(crate) trait KitGate: Send + Sync {
    /// A gate holding `value`.
    fn new(value: u8) -> Self;
    /// Stores it.
    fn store(&self, value: u8, order: Ordering);
    /// Exchanges `current` for `new`: the value seen.
    fn compare_exchange(&self, current: u8, new: u8, order: Ordering) -> Result<u8, u8>;
}

/// The lock of a case.
pub(crate) trait KitLock<T>: Send + Sync {
    /// A lock holding `value`.
    fn new(value: T) -> Self;
    /// Calls `with` under the lock, waiting for it.
    fn with<R>(&self, with: impl FnOnce(&mut T) -> R) -> R;
    /// Calls `with` under the lock when it is free; `None` when it is held: never a wait.
    fn try_with<R>(&self, with: impl FnOnce(&mut T) -> R) -> Option<R>;
}

/// A queue of the shelf, bounded.
pub(crate) trait KitQueue<T>: Send + Sync {
    /// A queue of `capacity` places.
    fn with_capacity(capacity: NonZeroUsize) -> Self;
    /// Pushes `value`; gives it back when full.
    fn push(&self, value: T) -> Result<(), T>;
    /// The oldest value.
    fn pop(&self) -> Option<T>;
    /// The values it holds now.
    fn len(&self) -> usize;
}

/// What a shelf is made of: the atomics, the locks and the queues of the engine, or those of the
/// model checker (`background_model.rs`), which explores the engine's own protocol.
pub(crate) trait ShelfKit: Sized + 'static {
    /// A flag.
    type Flag: KitFlag;
    /// A word.
    type Word: KitWord;
    /// A gate.
    type Gate: KitGate;
    /// The lock of a case.
    type Lock<T: Send>: KitLock<T>;
    /// A queue.
    type Queue<T: Send>: KitQueue<T>;
    /// What names a job in the scheduler.
    type Job: Copy + Send + Sync + 'static;
    /// A barrier.
    fn fence(order: Ordering);
}

/// The atomics, locks and queues of the engine.
pub(crate) struct Hardware;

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
        with(&mut self.locked())
    }

    fn try_with<R>(&self, with: impl FnOnce(&mut T) -> R) -> Option<R> {
        // A panic under the lock left a value that stays whole: nothing panics between the writes
        // of a case.
        self.try_locked().map(|mut held| with(&mut held))
    }
}

impl<T: Send> KitQueue<T> for BoundedQueue<T> {
    fn with_capacity(capacity: NonZeroUsize) -> Self {
        Self::new(capacity)
    }

    fn push(&self, value: T) -> Result<(), T> {
        Self::push(self, value)
    }

    fn pop(&self) -> Option<T> {
        Self::pop(self)
    }

    fn len(&self) -> usize {
        Self::len(self)
    }
}

impl ShelfKit for Hardware {
    type Flag = AtomicBool;
    type Word = AtomicU64;
    type Gate = AtomicU8;
    type Lock<T: Send> = Mutex<T>;
    type Queue<T: Send> = BoundedQueue<T>;
    type Job = JobHandle;

    fn fence(order: Ordering) {
        fence(order);
    }
}

/// A work posted, as its case holds it under its lock.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held<J> {
    /// Its number of post.
    pub(crate) sequence: u32,
    /// The life of the module that posted it.
    pub(crate) instance: u32,
    /// Its name.
    pub(crate) name: &'static str,
    /// What it declared of itself.
    pub(crate) traits: JobTraits,
    /// Its job in the scheduler.
    pub(crate) job: J,
    /// When it was posted, on the clock of the engine.
    pub(crate) posted: Nanos,
}

/// An end pushed on the shelf: its case, its post, its life, and how it ended — `None`: let go,
/// its life ended, nothing to hand.
pub(crate) struct Ended {
    pub(crate) case: u32,
    pub(crate) sequence: u32,
    pub(crate) instance: u32,
    pub(crate) end: Option<BackgroundEnd>,
}

/// One case of a shelf.
struct Case<K: ShelfKit> {
    /// The work it holds, `None` while it is free — or while its post runs.
    held: K::Lock<Option<Held<K::Job>>>,
    /// Raised by a cancel of the work it holds, or by the end of its life; lowered by the next
    /// post, under the lock.
    cancelled: K::Flag,
    /// Disputed by the first step of the work it holds and by a cancel at rest
    /// (`cancel_idle`), one compare-and-exchange each: one of the two wins, never both. Opened
    /// by the next post, under the lock.
    gate: K::Gate,
    /// The post that runs on it, its number; `DROPPED_IN_POST` added when its work fell during
    /// the post, before the post knew whether the scheduler took it; 0 out of a post.
    posting: K::Word,
}

/// Fixed (structure): the mark, above the 32 bits of a number of post, of a work that fell while
/// its post ran.
const DROPPED_IN_POST: u64 = 1 << u32::BITS;

/// Fixed (structure): the gate of a case no step of its work has passed, nor a cancel at rest
/// closed.
const GATE_OPEN: u8 = 0;
/// Fixed (structure): the gate of a case whose work began a step, or ended.
const GATE_PASSED: u8 = 1;
/// Fixed (structure): the gate of a case a cancel at rest closed: its work never steps.
const GATE_CLOSED: u8 = 2;

/// The shelf of the works of the background of one module.
pub(crate) struct Shelf<K: ShelfKit> {
    cases: Box<[Case<K>]>,
    free: K::Queue<u32>,
    ended: K::Queue<Ended>,
    /// The next number of post.
    sequence: K::Word,
}

impl<K: ShelfKit> core::fmt::Debug for Shelf<K> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (taken, ended) = self.counts();
        f.debug_struct("Shelf")
            .field("cases", &self.cases.len())
            .field("taken", &taken)
            .field("ended", &ended)
            .finish_non_exhaustive()
    }
}

/// Why a post was refused.
#[derive(Debug)]
pub(crate) enum PostRefused<E> {
    /// The scheduler refused the job.
    Scheduler(E),
    /// The life ended during the post: the work posted was cancelled.
    LifeEnded,
}

/// What a take of an end at node S3 found.
pub(crate) enum TakenEnd {
    /// No end waits.
    Empty,
    /// The lock of its case is held — a post that has not written its handle yet, a cancel, a
    /// list —: the end went back to its queue, for the next lot.
    Retry,
    /// An end of another life, or let go: its case given back, its end to drop.
    Dropped(Ended),
    /// An end of the life that runs: its case given back, the end to hand to the module.
    Handed(BackgroundDone),
}

/// What a job that falls without its end found (`Shelf::fall`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fall {
    /// It fell during its post: the post gives its case back or pushes its end.
    InPost,
    /// Out of its post: whether its ticket was cancelled.
    Out {
        /// Whether its ticket was cancelled — at rest or not.
        cancelled: bool,
    },
}

/// What reads the module of a shelf, and says its ends wait: the board of the engine, or the
/// state of the model.
pub(crate) trait ModuleLook {
    /// The living life of the module when it runs (`On`); `None` otherwise.
    fn running_life(&self) -> Option<u32>;
    /// Says to the life `instance` that ends wait: its flag of ends raised, the conductor woken.
    fn ask_ends(&self, instance: u32);
}

impl<K: ShelfKit> Shelf<K> {
    /// A shelf of `capacity` cases, each free.
    pub(crate) fn new(capacity: NonZeroUsize) -> Self {
        let free = K::Queue::with_capacity(capacity);
        let count = t3dd_base::saturated_u32(capacity.get());
        for case in 0..count {
            // Made with the room of every case.
            let _ = free.push(case);
        }
        Self {
            cases: (0..count)
                .map(|_| Case {
                    held: K::Lock::new(None),
                    cancelled: K::Flag::new(false),
                    gate: K::Gate::new(GATE_OPEN),
                    posting: K::Word::new(0),
                })
                .collect(),
            free,
            ended: K::Queue::with_capacity(capacity),
            sequence: K::Word::new(0),
        }
    }

    /// The case `case`, as a ticket a caller gives names it: `None` past the shelf.
    fn case(&self, case: u32) -> Option<&Case<K>> {
        self.cases.get(usize::try_from(case).ok()?)
    }

    /// The case `case`, as a reservation of this shelf gave it (`reserve`): always on the shelf
    /// — a ticket, a job, an end carry no other —, so its index never fails.
    fn case_of(&self, case: u32) -> &Case<K> {
        &self.cases[usize::try_from(case).unwrap_or(usize::MAX)]
    }

    /// The next number of post, never 0.
    fn next_sequence(&self) -> u32 {
        let drawn = self.sequence.fetch_add(1, Ordering::Relaxed);
        u32::try_from(drawn % u64::from(u32::MAX)).map_or(1, |number| number + 1)
    }

    /// Takes a free case for a post, and draws its number: the ticket the job of the work is
    /// made with, before the lock of its case. `None` when every case is taken
    /// (`module.background_busy`).
    pub(crate) fn reserve(&self) -> Option<BackgroundTicket> {
        let at = self.free.pop()?;
        Some(BackgroundTicket::new(at, self.next_sequence()))
    }

    /// Posts the work of `ticket` (`reserve`), of the life `instance`, named `name`, of `traits`,
    /// at `now`: the lock of its case held while `spawn` hands its job — made before, never an
    /// allocation under the lock — to the scheduler and its handle is written. Then the life is
    /// read again (`lives`, after a barrier): ended meanwhile, the post cancels its own work —
    /// the walk of the end of the life may have passed its case, held — and refuses. A work that
    /// fell during the post (`fell_in_post`) has its case given back here when the scheduler
    /// refused it — no ticket given, no end owed —, or its end pushed here, interrupted, when the
    /// scheduler took it and let it go before the post knew.
    pub(crate) fn post<E>(
        &self,
        ticket: BackgroundTicket,
        (instance, name, traits, now): (u32, &'static str, JobTraits, Nanos),
        spawn: impl FnOnce() -> Result<K::Job, E>,
        (lives, cancel_job): (impl Fn() -> bool, impl FnOnce(K::Job)),
        look: &impl ModuleLook,
        (closed, drop_end): (impl FnOnce() -> bool, impl FnMut(Ended)),
    ) -> Result<(), PostRefused<E>> {
        let case = self.case_of(ticket.case);
        let posting = u64::from(ticket.sequence);
        // Out of a post the word is 0: it holds this post from here, before the lock, so that a
        // walk of the end of a life that reads it passes the case rather than wait for the post.
        case.posting.fetch_add(posting, Ordering::SeqCst);
        let (spawned, fell) = case.held.with(|held| {
            case.cancelled.store(false, Ordering::Release);
            case.gate.store(GATE_OPEN, Ordering::Release);
            let spawned = spawn().map(|job| {
                *held = Some(Held {
                    sequence: ticket.sequence,
                    instance,
                    name,
                    traits,
                    job,
                    posted: now,
                });
            });
            // Out of the post: a work that falls from now on pushes its end itself.
            let fell = case
                .posting
                .compare_exchange(posting, 0, Ordering::SeqCst)
                .is_err();
            if fell {
                // It fell during the post: the word holds the mark, taken out here.
                let _ =
                    case.posting
                        .compare_exchange(posting | DROPPED_IN_POST, 0, Ordering::SeqCst);
            }
            (spawned, fell)
        });
        if let Err(error) = spawned {
            if fell {
                let _ = self.free.push(ticket.case);
            }
            return Err(PostRefused::Scheduler(error));
        }
        if fell {
            let end = lives().then_some(BackgroundEnd::Interrupted);
            // As any end: dropped here once the host is gone (`push_end_unless_closed`).
            self.push_end_unless_closed(
                Ended {
                    case: ticket.case,
                    sequence: ticket.sequence,
                    instance,
                    end,
                },
                look,
                closed,
                drop_end,
            );
        }
        K::fence(Ordering::SeqCst);
        if !lives() {
            if let Some(job) = self.cancel(ticket, instance) {
                cancel_job(job);
            }
            return Err(PostRefused::LifeEnded);
        }
        Ok(())
    }

    /// Whether the work of `ticket` is still in its post, for a work that falls without its end:
    /// the mark is written, and the post that runs gives its case back or pushes its end. A
    /// compare-and-exchange; false once the post ended.
    pub(crate) fn fell_in_post(&self, ticket: BackgroundTicket) -> bool {
        let posting = u64::from(ticket.sequence);
        self.case_of(ticket.case)
            .posting
            .compare_exchange(posting, posting | DROPPED_IN_POST, Ordering::SeqCst)
            .is_ok()
    }

    /// Pushes `end`, then — after a barrier — reads the module: running, the life that lives is
    /// told its ends wait — the life that posted, or the next one for an end of a life that
    /// ended, so that its case and what it holds are given back at the next pass rather than kept
    /// until a pass comes for another reason. Facing the publication of `On` (`look_at_ends_on`:
    /// the state written, a barrier, the queue read), one of the two sees the other: no end waits
    /// without its pass.
    pub(crate) fn push_end(&self, end: Ended, look: &impl ModuleLook) {
        let kept = self.ended.push(end).is_ok();
        debug_assert!(
            kept,
            "the posted and the ended not given back never pass the cases"
        );
        K::fence(Ordering::SeqCst);
        if let Some(life) = look.running_life() {
            look.ask_ends(life);
        }
    }

    /// Whether an end waits: one look at the queue of the ends, without a barrier.
    pub(crate) fn ends_waiting(&self) -> bool {
        self.ended.len() > 0
    }

    /// Gives the case `at` back, its lock held: the work it held forgotten, then the case in the
    /// queue of the free cases. Whether its work was cancelled.
    fn give_back(&self, at: u32, case: &Case<K>, held: &mut Option<Held<K::Job>>) -> bool {
        *held = None;
        let cancelled = case.cancelled.load(Ordering::Acquire);
        let _ = self.free.push(at);
        cancelled
    }

    /// Takes the next end for the module whose living life is `living`, at node S3: its case
    /// tried (`try_lock`), never waited for. A cancel the case read wins over a `Finished`: a
    /// ticket cancelled never gives `Finished`.
    pub(crate) fn take_end(&self, living: u32) -> TakenEnd {
        let Some(ended) = self.ended.pop() else {
            return TakenEnd::Empty;
        };
        let case = self.case_of(ended.case);
        let Some(cancelled) = case
            .held
            .try_with(|held| self.give_back(ended.case, case, held))
        else {
            // The place it just left is still free: the queue takes it back.
            let back = self.ended.push(ended).is_ok();
            debug_assert!(back, "an end goes back to the place it left");
            return TakenEnd::Retry;
        };
        if ended.instance != living {
            return TakenEnd::Dropped(ended);
        }
        let ticket = BackgroundTicket::new(ended.case, ended.sequence);
        let end = match ended.end {
            None => return TakenEnd::Dropped(ended),
            Some(BackgroundEnd::Finished(work)) if cancelled => BackgroundEnd::Cancelled(work),
            Some(end) => end,
        };
        TakenEnd::Handed(BackgroundDone { ticket, end })
    }

    /// Cancels the work of `ticket`, posted by the life `instance`: its flag raised under its
    /// lock when the case holds that post; the job to cancel in the scheduler, `None` when the
    /// case holds another post or none — the end handed already.
    pub(crate) fn cancel(&self, ticket: BackgroundTicket, instance: u32) -> Option<K::Job> {
        let case = self.case(ticket.case)?;
        case.held.with(|held| match held {
            Some(work) if work.sequence == ticket.sequence && work.instance == instance => {
                case.cancelled.store(true, Ordering::Release);
                Some(work.job)
            }
            _ => None,
        })
    }

    /// Cancels the work of `ticket`, posted by the life `instance`, only while it is at rest —
    /// no step of it ran nor runs (`docs/design/core.md` amendment 100 point 1) —: under the lock
    /// of its case, its gate closed from open by one compare-and-exchange, then its flag raised;
    /// the job to cancel in the scheduler. `None` when the case holds another post or none, or
    /// when a step passed the gate first — it runs or ran, and goes to its end.
    pub(crate) fn cancel_idle(&self, ticket: BackgroundTicket, instance: u32) -> Option<K::Job> {
        let case = self.case(ticket.case)?;
        case.held.with(|held| match held {
            Some(work) if work.sequence == ticket.sequence && work.instance == instance => {
                case.gate
                    .compare_exchange(GATE_OPEN, GATE_CLOSED, Ordering::AcqRel)
                    .ok()?;
                case.cancelled.store(true, Ordering::Release);
                Some(work.job)
            }
            _ => None,
        })
    }

    /// Passes the gate of the case of `ticket` before the first step of its work, or at its end:
    /// one compare-and-exchange from open. False when a cancel at rest closed it first: the work
    /// is never stepped.
    pub(crate) fn pass_gate(&self, ticket: BackgroundTicket) -> bool {
        self.case_of(ticket.case)
            .gate
            .compare_exchange(GATE_OPEN, GATE_PASSED, Ordering::AcqRel)
            != Err(GATE_CLOSED)
    }

    /// The fall of the job of `ticket` without its end, `begun` when a step passed its gate. The
    /// gate passed first when no step did: a cancel at rest that comes after answers false; one
    /// that closed it before answered true, and the fall is cancelled without a look at the flag,
    /// which that cancel may not have raised yet (`docs/design/core.md` amendment 100 point 1: a
    /// true always ends `Cancelled` with the work). Then the post asked (`fell_in_post`), then the
    /// flag of the case read.
    pub(crate) fn fall(&self, ticket: BackgroundTicket, begun: bool) -> Fall {
        let closed = !begun && !self.pass_gate(ticket);
        if self.fell_in_post(ticket) {
            return Fall::InPost;
        }
        Fall::Out {
            cancelled: closed || self.case_of(ticket.case).cancelled.load(Ordering::Acquire),
        }
    }

    /// The end of every life but `living` (0: none lives), at node S3, never a wait: each case
    /// tried (`try_lock`). Free, the work of a life that ended it holds is cancelled — of the life
    /// that just ended, or of one an earlier pass left —. Held by a post (its word
    /// `posting`, read once the try failed): passed — that post reads the life again after it
    /// wrote its handle, and cancels its own work. Held by a list or a cancel, the time of a copy
    /// or a comparison: left for the next pass. Then the ends waiting taken out, each case tried:
    /// free, given back, its end to `drop_end`; held, the end put back for the next pass; an end
    /// of `living` put back for its pass. Whether something was left: the caller tries again at
    /// its next pass, until nothing is — one pass for every life left, never one overwritten.
    pub(crate) fn end_lives(
        &self,
        living: u32,
        mut cancel_job: impl FnMut(K::Job),
        mut drop_end: impl FnMut(Ended),
    ) -> bool {
        let mut left = false;
        for case in &*self.cases {
            let tried = case.held.try_with(|held| match held {
                Some(work) if work.instance != living => {
                    case.cancelled.store(true, Ordering::Release);
                    Some(work.job)
                }
                _ => None,
            });
            match tried {
                Some(Some(job)) => cancel_job(job),
                Some(None) => {}
                // Read after the failed try: a post that took the lock since wrote its word
                // first.
                None => left |= case.posting.load(Ordering::SeqCst) == 0,
            }
        }
        // The ends there now, once each: one put back is not taken again here.
        for _ in 0..self.ended.len() {
            let Some(ended) = self.ended.pop() else {
                break;
            };
            let case = self.case_of(ended.case);
            let given = ended.instance != living
                && case
                    .held
                    .try_with(|held| self.give_back(ended.case, case, held))
                    .is_some();
            if given {
                drop_end(ended);
            } else {
                // An end of the living life waits for its pass; another's case is taken until its
                // end gives it back: a list or a cancel holds it.
                left |= ended.instance != living;
                let back = self.ended.push(ended).is_ok();
                debug_assert!(back, "an end goes back to the place it left");
            }
        }
        left
    }

    /// Cancels every work held, of any life — its flag raised under the lock of its case, its job
    /// to `cancel_job` —: once the host is gone, out of every image (`ModuleHost::drop`).
    pub(crate) fn cancel_all(&self, mut cancel_job: impl FnMut(K::Job)) {
        for case in &*self.cases {
            let job = case.held.with(|held| {
                held.map(|work| {
                    case.cancelled.store(true, Ordering::Release);
                    work.job
                })
            });
            if let Some(job) = job {
                cancel_job(job);
            }
        }
    }

    /// Takes every end waiting out, each to `drop_end`, its case left taken: once the host is
    /// gone, nothing is posted again.
    fn drop_ends(&self, mut drop_end: impl FnMut(Ended)) {
        while let Some(ended) = self.ended.pop() {
            drop_end(ended);
        }
    }

    /// Pushes `end` (`push_end`), then — after the barrier of the push — reads `closed`: the host
    /// gone, every end waiting is dropped here (`drop_ends`). Facing the close
    /// (`drop_ends_after_close`: the flag raised, a barrier, the ends dropped), one of the two
    /// drops this end: what a work holds never stays on a board whose host is gone.
    pub(crate) fn push_end_unless_closed(
        &self,
        end: Ended,
        look: &impl ModuleLook,
        closed: impl FnOnce() -> bool,
        drop_end: impl FnMut(Ended),
    ) {
        self.push_end(end, look);
        if closed() {
            self.drop_ends(drop_end);
        }
    }

    /// The close of the host, its flag raised by the caller before: a barrier, then every end
    /// waiting dropped (`push_end_unless_closed`).
    pub(crate) fn drop_ends_after_close(&self, drop_end: impl FnMut(Ended)) {
        K::fence(Ordering::SeqCst);
        self.drop_ends(drop_end);
    }

    /// Each work held, a copy each under the lock of its case — held the time of the copy —, to
    /// `each` with its case: every work, never one passed. Node S3 never waits for it: it only
    /// tries a case (`take_end`, `end_lives`).
    pub(crate) fn each_held(&self, mut each: impl FnMut(u32, &Held<K::Job>, bool)) {
        for (at, case) in (0..).zip(&*self.cases) {
            let copy = case
                .held
                .with(|held| held.map(|work| (work, case.cancelled.load(Ordering::Acquire))));
            if let Some((work, cancelled)) = copy {
                each(at, &work, cancelled);
            }
        }
    }

    /// The cases taken and the ends not taken: two loads.
    pub(crate) fn counts(&self) -> (u32, u32) {
        let taken = self.cases.len().saturating_sub(self.free.len());
        (
            t3dd_base::saturated_u32(taken),
            t3dd_base::saturated_u32(self.ended.len()),
        )
    }
}

/// The look of a publication of the state on (`BoardEntry::publish`), the state written by the
/// caller before: a barrier, then the shelf of the module — made or not — and its queue of the
/// ends read; an end waiting, `raise` raises the flag of the ends. Facing a work that ends
/// (`Shelf::push_end`: its end pushed, a barrier, the state read), one of the two sees the other.
pub(crate) fn look_at_ends_on<'a, K: ShelfKit>(
    shelf: impl FnOnce() -> Option<&'a Shelf<K>>,
    raise: impl FnOnce(),
) {
    // Before the look at the shelf: one made by a post that came meanwhile is seen.
    K::fence(Ordering::SeqCst);
    if shelf().is_some_and(Shelf::ends_waiting) {
        raise();
    }
}

/// The shelf of a module, in the engine.
pub(crate) type BackgroundShelf = Shelf<Hardware>;

/// The module at `place` on `board`, as its shelf reads it.
pub(crate) struct OnBoard<'a> {
    pub(crate) board: &'a ModuleBoard,
    pub(crate) place: usize,
}

impl ModuleLook for OnBoard<'_> {
    fn running_life(&self) -> Option<u32> {
        let entry = self.board.entries.get(self.place)?;
        let life = entry.living();
        (life != 0 && entry.byte() == crate::host::StateByte::On).then_some(life)
    }

    fn ask_ends(&self, instance: u32) {
        self.board.request_ends(self.place, instance);
    }
}

/// The job that plays a work of the background of a module in the scheduler: the work, the board
/// of the host, the place of the module, its life, its case and its post. It reads the life
/// before each step: a life that ended plays nothing more — the work dropped here, caught, an
/// end let go pushed. Its end goes to the shelf, then the service of its module is asked. Fallen
/// without its end — a panic of a step, a cancel before its first step, a scheduler that stops
/// —, it pushes one all the same: a case is always given back.
pub(crate) struct BackgroundJob {
    work: Option<Box<dyn BackgroundWork>>,
    board: Arc<ModuleBoard>,
    place: usize,
    instance: u32,
    ticket: BackgroundTicket,
    /// Its name, read at the post.
    name: &'static str,
    /// Whether its end was pushed.
    done: bool,
    /// Whether it passed the gate of its case, before its first step.
    begun: bool,
}

impl BackgroundJob {
    /// The job of `work`, for the life `instance` of the module at `place` on `board`, in the
    /// case and post of `ticket`.
    pub(crate) fn new(
        work: Box<dyn BackgroundWork>,
        board: Arc<ModuleBoard>,
        (place, instance): (usize, u32),
        ticket: BackgroundTicket,
    ) -> Self {
        let name = work.name();
        Self {
            work: Some(work),
            board,
            place,
            instance,
            ticket,
            name,
            done: false,
            begun: false,
        }
    }

    /// The entry of its module and its shelf.
    fn shelf(&self) -> Option<(&BoardEntry, &BackgroundShelf)> {
        self.board.shelf(self.place)
    }

    /// Pushes its end, `end` (`None`: let go), once — its gate passed first when no step did,
    /// so that a cancel at rest of an ended work answers false.
    fn push(&mut self, end: Option<BackgroundEnd>) {
        self.done = true;
        let Some((_, shelf)) = self.shelf() else {
            return;
        };
        if !self.begun {
            shelf.pass_gate(self.ticket);
        }
        let look = OnBoard {
            board: &self.board,
            place: self.place,
        };
        let board = &self.board;
        shelf.push_end_unless_closed(
            Ended {
                case: self.ticket.case,
                sequence: self.ticket.sequence,
                instance: self.instance,
                end,
            },
            &look,
            || board.background_closed(),
            |ended| board.drop_end(board.name_at(self.place), ended),
        );
    }

    /// Drops the work of the module, caught, on the thread that played it: a panic is counted.
    fn let_go_work(&mut self) {
        if let Some(work) = self.work.take() {
            let name = self.board.name_at(self.place);
            crate::host::drop_caught(&self.board.counts, name, work);
        }
    }

    /// Its life ended: the work dropped here, caught, and an end let go pushed, which the host
    /// takes to give its case back.
    fn let_go_ended(&mut self) {
        self.let_go_work();
        self.push(None);
    }

    /// A cancel at rest closed its gate before its first step: the work, whole, ends
    /// `Cancelled`.
    fn end_closed(&mut self) -> JobStep {
        let end = self.work.take().map(BackgroundEnd::Cancelled);
        self.push(end);
        JobStep::Done
    }
}

/// What a step of a job found.
enum Stepped {
    /// The work goes on.
    Continue,
    /// The work ended; whether its case was cancelled.
    Done { cancelled: bool },
    /// Nothing to play — its life ended, no shelf, or no work —: what the job holds is let go.
    LetGo,
}

impl SteppedJob for BackgroundJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        // The fields borrowed apart: the board read, the work stepped.
        let stepped = match (self.board.shelf(self.place), self.work.as_mut()) {
            (Some((entry, shelf)), Some(work)) if entry.lives(self.instance) => {
                let case = shelf.case_of(self.ticket.case);
                // Before the first step only: a cancel at rest that closed the gate first keeps
                // the work whole, never stepped, and its end comes `Cancelled`.
                let passed = self.begun || shelf.pass_gate(self.ticket);
                self.begun = true;
                if !passed {
                    return self.end_closed();
                }
                let context = BackgroundContext {
                    task: ctx,
                    cancelled: &case.cancelled,
                    entry,
                    instance: self.instance,
                };
                match work.step(&context) {
                    BackgroundStep::Continue => Stepped::Continue,
                    BackgroundStep::Done => Stepped::Done {
                        cancelled: case.cancelled.load(Ordering::Acquire),
                    },
                }
            }
            _ => Stepped::LetGo,
        };
        match stepped {
            Stepped::Continue => return JobStep::Continue,
            Stepped::LetGo => self.let_go_ended(),
            Stepped::Done { cancelled } => {
                let end = self.work.take().map(|work| {
                    if cancelled {
                        BackgroundEnd::Cancelled(work)
                    } else {
                        BackgroundEnd::Finished(work)
                    }
                });
                self.push(end);
            }
        }
        JobStep::Done
    }

    fn name(&self) -> &'static str {
        self.name
    }
}

impl Drop for BackgroundJob {
    /// Fallen without its end (`Shelf::fall`, its gate passed first): during its post, the post
    /// gives its case back or pushes its end; out of it, its life living, `Cancelled` with its
    /// work when its ticket was cancelled, `Interrupted` otherwise — the work dropped, caught —;
    /// its life ended, the work dropped and an end let go.
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let Some((entry, shelf)) = self.shelf() else {
            return;
        };
        let fall = shelf.fall(self.ticket, self.begun);
        let lives = entry.lives(self.instance);
        // The gate passed by the fall: the push does not pass it again.
        self.begun = true;
        if fall == Fall::InPost {
            self.done = true;
            self.let_go_work();
            return;
        }
        if !lives {
            self.let_go_ended();
            return;
        }
        if fall == (Fall::Out { cancelled: true })
            && let Some(work) = self.work.take()
        {
            self.push(Some(BackgroundEnd::Cancelled(work)));
            return;
        }
        self.let_go_work();
        self.push(Some(BackgroundEnd::Interrupted));
    }
}

#[cfg(test)]
#[path = "host/background_model.rs"]
mod model;
