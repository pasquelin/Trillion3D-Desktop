//! The events (docs/design/commandes.md §3.7.3): named topics, numbered, never lost in
//! silence. Emitting costs one atomic read when nobody listens: the payload is not even
//! built. With subscribers, a fixed record goes into a lock-free queue of several producers;
//! one sorter per host numbers the records and puts them in the ring of their topic (one
//! writer, readers without a lock). A full queue counts the record lost, and a reader that
//! comes late learns of the gap, never a silence.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;

use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, FixedRecord, RingReader, SequencedRing};

use crate::decl::TopicDecl;
use crate::ids::InvocationId;
use crate::registry::{Registry, capacity};
use crate::settings::LiveSettings;

/// The words of the payload of an event: what is large is read by a command, the event
/// carries its identifier.
pub const EVENT_PAYLOAD_WORDS: usize = 6;

/// The rank of a topic in the registry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TopicId(pub u16);

/// A subscription, bound to its source.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SubscriptionId(pub u64);

/// One event: its global number (set by the sorter), its topic, its track and step, the call
/// that caused it, and its payload.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EventRecord {
    /// The global number.
    pub seq: u64,
    /// The topic.
    pub topic: u16,
    /// The track.
    pub track: u16,
    /// The step.
    pub tick: u64,
    /// The call that caused it.
    pub invocation: (u64, u32),
    /// The payload.
    pub payload: [u64; EVENT_PAYLOAD_WORDS],
}

impl FixedRecord for EventRecord {
    const WORDS: usize = 4 + EVENT_PAYLOAD_WORDS;

    fn to_words(&self, out: &mut [u64]) {
        out[0] = self.seq;
        out[1] = (u64::from(self.topic) << 48)
            | (u64::from(self.track) << 32)
            | u64::from(self.invocation.1);
        out[2] = self.tick;
        out[3] = self.invocation.0;
        out[4..4 + EVENT_PAYLOAD_WORDS].copy_from_slice(&self.payload);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut payload = [0; EVENT_PAYLOAD_WORDS];
        payload.copy_from_slice(&words[4..4 + EVENT_PAYLOAD_WORDS]);
        Self {
            seq: words[0],
            topic: u16::try_from(words[1] >> 48).unwrap_or(0),
            track: u16::try_from((words[1] >> 32) & u64::from(u16::MAX)).unwrap_or(0),
            tick: words[2],
            invocation: (
                words[3],
                u32::try_from(words[1] & u64::from(u32::MAX)).unwrap_or(0),
            ),
            payload,
        }
    }
}

/// One topic, live.
pub(crate) struct TopicState {
    pub(crate) decl: &'static TopicDecl,
    subscribers: AtomicU32,
    queue: OnceLock<BoundedQueue<EventRecord>>,
    lost: AtomicU64,
    reader: OnceLock<RingReader<EventRecord>>,
}

/// The topics of a registry.
pub(crate) struct EventHub {
    pub(crate) topics: Box<[TopicState]>,
    /// The topics this crate emits itself, found once.
    pub(crate) core: CoreTopics,
    next_subscription: AtomicU64,
    sorter_taken: AtomicBool,
}

impl EventHub {
    pub(crate) fn new(topics: impl Iterator<Item = &'static TopicDecl>) -> Self {
        let topics: Box<[TopicState]> = topics
            .map(|decl| TopicState {
                decl,
                subscribers: AtomicU32::new(0),
                queue: OnceLock::new(),
                lost: AtomicU64::new(0),
                reader: OnceLock::new(),
            })
            .collect();
        let find = |name: &str| {
            topics
                .iter()
                .position(|topic| topic.decl.name == name)
                .and_then(|rank| u16::try_from(rank).ok())
                .map(TopicId)
        };
        let core = CoreTopics {
            job_progress: find("job.progress"),
            job_finished: find("job.finished"),
            history_changed: find("history.changed"),
            history_trimmed: find("history.trimmed"),
        };
        Self {
            topics,
            core,
            next_subscription: AtomicU64::new(1),
            sorter_taken: AtomicBool::new(false),
        }
    }
}

/// The topics this crate emits itself, by rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct CoreTopics {
    pub(crate) job_progress: Option<TopicId>,
    pub(crate) job_finished: Option<TopicId>,
    pub(crate) history_changed: Option<TopicId>,
    pub(crate) history_trimmed: Option<TopicId>,
}

/// The word of a handle: its generation above its index.
pub(crate) fn handle_word(raw: t3dd_base::RawHandle) -> u64 {
    (u64::from(raw.generation().get()) << 32) | u64::from(raw.index())
}

impl Registry {
    /// `history.trimmed {document, removed_steps, bytes}`.
    pub(crate) fn history_trimmed(
        &self,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        recorded: &crate::history::RecordedStep,
    ) {
        if let Some(topic) = self.events.core.history_trimmed {
            self.emit(
                topic,
                track,
                tick,
                invocation,
                [
                    handle_word(recorded.document.raw()),
                    u64::from(recorded.removed_steps),
                    recorded.removed_bytes,
                    0,
                    0,
                    0,
                ],
            );
        }
    }

    /// `history.changed {document, step, revision}`, once per document of `steps`.
    pub(crate) fn history_changed(
        &self,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        steps: &[(crate::ids::DocumentId, crate::ids::StepNumber)],
        revision: crate::ids::Revision,
    ) {
        let Some(topic) = self.events.core.history_changed else {
            return;
        };
        for (rank, (document, step)) in steps.iter().enumerate() {
            if steps[..rank].iter().any(|(seen, _)| seen == document) {
                continue;
            }
            self.emit(
                topic,
                track,
                tick,
                invocation,
                [handle_word(document.raw()), step.0, revision.0, 0, 0, 0],
            );
        }
    }

    /// `job.progress {job, permille, stage}` and `job.finished {job, state}`.
    pub(crate) fn job_event(
        &self,
        finished: bool,
        job: crate::ids::JobId,
        invocation: InvocationId,
        track: TrackId,
        words: [u64; 2],
    ) {
        let topic = if finished {
            self.events.core.job_finished
        } else {
            self.events.core.job_progress
        };
        if let Some(topic) = topic {
            self.emit(
                topic,
                track,
                TickIndex(0),
                invocation,
                [handle_word(job.raw()), words[0], words[1], 0, 0, 0],
            );
        }
    }
}

/// The one sorter of a host: it numbers the records and writes the rings. Owned by the
/// thread of the entry point, or by the loop of the interface when the entry point is off.
pub struct EventSorter {
    rings: Vec<Option<SequencedRing<EventRecord>>>,
    next: u64,
}

/// What a read of events found.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EventsRead {
    /// The events, by global number.
    pub events: Vec<EventRecord>,
    /// The number to read after next time.
    pub last: u64,
    /// The topics where events were lost or overwritten before they could be read: a gap,
    /// never a silence.
    pub gaps: Vec<(u16, u64)>,
}

impl Registry {
    /// The topic of `name`.
    pub fn topic(&self, name: &str) -> Option<TopicId> {
        self.events
            .topics
            .iter()
            .position(|topic| topic.decl.name == name)
            .and_then(|rank| u16::try_from(rank).ok())
            .map(TopicId)
    }

    /// The topics declared.
    pub fn topic_decls(&self) -> impl Iterator<Item = (&'static TopicDecl, u32)> + '_ {
        self.events
            .topics
            .iter()
            .map(|topic| (topic.decl, topic.subscribers.load(Ordering::Relaxed)))
    }

    /// Emits an event: one atomic read and nothing else when nobody listens; otherwise a
    /// fixed record into a lock-free queue. Never allocates.
    pub fn emit(
        &self,
        topic: TopicId,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        payload: [u64; EVENT_PAYLOAD_WORDS],
    ) -> bool {
        let Some(state) = self.events.topics.get(usize::from(topic.0)) else {
            return false;
        };
        if state.subscribers.load(Ordering::Acquire) == 0 {
            return false;
        }
        let Some(queue) = state.queue.get() else {
            return false;
        };
        let record = EventRecord {
            seq: 0,
            topic: topic.0,
            track: track.to_raw(),
            tick: tick.0,
            invocation: (invocation.source.to_word(), invocation.seq),
            payload,
        };
        if queue.push(record).is_err() {
            state.lost.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        true
    }

    /// Subscribes to `topics`: the queue of a topic is allocated at its first subscriber.
    pub fn subscribe(&self, topics: &[TopicId]) -> Option<SubscriptionId> {
        let max = LiveSettings::get(&self.live.event_max_subscriptions);
        let ring = LiveSettings::get(&self.live.event_ring_capacity);
        for topic in topics {
            let state = self.events.topics.get(usize::from(topic.0))?;
            if state.subscribers.load(Ordering::Acquire) >= max {
                return None;
            }
        }
        for topic in topics {
            if let Some(state) = self.events.topics.get(usize::from(topic.0)) {
                state
                    .queue
                    .get_or_init(|| BoundedQueue::new(capacity(ring)));
                state.subscribers.fetch_add(1, Ordering::AcqRel);
            }
        }
        Some(SubscriptionId(
            self.events
                .next_subscription
                .fetch_add(1, Ordering::Relaxed),
        ))
    }

    /// Ends a subscription to `topics`.
    pub fn unsubscribe(&self, topics: &[TopicId]) {
        for topic in topics {
            if let Some(state) = self.events.topics.get(usize::from(topic.0)) {
                let _ =
                    state
                        .subscribers
                        .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                            count.checked_sub(1)
                        });
            }
        }
    }

    /// The one sorter of this registry; `None` once taken.
    pub fn event_sorter(&self) -> Option<EventSorter> {
        if self.events.sorter_taken.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(EventSorter {
            rings: self.events.topics.iter().map(|_| None).collect(),
            next: 0,
        })
    }

    /// Empties the queues into the rings, numbering each record: the sorter's work, off the
    /// frame.
    pub fn sort_events(&self, sorter: &mut EventSorter) -> u64 {
        let ring_capacity = LiveSettings::get(&self.live.event_ring_capacity);
        let mut sorted = 0;
        for (rank, state) in self.events.topics.iter().enumerate() {
            let Some(queue) = state.queue.get() else {
                continue;
            };
            while let Some(mut record) = queue.pop() {
                let ring = sorter.rings[rank].get_or_insert_with(|| {
                    let ring = SequencedRing::new(capacity(ring_capacity));
                    let _ = state.reader.set(ring.reader());
                    ring
                });
                sorter.next += 1;
                record.seq = sorter.next;
                ring.push(record);
                sorted += 1;
            }
        }
        sorted
    }

    /// Reads the events of `topics` after the number `after`, at most `limit`.
    pub fn read_events(&self, topics: &[TopicId], after: u64, limit: usize) -> EventsRead {
        let mut read = EventsRead {
            last: after,
            ..EventsRead::default()
        };
        for topic in topics {
            let Some(state) = self.events.topics.get(usize::from(topic.0)) else {
                continue;
            };
            let lost = state.lost.swap(0, Ordering::AcqRel);
            if lost > 0 {
                read.gaps.push((topic.0, lost));
            }
            let Some(reader) = state.reader.get() else {
                continue;
            };
            let mut missed_before = 0;
            reader.read_after(0, |_, record| {
                if record.seq > after {
                    read.events.push(record);
                } else {
                    missed_before += 0;
                }
            });
            if missed_before > 0 {
                read.gaps.push((topic.0, missed_before));
            }
        }
        read.events.sort_by_key(|record| record.seq);
        read.events.truncate(limit);
        read.last = read.events.last().map_or(after, |record| record.seq);
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip() {
        let record = EventRecord {
            seq: 9,
            topic: 3,
            track: 2,
            tick: 77,
            invocation: (crate::ids::SourceId::live(4).to_word(), 12),
            payload: [1, 2, 3, 4, 5, 6],
        };
        let mut words = [0; EventRecord::WORDS];
        record.to_words(&mut words);
        assert_eq!(EventRecord::from_words(&words), record);
    }
}
