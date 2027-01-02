//! The boundary of a track (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md §5, §3.15, §3.16): the work of the two
//! nodes of the graph of a step, which `t3dd_frame` builds; this crate knows the world only
//! through `WorldAccess` and `WorldRead`. Node 1 ("boundary and clock", exclusive) gives back
//! the envelopes left waiting, takes the calls of the surfaces, applies the game actions of
//! the step in the order of their stamps (out of the budget), then the other calls in their
//! order of arrival under the budget, and ranges the reads of the step for node 2 ("boundary
//! reads", parallel). Nothing allocates and nothing waits: the boxes of the calls are moved,
//! the tables were reserved when the track was born, a full outbound queue keeps its
//! envelopes in the waiting table of the track.

use core::ops::Range;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering, fence};
use std::borrow::Cow;
use std::collections::VecDeque;

use t3dd_base::{IdSource, NS_PER_MS, NS_PER_SECOND, Nanos, PlayerId, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, SequencedRing};
use t3dd_reflect::{Reflect, Reflected};

use crate::codes;
use crate::context::{
    CallSite, ControlCtx, DestroyCtx, EditCtx, ExternalCtx, LendRefusal, ObserveCtx, PlayCtx,
    WorldAccess, WorldRead,
};
use crate::decl::{
    CommandDecl, CommandId, Effect, Entry, PlayArgs, PlayKind, Scope, SystemSendable,
};
use crate::envelope::{CallKind, Envelope, Status, Warnings};
use crate::error::{CommandError, built};
use crate::events::CoreTopic;
use crate::gate::finish;
use crate::grammar;
use crate::history::StepSink;
use crate::ids::{CallOrigin, DocumentId, GestureId, InvocationId, SourceId, StepGroup, StepScope};
use crate::jobs::{HeldStart, ReadyPrepared};
use crate::play::{
    Admission, BoundaryHook, ChangeRoute, DateKind, LatePolicy, PlayLimits, PlayStamp,
    PlayerChange, PlayerTable, SourceLeft, StampTarget, StepInputs,
};
use crate::record::CallRecordEntry;
use crate::registry::{
    Registry, TABLE_OPEN, TrackInbound, capacity, generation_of, is_open, state_of,
};
use crate::settings::{BoundaryBudget, LiveSettings};
use core::num::NonZeroUsize;

/// The reads of a step, ranged by node 1 for node 2: a resource of the world of each track
/// (wrapped by the ECS in a resource of the foundation).
pub struct BoundaryReads {
    /// The track whose reads it holds: what node 2 wakes the service through when it leaves
    /// something.
    track: TrackId,
    pending: BoundedQueue<Box<Envelope>>,
    finished: BoundedQueue<Box<Envelope>>,
}

impl BoundaryReads {
    /// The table of reads of a track, reserved when the track is born, from what its
    /// opening gave (`Registry::open_track`): its track, and the places of its inbound queue
    /// (`command.inbound_capacity`) as that opening converted them, so that the two cannot
    /// disagree. The places come checked, in the range of the setting (the registry of
    /// settings judges; checked in a debug build).
    pub fn new(commands: &TrackCommands) -> Self {
        let inbound_places = commands.capacity;
        debug_assert!(
            u32::try_from(inbound_places.get()).is_ok_and(|places| {
                (crate::settings::bounds::INBOUND_CAPACITY_LEAST
                    ..=crate::settings::bounds::INBOUND_CAPACITY_MOST)
                    .contains(&places)
            }),
            "`command.inbound_capacity` out of its range: {inbound_places}"
        );
        Self {
            track: commands.track,
            pending: BoundedQueue::new(inbound_places),
            finished: BoundedQueue::new(inbound_places),
        }
    }

    /// The number of reads ranged for node 2 and not yet played: what its plan reads.
    pub fn pending_len(&self) -> u32 {
        t3dd_base::noise::saturated_u32(self.pending.len())
    }
}

/// The open gestures of a track: a gesture belongs to the source that opened it.
pub(crate) struct GestureTable {
    pub(crate) open: Vec<OpenGesture>,
    /// Changed since the last publication.
    changed: bool,
}

/// One open gesture.
#[derive(Clone, Debug)]
pub(crate) struct OpenGesture {
    pub(crate) id: GestureId,
    pub(crate) document: Option<DocumentId>,
    pub(crate) source: SourceId,
    /// The command of gesture that opened it (borrowed: nothing allocates on the frame), or
    /// the label given to `gesture.open`.
    pub(crate) label: Cow<'static, str>,
    /// Opened by `gesture.open`: every edit of its source joins it until it closes.
    pub(crate) explicit: bool,
    pub(crate) opened_ns: u64,
}

/// One gesture as `gesture.list` reads it, published by node 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GestureView {
    pub(crate) id: GestureId,
    pub(crate) document: Option<DocumentId>,
    pub(crate) source: SourceId,
    pub(crate) opened_ns: u64,
    /// The command of gesture that opened it; `None` for `gesture.open`.
    pub(crate) command: Option<CommandId>,
}

/// The gestures open on a track, published by node 1 for the immediate reads: one slot per
/// place of the table, written by node 1 only, read without a lock. A slot's number is
/// written last and read around the rest: a slot that changed while read is passed over.
pub(crate) struct PublishedGestures {
    slots: Box<[[AtomicU64; GESTURE_SLOT_WORDS]]>,
}

/// Fixed (structure): the words of a slot of a published gesture: its number, its document,
/// its source, its opening, its command.
const GESTURE_SLOT_WORDS: usize = 5;

/// The word of an absent document or command.
const NO_WORD: u64 = u64::MAX;

impl PublishedGestures {
    /// Places for as many gestures as `gesture.max_open` may ever allow: a change of the
    /// setting never resizes what readers read without a lock.
    pub(crate) fn new() -> Self {
        Self {
            slots: (0..crate::settings::bounds::GESTURE_MAX_OPEN_MOST)
                .map(|_| core::array::from_fn(|_| AtomicU64::new(0)))
                .collect(),
        }
    }

    /// Publishes the table, at node 1.
    fn publish(&self, registry: &Registry, table: &GestureTable) {
        for (rank, slot) in self.slots.iter().enumerate() {
            let Some(gesture) = table.open.get(rank) else {
                if slot[0].load(Ordering::Relaxed) == 0 {
                    // The places past the last gesture are empty already: nothing more.
                    break;
                }
                slot[0].store(0, Ordering::Release);
                continue;
            };
            if slot[0].load(Ordering::Relaxed) == gesture.id.0 {
                // The same gesture in the same place: its words never change, nothing to
                // write, and a reader never sees it vanish.
                continue;
            }
            slot[0].store(0, Ordering::Relaxed);
            // The place reads empty before any of its words changes.
            core::sync::atomic::fence(Ordering::Release);
            slot[1].store(
                gesture
                    .document
                    .map_or(NO_WORD, |document| document.raw().to_word()),
                Ordering::Relaxed,
            );
            slot[2].store(gesture.source.to_word(), Ordering::Relaxed);
            slot[3].store(gesture.opened_ns, Ordering::Relaxed);
            let command = (!gesture.explicit)
                .then(|| registry.find(&gesture.label))
                .flatten()
                .map_or(NO_WORD, |id| u64::from(id.0));
            slot[4].store(command, Ordering::Relaxed);
            slot[0].store(gesture.id.0, Ordering::Release);
        }
    }

    /// The gestures published.
    pub(crate) fn read(&self) -> impl Iterator<Item = GestureView> + '_ {
        self.slots.iter().filter_map(|slot| {
            let id = slot[0].load(Ordering::Acquire);
            if id == 0 {
                return None;
            }
            let document = slot[1].load(Ordering::Relaxed);
            let source = slot[2].load(Ordering::Relaxed);
            let opened_ns = slot[3].load(Ordering::Relaxed);
            let command = slot[4].load(Ordering::Relaxed);
            // The words are read before the identifier is read again: changed meanwhile,
            // the place is passed over.
            core::sync::atomic::fence(Ordering::Acquire);
            (slot[0].load(Ordering::Relaxed) == id).then(|| GestureView {
                id: GestureId(id),
                document: if document == NO_WORD {
                    None
                } else {
                    t3dd_base::RawHandle::from_word(document).map(DocumentId::from_raw)
                },
                source: SourceId::from_word(source),
                opened_ns,
                command: u32::try_from(command).ok().map(CommandId),
            })
        })
    }
}

impl GestureTable {
    fn new(max_open: u32) -> Self {
        Self {
            open: Vec::with_capacity(usize::try_from(max_open).unwrap_or(0)),
            changed: false,
        }
    }

    /// Opens a gesture, at most `max_open`, at `now_ns`; its number drawn from `groups`, the
    /// counter batches draw from too.
    pub(crate) fn open(
        &mut self,
        document: Option<DocumentId>,
        source: SourceId,
        label: Cow<'static, str>,
        (now_ns, max_open): (u64, u32),
        explicit: bool,
        groups: &AtomicU64,
    ) -> Option<GestureId> {
        if self.open.len() >= usize::try_from(max_open).unwrap_or(0) {
            return None;
        }
        let id = GestureId(groups.fetch_add(1, Ordering::Relaxed) + 1);
        self.open.push(OpenGesture {
            id,
            document,
            source,
            label,
            explicit,
            opened_ns: now_ns,
        });
        self.changed = true;
        Some(id)
    }

    /// Closes a gesture.
    pub(crate) fn close(&mut self, id: GestureId) -> bool {
        let before = self.open.len();
        self.open.retain(|gesture| gesture.id != id);
        let closed = self.open.len() != before;
        self.changed |= closed;
        closed
    }

    /// The gesture `source` opened under `label`.
    fn of(&self, source: SourceId, label: &str) -> Option<&OpenGesture> {
        self.open
            .iter()
            .find(|gesture| gesture.source == source && gesture.label == label)
    }

    /// Closes the gestures past their duration, each told to `closed`.
    fn expire(&mut self, now_ns: u64, max_ns: u64, mut closed: impl FnMut(GestureId)) {
        let mut changed = false;
        self.open.retain(|gesture| {
            let alive = now_ns.saturating_sub(gesture.opened_ns) < max_ns;
            if !alive {
                closed(gesture.id);
                changed = true;
            }
            alive
        });
        self.changed |= changed;
    }
}

/// What the boundary of a track holds of its own, reserved when the track is born, written
/// by its boundary only.
pub struct TrackCommands {
    /// The track it was opened for: what its table of reads (`BoundaryReads::new`) keeps.
    track: TrackId,
    /// The generation of the table of the track it was opened with (`TrackInbound::generation`):
    /// its closing, however late, touches the table of the track only in this generation.
    generation: u64,
    waiting: VecDeque<Box<Envelope>>,
    deferred: VecDeque<Box<Envelope>>,
    /// Calls not over, run again first at the next boundary: a sliced undo and the calls that
    /// wait for its end, the end of a job applied in several slices.
    again: VecDeque<Box<Envelope>>,
    /// Its last boundary spent its budget with an undo of `again` under way: the next one plays
    /// it after the calls that were left, each in its turn, so that an undo whose slices each
    /// spend the budget never holds back the calls on the other documents.
    slices_after: bool,
    /// What the calls that wait for a sliced undo hold behind them.
    line: WaitingLine,
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    dated: Vec<Box<Envelope>>,
    /// What `dated` holds of the actions dated by a step, kept as it changes, so that a step
    /// with no action due walks nothing: the earliest and the latest step they aim at
    /// (`u64::MAX` and 0 for none).
    dated_steps: (u64, u64),
    /// The number of actions of `dated` dated by an instant, whose step only their time base
    /// says, kept as it changes: at 0, `dated_steps` alone says whether a step walks `dated`.
    dated_by_instant: usize,
    /// The game actions due at the step, each with the key of its order, computed once as it
    /// enters, so that the sort compares keys and computes none.
    order: Vec<(PlayOrderKey, Box<Envelope>)>,
    /// The sources of the actions sampled that left, from the sink of a step to its boundary.
    pub(crate) left: Vec<SourceLeft>,
    /// The most sources whose actions are sampled (`ActionSources::follow`): the places of `left`.
    pub(crate) sources_kept: usize,
    /// The places of its inbound queue, as the queue was made.
    capacity: NonZeroUsize,
    /// The ring of its record; none at `session.calls_capacity` 0, which records nothing.
    pub(crate) record: Option<SequencedRing<CallRecordEntry>>,
    pub(crate) ids: IdSource,
    pub(crate) gestures: GestureTable,
    /// The rank of the next call recorded in the step: the commands of the systems, the game
    /// actions, then the calls of the surfaces, one order for the step, over every boundary
    /// of it.
    rank: u32,
    /// The step whose run of ranks `rank` goes on (`ranks_of_step`).
    ranked_step: Option<TickIndex>,
    /// The number of the last pass of node S2 begun when the boundary began, read once per
    /// boundary (`ranks_of_step`): what its records keep, so that a boundary ranks after the
    /// passes begun before it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
    pass_seen: u64,
    /// The budget whose delay of `busy` the track published last: published again only when
    /// it changes.
    published_retry: Option<BoundaryBudget>,
    /// Whether reads may be with node 2, ranged by this boundary since it last found the
    /// table of reads empty (or not looked at yet): only this boundary ranges them, and node
    /// 2 only moves them on, so that a boundary that ranged none since looks no resource up
    /// for them.
    reads_out: bool,
    /// Whether its last boundary left the table full of answers waiting for room, as it
    /// published it (`TrackInbound::table_full`): published again only when it changes, so
    /// that a boundary reads no atomic for it.
    table_full: bool,
    /// The jobs asleep until a step of the track, by step: its own, touched by its boundary
    /// alone (`Registry::wake_due_sleepers`), made again from the places of jobs at each
    /// opening.
    pub(crate) sleepers: SleepHeap,
    /// The calls before the stop of the host held in its place, followed over the boundaries
    /// of the main track until it is released; all zero on any other track.
    stop: StopWait,
    /// The changes of players dated for a group this world has still to apply, taken from the
    /// queue of the place of the track (`DatedChanges`), and those of its calls this world ends
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md, §5).
    #[cfg(feature = "paired-tracks")]
    dated_changes: DatedChangeTables,
    /// The calls whose handler held its answer (`CallSite::hold_answer`), each in its place until
    /// the holder of the boundary gives it (`TrackCommands::answer_held`): as many places as the
    /// opener asked, reserved at the opening, whatever the options of the crate.
    held_answers: HeldAnswers,
    /// The replay whose call left an order to the holder of the track at this boundary: its later
    /// calls wait for the next one (`CallSite::orders_the_track`).
    ordered_by: Option<SourceId>,
    /// The spare envelopes its boundary hands the calls it holds over to (`SpareEnvelopes`): its
    /// own, which no other table takes from; none for a table without a place for an answer held.
    pub(crate) spares: Option<std::sync::Arc<SpareEnvelopes>>,
    /// The reserve of the actions sampled from the inputs (`TrackCommands::reserve_actions`);
    /// none for a track no input is sampled on.
    pub(crate) sampled: Option<Box<crate::play_sink::ActionReserve>>,
    /// The places of the table of dated actions, and of the reserve, that only the release of a
    /// button takes (`command.play.held_per_player`).
    releases_kept: usize,
}

/// The calls that wait, in the boundary under way, for an undo or a redo cut between two
/// boundaries: what a call come after one of them waits behind, so that the calls on a document,
/// and the edits of a gesture, keep their order. Empty, and nothing looked at, while no undo is cut.
#[derive(Default)]
struct WaitingLine {
    /// How many calls wait.
    waiting: usize,
    /// The documents they touch, each once.
    documents: Vec<DocumentId>,
    /// Their edits and commands of gestures, each kind once.
    calls: Vec<WaitingCall>,
    /// The documents each batch that waits touches, read from the text of its steps once, kept
    /// from a boundary to the next.
    batches: Vec<(InvocationId, Vec<DocumentId>)>,
    /// The documents of the call looked at.
    touched: Vec<DocumentId>,
}

/// What a call does of an undo or a redo cut between two boundaries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinePlace {
    /// It waits for none: it passes.
    Passes,
    /// It waits, in the line now.
    Waits,
    /// It would wait, but the calls that wait fill their share of the queue: not in the line.
    Full,
}

/// A kind of call that waits: what its source may not pass.
#[derive(Clone, Copy, PartialEq, Eq)]
struct WaitingCall {
    source: SourceId,
    command: &'static str,
    turns: GestureTurn,
}

/// What a call does to the gestures of its source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GestureTurn {
    /// Closes none: it joins those open, or opens its own.
    Joins,
    /// Closes the gesture of its own command.
    ClosesOwn,
    /// `gesture.open`, `gesture.close`: changes what every edit joins.
    ChangesAll,
}

impl WaitingLine {
    /// Forgets the boundary before; the batches too when no undo is `cut` any more.
    fn begin(&mut self, cut: bool) {
        self.waiting = 0;
        self.documents.clear();
        self.calls.clear();
        if !cut {
            self.batches.clear();
        }
    }

    /// Whether a call waits.
    fn holds_any(&self) -> bool {
        !self.documents.is_empty() || !self.calls.is_empty()
    }

    /// Whether the call of `envelope` waits, then in the line: it touches a document that another
    /// call undoes over several boundaries, or that a call of the line touches; or it would pass,
    /// in the line, a call of its source that its gestures must follow. Refused a place once
    /// `most` calls wait, but for the end of a job, whose work is done: it always has one.
    fn joins(
        &mut self,
        store: &crate::history::HistoryStore,
        envelope: &Envelope,
        decl: &'static CommandDecl,
        most: usize,
    ) -> LinePlace {
        let by = envelope.invocation;
        let Some(args) = envelope.args.as_deref().filter(|_| !store.is_cut_by(by)) else {
            return LinePlace::Passes;
        };
        let Self {
            waiting,
            documents,
            calls,
            batches,
            touched,
        } = self;
        touched.clear();
        if let Some(batch) = t3dd_reflect::value_as::<crate::batch::BatchArgs>(args) {
            let known = batches.iter().position(|(of, _)| *of == by);
            let rank = known.unwrap_or_else(|| {
                #[cfg(test)]
                crate::probe::count(crate::probe::Probe::WaitingBatchRead);
                let mut read = Vec::new();
                crate::batch::documents_of_steps(batch, store, &mut read);
                batches.push((by, read));
                batches.len() - 1
            });
            touched.extend_from_slice(&batches[rank].1);
        } else {
            let history = t3dd_reflect::value_as::<crate::commands::HistoryArgs>(args);
            if let Some(group) = history.and_then(|history| history.group) {
                store.documents_of_group(group, touched);
            }
            touched.extend(named_document(decl, args));
        }
        let turns = if t3dd_reflect::value_as::<crate::commands::GestureArgs>(args).is_some() {
            Some(GestureTurn::ChangesAll)
        } else if !matches!(decl.entry, Entry::Edit(_)) {
            None
        } else if gesture_phase(decl, args) == Some(grammar::GESTURE_END) {
            Some(GestureTurn::ClosesOwn)
        } else {
            Some(GestureTurn::Joins)
        };
        let call = turns.map(|turns| WaitingCall {
            source: by.source,
            command: decl.name,
            turns,
        });
        let waits = touched
            .iter()
            .any(|document| documents.contains(document) || store.is_held(*document))
            || call.is_some_and(|call| calls.iter().any(|before| call.follows(before)));
        let full = *waiting >= most && envelope.kind != CallKind::JobEnd;
        if !waits || full {
            batches.retain(|(of, _)| *of != by);
            return if waits {
                LinePlace::Full
            } else {
                LinePlace::Passes
            };
        }
        *waiting += 1;
        for document in touched.iter() {
            if !documents.contains(document) {
                documents.push(*document);
            }
        }
        if let Some(call) = call.filter(|call| !calls.contains(call)) {
            calls.push(call);
        }
        LinePlace::Waits
    }
}

impl WaitingCall {
    /// Whether this call must come after `before`: one of the two closes, or opens, a gesture the
    /// other joins.
    fn follows(self, before: &Self) -> bool {
        let one = |turns| self.turns == turns || before.turns == turns;
        self.source == before.source
            && (one(GestureTurn::ChangesAll)
                || self.command == before.command && one(GestureTurn::ClosesOwn))
    }
}

/// The receipt of a call whose handler held its answer (`CallSite::hold_answer`;
/// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): the call and the place of the table of the
/// answers held of its track. Given back to `TrackCommands::answer_held`, once. Holds no
/// pointer: a holder keeps it where it likes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeldCall {
    /// The call held.
    call: crate::ids::InvocationId,
    /// Its place in the table.
    place: u32,
}

impl HeldCall {
    /// The receipt of `call`, held at `place`.
    pub(crate) fn new(call: crate::ids::InvocationId, place: u32) -> Self {
        Self { call, place }
    }

    /// The call held: what a holder says of whoever asked what it did.
    pub fn call(&self) -> crate::ids::InvocationId {
        self.call
    }
}

/// How a call held ends (`HeldEnd`).
#[derive(Clone, PartialEq, Debug)]
pub enum HeldOutcome {
    /// Applied: `done`, its result written by `HeldEnd::write`.
    Done,
    /// Nothing to change: `unchanged`, its result written by `HeldEnd::write`.
    Unchanged,
    /// Failed with this error; the result is not written.
    Failed(CommandError),
}

/// The end of a call held, as its holder gives it (`TrackCommands::answer_held`): its outcome,
/// and what writes the final values into the result the handler left (a done or unchanged end
/// only). Lives on the stack of the holder: nothing allocates.
pub struct HeldEnd<'a> {
    /// The outcome.
    pub outcome: HeldOutcome,
    /// Writes the final values into the result held, of the type the command declares.
    pub write: &'a mut dyn FnMut(&mut dyn Reflect),
}

/// A place of the table of the answers held of a track.
pub(crate) enum HeldPlace {
    /// Free.
    Free,
    /// Taken by the handler of this call, which asked to hold its answer
    /// (`CallSite::hold_answer`) and is not over yet: it runs again at the next boundary, or
    /// it answers now. Its next run finds the same place.
    Taken(crate::ids::InvocationId),
    /// The envelope of a call held until its end.
    Held(Box<Envelope>),
}

/// The answers held of a track: a place per answer its opener asked, each free, taken by the
/// handler of a call not over yet, or holding the envelope of a call held until its end
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1). Reserved at the opening, never grown.
pub(crate) struct HeldAnswers {
    places: Box<[HeldPlace]>,
    /// The free places, a stack made full at the opening, never grown: a place is taken and
    /// given back in constant time, without a walk.
    free: Vec<u32>,
    /// How many places are taken by a handler not over yet, not holding a call: those of the
    /// calls run again, which the table of the calls run again counts already.
    taken: usize,
}

impl HeldAnswers {
    /// A table of `places`, all free.
    fn new(places: usize) -> Self {
        Self {
            places: (0..places).map(|_| HeldPlace::Free).collect(),
            free: (0..places)
                .rev()
                .filter_map(|place| u32::try_from(place).ok())
                .collect(),
            taken: 0,
        }
    }

    /// Whether the opener asked any place: a table of none never holds an answer.
    pub(crate) fn has_places(&self) -> bool {
        !self.places.is_empty()
    }

    /// How many places hold the envelope of a call held until its end: what the table of the
    /// track holds besides its calls run again.
    fn holding(&self) -> usize {
        self.places.len() - self.free.len() - self.taken
    }

    /// The place of the handler of `call`: `known`, the one it took at a run before, when it
    /// is still taken by it; else a free place, taken now; `None` when every place is taken.
    /// Constant time.
    pub(crate) fn take_for(
        &mut self,
        call: crate::ids::InvocationId,
        known: Option<u32>,
    ) -> Option<u32> {
        if let Some(place) = known
            && matches!(self.places.get(index_of(place)), Some(HeldPlace::Taken(by)) if *by == call)
        {
            return Some(place);
        }
        let place = self.free.pop()?;
        // The stack holds only places of the table.
        *self.places.get_mut(index_of(place))? = HeldPlace::Taken(call);
        self.taken += 1;
        Some(place)
    }

    /// Gives back `place`, which the handler of `call` took, when its call is over without
    /// holding its answer (it failed, went on as a job, or did not ask at its last run).
    /// Constant time; nothing when the place is no longer taken by the call.
    fn give_back(&mut self, call: crate::ids::InvocationId, place: u32) {
        if let Some(slot) = self.places.get_mut(index_of(place))
            && matches!(&*slot, HeldPlace::Taken(by) if *by == call)
        {
            *slot = HeldPlace::Free;
            self.free.push(place);
            self.taken -= 1;
        }
    }

    /// Puts the envelope `hand` makes in the place `held` names, when the handler of its call
    /// took it: whether it did. `hand` runs only then, so that a call is handed over only to a
    /// place that takes it. A place taken by another call, or not there, never comes from a
    /// receipt the boundary gave the call it applies.
    fn hold(&mut self, held: HeldCall, hand: impl FnOnce() -> Box<Envelope>) -> bool {
        match self.places.get_mut(index_of(held.place)) {
            Some(place) if matches!(&*place, HeldPlace::Taken(by) if *by == held.call) => {
                *place = HeldPlace::Held(hand());
                self.taken -= 1;
                true
            }
            _ => false,
        }
    }

    /// Takes the call `held` names out of its place: `None` when the place holds no call, or
    /// another.
    fn take(&mut self, held: HeldCall) -> Option<Box<Envelope>> {
        let place = self.places.get_mut(index_of(held.place))?;
        if !matches!(place, HeldPlace::Held(envelope) if envelope.invocation == held.call) {
            return None;
        }
        let envelope = match core::mem::replace(place, HeldPlace::Free) {
            HeldPlace::Held(envelope) => envelope,
            HeldPlace::Free | HeldPlace::Taken(_) => return None,
        };
        self.free.push(held.place);
        Some(envelope)
    }

    /// Every envelope held, the table emptied: what a closing answers.
    fn into_held(self) -> impl Iterator<Item = Box<Envelope>> {
        self.places.into_iter().filter_map(|place| match place {
            HeldPlace::Held(envelope) => Some(envelope),
            HeldPlace::Free | HeldPlace::Taken(_) => None,
        })
    }
}

impl TrackInbound {
    /// Makes ready the spare envelopes of a table opened with `held_places` places for answers
    /// held (`spare_envelopes`): as many as its places, in a queue of that many, published to the
    /// gates and given to the table, whose boundary alone takes from it. The queue of a table
    /// opened before stays that table's: its boundary, if one still runs, takes none of these.
    /// Off every frame: at an opening. A track that asks no place makes nothing.
    fn ready_spares(&self, held_places: usize) -> Option<std::sync::Arc<SpareEnvelopes>> {
        let spares = NonZeroUsize::new(held_places).map(|places| {
            let spares = SpareEnvelopes::new(places);
            spares.fill(held_places, || Box::new(Envelope::spare()));
            std::sync::Arc::new(spares)
        });
        self.spare_envelopes.store(spares.clone());
        self.spares_wanted.store(held_places, Ordering::Relaxed);
        spares
    }

    /// Tops up the spare envelopes of the track to the places of its table, for a call the gate
    /// of `command` admits from `source`: off every frame, on the thread of the caller, before
    /// the call enters the queue, so that its boundary finds a spare if it holds the answer.
    /// One read of a word for a track that holds no answer. A spare its boundary took comes
    /// first from the envelopes `source` gave back (`EnvelopeReserve::spare`): a call held gives
    /// two back, its `pending` and its end, so that a source that gives back allocates nothing;
    /// else a box is made. One of the command the boundary held last is asked, else, before
    /// any call held, one of `command`.
    pub(crate) fn top_up_spares(
        &self,
        mut source: Option<&mut crate::endpoint::CallSource>,
        command: Option<crate::decl::CommandId>,
    ) {
        let wanted = self.spares_wanted.load(Ordering::Relaxed);
        if wanted > 0
            && let Some(spares) = self.spare_envelopes.load().as_deref()
        {
            spares.fill(wanted, || {
                let held = self.held_command.load(Ordering::Relaxed);
                let prefer = if held == crate::registry::NO_HELD_COMMAND {
                    command
                } else {
                    Some(crate::decl::CommandId(held))
                };
                source
                    .as_deref_mut()
                    .and_then(|source| source.reserve.spare(prefer))
                    .unwrap_or_else(|| Box::new(Envelope::spare()))
            });
        }
    }

    /// Keeps `command`, the command of the call its boundary holds now, for the next top up.
    /// Written only when it changes: the gate reads this word from another thread.
    pub(crate) fn note_held(&self, command: crate::decl::CommandId) {
        if self.held_command.load(Ordering::Relaxed) != command.0 {
            self.held_command.store(command.0, Ordering::Relaxed);
        }
    }
}

/// The spare envelopes of a track (`TrackInbound::spare_envelopes`): a
/// queue without a lock, and the count of the spares it holds or a gate makes for it. A gate
/// counts a place before it makes a spare, and makes none when the count is at the number
/// wanted: two gates that top up at once never make more than that. The boundary uncounts a
/// spare before it takes it out of the queue, so that a gate that tops up meanwhile already
/// finds the place free; the queue has one place more than the most counted, for the spare
/// a gate pushes while the boundary is between both. No spare made finds the queue full, so
/// none is ever let go.
pub(crate) struct SpareEnvelopes {
    /// The spares, of the places of the queue of the track and `SPARE_TAKES_AT_ONCE` more.
    queue: BoundedQueue<Box<Envelope>>,
    /// The spares in `queue`, and those a gate counted and makes, less the one a take uncounted
    /// and has not taken yet: counted before a push, uncounted before a pop, counted again when
    /// that pop finds nothing. Never more than the capacity of `queue`.
    counted: AtomicUsize,
    /// For the tests: called by a take between its uncount and its pop.
    #[cfg(test)]
    pub(crate) in_take: std::sync::OnceLock<fn(&SpareEnvelopes)>,
}

/// Fixed (structure): the takes of spares that run at once (`SpareEnvelopes::take`): those of
/// the boundary of the one table the spares were made for. A take may stand between its uncount
/// and its pop while a gate pushes the spare of the place it freed: the queue keeps a place for
/// it.
const SPARE_TAKES_AT_ONCE: usize = 1;

impl SpareEnvelopes {
    /// Spares of `places` places at most, none made yet: the queue takes a place more for each
    /// take that runs at once.
    pub(crate) fn new(places: core::num::NonZeroUsize) -> Self {
        Self {
            queue: BoundedQueue::new(places.saturating_add(SPARE_TAKES_AT_ONCE)),
            counted: AtomicUsize::new(0),
            #[cfg(test)]
            in_take: std::sync::OnceLock::new(),
        }
    }

    /// The spares in the queue now: a reading other threads may already have changed.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.queue.len()
    }

    /// The places of the queue.
    #[cfg(test)]
    pub(crate) fn places(&self) -> usize {
        self.queue.capacity()
    }

    /// A spare, if any, uncounted before it leaves the queue. One take at a time: the boundary
    /// of the table the spares were made for. Lock-free, without allocation.
    pub(crate) fn take(&self) -> Option<Box<Envelope>> {
        // Uncounted first: a gate that tops up from now finds the place free, and its spare
        // finds the place of the queue this take leaves.
        self.counted
            .try_update(Ordering::AcqRel, Ordering::Acquire, |counted| {
                counted.checked_sub(1)
            })
            .ok()?;
        #[cfg(test)]
        if let Some(hook) = self.in_take.get() {
            hook(self);
        }
        let spare = self.queue.pop();
        if spare.is_none() {
            // The spare counted is still being made by a gate: its place stays counted.
            self.counted.fetch_add(1, Ordering::AcqRel);
        }
        spare
    }

    /// Fills the queue to `wanted` spares, within its places but those kept for the takes
    /// (`SPARE_TAKES_AT_ONCE`), each from `spare`, made only once its place is counted: a spare
    /// made always enters the queue.
    pub(crate) fn fill(&self, wanted: usize, mut spare: impl FnMut() -> Box<Envelope>) {
        let most = wanted.min(self.queue.capacity() - SPARE_TAKES_AT_ONCE);
        while self.count_one(most) {
            // A place counted is free in the queue: the push holds.
            let pushed = self.queue.push(spare());
            debug_assert!(pushed.is_ok(), "a spare counted found its queue full");
            if pushed.is_err() {
                self.counted.fetch_sub(1, Ordering::Release);
                return;
            }
        }
    }

    /// Counts the place of one more spare, while fewer than `most` are counted: whether it did.
    fn count_one(&self, most: usize) -> bool {
        self.counted
            .try_update(Ordering::AcqRel, Ordering::Acquire, |counted| {
                (counted < most).then_some(counted + 1)
            })
            .is_ok()
    }
}

/// What the boundary of a track holds of the changes of players dated for a group: the changes
/// taken from the queue of its place, not yet applied, and the calls of those its world answers,
/// held until their change applies. Each reserved at the opening with the places of the queue,
/// never grown: a place of the queue is taken for each change until it applies here, so neither
/// can be full.
#[cfg(feature = "paired-tracks")]
struct DatedChangeTables {
    /// The changes taken, in the order `(at, call)` once `sorted`.
    changes: Vec<crate::play::DatedPlayerChange>,
    /// Whether `changes` is in its order: changes taken since the last sort are not.
    sorted: bool,
    /// The calls answered `pending` whose change this world answers, each waiting for its end.
    #[expect(
        clippy::vec_box,
        reason = "a call's box moves between queues and tables, never copied or freed on the frame"
    )]
    held: Vec<Box<Envelope>>,
}

/// A boundary counted in the place of its track while it takes the changes of players dated for
/// a group (`TrackInbound::enter_take`): it leaves when dropped, whatever way the take ends.
#[cfg(feature = "paired-tracks")]
struct Taking<'i>(&'i TrackInbound);

#[cfg(feature = "paired-tracks")]
impl Drop for Taking<'_> {
    fn drop(&mut self) {
        self.0.leave_answering();
    }
}

/// What the boundary of the main track follows of the calls before the stop of the host held
/// in its place (`Registry::stop_state`), from the first boundary that finds it held to the
/// one that releases it: the stop is released once none of them waits in the tables of the
/// boundary, nor in its queue, nor with node 2 (a read ranged before it, still to play); or,
/// when they stay in the queue for want of room, or with node 2, once that blocking persists —
/// none of them moved, read, taken or played, for `command.stop_wait_max_ms`
/// (`Registry::stop_blocking_persists`).
#[derive(Clone, Copy)]
struct StopWait {
    /// Whether a stop held is followed (its counts set at the first boundary that found it).
    followed: bool,
    /// How many calls before it are still in the queue of the track: those it held when the
    /// first boundary looked at it, read first since the queue keeps its order.
    in_queue: usize,
    /// How many calls before it the boundary holds, at the head of `deferred` (the calls not
    /// over, put back at its head first, among them): the calls it held when it found the stop,
    /// then those read from `in_queue`, before any call read after them.
    in_tables: usize,
    /// How many reads before it node 2 has still to play: those it held when the first boundary
    /// looked at it, then those ranged from the calls before it. Node 2 plays its reads in the
    /// order they were ranged, and a read before the stop is always ranged before any read
    /// after it (the calls before it are read and taken first): they are the first of
    /// `reads_with_node_2`.
    reads_before: usize,
    /// How many reads node 2 held at the end of the last boundary, the reads before the stop
    /// first: what node 2 played since is what it holds less.
    reads_with_node_2: usize,
    /// Whether node 2 played reads before the stop since the last boundary: a move of the calls
    /// before it, as a call read or taken is.
    reads_moved: bool,
}

impl StopWait {
    /// No stop followed.
    const NONE: Self = Self {
        followed: false,
        in_queue: 0,
        in_tables: 0,
        reads_before: 0,
        reads_with_node_2: 0,
        reads_moved: false,
    };

    /// The boundary finds `in_flight` reads still with node 2: all of them before the stop when
    /// it is `found` now; otherwise those node 2 played since the last boundary, the first,
    /// leave the count of the reads before it, and are a move of the calls before it.
    fn reads_found(&mut self, in_flight: usize, found: bool) {
        let before = if found {
            in_flight
        } else {
            let played = self.reads_with_node_2.saturating_sub(in_flight);
            self.reads_before.saturating_sub(played)
        };
        self.reads_moved = !found && before < self.reads_before;
        self.reads_before = before;
        self.reads_with_node_2 = in_flight;
    }

    /// A read is ranged for node 2: `before` when it is one of the calls before the stop.
    fn read_ranged(&mut self, before: bool) {
        self.reads_with_node_2 += 1;
        self.reads_before += usize::from(before);
    }

    /// Whether the stop waits for reads before it that node 2 has still to play: the lot that
    /// plays them ends with none left, and the next boundary may release the stop.
    fn waits_for_reads(&self) -> bool {
        self.reads_before > 0
    }

    /// A call is read from the queue: whether it is one of those before the stop.
    fn read_one(&mut self) -> bool {
        let before = self.in_queue > 0;
        self.in_queue -= usize::from(before);
        before
    }

    /// A call is taken from the head of `deferred`: whether it is one of those before the stop.
    fn take_one(&mut self) -> bool {
        let before = self.in_tables > 0;
        self.in_tables -= usize::from(before);
        before
    }

    /// The end of a boundary of the main track that found the stop held; `moved` when it read
    /// calls before the stop from the queue, or took some from its tables. Whether the stop is
    /// released: none of the calls before it is left, or those left in the queue for want of
    /// room, or with node 2, are held by a blocking that persists (see the type): node 2 played
    /// none of its reads before the stop since the last boundary counts as no move, by the one
    /// rule of the calls (a node 2 that does not run, lot after lot, holds the stop no longer
    /// than the wait). Released on a blocking of room that persists, the judgement goes to node
    /// S2 with the stop (`Registry::stop_due`), which lets it pass the global calls held by the
    /// same blocking at once; released on reads alone, node S2 judges its own blocking afresh.
    fn may_release(&mut self, registry: &Registry, moved: bool) -> bool {
        if self.in_tables > 0 {
            // The budget cut them: the next boundary, which the budget asks for, goes on.
            registry.stop_blocking_ends();
            return false;
        }
        if self.in_queue > 0 || self.waits_for_reads() {
            // Held back for want of room, or reads node 2 has still to play: a take, the lot
            // those reads ask for, or the due of the wait brings the next look.
            if !registry.stop_blocking_persists(moved || self.reads_moved) {
                return false;
            }
        }
        if self.in_queue == 0 {
            // Released with no call before it left for want of room: node S2 judges its own
            // blocking afresh.
            registry.stop_blocking_ends();
        }
        *self = Self::NONE;
        true
    }
}

/// The heap of the sleepers of a track: a binary heap of keys `(step, place of job)`, least
/// first, and the position of each place in it, so that a place has one entry at most and
/// its key changes in place. A place per place of job of each, reserved at the opening of the
/// track, never grown: the heap cannot overflow, and its boundary allocates nothing.
pub(crate) struct SleepHeap {
    keys: Vec<(u64, u32)>,
    /// The position of each place of job in `keys`; `NOT_IN_HEAP` for none.
    positions: Box<[u32]>,
}

/// Fixed (structure): the position of a place of job that has no entry in a `SleepHeap`.
const NOT_IN_HEAP: u32 = u32::MAX;

/// Fixed (structure): the children of an entry of a `SleepHeap`, a binary heap.
const HEAP_CHILDREN: usize = 2;

impl SleepHeap {
    /// An empty heap of `places` places, one per place of job.
    pub(crate) fn new(places: NonZeroUsize) -> Self {
        Self {
            keys: Vec::with_capacity(places.get()),
            positions: vec![NOT_IN_HEAP; places.get()].into_boxed_slice(),
        }
    }

    /// For the tests: the number of entries.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.keys.len()
    }

    /// The least key, `(step, place)`.
    pub(crate) fn top(&self) -> Option<(u64, u32)> {
        self.keys.first().copied()
    }

    /// Takes the least key out.
    pub(crate) fn pop(&mut self) {
        if let Some(&(_, place)) = self.keys.first() {
            self.remove(place);
        }
    }

    /// The entry of `place` at `step`: set, or its key changed, up or down.
    pub(crate) fn set(&mut self, place: u32, step: u64) {
        let Some(&at) = self.positions.get(index_of(place)) else {
            return;
        };
        if at == NOT_IN_HEAP {
            let end = self.keys.len();
            self.keys.push((step, place));
            self.place_at(end);
            self.sift_up(end);
            return;
        }
        let at = index_of(at);
        let Some(key) = self.keys.get_mut(at) else {
            return;
        };
        let before = key.0;
        key.0 = step;
        if step < before {
            self.sift_up(at);
        } else {
            self.sift_down(at);
        }
    }

    /// Takes the entry of `place` out, when it has one.
    pub(crate) fn remove(&mut self, place: u32) {
        let Some(at) = self.positions.get_mut(index_of(place)) else {
            return;
        };
        if *at == NOT_IN_HEAP {
            return;
        }
        let at = index_of(core::mem::replace(at, NOT_IN_HEAP));
        let Some(last) = self.keys.pop() else {
            return;
        };
        if at < self.keys.len() {
            self.keys[at] = last;
            self.place_at(at);
            self.sift_down(at);
            self.sift_up(at);
        }
    }

    /// Writes the position of the key at `at`.
    fn place_at(&mut self, at: usize) {
        if let Some(&(_, place)) = self.keys.get(at)
            && let Some(position) = self.positions.get_mut(index_of(place))
        {
            *position = u32::try_from(at).unwrap_or(NOT_IN_HEAP);
        }
    }

    /// Swaps the keys at `a` and `b`, and their positions.
    fn swap(&mut self, a: usize, b: usize) {
        self.keys.swap(a, b);
        self.place_at(a);
        self.place_at(b);
    }

    fn sift_up(&mut self, mut at: usize) {
        while at > 0 {
            let parent = (at - 1) / HEAP_CHILDREN;
            if self.keys[parent] <= self.keys[at] {
                break;
            }
            self.swap(parent, at);
            at = parent;
        }
    }

    fn sift_down(&mut self, mut at: usize) {
        loop {
            let left = HEAP_CHILDREN * at + 1;
            let right = left + 1;
            let mut least = at;
            if left < self.keys.len() && self.keys[left] < self.keys[least] {
                least = left;
            }
            if right < self.keys.len() && self.keys[right] < self.keys[least] {
                least = right;
            }
            if least == at {
                break;
            }
            self.swap(least, at);
            at = least;
        }
    }
}

/// The index of a place of job, of a position or of a number of a player: `usize::MAX`, past
/// every table, on a target whose `usize` cannot hold it.
pub(crate) fn index_of(place: u32) -> usize {
    usize::try_from(place).unwrap_or(usize::MAX)
}

impl TrackCommands {
    /// The generation of the table of its track it was opened with: what a closing made later
    /// in its name passes to `Registry::close_track_of`.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the boundary has a place for one more call read, `in_flight` reads still
    /// with node 2 holding theirs: every accepted call has a place for its envelope.
    fn has_room(&self, in_flight: usize) -> bool {
        self.waiting.len() + self.deferred.len() + in_flight < self.capacity.get()
    }

    /// The number of envelopes waiting for a place in the outbound queue: what the tests of
    /// the crate read.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// The calls the boundaries of step `tick` ranked so far — the commands of the systems,
    /// the game actions, then the calls of the surfaces — what the history of the step counts;
    /// zero for a step whose ranks have not begun.
    pub fn ranked_at(&self, tick: TickIndex) -> u32 {
        if self.ranked_step == Some(tick) {
            self.rank
        } else {
            0
        }
    }

    /// The places of answers held that hold a call (`HeldAnswers::holding`): what the boundary
    /// counts besides its calls run again, as the tests of the crate read it.
    #[cfg(test)]
    pub(crate) fn answers_held(&self) -> usize {
        self.held_answers.holding()
    }

    /// The number of game actions waiting for their date.
    pub fn dated(&self) -> usize {
        self.dated.len()
    }

    /// The step of the nearest game action waiting for its date, when every action waiting is
    /// dated by a step: what a track may sleep until (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1). None when no action waits, or when one is dated by an instant, whose step only its
    /// time base says, or by nothing, which only a walk judges. Kept as the table changes: one
    /// comparison, no walk.
    pub fn next_dated_step(&self) -> Option<TickIndex> {
        if self.dated.is_empty() || self.dated_by_instant > 0 {
            return None;
        }
        Some(TickIndex(self.dated_steps.0))
    }

    /// Installs the source of identities of a replayed script; gives back the one it
    /// replaces.
    pub fn install_ids(&mut self, ids: IdSource) -> IdSource {
        core::mem::replace(&mut self.ids, ids)
    }

    /// The sink of the commands the systems of the track sent during step `tick - 1`, drained
    /// by node 1 of step `tick` before the game actions (`World::drain_sent_commands`): they
    /// draw on the source of identities of the track, take the first ranks of the boundary
    /// and enter its record. It opens the boundary: the ranks start again from zero, and
    /// `apply_surface_writes` of the same step goes on after them; a second sink of the same
    /// step goes on after the first, before its boundary; one opened after it starts again
    /// from zero. `owner_state` is what the holder of the boundary lends the handlers of those
    /// commands, as it lends it to the calls of the surfaces (`BoundaryInput::owner_state`).
    pub fn sent_calls<'a>(
        &'a mut self,
        registry: &'a Registry,
        tick: TickIndex,
        track: TrackId,
        steps: &'a mut dyn StepSink,
        owner_state: Option<&'a mut (dyn core::any::Any + Send)>,
    ) -> SentCalls<'a> {
        self.ranks_of_step(registry, tick);
        SentCalls {
            commands: self,
            registry,
            tick,
            track,
            steps,
            ranked: None,
            last_found: None,
            owner_state,
            #[cfg(feature = "rollback")]
            replayed: None,
        }
    }

    /// The sink of `sent_calls` for the step `tick` played again: the ranks are those of its first
    /// pass, and nothing of it is said nor recorded, which that pass did; the handlers are lent
    /// nothing of the owner.
    #[cfg(feature = "rollback")]
    pub fn replayed_calls<'a>(
        &'a mut self,
        registry: &'a Registry,
        tick: TickIndex,
        track: TrackId,
        steps: &'a mut dyn StepSink,
    ) -> SentCalls<'a> {
        SentCalls {
            commands: self,
            registry,
            tick,
            track,
            steps,
            ranked: None,
            last_found: None,
            owner_state: None,
            replayed: Some(0),
        }
    }

    /// Starts the ranks again only when the step changes: the commands of the systems and
    /// every boundary of a step (a lot without a step, then the lot that opens it) share one
    /// run, so that (track, step, rank) stays one order, without a gap or a double. Reads the
    /// number of the last pass of node S2 begun, once for the boundary: one relaxed read.
    fn ranks_of_step(&mut self, registry: &Registry, tick: TickIndex) {
        self.pass_seen = registry.service_passes.load(Ordering::Relaxed);
        if self.ranked_step != Some(tick) {
            self.rank = 0;
            self.ranked_step = Some(tick);
        }
    }

    /// The rank of the next call recorded in the step.
    fn take_rank(&mut self) -> u32 {
        let rank = self.rank;
        self.rank += 1;
        rank
    }

    /// The calls held for the end of a change of players dated for a group: places of the table
    /// they take while they wait (`TrackInbound::table_full`).
    fn held_for_changes(&self) -> usize {
        #[cfg(feature = "paired-tracks")]
        {
            self.dated_changes.held.len()
        }
        #[cfg(not(feature = "paired-tracks"))]
        {
            0
        }
    }

    /// A call of a change of players the hook dated for a group, with the receipt of its deposit
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md, §5): what the boundary does for a job
    /// started at the boundary. The call is handed over to an envelope that keeps its arguments
    /// and its result and waits in the table of the calls held, for its end when its change
    /// applies in this world; the envelope given back goes out `pending`, marked that its answer
    /// follows, and says no step applied. A call of a local source takes one more place of answer
    /// for its end, as a call that goes on as a job does (`Registry::one_more_answer_place`):
    /// otherwise that end, coming after the `pending` took the place, would find none. A receipt
    /// that does not name this call and this track, or no place left to hold it, fails the call
    /// (`command.internal`): never a call that waits without end. A deposit refuses a track that
    /// answers other than the one the hook says received the call
    /// (`Registry::date_player_change`): a hook that passes its own track there never sees a
    /// receipt of a deposit made for this call refused here. The one allocation of the path: the
    /// envelope handed over, on a change routed to a group only.
    fn hold_for_its_change(
        &mut self,
        registry: &Registry,
        mut envelope: Box<Envelope>,
        (receipt, track): (crate::play::DepositedChange, TrackId),
    ) -> Box<Envelope> {
        #[cfg(feature = "paired-tracks")]
        {
            let held = &mut self.dated_changes.held;
            if receipt.call == envelope.invocation
                && receipt.answered_by == track
                && held.len() < held.capacity()
            {
                registry.one_more_answer_place(&mut envelope);
                held.push(envelope.hand_over());
                finish(&mut envelope, Ok(crate::decl::Applied::Pending));
                envelope.answer_follows = true;
                envelope.applied_at_tick = None;
                return envelope;
            }
        }
        #[cfg(not(feature = "paired-tracks"))]
        let _ = (registry, receipt, track);
        envelope.fail(route_without_its_receipt());
        envelope
    }

    /// Takes into the table of the boundary the changes of players dated for a group deposited
    /// for this world since the last boundary: one atomic read when none is in flight. The
    /// boundary counts itself in the place while it takes (`TrackInbound::enter_take`), so that
    /// an opening waits for it, and a table the place no longer holds takes nothing:
    /// every change in the queue is of this table's generation, and its table has
    /// a place for each. A change past them, which the places make impossible, is a count gone
    /// wrong, caught by a `debug_assert!`; were it to come all the same, this world would not
    /// apply a change the other worlds of the group apply, and they would diverge: its place is
    /// given back and its call held here answered `command.internal`, never left waiting.
    #[cfg(feature = "paired-tracks")]
    fn take_dated_changes(&mut self, registry: &Registry, inbound: &TrackInbound) {
        let queue = &inbound.dated_changes;
        if !queue.any() || !inbound.enter_take(self.generation) {
            return;
        }
        let _taking = Taking(inbound);
        #[cfg(test)]
        test_pause(&WHILE_TAKING_DATED);
        while let Some(dated) = queue.pop() {
            let tables = &mut self.dated_changes;
            debug_assert!(
                tables.changes.len() < tables.changes.capacity(),
                "a change of players dated past the places of its generation"
            );
            if tables.changes.len() < tables.changes.capacity() {
                tables.changes.push(dated);
                tables.sorted = false;
                continue;
            }
            queue.give_place(self.generation);
            if let Some(rank) = tables
                .held
                .iter()
                .position(|envelope| envelope.invocation == dated.call)
            {
                let envelope = tables.held.swap_remove(rank);
                registry.answer_gone(envelope, &crate::gate::internal());
            }
        }
    }

    /// Ends the call `dated` names, held in this world for its change, with what the change did
    /// here: its result and status written as the command writes them alone, applied at `tick`,
    /// late by the steps past its date, recorded at its rank of the step and put out, once.
    #[cfg(feature = "paired-tracks")]
    fn end_dated_call(
        &mut self,
        registry: &Registry,
        (dated, tick): (&crate::play::DatedPlayerChange, TickIndex),
        outcome: Result<crate::play::PlayerChangeOutcome, CommandError>,
        woke: &mut bool,
    ) -> bool {
        let held = &mut self.dated_changes.held;
        let Some(rank) = held
            .iter()
            .position(|envelope| envelope.invocation == dated.call)
        else {
            return false;
        };
        let mut envelope = held.swap_remove(rank);
        let written = outcome.and_then(|outcome| {
            let result = envelope
                .result
                .as_deref_mut()
                .ok_or_else(crate::gate::internal)?;
            crate::commands::write_player(result, outcome.player())?;
            Ok(outcome.applied())
        });
        finish(&mut envelope, written);
        envelope.applied_at_tick = Some(tick);
        envelope.late_by = tick.0.saturating_sub(dated.at.0);
        record_call(registry, self, &envelope, tick);
        self.out(registry, envelope, woke);
        true
    }

    /// Gives the answer of the call `held` names, held by its handler (`CallSite::hold_answer`;
    /// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): called by the holder
    /// of the boundary of this track on node 1, at the step `tick` (in a lot without a step, the
    /// step still to open), at the rank of an end of a job applied: after the commands its
    /// systems sent, before the calls of the surfaces. A done or unchanged end writes its values
    /// into the result held (`HeldEnd::write`); the end is applied at `tick`, recorded at its
    /// rank of the step, and put out, once. Several ends at one boundary are recorded in the
    /// order of the calls. A receipt that names no call held here (given already, never held, of
    /// another track) fails with `command.internal`, and nothing changes. No allocation, no lock:
    /// a look at one place, a record, a push into the outbound queue, a wake of the endpoint.
    pub fn answer_held(
        &mut self,
        registry: &Registry,
        tick: TickIndex,
        held: HeldCall,
        end: HeldEnd<'_>,
    ) -> Result<(), CommandError> {
        let mut envelope = self
            .held_answers
            .take(held)
            .ok_or_else(held_answer_unknown)?;
        let outcome = match end.outcome {
            HeldOutcome::Done => Ok(crate::decl::Applied::Done),
            HeldOutcome::Unchanged => Ok(crate::decl::Applied::Unchanged),
            HeldOutcome::Failed(error) => Err(error),
        };
        if outcome.is_ok()
            && let Some(result) = envelope.result.as_deref_mut()
        {
            (end.write)(result);
        }
        finish(&mut envelope, outcome);
        envelope.applied_at_tick = Some(tick);
        self.ranks_of_step(registry, tick);
        record_call(registry, self, &envelope, tick);
        self.put_out_behind_waiting(registry, envelope);
        Ok(())
    }

    /// Puts out the end of a call held, never before the answers that wait for room, its
    /// `pending` among them: those go first, while the outbound queue has room; the end goes
    /// behind those left. What is left asks for room; room come meanwhile (the bit of the track
    /// lowered by this ask), what waits goes again, here, until nothing waits or the bit stays up,
    /// which a take of an envelope finds and answers by a lot of the track. So an end left
    /// waiting is given by a track at rest, its own wake or not, and no lot is asked for nothing.
    /// The answer of a local source goes to its queue, where its `pending` went.
    fn put_out_behind_waiting(&mut self, registry: &Registry, envelope: Box<Envelope>) {
        let Err(envelope) = registry.send_local(envelope) else {
            return;
        };
        let mut woke = flush_waiting(registry, &mut self.waiting) > 0;
        if self.waiting.is_empty() {
            match registry.push_out(envelope) {
                Ok(()) => woke = true,
                Err(envelope) => self.waiting.push_back(envelope),
            }
        } else {
            self.waiting.push_back(envelope);
        }
        #[cfg(test)]
        test_pause(&BEFORE_ASKING_ROOM);
        while !self.waiting.is_empty() && registry.room_came_for(self.track) {
            woke |= flush_waiting(registry, &mut self.waiting) > 0;
        }
        if woke {
            registry.wake();
        }
    }

    /// The budget of the boundary is spent before the call of `envelope`, a call `before_stop` or
    /// not: it goes back to the head of those left, none of them applied now, each counted once
    /// however many boundaries leave it. How many are left.
    fn cut_by_budget(
        &mut self,
        registry: &Registry,
        mut envelope: Box<Envelope>,
        before_stop: bool,
    ) -> u32 {
        // Read at this step, applied at none yet.
        envelope.applied_at_tick = None;
        self.deferred.push_front(envelope);
        self.stop.in_tables += usize::from(before_stop);
        let mut newly = 0_u64;
        for left in &mut self.deferred {
            if !left.counted {
                left.counted = true;
                newly += 1;
            }
        }
        registry
            .counters
            .deferred_by_budget
            .fetch_add(newly, Ordering::Relaxed);
        t3dd_base::noise::saturated_u32(self.deferred.len())
    }

    /// Puts `envelope` out at the boundary of its track, the one way an envelope leaves it: the
    /// place of answer held its handler took and did not hand over is given back first
    /// (`release_place`). That of an action sampled goes back to its reserve.
    fn out(&mut self, registry: &Registry, mut envelope: Box<Envelope>, woke: &mut bool) {
        self.release_place(&mut envelope);
        if envelope.kind == CallKind::Sampled {
            if let Some(reserve) = self.sampled.as_deref_mut() {
                reserve.give_back(envelope);
            }
            return;
        }
        put_out(registry, &mut self.waiting, envelope, woke);
    }

    /// Gives back the place of answer held the handler of the call of `envelope` took and did not
    /// hand over (`CallSite::hold_answer`), when the call ends otherwise: one test of an
    /// `Option` for a call that took none, constant time for one that did.
    fn release_place(&mut self, envelope: &mut Envelope) {
        if let Some(place) = envelope.held_place.take() {
            self.held_answers.give_back(envelope.invocation, place);
        }
    }

    /// Hands the call `envelope` over to the place its handler took (`CallSite::hold_answer`):
    /// the envelope that stays goes out `pending`, marked that its answer follows, and says no
    /// step applied, as a call held for a change of players does; the one handed over keeps its
    /// arguments and its result, and waits for its end. A call of a local source takes one more
    /// place of answer for that end (`Registry::one_more_answer_place`). The envelope handed
    /// over is a spare of the table, made off the frame (`SpareEnvelopes::take`): the path
    /// allocates nothing, the copy of a key of request the call carries written into the room
    /// of a key of the spare (`Envelope::hand_over_into`). Only when no spare is left (a call
    /// that entered the queue without the gate topping up, or more calls held from the queue
    /// than places) is a box made here, so that no call ever fails for want of one.
    fn hold_its_answer(&mut self, registry: &Registry, envelope: &mut Envelope, held: HeldCall) {
        let track = self.track;
        let held_here = self.held_answers.hold(held, || {
            registry.one_more_answer_place(envelope);
            if let (Some(inbound), Some(command)) = (registry.track(track), envelope.command) {
                inbound.note_held(command);
            }
            match self.spares.as_ref().and_then(|spares| spares.take()) {
                Some(spare) => envelope.hand_over_into(spare),
                None => envelope.hand_over(),
            }
        });
        if !held_here {
            // A place not taken by this call: a count gone wrong, caught in a debug build; the
            // call fails, never left waiting, and its place, if any, is free again.
            debug_assert!(held_here, "an answer held at a place its call did not take");
            finish(envelope, Err(crate::gate::internal()));
            return;
        }
        // The place holds the call now: the `pending` that goes out gives nothing back.
        envelope.held_place = None;
        finish(envelope, Ok(crate::decl::Applied::Pending));
        envelope.answer_follows = true;
        envelope.applied_at_tick = None;
    }

    /// The track it was opened for.
    pub(crate) fn track(&self) -> TrackId {
        self.track
    }

    /// The game actions one step may play: the places of the table of their order.
    pub(crate) fn actions_of_a_step(&self) -> usize {
        self.order.capacity()
    }

    /// Says of the actions of a source that left, dated and still to play, that it did.
    pub(crate) fn note_left(&mut self, left: &SourceLeft) {
        let stamps = self.dated.iter_mut().flat_map(|one| &mut one.stamp);
        for stamp in stamps {
            stamp.source_left |= left.made(stamp.source, stamp.seq);
        }
    }

    /// Whether the table of dated actions has a place left for an action, the last ones only for a
    /// `release`.
    pub(crate) fn has_place_for_an_action(&self, release: bool) -> bool {
        let kept = if release { 0 } else { self.releases_kept };
        self.dated.len().saturating_add(kept) < self.dated.capacity()
    }

    /// The places only the release of a button takes.
    pub(crate) fn releases_kept(&self) -> usize {
        self.releases_kept
    }

    /// Puts a game action in the table of dated actions, its date noted.
    pub(crate) fn date(&mut self, envelope: Box<Envelope>) {
        note_date(
            &mut self.dated_steps,
            &mut self.dated_by_instant,
            envelope.stamp.map(|stamp| stamp.target),
        );
        self.dated.push(envelope);
    }
}

/// The key of the order of a game action: `(date, player, source)`, then its number
/// (`PlayStamp::order_key`); none and 0 for an envelope without a stamp, first.
type PlayOrderKey = (Option<((DateKind, u16, i128), u32, SourceId)>, u32);

/// The key of the order of `envelope`.
fn play_order_key(envelope: &Envelope) -> PlayOrderKey {
    #[cfg(test)]
    crate::probe::count(crate::probe::Probe::OrderKey);
    envelope.stamp.map_or((None, 0), |stamp| {
        let (date, player, source, seq) = stamp.order_key();
        (Some((date, player, source)), seq)
    })
}

/// Puts `items` in the order they play, sorted in place by the `key` of each: what holds its
/// numbers apart (its date, its source…), then its number, the numbers of a source that started
/// again at 0 after its last ones.
fn put_in_play_order<T, G: Ord>(items: &mut [T], key: impl Fn(&T) -> (G, u32)) {
    // The lowest and the highest number among them.
    let (mut least, mut most) = (u32::MAX, 0);
    for (_, seq) in items.iter().map(&key) {
        (least, most) = (least.min(seq), most.max(seq));
    }
    items.sort_unstable_by_key(&key);
    if crate::play::may_restart(least, most) {
        crate::play::put_restarted_after(
            items,
            |first, second| key(first).0 == key(second).0,
            |item| key(item).1,
        );
    }
}

/// The earliest and the latest step of a table that holds no action dated by a step.
const NO_DATED_STEP: (u64, u64) = (u64::MAX, 0);

/// Notes the date `target` of an action of the table of dated actions in what it holds: its
/// step, or one more action dated by an instant (or by nothing, which only a walk judges).
fn note_date(steps: &mut (u64, u64), by_instant: &mut usize, target: Option<StampTarget>) {
    match target.and_then(StampTarget::as_tick) {
        Some(aimed) => *steps = (steps.0.min(aimed.0), steps.1.max(aimed.0)),
        None => *by_instant += 1,
    }
}

/// What `envelope` does to a button: none for an action of another kind of value.
fn button_change(envelope: &Envelope) -> Option<crate::play::ButtonChange> {
    crate::play_sink::button_of(envelope.command?, envelope.args.as_deref()?)
}

/// The change of players `envelope` asks, when its command is one of the two the registry
/// found at its freeze; its player read by the type of its arguments. A removal whose player
/// cannot be read is refused: applied nowhere, never past the hook.
fn player_change(
    registry: &Registry,
    envelope: &Envelope,
) -> Result<Option<PlayerChange>, CommandError> {
    let Some(command) = envelope.command else {
        return Ok(None);
    };
    if Some(command) == registry.player_add {
        return Ok(Some(PlayerChange::Add));
    }
    if Some(command) != registry.player_remove {
        return Ok(None);
    }
    envelope
        .args
        .as_deref()
        .and_then(t3dd_reflect::value_as::<crate::commands::PlayerArgs>)
        .map(|args| Some(PlayerChange::Remove(PlayerId::from_raw(args.player))))
        .ok_or_else(crate::gate::internal)
}

/// What node 1 receives: the world of its track in exclusive, the history, the step, the
/// budget and the bounds of the game actions read in the version of settings applied to
/// this world, and what the boundary holds of its own.
pub struct BoundaryInput<'w> {
    /// The world of the track.
    pub world: &'w mut dyn WorldAccess,
    /// The history of the documents of the track.
    pub steps: &'w mut dyn StepSink,
    /// The step that begins; in a lot without a step, the step still to open.
    pub tick: TickIndex,
    /// Whether this lot opens the step `tick`. A lot without a step (a track paused, settings
    /// alone) applies the calls of the surfaces and plays no game action: those dated for
    /// `tick` wait for the lot that opens it, and those without a date are given `tick`, not
    /// the step after. It carries in `tick` the step still to open, the number the lot that
    /// opens it will carry: the ranks of the calls go on from one boundary of a step to the
    /// next, and another number would start them again at zero and double them.
    pub opens_step: bool,
    /// The track.
    pub track: TrackId,
    /// The budget of the boundary.
    pub budget: BoundaryBudget,
    /// The bounds of node 1.
    pub play_limits: PlayLimits,
    /// What the boundary holds of its own.
    pub commands: &'w mut TrackCommands,
    /// The hook called around each game action and before each change of players; none
    /// for a track alone.
    pub hook: Option<&'w mut dyn BoundaryHook>,
    /// What the holder of the boundary lends the handlers of the calls of the surfaces of the
    /// track, for the boundary (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): they reach it
    /// by `ControlCtx::owner_state` and `ObserveCtx::owner_state`, knowing its type. This crate
    /// does not know the type, never reads it, never keeps it. `None` for a holder that lends
    /// nothing.
    pub owner_state: Option<&'w mut (dyn core::any::Any + Send)>,
}

/// What a boundary did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BoundaryReport {
    /// Calls applied.
    pub applied: u32,
    /// Game actions applied.
    pub play_applied: u32,
    /// Game actions refused at node 1.
    pub play_refused: u32,
    /// Calls left for the next boundary by the budget.
    pub deferred_by_budget: u32,
    /// Calls left for the next pass of node S2 for want of a place for their answers.
    pub deferred_by_room: u32,
    /// Reads ranged for node 2.
    pub reads: u32,
    /// Global commands handed to the service lot.
    pub global: u32,
    /// Slices of ends of jobs applied, the last slice of an end included: an end applied in
    /// several slices does something at each pass, though its call is answered only once.
    pub slices: u32,
    /// Envelopes left waiting given to the outbound queue, and starts held whose `pending`
    /// went out: work for a client that waited, though no call is applied.
    pub passed_on: u32,
    /// Calls that need the worlds of tracks (`CommandDecl::lends_tracks`) served by a pass of node
    /// S2, those worlds lent.
    pub lends: u32,
    /// The instant the budget of the boundary ends, from the instant it began: the deadline
    /// of the reads it ranged for node 2; `Nanos(u64::MAX)` for a budget without limit. Zero
    /// for a pass of node S2, which ranges no read.
    pub reads_deadline: Nanos,
    /// Whether the boundary left work its track takes up at once (calls cut by the budget or run
    /// again, the stop that waits for reads, a read of the queue bounded by the tables, room
    /// come for the answers that wait): what it asks a lot of its track for, which a holder of a
    /// track with its own wake, never woken by its own boundary, reads here (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    /// Always false in the report of a pass of node S2, which asks through its own mark.
    pub goes_on: bool,
}

/// What node 2 did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReadReport {
    /// Reads played.
    pub played: u32,
    /// Reads left for the next step: not begun at the deadline.
    pub left: u32,
    /// Whether node 2 left work its track takes up at once (reads left, room come for the answers
    /// it set aside for want of room): what it asks a lot of its track for, which a holder of a
    /// track with its own wake, never woken by its own node 2, reads here (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    pub goes_on: bool,
}

/// The quota of a game action per player in a step of `step_ns`: `max_per_tick` for an
/// action of no declared rate; ⌈rate × step ÷ second⌉ for one of a declared `rate`, at least
/// one, `u32::MAX` past it. On 64 bits: a product past them is past 1.8 × 10¹⁰ steps of a
/// second, so a quota past `u32::MAX`, as it is on 128.
pub(crate) fn play_quota(rate: u32, step_ns: u64, max_per_tick: u32) -> u32 {
    if rate == 0 {
        return max_per_tick;
    }
    u64::from(rate)
        .checked_mul(step_ns)
        .and_then(|work| u32::try_from(work.div_ceil(NS_PER_SECOND).max(1)).ok())
        .unwrap_or(u32::MAX)
}

impl Registry {
    /// Opens the commands of a track, when it is born: its inbound queue, its tables
    /// reserved now. Limits out of their range (`PlayLimits::out_of_range`) are refused with
    /// `command.invalid_arguments` and the range, before anything opens: the tables of a
    /// track are sized by them. No place for an answer held: `open_track_holding`.
    pub fn open_track(
        &self,
        track: TrackId,
        limits: &PlayLimits,
    ) -> Result<TrackCommands, CommandError> {
        self.open_track_holding(track, limits, 0)
    }

    /// `open_track`, with `held_places` places for the answers its handlers hold
    /// (`CallSite::hold_answer`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): as many as the opener needs (the loop asks its own count), reserved now with as many
    /// places more in the table of the answers that wait for room, whatever the options of the
    /// crate. The registry does not know why.
    pub fn open_track_holding(
        &self,
        track: TrackId,
        limits: &PlayLimits,
        held_places: usize,
    ) -> Result<TrackCommands, CommandError> {
        limits.checked()?;
        // A track with its own wake opens again on its holder's thread only (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
        self.check_holder(track)?;
        // The live value, converted and judged at each opening: 0 is refused with its range,
        // never raised to one place. It makes the inbound queue at the first opening of the
        // place of the track; a track opened again keeps its queue, and its tables follow the
        // places of that queue (`command.inbound_capacity` applies to every track at the next
        // start of the host).
        let live = LiveSettings::get(&self.live.inbound_capacity);
        let asked = capacity(live).ok_or_else(|| {
            built(
                codes::INVALID_ARGUMENTS,
                crate::settings::out_of_range_text(
                    "command.inbound_capacity",
                    live,
                    crate::settings::bounds::INBOUND_CAPACITY_LEAST,
                    crate::settings::bounds::INBOUND_CAPACITY_MOST,
                ),
            )
        })?;
        // Every refusal before the place opens: an error from here says nothing changed, the
        // table before, if any, still open.
        let pending =
            usize::try_from(limits.pending_capacity).map_err(|_| crate::gate::internal())?;
        // Those only a release takes, past the capacity asked.
        let releases_kept =
            usize::try_from(limits.held_per_player).map_err(|_| crate::gate::internal())?;
        let sources_kept = usize::try_from(
            limits
                .seq_sources_per_player
                .saturating_mul(limits.max_players),
        )
        .map_err(|_| crate::gate::internal())?;
        let dated_actions = pending
            .checked_add(releases_kept)
            .ok_or_else(crate::gate::internal)?;
        let per_step = usize::try_from(limits.max_per_tick.saturating_mul(limits.max_players))
            .map_err(|_| crate::gate::internal())?;
        // The places of the queue of the track and of its changes of players dated: those it
        // has when it opened before, those it will be made with otherwise.
        let made = self.tracks.get(usize::from(track.to_raw()));
        let queue_places = made.map_or(asked.get(), |inbound| inbound.places.get());
        #[cfg(feature = "paired-tracks")]
        let dated_places = made.map_or_else(
            || usize::try_from(limits.max_players).unwrap_or(usize::MAX),
            |inbound| inbound.dated_changes.places(),
        );
        #[cfg(not(feature = "paired-tracks"))]
        let dated_places = 0;
        let waiting_places =
            waiting_places(queue_places, dated_actions, dated_places, held_places)?;
        let ids = self.track_ids().ok_or_else(|| {
            built(
                codes::UNAVAILABLE,
                "the session has no identifiers left for a new track".to_owned(),
            )
        })?;
        // The place opens in its next generation, the calls left by the generation before
        // answered that it closed (`open_inbound`).
        let inbound = self
            .open_inbound(track, limits, asked)
            .ok_or_else(|| crate::gate::unknown_track(track))?;
        let places = inbound.places;
        let generation = inbound.generation();
        // The spare envelopes of its answers held, made now, off the frame.
        let spares = inbound.ready_spares(held_places);
        debug_assert_eq!(
            places.get(),
            queue_places,
            "the queue of the track made meanwhile"
        );
        inbound.players.forget(limits.max_players);
        inbound
            .retry_after_ms
            .store(self.new_track_retry_after_ms(), Ordering::Relaxed);
        // Its record, reserved now; the readers of the session read it from its birth. At
        // `session.calls_capacity` 0, no record: no ring, nothing to read.
        let record =
            capacity(LiveSettings::get(&self.live.session_calls_capacity)).map(SequencedRing::new);
        self.publish_record(&inbound.record, record.as_ref());
        // Its heap of sleepers made from the places of jobs, after the place of the track is
        // published (`open_inbound`), before its first boundary: a track opened again finds
        // its sleepers, which the heap of its life before took away; a track born finds those
        // asleep on it before its birth. One read of each place, off a frame.
        let mut sleepers = SleepHeap::new(self.jobs.places());
        for place in 0..t3dd_base::noise::saturated_u32(self.jobs.places().get()) {
            if let Some(due) = self.sleep_of(place, track) {
                sleepers.set(place, due);
            }
        }
        // A replay asleep until a step of the table before, which this opening may have closed
        // itself: its lines count from the first step of this one, read at its next turn.
        self.wake_replays_asleep_on(track);
        Ok(TrackCommands {
            track,
            generation,
            waiting: VecDeque::with_capacity(waiting_places),
            deferred: VecDeque::with_capacity(places.get()),
            again: VecDeque::with_capacity(places.get()),
            slices_after: false,
            line: WaitingLine::default(),
            dated: Vec::with_capacity(dated_actions),
            dated_steps: NO_DATED_STEP,
            dated_by_instant: 0,
            order: Vec::with_capacity(per_step.min(pending)),
            capacity: places,
            record,
            ids,
            gestures: GestureTable::new(crate::settings::bounds::GESTURE_MAX_OPEN_MOST),
            rank: 0,
            ranked_step: None,
            pass_seen: 0,
            published_retry: None,
            // The first boundary looks once: a world kept from a track opened before may
            // still hold its reads.
            reads_out: true,
            // The opening lowered the flag it publishes.
            table_full: false,
            sleepers,
            stop: StopWait::NONE,
            #[cfg(feature = "paired-tracks")]
            dated_changes: DatedChangeTables {
                changes: Vec::with_capacity(dated_places),
                sorted: true,
                held: Vec::with_capacity(dated_places),
            },
            held_answers: HeldAnswers::new(held_places),
            ordered_by: None,
            spares,
            sampled: None,
            left: Vec::new(),
            sources_kept,
            releases_kept,
        })
    }

    /// Closes a track: its calls are refused afterwards, and those still in its queue answer
    /// `command.unavailable`. Whether it closed it — false when it was not open.
    pub fn close_track(&self, track: TrackId) -> bool {
        let Some(inbound) = self.tracks.get(usize::from(track.to_raw())) else {
            return false;
        };
        let state = inbound.state();
        if !(is_open(state) && self.close_state(inbound, state)) {
            return false;
        }
        // The calls still in its queue answer that it closed (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2).
        self.answer_left(inbound, &crate::gate::track_closed(track));
        // The ends of jobs that wait for room in it: no boundary makes any for them now.
        self.wake_every_end_waiting_room(inbound);
        self.wake_replays_asleep_on(track);
        self.closed_main_wakes_the_service(track);
        true
    }

    /// Closes the table of `track` in its generation `generation` only: a later generation — a
    /// track born at its place since — is left open. Whether the table is closed in that
    /// generation, by this call or before.
    pub fn close_track_of(&self, track: TrackId, generation: u64) -> bool {
        self.close_in_generation(track, generation).is_some()
    }

    /// Closes the table of `track` in its generation `generation` only (`close_track_of`): the
    /// table, closed in that generation — now, or before —, or none when a later generation holds
    /// the place.
    fn close_in_generation(&self, track: TrackId, generation: u64) -> Option<&TrackInbound> {
        let inbound = self.tracks.get(usize::from(track.to_raw()))?;
        // Closed by this exchange, or closed before in this generation (the calls refused at a
        // removal): the table is this generation's, closed. Otherwise a later generation holds
        // the place, or the table never opened in this one.
        (self.close_state(inbound, state_of(generation, true))
            || inbound.state() == state_of(generation, false))
        .then_some(inbound)
    }

    /// Closes `inbound` if its state is still `open`, the generation and the bit open, in one
    /// exchange: a table opened since in a later generation is never closed. Its calls are
    /// refused afterwards. Whether it closed it.
    ///
    /// Against a deposit, which pushes then reads the state (`deposit`), and an end of a job
    /// listed for room, which lists itself then reads it (`post_job_end`): this exchange, then a
    /// sequentially consistent fence, then the queue emptied and the list read, by the caller.
    /// Of two threads that each write then read what the other wrote, across such fences on both
    /// sides, one at least sees the other's write
    /// (https://en.cppreference.com/w/cpp/atomic/memory_order, « Sequentially-consistent
    /// ordering », the fences; https://mara.nl/atomics/memory-ordering.html, « Fences »): the
    /// deposit sees the table closed and answers what it left, or the emptying sees the call. The
    /// fences make that order, so the exchange and the reads around them need no stronger order
    /// than their own: acquire-release for the exchange, which publishes the closing.
    pub(crate) fn close_state(&self, inbound: &TrackInbound, open: u64) -> bool {
        let closed = open & !TABLE_OPEN;
        if inbound
            .state
            .compare_exchange(open, closed, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        fence(Ordering::SeqCst);
        // Its answers waiting for room leave with its table: no take wakes it for them.
        self.forget_room(inbound);
        // Its histories leave with it: the total of the process no longer counts them.
        inbound.history_bytes.store(0, Ordering::Release);
        self.closed_track_wakes_the_lends();
        true
    }

    /// Closes the track of `commands` for good, its track removed
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A46.8): its calls are refused afterwards, as `close_track` does; each call
    /// still in its inbound queue answers that its track closed (`command.unavailable`), as a track
    /// opened again answers the calls left (`open_track`); each call its boundary held — deferred
    /// by the budget, to run again, dated for a later step, ordered for the step — answers that no
    /// track is open; the answers that waited for room in the outbound queue go out; the reads of
    /// its world (`reads`) still pending answer that no track is open, those finished go out; the
    /// ends of jobs that waited for room in its queue are woken, and end that no track is open.
    /// Nothing is left without an answer. Off the frame: it allocates a message per call answered.
    pub fn close_track_for_good(&self, commands: TrackCommands, reads: Option<&BoundaryReads>) {
        let TrackCommands {
            track,
            generation,
            waiting,
            deferred,
            again,
            dated,
            order,
            #[cfg(feature = "paired-tracks")]
            dated_changes,
            held_answers,
            ..
        } = commands;
        let gone = crate::gate::unknown_track(track);
        // The answers that waited for room go first, before anything of the table is answered:
        // a `pending` marked that its answer follows, or the `pending` of a call gone on as a
        // job, is never passed by the end of a job already in its queue (answered that the track
        // closed), a read finished or a cancel.
        for envelope in waiting {
            self.send_out(envelope);
        }
        // The table of the track, its queue and its ends, only in its own generation: closed now,
        // or closed before in it (the calls refused at the removal, `close_track_of`); a track
        // born at the place since keeps its own. The calls still in its queue answer that it
        // closed (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2).
        let inbound = self.close_in_generation(track, generation);
        if let Some(inbound) = inbound {
            #[cfg(test)]
            test_pause(&BEFORE_EMPTYING);
            self.answer_left(inbound, &crate::gate::track_closed(track));
        }
        // The jobs whose end waited for room in its queue take up again: the track closed, their
        // end is answered that no track is open.
        if let Some(inbound) = inbound {
            self.wake_every_end_waiting_room(inbound);
        }
        // The replays asleep until one of its steps: none comes any more. Here, off the frame,
        // and not at the refusal of its calls (`close_track_of`), which takes no lock.
        self.wake_replays_asleep_on(track);
        if let Some(reads) = reads {
            while let Some(read) = reads.pending.pop() {
                self.answer_gone(read, &gone);
            }
            while let Some(read) = reads.finished.pop() {
                self.send_out(read);
            }
        }
        let held = deferred
            .into_iter()
            .chain(again)
            .chain(dated)
            .chain(order.into_iter().map(|(_, envelope)| envelope))
            // An action sampled answers nobody.
            .filter(|envelope| envelope.kind != CallKind::Sampled);
        for envelope in held {
            self.answer_gone(envelope, &gone);
        }
        // The calls held for the end of a change of players dated for a group: refused
        // `command.cancelled`, their track closed or replaced (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md,
        // §5); the change, deposited, is never taken back.
        #[cfg(feature = "paired-tracks")]
        if !dated_changes.held.is_empty() {
            let replaced = held_change_cancelled();
            for envelope in dated_changes.held {
                self.answer_gone(envelope, &replaced);
            }
        }
        // The answers held by its handlers: refused `command.cancelled`, their track closed or
        // replaced before their holder gave them (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1
        // (d)); what the call did is not undone.
        if held_answers.holding() > 0 {
            let replaced = held_answer_cancelled();
            for envelope in held_answers.into_held() {
                self.answer_gone(envelope, &replaced);
            }
        }
        self.closed_main_wakes_the_service(track);
    }

    /// The main track of a host whose program holds it closed: the service is woken, whose next
    /// lot releases a stop held in its place (`release_stop_without_main_track`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1), after every call of the track answered. Nothing for any other track or host.
    fn closed_main_wakes_the_service(&self, track: TrackId) {
        if track == TrackId::MAIN && self.main_held_by_program().is_some() {
            self.wake_service();
        }
    }

    /// Answers each call left in the inbound queue of `inbound`, its table closed, with `gone`;
    /// nothing while an opening of the next generation is under way, or once it opened: the
    /// opening answers what is left (`open_inbound`), and the boundary of an open table is the
    /// one consumer of its queue. Each call is taken by one atomic pop: answered once, whoever
    /// empties.
    pub(crate) fn answer_left(&self, inbound: &TrackInbound, gone: &CommandError) {
        inbound.answering.fetch_add(1, Ordering::SeqCst);
        let settled = !inbound.opening.load(Ordering::SeqCst)
            && !is_open(inbound.state.load(Ordering::SeqCst));
        if settled {
            self.empty_left(inbound, gone);
        }
        inbound.answering.fetch_sub(1, Ordering::SeqCst);
    }

    /// Answers each call in the inbound queue of `inbound` with `gone`; the end of a source asks
    /// no answer.
    pub(crate) fn empty_left(&self, inbound: &TrackInbound, gone: &CommandError) {
        while let Some(left) = inbound.inbound.pop() {
            if left.kind != CallKind::SourceEnded {
                self.answer_gone(left, gone);
            }
        }
    }

    /// Answers `envelope` with `gone`: the track it was sent to is no more. The end of a job that
    /// failed keeps its own error.
    pub(crate) fn answer_gone(&self, mut envelope: Box<Envelope>, gone: &CommandError) {
        let own = envelope.error.take();
        let own = own.filter(|_| envelope.kind == CallKind::JobEnd);
        self.fail_and_finish(&mut envelope, own.unwrap_or_else(|| gone.clone()));
        self.send_out(envelope);
    }

    /// Fails `envelope` with `error` and finishes it, before its caller delivers it: the end of a
    /// job leaves its place and the event of its end goes (`job_applied`), as at a boundary; what
    /// its preparation handed on goes. The one way a call that will never run is ended.
    pub(crate) fn fail_and_finish(&self, envelope: &mut Envelope, error: CommandError) {
        envelope.fail(error);
        if envelope.kind == CallKind::JobEnd {
            self.job_applied(envelope);
        }
        envelope.release_prepared();
    }

    /// Deposits `envelope` in the inbound queue of `track` (`inbound`), admitted for the
    /// generation `generation` of its table: the one way a call or the end of a job enters it.
    /// Refused, the envelope given back, when the table is not open in that generation
    /// (`Deposit::Gone`) or the queue is full (`Deposit::Full`). Once in, the state is read again:
    /// closed meanwhile, the closing may have emptied the queue before the envelope came, so the
    /// calls left are answered here that their track closed (`answer_left`). Why each is answered
    /// once: the push then this read, the closing's exchange then its emptying, each pair split by
    /// a sequentially consistent fence (`close_state`), so the closing empties after the push, or
    /// this read sees it closed; each call is taken by one atomic pop. Two reads of the state and
    /// one fence while the track is open.
    pub(crate) fn deposit(
        &self,
        inbound: &TrackInbound,
        track: TrackId,
        generation: u64,
        mut envelope: Box<Envelope>,
    ) -> Result<(), Deposit> {
        // Admitted for `generation`: never pushed in another, so that a call admitted for a
        // track is never played by a track born at its place since.
        let state = inbound.state();
        if !is_open(state) || generation_of(state) != generation {
            return Err(Deposit::Gone(envelope));
        }
        envelope.generation = generation;
        #[cfg(test)]
        test_pause(&BEFORE_PUSH);
        inbound.inbound.push(envelope).map_err(Deposit::Full)?;
        fence(Ordering::SeqCst);
        // Closed since: the closing may have emptied the queue before this envelope came, so the
        // calls left are answered here, whatever their generation, the same answer, their track
        // closed. Opened again since in a later generation, nothing: the boundary of that
        // generation refuses an envelope of another (`track_boundary`). The fence orders this
        // read; it may be relaxed (`close_state`).
        if !is_open(inbound.state.load(Ordering::Relaxed)) {
            self.answer_left(inbound, &crate::gate::track_closed(track));
        }
        Ok(())
    }
}

/// The places of the table of the answers of a track that wait for room: those of its queue, of
/// its `pending` dated actions, of its changes of players `dated` and of its answers `held`,
/// summed without wrapping. An answer held is a call of the track: more of them than its queue
/// holds calls is refused, and so is a sum past what this machine counts (32 bits).
fn waiting_places(
    queue: usize,
    pending: usize,
    dated: usize,
    held: usize,
) -> Result<usize, CommandError> {
    if held > queue {
        return Err(built(
            codes::INVALID_ARGUMENTS,
            format!(
                "the places for answers held of a track are at most the places of its queue ({queue}, `command.inbound_capacity`), not {held}"
            ),
        ));
    }
    [pending, dated, held]
        .into_iter()
        .try_fold(queue, usize::checked_add)
        .ok_or_else(|| {
            built(
                codes::INVALID_ARGUMENTS,
                format!(
                    "the tables of a track hold more places than this machine counts: {queue} of its queue (`command.inbound_capacity`), {pending} of its dated actions (`command.play.pending_capacity`), {dated} of its changes of players (`command.play.max_players`), {held} of its answers held"
                ),
            )
        })
}

/// Why a deposit did not enter the queue of a track, the envelope given back.
pub(crate) enum Deposit {
    /// The queue was full.
    Full(Box<Envelope>),
    /// The table was not open in the generation the envelope was admitted for: closed, or a
    /// track born at the place since.
    Gone(Box<Envelope>),
}

/// Puts an envelope out: the queue of its local source (`Registry::send_local`); any other, the
/// outbound queue (`Registry::push_out`, lock-free) when nothing of the track waits, or the
/// waiting table of the track, behind what waits there, when something does, the queue is full
/// or its overflow holds any, so that it never passes them. Nothing is lost.
fn put_out(
    registry: &Registry,
    waiting: &mut VecDeque<Box<Envelope>>,
    envelope: Box<Envelope>,
    woke: &mut bool,
) {
    let Err(envelope) = registry.send_local(envelope) else {
        return;
    };
    if !waiting.is_empty() {
        waiting.push_back(envelope);
        return;
    }
    match registry.push_out(envelope) {
        Ok(()) => *woke = true,
        Err(envelope) => waiting.push_back(envelope),
    }
}

/// A preparation answered `pending` alone: its call would have no answer.
fn prepared_answer_invalid() -> CommandError {
    CommandError::new(
        codes::PREPARED_ANSWER_INVALID,
        t3dd_base::message!(
            "the preparation of a prepared command answered `pending` without starting a job; it answers `done` or `unchanged`, starts a job (`Prepared::Job`), or waits (`Prepared::Later`)"
        ),
    )
}

/// Gives the envelopes left waiting to the outbound queue, in their order, while it has room and
/// its overflow is empty (`Registry::push_out`). How many it gave: the endpoint is to be woken
/// when one was.
fn flush_waiting(registry: &Registry, waiting: &mut VecDeque<Box<Envelope>>) -> u32 {
    let mut given = 0_u32;
    while let Some(envelope) = waiting.pop_front() {
        if let Err(envelope) = registry.push_out(envelope) {
            waiting.push_front(envelope);
            break;
        }
        given = given.saturating_add(1);
    }
    given
}

/// The work of node 1: envelopes left waiting, game actions of the step, surface writes
/// under the budget, then the reads of the step ranged for node 2.
pub fn apply_surface_writes(registry: &Registry, input: BoundaryInput<'_>) -> BoundaryReport {
    let BoundaryInput {
        world,
        steps,
        tick,
        opens_step,
        track,
        budget,
        play_limits,
        commands,
        mut hook,
        mut owner_state,
    } = input;
    let mut report = BoundaryReport::default();
    let budget_ns = budget.budget_ns();
    // The instant the boundary began: read here under a budget, whose end is the deadline of
    // the reads; without a limit, read only when the open gestures need it. A call is timed
    // only under a budget.
    let mut start = None;
    report.reads_deadline = Nanos(match budget_ns {
        Some(budget_ns) => began(registry, &mut start).saturating_add(budget_ns),
        None => u64::MAX,
    });
    let mut woke = false;
    // Its calls rank after those of the step already ranked (the commands of the systems, a
    // boundary of a lot without a step); otherwise the ranks of the step start here.
    commands.ranks_of_step(registry, tick);
    // A bound of the histories (`history.*`) changed: in force from this boundary.
    if let Some(store) = steps.store() {
        let bounds = registry.history_bounds();
        if store.bounds() != bounds {
            store.set_bounds(bounds);
        }
    }
    let Some(inbound) = registry.track(track) else {
        return report;
    };
    // The step given to the game actions without a date: the next one once this lot opens
    // `tick`; a lot without a step leaves it at `tick`, the first step opened plays them.
    // Sequentially consistent, before the read of the sleepers (`wake_due_sleepers`): a replay that
    // falls asleep writes its sleep, then reads this step (`script_run`).
    if opens_step {
        inbound.next_tick.store(tick.0 + 1, Ordering::SeqCst);
    }
    // The delay of `busy` the gate advises for this track: the budget of the version applied
    // to its world, published when it changes.
    if commands.published_retry != Some(budget) {
        commands.published_retry = Some(budget);
        inbound
            .retry_after_ms
            .store(budget.retry_after_ms(), Ordering::Relaxed);
    }
    // A job sleeps until a step opens: a lot without a step reaches only the step before
    // `tick`, so that it never wakes a sleeper of `tick` for a turn with nothing due. Before
    // the first step, it reaches none: the arrivals wait for the lot that opens it.
    let reached = if opens_step {
        Some(tick)
    } else {
        tick.0.checked_sub(1).map(TickIndex)
    };
    if let Some(reached) = reached {
        registry.wake_due_sleepers(inbound, track, reached, &mut commands.sleepers);
    }
    if !commands.gestures.open.is_empty() {
        let gesture_max_ns =
            u64::from(LiveSettings::get(&registry.live.gesture_max_duration_ms)) * NS_PER_MS;
        let now = began(registry, &mut start);
        commands.gestures.expire(now, gesture_max_ns, |gesture| {
            registry.emit_core(
                CoreTopic::GestureClosed,
                track,
                tick,
                crate::ids::InvocationId::NONE,
                [gesture.0, GESTURE_EXPIRED, 0],
            );
        });
    }
    // 1. The envelopes left waiting, then the reads finished by node 2.
    report.passed_on = flush_waiting(registry, &mut commands.waiting);
    woke |= report.passed_on > 0;
    // The reads still with node 2 hold their places: admission counts them. None ranged
    // since the table was last seen empty: none there, nothing looked up.
    let in_flight = if commands.reads_out {
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::ReadsLookup);
        crate::context::with_resource::<BoundaryReads, _>(&*world, |reads| {
            // One look at the count, then as many pops, never one that finds the queue empty
            // (it would pass a full barrier). Node 2, the one that fills the queue, reads the
            // world this node holds exclusively: nothing enters while it pops, so the queue is
            // empty after them and admission counts only the reads still pending.
            #[cfg(test)]
            crate::probe::count(crate::probe::Probe::FinishedLook);
            for _ in 0..reads.finished.len() {
                #[cfg(test)]
                crate::probe::count(crate::probe::Probe::FinishedPop);
                let Some(envelope) = reads.finished.pop() else {
                    break;
                };
                commands.out(registry, envelope, &mut woke);
            }
            // None waits any more: node 2 does not run while this node holds the world.
            registry.reads_no_longer_wait(track);
            reads.pending.len()
        })
        .unwrap_or(0)
    } else {
        0
    };
    commands.reads_out = in_flight > 0;
    // 2. The calls not over at the last boundary first, then those of the surfaces: every
    // accepted call has a place for its envelope. An undo under way goes after the calls the
    // budget left, when it is its turn to wait (`slices_after`): the calls on its documents wait
    // for it wherever it is, so that no order changes. Never while a stop is followed, whose
    // calls are counted from the head.
    let slices_after = core::mem::take(&mut commands.slices_after) && !commands.stop.followed;
    while let Some(envelope) = commands.again.pop_back() {
        let goes_after = slices_after
            && steps
                .store()
                .is_some_and(|store| store.is_cut_by(envelope.invocation));
        if goes_after {
            commands.deferred.push_back(envelope);
        } else {
            commands.deferred.push_front(envelope);
        }
    }
    // An undo or a redo whose call is over, its track closed on the way: let go, or the calls
    // that wait for it would wait for ever.
    if let Some(store) = steps.store().filter(|store| store.has_cuts()) {
        let gone = store.let_go_of_ended(|by| {
            commands
                .deferred
                .iter()
                .any(|envelope| envelope.invocation == by)
        });
        for (by, steps) in gone {
            crate::context::with_resource_mut::<crate::history::OpenDocuments, _>(
                &mut *world,
                |documents| {
                    registry.history_changed(track, tick, by, &documents.revisions_of(&steps));
                },
            )
            .ok();
        }
    }
    commands
        .line
        .begin(steps.store().is_some_and(|store| store.has_cuts()));
    registry.calls_about_to_be_read(inbound);
    // The stop of the host held in its place waits for this read of the main track, which
    // finds the calls deposited before it: one atomic read, for the main track only.
    let stop_waits = track == TrackId::MAIN && registry.stop_waits_for_the_read();
    // Found for the first time: every call it holds, and every read still with node 2, came
    // before the stop.
    let stop_found = stop_waits && !commands.stop.followed;
    if stop_found {
        commands.stop.followed = true;
        commands.stop.in_tables = commands.deferred.len();
    }
    if stop_waits {
        commands.stop.reads_found(in_flight, stop_found);
    }
    // Whether this read takes calls before the stop from the queue.
    let mut read_before_stop = false;
    // One look at the count, then as many pops, then one look at the count again, for what came
    // meanwhile: a look per round, never a look per call; the room of the boundary is checked
    // before each pop, and a boundary out of room looks no more. The first look reads the head and
    // the tail of the queue in the one total order of `BoundedQueue`: a deposit whose barrier comes
    // before the barrier of `calls_about_to_be_read` is counted by it as a pop would see it, so the
    // proof of `wake_service_for` holds; while the track is open this boundary is the one consumer
    // of the queue, so a call counted stays until its pop. A call deposited during the pops is seen
    // by the look after them and read in this boundary; one deposited after that look has seen the
    // mark lowered, and the wake it asks brings the next boundary.
    #[cfg(test)]
    crate::probe::count(crate::probe::Probe::InboundLook);
    let mut ready = inbound.inbound.len();
    // Whether the read stops for want of room, calls perhaps left in the queue.
    let mut read_stopped = false;
    // The calls in the queue at the first look after the stop was found held count as before
    // it: those of its source were deposited before it (the proof of `wake_service_for`, the
    // gate taking the place after them); a call of another source deposited at this instant
    // counts as before it too, and at worst the stop waits for it, as long as
    // `command.stop_wait_max_ms` bounds.
    if stop_found {
        commands.stop.in_queue = ready;
    }
    'read: while ready > 0 {
        for _ in 0..ready {
            if !commands.has_room(in_flight) {
                read_stopped = true;
                break 'read;
            }
            #[cfg(test)]
            crate::probe::count(crate::probe::Probe::InboundPop);
            let Some(envelope) = inbound.inbound.pop() else {
                break 'read;
            };
            let before_stop = stop_waits && commands.stop.read_one();
            read_before_stop |= before_stop;
            if envelope.kind == CallKind::SourceEnded {
                // Before the actions behind it: those are of a source that came back.
                let left = SourceLeft {
                    source: envelope.invocation.source,
                    before: envelope.stamp.map(|stamp| stamp.seq),
                };
                commands.note_left(&left);
                let_source_go(world, tick, left, lend(&mut hook));
                continue;
            }
            // Admitted for another generation of the table of the track — a call or the end of a
            // job of a track removed, born again at its place since —: never played by this one,
            // never dated by it; it ends, its job with it, that its track closed.
            if envelope.generation != 0 && envelope.generation != commands.generation {
                let mut envelope = envelope;
                registry.fail_and_finish(&mut envelope, crate::gate::track_closed(track));
                commands.out(registry, envelope, &mut woke);
                continue;
            }
            let is_play = envelope.stamp.is_some()
                && envelope
                    .command
                    .and_then(|id| registry.decl(id))
                    .is_some_and(|decl| decl.play == PlayKind::Input);
            if is_play {
                let release = button_change(&envelope).is_some_and(|change| !change.down);
                if commands.has_place_for_an_action(release) {
                    commands.date(envelope);
                } else {
                    let mut envelope = envelope;
                    envelope.fail(dated_table_full(opens_step));
                    commands.out(registry, envelope, &mut woke);
                }
            } else {
                commands.stop.in_tables += usize::from(before_stop);
                commands.deferred.push_back(envelope);
            }
        }
        if !commands.has_room(in_flight) {
            read_stopped = true;
            break;
        }
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::InboundLook);
        ready = inbound.inbound.len();
    }
    // The changes of players dated for a group deposited for this world since the last
    // boundary, taken into its table: one atomic read when none waits.
    #[cfg(feature = "paired-tracks")]
    commands.take_dated_changes(registry, inbound);
    // 3. (a′) The game actions of this step, in the order of their stamps, out of the budget;
    // none in a lot without a step, whose step is still to open. Before them, the changes of
    // players dated for this step, so that a player added at a step plays its actions of that
    // step, and one removed sees them refused.
    for left in commands.left.drain(..) {
        let_source_go(world, tick, left, lend(&mut hook));
    }
    if opens_step {
        #[cfg(feature = "paired-tracks")]
        {
            report.applied += apply_dated_changes(
                registry,
                world,
                (track, tick),
                commands,
                inbound,
                lend(&mut hook),
                &mut woke,
            );
        }
        if let Some(hook) = lend(&mut hook) {
            hook.open_inputs(&mut StepInputs {
                registry,
                world: &mut *world,
                tick,
                budget,
                limits: play_limits,
            });
        }
        play_actions(
            registry,
            world,
            tick,
            budget,
            play_limits,
            commands,
            lend(&mut hook),
            &mut report,
            &mut woke,
        );
    }
    // 4. The other calls, in their order of arrival, under the budget. The clock is read
    // only under a budget: the end of a call timed just before is read once its record is
    // written and its answer put out, so that the budget counts them; the instant a call is
    // judged at is the instant it begins at, one read for both, except after the hook of a
    // change of players, whose time is not the call's: the clock is read again before the
    // application.
    let mut timed = false;
    // Calls before the stop not over: at the head of `deferred` at the next boundary.
    let mut again_before_stop = 0;
    // Whether this boundary played a slice of an undo that goes on.
    let mut undo_sliced = false;
    commands.ordered_by = None;
    // The track stands paused at `tick`, which this lot does not open.
    let paused_here =
        !opens_step && inbound.paused_past.load(Ordering::Acquire) == tick.0.saturating_add(1);
    // Calls before the stop in its tables: those not cut by the budget move on now.
    let took_before_stop = stop_waits && commands.stop.in_tables > 0;
    while let Some(mut envelope) = commands.deferred.pop_front() {
        let before_stop = stop_waits && commands.stop.take_one();
        let mut now = core::mem::take(&mut timed).then(|| boundary_clock(registry));
        if let Some(budget_ns) = budget_ns
            && report.applied > 0
            && {
                let start = began(registry, &mut start);
                let at = *now.get_or_insert_with(|| boundary_clock(registry));
                at.saturating_sub(start) >= budget_ns
            }
        {
            report.deferred_by_budget = commands.cut_by_budget(registry, envelope, before_stop);
            break;
        }
        envelope.applied_at_tick = Some(tick);
        let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
            registry.fail_and_finish(&mut envelope, crate::gate::internal());
            commands.out(registry, envelope, &mut woke);
            continue;
        };
        // A line of a replay given before its step, or behind an order its replay just left.
        if waits_for_its_step(&envelope, decl, (tick, opens_step, paused_here))
            || commands
                .ordered_by
                .is_some_and(|source| source == envelope.invocation.source)
        {
            envelope.applied_at_tick = None;
            again_before_stop += usize::from(before_stop);
            commands.again.push_back(envelope);
            continue;
        }
        // A call on a document another call undoes or redoes over several boundaries waits for
        // its end, behind it and in its order; the calls on other documents pass.
        if decl.scope != Scope::Global
            && let Some(store) = steps.store()
            && (store.has_cuts() || commands.line.holds_any())
        {
            let most = budget.undo_wait_places(commands.capacity.get());
            match commands.line.joins(store, &envelope, decl, most) {
                LinePlace::Passes => {}
                LinePlace::Waits => {
                    envelope.applied_at_tick = None;
                    again_before_stop += usize::from(before_stop);
                    commands.again.push_back(envelope);
                    continue;
                }
                // Its share of the queue is full: the other places stay to the calls on the
                // other documents.
                LinePlace::Full => {
                    envelope.applied_at_tick = None;
                    registry.fail_and_finish(&mut envelope, crate::gate::undo_line_full(budget));
                    commands.out(registry, envelope, &mut woke);
                    continue;
                }
            }
        }
        if envelope.kind == CallKind::JobEnd {
            let ran = apply_job_end(
                registry,
                &mut envelope,
                decl,
                world,
                steps,
                tick,
                track,
                &mut commands.ids,
                report.reads_deadline.0,
            );
            report.slices += 1;
            if ran == Ran::Again {
                again_before_stop += usize::from(before_stop);
                commands.again.push_back(envelope);
                continue;
            }
            registry.job_applied(&envelope);
            report.applied += 1;
            record_call(registry, commands, &envelope, tick);
            commands.out(registry, envelope, &mut woke);
            continue;
        }
        if decl.scope == Scope::Global {
            match registry.global_queue.push(envelope) {
                Ok(()) => report.global += 1,
                Err(mut envelope) => {
                    envelope.fail(Registry::busy_at(budget));
                    envelope.release_prepared();
                    commands.out(registry, envelope, &mut woke);
                }
            }
            continue;
        }
        // A dry run is judged here, where the holder of the boundary lends its state: its plan
        // reads it (`ObserveCtx::owner_state`), as a call does; never at node 2, which has none.
        if envelope.dry_run {
            registry.plan_now(
                &mut envelope,
                decl,
                Some(&*world),
                owner_state.as_deref_mut(),
            );
            // Counted under the budget as a call: the first passes, the next ones wait in
            // `deferred` once it is spent.
            report.applied += 1;
            timed = budget_ns.is_some();
            commands.out(registry, envelope, &mut woke);
            continue;
        }
        let node1_read = envelope
            .command
            .is_some_and(|id| registry.node1_reads.contains(&Some(id)));
        if !node1_read && decl.effect() == Effect::Observe {
            // Left in the slot when the table is full, or when the world has none.
            let mut slot = Some(envelope);
            crate::context::with_resource::<BoundaryReads, _>(&*world, |reads| {
                if let Some(envelope) = slot.take()
                    && let Err(back) = reads.pending.push(envelope)
                {
                    slot = Some(back);
                }
            })
            .ok();
            match slot {
                None => {
                    report.reads += 1;
                    commands.reads_out = true;
                    if stop_waits {
                        commands.stop.read_ranged(before_stop);
                    }
                }
                Some(mut back) => {
                    back.fail(Registry::busy_at(budget));
                    commands.out(registry, back, &mut woke);
                }
            }
            continue;
        }
        // A change of players goes where the hook says: dated for the group, this world is
        // left as it is and the call answered `pending`, its end to come under its
        // invocation. Without a hook, one read of an `Option`.
        // Whether the hook was asked about this call.
        let mut asked_hook = false;
        if let Some(hook) = lend(&mut hook) {
            let route = match player_change(registry, &envelope) {
                Ok(Some(change)) => {
                    asked_hook = true;
                    hook.player_change(envelope.invocation, &change)
                }
                Ok(None) => Ok(ChangeRoute::Here),
                Err(error) => Err(error),
            };
            match route {
                // The time of the hook is not the call's, but it is the boundary's: the clock is
                // read again, and a budget the hook spent leaves the call to the next boundary,
                // unless it is the first, as any other.
                Ok(ChangeRoute::Here) if asked_hook && let Some(budget_ns) = budget_ns => {
                    let at = boundary_clock(registry);
                    if report.applied > 0
                        && at.saturating_sub(began(registry, &mut start)) >= budget_ns
                    {
                        report.deferred_by_budget =
                            commands.cut_by_budget(registry, envelope, before_stop);
                        break;
                    }
                    now = Some(at);
                }
                Ok(ChangeRoute::Here) => {}
                Ok(ChangeRoute::DatedForGroup(receipt)) => {
                    // Not counted in `applied`: nothing is applied to this world at this step.
                    let envelope =
                        commands.hold_for_its_change(registry, envelope, (receipt, track));
                    record_call(registry, commands, &envelope, tick);
                    commands.out(registry, envelope, &mut woke);
                    continue;
                }
                Err(error) => {
                    envelope.fail(error);
                    record_call(registry, commands, &envelope, tick);
                    commands.out(registry, envelope, &mut woke);
                    continue;
                }
            }
        }
        let call_began = budget_ns.map(|_| now.unwrap_or_else(|| boundary_clock(registry)));
        let ran = apply_one(
            registry,
            &mut envelope,
            decl,
            world,
            steps,
            tick,
            track,
            commands,
            owner_state.as_deref_mut(),
            call_began,
            report.reads_deadline.0,
        );
        if ran == Ran::Again {
            again_before_stop += usize::from(before_stop);
            commands.again.push_back(envelope);
            report.applied += 1;
            undo_sliced = true;
            continue;
        }
        if let (Some(budget_ns), Some(call_began)) = (budget_ns, call_began) {
            let call_ended = boundary_clock(registry);
            timed = true;
            if call_ended.saturating_sub(call_began) > budget_ns {
                registry
                    .counters
                    .slow_commands
                    .fetch_add(1, Ordering::Relaxed);
                envelope.warnings.push(codes::SLOW_AT_BOUNDARY);
            }
        }
        report.applied += 1;
        record_call(registry, commands, &envelope, tick);
        commands.out(registry, envelope, &mut woke);
    }
    // A budget spent with a slice of an undo, by whichever look at it: the calls left go first.
    commands.slices_after = undo_sliced && report.deferred_by_budget > 0;
    // The calls before the stop are handled, the global ones in the global queue; or those
    // left in the queue are held for want of room that persists: node S2 runs the stop after
    // the global calls it holds. Calls before it not over are still before it. The calls not
    // over all went behind those still at the head of `deferred`, which are none when one of
    // them was not before the stop: so the next boundary finds all of them at its head. Held,
    // the stop asks for no lot of its own: the budget asks for the calls it cut, a take for the
    // answers that fill the tables, the reads before it still with node 2 for the next lot of
    // the main track (`calls_carried`), whose node 2 plays them, and the due of the wait for a
    // blocking that persists.
    commands.stop.in_tables += again_before_stop;
    if stop_waits
        && commands
            .stop
            .may_release(registry, read_before_stop || took_before_stop)
    {
        registry.release_stop();
    }
    let answers_wait = !commands.waiting.is_empty();
    // The reads ranged by this boundary for node 2 and the calls not over, run again at the next,
    // hold places too: without them, a full table would be seen with room, and its calls would ask
    // a lot for nothing.
    let held_too = usize::try_from(report.reads)
        .unwrap_or(usize::MAX)
        .saturating_add(commands.again.len())
        .saturating_add(commands.held_for_changes())
        .saturating_add(commands.held_answers.holding());
    let table_full = answers_wait && !commands.has_room(in_flight.saturating_add(held_too));
    report.goes_on = registry.boundary_ended(
        inbound,
        crate::registry::BoundaryLeft {
            answers_wait,
            calls_carried: !commands.deferred.is_empty()
                || !commands.again.is_empty()
                || commands.stop.waits_for_reads(),
            read_stopped,
            table_full: (core::mem::replace(&mut commands.table_full, table_full) != table_full)
                .then_some(table_full),
        },
    );
    // A track with its own wake hands its global calls to node S2, which its thread does not
    // run: it wakes the service, through the mark of the global work, never lost (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1). A track without one: its thread runs node S2 itself.
    if report.global > 0 && inbound.own_waker.get().is_some() {
        registry.wake_service();
    }
    registry.wake_ends_waiting_room(inbound);
    // The gestures changed: published for `gesture.list`, read at once.
    if core::mem::take(&mut commands.gestures.changed) {
        inbound.gestures.publish(registry, &commands.gestures);
    }
    // The players change by `play.player.*`, by the game, or by a table replaced: the
    // revision of the table says it, read here; published only when it moved.
    crate::context::with_resource::<PlayerTable, _>(&*world, |table| {
        inbound.players.publish(table)
    })
    .ok();
    if woke {
        registry.wake();
    }
    report
}

/// Whether the line of a replay `envelope` (`Envelope::not_before`) waits for a later boundary
/// than this one, at `tick`, whose lot opens that step or not, the track standing paused there or
/// not. The turn that gives a line runs beside the boundary of the step before, which may read it:
/// applied there, a pause would stop the track a step early, and the line after it would wait for a
/// step that never comes. On a track that stands paused, a line recorded one step later plays too
/// (`ScriptRun::step_now_on`). A global line waits for the lot that opens its step: node S2 dates
/// what it changes past the steps that lot planned.
fn waits_for_its_step(
    envelope: &Envelope,
    decl: &CommandDecl,
    (tick, opens_step, paused): (TickIndex, bool, bool),
) -> bool {
    envelope.kind != CallKind::JobEnd
        && envelope.not_before.is_some_and(|step| {
            let reached = tick.0.saturating_add(u64::from(paused));
            step.0 > reached
                || (step == tick && !opens_step && !paused && decl.scope == Scope::Global)
        })
}

/// A read of the clock of the registry by node 1.
fn boundary_clock(registry: &Registry) -> u64 {
    #[cfg(test)]
    crate::probe::count(crate::probe::Probe::BoundaryClock);
    let now = registry.clock.now().0;
    #[cfg(test)]
    let now = now + test_clock_advance(registry);
    now
}

/// Whether the clock of `registry` passed `deadline`, the instant the budget of a boundary ends;
/// the clock is not read when there is none (`u64::MAX`).
pub(crate) fn past_deadline(registry: &Registry, deadline: u64) -> bool {
    deadline != u64::MAX && boundary_clock(registry) >= deadline
}

/// For the tests: what a read of the clock by a boundary adds, then the advance raised by
/// its step for the next read; nothing until a test sets the advance.
#[cfg(test)]
fn test_clock_advance(registry: &Registry) -> u64 {
    let advance = registry.boundary_clock_advance.load(Ordering::Relaxed);
    if advance > 0 {
        registry
            .boundary_clock_advance
            .store(advance + BOUNDARY_CLOCK_TEST_STEP_NS, Ordering::Relaxed);
    }
    advance
}

/// For the tests: the step the advance of the clock of a boundary takes at each read
/// (`Registry::boundary_clock_advance`), a second, far past the time a call of test takes.
#[cfg(test)]
pub(crate) const BOUNDARY_CLOCK_TEST_STEP_NS: u64 = 1_000_000_000;

/// The instant the boundary began: read at its first use, then kept.
fn began(registry: &Registry, start: &mut Option<u64>) -> u64 {
    *start.get_or_insert_with(|| boundary_clock(registry))
}

/// Lets go what a source that left took in the table of players, and tells it to the hook.
fn let_source_go(
    world: &mut dyn WorldAccess,
    tick: TickIndex,
    left: SourceLeft,
    hook: Option<&mut dyn BoundaryHook>,
) {
    crate::context::with_resource_mut::<PlayerTable, _>(world, |table| {
        table.source_left(left);
    })
    .ok();
    if let Some(hook) = hook {
        hook.source_left(&left, tick);
    }
}

/// Applies the game actions due at `tick`: joined from the table of dated actions, sorted
/// in place by `(date, player, source, seq)`, the numbers of a source that started again at 0
/// after its last ones, admitted by the table of players (known,
/// duplicate, quota), then run, the hook called around each. More of them than the places of a
/// step: the first in that order play, the others wait for the next step.
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of node 1, each borrowed apart"
)]
fn play_actions(
    registry: &Registry,
    world: &mut dyn WorldAccess,
    tick: TickIndex,
    budget: BoundaryBudget,
    limits: PlayLimits,
    commands: &mut TrackCommands,
    mut hook: Option<&mut dyn BoundaryHook>,
    report: &mut BoundaryReport,
    woke: &mut bool,
) {
    if commands.dated.is_empty() {
        return;
    }
    // The table is walked only when an action may be due (dated by an instant, or by a step
    // reached) or aims past the lead now allowed, refused at once.
    let lead = limits.max_lead_steps(budget.step_ns);
    let (earliest, latest) = commands.dated_steps;
    if commands.dated_by_instant == 0 && earliest > tick.0 && latest <= tick.0 + lead {
        return;
    }
    // What the table holds after the walk, noted as it goes.
    let mut steps = NO_DATED_STEP;
    let mut by_instant = 0;
    // Those due come first in the table, `due` of them.
    let (mut due, mut rank) = (0, 0);
    while rank < commands.dated.len() {
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::DatedVisit);
        let target = commands.dated[rank].stamp.map(|stamp| stamp.target);
        let is_due = target.is_some_and(|target| is_due(registry, &target, tick));
        let too_early = target
            .and_then(|target| target.as_tick())
            .is_some_and(|aimed| aimed.0 > tick.0 + lead);
        if too_early {
            let mut envelope = commands.dated.swap_remove(rank);
            envelope.fail(CommandError::new(
                codes::TOO_EARLY,
                t3dd_base::message!("the step aimed at is further than allowed ahead"),
            ));
            report.play_refused += 1;
            commands.out(registry, envelope, woke);
            continue;
        }
        if is_due {
            commands.dated.swap(rank, due);
            due += 1;
        } else {
            note_date(&mut steps, &mut by_instant, target);
        }
        rank += 1;
    }
    let taken = due.min(commands.actions_of_a_step());
    if due > taken {
        // Not a place for each: the last to play wait for the next step, so that none plays after
        // one its source sent later.
        let waiting = &mut commands.dated[..due];
        put_in_play_order(waiting, |envelope| play_order_key(envelope));
        for envelope in &mut waiting[taken..] {
            let target = envelope.stamp.map(|stamp| stamp.target);
            // Late by the want of a place alone, no fault of its source: it plays, whatever
            // `command.play.late_policy` says.
            if target.is_some_and(|target| !is_late(registry, &target, tick)) {
                envelope.late_by += 1;
            }
            note_date(&mut steps, &mut by_instant, target);
        }
    }
    commands.dated_steps = steps;
    commands.dated_by_instant = by_instant;
    if taken == 0 {
        return;
    }
    for rank in (0..taken).rev() {
        let envelope = commands.dated.swap_remove(rank);
        commands.order.push((play_order_key(&envelope), envelope));
    }
    if due > taken {
        // Sorted above, taken from the last.
        commands.order.reverse();
    } else {
        put_in_play_order(&mut commands.order, |(key, _)| *key);
    }
    // A step of the track: the quota of an action of a declared rate counts at its rate.
    let step_ns = budget.step_ns;
    let per_tick = limits.max_per_tick;
    let order = &mut commands.order;
    let admitted = crate::context::with_resource_mut::<PlayerTable, _>(&mut *world, |table| {
        for (_, envelope) in order.iter_mut() {
            let Some(stamp) = envelope.stamp else {
                continue;
            };
            let rate = envelope
                .command
                .and_then(|id| registry.decl(id))
                .map_or(0, |decl| decl.play_rate);
            let quota = play_quota(rate, step_ns, per_tick);
            let policy = if envelope.late_by > 0 {
                LatePolicy::ApplyNow
            } else {
                limits.late_policy
            };
            let late = is_late(registry, &stamp.target, tick).then_some(policy);
            match table.admit(&stamp, button_change(envelope), tick, quota, late) {
                Admission::Apply => {}
                Admission::Duplicate => {
                    envelope.status = Status::Unchanged;
                    envelope.warnings.push(codes::DUPLICATE);
                }
                refusal => envelope.fail(play_error(refusal)),
            }
        }
    });
    if admitted.is_err() {
        for (_, envelope) in order.iter_mut() {
            if envelope
                .stamp
                .is_some_and(|stamp| stamp.player != PlayerId::WORLD)
            {
                envelope.fail(play_error(Admission::UnknownPlayer));
            }
        }
    }
    let mut order = core::mem::take(&mut commands.order);
    for (_, mut envelope) in order.drain(..) {
        if envelope.status == Status::Pending {
            let refused = match lend(&mut hook) {
                None => {
                    run_play(registry, &mut envelope, world);
                    false
                }
                Some(hook) => run_play_hooked(registry, &mut envelope, world, hook),
            };
            if refused {
                report.play_refused += 1;
            } else if envelope.status != Status::Failed {
                report.play_applied += 1;
            }
        } else if envelope.status == Status::Failed {
            report.play_refused += 1;
        }
        envelope.applied_at_tick = Some(tick);
        if let Some(aimed) = envelope.stamp.and_then(|stamp| stamp.target.as_tick()) {
            envelope.late_by = tick.0.saturating_sub(aimed.0);
        }
        record_call(registry, commands, &envelope, tick);
        commands.out(registry, envelope, woke);
    }
    commands.order = order;
}

/// Applies the changes of players dated for a group whose step came, at `tick`, in the order
/// `(at, call)`, sorted in place without allocation: the same order in every world and on every
/// machine, whatever the order the deposits came in (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md, §5). Each passes by the one function of a change of players, as alone; its place is
/// given back, the hook of the world told what it did here, and the world that answers its call
/// ends that call. A change that came after its step applies at the first step opened, late.
/// Nothing when no change waits: one test of an empty table. The calls it ended.
#[cfg(feature = "paired-tracks")]
fn apply_dated_changes(
    registry: &Registry,
    world: &mut dyn WorldAccess,
    (track, tick): (TrackId, TickIndex),
    commands: &mut TrackCommands,
    inbound: &TrackInbound,
    mut hook: Option<&mut dyn BoundaryHook>,
    woke: &mut bool,
) -> u32 {
    let tables = &mut commands.dated_changes;
    if tables.changes.is_empty() {
        return 0;
    }
    if !tables.sorted {
        put_in_play_order(&mut tables.changes, |change| {
            ((change.at, change.call.source), change.call.seq)
        });
        tables.sorted = true;
    }
    let due = tables.changes.partition_point(|change| change.at <= tick);
    let mut ended = 0;
    for rank in 0..due {
        let dated = commands.dated_changes.changes[rank];
        let outcome = crate::context::with_resource_mut::<PlayerTable, _>(&mut *world, |table| {
            crate::play::change_players(table, dated.change)
        })
        .and_then(|outcome| outcome);
        inbound.dated_changes.give_place(commands.generation);
        if let Ok(outcome) = &outcome {
            crate::commands::emit_player_change(registry, (track, tick, dated.call), outcome);
        }
        if let Some(hook) = lend(&mut hook) {
            hook.player_changed(&dated, tick, &outcome);
        }
        // Last: the outcome moves into the end of the call, its error never copied.
        if dated.answered_by == track
            && commands.end_dated_call(registry, (&dated, tick), outcome, woke)
        {
            ended += 1;
        }
    }
    commands.dated_changes.changes.drain(..due);
    ended
}

/// What a call held for the end of its change of players dated for a group answers when the table
/// of its track is replaced or let go before the change applied there.
#[cfg(feature = "paired-tracks")]
fn held_change_cancelled() -> CommandError {
    CommandError::new(
        codes::CANCELLED,
        t3dd_base::message!(concat!(
            "the track was closed or replaced before the change of players of the call applied ",
            "in it"
        )),
    )
}

/// What a call whose handler held its answer answers when the table of its track is closed or
/// replaced before its holder gave it.
fn held_answer_cancelled() -> CommandError {
    CommandError::new(
        codes::CANCELLED,
        t3dd_base::message!("the track was closed or replaced before the answer it held was given"),
    )
}

/// A receipt of an answer held that names no call the table holds: given already, never
/// held, or of another track.
fn held_answer_unknown() -> CommandError {
    CommandError::new(
        codes::INTERNAL,
        t3dd_base::message!(
            "the receipt names no answer this track holds: given already, never held, or of another track"
        ),
    )
}

/// A change of players routed to a group without the receipt of its deposit for this call and
/// this track: its call fails, never waits without end.
fn route_without_its_receipt() -> CommandError {
    CommandError::new(
        codes::INTERNAL,
        t3dd_base::message!(concat!(
            "the hook routed a change of players to its group without the receipt of its ",
            "deposit for this call and this track"
        )),
    )
}

/// Whether a stored date is due at `tick`.
fn is_due(registry: &Registry, target: &StampTarget, tick: TickIndex) -> bool {
    match target.kind {
        DateKind::Tick => target.as_tick().is_some_and(|aimed| aimed <= tick),
        _ => {
            let Some(base) = registry.time_bases.get(usize::from(target.base.0)) else {
                return true;
            };
            match base.span_of_step(tick) {
                Some((_, end)) => crate::gate::instant(target) < end,
                None => false,
            }
        }
    }
}

/// Whether a stored date, due at `tick`, is before that step.
pub(crate) fn is_late(registry: &Registry, target: &StampTarget, tick: TickIndex) -> bool {
    match target.kind {
        DateKind::Tick => target.as_tick().is_some_and(|aimed| aimed < tick),
        _ => registry
            .time_bases
            .get(usize::from(target.base.0))
            .and_then(|base| base.span_of_step(tick))
            .is_some_and(|(start, _)| crate::gate::instant(target) < start),
    }
}

/// The refusal of a game action that finds the table of dated actions full, at a lot that
/// `opens_step` or not: without a step, as in a pause, the actions held wait for the next one, and
/// a call made again before it finds no place either.
fn dated_table_full(opens_step: bool) -> CommandError {
    let why = if opens_step {
        t3dd_base::message!("the table of dated actions of the track is full")
    } else {
        t3dd_base::message!(
            "the table of dated actions of the track is full, and the track opens no step now, as in a pause: its actions apply, and free their places, from its next step"
        )
    };
    CommandError::new(codes::TOO_MANY_PENDING, why).worth_retrying()
}

/// The error of a refusal of node 1.
pub(crate) fn play_error(admission: Admission) -> CommandError {
    match admission {
        Admission::UnknownPlayer => CommandError::new(
            codes::UNKNOWN_PLAYER,
            t3dd_base::message!("the player is unknown or removed in this world"; hint_command = "play.player.list"),
        ),
        Admission::RateLimited => CommandError::new(
            codes::RATE_LIMITED,
            t3dd_base::message!("the quota of the player for this step is spent"),
        )
        .worth_retrying(),
        Admission::TooManySources => CommandError::new(
            codes::TOO_MANY_SOURCES,
            t3dd_base::message!("more living sources for this player than its windows"),
        ),
        Admission::TooManyHeld => CommandError::new(
            codes::TOO_MANY_HELD,
            t3dd_base::message!("the player holds as many buttons as command.play.held_per_player allows: release one, then press again"),
        )
        .worth_retrying(),
        Admission::TooLate => CommandError::new(
            codes::TOO_LATE,
            t3dd_base::message!("the step aimed at is past, and command.play.late_policy refuses a late action"),
        ),
        Admission::Apply | Admission::Duplicate => crate::gate::internal(),
    }
}

/// Runs a game action.
fn run_play(registry: &Registry, envelope: &mut Envelope, world: &mut dyn WorldAccess) {
    let Some((decl, (args, mut result))) = call_to_run(registry, envelope) else {
        return;
    };
    let Some(stamp) = envelope.stamp else {
        envelope.fail(crate::gate::internal());
        return;
    };
    let outcome = match decl.entry {
        Entry::Play(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut PlayCtx {
                world,
                stamp: &stamp,
            },
        ),
        _ => Err(crate::gate::internal()),
    };
    envelope.args = Some(args);
    envelope.result = Some(result);
    finish(envelope, outcome);
}

/// The hook of the boundary, lent for one call.
fn lend<'a>(hook: &'a mut Option<&mut dyn BoundaryHook>) -> Option<&'a mut dyn BoundaryHook> {
    match hook {
        Some(hook) => Some(&mut **hook),
        None => None,
    }
}

/// Runs a game action between the two calls of the hook of the boundary. Whether the hook
/// refused it: its call failed with the hook's error, applied nowhere.
fn run_play_hooked(
    registry: &Registry,
    envelope: &mut Envelope,
    world: &mut dyn WorldAccess,
    hook: &mut dyn BoundaryHook,
) -> bool {
    let (Some(stamp), Some(command)) = (envelope.stamp, envelope.command) else {
        envelope.fail(crate::gate::internal());
        return false;
    };
    if let Err(error) = hook.before_input(&stamp, command) {
        envelope.fail(error);
        return true;
    }
    run_play(registry, envelope, world);
    if envelope.status != Status::Failed
        && let Some(args) = envelope.args.as_deref()
    {
        hook.after_input(&stamp, command, &AppliedArgs { command, args });
    }
    false
}

/// The arguments of an applied game action, as the hook receives them: borrowed from its
/// envelope, nothing copied.
struct AppliedArgs<'a> {
    command: CommandId,
    args: &'a dyn Reflect,
}

impl PlayArgs for AppliedArgs<'_> {
    fn command(&self) -> CommandId {
        self.command
    }

    fn as_any(&self) -> &dyn core::any::Any {
        self.args
    }

    fn as_reflect(&self) -> &dyn Reflect {
        self.args
    }
}

/// Whether a call applied at a boundary is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ran {
    /// Over: its envelope goes out.
    Over,
    /// Not over: it runs again first at the next boundary.
    Again,
}

/// Applies the end of a job on the world of its track: an internal continuation, one slice
/// per boundary while it answers `Continue`, all under the scope of its call (one step).
/// `deadline`, the instant the budget of the boundary ends.
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of node 1, each borrowed apart"
)]
fn apply_job_end(
    registry: &Registry,
    envelope: &mut Envelope,
    decl: &'static CommandDecl,
    world: &mut dyn WorldAccess,
    steps: &mut dyn StepSink,
    tick: TickIndex,
    track: TrackId,
    ids: &mut IdSource,
    deadline: u64,
) -> Ran {
    let Some((args, mut result)) = envelope.take_call_parts() else {
        return Ran::Over;
    };
    let Some(apply) = decl.apply else {
        envelope.fail(crate::gate::internal());
        return Ran::Over;
    };
    let mut warnings = core::mem::take(&mut envelope.warnings);
    let scope = StepScope {
        invocation: envelope.invocation,
        group: envelope.group,
        label: decl.name,
        author: envelope.author,
    };
    let mut ctx = EditCtx {
        site: CallSite {
            dry_run: envelope.dry_run,
            prepared: envelope.prepared.as_deref_mut(),
            deadline,
            ..CallSite::plain(
                registry,
                track,
                tick,
                &mut warnings,
                envelope.invocation,
                envelope.grants,
            )
        },
        world,
        steps,
        ids,
        scope,
        gesture: None,
        undo: None,
        again: false,
    };
    let outcome = apply(args.as_ref(), result.as_mut(), &mut ctx);
    // The step a slice recorded is said whatever comes after: a later slice, an error, the
    // failure of the job; a call applied over several boundaries keeps it the same way.
    if ctx.undo.is_some() {
        envelope.undo = ctx.undo;
    }
    envelope.warnings = warnings;
    envelope.args = Some(args);
    envelope.result = Some(result);
    // The end of a prepared command whose job failed or was cancelled gave back what its
    // preparation took: the envelope keeps the failure of the job, the end's own said too.
    let job_failed = envelope
        .prepared
        .as_ref()
        .is_some_and(|prepared| prepared.outcome != crate::jobs::JobState::Finished);
    let ran = match outcome {
        Ok(crate::decl::JobStep::Continue) => return Ran::Again,
        Ok(crate::decl::JobStep::Done) if job_failed => Ran::Over,
        Ok(crate::decl::JobStep::Done) => {
            finish(envelope, Ok(crate::decl::Applied::Done));
            Ran::Over
        }
        Err(error) if job_failed => {
            envelope.warnings.push(error.code());
            Ran::Over
        }
        Err(error) => {
            finish(envelope, Err(error));
            Ran::Over
        }
    };
    envelope.settle_dry_run();
    ran
}

/// Applies one call of a surface on the world of its track; `began`, the instant node 1
/// read as it began the call, when it timed it; `deadline`, the one the budget ends at. The
/// handler is lent what the holder of the boundary lends (`owner_state`) and the table of the
/// answers held of the track: a call whose handler held its answer, and answered, is handed over
/// to its place (`hold_its_answer`).
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of node 1, each borrowed apart"
)]
fn apply_one(
    registry: &Registry,
    envelope: &mut Envelope,
    decl: &'static CommandDecl,
    world: &mut dyn WorldAccess,
    steps: &mut dyn StepSink,
    tick: TickIndex,
    track: TrackId,
    commands: &mut TrackCommands,
    owner_state: Option<&mut (dyn core::any::Any + Send)>,
    began: Option<u64>,
    deadline: u64,
) -> Ran {
    let Some((args, mut result)) = envelope.take_call_parts() else {
        return Ran::Over;
    };
    let mut warnings = core::mem::take(&mut envelope.warnings);
    let mut undo = None;
    let mut again = false;
    // The receipt the handler takes, if it holds its answer.
    let mut asked = None;
    let edit_group = match decl.entry {
        Entry::Edit(_) => Some(gesture_group(
            registry,
            envelope,
            decl,
            args.as_ref(),
            commands,
            tick,
            began,
        )),
        _ => None,
    };
    let outcome = {
        let is_edit = edit_group.is_some();
        let is_read = matches!(decl.entry, Entry::Observe(_));
        let mut steps: Option<&mut dyn StepSink> = Some(&mut *steps);
        let site = CallSite {
            gestures: if is_edit {
                None
            } else {
                Some(&mut commands.gestures)
            },
            steps: if is_read { steps.take() } else { None },
            owner_state,
            hold: Some(crate::context::HoldLend {
                table: &mut commands.held_answers,
                place: &mut envelope.held_place,
                asked: &mut asked,
                ordered_by: &mut commands.ordered_by,
            }),
            deadline,
            ..CallSite::plain(
                registry,
                track,
                tick,
                &mut warnings,
                envelope.invocation,
                envelope.grants,
            )
        };
        match decl.entry {
            Entry::Control(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ControlCtx {
                    site,
                    world: Some(world),
                },
            ),
            Entry::Edit(handler) => match (edit_group, steps.take()) {
                (Some(Ok((group, gesture))), Some(steps)) => {
                    let mut ctx = EditCtx {
                        site,
                        world,
                        steps,
                        ids: &mut commands.ids,
                        scope: StepScope {
                            invocation: envelope.invocation,
                            group,
                            label: decl.name,
                            author: envelope.author,
                        },
                        gesture,
                        undo: None,
                        again: false,
                    };
                    let outcome = handler(args.as_ref(), result.as_mut(), &mut ctx);
                    undo = ctx.undo;
                    again = ctx.again;
                    outcome
                }
                (Some(Err(error)), _) => Err(error),
                _ => Err(crate::gate::internal()),
            },
            Entry::Destroy(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut DestroyCtx {
                    site,
                    world: Some(world),
                },
            ),
            Entry::External(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ExternalCtx {
                    site,
                    world: Some(world),
                },
            ),
            Entry::Observe(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ObserveCtx {
                    site,
                    world: Some(&*world),
                },
            ),
            Entry::Play(_) | Entry::Persist(_) | Entry::Background { .. } => {
                Err(crate::gate::internal())
            }
        }
    };
    envelope.warnings = warnings;
    // The step a run recorded is said, whatever a later run of the same call does.
    if undo.is_some() {
        envelope.undo = undo;
    }
    envelope.args = Some(args);
    // A call run again keeps the place its handler took: its next run finds it.
    if again && outcome.is_ok() {
        envelope.result = Some(result);
        return Ran::Again;
    }
    if is_files_in_job(&outcome) {
        commands.release_place(envelope);
        // Its job, known, goes with its `pending`, spawned once that is out (`Envelope::launch`).
        envelope.launch = registry.ready_continued(envelope, decl).map(Box::new);
        return Ran::Over;
    }
    envelope.result = Some(result);
    match (asked, outcome) {
        (Some(held), Ok(_)) => commands.hold_its_answer(registry, envelope, held),
        // Over without holding its answer: the place its handler took, at this run or a run
        // before, is given back as the envelope goes out (`TrackCommands::out`).
        (_, outcome) => finish(envelope, outcome),
    }
    Ran::Over
}

/// Whether a handler stopped because it reached files on a thread of a frame.
pub(crate) fn is_files_in_job(outcome: &crate::decl::HandlerResult) -> bool {
    outcome
        .as_ref()
        .is_err_and(|error| error.code() == codes::FILES_IN_JOB)
}

/// The document a call names in its argument `document`, when it names one.
fn named_document(decl: &'static CommandDecl, args: &dyn Reflect) -> Option<DocumentId> {
    let field = args.field(decl.args.field_rank("document")?)?;
    let text = t3dd_reflect::value_as::<String>(field)?;
    DocumentId::parse(text).ok()
}

/// The phase of a call of a command of gesture, its rank among `grammar::GESTURE_PHASES`; `None`
/// for any other command.
fn gesture_phase(decl: &'static CommandDecl, args: &dyn Reflect) -> Option<usize> {
    decl.gesture.map(|_| {
        decl.args
            .field_rank(grammar::GESTURE_PHASE_FIELD)
            .and_then(|rank| args.field(rank))
            .and_then(Reflect::variant_rank)
            .unwrap_or(grammar::GESTURE_UPDATE)
    })
}

/// The group of the step of an `edit` call: a command of gesture opens, feeds and closes
/// its gesture by its argument `phase` (`begin`, `update`, `end`). A gesture it opens is
/// opened at `began`, the instant the call began, or at a read of the clock when node 1 did
/// not time the call.
fn gesture_group(
    registry: &Registry,
    envelope: &Envelope,
    decl: &'static CommandDecl,
    args: &dyn Reflect,
    commands: &mut TrackCommands,
    tick: TickIndex,
    began: Option<u64>,
) -> Result<(StepGroup, Option<(DocumentId, GestureId)>), CommandError> {
    let source = envelope.invocation.source;
    let phase = gesture_phase(decl, args);
    // The gesture the call names, or the one its source opened by `gesture.open` on the
    // document the call edits (or on every document): the edit joins it, one step. The
    // document is read only when an explicit gesture is held on one.
    let document = if commands
        .gestures
        .open
        .iter()
        .any(|gesture| gesture.explicit && gesture.document.is_some())
    {
        named_document(decl, args)
    } else {
        None
    };
    let joined = commands
        .gestures
        .open
        .iter()
        .find(|gesture| {
            gesture.source == source
                && (Some(gesture.id) == group_gesture(envelope.group)
                    || (gesture.explicit
                        && (gesture.document.is_none() || gesture.document == document)))
        })
        .map(|gesture| (gesture.id, gesture.document));
    if let Some((id, on)) = joined {
        // The gesture of its own the call ends closes, and says it, whether the call joined
        // it by its group or joined another.
        if phase == Some(grammar::GESTURE_END)
            && let Some(implicit) = commands.gestures.of(source, decl.name).map(|open| open.id)
        {
            close_gesture(registry, commands, implicit, envelope, tick);
        }
        return Ok((StepGroup::Gesture(id), on.map(|document| (document, id))));
    }
    let Some(phase) = phase else {
        return Ok((envelope.group, None));
    };
    // Every phase joins the open gesture of the source, or opens one.
    let id = match commands.gestures.of(source, decl.name) {
        Some(open) => open.id,
        None => commands
            .gestures
            .open(
                None,
                source,
                Cow::Borrowed(decl.name),
                (
                    began.unwrap_or_else(|| boundary_clock(registry)),
                    LiveSettings::get(&registry.live.gesture_max_open),
                ),
                false,
                &registry.counters.groups,
            )
            .ok_or_else(|| {
                CommandError::new(
                    codes::LIMIT_EXCEEDED,
                    t3dd_base::message!("too many gestures are open on this track"; hint_command = "gesture.list"),
                )
            })?,
    };
    if phase == grammar::GESTURE_END {
        close_gesture(registry, commands, id, envelope, tick);
    }
    Ok((StepGroup::Gesture(id), None))
}

/// Closes a gesture by the `end` of its command: `gesture.closed`, reason closed.
fn close_gesture(
    registry: &Registry,
    commands: &mut TrackCommands,
    id: GestureId,
    envelope: &Envelope,
    tick: TickIndex,
) {
    if commands.gestures.close(id) {
        registry.emit_core(
            CoreTopic::GestureClosed,
            envelope.track,
            tick,
            envelope.invocation,
            [id.0, GESTURE_CLOSED, 0],
        );
    }
}

/// The gesture of a group, when it is one.
fn group_gesture(group: StepGroup) -> Option<GestureId> {
    match group {
        StepGroup::Gesture(id) => Some(id),
        _ => None,
    }
}

/// Fixed (format): the reason of `gesture.closed` (its second word) for a gesture closed by a
/// call, a value of the event its subscribers read.
pub(crate) const GESTURE_CLOSED: u64 = 0;
/// Fixed (format): the reason of `gesture.closed` for a gesture past
/// `gesture.max_duration_ms`, a value of the event its subscribers read.
pub(crate) const GESTURE_EXPIRED: u64 = 1;

/// Fixed (format): the phase of `command.applied` (its fourth word) for a call applied at the
/// boundary of a track, a value of the event its subscribers read. The rank (third word)
/// counts within its phase and step.
pub(crate) const APPLIED_AT_BOUNDARY: u64 = 0;
/// Fixed (format): the phase of `command.applied` for a call applied at node S2 of the
/// service lot, a value of the event its subscribers read.
pub(crate) const APPLIED_AT_SERVICE: u64 = 1;

/// Writes the fixed record of an applied call in the ring of its track.
fn record_call(
    registry: &Registry,
    commands: &mut TrackCommands,
    envelope: &Envelope,
    tick: TickIndex,
) {
    let rank = commands.take_rank();
    // Without a record (`session.calls_capacity` 0), nothing written.
    if let Some(record) = commands.record.as_mut() {
        record.push(CallRecordEntry::of(
            registry,
            envelope,
            (tick, rank, commands.pass_seen),
        ));
    }
    // `command.applied`, on explicit subscription: one atomic read when nobody listens.
    registry.emit_core(
        crate::events::CoreTopic::Applied,
        envelope.track,
        tick,
        envelope.invocation,
        [
            envelope.command.map_or(u64::MAX, |id| u64::from(id.0)),
            envelope.status as u64,
            u64::from(rank),
            APPLIED_AT_BOUNDARY,
        ],
    );
}

/// The number of reads ranged for node 2: zero, the node finishes in place without a task.
pub fn boundary_read_count(world: &dyn WorldRead) -> u32 {
    crate::context::with_resource::<BoundaryReads, _>(world, BoundaryReads::pending_len)
        .unwrap_or(0)
}

/// The work of node 2: plays up to `range.len()` reads, each seeing the state after the
/// writes of node 1; a read not begun at `deadline` waits for the next step, except the first
/// of the range that starts the table (`range.start` 0), begun whatever the deadline, as node
/// 1 applies its first call whatever its budget: writes that spend the whole budget, lot after
/// lot, never starve the reads, and the step overruns its budget by one read at most.
pub fn play_boundary_reads(
    registry: &Registry,
    world: &dyn WorldRead,
    range: Range<u32>,
    deadline: Nanos,
) -> ReadReport {
    let mut report = ReadReport::default();
    let wanted = range.end.saturating_sub(range.start);
    // An answer went to the outbound queue, or to the table that waits for it: the endpoint is
    // woken; the answers of local sources wake their sources.
    let mut common = false;
    crate::context::with_resource::<BoundaryReads, _>(world, |reads| {
        // The first read of the lot begins whatever the deadline: the clock is read after it.
        let first = u32::from(range.start == 0);
        for begun in 0..wanted {
            if begun >= first && registry.clock.now() >= deadline {
                // The reads not begun stay in the table, in their order, for the next step.
                let pending = t3dd_base::noise::saturated_u32(reads.pending.len());
                report.left = pending.min(wanted - begun);
                break;
            }
            let Some(mut envelope) = reads.pending.pop() else {
                break;
            };
            play_read(registry, &mut envelope, world);
            report.played += 1;
            let Err(envelope) = registry.send_local(envelope) else {
                continue;
            };
            common = true;
            // Behind the reads finished that wait, never ahead of them.
            let out = if reads.finished.is_empty() {
                registry.push_out(envelope)
            } else {
                Err(envelope)
            };
            if let Err(envelope) = out
                && let Err(envelope) = reads.finished.push(envelope)
            {
                drop(envelope);
            }
        }
        report.goes_on = registry.reads_ended(
            reads.track,
            report.left > 0,
            report.played > 0 && !reads.finished.is_empty(),
        );
    })
    .ok();
    if common {
        registry.wake();
    }
    report
}

/// Plays one read. A read gone on as a job carries its job, known, spawned once its `pending`
/// is out (`Envelope::launch`).
fn play_read(registry: &Registry, envelope: &mut Envelope, world: &dyn WorldRead) {
    let Some((decl, (args, mut result))) = call_to_run(registry, envelope) else {
        return;
    };
    let mut warnings = Warnings::default();
    let outcome = match decl.entry {
        Entry::Observe(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut ObserveCtx {
                site: CallSite::plain(
                    registry,
                    envelope.track,
                    envelope.applied_at_tick.unwrap_or(TickIndex(0)),
                    &mut warnings,
                    envelope.invocation,
                    envelope.grants,
                ),
                world: Some(world),
            },
        ),
        _ => Err(crate::gate::internal()),
    };
    close_ran(registry, envelope, decl, warnings, (args, result), outcome);
}

/// The declaration of the call of `envelope` and the parts its handler runs with
/// (`Envelope::take_call_parts`). Its command unknown, or a part missing, the call is failed
/// `internal`.
fn call_to_run(
    registry: &Registry,
    envelope: &mut Envelope,
) -> Option<(&'static CommandDecl, crate::envelope::CallParts)> {
    let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
        envelope.fail(crate::gate::internal());
        return None;
    };
    Some((decl, envelope.take_call_parts()?))
}

/// Closes a call its handler ran at node 2 or at node S2: its warnings and its
/// arguments given back, then, gone on as a job, its job readied, carried by its `pending` and
/// spawned once that is out (`Envelope::launch`), so the end of the job never passes it;
/// otherwise its result given back and its outcome said.
fn close_ran(
    registry: &Registry,
    envelope: &mut Envelope,
    decl: &'static CommandDecl,
    warnings: Warnings,
    (args, result): crate::envelope::CallParts,
    outcome: crate::decl::HandlerResult,
) {
    envelope.warnings = warnings;
    envelope.args = Some(args);
    if is_files_in_job(&outcome) {
        envelope.launch = registry.ready_continued(envelope, decl).map(Box::new);
        return;
    }
    envelope.result = Some(result);
    finish(envelope, outcome);
}

impl Registry {
    /// The bounds of one history, as the settings say now.
    pub(crate) fn history_bounds(&self) -> crate::history::HistoryBounds {
        crate::history::HistoryBounds {
            max_steps: LiveSettings::get(&self.live.history_max_steps),
            max_slices: LiveSettings::get(&self.live.history_max_slices),
            max_bytes: self.live.history_max_bytes.load(Ordering::Relaxed),
        }
    }

    /// The work of node S5 for the histories of `track`: publishes their bytes and, when
    /// every history of the process passes `history.max_total_bytes`, brings those of the
    /// track under their share of it (the bound in proportion of what the track holds),
    /// `history.trimmed` emitted for each document. The documents trimmed.
    pub fn hold_history_share(
        &self,
        track: TrackId,
        tick: TickIndex,
        steps: &mut dyn StepSink,
    ) -> u32 {
        let (Some((inbound, state)), Some(store)) = (self.track_open(track), steps.store()) else {
            return 0;
        };
        let own = store.total_bytes();
        publish_history_bytes(inbound, state, own);
        let total: u64 = self
            .tracks
            .iter()
            .map(|other| other.history_bytes.load(Ordering::Acquire))
            .fold(0, u64::saturating_add);
        let max = self.live.history_max_total_bytes.load(Ordering::Relaxed);
        if total <= max || own == 0 {
            return 0;
        }
        let share = u64::try_from(u128::from(max) * u128::from(own) / u128::from(total))
            .unwrap_or(u64::MAX);
        let mut trimmed = Vec::new();
        store.trim_to(share, &mut trimmed);
        publish_history_bytes(inbound, state, store.total_bytes());
        for recorded in &trimmed {
            self.history_trimmed(track, tick, crate::ids::InvocationId::NONE, recorded);
        }
        t3dd_base::noise::saturated_u32(trimmed.len())
    }
}

/// Publishes `bytes`, those of the histories of the track of `inbound`, its table found open in
/// `state`: what the total of the process counts. A table closed meanwhile has none, and the
/// closing that set them to zero is never overwritten (`close_state`). The bytes unchanged, one
/// read. Why it holds: this write then a read of the state, the exchange of a closing then its
/// zero, each pair split by a sequentially consistent fence: this read sees the closing, and
/// takes its bytes back, or the zero of the closing comes after this write.
fn publish_history_bytes(inbound: &TrackInbound, state: u64, bytes: u64) {
    if inbound.history_bytes.load(Ordering::Relaxed) == bytes {
        return;
    }
    #[cfg(test)]
    test_pause(&BEFORE_HISTORY_BYTES);
    inbound.history_bytes.store(bytes, Ordering::Release);
    fence(Ordering::SeqCst);
    if inbound.state.load(Ordering::Relaxed) != state {
        // Opened again since, its own bytes may be there already: only these go.
        let _other =
            inbound
                .history_bytes
                .compare_exchange(bytes, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}

/// What node S2 of the service lot receives: what it lends, the history, the step.
pub struct GlobalInput<'w> {
    /// The modules and worlds the service lot lends, presented as resources.
    pub lent: &'w mut dyn WorldAccess,
    /// The history.
    pub steps: &'w mut dyn StepSink,
    /// The last step the main track played before this lot, whose boundary accepted the
    /// newest of them: never the next one.
    pub tick: TickIndex,
    /// The envelopes left waiting by a full outbound queue.
    pub waiting: &'w mut VecDeque<Box<Envelope>>,
    /// The source of identities of the service lot: what the end of a global job creates.
    pub ids: &'w mut IdSource,
    /// The ring of the record of the global commands (`Registry::open_global_record`): one
    /// entry per call applied, its rank counted in the pass; none at
    /// `session.calls_capacity` 0, which records nothing.
    pub record: Option<&'w mut SequencedRing<CallRecordEntry>>,
    /// The instant the budget of the lot ends, on the registry's clock (`Registry::clock`);
    /// `None`: no limit. The first element of a pass always begins, the budget spent or not,
    /// so that each pass moves on, without a read of the clock; each of the others reads it
    /// once before it begins. What is not begun by the end stays for the next pass, in its
    /// order, nothing lost.
    pub budget: Option<Nanos>,
}

/// What node S2 holds of its own from one pass to the next: the table of the envelopes a
/// full outbound queue leaves waiting, reserved when it opens, and its source of
/// identities, taken from the source of the session as a track takes its own. Opened once
/// (`Registry::open_global`), lent to each pass (`GlobalCommands::input`).
pub struct GlobalCommands {
    waiting: VecDeque<Box<Envelope>>,
    ids: IdSource,
    lent_tracks_most: usize,
}

impl Registry {
    /// Opens what node S2 holds of its own: its waiting table, reserved now for as many
    /// envelopes as the global queue holds calls (`command.inbound_capacity`, as the queue
    /// was made at the freeze), and the place of the answer of the stop of the host
    /// (`STOP_PLACES`), which no other envelope takes; and its range of the source of
    /// identities of the session. `None` when the session has no range left.
    pub fn open_global(&self) -> Option<GlobalCommands> {
        let ids = self.track_ids()?;
        Some(GlobalCommands {
            waiting: VecDeque::with_capacity(self.global_waiting_reserve()),
            ids,
            lent_tracks_most: self
                .global_queue
                .capacity()
                .saturating_mul(crate::decl::LENT_TRACKS_MOST),
        })
    }
}

impl GlobalCommands {
    /// The most tracks the calls that wait for worlds ask for: `LENT_TRACKS_MOST` for each of as
    /// many calls as the global queue holds (`command.inbound_capacity`). What a host that lends
    /// worlds reserves its list of tracks asked for with.
    pub fn lent_tracks_most(&self) -> usize {
        self.lent_tracks_most
    }

    /// What one pass of node S2 receives: what the lot lends, the history, the step, the
    /// record and the budget given; the waiting table and the identities, its own.
    pub fn input<'w>(
        &'w mut self,
        lent: &'w mut dyn WorldAccess,
        steps: &'w mut dyn StepSink,
        tick: TickIndex,
        record: Option<&'w mut SequencedRing<CallRecordEntry>>,
        budget: Option<Nanos>,
    ) -> GlobalInput<'w> {
        GlobalInput {
            lent,
            steps,
            tick,
            waiting: &mut self.waiting,
            ids: &mut self.ids,
            record,
            budget,
        }
    }

    /// The number of envelopes waiting for a place in the outbound queue: what the tests of
    /// the crate read.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// The work of node S2: the global commands accepted at the boundary of the main track,
/// run on a worker of the service lot, never in a boundary nor on the conductor, in the
/// order of the main track whatever their class: the reads see what the lot lends, after
/// every command before them; a dry run is planned here, on the same state, in its rank.
/// Each call applied is written once to the global record. The first element of a pass
/// always begins; past the end of its budget, what is not begun stays, in its order, for the
/// next pass. A preparation due always comes before a newer prepared command.
pub fn apply_global_writes(registry: &Registry, input: GlobalInput<'_>) -> BoundaryReport {
    let GlobalInput {
        lent,
        steps,
        tick,
        waiting,
        ids,
        record,
        budget,
    } = input;
    // For the tests: a call between the wake that brought this lot and the head of the pass.
    #[cfg(test)]
    test_pause(&BEFORE_GLOBAL_PASS);
    // The wake asked for the global work is spent, before any of its sources is read; then room
    // made for what waited for it is taken: this pass serves it.
    registry.global_pass_begins();
    // The stop of the host held when the main track is closed, released here, once the mark of
    // the global work is down: a gate that deposits it after this read finds the mark down and
    // wakes the service again (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    registry.release_stop_without_main_track();
    // The waits of an end gone without the registry at hand: their modules told first.
    registry.end_owed_endings();
    // The jobs whose operation of storage ended go on: a service of the lot, never a frame.
    registry.service_storage();
    // The answers and the progress of the providers outside the host: one atomic read when
    // none came (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    #[cfg(feature = "federation")]
    registry.service_providers();
    // `confirmation.max_pending` changed: the table takes its size here, off the frame;
    // unchanged, one atomic read, no lock.
    let wanted = LiveSettings::get(&registry.live.confirmation_max_pending);
    if registry.confirmations.needs_size(wanted) {
        let mut dropped = Vec::new();
        registry.confirmations.resize(wanted, &mut dropped);
        registry.tell_expired(dropped);
    }
    let passed_on = flush_waiting(registry, waiting);
    let mut pass = ServicePass::start(
        registry,
        GlobalInput {
            lent,
            steps,
            tick,
            waiting,
            ids,
            record,
            budget,
        },
        passed_on > 0,
    );
    pass.report.passed_on = passed_on;
    // A retry the last deadline cut goes on first: it takes the first element of the pass.
    pass.retry_due_ones();
    registry.take_ends_from_workers();
    // The ends applied in several slices go on first, each once per pass.
    let mut left = registry.poses.len();
    while left > 0 {
        if !pass.may_begin() {
            pass.leave(LEFT_POSES, left);
            break;
        }
        left -= 1;
        let Some(mut envelope) = registry.poses.pop() else {
            break;
        };
        pass.forget_mark(LEFT_POSES, &mut envelope);
        match envelope.command.and_then(|id| registry.decl(id)) {
            Some(decl) => pass.end_applied(envelope, decl),
            None => pass.lost(envelope),
        }
    }
    // The starts held for room, before any newer call.
    pass.restart_held();
    // The calls that wait for the worlds of tracks, older than those of the queue.
    pass.serve_lends();
    // Each envelope of the queue is taken once per pass, while the budget lasts: the others
    // stay at its head, in their order; its head first, a newer prepared command held back by
    // a cut retry or for want of a place for its answer.
    // Its head is filled only by this pass, just before it stops: looked at once, taken at
    // the first turn when it holds one.
    let mut front_held = !registry.global_front.is_empty();
    let mut left = usize::from(front_held) + registry.global_queue.len();
    while left > 0 {
        if !pass.may_begin() {
            pass.global_held_by_room = pass.refused_by_room;
            pass.leave(LEFT_GLOBAL, left);
            break;
        }
        left -= 1;
        let from_front = if core::mem::take(&mut front_held) {
            #[cfg(test)]
            crate::probe::count(crate::probe::Probe::GlobalFrontPop);
            registry.global_front.pop()
        } else {
            None
        };
        let Some(envelope) = from_front.or_else(|| registry.global_queue.pop()) else {
            break;
        };
        pass.global_taken += 1;
        #[cfg(test)]
        test_pause(&IN_GLOBAL_PASS);
        let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
            pass.lost(envelope);
            continue;
        };
        if envelope.kind == CallKind::JobEnd {
            pass.end_applied(envelope, decl);
            continue;
        }
        // A call that needs the worlds of tracks the lot does not lend yet asks for them and
        // waits apart, behind the ones that wait already: never applied nor refused for that,
        // and the calls behind it that need none of its worlds go on.
        let envelope = if decl.lends_tracks.is_empty() {
            envelope
        } else {
            match pass.lending_of(&envelope) {
                Lending::Ready => {
                    pass.report.lends += 1;
                    envelope
                }
                Lending::Waits(tracks) => {
                    pass.wait_for_worlds(envelope, &tracks);
                    continue;
                }
                Lending::Refused(error) => {
                    pass.refuse_lend(envelope, error);
                    continue;
                }
            }
        };
        if decl.prepare.is_some() {
            // What an end applied gave back goes first to the commands that waited for it,
            // oldest first, before a newer one; so do the starts held for room.
            pass.restart_held();
            // The retry cut (by the deadline or for want of a place), or the starts and the
            // retries just played left no place for its answer: the newer one waits at the
            // head, after them.
            if pass.retry_due_ones() || !pass.has_room() {
                pass.global_held_by_room = pass.refused_by_room;
                pass.global_taken -= 1;
                pass.leave(LEFT_GLOBAL, left + 1);
                pass.hold_at_head(envelope);
                break;
            }
            pass.prepare(envelope, decl);
        } else {
            pass.run(envelope, decl);
        }
    }
    // The stop of the host in its place, after the calls before it in the pass, whatever the
    // budget and the room of the others: its answer has its place reserved.
    pass.run_the_stop();
    pass.restart_held();
    pass.retry_due_ones();
    pass.count_left();
    // A retry the deadline cut goes on at the next pass, from where it stopped.
    registry
        .retry_carried
        .store(pass.retry_due, Ordering::Release);
    registry.retry_left.store(
        if pass.retry_due { pass.retry_left } else { 0 },
        Ordering::Release,
    );
    let ServicePass {
        report,
        woke,
        waiting,
        ..
    } = pass;
    if woke {
        registry.wake();
    }
    wait_for_room(registry, waiting.len());
    // What the next pass goes on with asks for it now: what the budget cut, and the ends whose
    // next slice is due (an end applied in several slices goes on once per pass) while the
    // waiting table has a place for their answers; a full table waits for a take of the
    // outbound queue, which wakes the service (`wait_for_room`, `outbound_room_made`).
    let table_has_room = waiting.len() < registry.global_queue.capacity();
    registry.service_pass_ended(
        report.deferred_by_budget > 0 || (table_has_room && !registry.poses.is_empty()),
    );
    report
}

/// The end of a pass of node S2, its waiting table holding `waiting` envelopes: says how many
/// (`Registry::global_waiting`, what tells `global_work` whether a pass could begin anything),
/// and whether something it left waits for room in the outbound queue (a start held, an
/// envelope of its waiting table), so that the entry point, taking an envelope, makes node S2
/// run again; room made already meanwhile, it is said at once. Nothing waiting, room made means
/// nothing more: it falls.
pub(crate) fn wait_for_room(registry: &Registry, waiting: usize) {
    registry.global_waiting.store(waiting, Ordering::Relaxed);
    let wanted = waiting > 0 || !registry.held_starts.is_empty();
    registry.room_wanted.store(wanted, Ordering::Relaxed);
    if !wanted {
        registry.room_made.store(false, Ordering::Release);
        return;
    }
    // Against the entry point, which takes an envelope then reads `room_wanted`: one of the
    // two sees the other.
    core::sync::atomic::fence(Ordering::SeqCst);
    if registry.has_out_room() && !registry.room_made.swap(true, Ordering::AcqRel) {
        registry.wake_service();
    }
}

/// Fixed (structure): the rank of the list of the global queue, among those node S2 serves
/// from their head.
const LEFT_GLOBAL: usize = 0;
/// Fixed (structure): the rank of the list of the ends applied in several slices.
const LEFT_POSES: usize = 1;
/// Fixed (structure): the rank of the list of the starts held for room.
const LEFT_HELD: usize = 2;
/// Fixed (structure): the rank of the list of the commands waiting for a retry.
const LEFT_LATER: usize = 3;
/// Fixed (structure): the lists node S2 serves from their head: the global queue, the ends
/// applied in several slices, the starts held, the commands waiting for a retry.
pub(crate) const LEFT_LISTS: usize = 4;

/// What node S2 does with a call that needs the worlds of tracks.
enum Lending {
    /// Every world it needs is lent, and no call before it waits for one of them: it is served
    /// now.
    Ready,
    /// A world it needs, of these tracks, is not lent yet, or a call before it waits for one of
    /// them: it waits.
    Waits([Option<TrackId>; crate::decl::LENT_TRACKS_MOST]),
    /// It ends: a track closed since its acceptance, or a world that will never be lent.
    Refused(CommandError),
}

/// The refusal of a call whose world of `track` will never be lent.
fn never_lent(track: TrackId, refusal: LendRefusal) -> CommandError {
    let track = u64::from(track.to_raw());
    match refusal {
        LendRefusal::NotLent => CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!(
                "the world of track {track} will not be lent: the track leaves or the engine stops",
                track = track
            ),
        ),
        LendRefusal::PairRunning => CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!(
                "the world of track {track} is one of a pair in motion: no world leaves or enters it",
                track = track
            ),
        ),
    }
}

/// The end of a call that waited for the worlds of tracks when the stop of the host came.
fn stopped_waiting() -> CommandError {
    CommandError::new(
        codes::CANCELLED,
        t3dd_base::message!(
            "the engine stops: the worlds this call waited for were not lent, nothing changed"
        ),
    )
}

/// What a list of node S2 alone could not take back (its places full, which no pass ever
/// makes): given back by the caller, never lost.
enum Waiting {
    Call(Box<Envelope>),
    Start(HeldStart),
}

/// Marks counted, among the first `head` elements of `queue`, those not counted yet, the
/// queue kept in its order: how many it marked, `marked` (how many of its elements carry the
/// mark) raised by as many. Each element that carries the mark is among the first `head`:
/// those a pass leaves at the head of its list hold the ones an earlier pass left, and an
/// element enters behind them without the mark. So nothing is done when `marked` reaches
/// `head`. `queue` is a list node S2 alone fills and empties: each element taken goes back
/// at once; one that does not (the queue full) is handed back.
fn mark_waiting<T>(
    queue: &BoundedQueue<T>,
    head: usize,
    marked: &mut usize,
    counted: impl Fn(&mut T) -> &mut bool,
) -> (u64, Option<T>) {
    if *marked >= head {
        return (0, None);
    }
    let len = queue.len();
    let mut newly = 0_usize;
    let mut lost = None;
    for rank in 0..len {
        let Some(mut element) = queue.pop() else {
            break;
        };
        if rank < head {
            let mark = counted(&mut element);
            if !*mark {
                *mark = true;
                newly += 1;
            }
        }
        if let Err(back) = queue.push(element) {
            lost = Some(back);
            break;
        }
    }
    *marked = marked.saturating_add(newly);
    (u64::try_from(newly).unwrap_or(u64::MAX), lost)
}

/// What node S2 leaves at the head of a list it serves, each element counted once per
/// wait, in `deferred_by_budget` or in `deferred_by_room`, however many passes it waits,
/// and only when it still waits at the end of the pass. The global queue, which the
/// boundaries of the tracks fill meanwhile and which never changes its order, is counted by
/// places: how many at its head were counted, less those taken. The three lists node S2
/// alone fills and empties (the ends in slices, the starts held, the commands waiting for a
/// retry), whose order a start held again or a retry changes, are counted by the element
/// itself: the mark `Envelope::counted`, set when it is counted, cleared when it enters its
/// list.
#[derive(Clone, Copy)]
struct LeftAtHead {
    /// How many of the list are counted already, as the last pass kept it: at the head of
    /// the global queue, or carrying the mark in the others.
    read: usize,
    /// The same, as this pass goes.
    counted: usize,
    /// How many the last refusal of the pass left at its head, when one did; or the list of
    /// the starts held, left whole at the end of the pass.
    left: Option<usize>,
    /// Whether they wait for want of a place for their answers, not by the budget.
    by_room: bool,
}

/// Where the budget of the lot is in a pass of node S2.
#[derive(Clone, Copy, Debug)]
enum PassBudget {
    /// No limit: no clock is read.
    Unlimited,
    /// The end of the budget, no element begun yet: the first begins without a read.
    NotBegun(Nanos),
    /// The end of the budget, an element begun: each other reads the clock.
    Until(Nanos),
}

/// What node S2 holds for one pass: what the lot lends, and the rank of the next command
/// applied, in the order of the main track.
pub(crate) struct ServicePass<'w> {
    registry: &'w Registry,
    lent: &'w mut dyn WorldAccess,
    steps: &'w mut dyn StepSink,
    tick: TickIndex,
    waiting: &'w mut VecDeque<Box<Envelope>>,
    ids: &'w mut IdSource,
    report: BoundaryReport,
    woke: bool,
    rank: u32,
    /// An end applied of a prepared command gave back what its preparation took (or the last
    /// pass left that for this one): the commands that wait are prepared again, once, before
    /// the next prepared command of the queue or at the end of the pass.
    retry_due: bool,
    /// How many commands at the head of `later` a retry the deadline cut has still to
    /// prepare again; 0 for a retry of the whole list.
    retry_left: usize,
    /// The record of the global commands; none without a record.
    record: Option<&'w mut SequencedRing<CallRecordEntry>>,
    /// Where the budget of the lot is in this pass.
    budget: PassBudget,
    /// The number of this pass, from 1: in each entry of the record.
    number: u64,
    /// What it leaves at the head of each list it serves.
    left: [LeftAtHead; LEFT_LISTS],
    /// How many it took from the head of the global queue.
    global_taken: usize,
    /// Why the last element refused did not begin: no place for its answer, or the budget.
    refused_by_room: bool,
    /// Whether the global queue was left for want of a place for the answers, not by the
    /// budget: what the stop of the host waits for, as said once the loop over the queue ends.
    global_held_by_room: bool,
    /// How many calls whose worlds are lent the budget or the room left waiting, how many of
    /// them no pass before had cut, and whether it was for want of room.
    lends_cut: usize,
    lends_cut_newly: u64,
    lends_cut_by_room: bool,
}

impl<'w> ServicePass<'w> {
    /// A pass begins: its number drawn, the retry the last pass carried taken, what the
    /// last pass counted at the head of each list read.
    pub(crate) fn start(registry: &'w Registry, input: GlobalInput<'w>, woke: bool) -> Self {
        let GlobalInput {
            lent,
            steps,
            tick,
            waiting,
            ids,
            record,
            budget,
        } = input;
        Self {
            registry,
            lent,
            steps,
            tick,
            waiting,
            ids,
            report: BoundaryReport::default(),
            woke,
            rank: 0,
            retry_due: registry.retry_carried.swap(false, Ordering::AcqRel),
            retry_left: registry.retry_left.swap(0, Ordering::AcqRel),
            record,
            budget: budget.map_or(PassBudget::Unlimited, PassBudget::NotBegun),
            number: registry.service_passes.fetch_add(1, Ordering::Relaxed) + 1,
            left: core::array::from_fn(|list| {
                let read = registry.left_counted[list].load(Ordering::Relaxed);
                LeftAtHead {
                    read,
                    counted: read,
                    left: None,
                    by_room: false,
                }
            }),
            global_taken: 0,
            refused_by_room: false,
            global_held_by_room: false,
            lends_cut: 0,
            lends_cut_newly: 0,
            lends_cut_by_room: false,
        }
    }

    /// Whether one more element may begin: never while its answer would find no place
    /// (`has_room`); otherwise the first of the pass always, as at the boundary of a track,
    /// so that each pass moves on, and the others while the budget of the lot lasts. The first
    /// reads no clock, nor a pass without a budget; each other reads it once.
    fn may_begin(&mut self) -> bool {
        if !self.has_room() {
            return false;
        }
        match self.budget {
            PassBudget::Unlimited => {}
            PassBudget::NotBegun(end) => self.budget = PassBudget::Until(end),
            PassBudget::Until(end) => {
                if self.registry.clock.now() >= end {
                    self.refused_by_room = false;
                    return false;
                }
            }
        }
        true
    }

    /// Whether the waiting table has a place for one more answer: never while it holds as
    /// many envelopes as the global queue holds calls (`command.inbound_capacity`, what
    /// `Registry::open_global` reserves). A full table is first given to the outbound queue;
    /// only its size decides then, never a look at the outbound queue, which other tracks
    /// share. The look comes right before the element deposits its answer, no other element
    /// played between the two, and an element leaves one envelope at most: so the table
    /// never grows past its reserve, and what is left stays in its list, in its order.
    fn has_room(&mut self) -> bool {
        let room = self.registry.global_queue.capacity();
        if self.room_below(room) {
            return true;
        }
        self.refused_by_room = true;
        false
    }

    /// Whether the waiting table holds fewer than `room` envelopes, a table at `room` first
    /// given to the outbound queue.
    fn room_below(&mut self, room: usize) -> bool {
        if self.waiting.len() >= room {
            let given = flush_waiting(self.registry, self.waiting);
            self.woke |= given > 0;
            self.report.passed_on = self.report.passed_on.saturating_add(given);
        }
        self.waiting.len() < room
    }

    /// The stop of the host in its place (`Registry::stop_lane`), once released by the
    /// boundary of the main track (`Registry::release_stop`) and deposited in its lane by the
    /// gate (a release before the deposit: the gate wakes node S2 once it deposited it). First
    /// its own answer needs a place, those of the other envelopes and the one reserved to it
    /// (`STOP_PLACES`): the reserved place is free again once the table is back within its
    /// reserve; until then, the stop waits in its place, the table never growing past its
    /// reserve, no due of a wait followed, and is no global work until a take makes room
    /// (`Registry::global_waiting`). Then it runs after the envelopes the global queue held
    /// before it; ahead of them only when their answers find no room and that blocking
    /// persists — none of them taken for `command.stop_wait_max_ms`
    /// (`Registry::stop_blocking_persists`); until then the stop is no global work, and a take
    /// or the due of the wait brings the next pass. Whatever the budget: a call that asks a
    /// word to change, never long. None released: one atomic read.
    ///
    /// Why `stop_ahead` less what this pass took counts exactly the envelopes still before the
    /// stop: the boundary of the main track counts them, then releases the stop, never during a
    /// pass. Both are lots of the main track (its lot of steps, or of a host without a track,
    /// and its lot of service), and a track has one lot in flight at most: in the conductor, a
    /// lot is given only to a track at home (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §6, the completion port); in a host
    /// without a track, the one lot plays the boundary, then the pass. A stop found released
    /// by this pass was so before it began, and what it took was counted in `stop_ahead`.
    fn run_the_stop(&mut self) {
        let registry = self.registry;
        if registry.stop_state.load(Ordering::Acquire) != crate::registry::STOP_RELEASED {
            return;
        }
        let ahead = registry
            .stop_ahead
            .load(Ordering::Relaxed)
            .saturating_sub(self.global_taken);
        registry.stop_ahead.store(ahead, Ordering::Relaxed);
        if registry.stop_lane.is_empty() {
            // Released before the gate's deposit, which comes now: the gate wakes node S2 once
            // it deposited it (`Registry::release_stop`).
            return;
        }
        if !self.room_below(registry.global_waiting_reserve()) {
            // No place for its answer: no due followed, the take that makes room wakes node S2
            // (`room_made`), and the next look is the first.
            registry.stop_waits_for_its_place();
            return;
        }
        let before_it =
            ahead > 0 && !(registry.global_queue.is_empty() && registry.global_front.is_empty());
        if before_it {
            if !self.global_held_by_room {
                // Left by the budget: the next pass, which the budget asks for, serves them
                // first.
                registry.stop_blocking_ends();
                return;
            }
            if !registry.stop_blocking_persists(self.global_taken > 0) {
                // Held for want of room, not for good yet: a take, or the due of the wait,
                // brings the next look.
                return;
            }
        }
        registry.stop_blocking_ends();
        let Some(mut envelope) = registry.stop_lane.pop() else {
            // Not reached: node S2 alone takes from the lane, found holding the stop above.
            return;
        };
        // The place is free again, the lane empty: a stop that comes next may take it. Out of
        // the lane first, then free: never a free place with a stop in the lane, which no
        // boundary would release (the gate takes the place in one exchange, `stop_in_its_place`).
        registry
            .stop_state
            .store(crate::registry::STOP_NONE, Ordering::Release);
        // The step of the main track the stop is applied after, as a call that went through its
        // boundary carries it.
        envelope.applied_at_tick = Some(self.tick);
        // Never a dry run, which takes no place in the lane (`stop_in_its_place`).
        self.end_the_lends();
        match envelope.command.and_then(|id| registry.decl(id)) {
            Some(decl) => self.run(envelope, decl),
            None => self.lost(envelope),
        }
    }

    /// `count` elements stay at the head of `list` (the global queue, the ends in slices, the
    /// commands waiting for a retry), for the reason the last refusal gave. Only the last
    /// call of the pass for a list says what it leaves: a later call that serves them takes
    /// it back. They are counted at the end of the pass (`count_left`).
    fn leave(&mut self, list: usize, count: usize) {
        let left = &mut self.left[list];
        left.left = Some(count);
        left.by_room = self.refused_by_room;
    }

    /// The global queue, counted by places: how many the pass leaves at its head not counted
    /// yet; those at its head counted already, less those taken, are kept.
    fn count_places(&mut self) -> u64 {
        let left = &mut self.left[LEFT_GLOBAL];
        let still = left.counted.saturating_sub(self.global_taken);
        match left.left {
            Some(count) => {
                left.counted = count;
                u64::try_from(count.saturating_sub(still)).unwrap_or(u64::MAX)
            }
            None => {
                left.counted = still;
                0
            }
        }
    }

    /// A list of node S2 alone, counted by the element: marks, among those the pass leaves at
    /// its head, the ones not counted yet; how many.
    fn mark_left(&mut self, list: usize) -> u64 {
        let registry = self.registry;
        let left = &mut self.left[list];
        let Some(head) = left.left else {
            return 0;
        };
        let (newly, lost) = match list {
            LEFT_POSES => {
                let (newly, lost) = mark_waiting(&registry.poses, head, &mut left.counted, |end| {
                    &mut end.counted
                });
                (newly, lost.map(Waiting::Call))
            }
            LEFT_LATER => {
                let (newly, lost) =
                    mark_waiting(&registry.later, head, &mut left.counted, |call| {
                        &mut call.counted
                    });
                (newly, lost.map(Waiting::Call))
            }
            LEFT_HELD => {
                let (newly, lost) =
                    mark_waiting(&registry.held_starts, head, &mut left.counted, |held| {
                        &mut held.pending.counted
                    });
                (newly, lost.map(Waiting::Start))
            }
            _ => (0, None),
        };
        match lost {
            Some(Waiting::Call(mut back)) => {
                self.forget_mark(list, &mut back);
                back.fail(registry.busy(TrackId::MAIN));
                self.out(back);
            }
            Some(Waiting::Start(back)) => {
                self.hold(back);
            }
            None => {}
        }
        newly
    }

    /// An element leaves its list of node S2 alone: its mark goes, and the list counts one
    /// marked element less.
    fn forget_mark(&mut self, list: usize, envelope: &mut Envelope) {
        if core::mem::take(&mut envelope.counted) {
            self.one_mark_less(list);
        }
    }

    /// A marked element is gone from its list of node S2 alone: the list counts one marked
    /// element less.
    fn one_mark_less(&mut self, list: usize) {
        self.left[list].counted = self.left[list].counted.saturating_sub(1);
    }

    /// Each start still held at the end of the pass waits, whether a call of `restart_held`
    /// left it or it was held after the last call (prepared by the retry that ends the pass,
    /// or held again when its `pending` found no place): the list is left whole, for the
    /// reason the last call gave: for want of a place unless it stopped at the budget, after
    /// which nothing begins in the pass. An empty list costs one look.
    fn leave_held_whole(&mut self) {
        let held = self.registry.held_starts.len();
        if held > 0 {
            self.left[LEFT_HELD].left = Some(held);
        }
    }

    /// Counts what the pass leaves at the head of each list at its end, each element once
    /// however many passes it waits: in `deferred_by_room` when no place was left for its
    /// answer, in `deferred_by_budget` otherwise; and keeps how many are counted there.
    pub(crate) fn count_left(&mut self) {
        self.leave_held_whole();
        let (mut newly_budget, mut newly_room) = (0_u64, 0_u64);
        let (mut budget_now, mut room_now) = (0_usize, 0_usize);
        if self.lends_cut_by_room {
            (newly_room, room_now) = (self.lends_cut_newly, self.lends_cut);
        } else {
            (newly_budget, budget_now) = (self.lends_cut_newly, self.lends_cut);
        }
        for list in 0..LEFT_LISTS {
            let newly = if list == LEFT_GLOBAL {
                self.count_places()
            } else {
                self.mark_left(list)
            };
            let left = self.left[list];
            if let Some(count) = left.left {
                let (newly_of, now) = if left.by_room {
                    (&mut newly_room, &mut room_now)
                } else {
                    (&mut newly_budget, &mut budget_now)
                };
                *newly_of = newly_of.saturating_add(newly);
                *now = now.saturating_add(count);
            }
            if left.counted != left.read {
                self.registry.left_counted[list].store(left.counted, Ordering::Relaxed);
            }
        }
        if newly_budget > 0 {
            self.registry
                .counters
                .deferred_by_budget
                .fetch_add(newly_budget, Ordering::Relaxed);
        }
        if newly_room > 0 {
            self.registry
                .counters
                .deferred_by_room
                .fetch_add(newly_room, Ordering::Relaxed);
        }
        self.report.deferred_by_budget = t3dd_base::noise::saturated_u32(budget_now);
        self.report.deferred_by_room = t3dd_base::noise::saturated_u32(room_now);
    }

    /// A call done at this pass goes out: `command.applied` says its rank at S2, then the
    /// outbound queue. A finished call lets go of what it held and tells the wait of its
    /// caller.
    fn out(&mut self, mut envelope: Box<Envelope>) {
        self.applied(&mut envelope);
        if envelope.status != Status::Pending {
            envelope.release_prepared();
        }
        put_out(self.registry, self.waiting, envelope, &mut self.woke);
    }

    /// A call applied at this pass, once per call (`Envelope::recorded`): its rank at S2,
    /// its entry in the record with the number of the pass, `command.applied`, counted. A
    /// prepared command whose job started is applied at its preparation, not again at its
    /// end: its end, a continuation of that call, enters the record alone, never counted nor
    /// said as a call (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
    fn applied(&mut self, envelope: &mut Envelope) {
        let again = core::mem::replace(&mut envelope.recorded, true);
        if again && envelope.kind != CallKind::JobEnd {
            return;
        }
        let rank = self.rank;
        self.rank += 1;
        self.record_entry(envelope, rank);
        if again {
            return;
        }
        self.registry.emit_core(
            CoreTopic::Applied,
            TrackId::MAIN,
            self.tick,
            envelope.invocation,
            [
                envelope.command.map_or(u64::MAX, |id| u64::from(id.0)),
                envelope.status as u64,
                u64::from(rank),
                APPLIED_AT_SERVICE,
            ],
        );
        self.report.applied += 1;
    }

    /// Writes the entry of `envelope` in the record, at `rank` in this pass, with the number of
    /// the pass. Without a record (`session.calls_capacity` 0), nothing written.
    fn record_entry(&mut self, envelope: &Envelope, rank: u32) {
        if let Some(record) = self.record.as_deref_mut() {
            record.push(CallRecordEntry::of(
                self.registry,
                envelope,
                (self.tick, rank, self.number),
            ));
        }
    }

    /// An envelope whose command this registry does not know: answered, never dropped.
    fn lost(&mut self, mut envelope: Box<Envelope>) {
        self.registry
            .fail_and_finish(&mut envelope, crate::gate::internal());
        self.out(envelope);
    }

    /// Applies the end of `envelope`'s global job on what the lot lends; one slice per pass
    /// while it goes on, in the queue of the ends in slices. Once over, the end of a prepared
    /// command gave back what its preparation took: the commands that wait are due again.
    fn end_applied(&mut self, mut envelope: Box<Envelope>, decl: &'static CommandDecl) {
        let registry = self.registry;
        let ran = apply_job_end(
            registry,
            &mut envelope,
            decl,
            &mut *self.lent,
            &mut *self.steps,
            self.tick,
            TrackId::MAIN,
            &mut *self.ids,
            // No boundary: node S2 has no budget of a step.
            u64::MAX,
        );
        self.report.slices += 1;
        if ran == Ran::Again {
            // A new wait: not counted yet. A place per job: full only when more ends go on
            // than the table holds jobs.
            envelope.counted = false;
            if let Err(mut envelope) = registry.poses.push(envelope) {
                envelope.fail(registry.busy(TrackId::MAIN));
                registry.job_applied(&envelope);
                self.out(envelope);
            }
            return;
        }
        registry.job_applied(&envelope);
        if decl.prepare.is_some() {
            // Something given back: every command that waits is due again, from the first.
            self.retry_due = true;
            self.retry_left = 0;
        }
        self.out(envelope);
    }

    /// Prepares again, in their order of arrival, the commands that wait for what a job
    /// holds, as long as they are due (`retry_due`: an end applied gave something back,
    /// before or during the retry); otherwise nothing. Whether the deadline cut it.
    fn retry_due_ones(&mut self) -> bool {
        while self.retry_due {
            if self.retry_later() {
                return true;
            }
        }
        false
    }

    /// One retry of the commands that wait: each counts as an element. Whether the deadline
    /// cut it: those not prepared again stay at the head of `later`, their number kept
    /// (`retry_left`), and the next pass goes on from there; those prepared again and still
    /// waiting went behind them, so that the list is back in its order of arrival once the
    /// retry is over. An end applied during it that gives something back makes them all due
    /// again, from the first: only then are those not reached put behind.
    fn retry_later(&mut self) -> bool {
        if !core::mem::take(&mut self.retry_due) {
            return false;
        }
        let registry = self.registry;
        let count = registry.later.len();
        let todo = match core::mem::take(&mut self.retry_left) {
            0 => count,
            left => left.min(count),
        };
        for done in 0..todo {
            if !self.may_begin() {
                self.retry_due = true;
                self.retry_left = todo - done;
                self.leave(LEFT_LATER, todo - done);
                return true;
            }
            let Some(mut envelope) = registry.later.pop() else {
                break;
            };
            self.forget_mark(LEFT_LATER, &mut envelope);
            match envelope.command.and_then(|id| registry.decl(id)) {
                Some(decl) => self.prepare(envelope, decl),
                None => self.lost(envelope),
            }
            if self.retry_due {
                // Due again from the first: those not reached go behind, in their order.
                self.rotate_later(todo - done - 1);
                break;
            }
        }
        // The retry is over: nothing it was to reach is left at the head.
        self.left[LEFT_LATER].left = None;
        false
    }

    /// Moves the first `count` commands of `later` behind the others, in their order.
    fn rotate_later(&mut self, count: usize) {
        let registry = self.registry;
        for _ in 0..count {
            let Some(envelope) = registry.later.pop() else {
                return;
            };
            if let Err(mut back) = registry.later.push(envelope) {
                self.forget_mark(LEFT_LATER, &mut back);
                back.fail(registry.busy(TrackId::MAIN));
                self.out(back);
            }
        }
    }

    /// A newer prepared command waits at the head of the global queue, held back by a cut
    /// retry or for want of a place for its answer: it is the first taken at the next pass,
    /// after the retry.
    fn hold_at_head(&mut self, envelope: Box<Envelope>) {
        // One place, for the one held back: filled only when empty, never full.
        if let Err(mut back) = self.registry.global_front.push(envelope) {
            back.fail(self.registry.busy(TrackId::MAIN));
            self.out(back);
        }
    }

    /// Spawns, in their order, the jobs whose `pending` waited for room in the outbound
    /// queue, while it has room: a read of the room before each, nothing made again. The
    /// outbound queue full, or past the deadline, those still held wait for the next pass and
    /// are counted, each once; a start whose `pending` finds no room after all is held again
    /// behind the others, still counted. Each call says only why what it leaves waits: the
    /// end of the pass counts what is still held then (`count_left`).
    pub(crate) fn restart_held(&mut self) {
        let registry = self.registry;
        for _ in 0..registry.held_starts.len() {
            if !registry.has_out_room() {
                // Left for want of a place for their `pending`.
                self.refused_by_room = true;
                self.left[LEFT_HELD].by_room = true;
                return;
            }
            if !self.may_begin() {
                self.left[LEFT_HELD].by_room = self.refused_by_room;
                return;
            }
            let Some(held) = registry.held_starts.pop() else {
                break;
            };
            let marked = held.pending.counted;
            if !self.announce(held) && marked {
                // Gone from its list for good.
                self.one_mark_less(LEFT_HELD);
            }
        }
        // Each start held was tried: those still held were held again, or after this call,
        // for want of a place.
        self.left[LEFT_HELD].by_room = true;
    }

    /// Puts the `pending` of a prepared job out, then spawns the job: its final answer can
    /// only come after. It goes straight to the outbound queue, ahead of the waiting table of
    /// node S2, which only changes the order of different invocations, never that of one.
    /// No room, the job stays readied as it is, its `pending` with it.
    /// Whether it was held again, its mark kept.
    fn announce(&mut self, held: HeldStart) -> bool {
        let HeldStart { pending, ready } = held;
        let pending = match self.registry.send_local(pending) {
            Ok(()) => {
                self.report.passed_on = self.report.passed_on.saturating_add(1);
                self.launch(ready);
                return false;
            }
            Err(pending) => pending,
        };
        match self.registry.push_out(pending) {
            Ok(()) => {
                self.woke = true;
                self.report.passed_on = self.report.passed_on.saturating_add(1);
                self.launch(ready);
                false
            }
            Err(pending) => self.hold(HeldStart { pending, ready }),
        }
    }

    /// A prepared job waits for room for its `pending`, kept whole. Its list has a place per
    /// job of the table, each held start holding one: never full; were it so, the job is
    /// given back and its end applied, `busy`.
    /// Whether it is held.
    fn hold(&mut self, held: HeldStart) -> bool {
        match self.registry.held_starts.push(held) {
            Ok(()) => true,
            Err(held) => {
                let HeldStart { mut pending, ready } = held;
                let decl = ready.decl();
                self.registry.unready_prepared(&mut pending, ready);
                pending.fail(self.registry.busy(TrackId::MAIN));
                self.not_started(pending, decl);
                false
            }
        }
    }

    /// Spawns a prepared job readied; refused, its end is applied with the failure.
    fn launch(&mut self, ready: ReadyPrepared) {
        let decl = ready.decl();
        if let Err(back) = self.registry.launch_prepared(ready) {
            self.not_started(back, decl);
        }
    }

    /// Plays the preparation of a prepared command on what the lot lends: it answers, starts
    /// its job with the state it hands on, or waits without making a lot run.
    fn prepare(&mut self, mut envelope: Box<Envelope>, decl: &'static CommandDecl) {
        let registry = self.registry;
        let Some(prepare) = decl.prepare else {
            envelope.fail(crate::gate::internal());
            self.out(envelope);
            return;
        };
        let Some((args, mut result)) = envelope.take_call_parts() else {
            self.out(envelope);
            return;
        };
        let prepared = envelope
            .prepared
            .get_or_insert_with(|| Box::new(crate::envelope::PreparedCall::new()));
        // The plan of a dry run, once: its `#[plan]` on what the lot lends, before anything.
        if envelope.dry_run && prepared.plan.is_none() {
            let (planned, warnings) = registry.plan_of(
                decl,
                args.as_ref(),
                (TrackId::MAIN, envelope.invocation, envelope.grants),
                Some(&*self.lent),
                None,
            );
            for code in warnings.codes() {
                envelope.warnings.push(*code);
            }
            match planned {
                Ok(plan) => prepared.plan = Some(Box::new(plan)),
                Err(error) => {
                    envelope.args = Some(args);
                    envelope.result = Some(result);
                    envelope.fail(error);
                    self.out(envelope);
                    return;
                }
            }
        }
        let mut warnings = core::mem::take(&mut envelope.warnings);
        let outcome = prepare(
            args.as_ref(),
            result.as_mut(),
            &mut ControlCtx {
                site: CallSite {
                    dry_run: envelope.dry_run,
                    prepared: envelope.prepared.as_deref_mut(),
                    ..CallSite::plain(
                        registry,
                        TrackId::MAIN,
                        self.tick,
                        &mut warnings,
                        envelope.invocation,
                        envelope.grants,
                    )
                },
                world: Some(&mut *self.lent),
            },
        );
        envelope.warnings = warnings;
        envelope.args = Some(args);
        envelope.result = Some(result);
        match outcome {
            // Waits for an end applied that gives back what it waits for: no lot made to run.
            Ok(crate::decl::Prepared::Later) => {
                // A new wait: not counted yet.
                envelope.counted = false;
                if let Err(mut back) = registry.later.push(envelope) {
                    back.fail(registry.busy(TrackId::MAIN));
                    self.out(back);
                }
            }
            Ok(crate::decl::Prepared::Answered(crate::decl::Applied::Pending)) => {
                // A preparation answers for good or starts a job: `pending` alone would leave
                // its call without an answer.
                envelope.fail(prepared_answer_invalid());
                self.out(envelope);
            }
            Ok(crate::decl::Prepared::Answered(applied)) => {
                finish(&mut envelope, Ok(applied));
                envelope.settle_dry_run();
                self.out(envelope);
            }
            Ok(crate::decl::Prepared::Job(state)) => {
                if let Some(prepared) = envelope.prepared.as_mut() {
                    prepared.handed = Some(state);
                    // The real call starts a job: its plan says so, whatever the job writes.
                    if let Some(plan) = prepared.plan.as_deref_mut() {
                        plan.starts_job = true;
                    }
                }
                self.start_prepared(envelope, decl);
            }
            Err(error) => {
                // A preparation reaches no file: it runs at node S2, never as a job.
                let error = if error.code() == codes::FILES_IN_JOB {
                    crate::gate::internal()
                } else {
                    error
                };
                envelope.fail(error);
                self.out(envelope);
            }
        }
    }

    /// Starts the job of a prepared command, from node S2, with the state its preparation
    /// handed on (in its `PreparedCall`). The answers of its invocation go out in their order
    /// by one path: its `pending`, when one goes, is in the outbound queue before the job can
    /// run, so its final answer comes after; the queue full, the job waits readied with its
    /// `pending` in `held_starts`, and is spawned once room is made.
    fn start_prepared(&mut self, mut envelope: Box<Envelope>, decl: &'static CommandDecl) {
        let registry = self.registry;
        // Its place taken now, in the order of arrival at S2, the job visible at once. No
        // place, its end is applied in this pass and recorded with its failure.
        let Some(ready) = registry.ready_prepared(&mut envelope, decl) else {
            self.not_started(envelope, decl);
            return;
        };
        if ready.decide_followed() {
            // The end of the job gives the answer its caller waits for: no `pending`. Spawned
            // in this pass, it is applied as started; refused, with its failure.
            match registry.launch_prepared(ready) {
                Ok(()) => self.applied(&mut envelope),
                Err(mut back) => {
                    back.recorded = false;
                    self.not_started(back, decl);
                }
            }
            return;
        }
        // Applied at its preparation, in this pass, whenever its `pending` goes out: its job
        // carries the mark of the record, its end is not applied again. Held, it waits anew:
        // not counted yet.
        self.applied(&mut envelope);
        envelope.counted = false;
        let held = HeldStart {
            pending: envelope,
            ready,
        };
        // A read of the room first: no room, nothing tried. A `pending` to a local source goes
        // to its queue, where its place waits: the outbound queue is not its room.
        let local = held.pending.invocation.source.local_place().is_some();
        if !local && (!registry.has_out_room() || !registry.held_starts.is_empty()) {
            self.hold(held);
        } else {
            self.announce(held);
        }
    }

    /// A prepared job that cannot start still has its end applied: it gives back what the
    /// preparation took, and the envelope keeps the failure.
    fn not_started(&mut self, mut envelope: Box<Envelope>, decl: &'static CommandDecl) {
        if let Some(prepared) = envelope.prepared.as_mut() {
            prepared.outcome = crate::jobs::JobState::Failed;
        }
        if decl.apply.is_some() {
            // The call enters the record first, once, with its failure; then its end is
            // applied all the same, by the one path of the ends, as the end of that call.
            self.applied(&mut envelope);
            envelope.kind = CallKind::JobEnd;
            self.end_applied(envelope, decl);
            return;
        }
        envelope.settle_dry_run();
        self.out(envelope);
    }

    /// What a call of a command that declares `lends_tracks` finds at node S2: it reads again
    /// the tracks its arguments name; a track closed since its acceptance ends it `not_found`;
    /// a world the lot does not lend is asked for (`LentWorlds::want`), and the call waits for
    /// the next pass, unless the host says it will never lend it. A lot that lends no world
    /// besides its own lets the call run, and its handler meets `LendRefusal::NotLent`.
    ///
    /// Two calls that need a world in common are served in their order; two that need none in
    /// common do not hold each other back. It is the order of
    /// behaviour-oriented concurrency (https://dl.acm.org/doi/10.1145/3622852), each call
    /// taking all its worlds at once, so that no two calls ever hold one and wait for the
    /// other; and the state of the wait is kept with the resource itself
    /// (`TrackInbound::lend_awaited_at`), as in https://doi.org/10.1007/s00778-014-0377-7,
    /// so that no table of locks is read.
    fn lending_of(&mut self, envelope: &Envelope) -> Lending {
        let registry = self.registry;
        let read = match (
            envelope
                .command
                .and_then(|id| registry.commands.get(id.index())),
            envelope.args.as_deref(),
        ) {
            (Some(command), Some(args)) => registry.open_lent_tracks(command, args),
            _ => return Lending::Ready,
        };
        let tracks = match read {
            Ok(tracks) => tracks,
            Err(error) => return Lending::Refused(error),
        };
        let Some(lent) = self.lent.lent_worlds() else {
            return Lending::Ready;
        };
        let waits = tracks.iter().flatten().any(|&track| {
            !lent.has(track)
                || registry
                    .tracks
                    .get(usize::from(track.to_raw()))
                    .is_some_and(|inbound| {
                        inbound.lend_awaited_at.load(Ordering::Relaxed) == self.number
                    })
        });
        if !waits {
            return Lending::Ready;
        }
        match self.ask_worlds(&tracks) {
            Ok(()) => Lending::Waits(tracks),
            Err(error) => Lending::Refused(error),
        }
    }

    /// Asks the worlds of `tracks` for the next pass, those lent to this one included: they go
    /// home with it, and a call that asked only for the one it lacks would find the other away,
    /// from a pass to the next without end. Never the world of the main track, always lent. None is
    /// asked for when one of them will never be lent: the call ends, and would hold the others for
    /// nothing.
    fn ask_worlds(
        &mut self,
        tracks: &[Option<TrackId>; crate::decl::LENT_TRACKS_MOST],
    ) -> Result<(), CommandError> {
        let Some(lent) = self.lent.lent_worlds() else {
            return Ok(());
        };
        let others = || {
            tracks
                .iter()
                .flatten()
                .copied()
                .filter(|&track| track != TrackId::MAIN)
        };
        for track in others() {
            lent.may_lend(track)
                .map_err(|refusal| never_lent(track, refusal))?;
        }
        for track in others() {
            lent.want(track);
        }
        Ok(())
    }

    /// `envelope` waits for the worlds of `tracks`, behind the calls that wait already: a later
    /// call of the pass that needs one of them waits behind it. As many wait as the global queue
    /// holds calls; one more is refused as a full queue refuses it.
    fn wait_for_worlds(
        &mut self,
        envelope: Box<Envelope>,
        tracks: &[Option<TrackId>; crate::decl::LENT_TRACKS_MOST],
    ) {
        let registry = self.registry;
        if let Err(mut back) = registry.lend_waits.push(envelope) {
            back.fail(registry.busy(TrackId::MAIN));
            self.out(back);
            return;
        }
        for track in tracks.iter().flatten() {
            if let Some(inbound) = registry.tracks.get(usize::from(track.to_raw())) {
                inbound
                    .lend_awaited_at
                    .store(self.number, Ordering::Relaxed);
            }
        }
    }

    /// Ends `envelope`, which needs a world it will not have, with `error`.
    fn refuse_lend(&mut self, mut envelope: Box<Envelope>, error: CommandError) {
        finish(&mut envelope, Err(error));
        self.out(envelope);
    }

    /// The calls that wait for worlds, before any newer call: each looked at once, in its order,
    /// and served when its worlds are lent and no call before it waits for one of them. A look
    /// that finds a world away spends nothing of the budget, so that a wait never keeps the
    /// global queue from moving. One ready that the budget or the room cuts keeps its place, and
    /// the next pass is asked for it. None waits: one atomic read.
    fn serve_lends(&mut self) {
        let registry = self.registry;
        if registry.lend_waits.is_empty() {
            return;
        }
        registry.lends_carried.store(false, Ordering::Relaxed);
        for _ in 0..registry.lend_waits.len() {
            let Some(mut envelope) = registry.lend_waits.pop() else {
                break;
            };
            let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
                self.lost(envelope);
                continue;
            };
            let lending = self.lending_of(&envelope);
            if let Lending::Waits(tracks) = lending {
                self.wait_for_worlds(envelope, &tracks);
                continue;
            }
            if self.lends_cut > 0 || !self.may_begin() {
                self.lends_cut += 1;
                self.lends_cut_by_room = self.refused_by_room;
                if !core::mem::replace(&mut envelope.counted, true) {
                    self.lends_cut_newly += 1;
                }
                // Refused, the next pass finds it so, and ends the call.
                let tracks = self.lent_tracks_of(&envelope);
                let _asked = self.ask_worlds(&tracks);
                self.wait_for_worlds(envelope, &tracks);
                continue;
            }
            match lending {
                Lending::Refused(error) => self.refuse_lend(envelope, error),
                Lending::Ready | Lending::Waits(_) => {
                    self.report.lends += 1;
                    self.run(envelope, decl);
                }
            }
        }
        if self.lends_cut > 0 {
            registry.lends_carried.store(true, Ordering::Release);
        }
    }

    /// The tracks a call cut needs the worlds of, those of a call refused included.
    fn lent_tracks_of(
        &self,
        envelope: &Envelope,
    ) -> [Option<TrackId>; crate::decl::LENT_TRACKS_MOST] {
        envelope
            .command
            .and_then(|id| self.registry.commands.get(id.index()))
            .zip(envelope.args.as_deref())
            .and_then(|(command, args)| command.lent_tracks(args).ok())
            .unwrap_or_default()
    }

    /// The stop of the host runs: the calls that still wait for worlds end before it, each with
    /// its error, for no lot will lend them. Those whose answers find no room are left to the
    /// pass that closes the host, which lends nothing and ends them.
    fn end_the_lends(&mut self) {
        let registry = self.registry;
        while !registry.lend_waits.is_empty() && self.has_room() {
            let Some(envelope) = registry.lend_waits.pop() else {
                return;
            };
            self.refuse_lend(envelope, stopped_waiting());
        }
    }

    /// Runs a global command that is not prepared on what the lot lends; a dry run is
    /// planned here, on the same state, in its rank.
    fn run(&mut self, mut envelope: Box<Envelope>, decl: &'static CommandDecl) {
        let registry = self.registry;
        if envelope.dry_run {
            registry.plan_now(&mut envelope, decl, Some(&*self.lent), None);
            self.out(envelope);
            return;
        }
        let Some((args, mut result)) = envelope.take_call_parts() else {
            self.out(envelope);
            return;
        };
        let mut warnings = Warnings::default();
        let site = CallSite::plain(
            registry,
            TrackId::MAIN,
            self.tick,
            &mut warnings,
            envelope.invocation,
            envelope.grants,
        );
        let lent = &mut *self.lent;
        let outcome = match decl.entry {
            Entry::Observe(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ObserveCtx {
                    site,
                    world: Some(&*lent),
                },
            ),
            Entry::Control(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ControlCtx {
                    site,
                    world: Some(lent),
                },
            ),
            Entry::Destroy(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut DestroyCtx {
                    site,
                    world: Some(lent),
                },
            ),
            Entry::External(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ExternalCtx {
                    site,
                    world: Some(lent),
                },
            ),
            _ => Err(crate::gate::internal()),
        };
        close_ran(
            registry,
            &mut envelope,
            decl,
            warnings,
            (args, result),
            outcome,
        );
        self.out(envelope);
    }
}

/// What the drain of the commands sent by systems receives next to the world (ECS §3.8):
/// the registry, the step, the track, the history, the source of identities, and where the
/// outcome is recorded.
pub trait SentCommandSink {
    /// The registry.
    fn registry(&self) -> &Registry;
    /// The step being applied.
    fn tick(&self) -> TickIndex;
    /// The track.
    fn track(&self) -> TrackId;
    /// The history.
    fn steps(&mut self) -> &mut dyn StepSink;
    /// The source of identities of the track.
    fn ids(&mut self) -> &mut IdSource;
    /// The rank of the next command in the order of the key: the number of a game action.
    fn next_rank(&mut self) -> u32;
    /// Records the outcome of a command (counted for the diagnosis, not replayed).
    fn record(&mut self, command: CommandId, status: Status);
    /// The command of `decl` in the registry; `None` when the registry does not hold it.
    /// A sink may keep the last one found: the drain runs a system's commands in a row.
    fn command_of(&mut self, decl: &'static CommandDecl) -> Option<CommandId> {
        self.registry().find_decl(decl)
    }
    /// The registry, with what the holder of the boundary lends the handlers of the commands
    /// the systems sent (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1), borrowed together: a
    /// `control` handler reaches it by `ControlCtx::owner_state`. Nothing lent by default.
    fn registry_and_owner_state(
        &mut self,
    ) -> (&Registry, Option<&mut (dyn core::any::Any + Send)>) {
        (self.registry(), None)
    }
}

/// The sink of the commands sent by the systems of a track, on what its boundary holds
/// (`TrackCommands::sent_calls`): its source of identities, its ranks, its record. Lives on
/// the stack of node 1; nothing allocates.
pub struct SentCalls<'a> {
    commands: &'a mut TrackCommands,
    registry: &'a Registry,
    tick: TickIndex,
    track: TrackId,
    steps: &'a mut dyn StepSink,
    /// The rank `next_rank` gave the game action being run: its record keeps it, so that
    /// its number and its rank are one.
    ranked: Option<u32>,
    /// The last declaration `command_of` looked up, and its command: the commands a system
    /// sends of one kind in a row cost one lookup in the registry, not one each.
    last_found: Option<(&'static CommandDecl, CommandId)>,
    /// What the holder of the boundary lends the handlers of the commands the systems sent.
    owner_state: Option<&'a mut (dyn core::any::Any + Send)>,
    /// The next rank of a step played again (`TrackCommands::replayed_calls`); none for a step
    /// played for the first time.
    #[cfg(feature = "rollback")]
    replayed: Option<u32>,
}

impl SentCommandSink for SentCalls<'_> {
    fn registry(&self) -> &Registry {
        self.registry
    }

    fn tick(&self) -> TickIndex {
        self.tick
    }

    fn track(&self) -> TrackId {
        self.track
    }

    fn steps(&mut self) -> &mut dyn StepSink {
        &mut *self.steps
    }

    fn ids(&mut self) -> &mut IdSource {
        &mut self.commands.ids
    }

    fn registry_and_owner_state(
        &mut self,
    ) -> (&Registry, Option<&mut (dyn core::any::Any + Send)>) {
        (self.registry, self.owner_state.as_deref_mut())
    }

    fn next_rank(&mut self) -> u32 {
        #[cfg(feature = "rollback")]
        if let Some(next) = self.replayed.as_mut() {
            let rank = *next;
            *next += 1;
            self.ranked = Some(rank);
            return rank;
        }
        let rank = self.commands.take_rank();
        self.ranked = Some(rank);
        rank
    }

    fn command_of(&mut self, decl: &'static CommandDecl) -> Option<CommandId> {
        if let Some((last, command)) = self.last_found
            && core::ptr::eq(last, decl)
        {
            return Some(command);
        }
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::DeclLookup);
        let command = self.registry.find_decl(decl)?;
        self.last_found = Some((decl, command));
        Some(command)
    }

    /// Writes the fixed record of the command at its rank, without arguments: the systems
    /// send it again when the calls from outside are replayed, so no script replays it
    /// (its source is the systems', no caller's). `command.applied` says it, like any call
    /// of the boundary.
    fn record(&mut self, command: CommandId, status: Status) {
        let ranked = self.ranked.take();
        #[cfg(feature = "rollback")]
        if let Some(next) = self.replayed.as_mut() {
            // A command without a stamp took its rank here.
            *next += u32::from(ranked.is_none());
            return;
        }
        let stamped = ranked.is_some();
        let rank = ranked.unwrap_or_else(|| self.commands.take_rank());
        let invocation = crate::ids::InvocationId {
            source: SourceId::SYSTEM,
            seq: rank,
        };
        if let Some(record) = self.commands.record.as_mut() {
            record.push(CallRecordEntry::sent(
                (self.track, self.tick, self.commands.pass_seen),
                command,
                status,
                rank,
                stamped,
            ));
        }
        self.registry.emit_core(
            CoreTopic::Applied,
            self.track,
            self.tick,
            invocation,
            [
                u64::from(command.0),
                status as u64,
                u64::from(rank),
                APPLIED_AT_BOUNDARY,
            ],
        );
    }
}

/// Runs a command sent by a system, on `&mut World`, without serialization: the drain
/// function monomorphized for `C`, which `World::drain_sent_commands` calls in the order of
/// the key. Its result lives on the stack: nothing allocates for a type whose starting value
/// is its `Default`.
#[inline]
pub fn run_sent<C: SystemSendable>(
    args: &C::Args,
    world: &mut dyn WorldAccess,
    sink: &mut dyn SentCommandSink,
) {
    // The rule of the sendable commands, evaluated at the build of each sender.
    const { <C as SystemSendable>::TRACK_ONLY };
    match <C::Result as Reflected>::starting() {
        Some(mut result) => run_sent_erased(C::DECL, args, &mut result, world, sink),
        None => record_refusal(C::DECL, sink),
    }
}

/// A pause of the tests, set on one thread: a closure called at one point of its run.
#[cfg(test)]
type TestPause = core::cell::RefCell<Option<Box<dyn FnMut()>>>;

#[cfg(test)]
thread_local! {
    /// A pause of the tests, on the thread that closes a track for good, between the closing of
    /// its table in its generation and the emptying of its queue (`close_track_for_good`).
    pub(crate) static BEFORE_EMPTYING: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that gives the end of a call held, between its first
    /// put out of what waits and its ask for room (`TrackCommands::put_out_behind_waiting`).
    pub(crate) static BEFORE_ASKING_ROOM: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that sends the `pending` of a call gone on as a job at
    /// a boundary, between its entry in a queue out and the spawn of its job
    /// (`Registry::launch_continued`).
    pub(crate) static AFTER_PENDING_SENT: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread of node S5, before it publishes the bytes of the
    /// histories of a track (`publish_history_bytes`).
    pub(crate) static BEFORE_HISTORY_BYTES: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that deposits a call, between its admission and its
    /// push (`deposit`).
    pub(crate) static BEFORE_PUSH: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread of the gate, between its read of the state of the
    /// main track and the exchange of the place of the stop (`stop_in_its_place`).
    pub(crate) static BEFORE_STOP_PLACE: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that sends an answer to a local source, between its
    /// read of the state of the place and its read of its queues (`send_local`).
    pub(crate) static BEFORE_LOCAL_FILES: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that closes a local source, between the close of its
    /// place and the keeping of its queues for the next opening (`LocalSource::close`).
    pub(crate) static AFTER_LOCAL_CLOSE: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread of the gate, between the refusal of a subscription
    /// and what its answer says of it (`event.subscribe`).
    pub(crate) static AFTER_SUBSCRIPTION_REFUSED: TestPause =
        const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread of node S2, at the head of `apply_global_writes`,
    /// before the mark of the global work comes down.
    pub(crate) static BEFORE_GLOBAL_PASS: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread of node S2, each time its pass took an envelope of
    /// the global queue, before it runs it (`apply_global_writes`).
    pub(crate) static IN_GLOBAL_PASS: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that opens a track, once the exchange opened its
    /// place, before the opening goes on (`open_inbound`).
    pub(crate) static AFTER_OPENING: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that opens a track, between its read of the step the
    /// replays hold the track at and its write (`Registry::hold_at_birth`).
    pub(crate) static AT_BIRTH_HOLD: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread of the boundary of a track, while it is counted in the
    /// place to take the changes of players dated for a group (`take_dated_changes`).
    #[cfg(feature = "paired-tracks")]
    pub(crate) static WHILE_TAKING_DATED: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that opens a track, at each look of its wait for the
    /// emptyings, deposits and takes of the boundary in flight (`open_inbound`).
    #[cfg(feature = "paired-tracks")]
    pub(crate) static WHILE_ANSWERING: TestPause = const { core::cell::RefCell::new(None) };
    /// A pause of the tests, on the thread that deposits a change of players dated for a group,
    /// once its places are taken, before its pushes (`Registry::date_player_change`).
    #[cfg(feature = "paired-tracks")]
    pub(crate) static BEFORE_DATED_PUSH: TestPause = const { core::cell::RefCell::new(None) };
}

/// Calls the pause `at` of this thread, if a test set one.
#[cfg(test)]
pub(crate) fn test_pause(at: &'static std::thread::LocalKey<TestPause>) {
    at.with(|pause| {
        if let Some(pause) = pause.borrow_mut().as_mut() {
            pause();
        }
    });
}

/// The erased core of `run_sent`.
pub fn run_sent_erased(
    decl: &'static CommandDecl,
    args: &dyn Reflect,
    result: &mut dyn Reflect,
    world: &mut dyn WorldAccess,
    sink: &mut dyn SentCommandSink,
) {
    let Some(command) = sink.command_of(decl) else {
        return;
    };
    if decl.scope != Scope::Track {
        sink.record(command, Status::Failed);
        return;
    }
    let tick = sink.tick();
    let track = sink.track();
    let mut warnings = Warnings::default();
    let outcome = match decl.entry {
        Entry::Play(handler) => {
            let stamp = PlayStamp {
                player: PlayerId::WORLD,
                source: SourceId::SYSTEM,
                seq: sink.next_rank(),
                target: StampTarget::tick(tick),
                origin: CallOrigin::System,
                sub_step: 0,
                sampled: false,
                source_left: false,
            };
            handler(
                args,
                result,
                &mut PlayCtx {
                    world,
                    stamp: &stamp,
                },
            )
        }
        Entry::Control(handler) => {
            let (registry, owner_state) = sink.registry_and_owner_state();
            handler(
                args,
                result,
                &mut ControlCtx {
                    // A command a system sent has no caller waiting: nothing to hold.
                    site: CallSite {
                        owner_state,
                        ..CallSite::plain(
                            registry,
                            track,
                            tick,
                            &mut warnings,
                            crate::ids::InvocationId::NONE,
                            crate::endpoint::Grants::NONE,
                        )
                    },
                    world: Some(world),
                },
            )
        }
        _ => Err(not_sendable(decl)),
    };
    sink.record(
        command,
        match outcome {
            Ok(crate::decl::Applied::Done) => Status::Done,
            Ok(crate::decl::Applied::Unchanged) => Status::Unchanged,
            Ok(crate::decl::Applied::Pending | crate::decl::Applied::ReadLater(_)) => {
                Status::Pending
            }
            Err(_) => Status::Failed,
        },
    );
}

fn record_refusal(decl: &'static CommandDecl, sink: &mut dyn SentCommandSink) {
    if let Some(command) = sink.command_of(decl) {
        sink.record(command, Status::Failed);
    }
}

/// The refusal of a command a system may not send, on the paths where the type is not known
/// at compile time.
pub fn not_sendable(decl: &'static CommandDecl) -> CommandError {
    let why = if decl.scope == Scope::Global {
        "is global and applies in the service lot; a system sends commands of its track only; go through a data of the world"
    } else {
        "is not a game action nor a command of control; a system sends those only"
    };
    built(
        codes::NOT_SENDABLE_FROM_SYSTEM,
        format!("{} {why}", decl.name),
    )
}

/// Marks the end of a source on `track`: node 1 frees its places in the windows of duplicates, and
/// lets those of the buttons it holds go, at the step it reads the mark; the mark of a source of a
/// replay frees every source of that replay. Whether the mark is done with: deposited, or the track
/// closed, whose queue nothing reads any more (a track opened again drops the marks its queue held).
/// `false` when its queue is full: the owner of the source keeps the mark and deposits it again.
pub fn source_ended(registry: &Registry, source: SourceId, track: TrackId) -> bool {
    let left = SourceLeft {
        source,
        before: None,
    };
    mark_source_left(registry, left, track)
}

/// Marks on `track` that a source left ([`SourceLeft`]), as [`source_ended`] says it.
pub(crate) fn mark_source_left(registry: &Registry, left: SourceLeft, track: TrackId) -> bool {
    let SourceLeft { source, before } = left;
    let Some(inbound) = registry.track(track) else {
        return true;
    };
    let mut mark = Box::new(Envelope::new(
        crate::ids::InvocationId { source, seq: 0 },
        track,
        CallOrigin::Local,
        crate::ids::Author::FIRST_PERSON,
    ));
    mark.kind = CallKind::SourceEnded;
    // Its stamp says the first number after it left.
    mark.stamp = before.map(|seq| PlayStamp {
        player: PlayerId::WORLD,
        source,
        seq,
        target: StampTarget::tick(TickIndex(0)),
        origin: CallOrigin::Local,
        sub_step: 0,
        sampled: false,
        source_left: true,
    });
    inbound.inbound.push(mark).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::test_support::{Lift, Outcome};

    #[test]
    fn the_places_that_wait_are_bounded_and_each_bound_says_its_reason() -> Outcome {
        assert_eq!(waiting_places(8, 4, 2, 1)?, 15);
        let refused = |places: Result<usize, CommandError>| {
            places.err().map(|error| error.0.message.to_string())
        };
        let held = refused(waiting_places(8, 4, 2, 9)).ok_or("too many held")?;
        assert!(held.contains("places for answers held"), "{held}");
        // What a machine of 32 bits meets with the greatest settings.
        let past = refused(waiting_places(8, usize::MAX, 2, 1)).ok_or("past the count")?;
        assert!(past.contains("more places than this machine"), "{past}");
        Ok(())
    }

    #[test]
    fn published_gestures_never_read_torn() -> Outcome {
        let registry = crate::tests::registry()?;
        let published = PublishedGestures::new();
        let done = core::sync::atomic::AtomicBool::new(false);
        let torn = std::thread::scope(|scope| {
            // Raised as it falls, a failure included: the reader ends before the scope waits.
            let writing_done = Lift::releasing(&done);
            let reader = scope.spawn(|| {
                let mut torn = 0_u32;
                while !done.load(Ordering::Acquire) {
                    for gesture in published.read() {
                        // Each gesture was written whole: its words agree with its number.
                        let id = gesture.id.0;
                        if u64::from(gesture.source.number) != id || gesture.opened_ns != id * 3 {
                            torn += 1;
                        }
                    }
                }
                torn
            });
            let mut table = GestureTable::new(4);
            let groups = AtomicU64::new(0);
            for _ in 0..20_000 {
                let id = groups.load(Ordering::Relaxed) + 1;
                let source = SourceId::live(t3dd_base::noise::saturated_u32_of(id));
                let opened = table.open(
                    None,
                    source,
                    Cow::Borrowed("drag"),
                    (id * 3, 4),
                    true,
                    &groups,
                );
                published.publish(&registry, &table);
                if let Some(opened) = opened {
                    table.close(opened);
                }
                published.publish(&registry, &table);
            }
            drop(writing_done);
            reader.join().unwrap_or(u32::MAX)
        });
        assert_eq!(torn, 0);
        Ok(())
    }

    /// A registry whose global queue and outbound queue hold their least places.
    fn least_registry() -> Result<Registry, crate::error::RegistrationError> {
        let mut values = crate::tests::settings();
        crate::tests::least_queues(&mut values);
        crate::tests::registry_with(&values, crate::tests::host(true), |_| Ok(()))
    }

    /// Plays `body` on a pass of node S2 of `registry` begun on `waiting`, past no deadline.
    fn with_pass(
        registry: &Registry,
        waiting: &mut VecDeque<Box<Envelope>>,
        body: impl FnOnce(&mut ServicePass<'_>),
    ) -> Outcome {
        let limits = PlayLimits::with_rules(crate::tests::STEPS_NONZERO);
        let mut lent = crate::tests::TestWorld::lent(&limits);
        let mut steps = crate::history::NoDocuments;
        let mut ids = IdSource::new(t3dd_base::SessionSeed(1), 0)?;
        let mut pass = ServicePass::start(
            registry,
            GlobalInput {
                lent: &mut lent,
                steps: &mut steps,
                tick: TickIndex(0),
                waiting,
                ids: &mut ids,
                record: None,
                budget: None,
            },
            false,
        );
        body(&mut pass);
        Ok(())
    }

    #[test]
    fn element_begun_has_a_place_for_its_answer() -> Outcome {
        let registry = least_registry()?;
        let room = registry.global_queue.capacity();
        // The table at its reserve, one place left out: what a reader leaves when it takes
        // an answer during a pass.
        let mut waiting = VecDeque::with_capacity(room);
        while waiting.len() < room {
            waiting.push_back(crate::tests::filler());
        }
        while registry.outbound.push(crate::tests::filler()).is_ok() {}
        registry.take_outbound().ok_or("a place made")?;
        let mut counted = 0;
        let mut after = 0;
        with_pass(&registry, &mut waiting, |pass| {
            // The look gives the table to the place left out, the outbound queue full again;
            // another track then tries to take a place out before the answer is deposited.
            let other = crate::tests::filler();
            let answer = crate::tests::filler();
            counted = t3dd_base::test_support::allocations_of!(|| {
                if pass.may_begin() {
                    let _ = registry.outbound.push(other);
                    put_out(&registry, pass.waiting, answer, &mut pass.woke);
                }
            });
            after = pass.waiting.len();
        })?;
        assert_eq!(counted, 0, "the table never grows past its reserve");
        assert!(after <= room);
        Ok(())
    }
}
