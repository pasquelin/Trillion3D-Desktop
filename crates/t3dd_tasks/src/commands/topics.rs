//! The topics of the domain `task` this lot emits (`docs/design/ordonnanceur.md` §9,
//! « sujets »; §3.24 point 1; §3.25 point 3): `task.system_resumed`, by the command that
//! resumes a system; `task.throttled` and `task.unthrottled`, when the fact `cpu.throttled`
//! changes, by `ThrottleEvents`, which the facade calls at its service point with the reading
//! it takes there for the fact (no reading of more).
//!
//! An event carries fixed words (`t3dd_command::EVENT_PAYLOAD_WORDS`), never a text nor a
//! heap: a name travels as the first bytes of the hash of its text; the client reads the rest
//! by a command (`task.status`, `task.topology.get`).

use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_command::{EVENT_PAYLOAD_WORDS, InvocationId, Registry, TopicId};

use super::declared::{SYSTEM_RESUMED, THROTTLED, UNTHROTTLED};

use crate::graph::SuspendedSystem;
use crate::participant::ThrottleReading;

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
