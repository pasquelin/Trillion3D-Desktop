//! What the commands `task.*` read of the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md` §9, §3.17,
//! §3.23, §3.24, §3.25), and the form they give it.
//!
//! The commands reach the scheduler through the state the facade publishes with the registry
//! of the commands (`RegistryBuilder::publish`): a `SchedulerHandle`, which holds the scheduler
//! weakly. A command reads it off the frame, on the caller's thread: the readings allocate
//! their answer and may take the ordinary locks of the scheduler that serve off the frame (the
//! list of the threads, the topology), never a lock of the path of a frame.

use core::cell::{Cell, RefCell};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};

use t3dd_alloc::CacheAligned;
use t3dd_base::sync::MutexThroughPoison;

use t3dd_base::{HasErrorCode, ModuleName, NanoDuration};
use t3dd_collections::name_head;
use t3dd_command::{CommandError, Registry, published};
use t3dd_topology::{
    CpuTopology, HARDWARE_THREADS_NOT_TOLD, ReadBack, ThermalLevel, ThreadClass, TopologyError,
    TopologySource, WorkerPlan, WorkerRules, plan_workers, read_topology,
};

use crate::atomics::{Atomics, Hardware};
use crate::counters::Counter;
use crate::graph::{
    Determinism, GraphError, GraphSlot, NodeActivity, NodeOrigin, NodeReading, SuspendedSystem,
    codes as graph_codes,
};
use crate::lane::{LaneActivity, LaneReading};
use crate::participant::{
    AttachedRole, Family, Occupant, ParticipantSlot, Scheduler, SchedulerConfig, real_of,
};
use crate::queue::{Band, Within};
use crate::threads::{
    CoreOccupancy, DedicatedRole, Opened, PinState, ThreadKind, ThreadRecord, ThreadState,
};
use crate::timer::TimerReading;

/// The scheduler as the commands reach it: published by the facade with the registry of the
/// commands, it holds the scheduler weakly, so that the registry never keeps it alive. The
/// facade keeps the scheduler in an `Arc` and stops it in its order; a command that comes after
/// is told the scheduler stops.
pub struct SchedulerHandle {
    scheduler: Weak<Scheduler>,
}

impl SchedulerHandle {
    /// The handle of `scheduler`.
    pub fn new(scheduler: &Arc<Scheduler>) -> Self {
        Self {
            scheduler: Arc::downgrade(scheduler),
        }
    }

    /// The scheduler, while it lives.
    ///
    /// # Errors
    ///
    /// `task.stopping` once it is gone.
    pub fn scheduler(&self) -> Result<Arc<Scheduler>, CommandError> {
        self.scheduler.upgrade().ok_or_else(|| {
            CommandError::new(
                crate::participant::codes::STOPPING,
                t3dd_base::message!(
                    "the scheduler has stopped: no command of the domain `task` reads it now"
                ),
            )
        })
    }
}

// ----- what the sites of the scheduler tell the commands and the topics -------------------

/// A state change the scheduler tells by a topic (§9): each has a counter of generations, moved
/// where the change is born, which the pump of the topics compares at each service point of the
/// facade.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Signal {
    /// A system was suspended after a panic: its slot and node.
    SystemSuspended,
    /// The system did not take the class asked for a thread: its place and the class.
    ClassRefused,
    /// A reading of the topology changed what the process may use.
    TopologyChanged,
    /// The numbers of workers applied changed: frame and service.
    WorkersChanged,
    /// A batch of a node passed its budget: its slot and node.
    BatchOverran,
    /// A run ended in failure: its slot and node.
    RunFailed,
    /// A graph was installed: its slot.
    GraphInstalled,
    /// The frontier of a worker caught a panic: its place, its family and where it came from.
    WorkerPanicked,
}

t3dd_base::define_choice_table!(pub(crate) Signal {
    SystemSuspended,
    ClassRefused,
    TopologyChanged,
    WorkersChanged,
    BatchOverran,
    RunFailed,
    GraphInstalled,
    WorkerPanicked
});

/// The generation of a signal and the word of its last change, on a line of their own: the
/// writer touches one line, never the line of another signal.
struct SignalEntry {
    generation: AtomicU64,
    last: AtomicU64,
}

impl SignalEntry {
    /// No change yet.
    const fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            last: AtomicU64::new(0),
        }
    }

    /// A change, with `word`: the word first, then the generation, which publishes it.
    fn raise(&self, word: u64) {
        self.last.store(word, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
    }

    /// The generation, and the word of the last change.
    fn read(&self) -> (u64, u64) {
        let generation = self.generation.load(Ordering::Acquire);
        (generation, self.last.load(Ordering::Relaxed))
    }

    /// The generation alone: one atomic load.
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// A change, with `word`, which publishes what this thread kept before it: the word stored
    /// `Release`, so that a reader that loads it, then passes an acquire fence, sees what was
    /// kept before, even while the generation it read is older. For the panics alone: the other
    /// signals keep the store of `raise`.
    fn raise_released(&self, word: u64) {
        self.last.store(word, Ordering::Release);
        self.generation.fetch_add(1, Ordering::Release);
    }
}

/// The word and the head of the message of the last panic of a place, kept together: two
/// copies, the last complete at the parity of `written`, so that a reader never takes the word
/// of one panic with the head of another, and never waits for a writer. Written by the frontier
/// of the worker that holds the place, after a panic only: one thread holds a place at a time,
/// so a place has one writer. The place of the stop has no holder: its writers take turns under
/// `TaskSignals::stop_panic_writer`.
///
/// Why a read is whole. A write numbered `n` stores its copy, at the parity of `n`, then
/// `written = n` (`Release`); a reader that loads `written = n` (`Acquire`) sees that copy. The
/// next write of the same copy is the write `n + 2`, whose release fence comes after the store
/// `written = n + 1` of the write `n + 1`, and whose copy comes after that fence: a reader whose
/// load of the copy sees one of its stores is, by its acquire fence, after that fence, and reads
/// `written` past `n`; it reads again.
/// A read that finds `written` unmoved took both words from the write `n`.
struct KeptPanic {
    /// The writes completed so far.
    written: AtomicU64,
    /// The word of each copy.
    words: [AtomicU64; KEPT_COPIES],
    /// The head of the message of each copy.
    heads: [AtomicU64; KEPT_COPIES],
}

/// Fixed (structure): the copies of a `KeptPanic`, one stable while the other is written; the
/// parity of the number of a write picks its copy.
const KEPT_COPIES: usize = 2;

impl KeptPanic {
    /// No panic yet: the word 0, the head 0.
    const fn new() -> Self {
        Self {
            written: AtomicU64::new(0),
            words: [AtomicU64::new(0), AtomicU64::new(0)],
            heads: [AtomicU64::new(0), AtomicU64::new(0)],
        }
    }

    /// The copy the write numbered `number` stores.
    fn copy(number: u64) -> usize {
        usize::from(!number.is_multiple_of(KEPT_COPIES as u64))
    }

    /// Keeps `word` and `head`, by the one writer of the place.
    fn keep(&self, word: u64, head: u64) {
        let number = self.written.load(Ordering::Relaxed).wrapping_add(1);
        let at = Self::copy(number);
        // The store of `written` of the write before, ahead of the copy: see the type.
        core::sync::atomic::fence(Ordering::Release);
        self.words[at].store(word, Ordering::Relaxed);
        self.heads[at].store(head, Ordering::Relaxed);
        self.written.store(number, Ordering::Release);
    }

    /// The word and the head of the last panic kept, from the same write: read again only
    /// while a write completed meanwhile, never waiting for one.
    fn read(&self) -> (u64, u64) {
        loop {
            let written = self.written.load(Ordering::Acquire);
            let at = Self::copy(written);
            let word = self.words[at].load(Ordering::Relaxed);
            let head = self.heads[at].load(Ordering::Relaxed);
            core::sync::atomic::fence(Ordering::Acquire);
            if self.written.load(Ordering::Relaxed) == written {
                return (word, head);
            }
        }
    }
}

/// The counters of generations of the signals, and the word of the last change of each: written
/// where the change is born, never on the path of a task in steady state (a panic, the first
/// overrun of a node in a run, a failure, an installation, a change of settings or of topology),
/// read by the pump without a lock. And the request of a rereading of the topology, which the
/// facade serves, and the count of the stacks of panics captured, which the pump writes to the
/// journal.
pub(crate) struct TaskSignals {
    entries: [CacheAligned<SignalEntry>; Signal::ALL.len()],
    /// `task.overflow_report_interval_ms`, in nanoseconds.
    report_interval_ns: AtomicU64,
    /// A rereading of the topology is asked.
    reread_asked: AtomicBool,
    /// The host closed the rereadings (`Scheduler::close_rereads`): none is asked any more.
    rereads_closed: AtomicBool,
    /// What tells the host a rereading is asked, a worker panicked or a system was resumed, so
    /// that a host at rest serves it: set once by the host (`Scheduler::set_host_waker`).
    host_waker: OnceLock<Box<dyn Fn(HostWake) + Send + Sync>>,
    /// The stacks of panics kept in the nodes for the pump, counted.
    stacks_kept: AtomicU64,
    /// The stacks of the panics the frontier of a worker caught and wrote, kept for the pump:
    /// written after a panic only, never on the path of a task. At most one per place, the
    /// last: its room, one per place, is reserved at the creation, so that a panic never
    /// allocates in it.
    worker_stacks: Mutex<VecDeque<WorkerStack>>,
    /// The panics the frontier of each worker caught, by place: of the application, of the
    /// engine (`worker_panics`). Always counted, whatever `task.counters` says: written after a
    /// panic only.
    worker_panics: Box<[[AtomicU64; PanicSource::ALL.len()]]>,
    /// The word and the head of the hash of the message of the last panic the frontier of each
    /// worker caught, by place, kept together for its topic: read for the place the word of the
    /// signal names, they are of one panic of that place, whatever panics of other places, or a
    /// later one of its own, cross it.
    worker_panic_kept: Box<[KeptPanic]>,
    /// The panics of the workers that stop the engine, counted apart, each with the word of
    /// `task.worker_panicked` for it: whether a panic stops the engine is the rule in force when
    /// the frontier caught it (`task.panic.on_system`), never the one in force when the host
    /// reads it. Written after a panic only.
    stopping_panics: CacheAligned<SignalEntry>,
    /// The word and the head of the hash of the message of the last panic that stops the engine
    /// the frontier of each worker caught, by place, kept together before its count: read for
    /// the place the word of `stopping_panics` names, they are of one panic of that place that
    /// stops the engine, whatever panics of other places, or a later one of its own, cross it; a
    /// later panic of its place under `suspend` does not change them.
    stopping_panic_kept: Box<[KeptPanic]>,
    /// Held by the one writer of the place of the stop: the thread that stops and one that
    /// detaches after may both catch a panic (`stop_caught_panic`). Never taken without a panic.
    stop_panic_writer: Mutex<()>,
    /// Tests only: while this is set, a writer of the place of the stop is held in its turn.
    #[cfg(test)]
    hold_stop_writer: AtomicBool,
    /// Tests only: a writer of the place of the stop is held now.
    #[cfg(test)]
    held_stop_writer: AtomicBool,
}

/// The stack of a panic the frontier of a worker caught, kept for the pump, which resolves and
/// writes it off the frame.
pub(crate) struct WorkerStack {
    /// The place of the worker.
    pub(crate) place: usize,
    /// Its family; `None` for a helper of preparation, which has none.
    pub(crate) family: Option<Family>,
    /// The stack, its symbols not resolved.
    pub(crate) stack: Backtrace,
}

impl TaskSignals {
    /// No change yet, for `places` participants.
    pub(crate) fn new(config: &SchedulerConfig, places: usize) -> Self {
        let signals = Self {
            entries: core::array::from_fn(|_| CacheAligned(SignalEntry::new())),
            report_interval_ns: AtomicU64::new(0),
            reread_asked: AtomicBool::new(false),
            rereads_closed: AtomicBool::new(false),
            host_waker: OnceLock::new(),
            stacks_kept: AtomicU64::new(0),
            worker_stacks: Mutex::new(VecDeque::with_capacity(places)),
            worker_panics: (0..places)
                .map(|_| core::array::from_fn(|_| AtomicU64::new(0)))
                .collect(),
            worker_panic_kept: (0..places).map(|_| KeptPanic::new()).collect(),
            stopping_panics: CacheAligned(SignalEntry::new()),
            // One more than the places: the last is the stop's own (`stop_caught_panic`).
            stopping_panic_kept: (0..=places).map(|_| KeptPanic::new()).collect(),
            stop_panic_writer: Mutex::new(()),
            #[cfg(test)]
            hold_stop_writer: AtomicBool::new(false),
            #[cfg(test)]
            held_stop_writer: AtomicBool::new(false),
        };
        signals.configure(config);
        signals
    }

    /// Takes the settings that change at once.
    pub(crate) fn configure(&self, config: &SchedulerConfig) {
        self.report_interval_ns
            .store(config.overflow_report_interval.0, Ordering::Relaxed);
    }

    /// `signal` happened, with `word`: the word first, then the generation, which publishes
    /// it.
    pub(crate) fn raise(&self, signal: Signal, word: u64) {
        self.entries[signal.rank()].raise(word);
    }

    /// The generation of `signal`, and the word of its last change.
    pub(crate) fn read(&self, signal: Signal) -> (u64, u64) {
        self.entries[signal.rank()].read()
    }

    /// The panics of the workers that stop the engine so far, and the word of
    /// `task.worker_panicked` for the last of them.
    pub(crate) fn read_stopping_panics(&self) -> (u64, u64) {
        self.stopping_panics.read()
    }

    /// The panics of the workers that stop the engine so far: one atomic load.
    pub(crate) fn stopping_panics(&self) -> u64 {
        self.stopping_panics.generation()
    }

    /// The word and the head of the hash of the message of the last panic that stops the engine
    /// the frontier of the worker of `place` caught, of the same panic; 0 and 0 when none. After
    /// the word that names `place` was read from `stopping_panics`: the panic that raised it, or
    /// a later one of its place.
    pub(crate) fn stopping_panic_kept(&self, place: usize) -> (u64, u64) {
        kept_at(&self.stopping_panic_kept, place)
    }

    /// The interval of the reports of overflows and overruns.
    pub(crate) fn report_interval(&self) -> NanoDuration {
        NanoDuration(self.report_interval_ns.load(Ordering::Relaxed))
    }

    /// A stack of a panic was kept in its node, for the pump.
    pub(crate) fn stack_kept(&self) {
        self.stacks_kept.fetch_add(1, Ordering::Release);
    }

    /// The stacks kept so far.
    pub(crate) fn stacks_kept(&self) -> u64 {
        self.stacks_kept.load(Ordering::Acquire)
    }

    /// Keeps the stack of a panic the frontier of a worker caught, for the pump: in place of the
    /// one its place still keeps, so that the list never passes one per place, nor grows, nor
    /// allocates. After a panic only.
    pub(crate) fn keep_worker_stack(&self, kept: WorkerStack) {
        {
            let mut stacks = self.worker_stacks.locked();
            match stacks.iter_mut().find(|stack| stack.place == kept.place) {
                Some(stack) => *stack = kept,
                None => stacks.push_back(kept),
            }
        }
        self.stack_kept();
    }

    /// The stacks of the panics of the workers that wait for the pump.
    pub(crate) fn worker_stacks_left(&self) -> usize {
        self.worker_stacks.locked().len()
    }

    /// The oldest stack of the panics of the workers, taken out for the pump to write; the others
    /// wait in the list, which keeps its room.
    pub(crate) fn take_worker_stack(&self) -> Option<WorkerStack> {
        self.worker_stacks.locked().pop_front()
    }

    /// The frontier of the worker of `place`, of `family`, caught a panic from `source` whose
    /// message is `message`: counted, then told by the topic `task.worker_panicked`; when the
    /// panic `stops` the engine (`task.panic.on_system = stop` as the frontier caught it),
    /// counted apart among the panics that stop it, then the host woken; never woken under
    /// `suspend`, where a task that panics at each pass would keep the host from its rest.
    /// After a panic only; nothing allocated.
    pub(crate) fn worker_panicked(
        &self,
        place: usize,
        family: Option<Family>,
        source: PanicSource,
        message: &str,
        stops: bool,
    ) {
        if let Some(counts) = self.worker_panics.get(place) {
            counts[source.rank()].fetch_add(1, Ordering::Relaxed);
        }
        let head = name_head(message);
        let word =
            t3dd_base::word_of_pair([t3dd_base::saturated_u32(place), panic_kind(family, source)]);
        // Kept before the raise, which publishes it with the word.
        keep_at(&self.worker_panic_kept, place, word, head);
        self.entries[Signal::WorkerPanicked.rank()].raise_released(word);
        // After the raises: the host woken reads the panic they publish.
        if stops {
            self.keep_stopping_panic(place, word, head);
            self.stopping_panics.raise_released(word);
            self.wake_host(HostWake::WorkerPanicked);
        }
    }

    /// The stop itself caught a panic of the application, whose message is `message`, under
    /// `task.panic.on_system = stop`: counted among the panics that stop the engine, so that the
    /// exit fails for it as for one of a worker. Its place is the one past the participants, its
    /// family `STOP_FAMILY_WORD`. The host is not woken: it stops already, and looks once
    /// `Scheduler::stop_here` returned; a panic caught later, by a thread that detaches after that
    /// look, is counted and never read. After a panic only; nothing allocated.
    pub(crate) fn stop_caught_panic(&self, message: &str) {
        let place = self.worker_panic_kept.len();
        let kind = kind_word(STOP_FAMILY_WORD, PanicSource::Application);
        let word = t3dd_base::word_of_pair([t3dd_base::saturated_u32(place), kind]);
        let _writer = self.stop_panic_writer.locked();
        #[cfg(test)]
        crate::participant::hold_at_point(&self.hold_stop_writer, &self.held_stop_writer);
        self.keep_stopping_panic(place, word, name_head(message));
        self.stopping_panics.raise_released(word);
    }

    /// The word and the head of the message of a panic of `place` that stops the engine, kept
    /// before its count is raised: published by that raise, with its word.
    pub(crate) fn keep_stopping_panic(&self, place: usize, word: u64, head: u64) {
        keep_at(&self.stopping_panic_kept, place, word, head);
    }

    /// Tells the host `why`, when it gave its waker: nothing allocated, no lock.
    pub(crate) fn wake_host(&self, why: HostWake) {
        if let Some(waker) = self.host_waker.get() {
            waker(why);
        }
    }

    /// The panics the frontier of the worker of `place` caught, by source, in the order of
    /// `PanicSource::ALL`.
    pub(crate) fn worker_panics(&self, place: usize) -> [u64; PanicSource::ALL.len()] {
        self.worker_panics
            .get(place)
            .map_or([0; PanicSource::ALL.len()], |counts| {
                counts.each_ref().map(|count| count.load(Ordering::Relaxed))
            })
    }

    /// The panics every frontier caught, by source.
    pub(crate) fn all_worker_panics(&self) -> [u64; PanicSource::ALL.len()] {
        let mut sum = [0; PanicSource::ALL.len()];
        for counts in self.worker_panics.iter() {
            for (total, count) in sum.iter_mut().zip(counts) {
                *total += count.load(Ordering::Relaxed);
            }
        }
        sum
    }

    /// The word and the head of the hash of the message of the last panic the frontier of the
    /// worker of `place` caught, of the same panic; 0 and 0 when none. After the word that names
    /// `place` was read from the signal `WorkerPanicked`: the panic that raised it, or a later
    /// one of its place.
    pub(crate) fn worker_panic_kept(&self, place: usize) -> (u64, u64) {
        kept_at(&self.worker_panic_kept, place)
    }
}

/// The word and the head kept in `kept` for `place`; 0 and 0 when none, or out of every place.
/// The word of a panic of `place` read before, from the entry its raise stored it in with
/// `Release` (`SignalEntry::raise_released`), the acquire fence makes the copy that panic kept
/// before it seen, or a later one.
fn kept_at(kept: &[KeptPanic], place: usize) -> (u64, u64) {
    core::sync::atomic::fence(Ordering::Acquire);
    debug_assert!(place < kept.len(), "a word names a place of the scheduler");
    kept.get(place).map_or((0, 0), KeptPanic::read)
}

/// Keeps `word` and `head` in `kept` for `place`; nothing out of every place.
fn keep_at(kept: &[KeptPanic], place: usize, word: u64, head: u64) {
    if let Some(kept) = kept.get(place) {
        kept.keep(word, head);
    }
}

/// The panics caught by a frontier, by source, as `task.status` and `task.worker.list` give
/// them.
pub(crate) fn panic_values(counts: [u64; PanicSource::ALL.len()]) -> Vec<CounterValue> {
    PanicSource::ALL
        .iter()
        .zip(counts)
        .map(|(source, value)| CounterValue {
            name: source.name().to_owned(),
            value,
        })
        .collect()
}

/// The kind of a panic a frontier caught, in the word of `task.worker_panicked`: the family of
/// the worker above the origin of the panic, each in its half.
/// The family is the rank of its family, or `PREPARATION_FAMILY_WORD` for a helper of preparation
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), which has none.
fn panic_kind(family: Option<Family>, source: PanicSource) -> u32 {
    kind_word(family.map_or(PREPARATION_FAMILY_WORD, Family::rank), source)
}

/// The word `family` of a family above the origin of the panic `source`, each in its half.
fn kind_word(family: usize, source: PanicSource) -> u32 {
    (t3dd_base::saturated_u32(family) << u16::BITS) | t3dd_base::saturated_u32(source.rank())
}

/// Fixed (format): the word of the family of a helper of preparation in `task.worker_panicked`,
/// past the families.
const PREPARATION_FAMILY_WORD: usize = Family::COUNT;

/// Fixed (format): the word of the family of a panic the stop itself caught, past the one of the
/// helpers of preparation: told only among the panics that stop the engine.
const STOP_FAMILY_WORD: usize = PREPARATION_FAMILY_WORD + 1;

/// The name of the family of a thread that panicked: its family's, or `preparation`.
pub(crate) fn family_name(family: Option<Family>) -> &'static str {
    family.map_or(crate::preparation::PREPARATION_NAME, Family::name)
}

/// The family and the origin `panic_kind` put in `kind`.
pub(crate) fn panic_kind_parts(kind: u32) -> (u32, u32) {
    (kind >> u16::BITS, kind & u32::from(u16::MAX))
}

/// The bits of the slot of a graph in the word of a node: every slot is below `MOST_GRAPHS`.
const SLOT_BITS: u32 = crate::graph::MOST_GRAPHS.trailing_zeros();

/// The bits of the rank of a node: every rank is below `MOST_NODES`.
const RANK_BITS: u32 = u32::BITS - crate::graph::MOST_NODES.leading_zeros();

/// The bits of the version of the body, the rest of the word: enough to tell a body from the
/// one installed after it.
const VERSION_BITS: u32 = u64::BITS - SLOT_BITS - RANK_BITS;

/// The low bits of the version `version` of a body, as the word of a node keeps them.
pub(crate) fn version_bits(version: u64) -> u64 {
    version & ((1_u64 << VERSION_BITS) - 1)
}

/// The node `node` of the body of version `version` in slot `slot`, in one word: the word
/// names the node of that body only, never a node of a body installed after it.
pub(crate) fn node_word(slot: u32, version: u64, node: u32) -> u64 {
    let slot = u64::from(slot) & ((1_u64 << SLOT_BITS) - 1);
    let node = u64::from(node) & ((1_u64 << RANK_BITS) - 1);
    (slot << (RANK_BITS + VERSION_BITS)) | (node << VERSION_BITS) | version_bits(version)
}

/// The slot, the low bits of the version and the node of `word`.
pub(crate) fn word_node(word: u64) -> (u32, u64, u32) {
    let slot = t3dd_base::saturated_u32_of(word >> (RANK_BITS + VERSION_BITS));
    let node = t3dd_base::saturated_u32_of((word >> VERSION_BITS) & ((1_u64 << RANK_BITS) - 1));
    (slot, version_bits(word), node)
}

impl Scheduler {
    /// Whether `task.topology.reread` asked a rereading of the topology since the last call,
    /// and forgets the request: the facade, which holds the reader of the topology and the
    /// registry of the settings, calls it at its service point, rereads, pushes the facts
    /// changed and applies them.
    pub fn take_reread_request(&self) -> bool {
        self.shared
            .signals
            .reread_asked
            .swap(false, Ordering::AcqRel)
    }

    /// Closes the rereadings of the topology for the life of the scheduler: `task.topology.reread`
    /// asks none from now on and says so (`asked: false`). The host calls it when the topology was
    /// given rather than read (the levels of the cores given by the person): reading the machine
    /// again would put the scheduler on another topology than the one the facts say.
    pub fn close_rereads(&self) {
        self.shared
            .signals
            .rereads_closed
            .store(true, Ordering::Release);
    }

    /// Gives what tells the host something waits for it, with why (`HostWake`): called by
    /// `task.topology.reread` after the request is posed, on the caller's thread, and by the
    /// frontier of a worker after it counted a panic that stops the engine
    /// (`task.panic.on_system = stop`), on that worker, it asks the host a
    /// service point, which takes the request or reads the panic; and by
    /// `Scheduler::resume_system`, on the caller's thread, once the system may run again. Once
    /// per scheduler: whether it was taken. Without it, each waits for the next service point.
    /// Called after the change only: nothing runs at rest while nothing comes.
    pub fn set_host_waker(&self, waker: Box<dyn Fn(HostWake) + Send + Sync>) -> bool {
        self.shared.signals.host_waker.set(waker).is_ok()
    }
}

/// Why the scheduler wakes its host (`Scheduler::set_host_waker`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostWake {
    /// `task.topology.reread` asked a rereading (`Scheduler::take_reread_request`).
    RereadAsked,
    /// The frontier of a worker caught a panic that stops the engine
    /// (`Scheduler::stopping_worker_panic_since`).
    WorkerPanicked,
    /// A system suspended after a panic was resumed (`Scheduler::resume_system`): its graph may
    /// owe it a step (`Scheduler::suspensions_moved`).
    SystemResumed,
}

/// Whether the host closed the rereadings of the topology (`Scheduler::close_rereads`).
pub(crate) fn rereads_closed(scheduler: &Scheduler) -> bool {
    scheduler
        .shared
        .signals
        .rereads_closed
        .load(Ordering::Acquire)
}

/// Asks a rereading of the topology, which the facade serves at its service point, then tells
/// the facade: whether it was asked, never once the host closed the rereadings
/// (`Scheduler::close_rereads`).
pub(crate) fn ask_reread(scheduler: &Scheduler) -> bool {
    if rereads_closed(scheduler) {
        return false;
    }
    let signals = &scheduler.shared.signals;
    signals.reread_asked.store(true, Ordering::Release);
    signals.wake_host(HostWake::RereadAsked);
    true
}

// ----- the stack of a panic -----------------------------------------------------------------

/// The hook of panics is installed once, chained to the one before it.
static PANIC_HOOK: OnceLock<()> = OnceLock::new();

/// Fixed (format): the application mark of a thread no guard posed — a number the count of the
/// panics never reaches.
const NO_MARK: u64 = u64::MAX;

/// Whether the journal said once already that a worker caught a panic the hook did not count.
static UNCOUNTED_TOLD: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The switch `task.panic.capture_backtrace` of the scheduler this thread runs for: set
    /// when a worker starts or a thread is attached, taken off when it leaves; none on any
    /// other thread, whose panics the hook leaves alone.
    static CAPTURE_SWITCH: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    /// The stack of the last panic of this thread, captured by the hook and taken by the one
    /// who reports the panic.
    static CAUGHT_STACK: RefCell<Option<Backtrace>> = const { RefCell::new(None) };
    /// The panics of this thread the hook counted: the number of its last one.
    static PANICS_COUNTED: Cell<u64> = const { Cell::new(0) };
    /// The number of the panic a guard around a call to the code of the application saw cross
    /// it, posed on the unwinding of that guard only; `NO_MARK` when none.
    static APPLICATION_MARK: Cell<u64> = const { Cell::new(NO_MARK) };
}

/// Installs the hook of panics, once for the process, the hook that was there before still
/// running after it: it counts the panics of the thread, then, on a thread of a scheduler, it
/// captures the stack where the panic happens when that scheduler's switch is on, without
/// resolving its symbols (the standard library resolves them only when the stack is written),
/// and writes the place of the stack at every panic — empty when the switch is off — so that a
/// stack never outlives its panic. Off the frame (start, change of settings).
pub(crate) fn install_panic_hook() {
    PANIC_HOOK.get_or_init(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            in_the_hook(|| before(info));
        }));
    });
}

/// The threads of the process inside the hook of panics now: they capture the stack of their
/// panic, then the hook that was there before may print it, and each of the two takes the lock of
/// the standard library for stacks — one lock for the process, for every scheduler. Written on
/// the way of a panic only.
static PANICS_IN_THE_HOOK: AtomicU32 = AtomicU32::new(0);

/// Whether a thread is inside the hook of panics now: the pump then leaves the stacks it has not
/// written yet for its next call. The standard library promises no order between the
/// threads that wait for its lock: a pump that resolved stack after stack could take it again
/// before the thread that waits. Counted before it asks the lock, that thread waits for one
/// stack at most.
pub(crate) fn panic_in_the_hook() -> bool {
    PANICS_IN_THE_HOOK.load(Ordering::SeqCst) > 0
}

/// A panic counted inside the hook, until it falls.
pub(crate) struct PanicInTheHook;

impl PanicInTheHook {
    /// Counts this thread, before it asks the lock.
    pub(crate) fn enter() -> Self {
        PANICS_IN_THE_HOOK.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for PanicInTheHook {
    fn drop(&mut self) {
        if PANICS_IN_THE_HOOK.fetch_sub(1, Ordering::SeqCst) == 1 {
            // The lock taken between the count and the call: a stop that read the count before
            // sleeps already.
            drop(HOOK_LOCK.locked());
            HOOK_LEFT.notify_all();
        }
    }
}

/// Told when the last thread inside the hook of panics leaves it, for a stop that waits to write
/// the last stacks (`wait_out_the_hook`); with its lock. After a panic only.
static HOOK_LEFT: Condvar = Condvar::new();
static HOOK_LOCK: Mutex<()> = Mutex::new(());

/// Sleeps until no thread is inside the hook of panics, at most `limit`.
pub(crate) fn wait_out_the_hook(limit: core::time::Duration) {
    let held = HOOK_LOCK.locked();
    drop(HOOK_LEFT.wait_timeout_while(held, limit, |()| panic_in_the_hook()));
}

/// The hook, on the thread that panics: counted inside it to its end, it captures the stack, then
/// runs the hook that was there `before`.
fn in_the_hook(before: impl FnOnce()) {
    let _inside = PanicInTheHook::enter();
    capture_here();
    before();
}

/// What the hook keeps of the panic, on its thread.
fn capture_here() {
    // The panic counted first, whatever the switch says: its number is what a guard poses.
    let _ = PANICS_COUNTED.try_with(|count| count.set(count.get().saturating_add(1)));
    // A thread that ends has no place left: nothing is kept.
    let _ = CAPTURE_SWITCH.try_with(|switch| {
        let Ok(switch) = switch.try_borrow() else {
            return;
        };
        let Some(switch) = switch.as_ref() else {
            return;
        };
        let stack = switch
            .load(Ordering::Relaxed)
            .then(Backtrace::force_capture);
        let _ = CAUGHT_STACK.try_with(|caught| {
            if let Ok(mut caught) = caught.try_borrow_mut() {
                *caught = stack;
            }
        });
    });
}

/// This thread runs for the scheduler whose switch is `switch`, or for none: its panics are
/// captured by that switch, or left alone, and a stack kept from before is dropped. Off the
/// frame (a worker that starts, a thread attached or detached).
pub(crate) fn capture_for_this_thread(switch: Option<&Arc<AtomicBool>>) {
    let _ = CAPTURE_SWITCH.try_with(|held| {
        if let Ok(mut held) = held.try_borrow_mut() {
            *held = switch.map(Arc::clone);
        }
    });
    let _ = take_panic_stack();
}

/// Lets go the payload of a panic caught by who reports it: its destructor is code of the
/// application, and a panic of it is caught here, its stack let go. The payload of that second
/// panic falls when it is a text; any other could panic again without end: left in memory.
pub(crate) fn let_go_caught(payload: Box<dyn core::any::Any + Send>) {
    let fall = core::panic::AssertUnwindSafe(move || drop(payload));
    if let Err(again) = std::panic::catch_unwind(fall) {
        drop(take_panic_stack());
        if !again.is::<&'static str>() && !again.is::<String>() {
            let _left = Box::leak(again);
        }
    }
}

/// The stack of the last panic of this thread, when it was captured.
pub(crate) fn take_panic_stack() -> Option<Backtrace> {
    CAUGHT_STACK
        .try_with(|caught| {
            caught
                .try_borrow_mut()
                .ok()
                .and_then(|mut caught| caught.take())
        })
        .ok()
        .flatten()
}

/// The panics of this thread the hook counted so far: the number of its last one.
pub(crate) fn panics_counted() -> u64 {
    PANICS_COUNTED.try_with(Cell::get).unwrap_or(0)
}

/// A guard around a call to the code of the application is unwound by a panic: it marks the
/// thread with the number of that panic, the last one counted (§3.24 « 1 bis »). On the
/// unwinding only, out of line; two accesses local to the thread, nothing that can panic.
#[cold]
#[inline(never)]
pub(crate) fn mark_application_panic() {
    let number = panics_counted();
    let _ = APPLICATION_MARK.try_with(|mark| mark.set(number));
}

/// A guard around a call to the code of the application: unwound by a panic, it marks the
/// thread with the number of that panic (§3.24 « 1 bis »); `returned` once the call returned.
pub(crate) struct ApplicationCall {
    /// Whether the call returned.
    returned: bool,
}

impl ApplicationCall {
    /// A call to the code of the application begins.
    #[inline]
    pub(crate) const fn begin() -> Self {
        Self { returned: false }
    }

    /// The call returned: the guard falls without a mark.
    #[inline]
    pub(crate) fn returned(mut self) {
        self.returned = true;
    }
}

impl Drop for ApplicationCall {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            mark_application_panic();
        }
    }
}

/// Where a panic the frontier of a worker caught came from (§3.24 « 1 bis »).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PanicSource {
    /// The code of the application, behind a guard that gave back what the call held: the last
    /// panic counted is the one the guard saw.
    Application,
    /// The code of the scheduler, or a site no guard covers.
    Engine,
}

t3dd_base::define_choice_table!(pub(crate) PanicSource {
    Application,
    Engine
});

impl PanicSource {
    /// Its name, as `worker_panics` gives it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Application => "application",
            Self::Engine => "engine",
        }
    }
}

/// The frontier of a worker caught a panic: where it came from, by the count of the panics of
/// the thread and the mark a guard left — believed only when its number is the last panic
/// counted. `counted` holds the count at the frontier's last catch (at the birth of the worker
/// before its first), and takes the count now. A count that did not move since says a panic
/// the hook did not count — the hook was replaced without chaining the one before, or a panic
/// was relaunched by `resume_unwind` away from where it was counted: no mark is believed, and
/// the journal says it once. Two reads and a write local to the thread, then the mark cleared.
pub(crate) fn caught_panic_source(counted: &mut u64) -> PanicSource {
    let now = panics_counted();
    let mark = APPLICATION_MARK
        .try_with(|mark| mark.replace(NO_MARK))
        .unwrap_or(NO_MARK);
    let before = core::mem::replace(counted, now);
    if now == before {
        if !UNCOUNTED_TOLD.swap(true, Ordering::AcqRel) {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "a worker caught a panic the hook of panics of the scheduler did not count: the hook was replaced without chaining the one before it, or a panic was relaunched by `resume_unwind` away from where it was caught; no such panic is taken up, and the worker leaves; chain the hook before (`std::panic::take_hook`) in the one you set"
            );
        }
        return PanicSource::Engine;
    }
    if mark == now {
        PanicSource::Application
    } else {
        PanicSource::Engine
    }
}

/// The scheduler the facade published with `registry`.
///
/// # Errors
///
/// `command.unavailable` when no scheduler was published; `task.stopping` once it is gone.
pub(crate) fn scheduler_of(registry: &Registry) -> Result<Arc<Scheduler>, CommandError> {
    published::<SchedulerHandle>(registry)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("this host published no scheduler: the commands of the domain `task` have nothing to read"),
            )
        })?
        .scheduler()
}

/// A refusal of the graphs as a command answers it.
pub(crate) fn graph_error(error: &GraphError) -> CommandError {
    CommandError::new(
        error.code(),
        t3dd_base::message!("the graphs refused: {reason}", reason = error.to_string()),
    )
}

// ----- the slot of a graph, as a text -----------------------------------------------------

/// A slot of graph as the commands write it: `<index>v<generation>`.
pub(crate) fn slot_text(slot: GraphSlot) -> String {
    format!("{}v{}", slot.index, slot.generation)
}

/// The slot `text` names.
///
/// # Errors
///
/// `task.unknown_graph` for a text of another form.
pub(crate) fn parse_slot(text: &str) -> Result<GraphSlot, CommandError> {
    text.split_once('v')
        .and_then(|(index, generation)| {
            Some(GraphSlot {
                index: index.parse().ok()?,
                generation: generation.parse().ok()?,
            })
        })
        .ok_or_else(|| {
            CommandError::new(
                graph_codes::UNKNOWN_GRAPH,
                t3dd_base::message!(
                    t3dd_base::joined_text!(
                        "a slot of graph is written `<index>v<generation>`, as `",
                        crate::GraphListCommand::NAME,
                        "` gives it"
                    );
                    hint_command = crate::GraphListCommand::NAME
                ),
            )
        })
}

// ----- the forms the commands answer --------------------------------------------------------

/// A count of the participants, by its name.
#[t3dd_command::command_result]
#[reflect(name = "task.counter_value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CounterValue {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its value since start or the last clear.
    pub value: u64,
}

/// The counters in the order of `Counter::ALL`, with their names.
fn counter_values(read: impl Fn(Counter) -> u64) -> Vec<CounterValue> {
    Counter::ALL
        .iter()
        .map(|counter| CounterValue {
            name: counter.name().to_owned(),
            value: read(*counter),
        })
        .collect()
}

/// A system suspended after a panic (§3.24).
#[t3dd_command::command_result]
#[reflect(name = "task.suspended_system", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuspendedEntry {
    /// The slot of its graph, `<index>v<generation>`.
    #[reflect(trusted)]
    pub slot: String,
    /// Its node, by rank.
    pub node: u32,
    /// Its name.
    #[reflect(trusted)]
    pub system: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The mark of the step it panicked at, given by the owner of the input.
    pub step: u64,
}

impl SuspendedEntry {
    /// The entry of `system`.
    pub(crate) fn of(system: &SuspendedSystem) -> Self {
        Self {
            slot: slot_text(system.slot),
            node: system.node.0,
            system: system.name.to_owned(),
            module: system.module.0.to_owned(),
            step: system.step,
        }
    }
}

/// What `task.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusReport {
    /// The workers of the frame family applied.
    pub frame_workers: u32,
    /// The workers of the service family applied.
    pub service_workers: u32,
    /// The blocking tasks allowed at once.
    pub blocking_allowed: u32,
    /// The workers alive.
    pub live_workers: u32,
    /// The workers of the frame family asleep.
    pub frame_asleep: u32,
    /// The workers of the service family asleep.
    pub service_asleep: u32,
    /// The workers of the frame family searching for work.
    pub frame_searching: u32,
    /// The workers of the service family searching for work.
    pub service_searching: u32,
    /// The waited workers applied (`task.waited_workers`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub waited_workers: u32,
    /// The counters, summed over the participants: tasks by band, steals, sleeps, wakes,
    /// overflows, blocking waits, probes.
    pub counters: Vec<CounterValue>,
    /// Whether the counters count (`task.counters`).
    pub counters_on: bool,
    /// The panics the frontiers of the workers caught, summed: `application` and `engine`, as
    /// `task.worker.list` gives them. Always counted.
    pub worker_panics: Vec<CounterValue>,
    /// Whether every batch and every exclusive node is timed (`task.node_timing`), from the
    /// next run of each graph: when off, the overruns of the nodes are those of one batch in
    /// `task.cost_sample_period`, and no time of a node is kept.
    pub node_timing: bool,
    /// The tasks of fixed payload in flight.
    pub pool_in_use: u64,
    /// The places of the reserve of tasks.
    pub pool_capacity: u64,
    /// The places of each global queue.
    pub global_queue_slots: u64,
    /// The places of participants: workers and attached threads.
    pub participant_places: u64,
    /// The cost of one wake calibrated at start, in nanoseconds; none before the calibration
    /// gave it.
    pub wake_cost_ns: Option<u64>,
    /// The tasks that wait in the inboxes of the attached threads.
    pub inbox_waiting: u64,
    /// The units the threads that occupy a core during the frame hold (`cpu.occupied_units`).
    pub occupied_units: u32,
    /// The session of the performance hint: `absent`, `active` or `refused`.
    #[reflect(trusted)]
    pub perf_hint: String,
    /// The lists of waiting tasks of the graphs grown during a run, every queue full.
    pub graph_spill_growths: u64,
    /// The last batches of a node a slow helper gave back to the fast family.
    pub graph_tail_handoffs: u64,
    /// The graphs replaced or given back whose destructor panicked as they were freed. Always
    /// counted.
    pub graph_retire_panics: u64,
    /// The systems suspended after a panic.
    pub suspended_systems: Vec<SuspendedEntry>,
    /// The places of the jobs of the commands.
    pub job_command_places: u32,
    /// The places of the jobs in steps.
    pub job_stepped_places: u32,
    /// The places that hold a job now.
    pub jobs_in_use: u32,
    /// Whether the background jobs are paused for energy.
    pub background_paused: bool,
    /// Why: `low_power`, `heat`; empty when not paused.
    #[reflect(trusted)]
    pub background_paused_for: Vec<String>,
    /// The jobs paused for energy now.
    pub jobs_paused: u32,
    /// The tokens a full shelf refused and kept (`task.overflowed`).
    pub jobs_overflowed: u64,
    /// The jobs of the commands dropped because their registry was gone.
    pub jobs_registry_gone: u64,
    /// The steps longer than their budget (`task.step_overran`).
    pub step_overruns: u64,
    /// The jobs in steps sent to the service family for their overruns.
    pub job_demotions: u64,
    /// The name of the last job whose step overran; empty for none.
    #[reflect(trusted)]
    pub last_step_overran: String,
    /// The steps of the jobs a person waits for, and the tasks posted `TaskTraits::waited`, the
    /// waited workers played.
    pub waited_tasks_run: u64,
    /// The longest time between the post of a step of such a job on a shelf of the waited steps
    /// — the shelf of the steps of preparation a person waits for included — and its start, in
    /// nanoseconds, whoever played it. The tasks posted `TaskTraits::waited`
    /// are not dated: they are not in it.
    pub waited_start_delay_ns_max: u64,
    /// The jobs sent back to the workers of service past `task.waited_job_budget_ms`.
    pub waited_jobs_demoted: u64,
    /// The timers armed.
    pub timers_armed: u32,
    /// The rounds of departures of the timers: the wakes they cost.
    pub timer_rounds: u64,
    /// The departures of the timers.
    pub timers_fired: u64,
    /// The periods a late round skipped.
    pub timer_periods_skipped: u64,
    /// The priming tasks enlisted and live (`task.priming.list`).
    pub primings_live: u32,
    /// Those not played yet by every thread counted.
    pub primings_pending: u32,
    /// The threads whose class the system refused now — `refused` in `task.thread.list`, a
    /// raise refused or a real-time class of sound in its fallback
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub threads_class_refused: u32,
}

/// `task.status`, read off the frame.
pub(crate) fn status_of(scheduler: &Scheduler) -> StatusReport {
    let status = scheduler.status();
    let jobs = status.jobs;
    let mut paused_for = Vec::new();
    if jobs.paused_for_low_power {
        paused_for.push("low_power".to_owned());
    }
    if jobs.paused_for_heat {
        paused_for.push("heat".to_owned());
    }
    let (primings_live, primings_pending) = crate::priming::status(&scheduler.shared);
    StatusReport {
        frame_workers: status.counts.frame,
        service_workers: status.counts.service,
        blocking_allowed: status.counts.blocking_allowed,
        live_workers: status.live_workers,
        frame_asleep: status.asleep[0],
        service_asleep: status.asleep[1],
        frame_searching: status.searching[0],
        service_searching: status.searching[1],
        waited_workers: status.counts.waited,
        counters: counter_values(|counter| status.counter(counter)),
        counters_on: status.counters_on,
        worker_panics: panic_values([
            status.worker_panics_application,
            status.worker_panics_engine,
        ]),
        node_timing: node_timing_on(scheduler),
        pool_in_use: wide(status.pool_in_use),
        pool_capacity: wide(status.pool_capacity),
        global_queue_slots: wide(status.global_queue_slots),
        participant_places: wide(status.participant_places),
        wake_cost_ns: scheduler.wake_cost().map(|cost| cost.0),
        inbox_waiting: wide(status.inbox_waiting),
        occupied_units: status.occupied_units,
        perf_hint: status.perf_hint.name().to_owned(),
        graph_spill_growths: status.graph_spill_growths,
        graph_tail_handoffs: status.graph_tail_handoffs,
        graph_retire_panics: status.graph_retire_panics,
        suspended_systems: scheduler
            .suspended_systems()
            .iter()
            .map(SuspendedEntry::of)
            .collect(),
        job_command_places: jobs.command_places,
        job_stepped_places: jobs.stepped_places,
        jobs_in_use: jobs.in_use,
        background_paused: jobs.background_paused,
        background_paused_for: paused_for,
        jobs_paused: jobs.paused,
        jobs_overflowed: jobs.overflowed,
        jobs_registry_gone: jobs.registry_gone,
        step_overruns: jobs.step_overruns,
        job_demotions: jobs.demotions,
        last_step_overran: jobs.last_overran.unwrap_or_default().to_owned(),
        waited_tasks_run: jobs.waited_tasks_run,
        waited_start_delay_ns_max: jobs.waited_start_delay_ns_max,
        waited_jobs_demoted: jobs.waited_jobs_demoted,
        timers_armed: status.timers.armed,
        timer_rounds: status.timers.rounds,
        timers_fired: status.timers.fired,
        timer_periods_skipped: status.timers.skipped_periods,
        primings_live,
        primings_pending,
        threads_class_refused: scheduler.shared.threads.refused(),
    }
}

/// Whether every batch is timed (`task.node_timing`).
fn node_timing_on(scheduler: &Scheduler) -> bool {
    scheduler
        .shared
        .graphs
        .tunables
        .node_timing
        .load(Ordering::Relaxed)
}

/// A count of places, as a command writes it.
pub(crate) fn wide(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// A level of cores, as `task.topology.get` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.level", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelEntry {
    /// Its rank: 0 is the fastest.
    pub rank: u32,
    /// Its name.
    #[reflect(untrusted)]
    pub label: String,
    /// Its capacity relative to the fastest level in use, when the system gives it.
    pub capacity: Option<f64>,
    /// The cores the process may use.
    pub cores_permitted: u32,
    /// The most cores the level may ever have.
    pub cores_max: u32,
    /// The hardware threads of each core.
    pub threads_per_core: u32,
    /// The logical processors the process may use.
    pub units_permitted: u32,
    /// The first level data cache of a core, in bytes (0: not given).
    pub l1d_bytes: u64,
    /// The second level cache, in bytes (0: not given).
    pub l2_bytes: u64,
    /// The cores that share one cache of the second level (0: not given).
    pub cores_per_l2: u32,
}

/// A group of units that share a last level of cache.
#[t3dd_command::command_result]
#[reflect(name = "task.domain", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DomainEntry {
    /// Its units.
    pub units: u32,
    /// The size of the cache they share, when given.
    pub last_level_bytes: Option<u64>,
    /// The memory node it sits on.
    pub memory_node: u32,
}

/// A fact that is not known, and why.
#[t3dd_command::command_result]
#[reflect(name = "task.absent_fact", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbsentEntry {
    /// The fact, as the settings name it.
    #[reflect(trusted)]
    pub fact: String,
    /// Why it is absent, and what is taken instead.
    #[reflect(trusted)]
    pub reason: String,
}

/// The rule of the numbers of workers (§3.3, EX-12): its constants and what it gives.
#[t3dd_command::command_result]
#[reflect(name = "task.worker_rule", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerRuleEntry {
    /// The least share of the units the frame family takes (`task.rule.frame_min_share`).
    pub frame_min_share: f64,
    /// The least share of the units the service family takes.
    pub service_min_share: f64,
    /// The least capacity of a fast level.
    pub fast_level_min_capacity: f64,
    /// The share of the service family that may block.
    pub blocking_share: f64,
    /// Whether the rule counts hardware threads rather than cores.
    pub count_hardware_threads: bool,
    /// The units the rule counted.
    pub units: u32,
    /// The units of the fast levels.
    pub fast_units: u32,
    /// What it gives for the frame family.
    pub frame: u32,
    /// What it gives for the service family.
    pub service: u32,
    /// What it gives for the blocking tasks.
    pub blocking: u32,
    /// Whether it makes more threads than units.
    pub oversubscribed: bool,
}

/// The rule of the workers, its values `rules` and what it gives in `plan`.
pub(crate) fn rule_entry(rules: &WorkerRules, plan: &WorkerPlan) -> WorkerRuleEntry {
    WorkerRuleEntry {
        frame_min_share: rules.frame_min_share,
        service_min_share: rules.service_min_share,
        fast_level_min_capacity: rules.fast_level_min_capacity,
        blocking_share: rules.blocking_share,
        count_hardware_threads: rules.count_hardware_threads,
        units: plan.units,
        fast_units: plan.fast_units,
        frame: plan.frame,
        service: plan.service,
        blocking: plan.blocking,
        oversubscribed: plan.oversubscribed,
    }
}

/// What a rereading of the topology would change (the dry run of `task.topology.reread`).
pub(crate) struct RereadPreview {
    /// Whether a rereading would change what the scheduler follows: one of the `changes` at
    /// least.
    pub(crate) changed: bool,
    /// What changes, one line each.
    pub(crate) changes: Vec<String>,
}

/// Reads the machine now, on the caller's thread, off the frame, and says what would change
/// against the topology the scheduler follows: what a rereading would push — the levels, the
/// units, the bounds, the domains — and the numbers the rule gives. Where the topology came
/// from (read, or given) is not compared: a rereading does not push it.
///
/// # Errors
///
/// `task.topology_invalid` when what the system gives cannot describe a machine.
pub(crate) fn reread_preview(scheduler: &Scheduler) -> Result<RereadPreview, TopologyError> {
    let shared = &scheduler.shared;
    let current = shared.topology.locked().clone();
    let read = read_topology(
        current.line_bytes(),
        current.page_bytes(),
        real_of(&shared.tunables.same_level_ratio),
    )?;
    Ok(preview(
        &current,
        &read,
        shared.threads.occupying(),
        &shared.worker_rules,
    ))
}

/// What following `read` instead of `current` would change, `occupying` threads taking a core
/// during the frame, by the values of the rule `rules`.
fn preview(
    current: &CpuTopology,
    read: &CpuTopology,
    occupying: u32,
    rules: &WorkerRules,
) -> RereadPreview {
    let before = plan_workers(current, occupying, rules);
    let after = plan_workers(read, occupying, rules);
    let mut changes = Vec::new();
    let mut differs = |what: &str, changed: bool| {
        if changed {
            changes.push(format!("{what} differ"));
        }
    };
    differs("the levels", current.levels() != read.levels());
    differs(
        "the units permitted",
        current.permitted_units() != read.permitted_units(),
    );
    differs(
        "the units allocated elsewhere",
        current.units_allocated_elsewhere() != read.units_allocated_elsewhere(),
    );
    differs(
        "the bound of units",
        current.units_bound() != read.units_bound(),
    );
    differs("the quota", current.quota() != read.quota());
    differs("the cache domains", current.domains() != read.domains());
    differs(
        "the memory nodes",
        current.memory_nodes() != read.memory_nodes(),
    );
    differs("the most units", current.units_max() != read.units_max());
    differs(
        "the facts absent",
        current.absent_facts() != read.absent_facts(),
    );
    // What the lines above do not name: the units one by one, how the levels were told apart,
    // the hardware threads, the line and the page.
    let same = current.same_machine(read);
    if !same && changes.is_empty() {
        changes.push("other facts of the machine differ".to_owned());
    }
    let mut compare = |what: &str, old: u32, new: u32| {
        if old != new {
            changes.push(format!("{what}: {old} -> {new}"));
        }
    };
    compare(
        "levels in use",
        current.levels_in_use(),
        read.levels_in_use(),
    );
    compare("units counted by the rule", before.units, after.units);
    compare(
        "workers of the frame by the rule",
        before.frame,
        after.frame,
    );
    compare(
        "workers of the service by the rule",
        before.service,
        after.service,
    );
    compare(
        "blocking tasks allowed by the rule",
        before.blocking,
        after.blocking,
    );
    // Judged as `apply` judges it: by the one comparison of the topology.
    RereadPreview {
        changed: !same,
        changes,
    }
}

/// The speed probe and the ratio of the levels (§3.25).
#[t3dd_command::command_result]
#[reflect(name = "task.probe_reading", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeEntry {
    /// The fact `cpu.throttled`: `true`, `false`, or `absent`.
    #[reflect(trusted)]
    pub throttled: String,
    /// The ratio of the last probe to its reference.
    pub last_ratio: Option<f64>,
    /// The age of the last probe, in nanoseconds; none before the first.
    pub age_ns: Option<u64>,
    /// Why the probe does not run: `clock_too_coarse`, `level_ratio_unmeasured`,
    /// `value_posed_empty`; empty when it runs.
    #[reflect(trusted)]
    pub blocked: String,
    /// The factor the probe judges with.
    pub slowdown_factor: Option<f64>,
    /// The ratio of the levels in force.
    pub level_ratio: Option<f64>,
    /// Where it comes from: `one_level`, `capacity`, `measured`, `project`, `unmeasured`, or
    /// `empty` when the project posed it empty.
    #[reflect(trusted)]
    pub level_ratio_source: String,
    /// Whether the class of the main thread is reread at its service point: `available`, or
    /// `unavailable` when no main thread is attached (a slight bridle posed after the launch
    /// is then not seen).
    #[reflect(trusted)]
    pub main_thread_reread: String,
    /// What the class of the main thread says: `true`, `false`, or `unknown`.
    #[reflect(trusted)]
    pub main_thread_says: String,
    /// The rereads of the class of the main thread done.
    pub main_thread_rereads: u64,
    /// The probes run.
    pub probes_run: u64,
    /// The probes judged slower than the factor since the start: the false alerts of a
    /// margin too low show here, on a machine that is not bridled (TM-3).
    pub probes_slow: u64,
    /// The limits of the probe on this system, by their names.
    #[reflect(trusted)]
    pub limits: Vec<String>,
}

/// The measure of the ratio of the levels (§3.25).
#[t3dd_command::command_result]
#[reflect(name = "task.level_measure", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelMeasureEntry {
    /// The measures launched.
    pub launched: u32,
    /// The measures cut by a lot posted.
    pub cut: u32,
    /// Whether the ratio in force is to be measured again: a reread changed a fact, or a
    /// measure was cut, and the measure waits for a moment when nothing is in flight.
    pub remeasure_pending: bool,
    /// When the last measure started, and when it ended, in nanoseconds of the clock of
    /// the scheduler; none before the first.
    pub started_ns: Option<u64>,
    /// See `started_ns`.
    pub ended_ns: Option<u64>,
    /// The ratio the last one read.
    pub ratio: Option<f64>,
    /// Why the last one read no ratio, by their names.
    #[reflect(trusted)]
    pub absent: Vec<String>,
    /// The groups the durations were cut in.
    pub groups: u32,
    /// The durations kept.
    pub durations_kept: u64,
    /// The loops left out as interrupted.
    pub loops_interrupted: u64,
    /// Whether the participants are counted by core: `level_ratio_hardware_threads_not_told`
    /// when the topology does not tell hardware threads from cores; empty otherwise.
    #[reflect(trusted)]
    pub participants: String,
    /// The bytes reserved for the durations of a measure: participants × place × a duration;
    /// none before the loop of the probe is calibrated.
    pub room_bytes: Option<u64>,
}

/// The state of energy (§3.23), as the facade gives it from the facts `power.*`.
#[t3dd_command::command_result]
#[reflect(name = "task.energy", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnergyEntry {
    /// The low power mode of the system: `true`, `false`, or `absent` (not told, or never
    /// given).
    #[reflect(trusted)]
    pub low_power: String,
    /// The thermal level: `cool`, `warm`, `hot`, `overheat`, or `absent`.
    #[reflect(trusted)]
    pub thermal: String,
}

/// What `task.topology.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.topology_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopologyReport {
    /// `read` from the system, or `given` (`setting.facts_override`, a test).
    #[reflect(trusted)]
    pub source: String,
    /// The levels, from the fastest.
    pub levels: Vec<LevelEntry>,
    /// The levels the process may use.
    pub levels_in_use: u32,
    /// The most units the process may ever see.
    pub units_max: u32,
    /// The numbers of the units the process may use, in increasing order: its mask. Each
    /// level counts its own in `units_permitted`.
    pub permitted_unit_numbers: Vec<u32>,
    /// A count of units the system bounds the process to, without saying which.
    pub units_bound: Option<u32>,
    /// The share of processor time given to the process, in processors.
    pub quota_processors: Option<f64>,
    /// The cache line, in bytes.
    pub line_bytes: u32,
    /// The page, in bytes.
    pub page_bytes: u32,
    /// The groups of units that share a last level of cache.
    pub domains: Vec<DomainEntry>,
    /// The memory nodes.
    pub memory_nodes: u32,
    /// The link of the chain that told the levels apart.
    #[reflect(trusted)]
    pub capacity_source: String,
    /// Whether the system tells the hardware threads of a core from cores.
    pub hardware_threads_told: bool,
    /// The facts that are not known, each with its reason.
    pub absent_facts: Vec<AbsentEntry>,
    /// The state of energy the facade last gave.
    pub energy: EnergyEntry,
    /// The rule of the numbers of workers and what it gives.
    pub rule: WorkerRuleEntry,
    /// The numbers applied.
    pub frame_workers: u32,
    /// See `frame_workers`.
    pub service_workers: u32,
    /// See `frame_workers`.
    pub blocking_allowed: u32,
    /// The speed probe.
    pub probe: ProbeEntry,
    /// The measure of the ratio of the levels.
    pub level_measure: LevelMeasureEntry,
}

/// `true`, `false` or the word of an absent value.
fn tri(value: Option<bool>, absent: &str) -> String {
    match value {
        Some(true) => "true".to_owned(),
        Some(false) => "false".to_owned(),
        None => absent.to_owned(),
    }
}

/// The limits of the probe on this system (§3.25, table by platform): what it cannot see. The
/// class of the main thread is a sign only on the Apple systems, and only where the main thread
/// is attached, with a service point of ours.
fn probe_limits(main_attached: bool) -> Vec<String> {
    let apple = cfg!(target_vendor = "apple");
    let mut limits = Vec::new();
    if apple {
        // A process confined to the slow cores looks like a healthy thread on a slow core.
        limits.push("confined_to_slow_cores_not_told_apart".to_owned());
        limits.push("bridled_from_launch_in_background_not_seen".to_owned());
    }
    if !(apple && main_attached) {
        limits.push("slight_bridle_after_launch_not_seen".to_owned());
    }
    if cfg!(target_os = "linux") {
        limits.push("quota_not_seen_by_the_probe".to_owned());
    }
    limits
}

/// `task.topology.get`, read off the frame.
pub(crate) fn topology_of(scheduler: &Scheduler) -> TopologyReport {
    let shared = &scheduler.shared;
    // The topology and its plan of one same call of `apply`: under their two locks, in the
    // order of every reader (the plan, then the topology).
    let (plan, topology) = {
        let plan = shared.plan.locked();
        let topology = shared.topology.locked();
        (plan.clone(), topology.clone())
    };
    let counts = scheduler.worker_counts();
    let reading = shared.throttle.reading(shared);
    let diagnosis = shared.throttle.diagnosis(&topology);
    let probes_run: u64 = shared
        .slots
        .iter()
        .map(|slot| slot.counters.get(Counter::ProbesRun))
        .sum();
    let level = shared.throttle.level_report();
    let last = level.last.as_ref();
    let main_attached = shared.main_participant.load(Ordering::Acquire) != 0;
    let levels_in_use = topology.levels_in_use();
    let (low_power, thermal) = crate::job::energy_reading(shared);
    TopologyReport {
        source: match topology.source() {
            TopologySource::Read => "read",
            TopologySource::Given => "given",
        }
        .to_owned(),
        levels: topology
            .levels()
            .iter()
            .map(|level| LevelEntry {
                rank: u32::from(level.rank),
                label: level.label.as_str().to_owned(),
                capacity: level.capacity.map(f64::from),
                cores_permitted: u32::from(level.cores_permitted),
                cores_max: u32::from(level.cores_max),
                threads_per_core: u32::from(level.threads_per_core),
                units_permitted: u32::from(level.units_permitted),
                l1d_bytes: u64::from(level.l1d_bytes),
                l2_bytes: level.l2_bytes,
                cores_per_l2: u32::from(level.cores_per_l2),
            })
            .collect(),
        levels_in_use,
        units_max: topology.units_max(),
        permitted_unit_numbers: topology.permitted_units().iter().map(u32::from).collect(),
        units_bound: topology.units_bound(),
        quota_processors: topology.quota().map(|quota| quota.processors()),
        line_bytes: topology.line_bytes(),
        page_bytes: topology.page_bytes(),
        domains: topology
            .domains()
            .iter()
            .map(|domain| DomainEntry {
                units: domain.units.len(),
                last_level_bytes: domain.last_level_bytes,
                memory_node: u32::from(domain.memory_node),
            })
            .collect(),
        memory_nodes: u32::from(topology.memory_nodes()),
        capacity_source: topology.capacity_source().name().to_owned(),
        hardware_threads_told: topology.hardware_threads_told(),
        absent_facts: topology
            .absent_facts()
            .iter()
            .map(|absent| AbsentEntry {
                fact: absent.fact.name().to_owned(),
                reason: absent.reason.to_owned(),
            })
            .collect(),
        energy: EnergyEntry {
            low_power: tri(low_power, "absent"),
            thermal: thermal.map_or("absent", ThermalLevel::name).to_owned(),
        },
        rule: rule_entry(&shared.worker_rules, &plan),
        frame_workers: counts.frame,
        service_workers: counts.service,
        blocking_allowed: counts.blocking_allowed,
        probe: ProbeEntry {
            throttled: tri(reading.throttled, "absent"),
            last_ratio: reading.last_ratio,
            age_ns: reading.age.map(|age| age.0),
            blocked: reading
                .blocked
                .map(|blocked| blocked.name())
                .unwrap_or_default()
                .to_owned(),
            slowdown_factor: reading.slowdown_factor,
            level_ratio: reading.level_ratio,
            level_ratio_source: diagnosis.level_ratio_source.to_owned(),
            main_thread_reread: if main_attached {
                "available"
            } else {
                "unavailable"
            }
            .to_owned(),
            main_thread_says: tri(reading.main_thread_says, "unknown"),
            main_thread_rereads: reading.main_thread_rereads,
            probes_run,
            probes_slow: shared.throttle.probes_slow(),
            limits: probe_limits(main_attached),
        },
        level_measure: LevelMeasureEntry {
            launched: level.launched,
            cut: level.cut,
            remeasure_pending: shared.throttle.remeasure_pending(),
            started_ns: level.started.map(|at| at.0),
            ended_ns: level.ended.map(|at| at.0),
            ratio: last.and_then(|last| last.ratio),
            absent: last
                .map(|last| {
                    last.absent
                        .iter()
                        .map(|absence| absence.name().to_owned())
                        .collect()
                })
                .unwrap_or_default(),
            groups: last.map_or(0, |last| last.groups),
            durations_kept: last.map_or(0, |last| last.durations_kept),
            loops_interrupted: last.map_or(0, |last| last.loops_interrupted),
            participants: if topology.hardware_threads_told() {
                String::new()
            } else {
                HARDWARE_THREADS_NOT_TOLD.to_owned()
            },
            room_bytes: diagnosis.measure_room_bytes,
        },
    }
}

/// A class as the commands write it.
fn class_name(class: ThreadClass) -> String {
    class.name().to_owned()
}

/// A class read back as the commands write it: its name, `differs:<name>`, or `not_readable`.
fn read_back_name(read_back: ReadBack) -> String {
    match read_back {
        ReadBack::Exact(class) => class.name().to_owned(),
        ReadBack::Differs(class) => format!("differs:{}", class.name()),
        ReadBack::NotReadable => "not_readable".to_owned(),
    }
}

/// A placement as the commands write it.
fn pin_name(pin: PinState) -> String {
    match pin {
        PinState::NotAsked => "not_asked".to_owned(),
        PinState::Placed => "placed".to_owned(),
        PinState::Refused(refusal) => format!("refused:{}", refusal.name()),
        PinState::ReleaseRefused(refusal) => format!("release_refused:{}", refusal.name()),
    }
}

/// The role of a thread as the commands write it.
fn kind_name(kind: ThreadKind) -> String {
    match kind {
        ThreadKind::Worker(family) => format!("worker:{}", family.name()),
        ThreadKind::WaitedWorker => format!("worker:{}", crate::participant::WAITED_ROLE),
        ThreadKind::Attached(AttachedRole::Conductor) => "attached:conductor".to_owned(),
        ThreadKind::Attached(AttachedRole::Main) => "attached:main".to_owned(),
        ThreadKind::Attached(AttachedRole::Participant(name)) => format!("attached:{name}"),
        ThreadKind::Dedicated(DedicatedRole::Service) => "dedicated:service".to_owned(),
        ThreadKind::Dedicated(DedicatedRole::Peripheral { clock: false }) => {
            "dedicated:peripheral".to_owned()
        }
        ThreadKind::Dedicated(DedicatedRole::Peripheral { clock: true }) => {
            "dedicated:peripheral_clock".to_owned()
        }
        ThreadKind::Timekeeper => "timekeeper".to_owned(),
        ThreadKind::Preparation(set) => {
            format!("{}:{}", crate::preparation::PREPARATION_NAME, set.name())
        }
    }
}

/// A thread of the scheduler, as `task.thread.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.thread", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadEntry {
    /// Its place in the list of the threads: what `task.thread.class_refused` names it by.
    pub place: u64,
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its role: `worker:frame`, `attached:main`, `dedicated:peripheral_clock`,
    /// `preparation:loading_screen`…
    #[reflect(trusted)]
    pub role: String,
    /// The class asked.
    #[reflect(trusted)]
    pub requested: String,
    /// The class read back.
    #[reflect(trusted)]
    pub read_back: String,
    /// `ok`, or `refused` when the system took another class.
    #[reflect(trusted)]
    pub state: String,
    /// Its stack, when the scheduler made it.
    pub stack_bytes: Option<u64>,
    /// `during_frame` when it occupies a core during the frame, `yielding` when it runs during the
    /// image at the lowest and yields to every worker (a helper of preparation in play),
    /// `sleeping` otherwise.
    #[reflect(trusted)]
    pub occupancy: String,
    /// Its place among the participants, when it runs tasks.
    pub participant: Option<u64>,
    /// Whether it was fixed to its units, and why not.
    #[reflect(trusted)]
    pub pinned: String,
    /// Whether the timer slack asked for it was refused.
    pub slack_refused: bool,
    /// Why the system refused the class asked (`unavailable_on_platform`, `not_permitted`,
    /// `system_failed`, `taken_lower` when it took a lower class); empty when it took the
    /// class asked: a refusal always says why.
    #[reflect(trusted)]
    pub refusal: String,
    /// The class taken instead of a real-time class of sound refused; empty for none.
    #[reflect(trusted)]
    pub fallback: String,
    /// The module that opened it; empty for a thread of no module.
    #[reflect(trusted)]
    pub module: String,
    /// The life of that module that opened it: the number of its switch-on.
    pub life: Option<u64>,
    /// Its index among the threads of its name (a window, an output, a device), when it was
    /// opened as one of several.
    pub index: Option<u64>,
}

impl ThreadEntry {
    /// The entry of `record`, at `place` in the list of the threads, opened as `opened` says.
    fn of(place: usize, record: &ThreadRecord, opened: Opened) -> Self {
        Self {
            module: opened
                .owner
                .map(|owner| String::from(owner.module.0))
                .unwrap_or_default(),
            life: opened.owner.map(|owner| u64::from(owner.instance)),
            index: opened.index.map(u64::from),
            place: u64::try_from(place).unwrap_or(u64::MAX),
            name: record.name.clone(),
            role: kind_name(record.kind),
            requested: class_name(record.requested),
            read_back: read_back_name(record.read_back),
            state: match record.state {
                ThreadState::Ok => "ok",
                ThreadState::Refused => "refused",
            }
            .to_owned(),
            stack_bytes: record.stack_bytes.map(wide),
            occupancy: match record.occupancy {
                CoreOccupancy::DuringFrame => "during_frame",
                CoreOccupancy::Sleeping => "sleeping",
                CoreOccupancy::Yielding => "yielding",
            }
            .to_owned(),
            participant: record.participant.map(|place| wide(place.0)),
            pinned: pin_name(record.pinned),
            slack_refused: record.slack_refused,
            refusal: record
                .refusal
                .map(|refusal| refusal.name())
                .unwrap_or_default()
                .to_owned(),
            fallback: record.fallback.map(class_name).unwrap_or_default(),
        }
    }
}

/// What `task.thread.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.thread_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadList {
    /// The threads made or attached by the scheduler.
    pub threads: Vec<ThreadEntry>,
}

/// `task.thread.list`, read off the frame.
pub(crate) fn threads_of(scheduler: &Scheduler) -> ThreadList {
    ThreadList {
        threads: scheduler
            .shared
            .threads
            .list_with_places()
            .iter()
            .map(|(place, record, opened)| ThreadEntry::of(*place, record, *opened))
            .collect(),
    }
}

/// A participant, as `task.worker.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.worker", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerEntry {
    /// Its place among the participants.
    pub participant: u64,
    /// `frame`, `service`, `waited` (a waited worker of the service family,
    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`),
    /// `attached` or `main`.
    #[reflect(trusted)]
    pub role: String,
    /// `running` a task; `asleep`, its bit posed among the sleepers of a family; `searching`,
    /// a worker awake without a task; `idle`, an attached thread awake without a task (in its
    /// own code, or searching in a wait or a pump); or `leaving`.
    #[reflect(trusted)]
    pub state: String,
    /// Its domain of cache, when it knows it.
    pub domain: Option<u32>,
    /// The class asked, when its thread is listed.
    #[reflect(trusted)]
    pub requested: String,
    /// The class read back.
    #[reflect(trusted)]
    pub read_back: String,
    /// Whether it was fixed to its units.
    #[reflect(trusted)]
    pub pinned: String,
    /// The memory of its queues, in bytes.
    pub queue_bytes: u64,
    /// Its counters.
    pub counters: Vec<CounterValue>,
    /// The panics the frontier of a worker in this place caught: `application`, taken up — the
    /// worker went on — unless `task.panic.on_system` is `stop`; `engine`, of the engine or of
    /// a site no guard covers, never taken up — the worker left. Always counted.
    pub worker_panics: Vec<CounterValue>,
    /// The number of the last priming task it played, every one before it played or gone.
    pub last_priming: u64,
    /// Whether a request of priming waits for it.
    pub priming_asked: bool,
    /// A worker: whether it made what it keeps — its arena and the cache of its graphs —, which
    /// it does at its birth, before it poses its class (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`); `false`
    /// for a worker a loaded machine keeps off the cores since its birth. `None` for an attached
    /// thread.
    pub provisioned: Option<bool>,
}

/// What `task.worker.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.worker_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerList {
    /// The participants.
    pub workers: Vec<WorkerEntry>,
    /// The waited workers alive and not leaving.
    pub waited_workers: u32,
    /// Why none runs, when none does: `no_service_worker`, `none_asked`,
    /// `service_class_not_below`, `no_thread`, `class_refused` or
    /// `waiting_for_a_higher_creator`; empty while one runs.
    #[reflect(trusted)]
    pub waited_absent: String,
    /// Whether more waited workers are asked than run, their growth waiting for an application
    /// of `task.*` from a thread at `task.waited_class` or above (`waiting_for_a_higher_creator`,
    /// said even while one runs).
    pub waited_growth_waits: bool,
    /// The waited workers that came into their turns since the start — once their first take
    /// ended —, each counted once in its life, never taken back: what the start waits for, within
    /// `task.service.start_wait_ms`
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub waited_entered: u32,
}

/// The role of an occupant.
fn occupant_name(occupant: Occupant) -> Option<&'static str> {
    match occupant {
        Occupant::Free => None,
        Occupant::FrameWorker => Some(Family::Frame.name()),
        Occupant::ServiceWorker => Some(Family::Service.name()),
        Occupant::AttachedParticipant => Some("attached"),
        Occupant::AttachedMain => Some("main"),
        Occupant::WaitedWorker => Some(crate::participant::WAITED_ROLE),
        Occupant::PreparationHelper => Some(crate::preparation::PREPARATION_NAME),
    }
}

/// The entry of the participant at `place`, with its thread when it is listed; `asleep` when
/// its bit is posed among the sleepers of a family; `panics`, those the frontier of a worker in
/// that place caught.
fn worker_entry(
    place: usize,
    slot: &ParticipantSlot,
    role: &str,
    thread: Option<&ThreadRecord>,
    asleep: bool,
    panics: [u64; PanicSource::ALL.len()],
) -> WorkerEntry {
    let state = &slot.state;
    let domain = state.domain.load(Ordering::Relaxed);
    // A place of a queue holds a reference of a task, in the atomic word of the queue.
    let entry_bytes = wide(size_of::<<Hardware as Atomics>::I64>());
    let worker = matches!(
        slot.occupant(),
        Occupant::FrameWorker | Occupant::ServiceWorker | Occupant::WaitedWorker
    );
    let (last_priming, priming_asked) = crate::priming::of_participant(slot);
    WorkerEntry {
        participant: wide(place),
        role: role.to_owned(),
        state: if state.departure_asked() {
            "leaving"
        } else if state.running.load(Ordering::Acquire) != 0 {
            "running"
        } else if asleep {
            "asleep"
        } else if worker {
            "searching"
        } else {
            "idle"
        }
        .to_owned(),
        domain: (domain != crate::participant::NO_DOMAIN).then_some(domain),
        requested: thread.map_or_else(String::new, |record| class_name(record.requested)),
        read_back: thread.map_or_else(String::new, |record| read_back_name(record.read_back)),
        pinned: thread.map_or_else(String::new, |record| pin_name(record.pinned)),
        queue_bytes: slot
            .queues
            .iter()
            .map(|queue| wide(queue.capacity()).saturating_mul(entry_bytes))
            .sum(),
        counters: counter_values(|counter| slot.counters.get(counter)),
        worker_panics: panic_values(panics),
        last_priming,
        priming_asked,
        provisioned: worker.then(|| state.provisioned.load(Ordering::Acquire) != 0),
    }
}

/// `task.worker.list`, read off the frame: the participants of `family`, or all.
pub(crate) fn workers_of(scheduler: &Scheduler, family: Option<Family>) -> WorkerList {
    let waited_workers = scheduler.shared.occupants_staying(Occupant::WaitedWorker);
    let threads = scheduler.thread_list();
    let slots = &scheduler.shared.slots;
    // The thread of each place, found in one pass rather than once per place.
    let mut thread_of: Vec<Option<&ThreadRecord>> = vec![None; slots.len()];
    // Backwards, so that the first record of a place is the one kept.
    for record in threads.iter().rev() {
        if let Some(found) = record
            .participant
            .and_then(|index| thread_of.get_mut(index.0))
        {
            *found = Some(record);
        }
    }
    // The sleepers of each family and the waited workers asleep, in one walk of each mask
    // rather than once per place.
    let mut asleep = vec![false; slots.len()];
    let sleep = &scheduler.shared.sleep;
    for sleepers in sleep.sleepers.iter().chain([&sleep.waited_sleepers]) {
        sleepers.each_from(0, usize::MAX, Within::All, |place| {
            if let Some(found) = asleep.get_mut(place) {
                *found = true;
            }
            true
        });
    }
    WorkerList {
        workers: slots
            .iter()
            .zip(thread_of)
            .zip(asleep)
            .enumerate()
            .filter_map(|(place, ((slot, thread), asleep))| {
                let occupant = slot.occupant();
                let role = occupant_name(occupant)?;
                (family.is_none() || occupant.family() == family).then(|| {
                    let panics = scheduler.shared.signals.worker_panics(place);
                    worker_entry(place, slot, role, thread, asleep, panics)
                })
            })
            .collect(),
        waited_workers,
        waited_absent: if waited_workers == 0 {
            scheduler.shared.waited_absence().name().to_owned()
        } else {
            String::new()
        },
        waited_growth_waits: scheduler.shared.waited_growth_waits.load(Ordering::Acquire),
        waited_entered: scheduler.shared.waited_entered.load(Ordering::Acquire),
    }
}

/// A slot of graph, as `task.graph.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_slot", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphEntry {
    /// The slot, `<index>v<generation>`: what `task.graph.get` takes.
    #[reflect(trusted)]
    pub slot: String,
    /// The name of the graph.
    #[reflect(trusted)]
    pub name: String,
    /// The version of the body installed.
    pub version: u64,
    /// Its nodes.
    pub nodes: u32,
    /// Whether a run of it is in flight.
    pub run_in_flight: bool,
}

/// What `task.graph.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphList {
    /// The slots that hold a graph.
    pub graphs: Vec<GraphEntry>,
}

/// `task.graph.list`, read off the frame: a body held an instant by an installation reads as
/// no graph.
pub(crate) fn graphs_of(scheduler: &Scheduler) -> GraphList {
    let mut graphs = Vec::new();
    scheduler.shared.graphs.each_body(|slot, state, body| {
        graphs.push(GraphEntry {
            slot: slot_text(slot),
            name: body.name.to_owned(),
            version: state.version.load(Ordering::Acquire),
            nodes: t3dd_base::saturated_u32(body.nodes.len()),
            run_in_flight: state.run.busy.load(Ordering::Acquire),
        });
    });
    GraphList { graphs }
}

/// A node of a graph, as `task.graph.get` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_node", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeEntry {
    /// Its rank.
    pub rank: u32,
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// `parallel`, `exclusive` or `milestone`.
    #[reflect(trusted)]
    pub kind: String,
    /// Its band.
    #[reflect(trusted)]
    pub band: String,
    /// `system` or `template`.
    #[reflect(trusted)]
    pub origin: String,
    /// `required` or `free`.
    #[reflect(trusted)]
    pub determinism: String,
    /// Its GPU version, declared and never chosen in this version.
    pub gpu_variant: Option<u32>,
    /// The keys it reads.
    pub reads: Vec<u32>,
    /// The keys it writes.
    pub writes: Vec<u32>,
    /// Its successors, by rank.
    pub successors: Vec<u32>,
    /// What it kept of its plans and its runs, its fields among those of the node.
    #[reflect(flatten)]
    pub activity: NodeActivity,
}

/// What `task.graph.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphReport {
    /// The slot.
    #[reflect(trusted)]
    pub slot: String,
    /// `task.node_timing` now: whether the next run times every batch and every exclusive
    /// node. When off, the overruns and the learnt cost come from one batch in
    /// `task.cost_sample_period`.
    pub node_timing: bool,
    /// Whether the last run ended of the graph installed was timed (`task.node_timing` as it
    /// read it at its start), read from the times of its nodes: given only then. False for a
    /// graph that has not ended a run since its installation, and for a graph without nodes,
    /// whose run timed nothing. It may differ from `node_timing`, changed since. A reading
    /// made while a run ends may mix its nodes with those of the run before; the next reading
    /// is whole.
    pub last_run_timed: bool,
    /// The nodes, by rank.
    pub nodes: Vec<NodeEntry>,
}

impl NodeEntry {
    /// The entry of `node`.
    fn of(node: &NodeReading) -> Self {
        Self {
            rank: node.rank.0,
            name: node.name.to_owned(),
            module: module_name(node.module),
            kind: node.kind.to_owned(),
            band: band_name(node.band),
            origin: match node.origin {
                NodeOrigin::System => "system",
                NodeOrigin::Template => "template",
            }
            .to_owned(),
            determinism: match node.determinism {
                Determinism::Required => "required",
                Determinism::Free => "free",
            }
            .to_owned(),
            gpu_variant: node.gpu_variant.map(|variant| variant.0),
            reads: node.access.reads().iter().map(|key| key.0).collect(),
            writes: node.access.writes().iter().map(|key| key.0).collect(),
            successors: node.successors.iter().map(|next| next.0).collect(),
            activity: node.activity,
        }
    }
}

/// A module as the commands write it.
fn module_name(module: ModuleName) -> String {
    module.0.to_owned()
}

/// A band as the commands write it.
fn band_name(band: Band) -> String {
    band.name().to_owned()
}

/// `task.graph.get`, read off the frame.
///
/// # Errors
///
/// `task.unknown_graph`; `task.graph_busy` while an installation holds the body.
pub(crate) fn graph_of(scheduler: &Scheduler, slot: GraphSlot) -> Result<GraphReport, GraphError> {
    let nodes = scheduler.graph_nodes(slot)?;
    Ok(GraphReport {
        slot: slot_text(slot),
        node_timing: node_timing_on(scheduler),
        // Read from the times of the nodes this reading gives: a timed run gives every node
        // a time (0 for one that did not run), one not timed none, a body just installed none
        // either. The end of a run writes them one by one: a reading that falls in it may
        // mix two runs, with no promise of a whole one.
        last_run_timed: nodes.iter().any(|node| node.activity.last_run_ns.is_some()),
        nodes: nodes.iter().map(NodeEntry::of).collect(),
    })
}

/// A lane, as `task.lane.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.lane", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its band.
    #[reflect(trusted)]
    pub band: String,
    /// Its places and its elements, their fields among those of the lane.
    #[reflect(flatten)]
    pub activity: LaneActivity,
}

/// What `task.lane.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.lane_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneList {
    /// The lanes open.
    pub lanes: Vec<LaneEntry>,
}

/// `task.lane.list`.
pub(crate) fn lanes_of(scheduler: &Scheduler) -> LaneList {
    LaneList {
        lanes: scheduler
            .lane_list()
            .iter()
            .map(|lane: &LaneReading| LaneEntry {
                name: lane.name.to_owned(),
                band: band_name(lane.band),
                activity: lane.activity,
            })
            .collect(),
    }
}

/// A timer, as `task.timer.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.timer", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimerEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The task it runs.
    #[reflect(trusted)]
    pub task: String,
    /// Its next due, in nanoseconds of the clock of the scheduler.
    pub next_due_ns: u64,
    /// Its period, in nanoseconds; none for one due.
    pub period_ns: Option<u64>,
    /// Its tolerance, in nanoseconds.
    pub tolerance_ns: u64,
}

/// What `task.timer.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.timer_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimerList {
    /// The timers armed.
    pub timers: Vec<TimerEntry>,
}

/// `task.timer.list`.
pub(crate) fn timers_of(scheduler: &Scheduler) -> TimerList {
    TimerList {
        timers: scheduler
            .timer_list()
            .iter()
            .map(|timer: &TimerReading| TimerEntry {
                name: timer.name.to_owned(),
                module: module_name(timer.module),
                task: timer.task.to_owned(),
                next_due_ns: timer.next_due.0,
                period_ns: timer.period.map(|period| period.0),
                tolerance_ns: timer.tolerance.0,
            })
            .collect(),
    }
}

#[cfg(test)]
mod answers_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_topology::test_support::TEST_CORES;

    /// Two panics of the application taken up on the one worker of frame: `task.worker.list`
    /// counts them on that worker, and `task.status` sums them, the counters off or not.
    #[test]
    fn worker_panics_are_listed() -> Result<(), crate::participant::TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.counters = false;
        let scheduler = Scheduler::start(&config, &topology)?;
        let mut me =
            scheduler.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
        for _ in 0..2 {
            let handle = scheduler.spawn_boxed(
                Band::Frame,
                crate::fixed::TaskTraits::default(),
                Box::new(|_| panic!("a task of the test panics")),
            )?;
            assert_eq!(
                me.wait_task(handle),
                Err(crate::participant::TaskError::TaskPanicked)
            );
        }
        let counts = |values: &[CounterValue]| -> Vec<(String, u64)> {
            values
                .iter()
                .map(|value| (value.name.clone(), value.value))
                .collect()
        };
        let expected = vec![("application".to_owned(), 2), ("engine".to_owned(), 0)];
        // The waiter is woken as the guard of the task falls, before the frontier counts.
        assert!(crate::participant::until(|| counts(
            &status_of(&scheduler).worker_panics
        ) == expected));
        let listed = workers_of(&scheduler, Some(Family::Frame));
        let [worker] = listed.workers.as_slice() else {
            panic!("one worker of frame: {:?}", listed.workers);
        };
        assert_eq!(counts(&worker.worker_panics), expected);
        Ok(())
    }

    /// The state of the capture lives on the thread that panics: this test, on its own
    /// thread with its own switch, never meets the switch of a scheduler another test starts.
    #[test]
    fn a_panic_leaves_its_stack_when_capture_is_on() {
        install_panic_hook();
        let switch = Arc::new(AtomicBool::new(true));
        capture_for_this_thread(Some(&switch));
        let caught = std::panic::catch_unwind(|| panic!("a panic of the test"));
        assert!(caught.is_err());
        assert!(
            take_panic_stack().is_some(),
            "the stack of the panic is kept"
        );
        assert!(take_panic_stack().is_none(), "taken once");
        // A stack not taken does not outlive the next panic, captured or not.
        let caught = std::panic::catch_unwind(|| panic!("a panic of the test"));
        assert!(caught.is_err());
        switch.store(false, Ordering::Relaxed);
        let caught = std::panic::catch_unwind(|| panic!("a panic of the test"));
        assert!(caught.is_err());
        assert!(take_panic_stack().is_none(), "nothing captured when off");
        // A thread of no scheduler: its panics are left alone.
        switch.store(true, Ordering::Relaxed);
        capture_for_this_thread(None);
        let caught = std::panic::catch_unwind(|| panic!("a panic of the test"));
        assert!(caught.is_err());
        assert!(take_panic_stack().is_none(), "not a thread of a scheduler");
    }

    #[test]
    fn a_word_names_a_node_of_one_body() {
        let most_slot = crate::graph::MOST_GRAPHS - 1;
        let most_node = crate::graph::MOST_NODES;
        for (slot, version, node) in [(0, 0, 0), (7, 3, 9), (most_slot, u64::MAX, most_node)] {
            assert_eq!(
                word_node(node_word(slot, version, node)),
                (slot, version_bits(version), node)
            );
        }
        assert_ne!(node_word(7, 3, 9), node_word(7, 4, 9), "another body");
    }

    /// A machine of `levels` levels of four cores, given.
    fn machine(levels: &[&'static str]) -> CpuTopology {
        let levels: Vec<(&str, u16)> = levels.iter().map(|&label| (label, 4)).collect();
        t3dd_topology::test_support::levels_machine(&levels)
    }

    /// The list of the threads says, for a thread a module opened, the module, its life and
    /// its index; nothing for a thread of no module.
    #[test]
    fn listed_threads_say_their_module_life_and_index() {
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = match Scheduler::start(&config, &machine(&["Performance"])) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let spec = crate::threads::DedicatedSpec::sleeping_service("test-window");
        let owner = crate::threads::TaskOwner {
            module: ModuleName("window"),
            instance: 4,
        };
        let opened = scheduler.task_opener().spawn_dedicated_indexed_for(
            owner,
            spec,
            2,
            Box::new(|context| {
                while !context.should_stop() {
                    std::thread::yield_now();
                }
            }),
        );
        let thread = match opened {
            Ok(thread) => thread,
            Err(error) => panic!("{error}"),
        };
        let list = threads_of(&scheduler);
        let said = |entry: &ThreadEntry| (entry.module.clone(), entry.life, entry.index);
        let window = list
            .threads
            .iter()
            .find(|entry| entry.name == "test-window-2")
            .map(said);
        assert_eq!(window, Some((String::from("window"), Some(4), Some(2))));
        assert!(
            list.threads
                .iter()
                .filter(|entry| entry.name != "test-window-2")
                .all(|entry| said(entry) == (String::new(), None, None)),
            "a thread of no module names none"
        );
        thread.request_stop();
        assert!(
            crate::participant::until(|| thread.is_finished()),
            "the thread asked to stop never ended"
        );
        let _ = scheduler.stop();
    }

    /// Whether the machine read differs from `current` is judged by `same_machine`, which
    /// `t3dd_topology` tests on a read topology and a given one alike.
    #[test]
    fn a_rereading_is_changed_only_by_what_it_would_push() {
        let rules = crate::commands::TaskRuleSettings::default().rules();
        let same = preview(
            &machine(&["performance"]),
            &machine(&["performance"]),
            0,
            &rules,
        );
        assert!(!same.changed && same.changes.is_empty());
        let other = preview(
            &machine(&["performance"]),
            &machine(&["performance", "efficiency"]),
            0,
            &rules,
        );
        assert!(other.changed);
        assert!(
            other
                .changes
                .iter()
                .any(|change| change.starts_with("levels in use"))
        );
    }

    /// The hook counts the panic before the hook that was there runs: that one may take the lock of
    /// the stacks too.
    #[test]
    fn a_panic_is_in_the_hook_until_the_earlier_hook_ends() {
        let mut seen = false;
        in_the_hook(|| seen = panic_in_the_hook());
        assert!(seen, "the pump could resolve while the earlier hook waits");
    }

    /// Three stacks kept for the same place, no pump between them: one stays, the last, in the
    /// room reserved at the creation; the pump takes it and leaves the list empty, its room kept.
    #[test]
    fn a_place_keeps_one_stack_for_the_pump() {
        const PLACES: usize = 2;
        let signals = TaskSignals::new(&SchedulerConfig::default(), PLACES);
        let kept = |stack| WorkerStack {
            place: 1,
            family: Some(Family::Frame),
            stack,
        };
        signals.keep_worker_stack(kept(Backtrace::disabled()));
        signals.keep_worker_stack(kept(Backtrace::disabled()));
        signals.keep_worker_stack(kept(Backtrace::force_capture()));
        assert_eq!(signals.worker_stacks_left(), 1);
        let taken = signals.take_worker_stack().map(|kept| kept.stack.status());
        assert_eq!(taken, Some(std::backtrace::BacktraceStatus::Captured));
        assert!(signals.take_worker_stack().is_none(), "taken once");
        assert_eq!(
            signals.worker_stacks.locked().capacity(),
            PLACES,
            "the list that keeps the stacks lost its room"
        );
    }

    /// The thread that stops and one that detaches after may both catch a panic: the one that
    /// writes the place of the stop keeps the other out until its write is whole, and both are
    /// counted. Fault posed: no lock held over the write — the place is open to another writer.
    #[test]
    fn two_threads_that_catch_a_panic_at_the_stop_write_its_place_in_turn() {
        const PLACES: usize = 2;
        let signals = TaskSignals::new(&SchedulerConfig::default(), PLACES);
        let write = || signals.stop_caught_panic("a destructor fails");
        std::thread::scope(|threads| {
            let held = t3dd_base::test_support::Lift::holding(&signals.hold_stop_writer);
            threads.spawn(write);
            assert!(
                crate::participant::until(|| signals.held_stop_writer.load(Ordering::Acquire)),
                "the first writer never took its turn"
            );
            assert!(
                signals.stop_panic_writer.try_lock().is_err(),
                "the place of the stop is open to a second writer during a write"
            );
            threads.spawn(write);
            drop(held);
        });
        let (count, word) = signals.read_stopping_panics();
        assert_eq!(count, 2);
        let kept = &signals.stopping_panic_kept[PLACES];
        assert_eq!(kept.written.load(Ordering::Relaxed), count);
        assert_eq!(kept.read(), (word, name_head("a destructor fails")));
    }
}
