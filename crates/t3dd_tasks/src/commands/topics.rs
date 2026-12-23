//! The topics of the domain `task` this lot emits (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md` §9,
//! « sujets »; §3.24 point 1; §3.25 point 3): `task.system_resumed`, by the command that
//! resumes a system; `task.throttled` and `task.unthrottled`, when the fact `cpu.throttled`
//! changes, by `ThrottleEvents`, which the facade calls at its service point with the reading
//! it takes there for the fact (no reading of more).
//!
//! The topics of the state of the scheduler (`task.system_suspended`,
//! `task.thread.class_refused`, `task.topology.changed`, `task.workers.changed`,
//! `task.batch_overran`, `task.run.failed`, `task.graph.installed`, `task.worker_panicked`,
//! `task.overflowed`, `task.step_overran`) by `TaskEvents`, the pump the facade calls at its
//! service point (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5).
//!
//! An event carries fixed words (`t3dd_command::EVENT_PAYLOAD_WORDS`), never a text nor a
//! heap: a name travels as the first bytes of the hash of its text; the client reads the rest
//! by a command (`task.status`, `task.topology.get`).

use core::sync::atomic::Ordering;
use std::backtrace::Backtrace;

use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_command::{EVENT_PAYLOAD_WORDS, EventPayload, InvocationId, Registry, TopicDecl, TopicId};

use super::declared::{
    BATCH_OVERRAN, CLASS_REFUSED, GRAPH_INSTALLED, OVERFLOWED, PRIMING_FAILED, PRIMING_PLAYED,
    RUN_FAILED, STEP_OVERRAN, SYSTEM_RESUMED, SYSTEM_SUSPENDED, THROTTLED, TOPOLOGY_CHANGED,
    UNTHROTTLED, WORKER_PANICKED, WORKERS_CHANGED,
};
use t3dd_collections::name_head;

use crate::diagnostics::{Signal, panic_kind_parts, version_bits, wide, word_node};
use crate::graph::{NodeState, SuspendedSystem};
use crate::participant::{Scheduler, Shared, ThrottleReading, put_cell};
use crate::priming::PrimingEnd;

/// The words of `task.system_resumed` for `system`.
pub(crate) fn system_words(system: &SuspendedSystem) -> EventPayload {
    [
        u64::from(system.slot.index),
        system.slot.generation,
        u64::from(system.node.0),
        name_head(system.name),
        name_head(system.module.0),
        0,
    ]
}

/// Emits `task.system_resumed` for `system`: a lookup of the topic, on the path of the command.
pub(crate) fn system_resumed(registry: &Registry, system: &SuspendedSystem) {
    if let Some(topic) = registry.topic(SYSTEM_RESUMED.name) {
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            system_words(system),
        );
    }
}

/// The bits of a real, 0 when absent.
fn real_word(value: Option<f64>) -> u64 {
    value.map_or(0, f64::to_bits)
}

/// Fixed (format): the word of the event of the probe when the class of the main thread says
/// nothing.
const MAIN_THREAD_SAYS_NOTHING: u64 = 0;
/// Fixed (format): the word of the event of the probe when the class of the main thread says
/// it is not bridled.
const MAIN_THREAD_SAYS_NO: u64 = 1;
/// Fixed (format): the word of the event of the probe that says the class of the main thread
/// says it is bridled.
const MAIN_THREAD_SAYS_YES: u64 = 2;

/// Fixed (format): the words of a node in the event of a system: its name, its module, its
/// step of suspension and its longest batch.
const NODE_WORDS: usize = 4;

/// The words of `task.throttled` and `task.unthrottled` for `reading`.
pub(crate) fn throttle_words(reading: &ThrottleReading) -> EventPayload {
    [
        real_word(reading.last_ratio),
        reading.age.map_or(0, |age| age.0),
        real_word(reading.slowdown_factor),
        real_word(reading.level_ratio),
        match reading.main_thread_says {
            None => MAIN_THREAD_SAYS_NOTHING,
            Some(false) => MAIN_THREAD_SAYS_NO,
            Some(true) => MAIN_THREAD_SAYS_YES,
        },
        0,
    ]
}

/// What the facade keeps to emit `task.throttled` and `task.unthrottled`: the topics, found
/// once, and the last known value of the fact. It reads nothing itself: the facade gives it
/// the reading it takes at its service point for the fact `cpu.throttled` (§3.25 point 3), so
/// the topics cost one comparison when nothing changes, and allocate nothing.
pub struct ThrottleEvents {
    throttled: Option<TopicId>,
    unthrottled: Option<TopicId>,
    known: Option<bool>,
}

impl ThrottleEvents {
    /// The topics of `registry`; the fact starts unknown.
    pub fn new(registry: &Registry) -> Self {
        Self {
            throttled: registry.topic(THROTTLED.name),
            unthrottled: registry.topic(UNTHROTTLED.name),
            known: None,
        }
    }

    /// Takes the reading of the probe: emits `task.throttled` when the fact turns true,
    /// `task.unthrottled` when it turns false after being true. An absent fact (the probe
    /// blocked or silent for a while) emits nothing and forgets nothing: the next value read
    /// is compared with the last one known. Whether an event was emitted.
    pub fn observe(&mut self, registry: &Registry, reading: &ThrottleReading) -> bool {
        let Some(now) = reading.throttled else {
            return false;
        };
        let before = self.known.replace(now);
        let topic = match (before, now) {
            (Some(true), true) | (None | Some(false), false) => return false,
            (None | Some(false), true) => self.throttled,
            (Some(true), false) => self.unthrottled,
        };
        topic.is_some_and(|topic| {
            registry.emit(
                topic,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                throttle_words(reading),
            )
        })
    }
}

/// A topic of the state of the scheduler the pump emits (§9, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5), in the
/// order of its places.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StateTopic {
    /// A signal of the scheduler.
    Signal(Signal),
    /// The tokens a full shelf refused (`task.overflowed`): the counter of the jobs.
    Overflowed,
    /// A step of a job past its budget (`task.step_overran`): the counter of the jobs.
    StepOverran,
}

/// Fixed (structure): the topics of the pump, with their declarations: a topic renamed is
/// renamed here too.
static STATE_TOPICS: [(StateTopic, &TopicDecl); 10] = [
    (
        StateTopic::Signal(Signal::SystemSuspended),
        &SYSTEM_SUSPENDED,
    ),
    (StateTopic::Signal(Signal::ClassRefused), &CLASS_REFUSED),
    (
        StateTopic::Signal(Signal::TopologyChanged),
        &TOPOLOGY_CHANGED,
    ),
    (StateTopic::Signal(Signal::WorkersChanged), &WORKERS_CHANGED),
    (StateTopic::Signal(Signal::BatchOverran), &BATCH_OVERRAN),
    (StateTopic::Signal(Signal::RunFailed), &RUN_FAILED),
    (StateTopic::Signal(Signal::GraphInstalled), &GRAPH_INSTALLED),
    (StateTopic::Signal(Signal::WorkerPanicked), &WORKER_PANICKED),
    (StateTopic::Overflowed, &OVERFLOWED),
    (StateTopic::StepOverran, &STEP_OVERRAN),
];

impl StateTopic {
    /// Whether its events are spaced by `task.overflow_report_interval_ms`: overflows and
    /// overruns, which may come at every image. Spaced per topic, not per name: a table per
    /// name would allocate (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13).
    const fn spaced(self) -> bool {
        matches!(
            self,
            Self::Overflowed | Self::StepOverran | Self::Signal(Signal::BatchOverran)
        )
    }
}

/// The pump of the topics of the state of the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5): the facade
/// makes it once, after the freeze of the registry, and calls `observe` at each of its service
/// points. For each topic it compares a counter of generations with the last one it saw: one
/// atomic read per topic when nothing changed, no lock, no allocation. Changes that come
/// together are told once, with the last one's words; the overflows and the overruns at most
/// once per `task.overflow_report_interval_ms` each. It also writes to the journal the stacks
/// of the panics captured since its last call, their symbols resolved here, off the frame
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13). The ends of the priming tasks — played by every thread counted,
/// failed — are told once each: one read of a counter while none waits (§3.11).
pub struct TaskEvents {
    topics: [Option<TopicId>; STATE_TOPICS.len()],
    primed: Option<TopicId>,
    priming_failed: Option<TopicId>,
    seen: [u64; STATE_TOPICS.len()],
    told_at: [Option<Nanos>; STATE_TOPICS.len()],
    stacks_seen: u64,
}

impl TaskEvents {
    /// The topics of `registry`; what `scheduler` already did is not told.
    pub fn new(registry: &Registry, scheduler: &Scheduler) -> Self {
        let mut events = Self {
            topics: STATE_TOPICS.map(|(_, decl)| registry.topic(decl.name)),
            primed: registry.topic(PRIMING_PLAYED.name),
            priming_failed: registry.topic(PRIMING_FAILED.name),
            seen: [0; STATE_TOPICS.len()],
            told_at: [None; STATE_TOPICS.len()],
            stacks_seen: 0,
        };
        let counts = scheduler.shared.jobs.overflow_counts();
        for (at, (topic, _)) in STATE_TOPICS.iter().enumerate() {
            events.seen[at] = generation(scheduler, *topic, counts).0;
        }
        events
    }

    /// Emits what changed since the last call, and writes the stacks captured. The events
    /// emitted.
    pub fn observe(&mut self, registry: &Registry, scheduler: &Scheduler) -> u32 {
        let shared = &scheduler.shared;
        // The stacks are resolved only where no image and no run of a frame band is in flight:
        // the standard library takes for it the lock its capture takes. A run of the background
        // does not delay them: a worker of service that panics meanwhile waits for one stack at
        // most (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 15). Seen only once every one is written.
        let kept = shared.signals.stacks_kept();
        if kept != self.stacks_seen
            && write_panic_stacks(scheduler, || stacks_may_resolve(shared)) == StacksLeft::None
        {
            self.stacks_seen = kept;
        }
        let counts = shared.jobs.overflow_counts();
        let interval = shared.signals.report_interval();
        // The clock is read only when a spaced topic changed.
        let mut now = None;
        let mut emitted = 0;
        for (at, (topic, _)) in STATE_TOPICS.iter().enumerate() {
            let (count, word) = generation(scheduler, *topic, counts);
            if count == self.seen[at] {
                continue;
            }
            if topic.spaced() {
                let now = *now.get_or_insert_with(|| shared.clock.now());
                if self.told_at[at].is_some_and(|told| now.saturating_since(told).0 < interval.0) {
                    // Told within the interval: the change waits, counted, for the next one.
                    continue;
                }
                self.told_at[at] = Some(now);
            }
            self.seen[at] = count;
            let Some(id) = self.topics[at] else {
                continue;
            };
            if registry.subscribers(id) == 0 {
                continue;
            }
            let words = state_words(scheduler, *topic, count, word);
            if registry.emit(id, TrackId::MAIN, TickIndex(0), InvocationId::NONE, words) {
                emitted += 1;
            }
        }
        crate::priming::tell_ends(shared, |end| {
            let (topic, words) = priming_words(self.primed, self.priming_failed, &end);
            if let Some(id) = topic
                && registry.subscribers(id) > 0
                && registry.emit(id, TrackId::MAIN, TickIndex(0), InvocationId::NONE, words)
            {
                emitted += 1;
            }
        });
        emitted
    }
}

/// The topic and the words of the end of a priming task: `task.priming.played`, `{module, task,
/// number, threads}`; `task.priming.failed`, `{module, task, number, fault, participant,
/// panicked}` — the module, the task and the fault by the heads of the hashes of their texts,
/// panicked 1 for a panic.
fn priming_words(
    played: Option<TopicId>,
    failed: Option<TopicId>,
    end: &PrimingEnd,
) -> (Option<TopicId>, EventPayload) {
    match *end {
        PrimingEnd::Played {
            module,
            task,
            number,
            workers,
        } => (
            played,
            [
                name_head(module.0),
                name_head(task),
                number,
                u64::from(workers),
                0,
                0,
            ],
        ),
        PrimingEnd::Failed {
            module,
            task,
            number,
            code,
            participant,
            panicked,
        } => (
            failed,
            [
                name_head(module.0),
                name_head(task),
                number,
                name_head(code.as_str()),
                wide(participant),
                u64::from(panicked),
            ],
        ),
    }
}

/// What a writing of the stacks of panics left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StacksLeft {
    /// Every stack kept was written.
    None,
    /// A stack was refused: it stays where it is kept, and those after it.
    Refused,
    /// An installation held a body, whose stacks were not read.
    BodyHeld,
}

/// Whether the pump may resolve one more stack now: no image nor run of a frame band in flight,
/// and no thread inside the hook of panics, which takes the same lock.
fn stacks_may_resolve(shared: &Shared) -> bool {
    !shared.frame_in_flight() && !crate::diagnostics::panic_in_the_hook()
}

impl Scheduler {
    /// Writes to the journal the stacks of panics that still wait, once the scheduler stopped
    /// (`stop_here`): no service point comes any more. No image holds them now; a thread inside
    /// the hook of panics still goes first, waited for `limit` at most in all, so that a thread
    /// stuck there never holds the stop. The journal is drained before each stack, so that a
    /// ring never has to hold them all. The stacks left past `limit`, for the caller to tell: 0
    /// in an ordinary stop. The drop of the scheduler, after it, writes and tells none of them.
    pub fn write_last_stacks(&self, limit: t3dd_base::NanoDuration) -> usize {
        let clock = &self.shared.clock;
        let due = clock.now().saturating_add(limit);
        self.last_stacks_written.store(true, Ordering::Release);
        loop {
            let left = write_panic_stacks(self, || {
                let _drained = t3dd_journal::drain();
                !crate::diagnostics::panic_in_the_hook()
            });
            let wait = due.saturating_since(clock.now());
            if left == StacksLeft::None {
                return 0;
            }
            if wait.0 == 0 {
                return stacks_left(self);
            }
            match left {
                StacksLeft::Refused => {
                    crate::diagnostics::wait_out_the_hook(core::time::Duration::from_nanos(wait.0));
                }
                // Held for a swap of pointer only.
                _ => std::thread::yield_now(),
            }
        }
    }
}

/// The stacks of panics kept and not written, those of a body held left out.
fn stacks_left(scheduler: &Scheduler) -> usize {
    let shared = &scheduler.shared;
    let mut left = shared.signals.worker_stacks_left() + shared.graphs.kept_stacks_left();
    shared.graphs.each_body(|_, _, body| {
        left += body
            .state
            .iter()
            .filter(|state| keeps_a_stack(state))
            .count();
    });
    left
}

/// Whether the node of `state` keeps a stack. Its cell held is being written by a node that
/// panics, which counts its stack after.
fn keeps_a_stack(state: &NodeState) -> bool {
    state.stack.try_borrow().is_ok_and(|stack| stack.is_some())
}

/// Writes to the journal the stacks of panics the nodes keep, and lets them go: each line of
/// a stack a record, after the line of its panic. The symbols are resolved here, at the
/// service point, off the frame; only when a stack was kept since the last call.
/// `may_resolve` is asked before each stack, one resolution and one take of the lock of the
/// standard library each: once it refuses, the stacks left stay where they are kept.
/// What it left is read at the next call: nothing wakes the host for it, so that a task that
/// panics at each pass never keeps it out of its rest.
fn write_panic_stacks(scheduler: &Scheduler, mut may_resolve: impl FnMut() -> bool) -> StacksLeft {
    // The stacks of the panics the frontier of a worker caught; no more than there are now, so
    // that workers that panic without end never keep the pump.
    let signals = &scheduler.shared.signals;
    for _ in 0..signals.worker_stacks_left() {
        if !may_resolve() {
            return StacksLeft::Refused;
        }
        let Some(kept) = signals.take_worker_stack() else {
            break;
        };
        for line in kept.stack.to_string().lines() {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "the stack of the panic caught by the worker {} of the family {}: {}",
                kept.place,
                crate::diagnostics::family_name(kept.family),
                line
            );
        }
    }
    let graphs = &scheduler.shared.graphs;
    // The stacks of the bodies replaced since, kept by the table.
    for _ in 0..graphs.kept_stacks_left() {
        if !may_resolve() {
            return StacksLeft::Refused;
        }
        let Some(kept) = graphs.take_kept_stack() else {
            break;
        };
        write_stack(kept.node, &kept.stack);
    }
    let mut refused = false;
    let bodies_read = graphs.each_body(|_, _, body| {
        for (spec, state) in body.nodes.iter().zip(body.state.iter()) {
            if refused || !keeps_a_stack(state) {
                continue;
            }
            refused = !may_resolve();
            if !refused && let Some(stack) = put_cell(&state.stack, None) {
                write_stack(spec.name, &stack);
            }
        }
    });
    if refused {
        StacksLeft::Refused
    } else if bodies_read {
        StacksLeft::None
    } else {
        StacksLeft::BodyHeld
    }
}

/// Writes `stack`, of the panic of `node`, one line per record, its symbols resolved here.
fn write_stack(node: &str, stack: &Backtrace) {
    for line in stack.to_string().lines() {
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            "the stack of the panic of the node `{}`: {}",
            node,
            line
        );
    }
}

/// The counter of generations of `topic`, and the word of its last change; `counts`, the
/// counters of the jobs.
fn generation(scheduler: &Scheduler, topic: StateTopic, counts: (u64, u64)) -> (u64, u64) {
    match topic {
        StateTopic::Signal(signal) => scheduler.shared.signals.read(signal),
        StateTopic::Overflowed => (counts.0, 0),
        StateTopic::StepOverran => (counts.1, 0),
    }
}

/// The node of `word`, while the body it names is the one installed and not held by an
/// installation: the generation of its slot, its name, its module, its step of suspension and
/// its longest batch. `None` once another body took the slot: the event then names no node.
fn node_words(scheduler: &Scheduler, word: u64) -> Option<(u64, [u64; NODE_WORDS])> {
    let (index, version, node) = word_node(word);
    let state = scheduler.shared.graphs.slot(index)?;
    let body = state.body.try_borrow().ok()?;
    let body = body.as_ref()?;
    if version_bits(state.version.load(Ordering::Acquire)) != version {
        return None;
    }
    let at = usize::try_from(node).ok()?;
    let (spec, node_state) = (body.nodes.get(at)?, body.state.get(at)?);
    Some((
        state.reservation.load(Ordering::Acquire),
        [
            name_head(spec.name),
            name_head(spec.module.0),
            node_state.suspended_step.load(Ordering::Relaxed),
            node_state.longest_ns.load(Ordering::Relaxed),
        ],
    ))
}

impl Scheduler {
    /// The panics of the workers that stop the engine so far — `task.panic.on_system = stop`
    /// as their frontier caught them —: one atomic load.
    pub fn stopping_worker_panic_count(&self) -> u64 {
        self.shared.signals.stopping_panics()
    }

    /// The words of `task.worker_panicked` for the last panic of a worker that stops the engine,
    /// when one came since the count `seen` (`stopping_worker_panic_count`), which moves to the
    /// count the words end on; `None`, by one atomic load, when none came. Whether a panic stops
    /// the engine is the rule in force when its frontier caught it, never the one in force when
    /// the host reads it: a panic under `suspend` read after a change to `stop` is only passed.
    /// The last word is the count of the panics that stop the engine. The host reads it at each
    /// cycle of its loop, and its loop at rest is woken for it (`HostWake::WorkerPanicked`).
    ///
    /// The count and the words are read together: read again after the words, and all read
    /// again while they moved — a panic keeps its word and its head before its count, so a word
    /// that moved under a count that did not is a panic raised meanwhile —, so that the words
    /// name the panic the count ends on, or, for a panic whose word is written and whose count
    /// is not yet, that one, which the next read counts. The word and the head are the copy kept
    /// for the place the word names, by the panics of that place that stop the engine alone, both
    /// of one panic (`TaskSignals::stopping_panic_kept`): the one that raised the word read, or a
    /// later one of its place, never older; a panic of another place, or a second of the same
    /// place, that crosses it never lends its message nor its origin. A few atomic reads, read
    /// again only once per panic raised meanwhile; never waiting for a writer.
    pub fn stopping_worker_panic_since(&self, seen: &mut u64) -> Option<EventPayload> {
        let signals = &self.shared.signals;
        if signals.stopping_panics() == *seen {
            return None;
        }
        let mut read = signals.read_stopping_panics();
        loop {
            let (count, word) = read;
            let (kept, head) = signals.stopping_panic_kept(worker_panic_place(word));
            let words = worker_panic_words(kept, count, head);
            core::sync::atomic::fence(Ordering::Acquire);
            let again = signals.read_stopping_panics();
            if again == read {
                *seen = read.0;
                return Some(words);
            }
            read = again;
        }
    }
}

/// Fixed (format): the places of the words of `task.worker_panicked`, `{place, family, origin,
/// head of the message, panics so far}`, as the topic and the stop on a panic of a worker give
/// them.
pub const WORKER_PANIC_PLACE: usize = 0;
/// Fixed (format): see `WORKER_PANIC_PLACE`. The family is the rank of the family of the worker,
/// or `PREPARATION_FAMILY_WORD` for a helper of preparation (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
pub const WORKER_PANIC_FAMILY: usize = 1;
/// Fixed (format): see `WORKER_PANIC_PLACE`.
pub const WORKER_PANIC_ORIGIN: usize = 2;
/// Fixed (format): see `WORKER_PANIC_PLACE`.
pub const WORKER_PANIC_HEAD: usize = 3;
/// Fixed (format): see `WORKER_PANIC_PLACE`.
const WORKER_PANIC_COUNT: usize = 4;

/// The place of the worker the word of a panic names, out of every place when it passes them.
fn worker_panic_place(word: u64) -> usize {
    usize::try_from(t3dd_base::high_half(word)).unwrap_or(usize::MAX)
}

/// The words of `task.worker_panicked` for a panic whose word is `word`, the head of whose
/// message is `head`, after `count` panics.
fn worker_panic_words(word: u64, count: u64, head: u64) -> EventPayload {
    let [place, kind] = t3dd_base::pair_of_word(word);
    let (family, origin) = panic_kind_parts(kind);
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[WORKER_PANIC_PLACE] = u64::from(place);
    words[WORKER_PANIC_FAMILY] = u64::from(family);
    words[WORKER_PANIC_ORIGIN] = u64::from(origin);
    words[WORKER_PANIC_HEAD] = head;
    words[WORKER_PANIC_COUNT] = count;
    words
}

/// The words of `topic`, at its generation `count`, its last change `word`.
fn state_words(scheduler: &Scheduler, topic: StateTopic, count: u64, word: u64) -> EventPayload {
    match topic {
        StateTopic::Signal(Signal::SystemSuspended | Signal::BatchOverran | Signal::RunFailed) => {
            // `{slot, generation, node, name, module, step or longest batch}`; all but the slot
            // 0 once the graph was replaced: the event names no node.
            let (slot, _, rank) = word_node(word);
            let named = node_words(scheduler, word);
            let node = if named.is_some() { rank } else { 0 };
            let (generation, [name, module, step, longest]) = named.unwrap_or((0, [0; NODE_WORDS]));
            let last = if topic == StateTopic::Signal(Signal::SystemSuspended) {
                step
            } else {
                longest
            };
            [
                u64::from(slot),
                generation,
                u64::from(node),
                name,
                module,
                last,
            ]
        }
        StateTopic::Signal(Signal::ClassRefused) => {
            // `{thread, class asked, refusals}`: the thread by its `place` in
            // `task.thread.list`.
            let [place, class] = t3dd_base::pair_of_word(word);
            [u64::from(place), u64::from(class), count, 0, 0, 0]
        }
        StateTopic::Signal(Signal::WorkersChanged) => {
            // `{frame, service, blocking allowed, changes, waited}` (the waited workers,
            // `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 16).
            let [frame, service] = t3dd_base::pair_of_word(word);
            let counts = scheduler.worker_counts();
            [
                u64::from(frame),
                u64::from(service),
                u64::from(counts.blocking_allowed),
                count,
                u64::from(counts.waited),
                0,
            ]
        }
        StateTopic::Signal(Signal::GraphInstalled) => {
            // `{slot, generation, version}`.
            let version = scheduler
                .shared
                .graphs
                .slot(t3dd_base::saturated_u32_of(word))
                .map_or((0, 0), |state| {
                    (
                        state.reservation.load(Ordering::Acquire),
                        state.version.load(Ordering::Acquire),
                    )
                });
            [word, version.0, version.1, 0, 0, 0]
        }
        StateTopic::Signal(Signal::WorkerPanicked) => {
            // The word and the head of one panic of the place the word names: the one that
            // raised it, or a later one of its place.
            let (kept, head) = scheduler
                .shared
                .signals
                .worker_panic_kept(worker_panic_place(word));
            worker_panic_words(kept, count, head)
        }
        StateTopic::Signal(Signal::TopologyChanged) => [count, 0, 0, 0, 0, 0],
        StateTopic::Overflowed => [count, 0, 0, 0, 0, 0],
        StateTopic::StepOverran => [
            count,
            scheduler.shared.jobs.last_overran().map_or(0, name_head),
            0,
            0,
            0,
            0,
        ],
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use t3dd_topology::test_support::TEST_CORES;

    use t3dd_base::sync::MutexThroughPoison;

    use super::{
        StacksLeft, StateTopic, WORKER_PANIC_COUNT, WORKER_PANIC_HEAD, WORKER_PANIC_ORIGIN,
        WORKER_PANIC_PLACE, state_words,
    };
    use crate::diagnostics::{HostWake, PanicInTheHook, PanicSource, Signal, WorkerStack};
    use crate::fixed::TaskTraits;
    use crate::graph::{GraphSpec, NodeKind, NodeSpec};
    use crate::participant::{Family, Scheduler, SchedulerConfig, TaskError, put_cell, until};
    use crate::queue::Band;
    use crate::test_support::{AlwaysPanics, installed, reserved_slot, start_without_workers};
    use crate::threads::NativeThreads;
    use t3dd_collections::name_head;
    use t3dd_topology::CpuTopology;

    /// A scheduler without workers, on which the application panicked "the first panic" on
    /// `place`, of `family`, stopping the engine when `stops`: the scheduler, the count of the
    /// panics that stop the engine seen before that panic, and the word of
    /// `task.worker_panicked` it raised.
    fn first_panic(
        place: usize,
        family: Family,
        stops: bool,
    ) -> Result<(Scheduler, u64, u64), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = start_without_workers(&topology, Box::new(NativeThreads))?;
        let seen = scheduler.stopping_worker_panic_count();
        let signals = &scheduler.shared.signals;
        signals.worker_panicked(
            place,
            Some(family),
            PanicSource::Application,
            "the first panic",
            stops,
        );
        let (_, first) = signals.read(Signal::WorkerPanicked);
        Ok((scheduler, seen, first))
    }

    /// The engine panics `message` on the place 1, of the service, without
    /// stopping the engine: the word of `task.worker_panicked` it raised.
    fn second_panic(scheduler: &Scheduler, message: &str) -> u64 {
        let signals = &scheduler.shared.signals;
        signals.worker_panicked(
            1,
            Some(Family::Service),
            PanicSource::Engine,
            message,
            false,
        );
        signals.read(Signal::WorkerPanicked).1
    }

    /// The second panic that stops the engine, `second` its word, on the place 1, between what
    /// it keeps and the word it raises: kept with the head of "the second panic", not raised.
    fn keep_second_stopping_panic(scheduler: &Scheduler, second: u64) {
        scheduler
            .shared
            .signals
            .keep_stopping_panic(1, second, name_head("the second panic"));
    }

    /// Two panics caught on two places cross: the event of the first, its words read after the
    /// second was counted, tells the head of its own message, never of the other's.
    #[test]
    fn a_panic_told_keeps_the_message_of_its_place() -> Result<(), TaskError> {
        let (scheduler, _, first) = first_panic(0, Family::Frame, false)?;
        second_panic(&scheduler, "the second panic");
        let words = state_words(
            &scheduler,
            StateTopic::Signal(Signal::WorkerPanicked),
            2,
            first,
        );
        assert_eq!(words[WORKER_PANIC_PLACE], 0, "the place of the first panic");
        assert_eq!(
            words[WORKER_PANIC_HEAD],
            name_head("the first panic"),
            "the head of the message of another panic"
        );
        Ok(())
    }

    /// Two panics that stop the engine, caught on two places, cross: the second has kept the
    /// head of its message and not yet raised its word when the host reads the first. The words
    /// read name the first panic and tell the head of its own message, never of the other's.
    /// Fault posed: one head for every place → the place of the first with the message of the
    /// second.
    #[test]
    fn a_stopping_panic_keeps_the_message_of_its_place() -> Result<(), TaskError> {
        let (scheduler, mut seen, first) = first_panic(0, Family::Frame, true)?;
        // The second, on another place, between what it keeps and the word it raises: its word
        // names its own place, so that a read of the copy of the wrong place is caught too.
        let second = t3dd_base::word_of_pair([1, t3dd_base::low_half(first)]);
        keep_second_stopping_panic(&scheduler, second);
        let Some(words) = scheduler.stopping_worker_panic_since(&mut seen) else {
            panic!("the first panic that stops the engine is read");
        };
        assert_eq!(words[WORKER_PANIC_PLACE], 0, "the place of the first panic");
        assert_eq!(
            words[WORKER_PANIC_HEAD],
            name_head("the first panic"),
            "the head of the message of another panic"
        );
        Ok(())
    }

    /// The origin the word of a panic tells.
    fn origin_of(word: u64) -> u64 {
        super::worker_panic_words(word, 0, 0)[WORKER_PANIC_ORIGIN]
    }

    /// Two panics of the same place: the topic reads the word of the first after the second was
    /// kept. The words read are of one panic, the second, its origin with its message, never the
    /// origin of the one with the message of the other. Fault posed: the origin taken from the
    /// word read and the message from the place → the origin of the first with the message of
    /// the second.
    #[test]
    fn a_panic_told_takes_its_origin_with_its_message() -> Result<(), TaskError> {
        let (scheduler, _, first) = first_panic(1, Family::Service, false)?;
        let second = second_panic(&scheduler, "the second panic");
        assert_ne!(origin_of(first), origin_of(second), "two origins");
        let words = state_words(
            &scheduler,
            StateTopic::Signal(Signal::WorkerPanicked),
            1,
            first,
        );
        assert_eq!(words[WORKER_PANIC_PLACE], 1, "the place of both panics");
        assert_eq!(
            (words[WORKER_PANIC_ORIGIN], words[WORKER_PANIC_HEAD]),
            (origin_of(second), name_head("the second panic")),
            "the origin and the message of one panic"
        );
        Ok(())
    }

    /// Two panics that stop the engine on the same place cross: the second has kept its word and
    /// the head of its message and not yet raised its word when the host reads the first. The
    /// words read are of one panic, the second, which the next read counts: its origin with its
    /// message, never the origin of the one with the message of the other. Fault posed: the
    /// origin taken from the word of the entry and the message from the place → the origin of
    /// the first with the message of the second.
    #[test]
    fn a_stopping_panic_takes_its_origin_with_its_message() -> Result<(), TaskError> {
        let (scheduler, mut seen, _) = first_panic(1, Family::Service, true)?;
        // The word of a panic of the same place from another origin, told under `suspend`.
        let second = second_panic(&scheduler, "a panic under suspend");
        // The second that stops the engine, between what it keeps and the word it raises.
        keep_second_stopping_panic(&scheduler, second);
        let Some(words) = scheduler.stopping_worker_panic_since(&mut seen) else {
            panic!("a panic that stops the engine is read");
        };
        assert_eq!(words[WORKER_PANIC_PLACE], 1, "the place of both panics");
        assert_eq!(
            (words[WORKER_PANIC_ORIGIN], words[WORKER_PANIC_HEAD]),
            (origin_of(second), name_head("the second panic")),
            "the origin and the message of one panic"
        );
        assert_eq!(words[WORKER_PANIC_COUNT], 1, "the count read");
        Ok(())
    }

    /// The count of the panics that stop the engine and the words of the last are read
    /// together, now: a panic that stops it, caught since the count seen, is given with its own
    /// words, and the count seen moves to it; none since, nothing. The host is woken for a panic
    /// that stops the engine, after the panic is published, so that a host at rest reads it
    /// (decision of the maintainer of 2026-12-10). A panic under `suspend` is counted and told
    /// by `task.worker_panicked`, wakes no host, and is never read as one that stops the engine,
    /// whatever the rule in force when the host reads; nor does it change the words of the last
    /// panic that stops it, of its place. Fault posed: whether a panic stops the engine read at
    /// the look → the panic under `suspend` read as one that stops it.
    #[test]
    fn a_stopping_worker_panic_is_read_with_its_words() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = Arc::new(start_without_workers(&topology, Box::new(NativeThreads))?);
        let woken = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_at_wake = Arc::new(AtomicU64::new(u64::MAX));
        {
            let woken = Arc::clone(&woken);
            let seen_at_wake = Arc::clone(&seen_at_wake);
            let weak = Arc::downgrade(&scheduler);
            let taken = scheduler.set_host_waker(Box::new(move |why| {
                if let Some(scheduler) = weak.upgrade() {
                    seen_at_wake.store(scheduler.stopping_worker_panic_count(), Ordering::SeqCst);
                }
                woken.locked().push(why);
            }));
            assert!(taken, "the waker of the host is taken");
        }
        let wakes = || woken.locked().clone();
        let signals = &scheduler.shared.signals;
        let mut seen = scheduler.stopping_worker_panic_count();
        assert_eq!(
            scheduler.stopping_worker_panic_since(&mut seen),
            None,
            "no panic yet"
        );
        signals.worker_panicked(
            1,
            Some(Family::Service),
            PanicSource::Application,
            "a panic since the last look",
            true,
        );
        assert_eq!(
            wakes(),
            [HostWake::WorkerPanicked],
            "the host woken once, for the panic"
        );
        assert_eq!(
            seen_at_wake.load(Ordering::SeqCst),
            1,
            "the panic published before the host is woken"
        );
        // A panic under `suspend` of the same place, before the host reads.
        second_panic(&scheduler, "a panic under suspend");
        assert_eq!(
            wakes().len(),
            1,
            "a panic that does not stop the engine wakes no host"
        );
        assert_eq!(
            signals.read(Signal::WorkerPanicked).0,
            2,
            "both panics counted by task.worker_panicked"
        );
        let Some(words) = scheduler.stopping_worker_panic_since(&mut seen) else {
            panic!("the panic that stops the engine since the count seen is read");
        };
        assert_eq!(seen, 1, "the count seen moves to the panic read");
        assert_eq!(
            words[WORKER_PANIC_PLACE], 1,
            "the place of the panic counted"
        );
        assert_eq!(
            words[WORKER_PANIC_ORIGIN],
            u64::from(t3dd_base::saturated_u32(PanicSource::Application.rank())),
            "the origin of the panic that stops the engine"
        );
        assert_eq!(
            words[WORKER_PANIC_HEAD],
            name_head("a panic since the last look")
        );
        assert_eq!(
            words[WORKER_PANIC_COUNT], 1,
            "the panics that stop the engine so far"
        );
        assert_eq!(
            scheduler.stopping_worker_panic_since(&mut seen),
            None,
            "read once; the panic under suspend never read as one that stops the engine"
        );
        Ok(())
    }

    /// Two stacks wait: the pump asks before each, writes one per answer, and leaves the other
    /// in its place once refused — one resolution at most between two looks —; the next call
    /// writes it.
    #[test]
    fn the_pump_asks_before_each_stack() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = start_without_workers(&topology, Box::new(NativeThreads))?;
        let signals = &scheduler.shared.signals;
        for place in 0..2 {
            signals.keep_worker_stack(WorkerStack {
                place,
                family: Some(Family::Service),
                stack: std::backtrace::Backtrace::force_capture(),
            });
        }
        let mut asked = 0;
        let left = super::write_panic_stacks(&scheduler, || {
            asked += 1;
            asked == 1
        });
        assert_eq!(left, StacksLeft::Refused);
        assert_eq!(asked, 2);
        assert_eq!(signals.worker_stacks_left(), 1, "one stack per answer");
        assert_eq!(
            super::write_panic_stacks(&scheduler, || true),
            StacksLeft::None
        );
        assert_eq!(signals.worker_stacks_left(), 0);
        Ok(())
    }

    /// The stacks of the nodes, in the body installed then in the table of the bodies replaced:
    /// the pump asks before each there too, and leaves the other in its place once refused.
    #[test]
    fn the_pump_asks_before_each_stack_of_a_node() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = start_without_workers(&topology, Box::new(NativeThreads))?;
        let graphs = &scheduler.shared.graphs;
        let slot = reserved_slot(&scheduler);
        let install = || {
            let node = |name| {
                NodeSpec::new(
                    name,
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(AlwaysPanics)),
                )
            };
            let nodes = vec![node("first"), node("second")];
            installed(&scheduler, slot, GraphSpec::new("test", nodes));
        };
        let keep_both = || {
            graphs.each_body(|_, _, body| {
                for state in &body.state {
                    let stack = Box::new(std::backtrace::Backtrace::force_capture());
                    drop(put_cell(&state.stack, Some(stack)));
                }
            });
        };
        let in_the_body = || {
            let mut left = 0;
            graphs.each_body(|_, _, body| {
                for state in &body.state {
                    left += usize::from(state.stack.borrow().is_some());
                }
            });
            left
        };
        let write_one = || {
            let mut asked = 0;
            super::write_panic_stacks(&scheduler, || {
                asked += 1;
                asked == 1
            }) == StacksLeft::None
        };
        install();
        keep_both();
        assert!(!write_one(), "a stack of the body is left");
        assert_eq!(in_the_body(), 1, "one stack of the body per answer");
        assert!(write_one());
        assert_eq!(in_the_body(), 0);
        keep_both();
        install();
        assert_eq!(graphs.kept_stacks_left(), 2);
        assert!(!write_one(), "a stack of the table is left");
        assert_eq!(
            graphs.kept_stacks_left(),
            1,
            "one stack of the table per answer"
        );
        assert!(write_one());
        assert_eq!(graphs.kept_stacks_left(), 0);
        Ok(())
    }

    /// A thread inside the hook of panics goes before the next stack of the pump; an image in
    /// flight holds them all.
    #[test]
    fn a_panic_or_an_image_holds_the_next_stack() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = start_without_workers(&topology, Box::new(NativeThreads))?;
        let may = || super::stacks_may_resolve(&scheduler.shared);
        let panicking = PanicInTheHook::enter();
        assert!(!may(), "a stack resolved before the panic that waits");
        drop(panicking);
        // Other tests of the program may panic at this moment.
        assert!(until(may));
        scheduler.open_frame_run();
        assert!(!may(), "a stack resolved while an image runs");
        scheduler.close_frame_run();
        assert!(until(may));
        Ok(())
    }

    /// A task that panics at each pass of the host, the image still there at the look of the
    /// pump: nothing ever wakes the host for the stacks, and the first pass that finds nothing
    /// in flight writes them. Fault posed: the host woken as a stack is kept → never at rest.
    #[test]
    fn a_stack_refused_is_written_at_the_next_pass_and_wakes_nobody() -> Result<(), String> {
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.graph.capture_backtrace = true;
        // Each panic told, and its stack kept.
        config.overflow_report_interval = t3dd_base::NanoDuration(0);
        let topology =
            CpuTopology::given_one_level(TEST_CORES).map_err(|error| error.to_string())?;
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(NativeThreads))
            .map_err(|error| error.to_string())?;
        let registry =
            t3dd_command::test_support::test_registry(&[&crate::commands::TASK_SET], Vec::new())
                .map_err(|error| error.to_string())?;
        let mut events = super::TaskEvents::new(&registry, &scheduler);
        let wakes = Arc::new(AtomicU64::new(0));
        let told = Arc::clone(&wakes);
        assert!(scheduler.set_host_waker(Box::new(move |_why| {
            told.fetch_add(1, Ordering::SeqCst);
        })));
        let signals = &scheduler.shared.signals;
        for _ in 0..3 {
            let kept = signals.stacks_kept();
            scheduler.open_frame_run();
            let posted = scheduler.spawn_boxed(
                Band::Frame,
                TaskTraits::default(),
                Box::new(|_ctx| panic!("a task of the test panics at each pass")),
            );
            assert!(posted.is_ok(), "posted");
            assert!(until(|| signals.stacks_kept() > kept), "its stack is kept");
            events.observe(&registry, &scheduler);
            assert_eq!(signals.worker_stacks_left(), 1, "written during the image");
            scheduler.close_frame_run();
        }
        // Another test of the program may be inside the hook of panics at this moment.
        assert!(
            until(|| {
                events.observe(&registry, &scheduler);
                signals.worker_stacks_left() == 0
            }),
            "the stack is not written"
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 0, "the host is woken");
        Ok(())
    }

    /// A scheduler without a pump nor a stop of its own — a tool, a start refused — writes the
    /// stacks it keeps as it falls. Fault posed: no writing there → the stack lost.
    #[test]
    fn a_scheduler_that_falls_writes_its_stacks() {
        // Another test of the program may be inside the hook of panics as the scheduler falls,
        // which waits for nobody: another one then.
        assert!(
            until(|| {
                let Ok(scheduler) = keeps_stacks(1) else {
                    return false;
                };
                let shared = Arc::clone(&scheduler.shared);
                drop(scheduler);
                shared.signals.worker_stacks_left() == 0
            }),
            "the stack is lost"
        );
    }

    /// A scheduler without workers that keeps `count` stacks of panics.
    fn keeps_stacks(count: usize) -> Result<Scheduler, TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = start_without_workers(&topology, Box::new(NativeThreads))?;
        for place in 0..count {
            scheduler.shared.signals.keep_worker_stack(WorkerStack {
                place,
                family: Some(Family::Frame),
                stack: std::backtrace::Backtrace::force_capture(),
            });
        }
        Ok(scheduler)
    }

    /// Whether the journal told, past the record `after`, the loss of `count` stacks by the drop
    /// of a scheduler. Other tests drop theirs meanwhile: each test here loses a count of its own.
    fn loss_told(after: u64, count: usize) -> bool {
        let told = format!("{count} stacks of panics are lost with their scheduler");
        t3dd_journal::test_support::settle();
        t3dd_journal::test_support::messages_after(after, Some(crate::CHANNEL))
            .0
            .iter()
            .any(|message| message.starts_with(&told))
    }

    /// The last record of the journal so far.
    fn told_so_far() -> u64 {
        t3dd_journal::test_support::settle();
        t3dd_journal::test_support::messages_after(0, None).1.last
    }

    /// A scheduler that falls while a thread is inside the hook of panics waits for nobody, and
    /// tells the stacks it loses. Fault posed: the count left let go → lost without a word.
    #[test]
    fn a_scheduler_that_falls_during_a_panic_tells_the_stacks_it_loses() -> Result<(), TaskError> {
        const LOST: usize = 5;
        let before = told_so_far();
        let scheduler = keeps_stacks(LOST)?;
        let panicking = PanicInTheHook::enter();
        drop(scheduler);
        drop(panicking);
        assert!(loss_told(before, LOST), "lost without a word");
        Ok(())
    }

    /// The host wrote the last stacks and was given the count of those left: the drop after it,
    /// the thread gone from the hook or not, neither writes nor tells them. Fault posed: the drop
    /// writes whatever the host did → written once said lost, the file of the journal closed.
    #[test]
    fn the_drop_after_the_last_stacks_of_the_host_writes_and_tells_none() -> Result<(), TaskError> {
        const LEFT: usize = 7;
        let before = told_so_far();
        for leaves_the_hook in [false, true] {
            let scheduler = keeps_stacks(LEFT)?;
            let shared = Arc::clone(&scheduler.shared);
            scheduler.stop_here();
            let panicking = PanicInTheHook::enter();
            let left = scheduler.write_last_stacks(t3dd_base::NanoDuration(0));
            assert_eq!(left, LEFT);
            if leaves_the_hook {
                drop(panicking);
                // Another test of the program may be inside the hook at this moment.
                assert!(until(|| !crate::diagnostics::panic_in_the_hook()));
                drop(scheduler);
            } else {
                drop(scheduler);
                drop(panicking);
            }
            assert_eq!(shared.signals.worker_stacks_left(), LEFT, "written again");
        }
        assert!(!loss_told(before, LEFT), "told twice");
        Ok(())
    }

    /// The last stacks of a stop: a thread stuck inside the hook holds them the limit at most,
    /// the stack then counted as left; the thread gone, they are written before the limit.
    #[test]
    fn a_thread_stuck_in_the_hook_never_holds_the_stop() -> Result<(), TaskError> {
        use t3dd_base::test_support::TEST_WAIT_LIMIT;
        let scheduler = keeps_stacks(1)?;
        scheduler.stop_here();
        let panicking = PanicInTheHook::enter();
        assert_eq!(scheduler.write_last_stacks(t3dd_base::NanoDuration(1)), 1);
        let limit = u64::try_from(TEST_WAIT_LIMIT.as_nanos()).unwrap_or(u64::MAX);
        std::thread::scope(|scope| {
            let stopping =
                scope.spawn(|| scheduler.write_last_stacks(t3dd_base::NanoDuration(limit)));
            // Time for the stop to sleep on the hook: too short, the test proves less, never fails.
            std::thread::sleep(core::time::Duration::from_millis(20));
            let left_at = std::time::Instant::now();
            drop(panicking);
            assert!(matches!(stopping.join(), Ok(0)), "the stack is not written");
            assert!(
                left_at.elapsed() < TEST_WAIT_LIMIT / 2,
                "nobody wakes the stop"
            );
        });
        assert_eq!(scheduler.shared.signals.worker_stacks_left(), 0);
        Ok(())
    }
}
