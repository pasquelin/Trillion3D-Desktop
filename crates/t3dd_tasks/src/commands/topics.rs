//! The topics of the domain `task` this lot emits (`docs/design/ordonnanceur.md` §9,
//! « sujets »; §3.24 point 1; §3.25 point 3): `task.system_resumed`, by the command that
//! resumes a system; `task.throttled` and `task.unthrottled`, when the fact `cpu.throttled`
//! changes, by `ThrottleEvents`, which the facade calls at its service point with the reading
//! it takes there for the fact (no reading of more).
//!
//! The topics of the state of the scheduler (`task.system_suspended`,
//! `task.thread.class_refused`, `task.topology.changed`, `task.workers.changed`,
//! `task.batch_overran`, `task.run.failed`, `task.graph.installed`, `task.overflowed`,
//! `task.step_overran`) by `TaskEvents`, the pump the facade calls at its service point
//! (amendment 25 point 5).
//!
//! An event carries fixed words (`t3dd_command::EVENT_PAYLOAD_WORDS`), never a text nor a
//! heap: a name travels as the first bytes of the hash of its text; the client reads the rest
//! by a command (`task.status`, `task.topology.get`).

use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_command::{EVENT_PAYLOAD_WORDS, InvocationId, Registry, TopicId};

use super::declared::{SYSTEM_RESUMED, THROTTLED, UNTHROTTLED};

use crate::diagnostics::{Signal, word_pair};
use crate::graph::SuspendedSystem;
use crate::job::JobStatus;
use crate::participant::{Scheduler, ThrottleReading};

/// The words of an event of the domain, as the reader of events gives them: for
/// `task.system_resumed`, `{slot, generation, node, name, module}`, the name and the module by
/// the first eight bytes of the hash of their text; for `task.throttled` and
/// `task.unthrottled`, `{ratio, age_ns, factor, level_ratio, main_thread}`, each real by its
/// bits, 0 when absent, `main_thread` 0 unknown, 1 says no, 2 says yes.
#[t3dd_command::command_result]
#[reflect(name = "task.event_words", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskEventWords {
    /// The words.
    pub words: Vec<u64>,
}

/// The words of one event.
type Words = [u64; EVENT_PAYLOAD_WORDS];

/// The first eight bytes of the hash of `text`: how a name travels in an event.
pub(crate) fn name_head(text: &str) -> u64 {
    let hash = ContentHash::of(text.as_bytes());
    let mut head = [0_u8; size_of::<u64>()];
    head.copy_from_slice(&hash.0[..size_of::<u64>()]);
    u64::from_le_bytes(head)
}

/// The words of `task.system_resumed` for `system`.
pub(crate) fn system_words(system: &SuspendedSystem) -> Words {
    [
        u64::from(system.slot.index),
        system.slot.generation,
        u64::from(system.node.0),
        name_head(system.name),
        name_head(system.module.0),
        0,
    ]
}

/// Emits `task.system_resumed` for `system`: one atomic read when nobody listens.
pub(crate) fn system_resumed(registry: &Registry, system: &SuspendedSystem) {
    if let Some(topic) = registry.topic(SYSTEM_RESUMED.name) {
        registry.emit(
            topic,
            t3dd_command::MAIN_TRACK,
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

/// The words of `task.throttled` and `task.unthrottled` for `reading`.
pub(crate) fn throttle_words(reading: &ThrottleReading) -> Words {
    [
        real_word(reading.last_ratio),
        reading.age.map_or(0, |age| age.0),
        real_word(reading.slowdown_factor),
        real_word(reading.level_ratio),
        match reading.main_thread_says {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        0,
    ]
}

/// What the facade keeps to emit `task.throttled` and `task.unthrottled`: the topics, found
/// once, and the last value of the fact. It reads nothing itself: the facade gives it the
/// reading it takes at its service point for the fact `cpu.throttled` (§3.25 point 3), so
/// the topics cost one comparison when nothing changes, and allocate nothing.
pub struct ThrottleEvents {
    throttled: Option<TopicId>,
    unthrottled: Option<TopicId>,
    track: TrackId,
    last: Option<bool>,
}

impl ThrottleEvents {
    /// The topics of `registry`; the fact starts unknown.
    pub fn new(registry: &Registry) -> Self {
        Self {
            throttled: registry.topic(THROTTLED.name),
            unthrottled: registry.topic(UNTHROTTLED.name),
            track: t3dd_command::MAIN_TRACK,
            last: None,
        }
    }

    /// Takes the reading of the probe: emits `task.throttled` when the fact turns true,
    /// `task.unthrottled` when it turns false after being true; an absent fact emits nothing
    /// and is remembered absent. Whether an event was emitted.
    pub fn observe(&mut self, registry: &Registry, reading: &ThrottleReading) -> bool {
        let now = reading.throttled;
        let before = core::mem::replace(&mut self.last, now);
        let topic = match (before, now) {
            (Some(true), Some(true)) | (_, None) | (None | Some(false), Some(false)) => {
                return false;
            }
            (None | Some(false), Some(true)) => self.throttled,
            (Some(true), Some(false)) => self.unthrottled,
        };
        topic.is_some_and(|topic| {
            registry.emit(
                topic,
                self.track,
                TickIndex(0),
                InvocationId::NONE,
                throttle_words(reading),
            )
        })
    }
}

/// A topic of the state of the scheduler the pump emits (§9, amendment 25 point 5), in the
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

/// The topics of the pump, with their names.
const STATE_TOPICS: [(StateTopic, &str); 9] = [
    (
        StateTopic::Signal(Signal::SystemSuspended),
        "task.system_suspended",
    ),
    (
        StateTopic::Signal(Signal::ClassRefused),
        "task.thread.class_refused",
    ),
    (
        StateTopic::Signal(Signal::TopologyChanged),
        "task.topology.changed",
    ),
    (
        StateTopic::Signal(Signal::WorkersChanged),
        "task.workers.changed",
    ),
    (
        StateTopic::Signal(Signal::BatchOverran),
        "task.batch_overran",
    ),
    (StateTopic::Signal(Signal::RunFailed), "task.run.failed"),
    (
        StateTopic::Signal(Signal::GraphInstalled),
        "task.graph.installed",
    ),
    (StateTopic::Overflowed, "task.overflowed"),
    (StateTopic::StepOverran, "task.step_overran"),
];

impl StateTopic {
    /// Whether its events are spaced by `task.overflow_report_interval_ms`: overflows and
    /// overruns, which may come at every image.
    const fn spaced(self) -> bool {
        matches!(
            self,
            Self::Overflowed | Self::StepOverran | Self::Signal(Signal::BatchOverran)
        )
    }
}

/// The pump of the topics of the state of the scheduler (amendment 25 point 5): the facade
/// makes it once, after the freeze of the registry, and calls `observe` at each of its service
/// points. For each topic it compares a counter of generations with the last one it saw: one
/// atomic read per topic when nothing changed, no lock, no allocation. Changes that come
/// together are told once, with the last one's words; the overflows and the overruns at most
/// once per `task.overflow_report_interval_ms` each.
pub struct TaskEvents {
    topics: [Option<TopicId>; STATE_TOPICS.len()],
    seen: [u64; STATE_TOPICS.len()],
    told_at: [Option<Nanos>; STATE_TOPICS.len()],
}

impl TaskEvents {
    /// The topics of `registry`; what `scheduler` already did is not told.
    pub fn new(registry: &Registry, scheduler: &Scheduler) -> Self {
        let mut events = Self {
            topics: STATE_TOPICS.map(|(_, name)| registry.topic(name)),
            seen: [0; STATE_TOPICS.len()],
            told_at: [None; STATE_TOPICS.len()],
        };
        let jobs = scheduler.shared.jobs.status();
        for (at, (topic, _)) in STATE_TOPICS.iter().enumerate() {
            events.seen[at] = generation(scheduler, *topic, &jobs).0;
        }
        events
    }

    /// Emits what changed since the last call. The events emitted.
    pub fn observe(&mut self, registry: &Registry, scheduler: &Scheduler) -> u32 {
        let shared = &scheduler.shared;
        let jobs = shared.jobs.status();
        let now = shared.clock.now();
        let interval = shared.signals.report_interval();
        let mut emitted = 0;
        for (at, (topic, _)) in STATE_TOPICS.iter().enumerate() {
            let (count, word) = generation(scheduler, *topic, &jobs);
            if count == self.seen[at] {
                continue;
            }
            if topic.spaced()
                && self.told_at[at].is_some_and(|told| now.saturating_since(told).0 < interval.0)
            {
                // Told within the interval: the change waits, counted, for the next one.
                continue;
            }
            self.seen[at] = count;
            self.told_at[at] = Some(now);
            let Some(id) = self.topics[at] else {
                continue;
            };
            if registry.subscribers(id) == 0 {
                continue;
            }
            let words = state_words(scheduler, *topic, count, word, &jobs);
            if registry.emit(
                id,
                t3dd_command::MAIN_TRACK,
                TickIndex(0),
                InvocationId::NONE,
                words,
            ) {
                emitted += 1;
            }
        }
        emitted
    }
}

/// The counter of generations of `topic`, and the word of its last change.
fn generation(scheduler: &Scheduler, topic: StateTopic, jobs: &JobStatus) -> (u64, u64) {
    match topic {
        StateTopic::Signal(signal) => scheduler.shared.signals.read(signal),
        StateTopic::Overflowed => (jobs.overflowed, 0),
        StateTopic::StepOverran => (jobs.step_overruns, 0),
    }
}

/// The node `node` of the graph of slot `index`, when its body is not held by an
/// installation: its name, its module, its step of suspension and its longest batch.
fn node_words(scheduler: &Scheduler, index: u32, node: u32) -> (u64, [u64; 4]) {
    let Some(state) = scheduler.shared.graphs.slot(index) else {
        return (0, [0; 4]);
    };
    let generation = state
        .reservation
        .load(core::sync::atomic::Ordering::Acquire);
    let Ok(body) = state.body.try_borrow() else {
        return (generation, [0; 4]);
    };
    let Some(body) = body.as_ref() else {
        return (generation, [0; 4]);
    };
    let at = usize::try_from(node).unwrap_or(usize::MAX);
    let (Some(spec), Some(node_state)) = (body.nodes.get(at), body.state.get(at)) else {
        return (generation, [0; 4]);
    };
    let relaxed = core::sync::atomic::Ordering::Relaxed;
    (
        generation,
        [
            name_head(spec.name),
            name_head(spec.module.0),
            node_state.suspended_step.load(relaxed),
            node_state.longest_ns.load(relaxed),
        ],
    )
}

/// The words of `topic`, at its generation `count`, its last change `word`.
fn state_words(
    scheduler: &Scheduler,
    topic: StateTopic,
    count: u64,
    word: u64,
    jobs: &JobStatus,
) -> Words {
    match topic {
        StateTopic::Signal(Signal::SystemSuspended | Signal::BatchOverran | Signal::RunFailed) => {
            // `{slot, generation, node, name, module, step or longest batch}`.
            let (slot, node) = word_pair(word);
            let (generation, [name, module, step, longest]) = node_words(scheduler, slot, node);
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
            // `{thread, class asked, refusals}`: the thread by its place in `task.thread.list`.
            let (place, class) = word_pair(word);
            [u64::from(place), u64::from(class), count, 0, 0, 0]
        }
        StateTopic::Signal(Signal::WorkersChanged) => {
            // `{frame, service, blocking allowed, changes}`.
            let (frame, service) = word_pair(word);
            let blocking = scheduler.worker_counts().blocking_allowed;
            [
                u64::from(frame),
                u64::from(service),
                u64::from(blocking),
                count,
                0,
                0,
            ]
        }
        StateTopic::Signal(Signal::GraphInstalled) => {
            // `{slot, generation, version}`.
            let version = scheduler
                .shared
                .graphs
                .slot(u32::try_from(word).unwrap_or(u32::MAX))
                .map_or((0, 0), |state| {
                    (
                        state
                            .reservation
                            .load(core::sync::atomic::Ordering::Acquire),
                        state.version.load(core::sync::atomic::Ordering::Acquire),
                    )
                });
            [word, version.0, version.1, 0, 0, 0]
        }
        StateTopic::Signal(Signal::TopologyChanged) => [count, 0, 0, 0, 0, 0],
        StateTopic::Overflowed => [jobs.overflowed, 0, 0, 0, 0, 0],
        StateTopic::StepOverran => [
            jobs.step_overruns,
            jobs.last_overran.map_or(0, name_head),
            0,
            0,
            0,
            0,
        ],
    }
}
