//! The registry (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.2, §4): what the modules present in the project
//! put in it at their step `declare`, frozen before the first frame, with its catalogue
//! cached once. The directory of every module of the engine lets it answer `module_absent`
//! without linking an absent module. Switching a module on or off changes only the state the
//! gate reads, never the catalogue.

use core::any::{Any, TypeId};
use core::num::NonZeroUsize;
use core::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence,
};
use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwapOption;
use t3dd_alloc::CacheAligned;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{
    HostKind, HostProfile, KnownModule, ModuleName, MonotonicClock, NS_PER_MS, Nanos, SessionSeed,
    TickIndex, TrackId,
};
use t3dd_collections::{
    AtomicBitSet, AtomicBits, BoundedQueue, ContentHash, FastMap, FastSet, NameId, SequencedRing,
    WORD_BITS, WordOnes, bit_place,
};

use crate::catalog::{self, Catalog, CatalogBytes, CatalogEntry, CatalogRef};
use crate::codes;
use crate::decl::{
    Capabilities, CommandDecl, CommandId, CommandRef, CommandSet, Effect, Entry, LENT_TRACKS_MOST,
    PlayKind, Scope, WayBack,
};
use crate::envelope::Envelope;
use crate::error::{CommandError, RegistrationError, built, refused};
use crate::events::{EventHub, TopicId};
use crate::gate::Confirmations;
use crate::grammar::{
    self, ceded_owner, check_command_name, check_topic_name, domain_of, is_core_domain,
    is_tool_domain, reserved_owner,
};
use crate::jobs::{BackgroundRunner, JobTable};
use crate::persist::{MemoryStorage, StorageBackend};
use crate::play::{PlayLimits, PublishedPlayers, TimeBase, TimeBaseName};
use crate::record::CallRecordEntry;
use crate::search::SearchIndex;
use crate::settings::{CommandSettingsChanged, CommandSettingsValues, LiveSettings};
use crate::value::ValueSlots;
use t3dd_reflect::{Reflect, Reflected, TypeDesc, value_as};

/// Which output of the preparation of a shipped game this host is (DEC-113): the type of the
/// foundation, under the name the registry gives it.
pub use t3dd_base::ShippedOutput;

/// What the host tells the registry when it builds it: its kind and profile, the output of
/// its preparation, its capabilities, whether its calling thread may wait (false on the main
/// thread of a browser; injected, never read from the settings here), the seed of the
/// session, and the rate of steps of its tracks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HostFacts {
    /// The kind of host.
    pub kind: HostKind,
    /// Its profile.
    pub profile: HostProfile,
    /// The output of its preparation.
    pub output: ShippedOutput,
    /// What it can do (no window, no GPU in a headless host): the set the registry starts
    /// with, which node S3 then sets again as modules are installed and stopped
    /// (`Registry::set_capabilities`).
    pub capabilities: Capabilities,
    /// The fact `host.caller_may_wait`: when false, every bounded wait is a null wait.
    pub caller_may_wait: bool,
    /// The seed of the identities created by commands (`id.session_seed`).
    pub session_seed: SessionSeed,
    /// The steps per second of a new track (`frame.sim.rate_hz`).
    pub steps_per_second: u32,
    /// The fingerprint of the project the host runs: a checkpoint of another project's
    /// state never resumes.
    pub project_fingerprint: u64,
}

/// Who owns a domain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DomainOwner {
    /// The foundation or the tool.
    Core,
    /// A module present, by its rank.
    Module(u16),
}

/// A module present in the registry, and what the gate reads of it: whether it is on, whether
/// it starts, whether it waits blocked (`MODULE_ON`, `MODULE_STARTING`, `MODULE_BLOCKED`), with
/// what it misses.
pub(crate) struct ModuleState {
    pub(crate) name: &'static str,
    pub(crate) flags: AtomicU8,
    /// What it misses while it waits blocked: the raw number of the name, plus one; 0 when the
    /// name is unknown, or the module not blocked. Written before the bit is raised.
    blocked_on: AtomicU32,
    /// The capabilities the module gives once on, as its declarations say them
    /// (`Registry::set_module_capabilities`): a command of it allowed while it is not on is never
    /// refused for one of them, the module answering for its own state.
    gives: AtomicU16,
}

/// What the gate reads of a module present.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Standing {
    /// On: its state is in the world.
    On,
    /// Asked on, it is prepared or installed: its state is not in the world yet.
    Starting,
    /// Asked on, it waits blocked, missing what is named when the name is known.
    Blocked(Option<&'static str>),
    /// Off.
    Off,
}

/// What a module present that is not on is doing, as the host tells the gate
/// (`Registry::set_module_waiting`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModuleWait {
    /// Nothing: off, or on.
    Nothing,
    /// Asked on, it starts: prepared, then installed.
    Starting,
    /// Asked on, it waits blocked, missing the name given — `None` when the table of names
    /// refused it.
    Blocked(Option<NameId>),
}

/// Fixed (format): the bit of `ModuleState::flags` that says the module is on, its state in the
/// world.
const MODULE_ON: u8 = 1;
/// Fixed (format): the bit that says the module waits blocked, asked on and missing what it
/// needs: the gate says so, not that it is off.
const MODULE_BLOCKED: u8 = 1 << 1;
/// Fixed (format): the bit that says the module starts, asked on: the gate says so, not that it
/// is off.
const MODULE_STARTING: u8 = 1 << 2;

impl ModuleState {
    /// What the gate reads of it: one load, and one more for what a module blocked misses.
    pub(crate) fn standing(&self) -> Standing {
        let flags = self.flags.load(Ordering::Acquire);
        if flags & MODULE_ON != 0 {
            Standing::On
        } else if flags & MODULE_STARTING != 0 {
            Standing::Starting
        } else if flags & MODULE_BLOCKED != 0 {
            let missing = self
                .blocked_on
                .load(Ordering::Acquire)
                .checked_sub(1)
                .and_then(NameId::from_raw)
                .map(NameId::text);
            Standing::Blocked(missing)
        } else {
            Standing::Off
        }
    }

    /// The capabilities the module gives once on.
    pub(crate) fn gives(&self) -> Capabilities {
        Capabilities::of_bits(self.gives.load(Ordering::Acquire))
    }

    /// Whether the module is on, its state in the world.
    fn on(&self) -> bool {
        self.flags.load(Ordering::Acquire) & MODULE_ON != 0
    }

    /// Raises or lowers `bit`.
    fn set(&self, bit: u8, up: bool) {
        if up {
            self.flags.fetch_or(bit, Ordering::AcqRel);
        } else {
            self.flags.fetch_and(!bit, Ordering::AcqRel);
        }
    }
}

/// One command of the frozen registry.
pub(crate) struct Command {
    pub(crate) decl: &'static CommandDecl,
    pub(crate) module: Option<u16>,
    /// The generation of the catalogue it appeared in.
    pub(crate) generation: u64,
    /// For a command whose end is an event: its topics, found at the freeze.
    pub(crate) ending: Option<EndingTopics>,
    /// Whether its arguments bear a bound somewhere (`t3dd_reflect::holds_bounds`), read at
    /// the freeze: typed arguments of a command that bears none are not walked at the gate.
    pub(crate) args_bounded: bool,
    /// The places of its arguments (`ValueText`, `ArgsText`): empty for almost every command.
    pub(crate) places: ValueSlots,
    /// The places of its result.
    pub(crate) result_places: ValueSlots,
    /// The ranks of the arguments `lends_tracks` names, in its order.
    pub(crate) lent_ranks: [Option<usize>; LENT_TRACKS_MOST],
    /// Whether it plays on the track of the program (`RegistryBuilder::program_track`): a command
    /// of a track, of a set of the program.
    pub(crate) of_program: bool,
}

#[cfg(test)]
std::thread_local! {
    /// For the tests: the arguments read for the tracks a call needs the worlds of, on this
    /// thread.
    pub(crate) static LENT_READS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

impl Command {
    /// The tracks the arguments `args` of this command name in its `lends_tracks`, in its
    /// order; `None` past them. A number that names no track is refused `not_found`, as an
    /// unknown track.
    pub(crate) fn lent_tracks(
        &self,
        args: &dyn Reflect,
    ) -> Result<[Option<TrackId>; LENT_TRACKS_MOST], CommandError> {
        let mut tracks = [None; LENT_TRACKS_MOST];
        for (track, rank) in tracks.iter_mut().zip(self.lent_ranks) {
            let Some(rank) = rank else {
                break;
            };
            #[cfg(test)]
            LENT_READS.with(|reads| reads.set(reads.get() + 1));
            let field = args.field(rank).ok_or_else(crate::gate::internal)?;
            let number = match (value_as::<u32>(field), value_as::<Option<u32>>(field)) {
                (Some(number), _) => *number,
                (None, Some(number)) => number.unwrap_or(u32::from(TrackId::MAIN.to_raw())),
                (None, None) => return Err(crate::gate::internal()),
            };
            let raw = u16::try_from(number).map_err(|_| unnamed_track(number))?;
            *track = Some(TrackId::from_raw(raw));
        }
        Ok(tracks)
    }
}

/// A number that names no track: past the numbers of the tracks.
fn unnamed_track(number: u32) -> CommandError {
    CommandError::new(
        codes::NOT_FOUND,
        t3dd_base::message!("no track {track} is open", track = number; hint_command = "frame.track.list"),
    )
}

/// Whether `desc`, the type of an argument, holds the number of a track: `u32`, or an
/// optional one (absent: the main track).
fn holds_a_track(desc: &TypeDesc) -> bool {
    desc.same_type(<u32 as Reflected>::TYPE_DESC)
        || desc.same_type(<Option<u32> as Reflected>::TYPE_DESC)
}

/// The topics of the end of a command whose end is an event, found at the freeze.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EndingTopics {
    /// The topic that says the request is applied.
    pub(crate) done: TopicId,
    /// The topic that says it failed, when it can.
    pub(crate) failed: Option<TopicId>,
}

/// The table of the tracks: a lock-free table that only grows, indexed by the number of the
/// track; each segment is twice the previous one. Written when a track is born, in the
/// service lot; read by the producers of calls without a lock.
pub(crate) struct TrackSlots<T> {
    segments: [OnceLock<Box<[OnceLock<T>]>>; TRACK_SEGMENTS],
}

/// Fixed (structure): the words of `Registry::tracks_want_room` (one bit for every number of a
/// track) a bit of `Registry::room_groups` stands for, so that one word of groups covers them
/// all.
const ROOM_GROUP_WORDS: usize = TrackId::NUMBERS.div_ceil(WORD_BITS).div_ceil(WORD_BITS);

/// The bit of `Registry::room_groups` that stands for the word `word` of
/// `Registry::tracks_want_room`.
pub(crate) fn room_group_bit(word: usize) -> u64 {
    1 << (word / ROOM_GROUP_WORDS)
}

/// Fixed (structure): the segments of the table of tracks, each twice the one before: one
/// more than the bits of a `TrackId`, enough for every number of a track.
const TRACK_SEGMENTS: usize = TrackId::NUMBERS.ilog2() as usize + 1;

/// Fixed (structure): no sleeper due, the step of the sleepers of a track at its birth and
/// once its boundary raised it, and the state of a place of job that sleeps until no step
/// (`JobSlot::asleep_until`).
pub(crate) const NO_SLEEPER_DUE: u64 = u64::MAX;

/// Fixed (structure): no replay of `script.run` holds the track (`TrackInbound::replay_hold`).
pub(crate) const NO_REPLAY_HOLD: u64 = u64::MAX;

impl<T> TrackSlots<T> {
    fn new() -> Self {
        Self {
            segments: core::array::from_fn(|_| OnceLock::new()),
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        let (segment, offset) = t3dd_collections::doubling_segment(index, 1);
        self.segments.get(segment)?.get()?.get(offset)?.get()
    }

    /// Every slot written, in the order of the numbers.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> {
        self.segments
            .iter()
            .filter_map(OnceLock::get)
            .flat_map(|slots| slots.iter().filter_map(OnceLock::get))
    }

    /// The number of every slot written, in their order: a place never opened between two others
    /// is passed over, never counted.
    pub(crate) fn numbers(&self) -> impl Iterator<Item = usize> {
        self.segments
            .iter()
            .enumerate()
            .flat_map(|(segment, slots)| {
                // The segments before hold one place less than this one.
                let first = (1_usize << segment) - 1;
                slots
                    .get()
                    .into_iter()
                    .flat_map(|slots| slots.iter().enumerate())
                    .filter_map(move |(offset, slot)| slot.get().map(|_| first + offset))
            })
    }

    pub(crate) fn get_or_init(&self, index: usize, init: impl FnOnce() -> T) -> Option<&T> {
        let (segment, offset) = t3dd_collections::doubling_segment(index, 1);
        let slots = self
            .segments
            .get(segment)?
            .get_or_init(|| (0..1_usize << segment).map(|_| OnceLock::new()).collect());
        Some(slots.get(offset)?.get_or_init(init))
    }
}

/// What the producers of calls reach of a track: its inbound queue, and the players it
/// publishes.
pub(crate) struct TrackInbound {
    pub(crate) inbound: BoundedQueue<Box<Envelope>>,
    /// The places `inbound` was made with, at the first opening of the place, written once:
    /// a track opened again keeps its queue, and the tables it sizes follow these places.
    pub(crate) places: NonZeroUsize,
    /// The state of the table of the track at this place, in one word: its generation, shifted
    /// by one, and whether it is open, the lowest bit (`generation << 1 | open`). The generation
    /// is one more at each opening (`open_inbound`), never back; the first opening is 1, so 0 is
    /// a generation no table ever has. One word, so that the generation and the state are read,
    /// and changed, in one step: a closing made later in the name of a track closes only its own
    /// generation, by one exchange (`close_in_generation`), never a track born at the same place
    /// since — as the key of a slot map (https://docs.rs/slotmap/1.0.3). On 63 bits the
    /// generation never wraps: a place opened a billion times a second would take nearly three
    /// centuries to.
    pub(crate) state: AtomicU64,
    /// How many emptyings of the queue in the name of a closed table (`Registry::answer_left`),
    /// and deposits of changes of players dated for a group (`TrackInbound::enter_deposit`), are
    /// under way: raised before each looks at the table, lowered after it. While the table is
    /// open, its boundary is the one consumer of the queue (the stop of the host, the order of
    /// the calls of a source): an emptying never pops once a later generation opens, and a
    /// deposit never pushes a change of the generation before once its queue is emptied. With
    /// `opening`, the two sides of that exclusion (`open_inbound`).
    pub(crate) answering: AtomicU32,
    /// Up while an opening empties the queue before it opens the next generation: an emptying
    /// that sees it leaves the queue to the opening.
    pub(crate) opening: AtomicBool,
    pub(crate) players: PublishedPlayers,
    /// The changes of players dated for a group the track has still to apply (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md
    /// , §5): made with the places of its players, at the
    /// first opening of the place, as `players`.
    #[cfg(feature = "paired-tracks")]
    pub(crate) dated_changes: crate::play::DatedChanges,
    pub(crate) gestures: crate::boundary::PublishedGestures,
    pub(crate) next_tick: AtomicU64,
    /// One past the step the track stands paused at, 0 when it was never paused or a call resumed
    /// it: what makes the line of a replay recorded one step after a pause due on a track that
    /// stands paused (`ScriptRun::step_now`). Written by the holder of the boundary
    /// (`track_paused_at`, `track_resumed`), read off the frame.
    pub(crate) paused_past: AtomicU64,
    /// The first step of the track no lot of steps planned yet: written by the loop at each lot
    /// of steps it plans (`Registry::plan_steps`), before it reads `replay_hold`; read by the
    /// first turn of a replay of `script.run`, after it wrote its hold, as the start of that
    /// replay (`Registry::planned_next`). 0 at each opening of the table.
    pub(crate) planned_next: AtomicU64,
    /// The first step of the track a replay of `script.run` still owes a line to: no lot plans
    /// it (`Registry::plan_steps`). `NO_REPLAY_HOLD` while no replay holds the track. Written
    /// by the jobs of the replays alone, under the lock of their inboxes: the smallest of their
    /// holds (`Registry::hold_for_replay`).
    pub(crate) replay_hold: AtomicU64,
    /// The bytes of the histories the track holds, published by its node S5: the process
    /// total is their sum (`history.max_total_bytes`).
    pub(crate) history_bytes: AtomicU64,
    /// The delay advised with `busy` for a call of the track, in milliseconds: published by
    /// its node 1 from the budget of the version applied to its world when it changes, read
    /// by the gate when its queue is full.
    pub(crate) retry_after_ms: AtomicU64,
    /// A wake of the service is asked for what entered the queue the boundary of the track
    /// reads, or for what the lot of the track left, since that boundary last began to read:
    /// raised by the one that wakes (a deposit, an end of a job of the track, or what its
    /// boundary or its node 2 leaves), lowered just before the read
    /// (`calls_about_to_be_read`). One wake at most between two reads, whatever the number
    /// of those.
    pub(crate) wake_asked: AtomicBool,
    /// The word of `Registry::tracks_want_room` that holds the bit of the track, and that bit:
    /// up while answers its boundary or its node 2 left wait for room in the outbound queue.
    /// The waiting answers are in the table of the track, in its world; this bit alone says
    /// they wait. A track asleep or in pause wakes for it through its mark, as for a call
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A43.3).
    pub(crate) room_bit: (usize, u64),
    /// The boundary of the track left its table full, answers waiting in it for room in the
    /// outbound queue: the calls in its queue cannot be read until a take of an envelope frees
    /// a place, which wakes the track by its bit of `Registry::tracks_want_room`. While it is
    /// up, those calls keep the track neither awake nor in a lot of no step
    /// (`Registry::calls_waiting`), and a deposit asks for no wake (`wake_for_deposit`).
    /// Written by the boundary of the track alone, when it changes (`boundary_ended`); lowered
    /// at the closing and at the opening of the track.
    pub(crate) table_full: AtomicBool,
    /// The number of the last pass of node S2 in which a call left waiting needs the world of
    /// the track: in that pass, a later call that needs it waits behind. Kept on the track
    /// rather than in a list of node S2, so that a look costs one read and nothing is cleared
    /// from a pass to the next. Read and written by node S2 alone; 0: none ever.
    pub(crate) lend_awaited_at: AtomicU64,
    /// Reads node 2 finished wait for room in the table of reads of the track: raised by node 2
    /// as it leaves one there, before it asks for room (`reads_ended`); lowered by the boundary
    /// that takes them, and at the closing and at the opening of the track. Read by an end put
    /// out off the boundary that lowers the bit of room the track shares (`room_came_for`), to
    /// ask the lot those reads would have had, and none for a table of reads empty.
    pub(crate) reads_wait_room: AtomicBool,
    /// The jobs whose end found the queue of the track full, asleep until its boundary has
    /// read the queue and made room: filled by their workers, emptied by the end of that
    /// boundary alone (`wake_ends_waiting_room`), never by another track. A place per job of
    /// the table, reserved with the place of the track, never at a boundary.
    pub(crate) ends_waiting_room: BoundedQueue<crate::ids::JobId>,
    /// No arrival of `sleepers_arrived` is due before this step: `NO_SLEEPER_DUE` when none
    /// waits. Lowered by the job that sleeps (`Registry::sleep_until`), after its deposit or
    /// after it found its place listed; raised only by the boundary of the track, by an
    /// exchange, before it takes the arrivals (`Registry::wake_due_sleepers`), so that a
    /// boundary before it takes none.
    pub(crate) sleepers_due: AtomicU64,
    /// The places of jobs that slept until a step of the track since its boundary last took
    /// them: filled by the jobs that sleep, emptied by the boundary of the track alone, into
    /// its heap of sleepers (`TrackCommands`). A place per place of job, reserved with the
    /// place of the track, never at a boundary: a place has one arrival at most here, so that
    /// it is never full.
    pub(crate) sleepers_arrived: BoundedQueue<u32>,
    /// A bit per place of job: up while `sleepers_arrived` holds an arrival of that place.
    /// Raised by the job that sleeps (`raise`, a `fetch_or`, `SeqCst`), which deposits only
    /// when it raised it; lowered only by the boundary of the track, as it takes the arrival
    /// out (`lower`, a `fetch_and`, `SeqCst`).
    /// Neither the end of the job nor the taking of its place touches it: the arrival is the
    /// place's, and the boundary that takes it reads the state of the place then.
    pub(crate) sleepers_listed: AtomicBitSet,
    /// The reader of the record of the track, published at each opening with the number of
    /// its ring; read by the gate and the commands of the session by one load, without a
    /// lock, never by a frame.
    pub(crate) record: crate::record::PublishedRecord,
    /// The own wake of the track (`Registry::set_track_waker`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): called in
    /// place of the wake of the service by all that goes through the mark of the track. Set once
    /// for the life of the registry; none, the track wakes the service as before.
    pub(crate) own_waker: OnceLock<Box<dyn ServiceWaker>>,
    /// The number of the thread that set `own_waker`, the holder of the track
    /// (`crate::events::thread_number`): what it does on its own thread wakes nothing, it plays
    /// its boundary at its own turn. 0 while no own wake is set.
    pub(crate) holder: AtomicU64,
    /// The spare envelopes of the answers the boundary of the track holds
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    /// §3.7.1): a call held there moves into one (`Envelope::hand_over_into`), so that its
    /// boundary never allocates. Made full at each opening that asks places for answers held, of
    /// as many places, for that table alone (`TrackCommands::spares`); none for a table without
    /// any. Topped up by the gate for each call it admits, off every frame. Lock-free on both
    /// sides: the gates push, the boundary pops.
    pub(crate) spare_envelopes: arc_swap::ArcSwapOption<crate::boundary::SpareEnvelopes>,
    /// How many spare envelopes the gate keeps ready: the places for answers held of the table
    /// opened last; 0 for a track that holds none, whose calls read this word only.
    pub(crate) spares_wanted: AtomicUsize,
    /// The rank of the command of the call its boundary held last (`CommandId`), or
    /// [`NO_HELD_COMMAND`]: the gate takes a spare of that command first from what a source
    /// gave back (`EnvelopeReserve::spare`), its boxes whole.
    pub(crate) held_command: AtomicU32,
}

/// Fixed (format): `TrackInbound::held_command` before any call held.
pub(crate) const NO_HELD_COMMAND: u32 = u32::MAX;

/// Fixed (format): the bit of `TrackInbound::state` that says the table open.
pub(crate) const TABLE_OPEN: u64 = 1;

/// The generation a word of `TrackInbound::state` holds.
#[inline]
pub(crate) const fn generation_of(state: u64) -> u64 {
    state >> 1
}

/// Whether a word of `TrackInbound::state` says the table open.
#[inline]
pub(crate) const fn is_open(state: u64) -> bool {
    state & TABLE_OPEN != 0
}

/// The word of `TrackInbound::state` of the generation `generation`, open or closed.
#[inline]
pub(crate) const fn state_of(generation: u64, open: bool) -> u64 {
    generation << 1 | if open { TABLE_OPEN } else { 0 }
}

impl TrackInbound {
    /// The state of the table, its generation and whether it is open, in one acquired read: what
    /// was published with it is seen.
    pub(crate) fn state(&self) -> u64 {
        self.state.load(Ordering::Acquire)
    }

    /// The generation of the table of the track at this place.
    pub(crate) fn generation(&self) -> u64 {
        generation_of(self.state())
    }

    /// A deposit of a change of players dated for a group enters, before it reads the table:
    /// counted in flight (`answering`), then the flag of an opening read, both in one total
    /// order with the opening, which raises its flag then reads the count. Whether it may go
    /// on: an opening under way refuses it, its count let go.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn enter_deposit(&self) -> bool {
        self.answering.fetch_add(1, Ordering::SeqCst);
        if self.opening.load(Ordering::SeqCst) {
            self.leave_answering();
            return false;
        }
        true
    }

    /// The boundary of the table of the generation `generation` enters, to take the changes of
    /// players dated for a group from the queue: counted (`answering`) as a deposit is, then the
    /// flag of an opening and the generation read, in the same total order with the opening.
    /// Whether it may take: an opening under way, or a table the place no longer holds, refuses
    /// it, its count let go. While it takes, an opening waits for it.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn enter_take(&self, generation: u64) -> bool {
        if !self.enter_deposit() {
            return false;
        }
        if self.generation() != generation {
            self.leave_answering();
            return false;
        }
        true
    }

    /// A deposit, or a boundary that takes, entered and leaves.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn leave_answering(&self) {
        self.answering.fetch_sub(1, Ordering::SeqCst);
    }

    /// Whether this thread holds the track (`own_waker`): one relaxed read, enough, since only
    /// the holder wrote its own number there.
    fn held_here(&self) -> bool {
        self.holder.load(Ordering::Relaxed) == crate::events::thread_number()
    }
}

/// One place of a local source (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): made
/// at the freeze as a few words; its queues and its wake are made at its first opening, never
/// before, so that a host without a local source pays the index only. No lock on any path.
pub(crate) struct LocalPlace {
    /// Its state, in one word: its generation, shifted by two, whether an opening holds it
    /// (`PLACE_OPENING`), and whether a source holds it (`PLACE_OPEN`). The generation is one
    /// more at each opening, never back: an answer of a generation ended is let go, never given
    /// to the next holder of the place. An opening takes the place by one exchange, from a
    /// state with neither bit, before anything else.
    pub(crate) state: AtomicU64,
    /// The places of answers taken, and the generation they are taken in, in one word
    /// (`taken_word`): those the calls of its source still promise, and the answers in its
    /// queue. Taken at the gate, compared to `capacity`; given back by a read of the source, and
    /// by an answer that promises no more; every exchange fails when the generation changed, so
    /// that a place of an ended generation is never given back to the next.
    pub(crate) taken: AtomicU64,
    /// `command.local.answers_capacity` as its opening read it.
    pub(crate) capacity: AtomicU32,
    /// A wake asked since its source last read: one wake at most between two reads.
    pub(crate) wake_asked: AtomicBool,
    /// The number of the thread that reads it (`crate::events::thread_number`), 0 until its first
    /// read: an answer sent on that thread wakes nothing, its reader reads at its own turn.
    pub(crate) reader: AtomicU64,
    /// The origin of its source, by its rank, for `command.status`.
    pub(crate) origin: AtomicU8,
    /// The answers that came without a place, kept in its overflow: a path of the registry that
    /// did not reserve.
    pub(crate) unplaced: AtomicU64,
    /// The counts of the reserve of envelopes of its source, as the source published them last
    /// (`CallSource::reserve_counts`): kept, hits, misses, dropped. Written by the source alone.
    pub(crate) reserve: [AtomicU64; RESERVE_COUNTS],
    /// Its queues: made at its first opening, made again only at an opening whose capacity is
    /// greater (the count `taken` holds a smaller one); read by one load, without a lock.
    pub(crate) files: ArcSwapOption<LocalFiles>,
    /// The queues a `close` emptied and took away, kept for the next opening, which alone reads
    /// them, holding the place (`PLACE_OPENING`): never where a sender pushes, so that after a
    /// close the place has no queues and every sender late lets its answer go
    /// (`local_answer_late`).
    pub(crate) spare: ArcSwapOption<LocalFiles>,
    /// What wakes its source: set at an opening, taken away at its close.
    pub(crate) waker: ArcSwapOption<Box<dyn ServiceWaker>>,
    /// Its last source was let go without its close: the next opening ends what it left, and
    /// counts its answers never read.
    pub(crate) abandoned: AtomicBool,
    /// The tracks a source let go without its close played on (`CallSource::played_on`), until what
    /// it left is ended.
    pub(crate) played_on: std::sync::Mutex<Vec<(TrackId, u64)>>,
    /// The next number of a game action of its source, kept from one source to the next, which has the
    /// same number: a mark of the first that comes late lets go nothing of the second.
    pub(crate) play_seq: AtomicU32,
    /// For the tests: the reads of its state by `send_local`, which prove an answer finds its
    /// place without a walk.
    #[cfg(test)]
    pub(crate) state_reads: AtomicU64,
}

/// Fixed (structure): the counts of the reserve of envelopes a local source publishes in its
/// place: kept, hits, misses, dropped.
pub(crate) const RESERVE_COUNTS: usize = 4;

/// Fixed (format): the bit of `LocalPlace::state` that says a source holds the place.
pub(crate) const PLACE_OPEN: u64 = 1;
/// Fixed (format): the bit of `LocalPlace::state` that says an opening takes the place.
pub(crate) const PLACE_OPENING: u64 = 1 << 1;

/// The word of `LocalPlace::state` of the generation `generation`, open or not.
pub(crate) const fn place_state(generation: u64, open: bool) -> u64 {
    generation << 2 | if open { PLACE_OPEN } else { 0 }
}

/// The generation a word of `LocalPlace::state` holds.
pub(crate) const fn place_generation(state: u64) -> u64 {
    state >> 2
}

/// Fixed (format): the bits of the count in a word of `LocalPlace::taken`.
const TAKEN_COUNT: u64 = u32::MAX as u64;

/// The word of `LocalPlace::taken` (and of `DatedChanges::taken`, the places of the changes of
/// players dated for a track) of `count` places in the generation `generation`: its low 32 bits
/// above the count (a place opened four billion times would see an old generation again).
pub(crate) const fn taken_word(generation: u64, count: u32) -> u64 {
    (generation & TAKEN_COUNT) << 32 | count as u64
}

/// The count of places a word of `LocalPlace::taken` holds, whatever its generation.
pub(crate) const fn taken_count(word: u64) -> u32 {
    (word & TAKEN_COUNT) as u32
}

/// The queues of a place of a local source.
pub(crate) struct LocalFiles {
    /// Its answers, each in a place taken for it: never full at a push of an answer that holds
    /// one.
    pub(crate) answers: BoundedQueue<Box<Envelope>>,
    /// The answers that came without a place, read after `answers`, as many at most.
    pub(crate) overflow: BoundedQueue<Box<Envelope>>,
}

impl LocalPlace {
    /// A place of no source, its queues not made.
    fn new() -> Self {
        Self {
            state: AtomicU64::new(place_state(0, false)),
            taken: AtomicU64::new(taken_word(0, 0)),
            capacity: AtomicU32::new(0),
            wake_asked: AtomicBool::new(false),
            reader: AtomicU64::new(0),
            origin: AtomicU8::new(0),
            unplaced: AtomicU64::new(0),
            reserve: Default::default(),
            files: ArcSwapOption::empty(),
            spare: ArcSwapOption::empty(),
            waker: ArcSwapOption::empty(),
            abandoned: AtomicBool::new(false),
            played_on: std::sync::Mutex::default(),
            play_seq: AtomicU32::new(0),
            #[cfg(test)]
            state_reads: AtomicU64::new(0),
        }
    }

    /// Whether a source holds the place: one read.
    pub(crate) fn is_held(&self) -> bool {
        self.state.load(Ordering::Acquire) & PLACE_OPEN != 0
    }

    /// The places of answers taken now, whatever their generation.
    pub(crate) fn held(&self) -> u32 {
        taken_count(self.taken.load(Ordering::Acquire))
    }

    /// Takes `count` places of answers in the generation `generation`, when they hold under its
    /// capacity (`take_places`).
    pub(crate) fn reserve_places(&self, generation: u64, count: u32) -> bool {
        take_places(
            &self.taken,
            generation,
            self.capacity.load(Ordering::Relaxed),
            count,
        )
    }

    /// Gives `count` places of the generation `generation` back (`give_places`).
    pub(crate) fn give_places_back(&self, generation: u64, count: u32) {
        give_places(&self.taken, generation, count);
    }

    /// Closes the place in the generation `generation`, by one exchange: its wake taken away, so
    /// that nothing wakes a source gone. Nothing when the place is no longer of that generation.
    pub(crate) fn close_in(&self, generation: u64) {
        if self
            .state
            .compare_exchange(
                place_state(generation, true),
                place_state(generation, false),
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            self.waker.store(None);
        }
    }
}

/// The places of the local sources (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1), each alone
/// on its line of cache (a sender of one never writes the line of another), and the places a
/// source let go without its close left with things to end (`left`, a bit per place): the next
/// sorting of events, or the next opening of the place, ends them. Shared with each local source,
/// whose drop gives its place back.
pub(crate) struct LocalPlaces {
    places: Box<[CacheAligned<LocalPlace>]>,
    /// A bit per place whose source was let go without its close: its subscriptions and its calls
    /// waiting for a person are still to end. Raised by the drop, before the place is given back;
    /// lowered by the one that ends them, holding the place (`PLACE_OPENING`).
    pub(crate) left: AtomicU64,
}

impl LocalPlaces {
    /// `count` places of no source.
    fn new(count: u32) -> Self {
        Self {
            places: (0..count)
                .map(|_| CacheAligned(LocalPlace::new()))
                .collect(),
            left: AtomicU64::new(0),
        }
    }

    /// The place `place`.
    pub(crate) fn get(&self, place: usize) -> Option<&LocalPlace> {
        self.places.get(place).map(|aligned| &aligned.0)
    }

    /// Every place, in the order of their numbers.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &LocalPlace> {
        self.places.iter().map(|aligned| &aligned.0)
    }

    /// The count of places.
    pub(crate) fn len(&self) -> usize {
        self.places.len()
    }
}

/// The atomic word of the places of answers of a local source and their generation, as the
/// protocol of its places is written over: the hardware's in the engine, the model checker's in
/// its test, which runs this very code (`take_places`, `give_places`).
pub(crate) trait PlaceCount {
    /// The word.
    fn load(&self, order: Ordering) -> u64;
    /// One exchange of the word, which may fail without cause.
    fn compare_exchange_weak(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64>;
}

impl PlaceCount for AtomicU64 {
    fn load(&self, order: Ordering) -> u64 {
        AtomicU64::load(self, order)
    }

    fn compare_exchange_weak(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64> {
        AtomicU64::compare_exchange_weak(self, current, new, success, failure)
    }
}

/// Changes the count of `taken` by `change` while its generation is `generation`: one exchange,
/// tried again only when another thread moved the word between; nothing when the generation
/// changed or `change` refuses the count. Whether it changed it. The generation and the count in
/// one word, as the tag of a pointer against reuse: a place given back late never lands in the
/// count of the next generation.
fn update_places<C: PlaceCount>(
    taken: &C,
    generation: u64,
    change: impl Fn(u32) -> Option<u32>,
) -> bool {
    let mut word = taken.load(Ordering::Relaxed);
    loop {
        if word & !TAKEN_COUNT != taken_word(generation, 0) {
            return false;
        }
        let Some(next) = change(taken_count(word)) else {
            return false;
        };
        match taken.compare_exchange_weak(
            word,
            taken_word(generation, next),
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(now) => word = now,
        }
    }
}

/// Takes `count` places of `taken` in the generation `generation`, when they hold under `most`
/// (the reservation of a bounded queue by a count of credits, as a semaphore's `try_acquire`). A
/// place is a case of the queue of the source: the count is raised before the deposit, and only
/// a read that took an answer out lowers it for that answer, so that the queue is never full when
/// an answer that holds a place comes.
pub(crate) fn take_places<C: PlaceCount>(
    taken: &C,
    generation: u64,
    most: u32,
    count: u32,
) -> bool {
    update_places(taken, generation, |held| {
        held.checked_add(count).filter(|next| *next <= most)
    })
}

/// Gives `count` places of `taken` back in the generation `generation`: never below zero, never
/// in another generation.
pub(crate) fn give_places<C: PlaceCount>(taken: &C, generation: u64, count: u32) {
    if count > 0 {
        update_places(taken, generation, |held| held.checked_sub(count));
    }
}

/// Counters of the registry, read by `command.status`.
#[derive(Default)]
pub(crate) struct Counters {
    pub(crate) catalog_builds: AtomicU64,
    pub(crate) deferred_by_budget: AtomicU64,
    /// Elements node S2 left for a later pass for want of a place for their answers.
    pub(crate) deferred_by_room: AtomicU64,
    pub(crate) slow_commands: AtomicU64,
    pub(crate) busy_refusals: AtomicU64,
    /// Jobs the runner refused to take again: they stay running, never ended.
    pub(crate) lost_jobs: AtomicU64,
    /// The groups drawn, batches and gestures alike: one number names one group.
    pub(crate) groups: AtomicU64,
    /// The invocations given to jobs started where no caller's source is at hand.
    job_invocations: AtomicU32,
    /// The answers to a local source let go because the generation of its place ended: its
    /// source closed before they came.
    pub(crate) local_answers_late: AtomicU64,
    /// The answers a local source never read, let go at its close, or at the next opening of its
    /// place once it was let go without its close.
    pub(crate) local_answers_unread: AtomicU64,
    /// The answers to a local source let go, the overflow of its place full.
    pub(crate) local_answers_dropped: AtomicU64,
}

impl Counters {
    /// The rank, among the invocations of the engine, of the next job started where no caller's
    /// source is at hand: never 0, which is no call (`InvocationId::NONE`), past the last
    /// number of 32 bits included.
    pub(crate) fn next_job_invocation(&self) -> u32 {
        let next = || {
            self.job_invocations
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(1)
        };
        match next() {
            0 => next(),
            seq => seq,
        }
    }
}

/// The registry, frozen; its catalogue built once.
///
/// Its end does inputs and outputs: its folder of checkpoints, when it holds none, is
/// erased with its lock file, at once, on the thread that drops it. The host drops it off a
/// frame (at its own end, or when it replaces it), never on the thread of a frame.
pub struct Registry {
    pub(crate) commands: Box<[Command]>,
    pub(crate) by_name: FastMap<&'static str, CommandId>,
    pub(crate) modules: Box<[ModuleState]>,
    pub(crate) directory: &'static [KnownModule],
    /// The modules whose switch needs the scope `admin` (`RegistryBuilder::admin_switched`):
    /// read by the gate for a command that switches a module, and for no other.
    pub(crate) admin_switched: &'static [ModuleName],
    /// The capabilities in force, as the bits of `Capabilities`: those of the host at the
    /// freeze, then the set node S3 writes at an install or a stop
    /// (`Registry::set_capabilities`). Read by the gate for a command that requires one, and
    /// for no other.
    capabilities: AtomicU16,
    /// The waits of an end gone whose module is still to be told (`EndingAnswer::ended`):
    /// filled by the wait as it goes, however it goes, emptied by the registry off every frame.
    pub(crate) endings_owed: Arc<crate::jobs::EndingsOwed>,
    pub(crate) catalog: Catalog,
    pub(crate) search: SearchIndex,
    pub(crate) live: LiveSettings,
    pub(crate) host: HostFacts,
    /// The name of the project the host runs, as the facade gave it; empty when none was.
    project: Box<str>,
    /// The folder of that project ([`RegistryBuilder::project_folder`]).
    project_folder: Box<str>,
    /// The generation of the catalogue: one more at each reload.
    #[cfg(not(feature = "federation"))]
    pub(crate) generation: u64,
    /// The generation of the catalogue: one more at each reload, and at each inscription or
    /// withdrawal of the commands of a provider (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1); a word read without a lock.
    #[cfg(feature = "federation")]
    pub(crate) generation: AtomicU64,
    /// The federation of the providers outside the host, made at the first declaration of a
    /// provider (`declare_provider`): nothing before, nothing when none is declared.
    #[cfg(feature = "federation")]
    pub(crate) federation: OnceLock<Box<crate::federation::Federation>>,
    /// The federated names of the registry this one replaces, each with the generation it
    /// appeared in and the fingerprint of its entry without texts: a name inscribed again here
    /// with the same entry keeps its generation, and the approval of a person (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
    #[cfg(feature = "federation")]
    pub(crate) federated_before: Box<[crate::federation::NameBefore]>,
    pub(crate) tracks: TrackSlots<TrackInbound>,
    pub(crate) outbound: BoundedQueue<Box<Envelope>>,
    pub(crate) global_queue: BoundedQueue<Box<Envelope>>,
    /// The prepared commands that wait for what a job holds (`Prepared::Later`), in their
    /// order of arrival: prepared again once an end applied at node S2 gave back what a
    /// preparation took (before the next prepared command of the pass, or at its end). Read
    /// by node S2 only; bounded by the capacity of the global queue. They make no lot run.
    pub(crate) later: BoundedQueue<Box<Envelope>>,
    /// The prepared jobs readied whose `pending` waits for room in the outbound queue, in
    /// their order, each kept whole (its place, its job's envelope, what its preparation
    /// handed on): spawned by node S2 once the queue has room. A place per job of the table:
    /// each holds one.
    pub(crate) held_starts: BoundedQueue<crate::jobs::HeldStart>,
    /// The ends of global jobs applied in several slices, going on at the next pass of node
    /// S2, served first at that pass: a place per job of the table, so that one is never lost
    /// to a full global queue. Filled and emptied by node S2 alone, which counts what waits
    /// in it by a mark on each element.
    pub(crate) poses: BoundedQueue<Box<Envelope>>,
    /// The ends of global jobs that found the global queue full, put here by their workers:
    /// a place per job of the table, so that none waits for a lot nobody asks for. Node S2
    /// takes them all at the beginning of each pass, behind the ends it serves first
    /// (`take_ends_from_workers`), and never turns this list. Served before the global queue,
    /// an end may be applied before calls older than it: the order between the end of a job
    /// and a call is not promised, only the order of the calls among themselves.
    pub(crate) ends_from_workers: BoundedQueue<Box<Envelope>>,
    /// Node S2 left something that waits for room in the outbound queue (a start held, an
    /// envelope in its waiting table): written at the end of each of its passes, read by the
    /// entry point when it takes an envelope.
    pub(crate) room_wanted: AtomicBool,
    /// Room was made for what waits for it: node S2 has work. Raised by the entry point,
    /// lowered at the start of a pass of node S2.
    pub(crate) room_made: AtomicBool,
    /// A wake of the service is asked for the work of node S2 (an end of a global job, room
    /// made, a pass cut by its budget) since its last pass began: raised by the one that wakes
    /// (`wake_service`), lowered at the head of each pass of node S2 (`global_pass_begins`), and
    /// by the conductor when it finds it raised without work (`global_wake_taken`). Its own
    /// mark, never the one of the main track: the service lot of the main track serves that
    /// work, never the simulation of that track. One wake at most between two lowerings.
    /// Shared with the waits of an end, whose module told late is work of node S2.
    pub(crate) global_wake_asked: Arc<AtomicBool>,
    /// A bit per track (`TrackInbound::room_bit`): its boundary or its node 2 ended with
    /// answers waiting for room in the outbound queue. Raised by them (`want_room_for`); lowered
    /// by the one that wakes the track for the room made: the take of an envelope, which
    /// exchanges each word raised for zero and visits only the tracks of its bits
    /// (`outbound_room_made`), or the track itself when room came meanwhile; lowered too at
    /// the closing of the track. A word per 64 numbers of a track, all of them reserved with
    /// the registry; a take reads them only through `room_groups`.
    pub(crate) tracks_want_room: AtomicBitSet,
    /// A bit per group of `ROOM_GROUP_WORDS` words of `tracks_want_room`: raised by each track
    /// that raises its bit in one of them, after it (`want_room_for`); exchanged for zero by a
    /// take before it reads their words (`outbound_room_made`). Raised after the bit of the
    /// word, at every raise, before the barrier of the track; lowered only by the exchange of a
    /// take, which then reads the words of its groups (the proof of `want_room_for` needs
    /// both): a take while no track waits reads this word alone.
    pub(crate) room_groups: AtomicBits,
    /// The words of `tracks_want_room` a track born holds a bit in: one more than the word of
    /// the highest number born. Raised at each birth, never lowered.
    pub(crate) room_words: AtomicUsize,
    /// The preparations due again, not played before the deadline of the last pass: played
    /// at the next.
    pub(crate) retry_carried: AtomicBool,
    /// How many commands at the head of `later` the retry the deadline cut has still to
    /// prepare again: the next pass goes on from there, nothing turned.
    pub(crate) retry_left: AtomicUsize,
    /// A newer prepared command held back at the head of the global queue, by a cut retry or
    /// for want of a place for its answer: taken first at the next pass, after the retry. One
    /// place.
    pub(crate) global_front: BoundedQueue<Box<Envelope>>,
    /// The calls that need the worlds of tracks the lot did not lend yet, in their order of
    /// arrival, apart from the global queue: they hold back neither the calls that need none of
    /// their worlds nor the stop of the host (`ServicePass::serve_lends`). As many places as the
    /// global queue; filled and emptied by node S2 alone. They make no lot run: whoever lends
    /// the worlds asks for the lot (`Registry::lends_waiting`).
    pub(crate) lend_waits: BoundedQueue<Box<Envelope>>,
    /// A call of `lend_waits` whose worlds were lent was cut by the budget or for want of a
    /// place for its answer: the next pass serves it. Written by node S2 at the end of its pass.
    pub(crate) lends_carried: AtomicBool,
    /// The place reserved to the stop of the host (`RegistryBuilder::stop_command`): the call
    /// of the stop goes here from the gate, never through the queue of the main track nor
    /// the global queue, which a caller that never reads its answers may fill; node S2 runs it,
    /// with the place of its answer reserved in its waiting table (`STOP_PLACES`), once the
    /// calls before it are served, or held for want of room that persists (`stop_state`). Its
    /// one place taken, another stop goes the way of any call.
    pub(crate) stop_lane: BoundedQueue<Box<Envelope>>,
    /// Where the stop in its place is: `STOP_NONE` (none: the place is free),
    /// `STOP_HELD` (the place taken, it waits for a boundary of the main track that reads the
    /// calls deposited before it), `STOP_RELEASED` (that boundary read them, or could not for
    /// want of room that stays: node S2 runs it after the global calls before it). Taken by
    /// the gate in one exchange from `STOP_NONE`, before it deposits the stop; released by the
    /// boundary of the main track; freed by node S2 once it took the stop out of `stop_lane`.
    pub(crate) stop_state: AtomicU8,
    /// How many envelopes of the global queue, its head included (`global_front`), came
    /// before the stop when the boundary of the main track released it: node S2 runs it once
    /// it took as many, or once their answers find no room for good. Written by that boundary
    /// before it releases the stop, then by node S2.
    pub(crate) stop_ahead: AtomicUsize,
    /// When the blocking ahead of the stop that the last look found is held for good: an
    /// instant of the clock of the registry, `command.stop_wait_max_ms` after the look that
    /// found it or last saw it move; `NO_STOP_DUE` when no blocking is followed;
    /// `STOP_DUE_PASSED` once judged for good. Written by the boundary of the main track while
    /// the stop is held, then by node S2 once released, never both at once: both are lots of
    /// the main track, which runs one lot at a time; the release hands it on. Read by a host
    /// at rest, which sleeps until it at the latest (`stop_due`).
    pub(crate) stop_due: AtomicU64,
    /// How many envelopes the waiting table of node S2 held at the end of its last pass, its
    /// answers waiting for room in the outbound queue: while it holds as many as the global
    /// queue holds calls, a pass begins nothing that leaves an answer, nor the stop of the host
    /// while it holds one more (`STOP_PLACES`), until a take makes room (`room_made`). What
    /// `global_work` reads, so that no lot runs for what no pass could begin. Node S2 alone
    /// writes it (`wait_for_room`).
    pub(crate) global_waiting: AtomicUsize,
    /// The command that stops the host, given by the facade before the freeze: the one that
    /// takes `stop_lane`. None: no command does.
    pub(crate) stop_command: Option<CommandId>,
    /// The track of the program beside the main one (`RegistryBuilder::program_track`), written at
    /// the freeze: none in a game, whose gate reads this word alone.
    pub(crate) program_track: Option<TrackId>,
    /// The number of the last pass of node S2, from 1: what orders the record of the global
    /// commands, where passes may share a step.
    pub(crate) service_passes: AtomicU64,
    /// For each list node S2 serves from its head, what its counts of what waits keep from a
    /// pass to the next, so that a wait over several passes is counted once: for the global
    /// queue, how many of the elements at its head were counted already; for the ends in
    /// slices, the starts held and the commands waiting for a retry, how many of their
    /// elements carry the mark `Envelope::counted`. Read and written by node S2 only.
    pub(crate) left_counted: [AtomicUsize; crate::boundary::LEFT_LISTS],
    /// What wakes the service when work comes for it, a call deposited included
    /// (`set_service_waker`): none by default. Shared with the waits of an end, which wake it
    /// when they go without the registry at hand.
    pub(crate) service_waker: Arc<OnceLock<Box<dyn ServiceWaker>>>,
    /// The reader of the record of the global commands, published with the number of its ring
    /// when the ring is opened (`open_global_record`); read by the gate and the commands of the
    /// session by one load, without a lock, never by a frame.
    pub(crate) global_record: crate::record::PublishedRecord,
    /// The step each track applied each version of the settings at.
    pub(crate) versions: crate::version_steps::VersionNotes,
    /// The numbers of the rings of the record drawn so far, of the tracks and global: one more
    /// at each ring made, never given back, so that a cut names the ring it was read in.
    pub(crate) record_epochs: AtomicU32,
    /// The envelopes delivered off the frame while the outbound queue was full: read after
    /// it, never lost.
    pub(crate) overflow: std::sync::Mutex<std::collections::VecDeque<Box<Envelope>>>,
    /// How many envelopes wait in `overflow`: the endpoint takes its lock only then.
    pub(crate) overflowed: AtomicUsize,
    /// Taken by each opening of a track as it publishes its place (`open_inbound`), and by a
    /// job that sleeps until a step of a track not born yet as it looks for that place again
    /// (`Registry::sleep_until`): whichever takes it first, the other sees what it wrote. It
    /// guards no data; never taken by a boundary nor on the path of a frame.
    pub(crate) track_births: std::sync::Mutex<()>,
    /// The jobs the runner refused to take again, waiting for the service to end them:
    /// a place per job. Shared with the job of a call gone on as a job at a boundary, which
    /// comes here when its `pending` is let go before it goes out (`ContinuedJob`).
    pub(crate) refused: Arc<BoundedQueue<Box<crate::jobs::SpawnRefused>>>,
    pub(crate) waker: PlacedWaker,
    pub(crate) runner: OnceLock<Box<dyn BackgroundRunner>>,
    pub(crate) storage: Box<dyn StorageBackend>,
    pub(crate) time_bases: Box<[Box<dyn TimeBase>]>,
    pub(crate) jobs: JobTable,
    /// The token of the folder of its checkpoints, drawn at the freeze: its own.
    pub(crate) checkpoint_token: String,
    /// Its folders of checkpoints, their locks, the checkpoints its resumes read: touched
    /// by jobs and callers, never by a frame.
    pub(crate) checkpoint_folders: std::sync::Mutex<crate::jobs::CheckpointFolders>,
    /// The harvest of its opening, on a storage that answers later.
    pub(crate) opening_harvest: crate::jobs::OpeningHarvest,
    pub(crate) events: EventHub,
    pub(crate) confirmations: Confirmations,
    /// The accords a person gave for the session, and who shows her the confirmations.
    pub(crate) accords: crate::consent::Accords,
    pub(crate) counters: Counters,
    pub(crate) scripts: crate::scripts::ScriptInboxes,
    /// The one source of identities of the session: each track takes a range of it at its
    /// birth (§3.8.4).
    pub(crate) session_ids: std::sync::Mutex<t3dd_base::IdSource>,
    /// The one authority on the numbers of the live sources and of the replays of
    /// `script.run`, in one word: the low half, the last number given to a live source
    /// (`take_source_number`), 0 before the first; the high half, how many were given to
    /// replays (`take_replay_number`), from the last one down. Moved once per source and per
    /// replay, never by a frame.
    source_numbers: AtomicU64,
    /// The places of the local sources, `command.local.sources_max` of them, made at the freeze
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    pub(crate) local_places: Arc<LocalPlaces>,
    /// The number of this registry in the process, drawn at the freeze: what a local source
    /// compares to refuse a registry that is not the one it opened in.
    pub(crate) number: u64,
    /// The reads node 1 plays, by number.
    pub(crate) node1_reads: [Option<CommandId>; crate::commands::NODE1_READS.len()],
    /// The commands by the address of their declaration: a command sent by a system is
    /// found without hashing its name.
    pub(crate) by_decl: FastMap<usize, CommandId>,
    /// The commands that add and remove a player of a world, found at the freeze by their
    /// declaration: a hook of the boundary routes them.
    pub(crate) player_add: Option<CommandId>,
    pub(crate) player_remove: Option<CommandId>,
    pub(crate) clock: MonotonicClock,
    /// For the tests: what each read of the clock by a boundary adds to the clock
    /// (`boundary_clock`), raised by a fixed step at each read once a test set it; 0, nothing.
    #[cfg(test)]
    pub(crate) boundary_clock_advance: AtomicU64,
    pub(crate) error_codes: Box<[t3dd_base::ErrorCode]>,
    /// The rank of each code in `error_codes`, made at the freeze: one lookup, at a
    /// boundary too.
    pub(crate) code_ranks: FastMap<t3dd_base::ErrorCode, u32>,
    /// The states the modules published before the freeze, one per type: frozen with the
    /// registry, read without a lock by every command (`published`). None holds a value
    /// that changes: what changes is read at node S2.
    pub(crate) published: Box<[Box<dyn Any + Send + Sync>]>,
}

/// The only thing the frame calls to tell the endpoint that envelopes wait: implemented by
/// the entry point with the form kept (§3.1.1); lock-free, never allocates.
pub trait OutboundWaker: Send + Sync {
    /// Wakes the endpoint.
    fn wake(&self);
}

/// What the registry calls to tell the service that work waits for it, so that a host at
/// rest (a host without a track, an editor standing still) answers at once instead of at its
/// next deadline. Whoever is woken decides what to do (the conductor, the loop of a host
/// without a track). Installed once by the host (`Registry::set_service_waker`).
///
/// When it goes: after a call the gate deposits in the queue of a track, whichever it is (a
/// global command enters the queue of the main track), never after a deposit refused; after
/// an end of a job that enters the queue of its track, or the global queue, or, that queue
/// full, the list of the ends from the workers; when a boundary, node 2 or a pass of node S2
/// ends with something left that the next lot goes on with; and when room was made for what
/// node S2, a boundary or node 2 keeps waiting for it. The call is in its queue before the
/// wake goes.
/// The registry gathers the wakes itself: for each track, what enters the queues its
/// boundary reads, and what its boundary and its node 2 leave, call `wake` once at most
/// between two reads, however many deposits come between, so that a burst or a batch of
/// commands costs one wake, never one per command; a take of an envelope wakes each track whose
/// boundary or node 2 asked for room before it, through the mark of that track, so that a track
/// asleep or in pause gets the lot that puts its answers out (one word of groups, read alone while
/// no track waits).
///
/// The contract of `wake`: it is called from any thread (the caller of the gate, the worker
/// that ends a job, the service lot, the entry point that takes an envelope); it takes no
/// lock, allocates nothing and never waits. A wake that comes while the service runs is never
/// lost: the service reads its queues once more (a flag the next sleep looks at, a permit of
/// the thread, an event of the system).
pub trait ServiceWaker: Send + Sync {
    /// Wakes the service.
    fn wake(&self);

    /// Wakes the service for events to sort only (`Registry::events_pending`), raised from
    /// another thread than the sorter's: a service that can sort without serving the rest of a
    /// lot does so, then sleeps again (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md). By default, `wake`.
    /// The same contract: lock-free, allocates nothing, never waits, never lost.
    fn wake_for_events(&self) {
        self.wake();
    }
}

/// What the boundary of a track leaves when it ends (`Registry::boundary_ended`).
pub(crate) struct BoundaryLeft {
    /// Answers wait in its table for room in the outbound queue.
    pub(crate) answers_wait: bool,
    /// Calls cut by the budget, or ends applied in several slices, go on at the next lot; or
    /// the stop of the host held waits for reads before it that node 2 of this lot plays, and
    /// the next boundary releases it.
    pub(crate) calls_carried: bool,
    /// The read of its queue stopped for want of places in its tables, calls perhaps left in it:
    /// the places may be free now. Otherwise it stopped on an empty queue, and nothing is
    /// looked at.
    pub(crate) read_stopped: bool,
    /// Its table became full of answers waiting for room, no place left for one more call
    /// (`TrackCommands::has_room`), or ceased to be: the new state, to publish
    /// (`TrackInbound::table_full`). `None`: unchanged since the boundary before.
    pub(crate) table_full: Option<bool>,
}

/// Builds a registry: each module present adds its set at its step `declare`, then the
/// facade freezes it before the first frame.
pub struct RegistryBuilder {
    directory: &'static [KnownModule],
    /// The modules whose switch needs the scope `admin`; none until given.
    admin_switched: &'static [ModuleName],
    settings: CommandSettingsValues,
    host: HostFacts,
    /// The name of the project the host runs (`project`); empty until it is given.
    project: Box<str>,
    /// The folder of that project ([`RegistryBuilder::project_folder`]).
    project_folder: Box<str>,
    sets: Vec<&'static CommandSet>,
    /// The names of the commands of `sets`: a name declared twice is refused at once.
    names: FastSet<&'static str>,
    /// The names of the topics of `sets`: a topic declared twice is refused at once.
    topics: FastSet<&'static str>,
    time_bases: Vec<Box<dyn TimeBase>>,
    storage: Option<Box<dyn StorageBackend>>,
    /// The clock of the host, which every deadline of the registry is read on.
    clock: Option<MonotonicClock>,
    /// The registry this one replaces: its generation, and each name with its own.
    previous: Option<(u64, Vec<(&'static str, u64)>)>,
    /// The federated names of the registry this one replaces (`after`).
    #[cfg(feature = "federation")]
    federated_before: Vec<crate::federation::NameBefore>,
    /// The states published, one per type.
    published: Vec<Box<dyn Any + Send + Sync>>,
    /// The capabilities in force of the registry this one replaces (`after`); those of the
    /// host otherwise.
    capabilities: Option<Capabilities>,
    /// The command that stops the host (`stop_command`); none until given.
    stop: Option<&'static CommandDecl>,
    /// The track of the program and its sets (`program_track`); none until given.
    program: Option<(TrackId, &'static [&'static CommandSet])>,
}

/// Fixed (structure): the places reserved to the stop of the host, in its own place before
/// node S2 and in the waiting table of node S2 for its answer: one, since one stop in flight
/// stops the host; a second asks what the first asks already, and goes the way of any call
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/011-commandes-modele-d-execution.md, §5).
pub(crate) const STOP_PLACES: NonZeroUsize = NonZeroUsize::MIN;

/// Fixed (structure): no stop in its place (`Registry::stop_state`).
pub(crate) const STOP_NONE: u8 = 0;
/// Fixed (structure): a stop in its place waits for a boundary of the main track that reads
/// the calls deposited before it.
pub(crate) const STOP_HELD: u8 = 1;
/// Fixed (structure): a stop in its place that node S2 runs after the global calls before it.
pub(crate) const STOP_RELEASED: u8 = 2;
/// Fixed (structure): no blocking ahead of the stop followed (`Registry::stop_due`): the next
/// look at a blocking ahead of the stop is its first.
pub(crate) const NO_STOP_DUE: u64 = u64::MAX;
/// Fixed (structure): the blocking ahead of the stop judged for good (`Registry::stop_due`):
/// the next look lets the stop pass unless it sees the blocking move.
pub(crate) const STOP_DUE_PASSED: u64 = 0;

impl RegistryBuilder {
    /// A builder with the directory of every module of the engine, the values of the
    /// settings of this crate, and the facts of the host.
    pub fn new(
        directory: &'static [KnownModule],
        settings: &CommandSettingsValues,
        host: HostFacts,
    ) -> Self {
        Self {
            directory,
            admin_switched: &[],
            settings: settings.clone(),
            host,
            project: Box::default(),
            project_folder: Box::default(),
            sets: Vec::new(),
            names: FastSet::default(),
            topics: FastSet::default(),
            time_bases: Vec::new(),
            storage: None,
            clock: None,
            previous: None,
            #[cfg(feature = "federation")]
            federated_before: Vec::new(),
            published: Vec::new(),
            capabilities: None,
            stop: None,
            program: None,
        }
    }

    /// The modules whose switch needs the scope `admin` (their manifest says
    /// `switch-scope = "admin"`), which the generated list writes beside the directory
    /// (`ADMIN_SWITCHED`, with the lot of the facade that gives it here), given by the facade
    /// before the freeze. The gate refuses a command
    /// that switches one of them (`CommandDecl::switches_module`) to a caller without the scope
    /// `admin`; never given, no module needs it.
    #[must_use]
    pub fn admin_switched(self, modules: &'static [ModuleName]) -> Self {
        Self {
            admin_switched: modules,
            ..self
        }
    }

    /// The name of the project the host runs, given by the facade before the freeze: copied
    /// once, said by `session.info` and by the announcement of the entry point. A registry made
    /// again (`after`) receives it the same way, never from the one it replaces; never given, it
    /// is empty. It comes from the file system, not from the code: a text not to trust.
    pub fn project(&mut self, name: &str) {
        self.project = Box::from(name);
    }

    /// The absolute path of the folder of that project, given as [`Self::project`] is: what tells it
    /// from another project whose folder has the same name.
    pub fn project_folder(&mut self, folder: &str) {
        self.project_folder = Box::from(folder);
    }

    /// Publishes a state frozen with the registry: the commands read it by `published`,
    /// without a lock, wherever they run (at once on the caller's thread, in a plan, a job or
    /// the end of a job). One state per type: a second is refused (`command.name_duplicate`).
    /// It holds nothing that changes after the freeze.
    pub fn publish(&mut self, state: Box<dyn Any + Send + Sync>) -> Result<(), RegistrationError> {
        let ty = Any::type_id(state.as_ref());
        if self
            .published
            .iter()
            .any(|known| Any::type_id(known.as_ref()) == ty)
        {
            return Err(refused(
                codes::NAME_DUPLICATE,
                "a state of this type is published already: one per type".to_owned(),
            ));
        }
        self.published.push(state);
        Ok(())
    }

    /// The command that stops the host (`engine.stop`, given by the facade), whose call always
    /// reaches node S2: it takes a place of its own, which no other command takes, never the
    /// queue of the main track nor the global queue; its answer has its place reserved in the
    /// waiting table of node S2. A caller that never reads its answers, and fills every queue,
    /// cannot hold the stop back. The command is one of the sets added, global, run at the
    /// boundary, without a preparation nor a job (refused at the freeze otherwise). Given
    /// again, the last one holds.
    pub fn stop_command(&mut self, decl: &'static CommandDecl) -> &mut Self {
        self.stop = Some(decl);
        self
    }

    /// The program of the host plays the commands of `sets` on `track`, a track of its own beside
    /// the main one (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): a command of a track of those sets goes there when its
    /// call names no track or the main one, which another holds; a batch that holds one goes there
    /// whole. The sets are added by `add_set` all the same. Never given, every call that names no
    /// track goes to the main one.
    pub fn program_track(
        &mut self,
        track: TrackId,
        sets: &'static [&'static CommandSet],
    ) -> &mut Self {
        self.program = Some((track, sets));
        self
    }

    /// The storage every file goes through; `MemoryStorage` when none is given.
    pub fn with_storage(&mut self, storage: Box<dyn StorageBackend>) -> &mut Self {
        self.storage = Some(storage);
        self
    }

    /// The clock of the host: the registry reads its deadlines on it, so that they compare with
    /// those of the scheduler and of the conductor of the same host (one origin per host). A
    /// clock started at the freeze when none is given: a registry without a host, in a test.
    pub fn with_clock(&mut self, clock: MonotonicClock) -> &mut Self {
        self.clock = Some(clock);
        self
    }

    /// The registry this one replaces (a reload): the commands new since it are of a new
    /// generation, and a connection that saw the old one asks a person before calling them.
    pub fn after(&mut self, previous: &Registry) -> &mut Self {
        // The capabilities in force carry over: the modules installed did not change.
        self.capabilities = Some(previous.capabilities());
        self.previous = Some((
            previous.generation(),
            previous
                .commands
                .iter()
                .map(|command| (command.decl.name, command.generation))
                .collect(),
        ));
        // The federated names keep their generation and their entry, never their provider: the
        // program declares its providers again on this registry (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
        #[cfg(feature = "federation")]
        {
            self.federated_before = previous.federated_names();
        }
        self
    }

    /// Registers a time base (a sequence, an audio clock, a source of time codes).
    pub fn add_time_base(&mut self, base: Box<dyn TimeBase>) -> Result<(), RegistrationError> {
        let name = base.name();
        if self.time_bases.iter().any(|known| known.name() == name) {
            return Err(refused(
                codes::NAME_DUPLICATE,
                format!("the time base {} is registered twice", name.0),
            ));
        }
        self.time_bases.push(base);
        Ok(())
    }

    /// Adds the commands and topics of one module, or of the foundation, checking each
    /// declaration against the rules of the registry.
    pub fn add_set(&mut self, set: &'static CommandSet) -> Result<(), RegistrationError> {
        let module = set.module.map(|module| module.0);
        let extra = module
            .and_then(|module| self.directory.iter().find(|known| known.name.0 == module))
            .map_or(&[][..], |known| known.extra_domains);
        if let Some(module) = module {
            for domain in extra {
                if reserved_owner(domain) != Some(module) {
                    return Err(reserved(domain, module));
                }
            }
        }
        let mut names = FastSet::default();
        for decl in set.commands {
            check_name(decl.name, module, extra, self.host.kind)?;
            check_decl(decl)?;
            if self.names.contains(decl.name) || !names.insert(decl.name) {
                return Err(refused(
                    codes::NAME_DUPLICATE,
                    format!("the command {} is declared twice", decl.name),
                ));
            }
        }
        let mut topics = FastSet::default();
        for topic in set.topics {
            check_topic_name(topic.name).map_err(|fault| {
                refused(
                    codes::NAME_INVALID,
                    format!("the topic {}: {}", topic.name, fault.reason()),
                )
            })?;
            check_owner(topic.name, module, extra, self.host.kind)?;
            check_summary("topic", topic.name, topic.summary)?;
            if self.topics.contains(topic.name) || !topics.insert(topic.name) {
                return Err(refused(
                    codes::NAME_DUPLICATE,
                    format!("the topic {} is declared twice", topic.name),
                ));
            }
        }
        self.names.extend(names);
        self.topics.extend(topics);
        self.sets.push(set);
        Ok(())
    }

    /// Freezes the registry: names sorted, domains owned once, catalogue and search index
    /// built once.
    pub fn freeze(self) -> Result<Registry, RegistrationError> {
        // The values of the settings come checked by the registry of settings; code without
        // one may hand any: one out of its range is refused, never brought back into it.
        if let Some(outside) = self.settings.out_of_range() {
            return Err(refused(codes::DECLARATION_INVALID, outside));
        }
        self.freeze_past_bounds()
    }

    /// Freezes without checking the values of the settings against their ranges: the tests
    /// that fill a table of a few places, smaller than any value a project may set, to see
    /// it full. A host of no step is refused all the same.
    pub(crate) fn freeze_past_bounds(self) -> Result<Registry, RegistrationError> {
        // A host of no step per second: no track would ever step, and the delays that count
        // in steps would divide by nothing.
        if self.host.steps_per_second == 0 {
            return Err(refused(
                codes::DECLARATION_INVALID,
                "`HostFacts::steps_per_second` is 0: a host steps at least once a second"
                    .to_owned(),
            ));
        }
        let mut modules: Vec<ModuleState> = Vec::new();
        let mut domains: FastMap<&'static str, DomainOwner> = FastMap::default();
        let mut entries: Vec<(&'static CommandDecl, Option<u16>)> = Vec::new();
        for set in &self.sets {
            let owner = match set.module {
                Some(module) => {
                    let rank = match modules.iter().position(|known| known.name == module.0) {
                        Some(rank) => rank,
                        None => {
                            modules.push(ModuleState {
                                name: module.0,
                                flags: AtomicU8::new(MODULE_ON),
                                blocked_on: AtomicU32::new(0),
                                gives: AtomicU16::new(0),
                            });
                            modules.len() - 1
                        }
                    };
                    let rank = u16::try_from(rank).map_err(|_| {
                        refused(codes::LIMIT_EXCEEDED, "more than 65 536 modules".to_owned())
                    })?;
                    DomainOwner::Module(rank)
                }
                None => DomainOwner::Core,
            };
            for decl in set.commands {
                let domain = if ceded_owner(decl.name).is_some() {
                    ""
                } else {
                    domain_of(decl.name)
                };
                if !domain.is_empty() {
                    match domains.get(domain) {
                        Some(known) if *known != owner => {
                            return Err(refused(
                                codes::DOMAIN_TAKEN,
                                format!("the domain {domain} belongs to another module"),
                            ));
                        }
                        _ => {
                            domains.insert(domain, owner);
                        }
                    }
                }
                entries.push((
                    decl,
                    match owner {
                        DomainOwner::Module(rank) => Some(rank),
                        DomainOwner::Core => None,
                    },
                ));
            }
        }
        entries.sort_by_key(|(decl, _)| decl.name);
        let generation = self
            .previous
            .as_ref()
            .map_or(1, |(generation, _)| generation + 1);
        let topic_names: Vec<&'static str> = self
            .sets
            .iter()
            .flat_map(|set| set.topics.iter().map(|topic| topic.name))
            .collect();
        let mut endings = Vec::with_capacity(entries.len());
        for (decl, _) in &entries {
            // Every path to a field of its arguments fits a field path: the path of a refusal
            // is never cut, whether they are read from JSON or given typed.
            t3dd_reflect::check_field_paths_fit(decl.args).map_err(|overflow| {
                refused(
                    codes::DECLARATION_INVALID,
                    format!("the command {}: {overflow}", decl.name),
                )
            })?;
            endings.push(ending_topics(decl, &topic_names)?);
        }
        let kept: FastMap<&'static str, u64> = self
            .previous
            .iter()
            .flat_map(|(_, names)| names.iter().copied())
            .collect();
        let commands: Box<[Command]> = entries
            .iter()
            .zip(endings)
            .map(|((decl, module), ending)| Command {
                decl,
                module: *module,
                ending,
                args_bounded: t3dd_reflect::holds_bounds(decl.args),
                // Places out of reach are refused when the set is registered (`check_decl`).
                places: ValueSlots::of(decl.args).unwrap_or_default(),
                result_places: ValueSlots::of(decl.result).unwrap_or_default(),
                lent_ranks: lent_ranks(decl),
                of_program: self.program.is_some_and(|(_, sets)| {
                    decl.scope == crate::decl::Scope::Track
                        && sets
                            .iter()
                            .any(|set| set.commands.iter().any(|held| core::ptr::eq(*held, *decl)))
                }),
                // A name already known keeps the generation it had; a new one takes this.
                generation: kept.get(decl.name).copied().unwrap_or(generation),
            })
            .collect();
        let mut by_name: FastMap<&'static str, CommandId> = FastMap::default();
        for (rank, command) in commands.iter().enumerate() {
            let id = CommandId(u32::try_from(rank).map_err(|_| {
                refused(
                    codes::LIMIT_EXCEEDED,
                    "more commands than a rank holds".to_owned(),
                )
            })?);
            by_name.insert(command.decl.name, id);
        }
        for command in &commands {
            check_after_pending(command.decl, &commands, &by_name)?;
            check_undone_by(command.decl, &by_name)?;
        }
        let module_names: Vec<&str> = modules.iter().map(|module| module.name).collect();
        let catalog_entries: Vec<CatalogEntry<'_>> = commands
            .iter()
            .map(|command| CatalogEntry {
                decl: command.decl,
                module: command
                    .module
                    .and_then(|rank| modules.get(usize::from(rank)))
                    .map(|module| module.name),
            })
            .collect();
        let catalog = catalog::build(&catalog_entries, &module_names);
        let documents: Vec<[&str; crate::search::FIELDS]> = commands
            .iter()
            .map(|command| catalog::search_fields_of_decl(command.decl))
            .collect();
        let search = SearchIndex::build(&documents, &self.settings.search);
        // The codes of the crate, then the general ones any command may answer — those written
        // here for the modules (`module.blocked`, `module.starting`) among them: every registry
        // ranks them.
        let mut error_codes: Vec<t3dd_base::ErrorCode> =
            codes::ALL.iter().map(|code| **code).collect();
        for code in codes::GENERAL {
            if !error_codes.contains(code) {
                error_codes.push(**code);
            }
        }
        for command in &commands {
            for code in command.decl.errors {
                if !error_codes.contains(code) {
                    error_codes.push(**code);
                }
            }
        }
        use crate::settings::bounds as b;
        let outbound_places = places_at_freeze(
            "command.outbound_capacity",
            self.settings.outbound_capacity,
            b::OUTBOUND_CAPACITY_LEAST,
            b::OUTBOUND_CAPACITY_MOST,
        )?;
        let inbound_places = places_at_freeze(
            "command.inbound_capacity",
            self.settings.inbound_capacity,
            b::INBOUND_CAPACITY_LEAST,
            b::INBOUND_CAPACITY_MOST,
        )?;
        let running_places = places_at_freeze(
            "job.max_running",
            self.settings.job_max_running,
            b::JOB_MAX_RUNNING_LEAST,
            b::JOB_MAX_RUNNING_MOST,
        )?;
        // The places of the jobs running and of the ends kept: the table of jobs and the
        // queues that hold one entry per job.
        let slot_places = running_places
            .saturating_add(usize::try_from(self.settings.job_finished_kept).unwrap_or(usize::MAX));
        let node1_reads = crate::commands::NODE1_READS.map(|name| by_name.get(name).copied());
        let by_decl = commands
            .iter()
            .enumerate()
            .filter_map(|(rank, command)| {
                Some((decl_key(command.decl), CommandId(u32::try_from(rank).ok()?)))
            })
            .collect::<FastMap<usize, CommandId>>();
        let stop_command = self
            .stop
            .map(|decl| stop_command_id(&by_decl, decl))
            .transpose()?;
        let player_add = decl_id(&by_decl, crate::commands::PLAYER_ADD);
        let player_remove = decl_id(&by_decl, crate::commands::PLAYER_REMOVE);
        let storage: Box<dyn StorageBackend> = self
            .storage
            .unwrap_or_else(|| Box::new(MemoryStorage::new()));
        // The folder of its checkpoints, its lock created held now, before any job, with the
        // attempts of `persist.lock_attempts`.
        let checkpoint_token = format!(
            "{:0width$x}",
            crate::persist::fresh_token(),
            width = crate::jobs::FOLDER_TOKEN_DIGITS
        );
        let checkpoint_folders = std::sync::Mutex::new(crate::jobs::CheckpointFolders::at_freeze(
            storage.as_ref(),
            &checkpoint_token,
            self.settings.persist_lock_attempts,
        ));
        // The wake of the service and its mark, shared with the waits of an end.
        let service_waker = Arc::new(OnceLock::new());
        let global_wake_asked = Arc::new(AtomicBool::new(false));
        let registry = Registry {
            commands,
            by_name,
            modules: modules.into_boxed_slice(),
            directory: self.directory,
            admin_switched: self.admin_switched,
            capabilities: AtomicU16::new(
                self.capabilities.unwrap_or(self.host.capabilities).bits(),
            ),
            endings_owed: Arc::new(crate::jobs::EndingsOwed::new(
                Arc::clone(&service_waker),
                Arc::clone(&global_wake_asked),
            )),
            catalog,
            search,
            live: LiveSettings::new(&self.settings),
            host: self.host,
            project: self.project,
            project_folder: self.project_folder,
            #[cfg(not(feature = "federation"))]
            generation,
            #[cfg(feature = "federation")]
            generation: AtomicU64::new(generation),
            #[cfg(feature = "federation")]
            federation: OnceLock::new(),
            #[cfg(feature = "federation")]
            federated_before: self.federated_before.into_boxed_slice(),
            tracks: TrackSlots::new(),
            outbound: BoundedQueue::new(outbound_places),
            global_queue: BoundedQueue::new(inbound_places),
            later: BoundedQueue::new(inbound_places),
            held_starts: BoundedQueue::new(slot_places),
            room_wanted: AtomicBool::new(false),
            room_made: AtomicBool::new(false),
            global_wake_asked,
            tracks_want_room: AtomicBitSet::with_capacity(TrackId::NUMBERS),
            room_groups: AtomicBits::new(),
            room_words: AtomicUsize::new(0),
            retry_carried: AtomicBool::new(false),
            retry_left: AtomicUsize::new(0),
            global_front: BoundedQueue::new(NonZeroUsize::MIN),
            lend_waits: BoundedQueue::new(inbound_places),
            lends_carried: AtomicBool::new(false),
            stop_lane: BoundedQueue::new(STOP_PLACES),
            stop_state: AtomicU8::new(STOP_NONE),
            stop_ahead: AtomicUsize::new(0),
            stop_due: AtomicU64::new(NO_STOP_DUE),
            global_waiting: AtomicUsize::new(0),
            stop_command,
            program_track: self.program.map(|(track, _)| track),
            service_passes: AtomicU64::new(0),
            left_counted: Default::default(),
            service_waker,
            global_record: crate::record::PublishedRecord::empty(),
            versions: crate::version_steps::VersionNotes::default(),
            record_epochs: AtomicU32::new(0),
            poses: BoundedQueue::new(slot_places),
            ends_from_workers: BoundedQueue::new(slot_places),
            track_births: std::sync::Mutex::new(()),
            refused: Arc::new(BoundedQueue::new(running_places)),
            overflow: std::sync::Mutex::new(std::collections::VecDeque::new()),
            overflowed: AtomicUsize::new(0),
            waker: Arc::new(ArcSwapOption::empty()),
            runner: OnceLock::new(),
            storage,
            time_bases: self.time_bases.into_boxed_slice(),
            jobs: JobTable::new(slot_places),
            checkpoint_token,
            checkpoint_folders,
            opening_harvest: crate::jobs::OpeningHarvest::default(),
            events: EventHub::new(self.sets.iter().flat_map(|set| set.topics.iter().copied())),
            confirmations: Confirmations::new(self.settings.confirmation_max_pending),
            accords: crate::consent::Accords::default(),
            counters: Counters::default(),
            scripts: crate::scripts::ScriptInboxes::default(),
            session_ids: std::sync::Mutex::new(
                t3dd_base::IdSource::new(self.host.session_seed, 0)
                    .map_err(|error| refused(codes::DECLARATION_INVALID, error.to_string()))?,
            ),
            source_numbers: AtomicU64::new(0),
            local_places: Arc::new(LocalPlaces::new(
                self.settings
                    .local_sources_max
                    .min(crate::settings::bounds::LOCAL_SOURCES_MAX_MOST),
            )),
            number: REGISTRY_NUMBERS.fetch_add(1, Ordering::Relaxed),
            node1_reads,
            by_decl,
            player_add,
            player_remove,
            clock: self.clock.unwrap_or_else(MonotonicClock::start),
            #[cfg(test)]
            boundary_clock_advance: AtomicU64::new(0),
            code_ranks: error_codes
                .iter()
                .enumerate()
                .filter_map(|(rank, code)| Some((*code, u32::try_from(rank).ok()?)))
                .collect(),
            error_codes: error_codes.into_boxed_slice(),
            published: self.published.into_boxed_slice(),
        };
        registry
            .counters
            .catalog_builds
            .fetch_add(1, Ordering::Relaxed);
        // What registries gone left with nothing to resume, harvested before any job.
        registry.harvest_at_freeze();
        Ok(registry)
    }
}

impl Drop for Registry {
    /// Its folder of checkpoints, when it holds none, goes with it: inputs and outputs, at
    /// once, on the thread that drops it, never the thread of a frame. The modules owed the end
    /// of a wait are told first.
    fn drop(&mut self) {
        self.end_owed_endings();
        self.close_checkpoint_folder();
    }
}

/// Makes, on the calling thread, what its first call of a registry would make inside an image:
/// the node `arc-swap` gives each thread at its first read, by one allocation (`LocalNode::get`,
/// `src/debt/list.rs` of `arc-swap` 1.9.5). The scheduler calls it on each of its threads, as
/// it is born or attached; a thread that ends leaves its node to the next one.
pub fn prime_this_thread() {
    static PRIMER: ArcSwapOption<()> = ArcSwapOption::const_empty();
    drop(PRIMER.load());
}

/// The place of the waker of the endpoint, shared with the guard that takes it out: read by one
/// load without a lock, changed by one exchange, at the opening and the closing of an endpoint.
type PlacedWaker = Arc<ArcSwapOption<Box<dyn OutboundWaker>>>;

/// The waker of an endpoint in its place (`Registry::hold_waker`), taken out when this guard is
/// dropped, its waker alone: a guard dropped late never takes out the waker another endpoint
/// installed since. A wake under way as it goes may still call the waker, once.
#[must_use = "the waker goes with its guard"]
pub struct WakerHold {
    place: PlacedWaker,
    /// The waker installed, held here too, so that no other is ever at its address.
    own: Arc<Box<dyn OutboundWaker>>,
}

impl Drop for WakerHold {
    fn drop(&mut self) {
        let _before = self.place.compare_and_swap(&self.own, None);
    }
}

/// Wakes the service by `waker` through `mark`, when the host set a waker: a barrier, then one
/// read of the mark when a wake is asked already; otherwise one exchange that raises it, and the
/// one that raised it calls the waker. Whether it woke. The work is in its list before.
pub(crate) fn wake_by_mark(waker: &OnceLock<Box<dyn ServiceWaker>>, mark: &AtomicBool) -> bool {
    let Some(waker) = waker.get() else {
        return false;
    };
    if !raise_mark(mark) {
        return false;
    }
    waker.wake();
    true
}

/// The atomic mark of a wake asked, as the protocol of the marks is written over: the
/// hardware's in the engine, the model checker's in its test, which runs this very code
/// (`raise_mark`, `mark_taken_up`, `lower_mark`).
pub(crate) trait Mark {
    /// The mark.
    fn load(&self, order: Ordering) -> bool;
    /// Exchanges the mark.
    fn swap(&self, value: bool, order: Ordering) -> bool;
    /// Writes the mark.
    fn store(&self, value: bool, order: Ordering);
    /// A barrier of the same memory model.
    fn fence(order: Ordering);
}

impl Mark for AtomicBool {
    fn load(&self, order: Ordering) -> bool {
        AtomicBool::load(self, order)
    }

    fn swap(&self, value: bool, order: Ordering) -> bool {
        AtomicBool::swap(self, value, order)
    }

    fn store(&self, value: bool, order: Ordering) {
        AtomicBool::store(self, value, order);
    }

    fn fence(order: Ordering) {
        core::sync::atomic::fence(order);
    }
}

/// Raises `mark`, a wake asked: a barrier, then `mark_taken_up`. Whether this call raised it,
/// and owes the wake.
pub(crate) fn raise_mark<M: Mark>(mark: &M) -> bool {
    M::fence(Ordering::SeqCst);
    mark_taken_up(mark)
}

/// Raises `mark`, a wake asked, past the barrier of the caller: one read when it is raised
/// already; otherwise one exchange. Whether this call raised it, and owes the wake.
fn mark_taken_up<M: Mark>(mark: &M) -> bool {
    !(mark.load(Ordering::Relaxed) || mark.swap(true, Ordering::Relaxed))
}

/// The topics of the end of `decl`, found among `topics` by their names: `None` for a command
/// whose end is no event; refused for a topic no set declares.
fn ending_topics(
    decl: &'static CommandDecl,
    topics: &[&'static str],
) -> Result<Option<EndingTopics>, RegistrationError> {
    let Some(ending) = decl.ending else {
        return Ok(None);
    };
    let find = |name: &str| {
        topics
            .iter()
            .position(|known| *known == name)
            .and_then(|rank| u16::try_from(rank).ok())
            .map(TopicId)
            .ok_or_else(|| {
                refused(
                    codes::DECLARATION_INVALID,
                    format!(
                        "the command {}: its end waits on the topic {name}, which no module declares",
                        decl.name
                    ),
                )
            })
    };
    Ok(Some(EndingTopics {
        done: find(ending.done)?,
        failed: ending.failed.map(find).transpose()?,
    }))
}

/// The command that reads the outcome of `decl` again after `pending`: one of the registry, an
/// `observe` command that takes an argument `invocation`.
fn check_after_pending(
    decl: &'static CommandDecl,
    commands: &[Command],
    by_name: &FastMap<&'static str, CommandId>,
) -> Result<(), RegistrationError> {
    let Some(ending) = decl.ending else {
        return Ok(());
    };
    let reader = by_name
        .get(ending.after_pending)
        .and_then(|id| commands.get(id.index()))
        .map(|command| command.decl);
    let fits = reader.is_some_and(|reader| {
        reader.effect() == Effect::Observe
            && reader
                .args
                .field_rank(AFTER_PENDING_ARGUMENT)
                .and_then(|rank| reader.args.fields.get(rank))
                .is_some_and(|field| {
                    (field.kind)().same_type(<u64 as t3dd_reflect::Reflected>::TYPE_DESC)
                })
    });
    if fits {
        return Ok(());
    }
    Err(refused(
        codes::DECLARATION_INVALID,
        format!(
            "the command {}: its outcome is read after `pending` by {}, which is not an observe \
             command of the registry taking an argument `{AFTER_PENDING_ARGUMENT}`, a number \
             of 64 bits",
            decl.name, ending.after_pending
        ),
    ))
}

/// Fixed (format): the argument of the command that reads the outcome of a command whose end
/// is an event again after `pending`: the number of its invocation.
pub(crate) const AFTER_PENDING_ARGUMENT: &str = "invocation";

/// The numbers of the registries of the process, from 1: each takes one at its freeze.
static REGISTRY_NUMBERS: AtomicU64 = AtomicU64::new(1);

/// Fixed (structure): the ranks of identities each track takes from the source of the
/// session at its birth (a track does not create 2⁴⁰ objects).
const TRACK_ID_RANGE: u64 = 1 << 40;

/// Fixed (structure): the numbers of the live sources and of the replays stop below the range of
/// the local sources, itself below the lowest number the reserved sources hold, so that a source
/// taken is never taken for a local source nor for a reserved one (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1). The live
/// sources take them from 1 up, the replays from the last one down: neither has a share of its
/// own, and the numbers are spent only when the two meet (two stacks in one array, Cormen,
/// Leiserson, Rivest and Stein, Introduction to Algorithms, 3rd edition, exercise 10.1-2).
const SOURCE_NUMBERS_END: u32 = crate::ids::LOCAL_SOURCE_FIRST;

const _: () = assert!(SOURCE_NUMBERS_END < crate::ids::SourceId::SYSTEM.number);

/// The lowest number given to a replay, `source_numbers` read as `word`: the numbers of the live
/// sources stay below it.
const fn replays_from(word: u64) -> u32 {
    SOURCE_NUMBERS_END - t3dd_base::high_half(word)
}

/// The key of a declaration: its address, the same for its life.
pub(crate) fn decl_key(decl: &'static CommandDecl) -> usize {
    core::ptr::from_ref(decl).addr()
}

impl Registry {
    /// The range of identities of a track born now: taken from the source of the session,
    /// in the order the tracks are born.
    pub(crate) fn track_ids(&self) -> Option<t3dd_base::IdSource> {
        let mut ids = self.session_ids.lock().ok()?;
        (ids.remaining() >= TRACK_ID_RANGE).then(|| ids.split(TRACK_ID_RANGE))
    }

    /// The number of a new live source (a connection at its first greeting, a source of
    /// the facade), never given twice in the life of the registry: the first is 1, 0 is
    /// never given, and none reaches the numbers of the reserved sources nor of a replay. A host
    /// that drives a `ScriptRun` itself takes its number here too. `None` once the
    /// numbers are spent, and at every call after: the count never starts again from 0.
    /// The caller then refuses what needed the source: a connection receives
    /// `command.limit_exceeded`.
    ///
    /// One atomic update (a compare-exchange, tried again only when another take, or a
    /// spurious failure, came between), taken once per source and off every frame; no
    /// lock, no allocation. Spent, it only reads.
    #[must_use = "a number taken and dropped is lost for ever"]
    pub fn take_source_number(&self) -> Option<u32> {
        // Relaxed: the update of the one word alone keeps two takes apart; nothing else is
        // published through it.
        self.source_numbers
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |word| {
                let number = t3dd_base::low_half(word) + 1;
                (number < replays_from(word))
                    .then(|| t3dd_base::word_of_halves(number, t3dd_base::high_half(word)))
            })
            .ok()
            .map(|word| t3dd_base::low_half(word) + 1)
    }

    /// The number of a new replay of `script.run`, given once in the life of the registry, to it
    /// alone: no live source ever has it. From the last number down; `None` once the numbers are
    /// spent, as `take_source_number`.
    pub(crate) fn take_replay_number(&self) -> Option<u32> {
        self.source_numbers
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |word| {
                let number = replays_from(word) - 1;
                (number > t3dd_base::low_half(word)).then(|| {
                    t3dd_base::word_of_halves(
                        t3dd_base::low_half(word),
                        t3dd_base::high_half(word) + 1,
                    )
                })
            })
            .ok()
            .map(|word| replays_from(word) - 1)
    }

    /// Whether `run` is the number of a replay of `script.run`, never that of a live source (0)
    /// nor of a replay a host drives: one atomic read. Who holds the number of a replay reads a
    /// count that holds it: the number came to it after it was given.
    pub(crate) fn is_script_run(&self, run: u32) -> bool {
        run >= replays_from(self.source_numbers.load(Ordering::Relaxed))
    }

    /// The command of a declaration, by its address.
    pub(crate) fn find_decl(&self, decl: &'static CommandDecl) -> Option<CommandId> {
        decl_id(&self.by_decl, decl)
    }
}

/// The command of a declaration in the table of the declarations by their address: what the
/// registry and its freeze look up.
fn decl_id(by_decl: &FastMap<usize, CommandId>, decl: &'static CommandDecl) -> Option<CommandId> {
    by_decl.get(&decl_key(decl)).copied()
}

/// The number of the command that stops the host (`RegistryBuilder::stop_command`): one of the
/// sets added, global, run at the boundary by node S2 itself, without a preparation nor a
/// job, so that its call ends in one pass with one answer; refused otherwise.
fn stop_command_id(
    by_decl: &FastMap<usize, CommandId>,
    decl: &'static CommandDecl,
) -> Result<CommandId, RegistrationError> {
    let id = decl_id(by_decl, decl).ok_or_else(|| {
        refused(
            codes::DECLARATION_INVALID,
            format!(
                "the stop command {} is in no set added to the registry",
                decl.name
            ),
        )
    })?;
    let at_node_s2 = decl.scope == Scope::Global
        && decl.phase == crate::decl::Phase::FrameBoundary
        && decl.prepare.is_none()
        && !matches!(decl.entry, Entry::Persist(_) | Entry::Background { .. });
    if !at_node_s2 {
        return Err(refused(
            codes::DECLARATION_INVALID,
            format!(
                "the stop command {} is not run by node S2 in one pass: it is global, run at the boundary, without a preparation nor a job",
                decl.name
            ),
        ));
    }
    Ok(id)
}

/// `count` places, in the type that excludes none: `None` at 0, never raised to one. Run
/// once, at the gate that judges the range of the setting (the freeze, the opening of a
/// track, a subscription), which turns `None` into its refusal; past the gate the places
/// travel in this type. The record of the calls (`session.calls_capacity`) takes `None` as
/// no record.
pub(crate) fn capacity(count: u32) -> Option<NonZeroUsize> {
    NonZeroUsize::new(usize::try_from(count).ok()?)
}

/// The places of a table of the setting `key`, converted at the freeze: a count of 0 is
/// refused with the key and its range (the freeze judged the ranges before; only a freeze
/// past the bounds meets it here).
fn places_at_freeze(
    key: &str,
    count: u32,
    least: u32,
    most: u32,
) -> Result<NonZeroUsize, RegistrationError> {
    capacity(count).ok_or_else(|| {
        refused(
            codes::DECLARATION_INVALID,
            crate::settings::out_of_range_text(key, count, least, most),
        )
    })
}

/// The refusal of a reserved domain taken by another module.
fn reserved(domain: &str, module: &str) -> RegistrationError {
    let owner = reserved_owner(domain).unwrap_or("none");
    refused(
        codes::DOMAIN_RESERVED,
        format!("the domain {domain} is reserved to the module {owner}; {module} may not take it"),
    )
}

/// Checks the grammar and the owner of a command's name.
fn check_name(
    name: &'static str,
    module: Option<&'static str>,
    extra: &[&str],
    host: HostKind,
) -> Result<(), RegistrationError> {
    check_command_name(name).map_err(|fault| {
        let code = match fault {
            grammar::NameFault::Verb => codes::VERB_UNKNOWN,
            _ => codes::NAME_INVALID,
        };
        refused(code, format!("the command {name}: {}", fault.reason()))
    })?;
    check_owner(name, module, extra, host)
}

/// Checks that `module` (the foundation when `None`) may declare a name of this domain.
fn check_owner(
    name: &'static str,
    module: Option<&'static str>,
    extra: &[&str],
    host: HostKind,
) -> Result<(), RegistrationError> {
    let domain = domain_of(name);
    if let Some((subdomain, owner)) = ceded_owner(name) {
        return if module == Some(owner) {
            Ok(())
        } else {
            Err(refused(
                codes::SUBDOMAIN_CEDED,
                format!("the subdomain {subdomain} is ceded to the module {owner}"),
            ))
        };
    }
    match module {
        None => {
            let allowed =
                is_core_domain(domain) || (host == HostKind::Tool && is_tool_domain(domain));
            if allowed {
                Ok(())
            } else {
                Err(refused(
                    codes::DOMAIN_TAKEN,
                    format!("the foundation declares only its domains, not {domain}"),
                ))
            }
        }
        Some(module) => {
            if is_core_domain(domain) || is_tool_domain(domain) {
                let code = if domain == "world" && module == "world" {
                    codes::DOMAIN_RESERVED
                } else {
                    codes::DOMAIN_TAKEN
                };
                return Err(refused(
                    code,
                    format!(
                        "the domain {domain} belongs to the foundation; the module {module} may not take it"
                    ),
                ));
            }
            if let Some(owner) = reserved_owner(domain) {
                if owner != module {
                    return Err(reserved(domain, module));
                }
                return Ok(());
            }
            if domain == module || extra.contains(&domain) {
                Ok(())
            } else {
                Err(refused(
                    codes::DOMAIN_TAKEN,
                    format!("the module {module} declares the domain of its name, not {domain}"),
                ))
            }
        }
    }
}

/// Checks the summary of the `what` (a command or a topic) `name` against its bound.
fn check_summary(what: &str, name: &str, summary: &str) -> Result<(), RegistrationError> {
    if summary.is_empty() || summary.chars().count() > grammar::SUMMARY_MAX_CHARS {
        return Err(refused(
            codes::DECLARATION_INVALID,
            format!(
                "the {what} {name}: its summary is one line of 1 to {} characters",
                grammar::SUMMARY_MAX_CHARS
            ),
        ));
    }
    Ok(())
}

/// The ranks of the arguments `decl` names in `lends_tracks`, in its order; checked by
/// `check_decl` when its set was registered.
fn lent_ranks(decl: &'static CommandDecl) -> [Option<usize>; LENT_TRACKS_MOST] {
    let mut ranks = [None; LENT_TRACKS_MOST];
    for (rank, field) in ranks.iter_mut().zip(decl.lends_tracks) {
        *rank = decl.args.field_rank(field);
    }
    ranks
}

/// The rules of `lends_tracks`: a global control command without a preparation, at most
/// `LENT_TRACKS_MOST` distinct arguments, each the number of a track (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.15).
fn check_lends_tracks(decl: &'static CommandDecl) -> Result<(), &'static str> {
    if decl.lends_tracks.is_empty() {
        return Ok(());
    }
    if decl.scope != Scope::Global || decl.effect() != Effect::Control {
        return Err(
            "only a global control command needs the worlds of tracks (`lends_tracks`): it is \
             served at node S2, where the service lot lends them",
        );
    }
    if decl.prepare.is_some() {
        return Err(
            "a command prepared at node S2 before its job takes no world of a track \
             (`lends_tracks`): a call that waits for worlds runs its handler, never its preparation",
        );
    }
    if decl.lends_tracks.len() > LENT_TRACKS_MOST {
        return Err("a call needs the worlds of two tracks at most (`lends_tracks`)");
    }
    for (rank, field) in decl.lends_tracks.iter().enumerate() {
        if decl.lends_tracks[..rank].contains(field) {
            return Err("`lends_tracks` names an argument twice");
        }
        let track = decl
            .args
            .field_rank(field)
            .and_then(|rank| decl.args.fields.get(rank))
            .is_some_and(|desc| holds_a_track(desc.type_desc()));
        if !track {
            return Err(
                "an argument `lends_tracks` names is not the number of a track (`u32`, or \
                 `Option<u32>` for the main track when absent) among its arguments",
            );
        }
    }
    Ok(())
}

/// The rules of a destructive command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md
/// §3.3, DEC-270): an observation is none; any other says its way back or the mark that it has none,
/// which a command that takes nothing away never says; a step of undo is written by what receives
/// an `EditCtx`; what keeps a copy (`undo = recoverable`) takes something away. That the command of
/// a way back is one of the catalogue is told once every set is there (`check_undone_by`).
fn check_way_back(decl: &'static CommandDecl) -> Result<(), &'static str> {
    if decl.destructive && decl.effect() == Effect::Observe {
        return Err("an observe command changes nothing: it is never declared destructive");
    }
    if !decl.is_destructive() {
        return if decl.way_back.is_some() {
            Err("it says a way back but is not declared destructive: nothing is taken away")
        } else if decl.undo == crate::decl::UndoKind::Recoverable {
            Err(
                "it keeps a copy of what it takes away (`undo = recoverable`): it is destructive, \
                 and says the command that puts the copy back",
            )
        } else {
            Ok(())
        };
    }
    let writes_a_step = matches!(decl.entry, Entry::Edit(_)) || decl.apply.is_some();
    match decl.way_back {
        None => Err(
            "a destructive command says its way back (`way_back = step`, `undone_by = …`), or the \
             mark that nothing undoes it (`no_way_back(reason = …)`)",
        ),
        Some(WayBack::Step) if !writes_a_step => Err(
            "a step of undo is recorded at the boundary of a track: by an edit, or by the end of a \
             job applied there",
        ),
        Some(WayBack::Never { reason: "", .. }) => {
            Err("a command that nothing undoes says what is lost")
        }
        Some(_) => Ok(()),
    }
}

/// The command that undoes `decl` is one of the registry.
fn check_undone_by(
    decl: &'static CommandDecl,
    by_name: &FastMap<&'static str, CommandId>,
) -> Result<(), RegistrationError> {
    match decl.way_back {
        Some(WayBack::Command { command, .. }) if !by_name.contains_key(command) => Err(refused(
            codes::DECLARATION_INVALID,
            format!(
                "the command {}: it is undone by {command}, which no module declares",
                decl.name
            ),
        )),
        _ => Ok(()),
    }
}

/// Checks a declaration against the rules of the registry.
fn check_decl(decl: &'static CommandDecl) -> Result<(), RegistrationError> {
    let invalid = |reason: &str| {
        refused(
            codes::DECLARATION_INVALID,
            format!("the command {}: {reason}", decl.name),
        )
    };
    check_lends_tracks(decl).map_err(invalid)?;
    for desc in [decl.args, decl.result] {
        if let Err(out) = ValueSlots::of(desc) {
            return Err(invalid(&format!(
                "a value whose type the call names (`command.value_json`, `command.args_json`) \
                 lies inside `{}`, an enumeration, a tuple or a type met again inside itself: \
                 the gate reaches it through fields, items of lists and optional values only",
                out.holder
            )));
        }
    }
    check_summary("command", decl.name, decl.summary)?;
    if !decl.details.is_empty() && decl.details == decl.summary {
        return Err(invalid("its details say more than its summary"));
    }
    if decl.connection_state && decl.effect() != crate::decl::Effect::Observe {
        return Err(invalid(
            "only an observe command opens or ends a state of its connection; the other classes \
             say what they change by their class",
        ));
    }
    check_way_back(decl).map_err(invalid)?;
    let is_edit = matches!(decl.entry, crate::decl::Entry::Edit(_));
    match (decl.takes_several_boundaries, is_edit) {
        (Some(_), false) => {
            return Err(invalid(
                "only an edit command says whether it takes several boundaries, read by a batch before its step",
            ));
        }
        (None, true) => {
            return Err(invalid(
                "an edit says whether it takes several boundaries (it reads the deadline of its boundary or goes on at the next one), read by a batch before its step: true when it cannot know",
            ));
        }
        _ => {}
    }
    if is_edit && decl.phase == crate::decl::Phase::Immediate {
        return Err(invalid(
            "an edit is applied at the boundary of its track, which holds the documents",
        ));
    }
    if decl.prepare.is_some() {
        if decl.scope != Scope::Global {
            return Err(invalid(
                "a prepared command is prepared at node S2 of the service lot: it is of scope \
                 global",
            ));
        }
        if decl.phase == crate::decl::Phase::Immediate {
            return Err(invalid(
                "a prepared command waits for node S2: it is not immediate",
            ));
        }
        if !matches!(
            decl.entry,
            Entry::Persist(_) | Entry::Destroy(_) | Entry::Background { .. }
        ) {
            return Err(invalid(
                "a prepared command is of class persist or destroy, or a background job",
            ));
        }
        if decl.resumable == crate::decl::Resumable::Checkpoint {
            return Err(invalid(
                "a prepared job does not resume from a checkpoint: a resume would skip its \
                 preparation, and what it hands on lives in memory",
            ));
        }
    }
    // A command whose end is an event: the gate sees its handler's answer and waits, so it is
    // played at once, and of class control (it deposits a request, the module applies it).
    if decl.ending.is_some()
        && (decl.phase != crate::decl::Phase::Immediate
            || decl.scope != Scope::Global
            || !matches!(decl.entry, Entry::Control(_)))
    {
        return Err(invalid(
            "a command whose end is an event is a global control command played at once \
             (`scope = global`, `phase = immediate`): it deposits a request its module applies \
             later, and the gate sees its answer `pending` and waits for its end",
        ));
    }
    // The argument that names the module a command switches: a text of its arguments.
    if let Some(field) = decl.switches_module {
        let text = decl
            .args
            .field_rank(field)
            .and_then(|rank| decl.args.fields.get(rank))
            .is_some_and(|desc| {
                (desc.kind)().same_type(<String as t3dd_reflect::Reflected>::TYPE_DESC)
            });
        if !text {
            return Err(invalid(
                "the argument that names the module it switches is not a text of its arguments",
            ));
        }
    }
    if decl.apply.is_some() {
        match decl.entry {
            Entry::Background {
                effect: Effect::Edit | Effect::Persist | Effect::Destroy,
                ..
            } => {}
            // A file read in a job, then posed: a control prepared.
            Entry::Background {
                effect: Effect::Control,
                ..
            } if decl.prepare.is_some() => {}
            Entry::Background { .. } => {
                return Err(invalid(
                    "the end applied at the boundary changes a document: the job is of class \
                     edit, persist or destroy, or a prepared control",
                ));
            }
            _ => {
                return Err(invalid(
                    "the end applied at a boundary or in the service lot is the end of a \
                     background job",
                ));
            }
        }
    }
    if decl.args.default_value.is_none() {
        return Err(invalid("its arguments have no starting value"));
    }
    // The argument `phase` of a gesture, `begin`, `update`, `end` in this order: the ranks
    // the boundary reads.
    if decl.gesture.is_some()
        && !decl
            .args
            .fields
            .iter()
            .find(|field| field.name == grammar::GESTURE_PHASE_FIELD)
            .is_some_and(|field| grammar::is_gesture_phase(field.type_desc()))
    {
        return Err(invalid(
            "a gesture command takes an argument `phase`, a choice of `begin`, `update` and \
             `end`, in this order, which opens, feeds and closes its gesture",
        ));
    }
    if decl.result.default_value.is_none() {
        return Err(invalid("its result has no starting value"));
    }
    if decl.effect() != Effect::Observe && decl.plan.is_none() {
        return Err(invalid(
            "a command that changes something has a plan for its dry run",
        ));
    }
    let is_play = matches!(decl.entry, Entry::Play(_));
    if is_play != (decl.play == PlayKind::Input) {
        return Err(invalid(
            "a game action has the entry of a game action, and only it",
        ));
    }
    if decl.play == PlayKind::Input {
        if decl.scope != Scope::Track
            || decl.phase != crate::decl::Phase::FrameBoundary
            || !decl.alloc_free
            || decl.undo != crate::decl::UndoKind::None
        {
            return Err(invalid(
                "a game action is of scope track, applied at the boundary, allocation-free and never undone",
            ));
        }
        match path_argument(decl.args, 0) {
            Ok(false) => {}
            Ok(true) => {
                return Err(refused(
                    codes::PATH_IN_PLAY_INPUT,
                    format!(
                        "the game action {} takes a path; a sound plays by a named event, never by a path",
                        decl.name
                    ),
                ));
            }
            Err(TypesTooDeep) => {
                return Err(invalid(&format!(
                    "the arguments of a game action nest at most {} types deep",
                    crate::schema::TYPE_DEPTH_MAX
                )));
            }
        }
    }
    Ok(())
}

/// Types nested deeper than `schema::TYPE_DEPTH_MAX`: the search for a path did not read
/// them to their end.
struct TypesTooDeep;

/// Whether the arguments take a path: a field flagged `FieldFlags::PATH`, at any depth (in a
/// nested structure, a variant, an item of a list or an optional value); arguments nested
/// deeper than the depth of the types are refused, never taken for free of paths.
fn path_argument(
    desc: &'static t3dd_reflect::TypeDesc,
    depth: usize,
) -> Result<bool, TypesTooDeep> {
    if depth > crate::schema::TYPE_DEPTH_MAX {
        return Err(TypesTooDeep);
    }
    // The first level, by the rule the macros of the commands check at compile time.
    if grammar::takes_path_at_first_level(desc) {
        return Ok(true);
    }
    let fields = desc.fields.iter().chain(
        desc.variants
            .iter()
            .flat_map(|variant| variant.fields.iter()),
    );
    for field in fields {
        if path_argument(field.type_desc(), depth + 1)? {
            return Ok(true);
        }
    }
    match desc.item() {
        Some(item) if item.flags.contains(t3dd_reflect::FieldFlags::PATH) => Ok(true),
        Some(item) => path_argument(item.type_desc(), depth + 1),
        None => Ok(false),
    }
}

impl Registry {
    /// The name and the summary of the command of the host of rank `rank`, as a hit of a search
    /// gives them: the one reading of a rank of the index, for the frozen index and for that of
    /// today.
    pub(crate) fn hit_of_the_host(&self, rank: usize) -> Option<(&'static str, &'static str)> {
        self.commands
            .get(rank)
            .map(|command| (command.decl.name, command.decl.summary))
    }

    /// The command of the host of `name`: a command a provider inscribed is not one
    /// (`command_name`, `describe`, `catalog` read those).
    pub fn find(&self, name: &str) -> Option<CommandId> {
        self.by_name.get(name).copied()
    }

    /// The declaration of a command of the host; none for a command a provider inscribed.
    pub fn decl(&self, id: CommandId) -> Option<&'static CommandDecl> {
        self.commands.get(id.index()).map(|command| command.decl)
    }

    /// The places of the result of the command `id`, when it has any: what the serializer of
    /// the envelope writes as the JSON they hold.
    pub(crate) fn result_places(&self, id: CommandId) -> Option<&ValueSlots> {
        self.commands
            .get(id.index())
            .map(|command| &command.result_places)
            .filter(|places| !places.is_empty())
    }

    /// Resolves a reference of the interface by name, at this generation:
    /// `command.ref_dangling` when its command is gone.
    pub fn resolve(&self, reference: &CommandRef) -> Result<CommandId, CommandError> {
        self.find(reference.name).ok_or_else(|| {
            CommandError::built(
                codes::REF_DANGLING,
                &crate::error::BUILT,
                format!(
                    "the reference to {} names no command of this catalogue",
                    reference.name
                ),
                vec![(
                    "name",
                    t3dd_base::BuiltDetail::Text(reference.name.to_owned()),
                )],
            )
        })
    }

    /// The number of commands of the host, those a provider inscribed apart.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Whether the registry holds no command.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// The declarations of the commands of the host, in the order of their names.
    pub fn decls(&self) -> impl Iterator<Item = &'static CommandDecl> + '_ {
        self.commands.iter().map(|command| command.decl)
    }

    /// The module of a command, by name.
    pub fn module_of(&self, id: CommandId) -> Option<&'static str> {
        self.module_state(id).map(|module| module.name)
    }

    /// The module of a command and its state, when it belongs to one.
    pub(crate) fn module_state(&self, id: CommandId) -> Option<&ModuleState> {
        let rank = self.commands.get(id.index())?.module?;
        self.modules.get(usize::from(rank))
    }

    /// The catalogue of today, as bytes built once per generation: the frozen catalogue, or,
    /// under the option `federation` once a provider has commands inscribed, the catalogue
    /// merged with them (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). It reads as a
    /// `&Catalog`; held, it keeps the generation it was read in.
    pub fn catalog(&self) -> CatalogRef<'_> {
        #[cfg(feature = "federation")]
        if let Some(today) = self.today() {
            return CatalogRef::today(today);
        }
        CatalogRef::frozen(&self.catalog)
    }

    /// The description of `name`, a command of the host or, under the option `federation`, a
    /// command a provider inscribed: bytes already made. It reads as a `&[u8]`.
    pub fn describe(&self, name: &str) -> Result<CatalogBytes<'_>, CommandError> {
        if let Some(id) = self.find(name) {
            return self
                .catalog
                .describe
                .get(id.index())
                .map(|bytes| CatalogBytes::frozen(bytes))
                .ok_or_else(|| self.unknown(name));
        }
        #[cfg(feature = "federation")]
        if let Some((today, rank)) = self.find_federated(name) {
            return Ok(CatalogBytes::today(today, rank));
        }
        Err(self.unknown(name))
    }

    /// `args`, the arguments of the command `id` as JSON, its places written as the objects the
    /// client gave (the arguments of each step of a batch), as the journal keeps them: what a
    /// person reads before she accepts.
    pub(crate) fn args_with_objects(&self, id: CommandId, args: String) -> String {
        let Some(command) = self.commands.get(id.index()) else {
            return args;
        };
        if command.places.is_empty() {
            return args;
        }
        match serde_json::from_str::<serde_json::Value>(&args) {
            Ok(mut value) => {
                command.places.as_objects(&mut value);
                value.to_string()
            }
            Err(_) => args,
        }
    }

    /// The name of the command `id`: a command of the host or, under the option `federation`,
    /// a command a provider inscribed in this registry, whatever its generation (the table of
    /// the federated names keeps each name the life of the registry). What `job.status`,
    /// `job.list`, the writer of an envelope and the events read.
    pub fn command_name(&self, id: CommandId) -> Option<&str> {
        if let Some(command) = self.commands.get(id.index()) {
            return Some(command.decl.name);
        }
        #[cfg(feature = "federation")]
        {
            self.federated_name(id)
        }
        #[cfg(not(feature = "federation"))]
        None
    }

    /// The declaration a call of `id` runs under, and its name: its own for a command of the
    /// host; under the option `federation`, that of the jobs of its class for a command a
    /// provider inscribed.
    pub(crate) fn call_decl(&self, id: CommandId) -> Option<(&'static CommandDecl, &'static str)> {
        if let Some(decl) = self.decl(id) {
            return Some((decl, decl.name));
        }
        #[cfg(feature = "federation")]
        {
            self.federated_call_decl(id)
        }
        #[cfg(not(feature = "federation"))]
        None
    }

    /// The fingerprint of the catalogue of today.
    pub fn fingerprint(&self) -> ContentHash {
        self.catalog().fingerprint
    }

    /// The number of this registry in the process, from 1, drawn at its freeze and never drawn
    /// again: what tells it from any other, a registry made later at the same address included.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// The generation of the catalogue: one more at each reload, and, under the option
    /// `federation`, at each inscription or withdrawal of the commands of a provider.
    pub fn generation(&self) -> u64 {
        #[cfg(feature = "federation")]
        {
            self.generation.load(Ordering::Acquire)
        }
        #[cfg(not(feature = "federation"))]
        self.generation
    }

    /// The state of type `ty` published before the freeze (`RegistryBuilder::publish`),
    /// read without a lock; `published::<T>` gives it typed.
    pub fn published(&self, ty: TypeId) -> Option<&(dyn Any + Send + Sync)> {
        self.published
            .iter()
            .map(Box::as_ref)
            .find(|state| Any::type_id(*state) == ty)
    }

    /// The clock the registry reads its deadlines on (`RegistryBuilder::with_clock`, or one it
    /// started at its freeze): a copy, the same origin. What the lot of service dates its
    /// budget on, so that the global pass compares the end of that budget on the same clock.
    pub fn clock(&self) -> MonotonicClock {
        self.clock
    }

    /// The facts of the host.
    pub fn host(&self) -> &HostFacts {
        &self.host
    }

    /// The size of a page a list asks, for the lists of every domain: `command.list_limit`
    /// when `asked` is 0, at most `command.list_limit_max`, both read as they are now; the rule
    /// of `command.list`, written once.
    pub fn page_limit(&self, asked: u32) -> u32 {
        crate::commands::page_limit(asked, &self.live.list_limit, &self.live.list_limit_max)
    }

    /// The capabilities in force: those of the host at the freeze, then the last set node S3
    /// wrote (`set_capabilities`). One atomic read.
    pub fn capabilities(&self) -> Capabilities {
        Capabilities::of_bits(self.capabilities.load(Ordering::Acquire))
    }

    /// Sets the capabilities in force: written by node S3 of the service lot, at an install or
    /// a stop of a module only, with the set made again (those of the kind of host, plus those
    /// of the modules installed, less those they withhold). The gate reads them for a command
    /// that requires one.
    pub fn set_capabilities(&self, capabilities: Capabilities) {
        self.capabilities
            .store(capabilities.bits(), Ordering::Release);
    }

    /// The name of the project the host runs (`RegistryBuilder::project`); empty when none was
    /// given. A text not to trust: it comes from the file system.
    pub fn project(&self) -> &str {
        &self.project
    }

    /// The absolute path of the folder of that project (`RegistryBuilder::project_folder`); empty
    /// when none was given. A text not to trust: it comes from the file system.
    pub fn project_folder(&self) -> &str {
        &self.project_folder
    }

    /// How many times the catalogue was built: once, after the freeze.
    pub fn catalog_builds(&self) -> u64 {
        self.counters.catalog_builds.load(Ordering::Relaxed)
    }

    /// Switches a module present on or off: only the state the gate reads changes.
    pub fn set_module_on(&self, module: &str, on: bool) -> bool {
        self.set_module_bit(module, MODULE_ON, on)
    }

    /// Says what a module present that is not on is doing (`wait`): starting, the gate refuses
    /// its commands with `module.starting`; blocked, with `module.blocked` and what it misses,
    /// but those that answer the block themselves (`WhenModuleOff::AnswersBlocked`); nothing,
    /// with `module_off`. Only the state the gate reads changes: what it misses is written
    /// before the bit. Whether the module is present.
    pub fn set_module_waiting(&self, module: &str, wait: ModuleWait) -> bool {
        let Some(state) = self.module_named(module) else {
            return false;
        };
        // The bit of the state reached is raised before the other is lowered: a reader between
        // the two sees one of the two states, never a module off.
        match wait {
            ModuleWait::Blocked(missing) => {
                let word = missing.map_or(0, |name| name.raw().saturating_add(1));
                state.blocked_on.store(word, Ordering::Release);
                state.set(MODULE_BLOCKED, true);
                state.set(MODULE_STARTING, false);
            }
            ModuleWait::Starting => {
                state.set(MODULE_STARTING, true);
                state.set(MODULE_BLOCKED, false);
                state.blocked_on.store(0, Ordering::Release);
            }
            ModuleWait::Nothing => {
                state.set(MODULE_STARTING, false);
                state.set(MODULE_BLOCKED, false);
                state.blocked_on.store(0, Ordering::Release);
            }
        }
        true
    }

    /// Says the capabilities the module present `module` gives once on, as its declarations say
    /// them: given by the host of the modules when it takes the registry. Whether it is present.
    pub fn set_module_capabilities(&self, module: &str, gives: Capabilities) -> bool {
        self.module_named(module)
            .map(|state| state.gives.store(gives.bits(), Ordering::Release))
            .is_some()
    }

    /// Raises or lowers `bit` of the module present `module`: whether it is present.
    fn set_module_bit(&self, module: &str, bit: u8, up: bool) -> bool {
        self.module_named(module)
            .map(|state| state.set(bit, up))
            .is_some()
    }

    /// The module present named `module`.
    fn module_named(&self, module: &str) -> Option<&ModuleState> {
        self.modules.iter().find(|state| state.name == module)
    }

    /// Whether a module present is on.
    pub fn module_on(&self, module: &str) -> Option<bool> {
        self.module_named(module).map(ModuleState::on)
    }

    /// The modules present, in the order they entered.
    pub fn modules(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.modules.iter().map(|module| module.name)
    }

    /// Applies a new version of the settings of this crate, from node S3 of the service lot:
    /// atomic words and cells of paths, never an allocation. `values` is a copy the registry
    /// of settings checked (it judges, each value in its range: what the construction runs,
    /// `CommandSettingsValues::out_of_range`, finds nothing in it; checked in a debug build).
    /// The path fields refused (`PathRefusal`: too long, or not text), which keep their
    /// value: the declaration refuses them at their write (`PathRefusal::check`), and a
    /// checked copy holds none; a cell that could not hold one says it.
    pub fn apply_settings(
        &self,
        values: &CommandSettingsValues,
        changed: &CommandSettingsChanged,
    ) -> CommandSettingsChanged {
        debug_assert!(
            values.out_of_range().is_none(),
            "a copy of the settings out of its ranges: {:?}",
            values.out_of_range()
        );
        self.live.apply(values, *changed)
    }

    /// Installs the waker of the endpoint for the life of the registry; `false` while another is
    /// in place. An endpoint that may close before the registry takes `hold_waker`.
    pub fn set_waker(&self, waker: Box<dyn OutboundWaker>) -> bool {
        self.place_waker(&Arc::new(waker))
    }

    /// Installs the waker of the endpoint as long as the guard lives: dropped, the guard takes
    /// this waker out, and the next endpoint installs its own. `None` while another is in place.
    pub fn hold_waker(&self, waker: Box<dyn OutboundWaker>) -> Option<WakerHold> {
        let own = Arc::new(waker);
        self.place_waker(&own).then(|| WakerHold {
            place: Arc::clone(&self.waker),
            own,
        })
    }

    /// Puts `waker` in the place of the waker of the endpoint, when it is free: whether it did.
    fn place_waker(&self, waker: &Arc<Box<dyn OutboundWaker>>) -> bool {
        let free: Option<Arc<Box<dyn OutboundWaker>>> = None;
        self.waker
            .compare_and_swap(&free, Some(Arc::clone(waker)))
            .is_none()
    }

    /// Installs the runner of background jobs, once (the facade, over the scheduler).
    pub fn set_runner(&self, runner: Box<dyn BackgroundRunner>) -> bool {
        self.runner.set(runner).is_ok()
    }

    /// The storage every file goes through.
    pub fn storage(&self) -> &dyn StorageBackend {
        self.storage.as_ref()
    }

    /// The time base registered under `name`.
    pub fn time_base(
        &self,
        name: TimeBaseName,
    ) -> Option<(crate::play::TimeBaseIndex, &dyn TimeBase)> {
        self.time_bases
            .iter()
            .enumerate()
            .find(|(_, base)| base.name() == name)
            .and_then(|(rank, base)| {
                u16::try_from(rank)
                    .ok()
                    .map(|rank| (crate::play::TimeBaseIndex(rank), base.as_ref()))
            })
    }

    /// The registered time bases.
    pub fn time_bases(&self) -> impl Iterator<Item = &dyn TimeBase> + '_ {
        self.time_bases.iter().map(|base| base.as_ref())
    }

    /// Gives the job of `envelope` the generation of the table of its track it belongs to, never
    /// 0, by who started it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). A call the track itself
    /// admitted carries the generation it was admitted in (`deposit`): its job keeps it, and is
    /// refused — false — when the table is no longer open in it, so that a job the track removed
    /// started is never ended by a track born at its place. A call from elsewhere — a person, a
    /// script, an agent, another track — carries none: its job takes the generation open now, or,
    /// the table not open, the next one to open, so that a job may aim at a track not yet born.
    pub(crate) fn job_generation_given(&self, envelope: &mut Envelope) -> bool {
        let state = self
            .tracks
            .get(usize::from(envelope.track.to_raw()))
            .map_or(state_of(0, false), TrackInbound::state);
        match envelope.generation {
            0 => {
                envelope.generation = if is_open(state) {
                    generation_of(state)
                } else {
                    generation_of(state).saturating_add(1)
                };
                true
            }
            admitted => state == state_of(admitted, true),
        }
    }

    /// The inbound side of a track, when it is open.
    pub(crate) fn track(&self, track: TrackId) -> Option<&TrackInbound> {
        self.track_open(track).map(|(inbound, _)| inbound)
    }

    /// The generation of the table of `track`, while it is open.
    pub(crate) fn track_generation(&self, track: TrackId) -> Option<u64> {
        self.track_open(track)
            .map(|(_, state)| generation_of(state))
    }

    /// The place of a track, open or not, once a first opening made it.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn track_place(&self, track: TrackId) -> Option<&TrackInbound> {
        self.tracks.get(usize::from(track.to_raw()))
    }

    /// The inbound side of a track, when it is open, with the state it was found open in, read
    /// once: the generation a call admitted then belongs to (`deposit`).
    pub(crate) fn track_open(&self, track: TrackId) -> Option<(&TrackInbound, u64)> {
        let inbound = self.tracks.get(usize::from(track.to_raw()))?;
        let state = inbound.state();
        is_open(state).then_some((inbound, state))
    }

    /// Opens the inbound side of a track, when it is born: its queue made of `places` at the
    /// first opening of its place, kept after (the callers fill it without a lock).
    pub(crate) fn open_inbound(
        &self,
        track: TrackId,
        limits: &PlayLimits,
        places: NonZeroUsize,
    ) -> Option<&TrackInbound> {
        // The place published under the lock of the births, then the lock let go, before the
        // track is open: a job that slept until one of its steps before saw no place and left
        // its state for the sweep of `open_track`; one that sleeps after sees the place.
        let births = self.track_births.locked();
        let inbound = self
            .tracks
            .get_or_init(usize::from(track.to_raw()), || TrackInbound {
                inbound: BoundedQueue::new(places),
                places,
                state: AtomicU64::new(state_of(0, false)),
                answering: AtomicU32::new(0),
                opening: AtomicBool::new(false),
                players: PublishedPlayers::new(limits.max_players),
                #[cfg(feature = "paired-tracks")]
                dated_changes: crate::play::DatedChanges::new(limits.max_players),
                gestures: crate::boundary::PublishedGestures::new(),
                next_tick: AtomicU64::new(0),
                paused_past: AtomicU64::new(0),
                planned_next: AtomicU64::new(0),
                replay_hold: AtomicU64::new(NO_REPLAY_HOLD),
                record: crate::record::PublishedRecord::empty(),
                history_bytes: AtomicU64::new(0),
                retry_after_ms: AtomicU64::new(self.new_track_retry_after_ms()),
                wake_asked: AtomicBool::new(false),
                room_bit: bit_place(usize::from(track.to_raw())),
                table_full: AtomicBool::new(false),
                lend_awaited_at: AtomicU64::new(0),
                reads_wait_room: AtomicBool::new(false),
                ends_waiting_room: BoundedQueue::new(self.jobs.places()),
                sleepers_due: AtomicU64::new(NO_SLEEPER_DUE),
                sleepers_arrived: BoundedQueue::new(self.jobs.places()),
                sleepers_listed: AtomicBitSet::with_capacity(self.jobs.places().get()),
                own_waker: OnceLock::new(),
                holder: AtomicU64::new(0),
                spare_envelopes: arc_swap::ArcSwapOption::empty(),
                spares_wanted: AtomicUsize::new(0),
                held_command: AtomicU32::new(NO_HELD_COMMAND),
            });
        drop(births);
        let inbound = inbound?;
        // The take of an envelope reads the word of this track from now on.
        self.room_words
            .fetch_max(inbound.room_bit.0 + 1, Ordering::Relaxed);
        // A track opened again: a wake asked for its old queue, whose calls answer that it
        // closed, or for room for the answers of its old table, is no wake its new boundary
        // owes.
        inbound.wake_asked.store(false, Ordering::Relaxed);
        self.forget_room(inbound);
        // A table still open is closed first, in its own generation.
        let state = inbound.state();
        if is_open(state) {
            let _closed = self.close_state(inbound, state);
        }
        // The calls left by the generation before answered under its own state, closed — never
        // under a state of the next one, so that a job started meanwhile from elsewhere belongs
        // to the generation this opening opens (`job_generation_given`). The opening raised
        // first: an emptying that begins after it leaves the queue to it; one under way is
        // waited for, helped by this one, so that no emptying pops once the next generation is
        // open, its boundary then the one consumer of the queue. Why: the opening writes
        // `opening` then reads `answering`; an emptying writes `answering` then reads `opening`
        // and the state; all sequentially consistent, in one total order, so one at least sees
        // the other (https://en.cppreference.com/w/cpp/atomic/memory_order, « Sequentially-
        // consistent ordering »). The wait lasts one answer at most, at a birth, never in a
        // frame.
        let closed = inbound.state();
        inbound.opening.store(true, Ordering::SeqCst);
        let gone = crate::gate::track_closed(track);
        // A deposit of changes of players dated in flight is waited for the same way
        // (`TrackInbound::enter_deposit`): its change is in the queue before it is emptied.
        loop {
            self.empty_left(inbound, &gone);
            if inbound.answering.load(Ordering::SeqCst) == 0 {
                break;
            }
            #[cfg(all(test, feature = "paired-tracks"))]
            crate::boundary::test_pause(&crate::boundary::WHILE_ANSWERING);
            std::thread::yield_now();
        }
        // The next generation starts at its first step, without the changes of players dated
        // for the table before (whose table answers the calls it held, `close_track_for_good`):
        // both set before the exchange that opens it, so that a deposit that sees it open never
        // reads the step of the generation before, nor finds its places taken by changes gone.
        let next_generation = generation_of(closed).saturating_add(1);
        inbound.next_tick.store(0, Ordering::Release);
        inbound.paused_past.store(0, Ordering::Release);
        inbound.planned_next.store(0, Ordering::SeqCst);
        // No hold of a replay counted on the steps of the table before: a replay that runs on
        // publishes its hold again at its next turn (`Registry::hold_for_replay`). Another track
        // than the main one is held by its own steps, counted from its birth: that hold stands.
        inbound.replay_hold.store(NO_REPLAY_HOLD, Ordering::SeqCst);
        if track != TrackId::MAIN {
            self.hold_at_birth(track);
        }
        #[cfg(feature = "paired-tracks")]
        inbound.dated_changes.forget(next_generation);
        // Then, in one exchange, from the generation closed to the next one, open: no state of
        // the next generation is ever closed during an opening.
        let next = state_of(next_generation, true);
        let opened = inbound
            .state
            .compare_exchange(closed, next, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok();
        inbound.opening.store(false, Ordering::SeqCst);
        #[cfg(test)]
        if opened {
            crate::boundary::test_pause(&crate::boundary::AFTER_OPENING);
        }
        opened.then_some(inbound)
    }

    /// The error of an unknown name: `module_absent` when a module of the directory owns
    /// its domain, `unknown_command` with the near names otherwise.
    pub(crate) fn unknown(&self, name: &str) -> CommandError {
        let domain = domain_of(name);
        let absent = self
            .directory
            .iter()
            .find(|known| known.name.0 == domain || known.extra_domains.contains(&domain));
        if let Some(known) = absent
            && self.module_on(known.name.0).is_none()
        {
            return CommandError::built(
                codes::MODULE_ABSENT,
                &MODULE_ABSENT,
                format!(
                    "the commands {domain}.* come from the module {module}, which this project does not take; add it to the modules of the project, then rebuild",
                    module = known.name.0
                ),
                vec![(
                    "module",
                    t3dd_base::BuiltDetail::Text(known.name.0.to_owned()),
                )],
            );
        }
        let near = self.near_names(name);
        CommandError::built(
            codes::UNKNOWN_COMMAND,
            &UNKNOWN_COMMAND,
            format!("no command is named {name}"),
            vec![("suggestions", t3dd_base::BuiltDetail::Texts(near))],
        )
    }

    /// The names nearest to `name` (`t3dd_base::name_distance`, then the name), at most
    /// `command.suggestions`: the nearest kept in one array reserved once, each name compared
    /// with the farthest kept as its bound once the array is full, the list never sorted.
    fn near_names(&self, name: &str) -> Vec<String> {
        let wanted = usize::try_from(LiveSettings::get(&self.live.suggestions)).unwrap_or(0);
        let wanted = wanted.min(self.commands.len());
        if wanted == 0 {
            return Vec::new();
        }
        let mut kept: Vec<(usize, &'static str)> = Vec::with_capacity(wanted);
        for command in &self.commands {
            let known = command.decl.name;
            let farthest = (kept.len() == wanted).then(|| kept[wanted - 1]);
            let limit = farthest.map_or(usize::MAX, |(distance, _)| distance);
            let Some(distance) = t3dd_base::name_distance(name.as_bytes(), known.as_bytes(), limit)
            else {
                continue;
            };
            let entry = (distance, known);
            if farthest.is_some_and(|farthest| entry >= farthest) {
                continue;
            }
            kept.truncate(wanted - 1);
            let at = kept.partition_point(|held| *held < entry);
            kept.insert(at, entry);
        }
        let mut near = Vec::with_capacity(kept.len());
        near.extend(kept.iter().map(|(_, name)| (*name).to_owned()));
        near
    }

    /// The rank of an error code in the closed list of this registry, for the fixed records;
    /// the marker of no code (`NO_CODE`) for a code outside it.
    pub(crate) fn code_rank(&self, code: t3dd_base::ErrorCode) -> u32 {
        self.code_ranks
            .get(&code)
            .copied()
            .unwrap_or(crate::record::NO_CODE)
    }

    /// The folder of the kept copies (`persist.backup_dir`), as applied last: the host
    /// gives it to its native storage as the root `backup`. `None` when the system gives no
    /// folder of data: then nothing is written (`persist.no_data_dir`).
    pub fn backup_dir(&self) -> Option<std::path::PathBuf> {
        self.live.persist_backup_dir.read()
    }

    /// The folder of the checkpoints of jobs (`job.checkpoint_dir`), as applied last.
    pub fn checkpoint_dir(&self) -> Option<std::path::PathBuf> {
        self.live.job_checkpoint_dir.read()
    }

    /// The file the record of the calls is copied to (`session.calls_file`), if any.
    pub fn calls_file(&self) -> Option<std::path::PathBuf> {
        self.live.session_calls_file.read()
    }

    /// Wakes the endpoint, once per boundary at most.
    pub(crate) fn wake(&self) {
        if let Some(waker) = self.waker.load().as_deref() {
            waker.wake();
        }
    }

    /// Installs what wakes the service when work comes for it (`ServiceWaker` says when);
    /// once, `false` after.
    pub fn set_service_waker(&self, waker: Box<dyn ServiceWaker>) -> bool {
        self.service_waker.set(waker).is_ok()
    }

    /// Wakes the service for work of node S2 (an end of a global job, room made, a pass cut by
    /// its budget): through the mark of the global work, which wakes the conductor; the service
    /// lot of the main track serves it, never the simulation of that track. Without a waker set,
    /// nothing. With one: a barrier, then one read of the mark when a wake is asked already;
    /// otherwise one exchange that raises it, and the one that raised it calls the waker.
    /// Lock-free, allocates nothing. Whether it called the waker.
    ///
    /// Public for the wake of a provider outside the host in a host the facade carries (the
    /// editor), whose program neither sets nor reads the waker of the service: the wake of its
    /// provider calls this through a weak reference to the registry (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md;
    /// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    ///
    /// Why no wake is lost: the proof of `wake_service_for`, word for word, node S2 taking the
    /// place of the boundary (`global_pass_begins` lowers the mark, passes a barrier, then reads
    /// every source of the global work), and the conductor when it lowers a mark it found raised
    /// without work (`global_wake_taken`).
    pub fn wake_service(&self) -> bool {
        // The work is in its list; against node S2 and the conductor, which lower the mark then
        // read the lists: one of the two sees the other.
        wake_by_mark(&self.service_waker, &self.global_wake_asked)
    }

    /// Whether the work of node S2 asks for the service lot of the main track, for the
    /// conductor, at each cycle where that track is home (never during a pass of node S2): the
    /// mark of the global work read once, `Acquire`. Down: `false`, no other read. Raised:
    /// `global_work`. Raised without work (an end deposited and read by a pass before its
    /// deposit raised the mark): the conductor takes the place of a pass, lowers the mark,
    /// passes a barrier and reads `global_work` again, so that the next deposit wakes again.
    pub fn global_wake_taken(&self) -> bool {
        if !self.global_wake_asked.load(Ordering::Acquire) {
            return false;
        }
        if self.global_work() {
            return true;
        }
        self.global_wake_asked.store(false, Ordering::Relaxed);
        core::sync::atomic::fence(Ordering::SeqCst);
        self.global_work()
    }

    /// A pass of node S2 begins, before it reads any source of the global work (`room_made`,
    /// the retry carried, the ends from the workers, the ends in slices, the starts held, the
    /// global queue): the wake asked is spent, and the next work asks a new one. The mark comes
    /// down first, then the barrier, then room made is taken: lowered later, room made between
    /// the read of `room_made` and the lowering would be swallowed. A mark already down costs
    /// one read, and no barrier.
    pub(crate) fn global_pass_begins(&self) {
        lower_mark(&*self.global_wake_asked);
        self.room_made.store(false, Ordering::Release);
    }

    /// Wakes the service for what entered a queue the boundary of `track` reads, through
    /// the mark of that track (`wake_for_deposit`). A track whose place was never opened has
    /// no boundary that lowers a mark: its wake goes as it is.
    pub(crate) fn wake_service_on(&self, track: TrackId) {
        match self.tracks.get(usize::from(track.to_raw())) {
            Some(inbound) => self.wake_for_deposit(inbound),
            None => self.wake_service_now(),
        }
    }

    /// Wakes the service for what was just deposited in the queue of the track of `inbound`
    /// (a call, an end of a job), through the mark of that track (`wake_service_for`), unless
    /// the boundary of the track left its table full of answers waiting for room
    /// (`TrackInbound::table_full`): the deposit cannot be read before a take of an envelope
    /// frees a place, and that take wakes the track
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A43.3). Without a waker set, one read. Lock-free, allocates nothing.
    ///
    /// Why no wake is lost: the deposit is in the queue, passes a barrier, then reads the flag
    /// of the full table; the boundary that finds its table no longer full lowers the flag,
    /// passes a barrier, then looks at the queue (`boundary_ended`): one of the two sees the
    /// other, so the deposit wakes, or that boundary asks for the lot that reads it.
    pub(crate) fn wake_for_deposit(&self, inbound: &TrackInbound) {
        let Some(waker) = self.waker_of(inbound) else {
            return;
        };
        core::sync::atomic::fence(Ordering::SeqCst);
        if !inbound.table_full.load(Ordering::Relaxed) && mark_taken_up(&inbound.wake_asked) {
            waker.wake();
        }
    }

    /// Wakes the service as it is, when the host set a waker: for what no mark of a track
    /// gathers (a track never opened).
    pub(crate) fn wake_service_now(&self) {
        if let Some(waker) = self.service_waker.get() {
            waker.wake();
        }
    }

    /// Wakes the service for events to sort, when the host set a waker: the first event emitted
    /// out of the sorter's thread since its last pass (`raise_pending`, whose mark gathers the
    /// others).
    pub(crate) fn wake_service_for_events(&self) {
        if let Some(waker) = self.service_waker.get() {
            waker.wake_for_events();
        }
    }

    /// Answers wait in the table of the track of `inbound` for room in the outbound queue:
    /// asks for room, so that the take of an envelope wakes that track through its mark.
    /// Whether the room came meanwhile, and the track must ask for the service itself.
    ///
    /// Why no wake is lost, and none is given twice. The track raises its bit (`raise`, a
    /// `fetch_or`, `Release`), then the bit of its group in `room_groups` (`raise`, a
    /// `fetch_or`, `Release`, every time: a track that skipped it because the bit was up, or
    /// because another track of its word raised that word, would hang on a raise not yet
    /// made), passes a barrier, then reads the room. The take pops an envelope, passes a
    /// barrier, then reads `room_groups` (`load`). Two sequentially consistent barriers: a
    /// write that happens before the one that comes first in their single order is seen, or a
    /// later write of the same atomic, by a read after the other (the coherence of the barriers
    /// of the memory model). So either the track sees the room, or the take sees the bit of the
    /// group up, or a later value of `room_groups`: the group exchanged for zero by another
    /// take, which then reads the word. The take that exchanges the group for zero (`take`, a
    /// `swap`, `Acquire`), before it reads the words, reads in the release sequence of the
    /// `raise` of every track whose group bit it took: those tracks' bits happen before its
    /// reads of their words, and of `room_words`, which their birth wrote before any of their
    /// boundaries (and which the barrier rule above covers as well). A bit of a group left up
    /// with no bit in its words costs a take a visit of the group, never a wake. The take
    /// lowers the bits it saw by one exchange of their word (`take`, a `swap`, `Acquire`), the
    /// track lowers its bit by one `lower` (a `fetch_and`, `Relaxed`): whoever finds the bit up
    /// as it lowers it, and only that one, wakes the track. Two takes: the exchange gives each
    /// bit to one.
    fn want_room_for(&self, inbound: &TrackInbound) -> bool {
        let (word, bit) = inbound.room_bit;
        // Never: a word for every number of a track. Without one, the track asks for itself.
        let Some(cell) = self.tracks_want_room.word(word) else {
            return true;
        };
        cell.raise(bit, Ordering::Release);
        self.room_groups
            .raise(room_group_bit(word), Ordering::Release);
        core::sync::atomic::fence(Ordering::SeqCst);
        self.has_out_room() && cell.lower(bit, Ordering::Relaxed)
    }

    /// The track of `inbound` closes or opens again: its answers that waited for room went
    /// with its old table, and its table is no longer full; its bit comes down, so that no
    /// take visits it for nothing.
    pub(crate) fn forget_room(&self, inbound: &TrackInbound) {
        let (word, bit) = inbound.room_bit;
        if let Some(word) = self.tracks_want_room.word(word) {
            word.lower_if_up(bit, Ordering::Relaxed);
        }
        inbound.table_full.store(false, Ordering::Relaxed);
        inbound.reads_wait_room.store(false, Ordering::Relaxed);
    }

    /// Wakes the service for what the lot of the track of `inbound` reads or goes on with (a call
    /// or an end of a job that entered its queue, what its boundary or its node 2 left), once
    /// between two reads of its queue; the work of node S2 has its own mark (`wake_service`). Without a waker set,
    /// one read. With one: a barrier, then one read of the mark when a wake is asked already;
    /// otherwise one exchange that raises it, and the one that raised it calls the waker.
    /// Lock-free, allocates nothing.
    ///
    /// Why no wake is lost (with `calls_about_to_be_read`). The invariant: a mark raised means
    /// a wake went after the last lowering, and a pass will lower the mark, then read the
    /// queue. A deposit puts its call, passes a barrier, reads the mark; a read lowers the
    /// mark, passes a barrier, reads the queue; the two barriers come one after the other. If
    /// the deposit's is first, the read sees the call. Otherwise the deposit sees the mark
    /// lowered, or raised by a deposit after the lowering, whose wake is on its way: it raises
    /// it and wakes, or the pass that wake brings reads the call. Two deposits: the exchange
    /// lets one wake. A mark never written down by a read needs no barrier there: a deposit
    /// that read misses finds it down and wakes, or raised by a later deposit, which woke.
    pub(crate) fn wake_service_for(&self, inbound: &TrackInbound) {
        // The call is in its queue; against the boundary, which lowers the mark then reads
        // the queue (`calls_about_to_be_read`): one of the two sees the other, so a deposit
        // that finds the mark raised is read by the pass that lowers it.
        if let Some(waker) = self.waker_of(inbound)
            && raise_mark(&inbound.wake_asked)
        {
            waker.wake();
        }
    }

    /// What a wake through the mark of the track of `inbound` calls (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): its
    /// own wake when it has one, the wake of the service otherwise; nothing on the thread that
    /// holds a track with its own wake, which plays its boundary at its own turn and is told
    /// what is left by the report of its boundary, nor without a waker set. One read of the
    /// own wake, and one of the number of this thread when it is set.
    fn waker_of<'a>(&'a self, inbound: &'a TrackInbound) -> Option<&'a dyn ServiceWaker> {
        match inbound.own_waker.get() {
            Some(own) => (!inbound.held_here()).then_some(own.as_ref()),
            None => self.service_waker.get().map(AsRef::as_ref),
        }
    }

    /// The boundary of the track of `inbound` is about to read its queue: the wake asked is
    /// spent, and the next deposit asks a new one. Called just before the read; a mark already
    /// down costs one read, and no barrier.
    pub(crate) fn calls_about_to_be_read(&self, inbound: &TrackInbound) {
        // The proof is with `wake_service_for`: only a mark written down needs the barrier,
        // against a deposit that puts its call then reads the mark. Without a waker, a deposit
        // never raises the mark, but a take of an envelope does, for answers of this track
        // that waited for room (`outbound_room_made`): it comes down here.
        lower_mark(&inbound.wake_asked);
    }

    /// The boundary of the track of `inbound` ends: what it left asks for the service again,
    /// once, and only when a lot can go on with it, so that no host has to look at the
    /// queues and no lot runs for nothing. Calls carried (cut by the budget, ends applied in
    /// several slices): the next lot goes on with them, the boundary asks now. Answers
    /// waiting for room in the outbound queue: only a take of an envelope frees it, the
    /// boundary asks for room (`outbound_room_made` wakes), and asks now only if room came
    /// meanwhile. Calls left in its queue because its read stopped for want of places in its
    /// tables (held by reads still with node 2, slices of the step before, calls the budget cut,
    /// whatever became of them since): the next lot goes on with them, the boundary asks now.
    /// Nothing left, and a read that went to the end of the queue: no atomic read.
    ///
    /// Its table left full of answers waiting for room (`TrackInbound::table_full`): the calls
    /// in its queue wait for a take of an envelope, which wakes the track; they neither keep
    /// it awake nor ask for a lot. Its table no longer full: the flag comes down, a barrier
    /// passes, and a call deposited while it was up asks for the next lot
    /// (`wake_for_deposit`). The flag is written only when it changes, and never read here.
    /// Whether it asks a lot of the track, which its report says (`BoundaryReport::goes_on`).
    pub(crate) fn boundary_ended(&self, inbound: &TrackInbound, left: BoundaryLeft) -> bool {
        let freed = left.table_full == Some(false);
        if let Some(table_full) = left.table_full {
            inbound.table_full.store(table_full, Ordering::Relaxed);
            if freed {
                // Against a deposit, which puts its call then reads the flag: one of the two
                // sees the other.
                core::sync::atomic::fence(Ordering::SeqCst);
            }
        }
        // One wake at most, whatever its reasons.
        let room_came = left.answers_wait && self.want_room_for(inbound);
        let goes_on = room_came
            || left.calls_carried
            || ((freed || (left.read_stopped && !left.answers_wait)) && {
                #[cfg(test)]
                crate::probe::count(crate::probe::Probe::LeftLook);
                !inbound.inbound.is_empty()
            });
        if goes_on {
            self.wake_service_for(inbound);
        }
        goes_on
    }

    /// Node 2 of `track` ends (`play_boundary_reads`): what it left asks for the service
    /// again, as the boundary does, through the mark of its track (`wake_service_for`), read
    /// played or not: one wake at most for all the tasks of the node, and none when a deposit
    /// after the boundary asked one already. Reads not begun before its deadline: the next
    /// lot plays them with a deadline of its own, node 2 asks now. Reads finished that found
    /// the outbound queue full: only a take of an envelope frees it, node 2 asks for room,
    /// and asks now only if room came meanwhile.
    ///
    /// Why the mark loses nothing here. The boundary of this step lowered it before node 2
    /// began, and the next boundary of the track lowers it only after this node 2 ended. A
    /// mark node 2 finds raised was raised after that lowering, so its wake went after it,
    /// and the lot it brings runs node 2 again, which finds in its table what this one left
    /// there before reading the mark (and node 1 of that lot puts out the answers finished).
    /// A mark found down: node 2 raises it and wakes.
    ///
    /// A node 2 that played nothing and left nothing: no atomic read; one that played reads:
    /// one look at its finished table; the track is found in the registry only when something
    /// is left. Whether it asks a lot of the track, which its report says (`ReadReport::goes_on`).
    pub(crate) fn reads_ended(&self, track: TrackId, reads_left: bool, answers_wait: bool) -> bool {
        if !reads_left && !answers_wait {
            return false;
        }
        match self.tracks.get(usize::from(track.to_raw())) {
            Some(inbound) => {
                // Raised before the bit of room, which an end put out off the boundary may
                // lower (`room_came_for`): that end then sees it.
                if answers_wait {
                    inbound.reads_wait_room.store(true, Ordering::Relaxed);
                }
                // Past the return above, no read left means answers wait.
                let goes_on = reads_left || self.want_room_for(inbound);
                if goes_on {
                    self.wake_service_for(inbound);
                }
                goes_on
            }
            // A track never opened: no table holds answers, no mark gathers the reads left.
            None if reads_left => {
                self.wake_service_now();
                true
            }
            None => false,
        }
    }

    /// The reads node 2 finished for `track` no longer wait for room: the boundary or node 2
    /// took them out of its table (`TrackInbound::reads_wait_room`). One read when none waited.
    pub(crate) fn reads_no_longer_wait(&self, track: TrackId) {
        if let Some(inbound) = self.tracks.get(usize::from(track.to_raw()))
            && inbound.reads_wait_room.load(Ordering::Relaxed)
        {
            inbound.reads_wait_room.store(false, Ordering::Relaxed);
        }
    }

    /// Answers of `track` were left waiting for room off its boundary (the end of a call held,
    /// `TrackCommands::answer_held`): the track asks for room. Whether room came meanwhile, its
    /// bit lowered by this ask: the caller then puts its answers out again itself, and asks
    /// again for what is left. `false`: the bit stays up, and the take of an envelope that makes
    /// room asks a lot of the track. A track without a word of room (never) asks a lot now.
    ///
    /// The bit is the track's, shared by all that waits for room there: lowered here, the wake a
    /// take would have brought to the others is asked now, when its table was left full, its
    /// queue holds calls, or reads its node 2 finished wait for room
    /// (`TrackInbound::reads_wait_room`). As a take does (`outbound_room_made`), the mark of the
    /// track is raised first, then its wake called when it has one: on the thread that holds a
    /// track with its own wake, the mark alone, which its boundary finds. No wake is lost, and
    /// no lot is asked for nothing.
    pub(crate) fn room_came_for(&self, track: TrackId) -> bool {
        let Some(inbound) = self.tracks.get(usize::from(track.to_raw())) else {
            return false;
        };
        if self.tracks_want_room.word(inbound.room_bit.0).is_none() {
            self.wake_service_for(inbound);
            return false;
        }
        let came = self.want_room_for(inbound);
        if !came {
            return false;
        }
        // The bit lowered may be the one node 2 raised past its flag: seen from here.
        core::sync::atomic::fence(Ordering::Acquire);
        let others_wait = inbound.reads_wait_room.load(Ordering::Relaxed)
            || inbound.table_full.load(Ordering::Relaxed)
            || !inbound.inbound.is_empty();
        if others_wait
            && raise_mark(&inbound.wake_asked)
            && let Some(waker) = self.waker_of(inbound)
        {
            waker.wake();
        }
        true
    }

    /// A pass of node S2 begins: the ends of global jobs its workers left for want of room
    /// in the global queue go behind the ends it serves first, unmarked, so that its list of
    /// those stays its own, filled and emptied by itself, and its count of what waits in it
    /// exact. A place per job in each: the move never finds that list full. Nothing left by
    /// a worker: one look at the list.
    pub(crate) fn take_ends_from_workers(&self) {
        if self.ends_from_workers.is_empty() {
            return;
        }
        for _ in 0..self.ends_from_workers.len() {
            let Some(envelope) = self.ends_from_workers.pop() else {
                break;
            };
            if let Err(back) = self.poses.push(envelope) {
                // Never: a place per job. Left for the next pass, in its list.
                if self.ends_from_workers.push(back).is_err() {
                    return;
                }
            }
        }
    }

    /// A pass of node S2 ends: what the budget of its lot cut (the global queue, the ends in
    /// slices, the starts held, a retry of the commands that wait for what a job holds, each
    /// left at the head of its list and counted under the budget), and the ends whose next
    /// slice is due, go on at the next lot, which begins an element whatever its budget: when
    /// `goes_on`, the pass asks now, through the mark of the global work (`wake_service`), which
    /// the service lot of the main track serves. What waits for room is asked by the take of an
    /// envelope (`wait_for_room`). Nothing left: no atomic read.
    pub(crate) fn service_pass_ended(&self, goes_on: bool) {
        if goes_on {
            self.wake_service();
        }
    }

    /// A track closes: a call that waits for its world ends at the next pass of node S2, asked
    /// for now. None waiting: two atomic reads.
    pub(crate) fn closed_track_wakes_the_lends(&self) {
        if self.lends_waiting() {
            self.lends_carried.store(true, Ordering::Release);
            self.wake_service();
        }
    }

    /// Whether the stop of the host waits in its place for this boundary of the main track,
    /// read just after the boundary lowered its mark and before it reads its queue: a stop
    /// held then was deposited after the calls this read finds, its source's calls before it
    /// among them. One atomic read.
    pub(crate) fn stop_waits_for_the_read(&self) -> bool {
        self.stop_state.load(Ordering::Acquire) == STOP_HELD
    }

    /// The boundary of the main track that found the stop held read the calls deposited before
    /// it, handed the global ones to the global queue, or could not for want of room that
    /// stays: the stop is released, after the envelopes the global queue holds now, its head
    /// included (`global_front`, taken first by node S2), and node S2 is woken. Never during a
    /// pass of node S2, another lot of the main track (the proof is with
    /// `ServicePass::run_the_stop`): the count is not taken from under a pass.
    ///
    /// Why a stop released before the gate deposited it is not lost: the gate takes the place,
    /// then deposits the stop, passes a sequentially consistent barrier and reads the state
    /// (`stop_in_its_place`); this release writes the state, then passes such a barrier, before
    /// any lot that follows it reads the lane (node S2, the conductor's `global_work`). One of
    /// the two sees the other: either node S2 and `global_work` find the stop in the lane, or
    /// the gate reads `STOP_RELEASED` and wakes node S2 itself. Until then, a lane found empty
    /// is no global work, and no pass asks for another.
    pub(crate) fn release_stop(&self) {
        if self.release_stop_quietly() {
            self.wake_service();
        }
    }

    /// `release_stop` without the wake of node S2: for the head of a pass of node S2 itself,
    /// which runs the stop at its end (`release_stop_without_main_track`), no lot more asked for
    /// it (DEC-080). The barrier against the deposit of the gate stays. Whether it released the
    /// stop: `release_stop` wakes node S2 then.
    fn release_stop_quietly(&self) -> bool {
        self.stop_ahead.store(
            self.global_queue.len() + self.global_front.len(),
            Ordering::Relaxed,
        );
        let released = self
            .stop_state
            .compare_exchange(
                STOP_HELD,
                STOP_RELEASED,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok();
        if released {
            // Against the deposit of the gate (see above): one of the two sees the other.
            fence(Ordering::SeqCst);
        }
        released
    }

    /// Releases the stop of the host held in its place when the main track is closed, in a host
    /// whose program holds the main track (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): no boundary of it will ever
    /// release it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1). **The one
    /// rule, the one call**: node S2 calls it, at the head of each of its passes
    /// (`apply_global_writes`), in the lot of the service, once the mark of the global work is
    /// down, so that a gate that deposits the stop after this read finds the mark down and wakes
    /// the service again; no loop of a host calls it besides. In any other host (the facade or a
    /// conductor holds the main track) it reads one atomic word, and does nothing. The gate and
    /// the closing of the track only wake the service. Never during a pass, as `release_stop`: at
    /// its head, before it takes anything. The calls before the stop were all answered by the
    /// closing (`close_track_for_good`, `close_track`), and the global calls they handed on are in
    /// the global queue already, counted before the stop: the order is kept. The pass that
    /// releases it runs it at its end: it raises no mark and wakes nobody (DEC-080).
    pub(crate) fn release_stop_without_main_track(&self) {
        if self.stop_state.load(Ordering::Acquire) != STOP_HELD
            || self.main_held_by_program().is_none()
            || self.track(TrackId::MAIN).is_some()
        {
            return;
        }
        self.release_stop_quietly();
    }

    /// A lot of `ticks` steps of `track` from its step `first` is about to leave: the step a
    /// replay of `script.run` holds the track at, when it cuts that lot (the lot then plans the
    /// steps before it alone, `planned_up_to`); `None` when the lot goes whole, or for a track
    /// whose place was never opened
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
    /// 005-commandes-la-porte-unique-et-l-enveloppe.md, « La piste principale attend la ligne de
    /// son pas »). The end of the lot is written first, then the hold read, both sequentially
    /// consistent; the first turn of a replay writes its hold first, then reads that end
    /// (`planned_next`): one of the two sees the other, so a replay never starts at a step a lot
    /// planned without its hold. One store and one load, no lock, nothing allocated.
    pub fn plan_steps(&self, track: TrackId, first: TickIndex, ticks: u32) -> Option<TickIndex> {
        let inbound = self.tracks.get(usize::from(track.to_raw()))?;
        let end = first.0.saturating_add(u64::from(ticks));
        inbound.planned_next.store(end, Ordering::SeqCst);
        let hold = inbound.replay_hold.load(Ordering::SeqCst);
        // Another track past the step of a version applies it at once: it waits no more.
        let ahead = track == TrackId::MAIN || hold >= first.0;
        (hold < end && ahead).then_some(TickIndex(hold))
    }

    /// The lot of `track` that `plan_steps` cut plans the steps before `end` alone: the first
    /// step no lot planned is `end`. Nothing for a track whose place was never opened.
    pub fn planned_up_to(&self, track: TrackId, end: TickIndex) {
        if let Some(inbound) = self.tracks.get(usize::from(track.to_raw())) {
            inbound.planned_next.store(end.0, Ordering::SeqCst);
        }
    }

    /// The first step of `track` no lot planned yet, as the loop wrote it (`plan_steps`); 0 for a
    /// track whose place was never opened, or whose lots no loop plans.
    pub fn planned_next(&self, track: TrackId) -> u64 {
        self.tracks
            .get(usize::from(track.to_raw()))
            .map_or(0, |inbound| inbound.planned_next.load(Ordering::SeqCst))
    }

    /// The step the replays of `script.run` hold `track` at: no lot plans it until the line of
    /// that step is given (`plan_steps`). `None` while no replay holds it. One atomic read.
    pub fn replay_hold(&self, track: TrackId) -> Option<TickIndex> {
        let inbound = self.tracks.get(usize::from(track.to_raw()))?;
        let hold = inbound.replay_hold.load(Ordering::Acquire);
        (hold != NO_REPLAY_HOLD).then_some(TickIndex(hold))
    }

    /// Publishes `hold` (`NO_REPLAY_HOLD`: none) as the step the replays hold `track` at:
    /// whether it rose, or went, so that the caller wakes the loop. Written on the place of the
    /// track, open or not, as `plan_steps` reads it: a replay that ends while the table is closed
    /// lets its hold go. `false` for a track whose place was never opened.
    pub(crate) fn swap_replay_hold(&self, track: TrackId, hold: u64) -> bool {
        self.tracks
            .get(usize::from(track.to_raw()))
            .is_some_and(|inbound| inbound.replay_hold.swap(hold, Ordering::SeqCst) < hold)
    }

    /// `script.hold_max_ms`, in nanoseconds: the longest a track waits for the line a replay
    /// holds it for; past it, its lots plan their steps whole. 0: a track never waits.
    pub fn replay_hold_max_ns(&self) -> u64 {
        u64::from(LiveSettings::get(&self.live.script_hold_max_ms)).saturating_mul(NS_PER_MS)
    }

    /// `command.stop_wait_max_ms`: the longest a stop waits for who does not move, the calls
    /// stuck before it as the client of a server that does not read its answer.
    pub fn stop_wait_max(&self) -> core::time::Duration {
        let wait_ms = LiveSettings::get(&self.live.stop_wait_max_ms);
        core::time::Duration::from_millis(u64::from(wait_ms))
    }

    /// Whether calls wait for the boundary of `track`: its mark of wake raised, or calls in its
    /// queue it can read
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10):
    /// what the conductor reads for a track in pause or asleep, to give it its lot, and the node
    /// that closes a step for a track that would fall asleep. Calls in a queue whose boundary left
    /// its table full of answers waiting for room (`TrackInbound::table_full`) do not count: the
    /// take of an envelope that frees a place raises the mark
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A43.6). Three atomic reads at most, no lock; `false` for a track whose place
    /// was never opened.
    pub fn calls_waiting(&self, track: TrackId) -> bool {
        self.tracks
            .get(usize::from(track.to_raw()))
            .is_some_and(|inbound| {
                inbound.wake_asked.load(Ordering::Acquire)
                    || (!inbound.inbound.is_empty() && !inbound.table_full.load(Ordering::Relaxed))
            })
    }

    /// Whether global work waits for node S2, for the conductor's look at the service of the
    /// main track: a wait of an end gone whose module is still to be told, room made for what
    /// waits for it, a job the runner refused to close (`refused`), a start held whose `pending`
    /// now finds room (`has_out_room`); and, only while the waiting
    /// table of node S2 has a place for their answers (`global_waiting`), commands or ends of
    /// jobs in the global queue, ends applied in several slices going on, preparations due
    /// again past the last deadline, and the stop of the host released in its place, deposited
    /// in its lane and its due come (`stop_can_run`). With the table full, a pass could begin
    /// none of them: a take of the outbound queue makes room, and room made is work. A few
    /// atomic reads, no lock. A command that waits for what a job holds (`Prepared::Later`) is
    /// no work, nor a call that waits for the worlds of tracks (`lends_waiting`).
    pub fn global_work(&self) -> bool {
        self.endings_owed.owes()
            || self.room_made.load(Ordering::Acquire)
            || !self.refused.is_empty()
            || (!self.held_starts.is_empty() && self.has_out_room())
            || ((!self.global_queue.is_empty()
                || !self.global_front.is_empty()
                || !self.poses.is_empty()
                || !self.ends_from_workers.is_empty()
                || self.retry_carried.load(Ordering::Acquire)
                || self.lends_carried.load(Ordering::Acquire))
                && self.global_waiting.load(Ordering::Relaxed) < self.global_queue.capacity())
            || (self.stop_state.load(Ordering::Acquire) == STOP_RELEASED
                && self.stop_can_run()
                && self.stop_due_reached())
            || self.providers_answered()
    }

    /// Whether calls accepted wait for the worlds of tracks no lot lent yet. One look at a list.
    pub fn lends_waiting(&self) -> bool {
        !self.lend_waits.is_empty()
    }

    /// Whether a call the last pass of node S2 left waiting needs the world of `track`. What a host
    /// reads between two passes before it lets go of a track, at the demand of a call that came
    /// after that one (`world.track.close`): the two keep their order. None waiting: one look at a
    /// list.
    pub fn world_awaited(&self, track: TrackId) -> bool {
        self.lends_waiting()
            && self
                .tracks
                .get(usize::from(track.to_raw()))
                .is_some_and(|inbound| {
                    inbound.lend_awaited_at.load(Ordering::Relaxed)
                        == self.service_passes.load(Ordering::Relaxed)
                })
    }

    /// Whether a pass of node S2 that lends no world any more could end calls that wait for worlds
    /// (`lends_waiting`), its waiting table holding a place for their answers: what a host that
    /// closes reads to pass again. Two atomic reads.
    pub fn lends_to_end(&self) -> bool {
        self.lends_waiting()
            && self.global_waiting.load(Ordering::Relaxed) < self.global_queue.capacity()
    }

    /// Whether answers or progress of a provider outside the host wait for the pass of node S2
    /// (`service_providers`): one atomic read, none without the option `federation`.
    fn providers_answered(&self) -> bool {
        #[cfg(feature = "federation")]
        {
            self.federation
                .get()
                .is_some_and(|federation| federation.answered())
        }
        #[cfg(not(feature = "federation"))]
        false
    }

    /// Whether node S2 can run the stop of the host released in its place: deposited in its
    /// lane by the gate (a release that came before the deposit is followed by a wake of the
    /// gate, `release_stop`), and its own place free in the waiting table of node S2 (the
    /// capacity of the global queue plus `STOP_PLACES`, `global_waiting`), which only a take of
    /// the outbound queue frees. Two atomic reads.
    fn stop_can_run(&self) -> bool {
        !self.stop_lane.is_empty()
            && self.global_waiting.load(Ordering::Relaxed) < self.global_waiting_reserve()
    }

    /// The reserve of the waiting table of node S2: as many envelopes as the global queue holds
    /// calls, and the place of the answer of the stop of the host (`STOP_PLACES`).
    pub(crate) fn global_waiting_reserve(&self) -> usize {
        self.global_queue.capacity() + STOP_PLACES.get()
    }

    /// Whether no due of the stop of the host is still ahead (`stop_due`): none, judged, or
    /// past on the clock, read only while one is ahead.
    fn stop_due_reached(&self) -> bool {
        self.stop_due().is_none_or(|due| self.clock.now() >= due)
    }

    /// A look at the calls before the stop of the host held back for want of room, or at the
    /// reads before the stop still with node 2: by the boundary of the main track while it
    /// holds the stop (in its queue, behind its full tables, or with node 2), by node S2 once it
    /// is released (in the global queue, behind its full table); `moved` when this look moved
    /// one of them on (read from the queue, taken from the tables, played by node 2, taken from
    /// the global queue). Whether that blocking persists: no look moved one for
    /// `command.stop_wait_max_ms` since the look that found it or last saw it move, a time and
    /// not a count of lots. Only a call before the stop that moves starts the wait again, never
    /// a take of the outbound queue on its own: the answers of other tracks, which a reader
    /// takes as another track gives more, never move the calls before the stop, and would hold
    /// it back without end. A reader only slow, which takes the answers that hold the calls
    /// before the stop, moves them on at the lot its take wakes, and the stop waits its turn.
    /// Not yet: the due says when to look again (`stop_due`), unless a take wakes the lot
    /// first; a host at rest sleeps until it, no lot runs in between. The clock is read here
    /// only, while a stop waits behind such a blocking; nothing allocated.
    pub(crate) fn stop_blocking_persists(&self, moved: bool) -> bool {
        let due = self.stop_due.load(Ordering::Relaxed);
        // Found now, or seen to move: the wait starts again from now.
        let fresh = moved || due == NO_STOP_DUE;
        if !fresh && due == STOP_DUE_PASSED {
            return true;
        }
        let now = self.clock.now().0;
        let due = if fresh {
            let wait_ns = u64::from(LiveSettings::get(&self.live.stop_wait_max_ms)) * NS_PER_MS;
            now.saturating_add(wait_ns)
        } else {
            due
        };
        let persists = now >= due;
        self.stop_due.store(
            if persists { STOP_DUE_PASSED } else { due },
            Ordering::Relaxed,
        );
        persists
    }

    /// No blocking ahead of the stop of the host is followed any more: none was found, the
    /// budget cut the calls before it (the next lot, which the budget asks for, goes on), or the
    /// stop is past them. The next look at a blocking is its first.
    pub(crate) fn stop_blocking_ends(&self) {
        self.stop_due.store(NO_STOP_DUE, Ordering::Relaxed);
    }

    /// Node S2 finds no place for the answer of the stop of the host released in its place: no
    /// due is followed any more, the next look after a take that makes room (`room_made`) is
    /// the first. A blocking judged for good already stays judged, so that the stop passes the
    /// calls the same blocking holds once its place is free.
    pub(crate) fn stop_waits_for_its_place(&self) {
        if self.stop_due.load(Ordering::Relaxed) != STOP_DUE_PASSED {
            self.stop_blocking_ends();
        }
    }

    /// When the stop of the host, held back by calls stuck before it for want of room, or by reads
    /// before it still with node 2, may pass them (`command.stop_wait_max_ms`): an instant of the
    /// clock of the registry, by which a host at rest gives a lot of the main track (its boundary
    /// while it holds the stop, node S2 once released), which lets the stop pass if the blocking
    /// has not moved; `None` when no stop waits so. A take of the outbound queue wakes the host
    /// before, as it does for any answer that waits for room. One atomic read, no lock.
    pub fn stop_due(&self) -> Option<Nanos> {
        let due = self.stop_due.load(Ordering::Relaxed);
        (due != NO_STOP_DUE && due != STOP_DUE_PASSED).then_some(Nanos(due))
    }

    /// `stop_due`, for a host that gives its lots by the marks of the registry (the conductor), as
    /// it is about to sleep, while the stop waits behind calls held for want of room or reads
    /// before it still with node 2: it sleeps until the due at the latest. Once it is past, the lot
    /// that looks again is asked at once, by its mark (that of the main track while its boundary
    /// holds the stop, that of the global work once released, and only while node S2 can run it,
    /// `stop_can_run`: a take of the outbound queue wakes it for its place), and `None`. One atomic
    /// read when no stop waits so; a read of the clock otherwise.
    pub fn stop_due_or_wake(&self) -> Option<Nanos> {
        let due = self.stop_due()?;
        if self.clock.now() < due {
            return Some(due);
        }
        match self.stop_state.load(Ordering::Acquire) {
            // By the mark of the main track as it is, not as a deposit (`wake_for_deposit`): the
            // stop is held most often behind a table full of answers waiting for room, which
            // keeps a deposit from waking the track. The stop was put in its place through an
            // open main track, so the track is found; closed since, no boundary reads it.
            // The mark goes up with a waker or without: a host without one reads it
            // (`calls_waiting`).
            STOP_HELD => {
                if let Some(main) = self.track(TrackId::MAIN)
                    && raise_mark(&main.wake_asked)
                    && let Some(waker) = self.waker_of(main)
                {
                    waker.wake();
                }
            }
            STOP_RELEASED if self.stop_can_run() => {
                self.wake_service();
            }
            _ => {}
        }
        None
    }

    /// The entry point took an envelope from the outbound queue: when node S2, the boundary or
    /// node 2 of a track left something that waits for room there, it has work, and the
    /// service is woken: the mark of the global work raised once until node S2 runs, when a
    /// waker is set; for the tracks, the mark of each whose bit of `tracks_want_room` is up,
    /// so that a track asleep or in pause gets its lot
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A43.3), with a waker or without (a host without one reads `calls_waiting`
    /// itself); one call of the waker for all the marks it raised. No track waits: one read of
    /// `room_groups`, and the waker is not looked at; otherwise one read per word of each group
    /// whose bit is up, up to `room_words`.
    ///
    /// Why no wake is lost: a sequentially consistent barrier here, after the pop, against the
    /// end of a pass of node S2 (`wait_for_room`) and the end of a boundary or of a node 2 of a
    /// track (`want_room_for`), which write what they want, pass a barrier, then read the
    /// room: one of the two sees the other; a track's want is read through `room_groups`
    /// first (proof with `want_room_for`). The proof asks nothing of the inner orders of the
    /// queue. Why none is given twice to a track: its bit is lowered by one exchange of its
    /// word, here, or by the track itself (`want_room_for`); only the one that lowers it wakes.
    pub(crate) fn outbound_room_made(&self) {
        // Against the end of a pass of node S2 and the end of a boundary of a track, which
        // write what they want then read the room: one of the two sees the other.
        fence(Ordering::SeqCst);
        let for_service = self.room_wanted.load(Ordering::Relaxed)
            && !self.room_made.swap(true, Ordering::AcqRel);
        // Answers the boundary or node 2 of a track left waiting: the mark of each track whose
        // bit is up is raised, so that its lot comes asleep or in pause.
        let mut raised = false;
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::RoomWordRead);
        if self.room_groups.load(Ordering::Relaxed) != 0 {
            // The groups come down before their words are read: a bit raised meanwhile raises
            // its group again, for the next take.
            let groups = self.room_groups.take(Ordering::Acquire);
            let words = self.room_words.load(Ordering::Relaxed);
            for group in WordOnes::new(groups, 0) {
                let first = group * ROOM_GROUP_WORDS;
                let last = (first + ROOM_GROUP_WORDS).min(words);
                // Past `room_words`: no track born there.
                let Some(group) = self.tracks_want_room.words().get(first..last) else {
                    continue;
                };
                for (index, word) in (first..).zip(group) {
                    #[cfg(test)]
                    crate::probe::count(crate::probe::Probe::RoomWordRead);
                    if word.load(Ordering::Relaxed) == 0 {
                        continue;
                    }
                    for track in WordOnes::new(word.take(Ordering::Acquire), index * WORD_BITS) {
                        #[cfg(test)]
                        crate::probe::count(crate::probe::Probe::RoomVisit);
                        // Past the barrier at the head of this take: no barrier per track.
                        if let Some(inbound) = self.tracks.get(track)
                            && mark_taken_up(&inbound.wake_asked)
                        {
                            match inbound.own_waker.get() {
                                // A track with its own wake is woken by it, unless this take
                                // is its holder's: its mark raised, it plays at its own turn.
                                Some(own) => {
                                    if !inbound.held_here() {
                                        own.wake();
                                    }
                                }
                                None => raised = true,
                            }
                        }
                    }
                }
            }
        }
        if !for_service && !raised {
            return;
        }
        let Some(waker) = self.service_waker.get() else {
            return;
        };
        // The mark of the global work is raised, or node S2 would never get the pass the room
        // was made for, past the barrier at the head of this take; one wake for all the marks
        // this take raised.
        if (for_service && mark_taken_up(&*self.global_wake_asked)) || raised {
            waker.wake();
        }
    }

    /// Opens the ring of the record of the global commands, `session.calls_capacity` places,
    /// and keeps its reader for the commands of the session that read the record (as for the
    /// ring of a track): the frame takes it once, at its start, and lends it to node S2 by
    /// `GlobalInput::record`. Opened again, the reader follows the new ring. At
    /// `session.calls_capacity` 0, no record: no ring, nothing to read, `None`.
    pub fn open_global_record(&self) -> Option<SequencedRing<CallRecordEntry>> {
        let places = capacity(LiveSettings::get(&self.live.session_calls_capacity));
        let record = places.map(SequencedRing::new);
        self.publish_record(&self.global_record, record.as_ref());
        self.versions.reserve(places);
        record
    }

    /// An error of a command that needs a runner of jobs and has none.
    pub(crate) fn no_runner() -> CommandError {
        built(
            codes::UNAVAILABLE,
            "no runner of background jobs is installed in this host".to_owned(),
        )
    }
}

impl Registry {
    /// Sets the own wake of `track`, once for the life of the registry, the thread that calls
    /// becoming its holder (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): what goes through
    /// the mark of the track (a deposit, what its boundary or its node 2 leaves, room made for
    /// its answers) calls it in place of the wake of the service, and nothing on the holder's own
    /// thread. `false` when the place of the track was never opened, or has its wake already.
    pub fn set_track_waker(&self, track: TrackId, waker: Box<dyn ServiceWaker>) -> bool {
        let Some(inbound) = self.tracks.get(usize::from(track.to_raw())) else {
            return false;
        };
        if inbound.own_waker.set(waker).is_err() {
            return false;
        }
        inbound
            .holder
            .store(crate::events::thread_number(), Ordering::Release);
        true
    }

    /// The track the program of the host holds beside the main one, when it asked for one
    /// (`RegistryBuilder::program_track`; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    pub fn program_track(&self) -> Option<TrackId> {
        self.program_track
    }

    /// The track a call of `command` goes to when it names `asked`: the track of the program for a
    /// command of its sets, unless the call names another than the main track, which never plays
    /// them; otherwise the track asked, the main one by default. Without a track of the program,
    /// one read of a word written at the freeze.
    pub(crate) fn track_of_call(
        &self,
        asked: Option<TrackId>,
        command: Option<CommandId>,
    ) -> TrackId {
        let asked = asked.unwrap_or(TrackId::MAIN);
        match self.program_track {
            Some(program) if asked == TrackId::MAIN && self.is_of_program(command) => program,
            _ => asked,
        }
    }

    /// Whether `command` plays on the track of the program.
    pub(crate) fn is_of_program(&self, command: Option<CommandId>) -> bool {
        command
            .and_then(|id| self.commands.get(id.index()))
            .is_some_and(|command| command.of_program)
    }

    /// Whether `track` is open and has its own wake: two atomic reads.
    pub fn track_ready(&self, track: TrackId) -> bool {
        self.track(track)
            .is_some_and(|inbound| inbound.own_waker.get().is_some())
    }

    /// Whether the main track has its own wake, set once by the program that holds it: a host
    /// where the program, not the facade, holds the main track (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). One read.
    pub(crate) fn main_held_by_program(&self) -> Option<&TrackInbound> {
        self.tracks
            .get(usize::from(TrackId::MAIN.to_raw()))
            .filter(|inbound| inbound.own_waker.get().is_some())
    }

    /// Refuses an opening of `track` from another thread than its holder's, its own wake set: the
    /// wake stays right at the next generation (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    pub(crate) fn check_holder(&self, track: TrackId) -> Result<(), CommandError> {
        match self.tracks.get(usize::from(track.to_raw())) {
            Some(inbound) if inbound.own_waker.get().is_some() && !inbound.held_here() => {
                Err(built(
                    codes::INVALID_STATE,
                    format!(
                        "the track {track} is held by another thread, which alone opens it again"
                    ),
                ))
            }
            _ => Ok(()),
        }
    }

    /// What a take of an answer does, whatever queue it comes from (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): the
    /// end of a job is kept for `job.status` and `job.wait`; the answer to a call of a replay of
    /// `script.run` goes to its script, which it wakes (`None`). Off every frame.
    pub(crate) fn taken(&self, envelope: Box<Envelope>) -> Option<Box<Envelope>> {
        // The end of a job: kept for `job.status`, here, off every frame.
        if envelope.job.is_some() {
            self.keep_job_outcome(&envelope);
        }
        self.to_its_script(envelope)
    }
}

/// The template of `module_absent`: what to call.
static MODULE_ABSENT: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("add the module to the project, then rebuild"),
    Some("project.module.add"),
);

/// The template of `unknown_command`.
static UNKNOWN_COMMAND: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("look for the command by what it does"),
    Some(crate::COMMAND_SEARCH),
);

/// Lowers `mark`, a wake asked, then passes a barrier, so that the next deposit asks a new one;
/// a mark already down costs one read, and no barrier.
pub(crate) fn lower_mark<M: Mark>(mark: &M) {
    if mark.load(Ordering::Relaxed) {
        mark.store(false, Ordering::Relaxed);
        M::fence(Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::registry;
    use t3dd_base::test_support::Outcome;

    /// An observation that does nothing: the commands of the test of the near names.
    fn observe_nothing(
        _raw: &dyn t3dd_reflect::Reflect,
        _out: &mut dyn t3dd_reflect::Reflect,
        _ctx: &mut crate::context::ObserveCtx<'_>,
    ) -> crate::decl::HandlerResult {
        Ok(crate::decl::Applied::Done)
    }

    /// A command of the near names, named `name`.
    const fn near_command(name: &'static str) -> CommandDecl {
        CommandDecl::new(
            name,
            "A command of the test of the near names.",
            <crate::commands::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
            <crate::commands::NoResult as t3dd_reflect::Reflected>::TYPE_DESC,
            crate::decl::Entry::Observe(observe_nothing),
        )
        .examples(&[crate::decl::Example {
            args: "{}",
            result: None,
        }])
    }

    static DEMO_START: CommandDecl = near_command("demo.get_start");
    static DEMO_STATUS: CommandDecl = near_command("demo.get_status");

    /// Two names of the module `demo` that one typo of two letters swapped reaches.
    static NEAR_SET: crate::decl::CommandSet = crate::decl::CommandSet {
        module: Some(t3dd_base::ModuleName("demo")),
        commands: &[&DEMO_START, &DEMO_STATUS],
        topics: &[],
    };

    /// The registry of the test, with `demo.get_start` and `demo.get_status`.
    fn near_registry() -> Result<Registry, crate::error::RegistrationError> {
        crate::tests::registry_with(
            &crate::tests::settings(),
            crate::tests::host(true),
            |builder| builder.add_set(&NEAR_SET).map(|_| ()),
        )
    }

    #[test]
    fn an_unknown_command_with_two_letters_swapped_suggests_it_first() -> Outcome {
        let registry = near_registry()?;
        let near = registry.near_names("demo.get_stauts");
        assert_eq!(
            near.first().map(String::as_str),
            Some("demo.get_status"),
            "{near:?}"
        );
        assert!(near.iter().any(|name| name == "demo.get_start"), "{near:?}");
        Ok(())
    }

    #[test]
    fn near_names_allocates_only_its_answer() -> Outcome {
        let registry = near_registry()?;
        let mut near = Vec::new();
        let allocations = t3dd_base::test_support::allocations_of!(
            || near = registry.near_names("demo.get_stauts")
        );
        assert!(!near.is_empty());
        // The array of the nearest, the answer's array, and one text per name given.
        assert_eq!(allocations, 2 + u64::try_from(near.len())?, "{near:?}");
        Ok(())
    }

    /// A reload keeps the generation of the names it knew, whatever their rank, and gives its own
    /// to the new ones: at every reload, not only the first.
    #[test]
    fn a_reload_gives_its_generation_to_the_new_names_alone() -> Outcome {
        let of = |registry: &Registry, name: &str| {
            registry
                .commands
                .iter()
                .find(|command| command.decl.name == name)
                .map(|command| command.generation)
        };
        let first = registry()?;
        let reload = |before: &Registry| {
            crate::tests::registry_with(
                &crate::tests::settings(),
                crate::tests::host(true),
                |builder| builder.after(before).add_set(&NEAR_SET).map(|_| ()),
            )
        };
        let second = reload(&first)?;
        let third = reload(&second)?;
        assert!(first.generation() < second.generation());
        assert!(second.generation() < third.generation());
        assert_eq!(of(&first, "demo.get_start"), None);
        for after in [&second, &third] {
            for command in &first.commands {
                assert_eq!(of(after, command.decl.name), Some(command.generation));
            }
            for new in ["demo.get_start", "demo.get_status"] {
                assert_eq!(of(after, new), Some(second.generation()), "{new}");
            }
        }
        Ok(())
    }

    /// The threads that take numbers at once.
    const TAKERS: usize = 8;
    /// The numbers each thread asks for.
    const TAKES_PER_TAKER: usize = 10_000;
    /// The numbers left when the race for the last ones begins: fewer than the threads ask
    /// for together, so that they run out during the race.
    const LEFT_AT_THE_END: u32 = 64;

    /// What the threads took, racing on one registry.
    fn race(registry: &Registry) -> Outcome<Vec<u32>> {
        let taken = std::thread::scope(|scope| {
            let takers: Vec<_> = (0..TAKERS)
                .map(|_| {
                    scope.spawn(|| {
                        (0..TAKES_PER_TAKER)
                            .filter_map(|_| registry.take_source_number())
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            takers
                .into_iter()
                .map(|taker| taker.join())
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| "a taker panicked")?;
        Ok(taken.into_iter().flatten().collect())
    }

    #[test]
    fn source_numbers_never_come_twice() -> Outcome {
        // A registry just frozen: the threads together take 1 to the count they asked for,
        // each once, 0 never.
        let fresh = registry()?;
        let mut taken = race(&fresh)?;
        taken.sort_unstable();
        let asked = u32::try_from(TAKERS * TAKES_PER_TAKER)?;
        assert!(!taken.contains(&0), "0 is never given");
        assert_eq!(taken.first(), Some(&1), "the first number is 1");
        let before = taken.len();
        taken.dedup();
        assert_eq!(taken.len(), before, "a number was given twice");
        assert_eq!(taken, (1..=asked).collect::<Vec<_>>());

        // The race for the last numbers, the count brought near its end (no four billion
        // takes): exactly the numbers left are given, each once, none of a reserved source,
        // and none ever after.
        let nearly_spent = registry()?;
        let end = crate::ids::LOCAL_SOURCE_FIRST;
        let last_before_race = end - 1 - LEFT_AT_THE_END;
        nearly_spent
            .source_numbers
            .store(u64::from(last_before_race), Ordering::Relaxed);
        // Two of them go to replays, the last ones; the live sources take all the others.
        let replays = [end - 1, end - 2];
        assert_eq!(nearly_spent.take_replay_number(), Some(replays[0]));
        assert_eq!(nearly_spent.take_replay_number(), Some(replays[1]));
        let mut taken = race(&nearly_spent)?;
        taken.sort_unstable();
        assert_eq!(
            taken,
            (last_before_race + 1..replays[1]).collect::<Vec<_>>(),
            "the numbers left, each once, then none"
        );
        let spent = nearly_spent.source_numbers.load(Ordering::Relaxed);
        assert!(
            race(&nearly_spent)?.is_empty() && nearly_spent.take_replay_number().is_none(),
            "spent, none is given again, to a source nor to a replay"
        );
        assert_eq!(
            nearly_spent.source_numbers.load(Ordering::Relaxed),
            spent,
            "spent, the count never moves again"
        );
        // Which of them are replays of `script.run`.
        for run in replays {
            assert!(nearly_spent.is_script_run(run));
        }
        for other in [0, 1, replays[1] - 1] {
            assert!(!nearly_spent.is_script_run(other));
        }
        assert!(!fresh.is_script_run(replays[0]), "none given there");
        Ok(())
    }

    #[test]
    fn a_job_without_a_source_never_takes_the_number_of_no_call() {
        let counters = Counters {
            job_invocations: AtomicU32::new(u32::MAX - 1),
            ..Counters::default()
        };
        let drawn: Vec<u32> = (0..3).map(|_| counters.next_job_invocation()).collect();
        assert_eq!(drawn, [u32::MAX, 1, 2]);
    }
}
