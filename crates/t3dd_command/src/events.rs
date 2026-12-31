//! The events (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3): named topics, numbered, never lost in
//! silence. Emitting costs one atomic read when nobody listens: the payload is not even
//! built. With subscribers, a fixed record goes into a lock-free queue of several producers;
//! one sorter per host numbers the records and puts them in the ring of their topic (one
//! writer, readers without a lock). A full queue counts the record lost, and a reader that
//! comes late learns of the gap, never a silence.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::CacheAligned;
use t3dd_base::{NanoDuration, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, FixedRecord, RingReader, SequencedRing};

use crate::codes;
use crate::decl::TopicDecl;
use crate::error::{CommandError, built};
use crate::ids::{InvocationId, SourceId};
use crate::registry::{Registry, capacity};
use crate::settings::LiveSettings;
use std::sync::Mutex;

/// Fixed (format): the words of the payload of an event: what is large is read by a
/// command, the event carries its identifier.
pub const EVENT_PAYLOAD_WORDS: usize = 6;

/// The words an event carries as it is written: `EVENT_PAYLOAD_WORDS` of them, those not
/// said 0. `EventWords` is their schema, as a command reads them.
pub type EventPayload = [u64; EVENT_PAYLOAD_WORDS];

/// Fixed (format): the words of the record of an event before its payload: its number, its
/// topic, track and call, its step, its source.
const EVENT_HEADER_WORDS: usize = 4;

/// Fixed (format): the words of the payload of `job.progress` and `job.finished` after the
/// job: its ratio and its stage, or its state.
const JOB_EVENT_WORDS: usize = 2;

/// Numbers `record` (`next` advanced) into `ring`, the ring of the topic of `state`, made of
/// `places` at its first record. Full, the oldest record goes; its number is kept for the
/// readers that ask from before it.
fn number_into(
    state: &TopicState,
    ring: &mut Option<SequencedRing<EventRecord>>,
    places: NonZeroUsize,
    mut record: EventRecord,
    next: &mut u64,
) {
    let ring = ring.get_or_insert_with(|| {
        let ring = SequencedRing::new(places);
        // Set once: the ring of a topic is made at its first record.
        let _made = state.reader.set(ring.reader()).is_ok();
        ring
    });
    let size = u64::try_from(ring.capacity()).unwrap_or(u64::MAX);
    if ring.newest() >= size
        && let Some(reader) = state.reader.get()
        && let t3dd_collections::RingRead::Record(old) = reader.get(ring.newest() + 1 - size)
    {
        state.dropped.store(old.seq, Ordering::Release);
    }
    *next += 1;
    record.seq = *next;
    ring.push(record);
}

/// Fixed (structure): the number of no thread, `EventHub::sorting_thread` before the service
/// says where it sorts.
const UNKNOWN_THREAD: u64 = 0;

/// Numbers the threads that emit or sort, from 1, each at its first ask.
static NEXT_THREAD: AtomicU64 = AtomicU64::new(UNKNOWN_THREAD + 1);

thread_local! {
    /// The number of this thread, `UNKNOWN_THREAD` until its first ask.
    static THIS_THREAD: core::cell::Cell<u64> = const { core::cell::Cell::new(UNKNOWN_THREAD) };
}

/// The number of this thread: given once, at its first ask, kept in a constant thread-local
/// (no allocation, no handle of the thread made).
pub(crate) fn thread_number() -> u64 {
    THIS_THREAD.with(|number| {
        if number.get() == UNKNOWN_THREAD {
            number.set(NEXT_THREAD.fetch_add(1, Ordering::Relaxed));
        }
        number.get()
    })
}

/// The rank of a topic in the registry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TopicId(pub u16);

/// Fixed (format): the words of the arguments of a condition of a wait on topics, and of what it
/// finds (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): its arguments (a track, a kind, a
/// step aimed at) and what it finds (a step, a state) each fit in four.
pub const TOPIC_WAIT_WORDS: usize = 4;

/// The arguments of a condition of a wait on topics, or what it found.
pub type TopicWaitWords = [u64; TOPIC_WAIT_WORDS];

/// A condition a module declares with its commands, judged by a wait on its topics
/// (`ObserveCtx::wait_on_topics`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1 and §3.7.3): on the state the module published, on each event of the topics, and how its answer
/// is made. Shared by every wait of the command, `'static`, without a type parameter.
pub trait TopicCondition: Sync {
    /// Whether the condition holds on the state the module published now
    /// (`crate::published`): what it found, `None` when it does not hold.
    fn holds(&self, registry: &Registry, args: &TopicWaitWords) -> Option<TopicWaitWords>;
    /// Whether `event`, of one of the topics of the wait, meets the condition: what it found.
    /// The registry is given so that a condition may judge the state again on an event that says
    /// it was published.
    fn met(
        &self,
        registry: &Registry,
        event: &EventRecord,
        args: &TopicWaitWords,
    ) -> Option<TopicWaitWords>;
    /// The answer of the call: what the condition found, `None` when it was not reached by the
    /// deadline; `lost`, the events of its topics lost while it waited; `args`, its arguments,
    /// so that an answer not reached says the state it reads of what it waited on.
    fn answer(
        &self,
        found: Option<TopicWaitWords>,
        lost: u64,
        registry: &Registry,
        args: &TopicWaitWords,
    ) -> Box<dyn t3dd_reflect::Reflect + Send>;
    /// What the module does to publish its state again when a wait has just counted itself
    /// without the condition holding: the transition it may have missed while it counted itself
    /// is then said by an event it reads. Nothing by default.
    fn nudge(&self, _registry: &Registry) {}
}

/// A wait on topics, as a handler gives it (`ObserveCtx::wait_on_topics`): the topics, resolved
/// once by the module, the wait asked, the arguments of the condition, and the condition.
pub struct TopicWait<'w> {
    /// The topics whose events the condition judges.
    pub topics: &'w [TopicId],
    /// How long to wait, bounded by `event.read_wait_max_ms`; 0 answers at once.
    pub wait_ms: u32,
    /// The arguments of the condition.
    pub args: TopicWaitWords,
    /// The condition.
    pub condition: &'static dyn TopicCondition,
}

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
    pub payload: EventPayload,
}

impl EventRecord {
    /// The record of an event of `topic`, not numbered yet: what an emitter writes, and the
    /// sorter's own `event.gap`.
    fn unnumbered(
        topic: TopicId,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        payload: EventPayload,
    ) -> Self {
        Self {
            seq: 0,
            topic: topic.0,
            track: track.to_raw(),
            tick: tick.0,
            invocation: (invocation.source.to_word(), invocation.seq),
            payload,
        }
    }
}

impl FixedRecord for EventRecord {
    const WORDS: usize = EVENT_HEADER_WORDS + EVENT_PAYLOAD_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out[0] = self.seq;
        out[1] = (u64::from(self.topic) << 48)
            | (u64::from(self.track) << 32)
            | u64::from(self.invocation.1);
        out[2] = self.tick;
        out[3] = self.invocation.0;
        out[EVENT_HEADER_WORDS..Self::WORDS].copy_from_slice(&self.payload);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut payload = [0; EVENT_PAYLOAD_WORDS];
        payload.copy_from_slice(&words[EVENT_HEADER_WORDS..Self::WORDS]);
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
    /// Its subscriptions: what `event.max_subscriptions` bounds. Its readers, the count `emit`
    /// reads, are in `EventHub::readers`.
    subscriptions: AtomicU32,
    /// Its queue, made at its first subscriber, with the places of its ring, converted by
    /// that subscription (`event.ring_capacity`).
    queue: OnceLock<(BoundedQueue<EventRecord>, NonZeroUsize)>,
    lost: AtomicU64,
    reader: OnceLock<RingReader<EventRecord>>,
    /// The global number of the newest record its ring let go, 0 before any: a reader
    /// asking for events after an older number is told a gap.
    dropped: AtomicU64,
    /// The marks of losses of its ring so far, twice, less one while the sorter pushes the last
    /// (`MarkCount`).
    marks: AtomicU64,
}

impl TopicState {
    /// Makes its queue, of `places`, at its first reader; a later reader finds it made.
    fn open_queue(&self, places: NonZeroUsize) {
        self.queue
            .get_or_init(|| (BoundedQueue::new(places), places));
    }
}

/// The topics of a registry.
pub(crate) struct EventHub {
    pub(crate) topics: Box<[TopicState]>,
    /// The topics this crate emits itself, found once.
    pub(crate) core: CoreTopics,
    /// The readers of each topic, by rank: its subscriptions, the waits of an end on it, the waits on
    /// topics and the reads of events that wait
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3): the one count `emit` reads, so that an
    /// event nobody reads is never built. Shared with those waits, which give their
    /// count back however they go.
    pub(crate) readers: Arc<[AtomicU32]>,
    next_subscription: AtomicU64,
    sorter_taken: AtomicBool,
    /// Whether a record waits in a queue for the sorter, or a loss for its mark: raised by the
    /// emitter that finds it lowered, lowered by the sorter at the start of its pass. A pass
    /// that finds it lowered reads nothing else (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
    pending: CacheAligned<AtomicBool>,
    /// The number of the thread the sorter sorts on (`thread_number`), set by the service as it
    /// starts to run its lots there (`Registry::sort_on_this_thread`), `UNKNOWN_THREAD` before:
    /// an emitter on another thread that raises `pending` wakes the service, which sorts at rest
    /// without a lot, or in its next lot; one on that thread (an emitter of a lot) does not, the
    /// pass of the lot coming after it.
    sorting_thread: CacheAligned<AtomicU64>,
    /// The subscriptions: their source, their topics, where each read last. Touched by the
    /// immediate commands `event.*` and the end of a source, never by a frame.
    subscriptions: Mutex<Vec<Subscription>>,
    /// The global number the sorter has numbered up to at the end of its last pass: a
    /// reader never reads past it, so that a pass half seen is never read out of order.
    level: AtomicU64,
    /// The waits of events (`event.read` with a duration) on each topic, by rank, counted
    /// while each lives (`crate::jobs::Waiting`): a pass of the sorter that numbers a record
    /// of a topic one waits on wakes the endpoint, which serves those waits.
    pub(crate) waited: std::sync::Arc<[AtomicU32]>,
    /// The places of the local sources that hold a subscription to each topic, by rank, one bit
    /// per place (`command.local.sources_max` is at most 64): a pass of the sorter that numbers a
    /// record of a topic wakes each of them, once (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1). Written under the lock of the subscriptions.
    pub(crate) local_readers: Box<[AtomicU64]>,
    /// The subscriptions of the other sources (those the endpoint serves) to each topic, by rank:
    /// with the waits of events and of an end (`waited`), what wakes the endpoint, one count
    /// read alone (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    pub(crate) remote_subscriptions: Box<[AtomicU32]>,
    /// The reads of events after a number made so far (`read_events`): what the tests of the
    /// waits count.
    #[cfg(test)]
    pub(crate) reads_after: AtomicU64,
}

/// What a connection holds as long as it lives, and drops with it: its subscriptions watch it.
pub(crate) type SourceLife = std::sync::Arc<()>;

/// Why a subscription was refused, as its check read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SubscribeRefusal {
    /// The setting `event.ring_capacity`, at `capacity`, gives a ring no place.
    NoRing { capacity: u32 },
    /// `topic` holds `max` subscriptions already (`event.max_subscriptions`).
    Full { topic: TopicId, max: u32 },
    /// A topic this registry does not know, or its table lost to a panic.
    Unknown,
}

/// One subscription.
struct Subscription {
    id: SubscriptionId,
    source: SourceId,
    /// What its connection holds as long as it lives, for one made by a call of it.
    life: Option<std::sync::Weak<()>>,
    topics: Vec<TopicId>,
    /// Per topic: the number in its ring read last.
    cursors: Vec<u64>,
    /// Per topic: the total of losses its marks carried, as last told to it; born with the
    /// total of the topic then, so losses from before it are never its.
    losses: Vec<u64>,
    /// Per topic: the number of the last mark of losses accounted for; born with the marks
    /// pushed then.
    marks: Vec<u64>,
}

/// The step a mark of losses carries in place of a step: no event is dated so far.
const LOSS_MARK: u64 = u64::MAX;

/// The atomics the protocol of a wait of an end is written over (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
/// §3.7.3): the hardware's in the engine, the model checker's in its test. The
/// protocol is the one code both run: the model calls it, it does not copy it.
pub(crate) trait EndingAtomics {
    /// The count of the readers of a topic.
    type Count: ReaderCount;
    /// A fence.
    fn fence(order: Ordering);
}

/// The count of the readers of a topic.
pub(crate) trait ReaderCount: Sync {
    /// One more reader; the count before.
    fn add_reader(&self, order: Ordering) -> u32;
    /// The count.
    fn readers(&self, order: Ordering) -> u32;
}

impl ReaderCount for AtomicU32 {
    #[inline]
    fn add_reader(&self, order: Ordering) -> u32 {
        self.fetch_add(1, order)
    }

    #[inline]
    fn readers(&self, order: Ordering) -> u32 {
        self.load(order)
    }
}

/// The atomics of the hardware.
pub(crate) struct Hardware;

impl EndingAtomics for Hardware {
    type Count = AtomicU32;

    #[inline]
    fn fence(order: Ordering) {
        core::sync::atomic::fence(order);
    }
}

/// The side of the wait of an end, at its registration: it counts itself among the readers of
/// `count`, then passes a sequentially consistent fence; only then does it read the outcome of
/// the module. Either it sees the outcome, or the module sees it counted and emits the event of
/// the end: the two writes, the two fences, the two reads crossed.
#[inline]
pub(crate) fn count_ending_reader<'c, A: EndingAtomics>(
    counts: impl IntoIterator<Item = &'c A::Count>,
) where
    A::Count: 'c,
{
    for count in counts {
        count.add_reader(Ordering::SeqCst);
    }
    A::fence(Ordering::SeqCst);
}

/// The side of the module, once it wrote the outcome of a request: a sequentially consistent
/// fence, then whether anyone reads the topic of `count`, the wait of that end among them.
#[inline]
pub(crate) fn listened_after_outcome<A: EndingAtomics>(count: &A::Count) -> bool {
    A::fence(Ordering::SeqCst);
    count.readers(Ordering::Acquire) > 0
}

/// Whether `record` is a mark of losses: the sorter numbers it like an event, in the ring of
/// its topic, with the total its queue lost so far (`payload[0]`), the count lost since the
/// mark before (`payload[1]`) and its own number in the topic (`payload[2]`). A reader meets
/// it once, at its place in the order, and says the gap then: never twice, never a silence.
/// A subscription says what the total grew by since it last told one, so a mark its ring
/// let go is told by the next one; the place of that mark, told as a record overwritten,
/// is taken back then: a mark is never an event lost.
fn is_loss_mark(record: &EventRecord) -> bool {
    record.tick == LOSS_MARK
}

/// Fixed (structure): the counts of a mark of losses, as a sequence lock counts: odd while it is
/// pushed, even once it is.
const COUNTS_PER_MARK: u64 = 2;

/// The marks of losses of a topic, as `TopicState::marks` counts them: the sorter, its one
/// writer, makes it odd before it pushes a mark in the ring and even once it did (the count of
/// a sequence lock), so that a subscription knows whether the last one is before its birth.
#[derive(Clone, Copy, PartialEq, Eq)]
struct MarkCount(u64);

impl MarkCount {
    /// The count while the mark numbered `mark` is pushed.
    const fn pushing(mark: u64) -> Self {
        Self(COUNTS_PER_MARK * mark - 1)
    }

    /// The count once the mark numbered `mark` is in the ring.
    const fn pushed(mark: u64) -> Self {
        Self(COUNTS_PER_MARK * mark)
    }

    /// The number of the last mark, in the ring or on its way there.
    const fn last(self) -> u64 {
        self.0.div_ceil(COUNTS_PER_MARK)
    }

    /// Whether the last mark is on its way to the ring.
    const fn is_pushing(self) -> bool {
        !self.0.is_multiple_of(COUNTS_PER_MARK)
    }
}

impl TopicState {
    /// Where a subscription born now starts: the newest record of the ring, and the number of
    /// the last mark of losses at or before it. Read again when the sorter counted a mark
    /// meanwhile: it went on, and a pass writes one mark of a topic at most.
    fn birth(&self) -> (u64, u64) {
        loop {
            let count = MarkCount(self.marks.load(Ordering::Acquire));
            let reader = self.reader.get();
            let cursor = reader.map_or(0, RingReader::newest);
            if self.marks.load(Ordering::Acquire) != count.0 {
                continue;
            }
            // Nothing follows a mark in the ring before its count is even: on its way still, it
            // is the newest record, or it is not there yet.
            let there = !count.is_pushing()
                || reader.is_some_and(|reader| {
                    matches!(reader.get(cursor), t3dd_collections::RingRead::Record(record)
                        if is_loss_mark(&record) && record.payload[2] == count.last())
                });
            return (cursor, count.last() - u64::from(!there));
        }
    }
}

/// The number in the ring of `reader` to read after so as to read the events numbered
/// after `after`: found by halving, never by reading the ring from its start.
fn ring_cursor(reader: &RingReader<EventRecord>, after: u64) -> u64 {
    let newest = reader.newest();
    let capacity = u64::try_from(reader.capacity()).unwrap_or(u64::MAX);
    let (mut low, mut high) = (newest.saturating_sub(capacity).max(1), newest + 1);
    // The first number of the ring whose event is numbered after `after`, in `low..high`.
    while low < high {
        let middle = low.midpoint(high);
        match reader.get(middle) {
            t3dd_collections::RingRead::Record(record) if record.seq > after => high = middle,
            t3dd_collections::RingRead::Record(_) | t3dd_collections::RingRead::Overwritten => {
                low = middle + 1;
            }
            t3dd_collections::RingRead::NotYet => high = middle,
        }
    }
    low.saturating_sub(1)
}

impl EventHub {
    pub(crate) fn new(topics: impl Iterator<Item = &'static TopicDecl>) -> Self {
        let topics: Box<[TopicState]> = topics
            .map(|decl| TopicState {
                decl,
                subscriptions: AtomicU32::new(0),
                queue: OnceLock::new(),
                lost: AtomicU64::new(0),
                reader: OnceLock::new(),
                dropped: AtomicU64::new(0),
                marks: AtomicU64::new(0),
            })
            .collect();
        let topics_len = topics.len();
        let find = |name: &str| topic_named(&topics, name);
        let core = CoreTopics {
            job_progress: find("job.progress"),
            job_finished: find("job.finished"),
            history_changed: find("history.changed"),
            history_trimmed: find("history.trimmed"),
            by_rank: CoreTopic::ALL.map(|topic| find(topic.name())),
        };
        Self {
            topics,
            core,
            readers: (0..topics_len).map(|_| AtomicU32::new(0)).collect(),
            next_subscription: AtomicU64::new(1),
            sorter_taken: AtomicBool::new(false),
            pending: CacheAligned(AtomicBool::new(false)),
            sorting_thread: CacheAligned(AtomicU64::new(UNKNOWN_THREAD)),
            subscriptions: Mutex::new(Vec::new()),
            level: AtomicU64::new(0),
            waited: (0..topics_len).map(|_| AtomicU32::new(0)).collect(),
            local_readers: (0..topics_len).map(|_| AtomicU64::new(0)).collect(),
            remote_subscriptions: (0..topics_len).map(|_| AtomicU32::new(0)).collect(),
            #[cfg(test)]
            reads_after: AtomicU64::new(0),
        }
    }

    /// The count of the readers of `topic`; `None` for a topic not here.
    pub(crate) fn readers_of(&self, topic: TopicId) -> Option<&AtomicU32> {
        self.readers.get(usize::from(topic.0))
    }

    /// The reading end of the ring of `topic`, once the sorter made it.
    fn reader_of(&self, topic: TopicId) -> Option<&RingReader<EventRecord>> {
        self.topics
            .get(usize::from(topic.0))
            .and_then(|state| state.reader.get())
    }
}

/// The topic of `name` among `topics`.
fn topic_named(topics: &[TopicState], name: &str) -> Option<TopicId> {
    topics
        .iter()
        .position(|topic| topic.decl.name == name)
        .and_then(|rank| u16::try_from(rank).ok())
        .map(TopicId)
}

/// The topics this crate emits itself, by rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct CoreTopics {
    pub(crate) job_progress: Option<TopicId>,
    pub(crate) job_finished: Option<TopicId>,
    pub(crate) history_changed: Option<TopicId>,
    pub(crate) history_trimmed: Option<TopicId>,
    /// The other topics of the foundation, by the rank of `CoreTopic`.
    pub(crate) by_rank: [Option<TopicId>; CoreTopic::ALL.len()],
}

/// The other topics the foundation emits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CoreTopic {
    /// `command.catalog_changed {fingerprint}`.
    CatalogChanged,
    /// `command.applied {command, status, track, tick}`.
    Applied,
    /// `confirmation.requested {token, command}`.
    ConfirmationRequested,
    /// `confirmation.resolved {token, outcome}`: 1 approved; any other outcome, 0 refused, 2
    /// expired or 3 withdrawn by the end or the stop of its replay, or one unknown, is not an
    /// approval.
    ConfirmationResolved,
    /// `gesture.closed {gesture, reason}`: 0 closed, 1 expired.
    GestureClosed,
    /// `persist.write_resumed {batch, files, outcome}`.
    WriteResumed,
    /// `play.player.added {track, player}`.
    PlayerAdded,
    /// `play.player.removed {track, player}`.
    PlayerRemoved,
    /// `event.gap {topic, lost}`.
    Gap,
    /// `job.paused {job}`.
    JobPaused,
    /// `job.resumed {job}`.
    JobResumed,
}

// Every one, by rank, the length of the table of their topics.
t3dd_base::define_choice_table!(pub(crate) CoreTopic {
    CatalogChanged,
    Applied,
    ConfirmationRequested,
    ConfirmationResolved,
    GestureClosed,
    WriteResumed,
    PlayerAdded,
    PlayerRemoved,
    Gap,
    JobPaused,
    JobResumed
});

impl CoreTopic {
    /// The name of the topic.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::CatalogChanged => "command.catalog_changed",
            Self::Applied => "command.applied",
            Self::ConfirmationRequested => "confirmation.requested",
            Self::ConfirmationResolved => "confirmation.resolved",
            Self::GestureClosed => "gesture.closed",
            Self::WriteResumed => "persist.write_resumed",
            Self::PlayerAdded => "play.player.added",
            Self::PlayerRemoved => "play.player.removed",
            Self::Gap => "event.gap",
            Self::JobPaused => "job.paused",
            Self::JobResumed => "job.resumed",
        }
    }
}

/// The refusal of a subscription number this connection does not hold.
fn no_subscription() -> CommandError {
    built(
        codes::NOT_FOUND,
        "no subscription of that number for this connection".to_owned(),
    )
}

impl Registry {
    /// Emits a topic of the foundation: one atomic read when nobody listens.
    pub(crate) fn emit_core<const WORDS: usize>(
        &self,
        topic: CoreTopic,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        words: [u64; WORDS],
    ) {
        const { assert!(WORDS <= EVENT_PAYLOAD_WORDS) };
        if let Some(topic) = self.events.core.by_rank[topic.rank()] {
            let mut payload = [0; EVENT_PAYLOAD_WORDS];
            for (place, word) in payload.iter_mut().zip(words) {
                *place = word;
            }
            self.emit(topic, track, tick, invocation, payload);
        }
    }

    /// Tells the readers of this registry that `next` replaces it, a reload:
    /// `command.catalog_changed {fingerprint, generation}`, the fingerprint by its first
    /// eight bytes. Called at the exchange, while this one still serves.
    pub fn announce_replacement(&self, next: &Registry) {
        self.announce_catalog(next.fingerprint(), next.generation());
    }

    /// `command.catalog_changed {fingerprint, generation}` from this registry: the one writer of
    /// the topic, for a reload (`announce_replacement`) and, under the option `federation`, for
    /// each generation the commands of a provider make (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    pub(crate) fn announce_catalog(
        &self,
        fingerprint: t3dd_collections::ContentHash,
        generation: u64,
    ) {
        self.emit_core(
            CoreTopic::CatalogChanged,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [fingerprint.head_word(), generation, 0],
        );
    }

    /// `persist.write_resumed {batch, files, outcome}`.
    /// The batch by its number and the token of the process that wrote it (two words):
    /// the number alone names a batch only within its process.
    pub(crate) fn write_resumed(
        &self,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        outcome: &crate::persist::ResumeOutcome,
    ) {
        let token = outcome.batch_token();
        self.emit_core(
            CoreTopic::WriteResumed,
            track,
            tick,
            invocation,
            [
                outcome.batch_number(),
                u64::try_from(outcome.files.len()).unwrap_or(u64::MAX),
                outcome.kind as u64,
                u64::try_from(token >> 64).unwrap_or(0),
                u64::try_from(token & u128::from(u64::MAX)).unwrap_or(0),
            ],
        );
    }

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
                    recorded.document.raw().to_word(),
                    u64::from(recorded.removed_steps),
                    recorded.removed_bytes,
                    0,
                    0,
                    0,
                ],
            );
        }
    }

    /// `history.changed {document, step, revision}`, once for each of `changed`.
    pub(crate) fn history_changed(
        &self,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        changed: &[crate::history::ChangedDocument],
    ) {
        let Some(topic) = self.events.core.history_changed else {
            return;
        };
        for (document, step, revision) in changed {
            self.emit(
                topic,
                track,
                tick,
                invocation,
                [document.raw().to_word(), step.0, revision.0, 0, 0, 0],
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
        words: [u64; JOB_EVENT_WORDS],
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
                [job.raw().to_word(), words[0], words[1], 0, 0, 0],
            );
        }
    }
}

/// Fixed (structure): the topics a wait of an end reads, `done` and `failed`.
pub(crate) const ENDING_TOPICS: usize = 2;

/// One less on `count`, never below zero: a count already at zero stays there.
pub(crate) fn release_count(count: &AtomicU32) {
    let _released = count
        .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
            count.checked_sub(1)
        })
        .is_ok();
}

/// The one sorter of a host: it numbers the records and writes the rings. Owned by the service
/// loop of the host, which sorts at each lot after the last emitter of the lot
/// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md): the entry point, the link, MCP and a window read the
/// rings without a lock and never sort.
pub struct EventSorter {
    rings: Vec<Option<SequencedRing<EventRecord>>>,
    next: u64,
    /// The records lost by each topic, as last told by `event.gap`.
    lost_told: Vec<u64>,
    /// The topics this pass numbered a record of, by rank: cleared at its end.
    numbered: Vec<bool>,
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
    /// The level of the sorter a read after a number went up to (`read_events`): what the
    /// sorter numbers after it is all a later read can find new. 0 for the other reads.
    pub(crate) level: u64,
    /// Whether a read after a number stopped at its `limit` of records, marks of losses
    /// included: more records wait past `last`. False for the other reads.
    pub(crate) more: bool,
}

impl Registry {
    /// The topic of `name`.
    pub fn topic(&self, name: &str) -> Option<TopicId> {
        topic_named(&self.events.topics, name)
    }

    /// How many read `topic`, by its identity: its subscriptions, the waits of an end on it,
    /// the reads of events that wait and
    /// the waits on topics that count it (`ObserveCtx::wait_on_topics`); one atomic read, no
    /// search by name (a module finds its topics once by `topic`, then reads this at each of its
    /// passes). 0 for a topic this registry does not know.
    pub fn subscribers(&self, topic: TopicId) -> u32 {
        self.events
            .readers_of(topic)
            .map_or(0, |count| count.load(Ordering::Acquire))
    }

    /// The topics declared, each with its subscriptions.
    pub fn topic_decls(&self) -> impl Iterator<Item = (&'static TopicDecl, u32)> + '_ {
        self.events
            .topics
            .iter()
            .map(|topic| (topic.decl, topic.subscriptions.load(Ordering::Relaxed)))
    }

    /// The topic `topic`, by its rank, with its subscriptions: one look, no walk along the
    /// others. `None` for a topic this registry does not know.
    pub(crate) fn topic_decl(&self, topic: TopicId) -> Option<(&'static TopicDecl, u32)> {
        self.events
            .topics
            .get(usize::from(topic.0))
            .map(|state| (state.decl, state.subscriptions.load(Ordering::Relaxed)))
    }

    /// Emits an event: one atomic read and nothing else when nobody listens; otherwise a
    /// fixed record into a lock-free queue, and a read of the mark « something waits ». The
    /// first event since the last pass of the sorter, emitted from another thread than the
    /// sorter's, wakes the service (an `unpark` of its thread, `raise_pending`). Never
    /// allocates, never waits.
    pub fn emit(
        &self,
        topic: TopicId,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        payload: EventPayload,
    ) -> bool {
        if self.subscribers(topic) == 0 {
            return false;
        }
        self.push_event(topic, track, tick, invocation, payload)
    }

    /// Emits the event that ends a request whose outcome the caller has just written
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3): a sequentially consistent fence
    /// between the outcome and the read of the readers, so that a wait of that end that
    /// registers meanwhile either reads the outcome or is read here, and this event reaches it.
    /// A module one of whose commands declares an `ending` emits the events of its ends by this
    /// call. As `emit` otherwise: one fence and one atomic read when nobody listens.
    pub fn emit_after_outcome(
        &self,
        topic: TopicId,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        payload: EventPayload,
    ) -> bool {
        let Some(count) = self.events.readers_of(topic) else {
            return false;
        };
        if !listened_after_outcome::<Hardware>(count) {
            return false;
        }
        self.push_event(topic, track, tick, invocation, payload)
    }

    /// Counts a wait of an end among the readers of `topics`, then passes the fence of its side
    /// of the protocol (`count_ending_reader`): the queue of a topic is made at its first
    /// reader, as for a subscription, but no place of subscription is taken. A topic whose ring
    /// would hold no place (`event.ring_capacity` at 0) gets no queue: its events are never
    /// written, and the wait reads the outcome at its deadline.
    pub(crate) fn count_ending_reader(&self, topics: &[TopicId]) {
        self.open_queues_of(topics);
        count_ending_reader::<Hardware>(
            topics
                .iter()
                .filter_map(|topic| self.events.readers_of(*topic)),
        );
    }

    /// Counts a wait on topics among the readers of `topics` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    /// §3.7.1 and §3.7.3): the count `emit` reads, never
    /// a place of subscription, each advanced in the one total order; no fence. The queue of a
    /// topic is made at its first reader, as for a wait of an end.
    pub(crate) fn count_topic_reader(&self, topics: &[TopicId]) {
        self.open_queues_of(topics);
        for count in topics
            .iter()
            .filter_map(|topic| self.events.readers_of(*topic))
        {
            count.add_reader(Ordering::SeqCst);
        }
    }

    /// Makes the queue of each of `topics` that has none, at its first reader: none when a ring
    /// would hold no place (`event.ring_capacity` at 0).
    fn open_queues_of(&self, topics: &[TopicId]) {
        if let Some(places) = capacity(LiveSettings::get(&self.live.event_ring_capacity)) {
            for topic in topics {
                if let Some(state) = self.events.topics.get(usize::from(topic.0)) {
                    state.open_queue(places);
                }
            }
        }
    }

    /// Writes a record of `topic` into its queue: what `emit` does once someone reads it.
    fn push_event(
        &self,
        topic: TopicId,
        track: TrackId,
        tick: TickIndex,
        invocation: InvocationId,
        payload: EventPayload,
    ) -> bool {
        let Some(state) = self.events.topics.get(usize::from(topic.0)) else {
            return false;
        };
        let Some((queue, _)) = state.queue.get() else {
            return false;
        };
        let record = EventRecord::unnumbered(topic, track, tick, invocation, payload);
        // Sequentially consistent, as the push and the pop of the queue: an emitter that finds
        // `pending` raised already has its record, or its loss, seen by the pass that lowers it.
        let pushed = queue.push(record).is_ok();
        if !pushed {
            state.lost.fetch_add(1, Ordering::SeqCst);
        }
        self.raise_pending();
        pushed
    }

    /// Raises the mark « something waits for the sorter », read before it is written: one read
    /// when it is raised already; a write, and a wake of the service from a thread other than
    /// the sorter's, only when this emitter raises it: the service then sorts (a pass alone, in a
    /// host without a track). The sorter's thread is compared to the number this thread keeps
    /// once (`thread_number`), never `UNKNOWN_THREAD`: not said yet, it wakes all the same.
    fn raise_pending(&self) {
        let pending = &self.events.pending.0;
        if pending.load(Ordering::SeqCst) || pending.swap(true, Ordering::SeqCst) {
            return;
        }
        if self.events.sorting_thread.0.load(Ordering::Relaxed) != thread_number() {
            self.wake_service_for_events();
        }
    }

    /// The calling thread is the one the sorter sorts on from now on: an emitter on it (an
    /// emitter of the lots of the service) wakes nothing, an emitter on another thread wakes the
    /// service when it raises the mark « something waits ». Called by the service as it starts
    /// to run its lots on this thread; before, every emitter that raises the mark wakes it.
    pub fn sort_on_this_thread(&self) {
        // Relaxed: only whether an emitter wakes the service reads it, and a wake too many is
        // harmless.
        self.events
            .sorting_thread
            .0
            .store(thread_number(), Ordering::Relaxed);
    }

    /// Whether something waits for the sorter: what the service reads where it decides to sleep,
    /// to sort without a lot the events another thread emitted. One atomic read.
    pub fn events_pending(&self) -> bool {
        self.events.pending.0.load(Ordering::SeqCst)
    }

    /// The shortest time between two passes at rest of the sorter of the host
    /// (`event.sort_interval_us`), as the registry keeps it up to date: one relaxed read, made by
    /// a pass that runs.
    pub fn event_sort_interval(&self) -> NanoDuration {
        NanoDuration::from_micros(u64::from(LiveSettings::get(
            &self.live.event_sort_interval_us,
        )))
    }

    /// Subscribes `source` to `topics`: the queue of a topic is allocated at its first
    /// subscriber; nothing is built for a topic nobody reads. `None` when a topic has
    /// `event.max_subscriptions` already, or when `event.ring_capacity` is 0: a ring of no
    /// place is never made.
    pub fn subscribe(&self, source: SourceId, topics: &[TopicId]) -> Option<SubscriptionId> {
        self.subscribe_as(source, None, topics).ok()
    }

    /// `subscribe`, with why it was refused, and `life`, what its connection drops when it goes:
    /// a subscription whose connection was dropped without its end (`end_source`) is given back
    /// by the next one made, whoever makes it, so that none holds a place for ever.
    pub(crate) fn subscribe_as(
        &self,
        source: SourceId,
        life: Option<&SourceLife>,
        topics: &[TopicId],
    ) -> Result<SubscriptionId, SubscribeRefusal> {
        let max = LiveSettings::get(&self.live.event_max_subscriptions);
        // The places of the queue and of the ring of a topic, converted once here: 0 refuses
        // the subscription, never raised to one place.
        let ring = LiveSettings::get(&self.live.event_ring_capacity);
        let places = capacity(ring).ok_or(SubscribeRefusal::NoRing { capacity: ring })?;
        let mut table = self
            .events
            .subscriptions
            .lock()
            .map_err(|_| SubscribeRefusal::Unknown)?;
        self.end_where(&mut table, |held| {
            held.life
                .as_ref()
                .is_some_and(|life| life.strong_count() == 0)
        });
        for topic in topics {
            let state = self
                .events
                .topics
                .get(usize::from(topic.0))
                .ok_or(SubscribeRefusal::Unknown)?;
            if state.subscriptions.load(Ordering::Acquire) >= max {
                return Err(SubscribeRefusal::Full { topic: *topic, max });
            }
        }
        let mut cursors = Vec::with_capacity(topics.len());
        let mut losses = Vec::with_capacity(topics.len());
        let mut marks = Vec::with_capacity(topics.len());
        for topic in topics {
            if let Some(state) = self.events.topics.get(usize::from(topic.0)) {
                state.open_queue(places);
                state.subscriptions.fetch_add(1, Ordering::AcqRel);
                if let Some(count) = self.events.readers_of(*topic) {
                    count.fetch_add(1, Ordering::AcqRel);
                }
                self.subscription_made(source, *topic);
                // From now on: what came before is not this subscription's, its losses
                // neither.
                let (cursor, mark) = state.birth();
                cursors.push(cursor);
                losses.push(state.lost.load(Ordering::Acquire));
                marks.push(mark);
            }
        }
        let id = SubscriptionId(
            self.events
                .next_subscription
                .fetch_add(1, Ordering::Relaxed),
        );
        table.push(Subscription {
            id,
            source,
            life: life.map(std::sync::Arc::downgrade),
            topics: topics.to_vec(),
            cursors,
            losses,
            marks,
        });
        Ok(id)
    }

    /// Takes out of `held` the subscriptions that ended otherwise than by `event.unsubscribe`.
    pub(crate) fn keep_subscribed(&self, held: &mut Vec<SubscriptionId>) {
        if let Ok(table) = self.events.subscriptions.lock() {
            held.retain(|id| table.iter().any(|living| living.id == *id));
        }
    }

    /// Ends the subscription `id` of `source`: refused for another source's.
    pub fn unsubscribe(&self, source: SourceId, id: SubscriptionId) -> Result<(), CommandError> {
        let mut table = self
            .events
            .subscriptions
            .lock()
            .map_err(|_| crate::gate::internal())?;
        let rank = table
            .iter()
            .position(|subscription| subscription.id == id && subscription.source == source)
            .ok_or_else(no_subscription)?;
        let subscription = table.swap_remove(rank);
        self.release_topics(source, &subscription.topics, &table);
        drop(table);
        Ok(())
    }

    /// The end of a source: what a cut does (`cut_source`), and its leaving of the tracks it played
    /// on (`leave_tracks`).
    pub fn end_source(&self, source: &mut crate::endpoint::CallSource) {
        self.cut_source(source);
        self.leave_tracks(source);
    }

    /// The end of a connection whose client may take its source back: its subscriptions given back,
    /// its waits dropped, and the keys of request of the calls that will never be answered let go. The
    /// buttons it holds keep their places: whoever keeps the source calls `leave_tracks` once its
    /// client may no more come back in time.
    pub fn cut_source(&self, source: &mut crate::endpoint::CallSource) {
        self.end_subscriptions(source.id());
        // Its calls waiting for a person, approved ones too, leave the table with it; so do its
        // waits that only a service of the waits answers (events, the report of a job). The
        // calls queued for a boundary, its jobs and its prepared calls are answered all the
        // same, through the outbound queue: their keys stay in flight.
        // A source with no key in flight builds no list. The keys are let go out of the lock of
        // the confirmations, which a call of the gate may wait for on another thread.
        if source.holds_keys_in_flight() {
            let mut parked = Vec::new();
            self.confirmations
                .drop_source(source.id(), Some(&mut parked));
            source.drop_keys_in_flight(&parked);
        } else {
            self.confirmations.drop_source(source.id(), None);
        }
        source.subscriptions.clear();
        // Its waits of an end gone with it: their modules are told now, no wake for them.
        for waiting in &mut source.waits {
            waiting.let_go();
        }
        source.waits.clear();
        self.end_owed_endings();
    }

    /// Marks on each track `source` played on that it left: the places of the buttons it holds go to
    /// the presses that find no other. Nothing for a source that played nowhere since.
    pub fn leave_tracks(&self, source: &mut crate::endpoint::CallSource) {
        let played_on = core::mem::take(&mut source.played_on);
        self.mark_live_left(source.leaving(), played_on);
    }

    /// Ends every subscription of `source`: what the end of a connection does (`end_source`).
    pub(crate) fn end_subscriptions(&self, source: SourceId) {
        if let Ok(mut table) = self.events.subscriptions.lock() {
            self.end_where(&mut table, |held| held.source == source);
        }
    }

    /// Ends each subscription of `table` that `ends` says; nothing allocated when none does.
    fn end_where(&self, table: &mut Vec<Subscription>, ends: impl Fn(&Subscription) -> bool) {
        while let Some(rank) = table.iter().position(&ends) {
            let gone = table.swap_remove(rank);
            self.release_topics(gone.source, &gone.topics, table);
        }
    }

    /// The readers of `topics` given back, of a subscription of `source` gone; under the lock of
    /// the subscriptions, `table` what it holds now. A local source that holds no other
    /// subscription to a topic is no longer woken for it.
    fn release_topics(&self, source: SourceId, topics: &[TopicId], table: &[Subscription]) {
        let local = source.local_place();
        for topic in topics {
            let rank = usize::from(topic.0);
            if let Some(state) = self.events.topics.get(rank) {
                release_count(&state.subscriptions);
            }
            match local {
                Some(place) => {
                    let still = table
                        .iter()
                        .any(|held| held.source == source && held.topics.contains(topic));
                    if !still && let Some(bits) = self.events.local_readers.get(rank) {
                        bits.fetch_and(!(1 << place), Ordering::AcqRel);
                    }
                }
                None => {
                    if let Some(count) = self.events.remote_subscriptions.get(rank) {
                        release_count(count);
                    }
                }
            }
            if let Some(count) = self.events.readers_of(*topic) {
                release_count(count);
            }
        }
    }

    /// A subscription of `source` to `topic` is made: a local source is woken for it, apart
    /// from the endpoint (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1); another source counts among those the endpoint
    /// is woken for. Under the lock of the subscriptions.
    fn subscription_made(&self, source: SourceId, topic: TopicId) {
        let rank = usize::from(topic.0);
        match source.local_place() {
            Some(place) => {
                if let Some(bits) = self.events.local_readers.get(rank) {
                    bits.fetch_or(1 << place, Ordering::AcqRel);
                }
            }
            None => {
                if let Some(count) = self.events.remote_subscriptions.get(rank) {
                    count.fetch_add(1, Ordering::AcqRel);
                }
            }
        }
    }

    /// Reads the subscription `id` of `source` from where it read last, at most `limit`
    /// events, up to the level the sorter reached; its gaps are the records overwritten
    /// before it read them and the marks of losses it meets, each told once.
    pub fn read_subscription(
        &self,
        source: SourceId,
        id: SubscriptionId,
        limit: usize,
    ) -> Result<EventsRead, CommandError> {
        let level = self.events.level.load(Ordering::Acquire);
        let mut table = self
            .events
            .subscriptions
            .lock()
            .map_err(|_| crate::gate::internal())?;
        let subscription = table
            .iter_mut()
            .find(|subscription| subscription.id == id && subscription.source == source)
            .ok_or_else(no_subscription)?;
        let mut read = EventsRead::default();
        // Each record read with the records of its ring overwritten just before it.
        let mut found: Vec<(usize, u64, EventRecord, u64)> = Vec::new();
        // Per topic: the records overwritten before the one the read stopped on, and the
        // number to read after once they are told.
        let mut tails: Vec<Option<(u64, u64)>> = vec![None; subscription.topics.len()];
        for (rank, (topic, cursor)) in subscription
            .topics
            .iter()
            .zip(subscription.cursors.iter_mut())
            .enumerate()
        {
            let Some(reader) = self.events.reader_of(*topic) else {
                continue;
            };
            let mut taken = 0;
            // The next number not yet accounted for: read, or told overwritten.
            let mut next = *cursor + 1;
            reader.read_after_while(*cursor, |sequence, record| {
                let overwritten = sequence.saturating_sub(next);
                if record.seq > level || taken >= limit {
                    if overwritten > 0 {
                        tails[rank] = Some((overwritten, sequence - 1));
                    }
                    return core::ops::ControlFlow::Break(());
                }
                taken += 1;
                found.push((rank, sequence, record, overwritten));
                next = sequence + 1;
                core::ops::ControlFlow::Continue(())
            });
        }
        found.sort_by_key(|(_, _, record, _)| record.seq);
        // The records past `limit` are read next time: their topic's tail waits with them.
        for (rank, _, _, _) in found.iter().skip(limit) {
            if let Some(tail) = tails.get_mut(*rank) {
                *tail = None;
            }
        }
        found.truncate(limit);
        for (rank, sequence, record, overwritten) in found {
            if let Some(cursor) = subscription.cursors.get_mut(rank) {
                *cursor = (*cursor).max(sequence);
            }
            if overwritten > 0 {
                read.gaps.push((record.topic, overwritten));
            }
            read.last = record.seq;
            if is_loss_mark(&record) {
                // What the total grew by since this subscription last told one: a mark its
                // ring let go is told here, and nothing from before its birth. The marks
                // between, let go, were told as records overwritten: taken back.
                let skipped = subscription.marks.get_mut(rank).map_or(0, |seen| {
                    let skipped = record.payload[2].saturating_sub(*seen + 1);
                    *seen = (*seen).max(record.payload[2]);
                    skipped
                });
                if let Some(told) = subscription.losses.get_mut(rank)
                    && record.payload[0] > *told
                {
                    let lost = (record.payload[0] - *told).saturating_sub(skipped);
                    *told = record.payload[0];
                    if lost > 0 {
                        read.gaps.push((record.topic, lost));
                    }
                }
            } else {
                read.events.push(record);
            }
        }
        for ((topic, cursor), tail) in subscription
            .topics
            .iter()
            .zip(subscription.cursors.iter_mut())
            .zip(tails)
        {
            if let Some((overwritten, to)) = tail {
                read.gaps.push((topic.0, overwritten));
                *cursor = (*cursor).max(to);
            }
        }
        Ok(read)
    }

    /// The one sorter of this registry; `None` once taken.
    pub fn event_sorter(&self) -> Option<EventSorter> {
        if self.events.sorter_taken.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(EventSorter {
            rings: self.events.topics.iter().map(|_| None).collect(),
            next: 0,
            lost_told: vec![0; self.events.topics.len()],
            numbered: vec![false; self.events.topics.len()],
        })
    }

    /// Empties the queues into the rings, numbering each record: the sorter's work, off the
    /// frame. A pass where nothing was emitted since the last one reads one atomic, the mark
    /// « something waits » (`raise_pending`), and returns: it writes nothing, allocates nothing
    /// and wakes no one. Otherwise it lowers the mark, then looks at every topic that has a
    /// queue (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md). Once the pass is numbered, the endpoint is
    /// woken when a topic the pass numbered a record of has a wait of events on it (§5: the
    /// sorter and the end of a job wake it alike), so that the wait answers at the event, not
    /// at its deadline, or a live reader, a subscription (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3), so that an endpoint that reads its subscriptions without a wait reads them now:
    /// at most two atomic reads per topic the pass numbered, none for a topic it did not, none
    /// once the wake is decided; no wake when no one reads them.
    pub fn sort_events(&self, sorter: &mut EventSorter) -> u64 {
        // What the local sources let go without their close left: one atomic read when none was.
        self.end_local_sources_let_go();
        // Nothing emitted since the last pass: one read, nothing else.
        let pending = &self.events.pending.0;
        if !pending.load(Ordering::SeqCst) || !pending.swap(false, Ordering::SeqCst) {
            return 0;
        }
        let mut sorted = 0;
        let mut any_numbered = false;
        for (rank, state) in self.events.topics.iter().enumerate() {
            let Some((queue, places)) = state.queue.get() else {
                continue;
            };
            let mut numbered = false;
            while let Some(record) = queue.pop() {
                number_into(
                    state,
                    &mut sorter.rings[rank],
                    *places,
                    record,
                    &mut sorter.next,
                );
                sorted += 1;
                numbered = true;
            }
            // Records lost by a full queue: a mark at their place in the ring, met once by
            // each reader, and `event.gap`; never a silence.
            let lost = state.lost.load(Ordering::SeqCst);
            if let Some(told) = sorter.lost_told.get_mut(rank)
                && lost > *told
            {
                let newly = lost - *told;
                *told = lost;
                let mark = MarkCount(state.marks.load(Ordering::Relaxed)).last() + 1;
                let count = |count: MarkCount| state.marks.store(count.0, Ordering::Release);
                count(MarkCount::pushing(mark));
                number_into(
                    state,
                    &mut sorter.rings[rank],
                    *places,
                    EventRecord {
                        seq: 0,
                        topic: u16::try_from(rank).unwrap_or(u16::MAX),
                        track: 0,
                        tick: LOSS_MARK,
                        invocation: (0, 0),
                        payload: [lost, newly, mark, 0, 0, 0],
                    },
                    &mut sorter.next,
                );
                count(MarkCount::pushed(mark));
                numbered = true;
                self.gap_numbered_now(sorter, rank, newly);
            }
            // Marked only when numbered: the end of the pass clears every mark it reads.
            if numbered && let Some(seen) = sorter.numbered.get_mut(rank) {
                *seen = true;
                any_numbered = true;
            }
        }
        // A pass that numbered nothing moved no level, and has nothing new for any wait: it
        // writes nothing, and looks at no count.
        if !any_numbered {
            return sorted;
        }
        // Sequentially consistent with the count of a wait that registers: either this pass
        // sees the wait counted, or the wait sees this level (`Registry::register_wait`).
        self.events.level.store(sorter.next, Ordering::SeqCst);
        // The counts are read only until the wake is decided, then every mark is cleared. A
        // reader counted before its event was emitted is seen here: the record popped carries
        // the emitter's read of that count (`emit` reads it, then pushes).
        // The endpoint for the readers of the other sources; each local source that follows a
        // topic numbered, once, through its own wake (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
        let mut read = false;
        let mut locals = 0_u64;
        let topics = sorter
            .numbered
            .iter()
            .zip(self.events.waited.iter())
            .zip(self.events.remote_subscriptions.iter())
            .zip(self.events.local_readers.iter());
        for (((numbered, waits), remote), bits) in topics {
            if !*numbered {
                continue;
            }
            // The waits (of events, and of an end) and the subscriptions of the other sources,
            // each one count read alone: nothing a local subscription does changes them.
            read = read || waits.load(Ordering::SeqCst) > 0 || remote.load(Ordering::Acquire) > 0;
            locals |= bits.load(Ordering::Acquire);
        }
        sorter.numbered.fill(false);
        if read {
            self.wake();
        }
        for place in t3dd_collections::WordOnes::new(locals, 0) {
            self.wake_local_place(place);
        }
        sorted
    }

    /// Looks whether a wait of events on `topics`, counted just now, whose read found nothing
    /// up to `seen`, has something to read already: `None` when it has, otherwise the level up
    /// to which it found nothing, never below `seen`. The level is read in the one order of the
    /// counts of the waits (`sort_events`: a pass that did not see the count is seen here);
    /// past `seen` only, one event read, and only when the sorter numbered something since.
    pub(crate) fn events_unseen_up_to(&self, topics: &[TopicId], seen: u64) -> Option<u64> {
        if self.events.level.load(Ordering::SeqCst) <= seen {
            return Some(seen);
        }
        let read = self.read_events(topics, seen, 1);
        (read.events.is_empty() && read.gaps.is_empty()).then_some(read.level)
    }

    /// `event.gap {topic, lost}` of the losses of the topic of rank `rank`, written by the pass
    /// that tells them straight into the ring of `event.gap`, numbered there: never through a
    /// queue, so that it raises no mark of « something waits » and costs no second pass, at the
    /// stop too. Nothing when no one reads `event.gap`, as `emit` does.
    fn gap_numbered_now(&self, sorter: &mut EventSorter, rank: usize, lost: u64) {
        let Some(gap) = self.events.core.by_rank[CoreTopic::Gap.rank()] else {
            return;
        };
        let at = usize::from(gap.0);
        if self.subscribers(gap) == 0 {
            return;
        }
        let Some(state) = self.events.topics.get(at) else {
            return;
        };
        let Some((_, places)) = state.queue.get() else {
            return;
        };
        number_into(
            state,
            &mut sorter.rings[at],
            *places,
            EventRecord::unnumbered(
                gap,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                [u64::try_from(rank).unwrap_or(u64::MAX), lost, 0, 0, 0, 0],
            ),
            &mut sorter.next,
        );
        if let Some(seen) = sorter.numbered.get_mut(at) {
            *seen = true;
        }
    }

    /// The number the sorter has numbered up to: nothing after it can be read yet.
    pub(crate) fn events_level(&self) -> u64 {
        self.events.level.load(Ordering::Acquire)
    }

    /// The same, read in the one total order of the counts of the waits (as
    /// `events_unseen_up_to` reads it): a pass of the sorter that did not see a wait counted
    /// before this read numbered up to the level it gives.
    pub(crate) fn events_level_in_order(&self) -> u64 {
        self.events.level.load(Ordering::SeqCst)
    }

    /// Reads the `limit` newest events of `topics`, up to the level of the sorter, in the order
    /// of their numbers: each ring entered back from its last record the sorter numbered (a
    /// record written past the level is not read yet), never read from its start, as many
    /// records back as make `limit` events, the marks of losses not counted. `last` is the
    /// number of the newest record of those topics up to the level, 0 when they hold none; no
    /// gap is told, the newest being what is asked.
    pub fn read_newest(&self, topics: &[TopicId], limit: usize) -> EventsRead {
        let level = self.events_level();
        let mut read = EventsRead::default();
        let found = &mut read.events;
        let mut last = 0;
        for topic in topics {
            let Some(reader) = self.events.reader_of(*topic) else {
                continue;
            };
            // Back from the last record numbered up to the level, each record copied once,
            // until `limit` events: a record let go, or not written yet, ends the window.
            let mut number = ring_cursor(reader, level);
            let mut held = 0;
            while held < limit && number > 0 {
                let t3dd_collections::RingRead::Record(record) = reader.get(number) else {
                    break;
                };
                last = last.max(record.seq);
                if !is_loss_mark(&record) {
                    found.push(record);
                    held += 1;
                }
                number -= 1;
            }
        }
        found.sort_by_key(|record| record.seq);
        let older = found.len().saturating_sub(limit);
        found.drain(..older);
        read.last = last;
        read
    }

    /// Reads the events of `topics` numbered after `after`, at most `limit`, up to the
    /// level of the sorter. Each ring is entered where `after` stands, found by halving,
    /// never read from its start; the marks of losses after `after` are said as gaps, so a
    /// reader that gives back its `last` is told a loss once. A topic whose ring let go
    /// records numbered after `after` is told a gap too: as many as its ring let go, at most
    /// the numbers between `after` and the last record let go (a reader by number cannot
    /// know which of those were this topic's; a subscription is told the exact count). `more`
    /// says whether the read stopped at `limit` records, marks of losses counted: the events it
    /// gives may be fewer than `limit` while more wait past `last`.
    pub fn read_events(&self, topics: &[TopicId], after: u64, limit: usize) -> EventsRead {
        #[cfg(test)]
        self.events.reads_after.fetch_add(1, Ordering::Relaxed);
        let level = self.events_level();
        let mut read = EventsRead {
            last: after,
            level,
            ..EventsRead::default()
        };
        if level <= after {
            return read;
        }
        // Gathered in the list of the answer itself; the marks of losses then leave it.
        let found = &mut read.events;
        // Whether a ring held more than `limit` could take: something is left for later.
        let mut left = false;
        for topic in topics {
            let Some(reader) = self.events.reader_of(*topic) else {
                continue;
            };
            let mut taken = 0;
            reader.read_after_while(ring_cursor(reader, after), |_, record| {
                if record.seq > level {
                    return core::ops::ControlFlow::Break(());
                }
                if taken >= limit {
                    left = true;
                    return core::ops::ControlFlow::Break(());
                }
                if record.seq > after {
                    taken += 1;
                    found.push(record);
                }
                core::ops::ControlFlow::Continue(())
            });
        }
        found.sort_by_key(|record| record.seq);
        let whole = !left && found.len() <= limit;
        read.more = !whole;
        found.truncate(limit);
        read.last = found.last().map_or(after, |record| record.seq);
        // The records let go, newest first among the topics: when nothing was left out by
        // `limit`, everything up to them is read, and the next read starts past them.
        let dropped = |topic: &TopicId| {
            self.events
                .topics
                .get(usize::from(topic.0))
                .map_or(0, |state| state.dropped.load(Ordering::Acquire))
                .min(level)
        };
        if whole && let Some(newest) = topics.iter().map(dropped).max() {
            read.last = read.last.max(newest);
        }
        let gaps = &mut read.gaps;
        read.events.retain(|record| {
            let mark = is_loss_mark(record);
            if mark {
                gaps.push((record.topic, record.payload[1]));
            }
            !mark
        });
        for topic in topics {
            let let_go = dropped(topic).min(read.last);
            if let_go <= after {
                continue;
            }
            let Some(reader) = self.events.reader_of(*topic) else {
                continue;
            };
            let size = u64::try_from(reader.capacity()).unwrap_or(u64::MAX);
            let count = reader.newest().saturating_sub(size).min(let_go - after);
            if count > 0 {
                read.gaps.push((topic.0, count));
            }
        }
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

    /// A pass of the sorter that finds the mark « something waits » lowered reads nothing else:
    /// a record in a queue waits for the pass after the mark is raised (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
    /// Fault posed: the queues looked at whatever the mark → the record numbered
    /// by the first pass.
    #[test]
    fn a_pass_with_the_mark_lowered_reads_no_queue() -> Result<(), String> {
        let registry = crate::tests::registry().map_err(|error| error.to_string())?;
        let finished = registry.topic("job.finished").ok_or("a topic")?;
        registry
            .subscribe(SourceId::live(1), &[finished])
            .ok_or("subscribed")?;
        let mut sorter = registry.event_sorter().ok_or("a sorter")?;
        let emit = || {
            registry.emit(
                finished,
                TrackId::MAIN,
                TickIndex(1),
                InvocationId::NONE,
                [1; 6],
            )
        };
        assert!(emit());
        assert!(registry.events_pending(), "the emitter raised the mark");
        // The mark lowered behind the emitter's back: the pass reads nothing but it.
        registry.events.pending.0.store(false, Ordering::SeqCst);
        assert_eq!(registry.sort_events(&mut sorter), 0, "a queue was read");
        // A second emitter raises it again: the pass numbers both records, and lowers it.
        assert!(emit());
        assert_eq!(registry.sort_events(&mut sorter), 2);
        assert!(!registry.events_pending(), "the pass lowered the mark");
        Ok(())
    }

    /// The `event.gap` of a loss is numbered by the pass that tells the loss, in the ring of its
    /// topic, and leaves the mark « something waits » lowered: no second pass for it
    /// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md). Fault posed: `event.gap` emitted through its
    /// queue → the mark raised again, the gap numbered by the next pass only.
    #[test]
    fn a_gap_is_numbered_by_the_pass_that_tells_the_loss() -> Result<(), String> {
        let mut values = crate::tests::settings();
        values.event_ring_capacity = crate::settings::bounds::EVENT_RING_CAPACITY_LEAST;
        let registry = crate::tests::registry_with(&values, crate::tests::host(true), |_| Ok(()))
            .map_err(|error| error.to_string())?;
        let finished = registry.topic("job.finished").ok_or("a topic")?;
        let gap = registry.topic("event.gap").ok_or("event.gap")?;
        registry
            .subscribe(SourceId::live(1), &[finished, gap])
            .ok_or("subscribed")?;
        let mut sorter = registry.event_sorter().ok_or("a sorter")?;
        // One more than the queue holds: one lost.
        let places = u64::from(values.event_ring_capacity);
        for word in 0..=places {
            let _kept = registry.emit(
                finished,
                TrackId::MAIN,
                TickIndex(word),
                InvocationId::NONE,
                [word; 6],
            );
        }
        registry.sort_events(&mut sorter);
        assert!(!registry.events_pending(), "the gap raised the mark again");
        let told = registry.read_events(&[gap], 0, 2);
        assert_eq!(told.events.len(), 1, "the gap is numbered by the pass");
        assert_eq!(told.events[0].payload[1], 1, "one event lost");
        Ok(())
    }

    #[test]
    fn a_newest_read_ends_at_the_level_the_sorter_published() -> Result<(), String> {
        let registry = crate::tests::registry().map_err(|error| error.to_string())?;
        let finished = registry.topic("job.finished").ok_or("a topic")?;
        let rank = usize::from(finished.0);
        registry
            .subscribe(SourceId::live(1), &[finished])
            .ok_or("subscribed")?;
        let mut sorter = registry.event_sorter().ok_or("a sorter")?;
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(1),
            InvocationId::NONE,
            [1; 6],
        );
        registry.sort_events(&mut sorter);
        let level = registry.events_level();
        // The sorter has written a record in the ring, and not yet published its level.
        let ahead = EventRecord {
            seq: level + 1,
            topic: u16::try_from(rank).map_err(|error| error.to_string())?,
            track: 0,
            tick: 2,
            invocation: (0, 0),
            payload: [2; 6],
        };
        sorter
            .rings
            .get_mut(rank)
            .and_then(Option::as_mut)
            .ok_or("the ring of the topic")?
            .push(ahead);
        let read = registry.read_newest(&[finished], 1);
        assert_eq!(read.last, level);
        let seqs: Vec<u64> = read.events.iter().map(|event| event.seq).collect();
        assert_eq!(seqs, [level]);
        Ok(())
    }

    /// A subscription born while the sorter pushes a mark of losses counts that mark before its
    /// birth only once it is in the ring: overwritten later, it is taken back once.
    #[test]
    fn a_subscription_born_during_a_mark_knows_which_side_it_is_on() -> Result<(), String> {
        let registry = crate::tests::registry().map_err(|error| error.to_string())?;
        let finished = registry.topic("job.finished").ok_or("a topic")?;
        let state = registry
            .events
            .topics
            .get(usize::from(finished.0))
            .ok_or("its state")?;
        let (mut ring, mut next) = (None, 0);
        let places = NonZeroUsize::new(8).ok_or("places")?;
        for mark in 1..=3 {
            let mut event = EventRecord {
                seq: 0,
                topic: finished.0,
                track: 0,
                tick: 1,
                invocation: (0, 0),
                payload: [mark; 6],
            };
            number_into(state, &mut ring, places, event, &mut next);
            state
                .marks
                .store(MarkCount::pushing(mark).0, Ordering::Release);
            assert_eq!(state.birth(), (2 * mark - 1, mark - 1), "on its way");
            event.tick = LOSS_MARK;
            number_into(state, &mut ring, places, event, &mut next);
            assert_eq!(state.birth(), (2 * mark, mark), "pushed, not counted yet");
            state
                .marks
                .store(MarkCount::pushed(mark).0, Ordering::Release);
            assert_eq!(state.birth(), (2 * mark, mark), "pushed");
        }
        Ok(())
    }
}
