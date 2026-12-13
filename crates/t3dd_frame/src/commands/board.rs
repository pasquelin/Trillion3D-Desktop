//! The state of the loop, published by the conductor at the end of each of its cycles and read
//! by the commands without a lock (`docs/design/frame.md` §5, §9): one ring of records per
//! track and per output stage, and one for the conductor, each read at its newest record.
//!
//! The conductor marks each track and each stage it changes (`TouchedMarks`, a bit each, under
//! the room reserved when the track or the stage is added); the board builds the record of the
//! tracks and stages marked alone, from the conductor's own state, and writes it only when it
//! changed: a track the cycle did not touch costs its share of a word of bits. The ring of a
//! track or a stage is made the first time its number is seen, as the table of tracks grows, off
//! the steady state; then a cycle allocates nothing. The readers find the rings through a table
//! set once per number, read without a lock.

use core::convert::Infallible;
use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwap;

use t3dd_base::{Nanos, TrackId};
use t3dd_collections::{BitSet, FixedRecord, RingRead, RingReader, SequencedRing};

use crate::clock::{ClockMode, Due, StepMode, tick_start};
use crate::clock_source::{ClockSourceKind, ClockSourceState};
use crate::conductor::{
    ConductorStatus, FrameConductor, LatenessReader, LotKind, MainServiceLoad, OutputId,
    ViewRunState, WaitMethod, WaitPrecision,
};
use crate::track::{SimTrack, TrackRole, TrackState, TrackTable};

/// Fixed (structure): the records a ring of the board keeps, the one a reader may be reading
/// and the ones written meanwhile; only the newest is ever read.
const BOARD_RECORDS: NonZeroUsize = NonZeroUsize::MIN.saturating_add(3);

/// Fixed (structure): the numbers of one chunk of the table of the readers, made when its
/// first number is seen.
const CHUNK: usize = 256;

/// Fixed (structure): the chunks of the table of the readers, enough for every number a track
/// may have; the number of a stage has the same width.
const CHUNKS: usize = TrackId::NUMBERS / CHUNK;

/// Fixed (format): the word of an absent value. No step, instant, track or stage reaches it.
const ABSENT: u64 = u64::MAX;

/// The word of `value`, or `ABSENT`.
fn opt(value: Option<u64>) -> u64 {
    value.unwrap_or(ABSENT)
}

/// The value of `word`, unless it is `ABSENT`.
fn read_opt(word: u64) -> Option<u64> {
    (word != ABSENT).then_some(word)
}

/// Writes the words of a record, in their order.
struct WordsOut<'a> {
    out: &'a mut [u64],
    at: usize,
}

impl WordsOut<'_> {
    fn put(&mut self, word: u64) {
        if let Some(slot) = self.out.get_mut(self.at) {
            *slot = word;
        }
        self.at += 1;
    }
}

/// Reads the words of a record back, in the order they were written.
struct WordsIn<'a> {
    words: &'a [u64],
    at: usize,
}

impl WordsIn<'_> {
    fn take(&mut self) -> u64 {
        let word = self.words.get(self.at).copied().unwrap_or(ABSENT);
        self.at += 1;
        word
    }

    fn flag(&mut self) -> bool {
        self.take() != 0
    }

    fn small(&mut self) -> u32 {
        t3dd_base::noise::saturated_u32_of(self.take())
    }

    /// The number of a track or a stage.
    fn number(&mut self) -> u16 {
        u16::try_from(self.take()).unwrap_or(u16::MAX)
    }

    /// The number of a track or a stage, unless it is absent.
    fn opt_number(&mut self) -> Option<u16> {
        read_opt(self.take()).and_then(|word| u16::try_from(word).ok())
    }
}

/// What a track is to the others, as the board keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoleWord {
    /// The world that holds the truth.
    Authority,
    /// A copy in lockstep with the track it follows.
    Mirror,
    /// A world that predicts and corrects itself.
    Predicting,
    /// A preview or the editor's world.
    View,
}

// Every variant at its rank, the word the board keeps it as.
t3dd_base::define_choice_table!(pub(crate) RoleWord {
    Authority,
    Mirror,
    Predicting,
    View
} read);

impl RoleWord {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Authority => "authority",
            Self::Mirror => "mirror",
            Self::Predicting => "predicting",
            Self::View => "view",
        }
    }
}

/// Whether a track plays, as the board keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StateWord {
    /// It plays its steps when they are due.
    Awake,
    /// Its steps are proven empty and are not played.
    Asleep,
    /// It plays no step.
    Paused,
}

// Every variant at its rank, the word the board keeps it as.
t3dd_base::define_choice_table!(pub(crate) StateWord {
    Awake,
    Asleep,
    Paused
} read);

impl StateWord {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Awake => "awake",
            Self::Asleep => "asleep",
            Self::Paused => "paused",
        }
    }
}

/// When the next step of a track is due, as the board keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DueWord {
    /// At a real instant.
    At,
    /// At once.
    Now,
    /// With the next image of the phase master.
    NextImage,
    /// At the next beat of the external source.
    NextBeat,
}

// Every variant at its rank, the word the board keeps it as.
t3dd_base::define_choice_table!(pub(crate) DueWord {
    At,
    Now,
    NextImage,
    NextBeat
} read);

impl DueWord {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::At => "at",
            Self::Now => "now",
            Self::NextImage => "next_image",
            Self::NextBeat => "next_beat",
        }
    }
}

/// The word of a variant of rank `rank`, in a record of the board or in an event: its rank.
pub(crate) const fn word_of(rank: usize) -> u64 {
    rank as u64
}

/// The variant numbered `word`, read back by `from_rank`; `absent` when the word names none.
fn variant<T>(from_rank: fn(usize) -> Option<T>, word: u64, absent: T) -> T {
    usize::try_from(word)
        .ok()
        .and_then(from_rank)
        .unwrap_or(absent)
}

/// The tracks and the output stages the conductor changed since the board last read them: a
/// bit each, in sets reserved when a track or a stage is added, never in a cycle. Every place of
/// the conductor that writes what the record of a track or of a stage reads marks it, whether a
/// board is set or not; the board builds the records of the marked alone, then clears them.
#[derive(Debug, Default)]
pub(crate) struct TouchedMarks {
    tracks: BitSet,
    stages: BitSet,
    /// The room of the two sets after their last reservation: in a construction of debugging,
    /// the board checks that no mark grew them in a cycle.
    #[cfg(debug_assertions)]
    room: (usize, usize),
}

impl TouchedMarks {
    /// Room for the marks of `tracks` tracks and `stages` stages: when a track or a stage is
    /// added, off the steady state. A set already as large is kept.
    pub(crate) fn reserve(&mut self, tracks: usize, stages: usize) {
        widen(&mut self.tracks, tracks);
        widen(&mut self.stages, stages);
        #[cfg(debug_assertions)]
        {
            self.room = (self.tracks.capacity(), self.stages.capacity());
        }
    }

    /// Marks the track `track`: a test of the room reserved, then the word read and written.
    #[inline]
    pub(crate) fn track(&mut self, track: TrackId) {
        self.tracks.insert(usize::from(track.to_raw()));
    }

    /// Marks the stage of rank `rank`.
    #[inline]
    pub(crate) fn stage(&mut self, rank: usize) {
        self.stages.insert(rank);
    }

    /// Marks every track of `table`: what a change of the whole table, off the frame, does.
    pub(crate) fn every_track(&mut self, table: &TrackTable) {
        for (track, _) in table.iter() {
            self.track(track);
        }
    }

    /// Marks the `stages` stages.
    pub(crate) fn every_stage(&mut self, stages: usize) {
        for rank in 0..stages {
            self.stage(rank);
        }
    }

    /// Clears the marks, their room kept: what the board does once it read them.
    pub(crate) fn clear(&mut self) {
        self.tracks.clear();
        self.stages.clear();
    }
}

/// Gives `set` room for the numbers under `bits`, off the steady state; its numbers are kept.
fn widen(set: &mut BitSet, bits: usize) {
    if set.capacity() < bits {
        let mut wider = BitSet::with_capacity(bits);
        wider.union_with(set);
        *set = wider;
    }
}

/// The state of one track, as its last cycle left it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TrackRecord {
    /// Whether the track exists: a removed track leaves one record that says it is gone.
    pub live: bool,
    /// Its number.
    pub track: u16,
    /// The number of its interned name.
    pub name: u32,
    /// Its role.
    pub role: RoleWord,
    /// The track its role follows, if any.
    pub authority: Option<u16>,
    /// The group it pauses and resumes with, if any.
    pub group: Option<u16>,
    /// Whether it plays.
    pub state: StateWord,
    /// Asleep, the first step not played; paused, the first step it has not played.
    pub state_tick: Option<u64>,
    /// Asleep, the step it wakes at by itself, if one was asked.
    pub wakes_at: Option<u64>,
    /// Its next step.
    pub next_tick: u64,
    /// The simulated instant its next step starts at, in nanoseconds.
    pub sim_ns: u64,
    /// The numerator of its rate.
    pub rate_num: u32,
    /// The denominator of its rate.
    pub rate_den: u32,
    /// Fixed or variable steps.
    pub step_mode: StepMode,
    /// How its steps become due.
    pub clock_mode: ClockMode,
    /// The bits of its speed against real time.
    pub speed_bits: u64,
    /// The most steps one lot plays, in effect.
    pub max_ticks_per_job: u32,
    /// The most steps due and not begun before the rest is dropped, in effect.
    pub max_backlog_ticks: u32,
    /// The most steps published and not taken, in effect.
    pub max_pending_ticks: u32,
    /// In lockstep, the steps of one image, in effect.
    pub lockstep_substeps: u32,
    /// The times it dropped time.
    pub drops: u64,
    /// The steps it dropped.
    pub dropped_ticks: u64,
    /// The real time it dropped, in nanoseconds.
    pub dropped_ns: u64,
    /// The steps it played.
    pub steps_played: u64,
    /// The steps it skipped asleep.
    pub steps_slept: u64,
    /// The sleeps it asked in a mode of its clock that keeps it awake.
    pub sleeps_held: u64,
    /// The slots of its ring asked (`frame.pipeline.slots`).
    pub slots_asked: u32,
    /// The slots of its ring in effect.
    pub slots: u32,
    /// Whether a lot of it is in flight.
    pub in_flight: bool,
    /// Whether, in lockstep, it waits for an output stage: none is held, it plays no step.
    pub waits_for_output: bool,
    /// Its lots of steps launched.
    pub step_lots: u64,
    /// Its lots of service launched.
    pub service_lots: u64,
    /// Its lots of steps the scheduler refused.
    pub step_lots_refused: u64,
    /// Its lots of service the scheduler refused.
    pub service_lots_refused: u64,
    /// How many entries wait in its dated queue.
    pub dated: u32,
    /// What its next step waits for.
    pub due: DueWord,
    /// The real instant its next step is due, when it is due at one.
    pub due_at: Option<u64>,
}

impl FixedRecord for TrackRecord {
    /// Fixed (format): the words of the record of a track, one per field.
    const WORDS: usize = 37;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        out.put(u64::from(self.live));
        out.put(u64::from(self.track));
        out.put(u64::from(self.name));
        out.put(word_of(self.role.rank()));
        out.put(opt(self.authority.map(u64::from)));
        out.put(opt(self.group.map(u64::from)));
        out.put(word_of(self.state.rank()));
        out.put(opt(self.state_tick));
        out.put(opt(self.wakes_at));
        out.put(self.next_tick);
        out.put(self.sim_ns);
        out.put(u64::from(self.rate_num));
        out.put(u64::from(self.rate_den));
        out.put(word_of(self.step_mode.rank()));
        out.put(word_of(self.clock_mode.rank()));
        out.put(self.speed_bits);
        out.put(u64::from(self.max_ticks_per_job));
        out.put(u64::from(self.max_backlog_ticks));
        out.put(u64::from(self.max_pending_ticks));
        out.put(u64::from(self.lockstep_substeps));
        out.put(self.drops);
        out.put(self.dropped_ticks);
        out.put(self.dropped_ns);
        out.put(self.steps_played);
        out.put(self.steps_slept);
        out.put(self.sleeps_held);
        out.put(u64::from(self.slots_asked));
        out.put(u64::from(self.slots));
        out.put(u64::from(self.in_flight));
        out.put(u64::from(self.waits_for_output));
        out.put(self.step_lots);
        out.put(self.service_lots);
        out.put(self.step_lots_refused);
        out.put(self.service_lots_refused);
        out.put(u64::from(self.dated));
        out.put(word_of(self.due.rank()));
        out.put(opt(self.due_at));
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        Self {
            live: words.flag(),
            track: words.number(),
            name: words.small(),
            role: variant(RoleWord::from_rank, words.take(), RoleWord::Authority),
            authority: words.opt_number(),
            group: words.opt_number(),
            state: variant(StateWord::from_rank, words.take(), StateWord::Awake),
            state_tick: read_opt(words.take()),
            wakes_at: read_opt(words.take()),
            next_tick: words.take(),
            sim_ns: words.take(),
            rate_num: words.small(),
            rate_den: words.small(),
            step_mode: variant(StepMode::from_rank, words.take(), StepMode::Fixed),
            clock_mode: variant(ClockMode::from_rank, words.take(), ClockMode::Realtime),
            speed_bits: words.take(),
            max_ticks_per_job: words.small(),
            max_backlog_ticks: words.small(),
            max_pending_ticks: words.small(),
            lockstep_substeps: words.small(),
            drops: words.take(),
            dropped_ticks: words.take(),
            dropped_ns: words.take(),
            steps_played: words.take(),
            steps_slept: words.take(),
            sleeps_held: words.take(),
            slots_asked: words.small(),
            slots: words.small(),
            in_flight: words.flag(),
            waits_for_output: words.flag(),
            step_lots: words.take(),
            service_lots: words.take(),
            step_lots_refused: words.take(),
            service_lots_refused: words.take(),
            dated: words.small(),
            due: variant(DueWord::from_rank, words.take(), DueWord::Now),
            due_at: read_opt(words.take()),
        }
    }
}

/// The state of one output stage, as the last cycle left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutputRecord {
    /// Whether a stage holds the place: a stage removed leaves one record that says it is gone.
    pub live: bool,
    /// Its number.
    pub output: u16,
    /// The generation of its place (`frame.md` amendment 39 point 5).
    pub generation: u32,
    /// Whether it leaves: its lease dropped, it goes once its image is home.
    pub leaving: bool,
    /// Its group of images, if it has one.
    pub group: Option<u32>,
    /// Whether it sets the phase of the simulation.
    pub master: bool,
    /// Its images launched.
    pub images: u64,
    /// Its images the scheduler refused.
    pub images_refused: u64,
    /// The steps it skipped to show newer ones.
    pub steps_skipped: u64,
    /// The time of its last image on the processor, in nanoseconds.
    pub cpu_ns: u64,
    /// The time of its last image on the graphics card, when the stage reported it.
    pub gpu_ns: Option<u64>,
    /// The time from the start of its image before the last to the start of its last one.
    pub period_ns: u64,
    /// How it draws (`frame.output.redraw`), by the rank of its rule (`OutputRedraw::rank`).
    pub redraw: u64,
    /// Why its last image left (`ImageReason`, by its rank), if one did.
    pub reason: Option<u64>,
    /// When its last image left, on the clock of the engine.
    pub last_image_ns: Option<u64>,
    /// Since when it rests, if it does, on the clock of the engine.
    pub rested_at_ns: Option<u64>,
    /// A stage that may skip and does not rest: the instant after which it counts as hidden if no
    /// image shows it before, on the clock of the engine.
    pub hidden_after_ns: Option<u64>,
}

impl FixedRecord for OutputRecord {
    /// Fixed (format): the words of the record of an output stage, one per field.
    const WORDS: usize = 17;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        out.put(u64::from(self.live));
        out.put(u64::from(self.output));
        out.put(u64::from(self.generation));
        out.put(u64::from(self.leaving));
        out.put(opt(self.group.map(u64::from)));
        out.put(u64::from(self.master));
        out.put(self.images);
        out.put(self.images_refused);
        out.put(self.steps_skipped);
        out.put(self.cpu_ns);
        out.put(opt(self.gpu_ns));
        out.put(self.period_ns);
        out.put(self.redraw);
        out.put(opt(self.reason));
        out.put(opt(self.last_image_ns));
        out.put(opt(self.rested_at_ns));
        out.put(opt(self.hidden_after_ns));
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        Self {
            live: words.flag(),
            output: words.number(),
            generation: words.small(),
            leaving: words.flag(),
            group: read_opt(words.take()).and_then(|group| u32::try_from(group).ok()),
            master: words.flag(),
            images: words.take(),
            images_refused: words.take(),
            steps_skipped: words.take(),
            cpu_ns: words.take(),
            gpu_ns: read_opt(words.take()),
            period_ns: words.take(),
            redraw: words.take(),
            reason: read_opt(words.take()),
            last_image_ns: read_opt(words.take()),
            rested_at_ns: read_opt(words.take()),
            hidden_after_ns: read_opt(words.take()),
        }
    }
}

/// The run of publications of one view on one track, as the last cycle left it (`frame.md`
/// amendment 38 point 15 (e)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ViewRecord {
    /// The track.
    pub(crate) track: u16,
    /// The output stage of the view.
    pub(crate) output: u16,
    /// The state of its run.
    pub(crate) state: ViewRunState,
    /// The complete publications its run opened on.
    pub(crate) completes: u64,
}

impl ViewRecord {
    /// The record of a ring of a run not written yet: never read, a ring empty is read as none.
    const EMPTY: Self = Self {
        track: u16::MAX,
        output: u16::MAX,
        state: ViewRunState::Closed,
        completes: 0,
    };
}

impl FixedRecord for ViewRecord {
    /// Fixed (format): the words of the record of a view on a track, one per field.
    const WORDS: usize = 4;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        out.put(u64::from(self.track));
        out.put(u64::from(self.output));
        out.put(word_of(self.state.rank()));
        out.put(self.completes);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        Self {
            track: words.number(),
            output: words.number(),
            state: variant(ViewRunState::from_rank, words.take(), ViewRunState::Closed),
            completes: words.take(),
        }
    }
}

/// The state of the conductor that a cycle seldom changes, as its last cycle left it: written
/// only when it changed. What changes at each cycle is in `CycleCounts`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConductorRecord {
    /// Its lots refused by the scheduler, by kind (steps, service, image).
    pub run_refused: [u64; LotKind::ALL.len()],
    /// Its lots that failed, by kind.
    pub stage_failed: [u64; LotKind::ALL.len()],
    /// What held its lots back, and the lots it launched for settings.
    pub holds: ConductorHolds,
    /// The main track, if any.
    pub main_track: Option<u16>,
    /// The stage that sets the phase, if any.
    pub phase_master: Option<u16>,
    /// Whether the name of the phase master named no stage and the loop fell back.
    pub master_fell_back: bool,
    /// How it waits.
    pub wait_method: WaitMethod,
    /// The period of an image it aims at, in nanoseconds, if any.
    pub frame_period_ns: Option<u64>,
    /// The kind of the external source that drives the loop, if one does.
    pub source: Option<ClockSourceKind>,
    /// The numerator of the rate of its beats.
    pub source_num: u32,
    /// The denominator of the rate of its beats.
    pub source_den: u32,
    /// Whether the source is lost.
    pub source_lost: bool,
    /// The times it was lost.
    pub source_losses: u64,
    /// The times it came back.
    pub source_restorations: u64,
    /// Its tallies: the journal, the main service, the births, the clocks, the images asked by
    /// the system and the output stages.
    pub tallies: ConductorTallies,
}

/// What held the lots of the conductor back, and the lots it launched for settings: kept in
/// its record, and flattened into the conductor of `frame.status`.
#[t3dd_command::command_result]
#[reflect(name = "frame.conductor_holds", default)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ConductorHolds {
    /// The cycles the main track's lot of service was held back by a mailbox
    /// (`frame.settings.held_back`).
    pub settings_held_back: u64,
    /// The lots of no step launched for a paused track with settings to apply.
    pub settings_only_lots: u64,
    /// The sleeping tracks woken by settings.
    pub woken_by_settings: u64,
    /// The lots that found no slot of their track to write in.
    pub slot_blocked: u64,
    /// The lots held back by `frame.pipeline.max_pending_ticks`.
    pub pending_blocked: u64,
    /// The graphs of service the scheduler refused to install.
    pub service_graphs_refused: u64,
}

/// The counts of the main service, held by the main track: kept as written last while that
/// state is out in a lot of service; in the record of the conductor, and flattened into the
/// conductor of `frame.status`.
#[t3dd_command::command_result]
#[reflect(name = "frame.main_service_counts", default)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MainServiceCounts {
    /// The swaps of the game code done.
    pub swaps: u64,
    /// The swaps of the game code that failed.
    pub swaps_failed: u64,
    /// The swaps whose pause or photo passed its cap (`frame.reload_overran`).
    pub swaps_overran: u64,
    /// The lots of service of the main track whose node S2 ended past the budget of the
    /// lot.
    pub overran: u64,
    /// What the last lot of service of the main track took up to the end of node S2, in
    /// nanoseconds.
    pub s2_ns: u64,
    /// The times node S1 read the budget of the lot again in the copies of the main track:
    /// at its first lot, then only after a version was applied to them.
    pub budget_reads: u64,
}

impl MainServiceCounts {
    /// The counts `load` holds.
    fn of(load: &MainServiceLoad) -> Self {
        Self {
            swaps: load.swaps,
            swaps_failed: load.swaps_failed,
            swaps_overran: load.swaps_overran,
            overran: load.overran,
            s2_ns: load.s2_ns,
            budget_reads: load.budget_reads,
        }
    }
}

/// The tallies of the conductor its record keeps beside its state, flattened into the
/// conductor of `frame.status`.
#[t3dd_command::command_result]
#[reflect(name = "frame.conductor_tallies", default)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ConductorTallies {
    /// The drains of the journal refused at rest, in the process: each woke the loop.
    pub drains_refused: u64,
    /// The counts of the main service.
    #[reflect(flatten)]
    pub main_service: MainServiceCounts,
    /// The tracks born at node S2 and added.
    pub births: u64,
    /// The births refused: by the table, by node S2, or when added.
    pub births_refused: u64,
    /// The graphs of steps a lot of service bound that the scheduler refused to install:
    /// the graph before stays.
    pub step_graphs_refused: u64,
    /// The reloads of the clock of a track put in place: its bounds, its steps per image
    /// and the ring they ask, back with its lot of service.
    pub clock_reloads: u64,
    /// The reloads of the clock of a track its world refused, waiting for its next lot of
    /// service.
    pub clock_reloads_refused: u64,
    /// The cycles that found an image asked by the system: a request, an image asked again
    /// after the scheduler refused it, or an empty pass. Never a cycle without a request.
    pub system_image_requests: u64,
    /// The requests of an image by the system that woke it at rest; in play, a request
    /// wakes nothing.
    pub system_image_wakes: u64,
    /// The lots of service of the main track that came back having done nothing: a source
    /// of lots for nothing, the first of each series said in the journal.
    pub service_lots_idle: u64,
    /// The output stages added: before the loop, or at the request of a module through the
    /// board of the outputs.
    pub stages_added: u64,
    /// The output stages removed: the lease of their module dropped, or the conductor
    /// closed.
    pub stages_removed: u64,
    /// The requests of stages given back to their module: every case of answer or place of
    /// the queue taken, or the conductor closed. The module asks again.
    pub stage_requests_refused: u64,
    /// The requests of stages whose lease dropped before the conductor applied them.
    pub stage_requests_cancelled: u64,
    /// The requests of stages in flight: deposited, and whose answer their module has not
    /// read yet.
    pub stage_requests_in_flight: u32,
    /// The bound of the requests in flight (`frame.output.stage_requests_max`).
    pub stage_requests_max: u32,
    /// The cycles at which a stage due waited for the image of its group out: two outputs of
    /// one graphics card, whose images leave in turn.
    pub group_waits: u64,
}

impl FixedRecord for ConductorRecord {
    /// Fixed (format): the words of the record of the conductor, one per field.
    const WORDS: usize = 45;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        for count in self.run_refused.iter().chain(&self.stage_failed) {
            out.put(*count);
        }
        let holds = &self.holds;
        out.put(holds.settings_held_back);
        out.put(holds.settings_only_lots);
        out.put(holds.woken_by_settings);
        out.put(holds.slot_blocked);
        out.put(holds.pending_blocked);
        out.put(holds.service_graphs_refused);
        out.put(opt(self.main_track.map(u64::from)));
        out.put(opt(self.phase_master.map(u64::from)));
        out.put(u64::from(self.master_fell_back));
        out.put(word_of(self.wait_method.rank()));
        out.put(opt(self.frame_period_ns));
        out.put(self.source.map_or(ABSENT, |kind| word_of(kind.rank())));
        out.put(u64::from(self.source_num));
        out.put(u64::from(self.source_den));
        out.put(u64::from(self.source_lost));
        out.put(self.source_losses);
        out.put(self.source_restorations);
        let tallies = &self.tallies;
        let service = &tallies.main_service;
        out.put(tallies.drains_refused);
        out.put(service.swaps);
        out.put(service.swaps_failed);
        out.put(service.swaps_overran);
        out.put(service.overran);
        out.put(service.s2_ns);
        out.put(service.budget_reads);
        out.put(tallies.births);
        out.put(tallies.births_refused);
        out.put(tallies.step_graphs_refused);
        out.put(tallies.clock_reloads);
        out.put(tallies.clock_reloads_refused);
        out.put(tallies.system_image_requests);
        out.put(tallies.system_image_wakes);
        out.put(tallies.service_lots_idle);
        out.put(tallies.stages_added);
        out.put(tallies.stages_removed);
        out.put(tallies.stage_requests_refused);
        out.put(tallies.stage_requests_cancelled);
        out.put(u64::from(tallies.stage_requests_in_flight));
        out.put(u64::from(tallies.stage_requests_max));
        out.put(tallies.group_waits);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        let mut run_refused = [0; LotKind::ALL.len()];
        for count in &mut run_refused {
            *count = words.take();
        }
        let mut stage_failed = [0; LotKind::ALL.len()];
        for count in &mut stage_failed {
            *count = words.take();
        }
        Self {
            run_refused,
            stage_failed,
            holds: ConductorHolds {
                settings_held_back: words.take(),
                settings_only_lots: words.take(),
                woken_by_settings: words.take(),
                slot_blocked: words.take(),
                pending_blocked: words.take(),
                service_graphs_refused: words.take(),
            },
            main_track: words.opt_number(),
            phase_master: words.opt_number(),
            master_fell_back: words.flag(),
            wait_method: variant(WaitMethod::from_rank, words.take(), WaitMethod::Park),
            frame_period_ns: read_opt(words.take()),
            source: read_opt(words.take())
                .map(|word| variant(ClockSourceKind::from_rank, word, ClockSourceKind::Test)),
            source_num: words.small(),
            source_den: words.small(),
            source_lost: words.flag(),
            source_losses: words.take(),
            source_restorations: words.take(),
            tallies: ConductorTallies {
                drains_refused: words.take(),
                main_service: MainServiceCounts {
                    swaps: words.take(),
                    swaps_failed: words.take(),
                    swaps_overran: words.take(),
                    overran: words.take(),
                    s2_ns: words.take(),
                    budget_reads: words.take(),
                },
                births: words.take(),
                births_refused: words.take(),
                step_graphs_refused: words.take(),
                clock_reloads: words.take(),
                clock_reloads_refused: words.take(),
                system_image_requests: words.take(),
                system_image_wakes: words.take(),
                service_lots_idle: words.take(),
                stages_added: words.take(),
                stages_removed: words.take(),
                stage_requests_refused: words.take(),
                stage_requests_cancelled: words.take(),
                stage_requests_in_flight: words.small(),
                stage_requests_max: words.small(),
                group_waits: words.take(),
            },
        }
    }
}

/// What changes at each cycle of the conductor, read apart from its record: written by plain
/// relaxed stores, read without any agreement between them (counters that go up, but
/// `in_flight`, a number of the moment, and two instants).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct CycleCounts {
    /// The instant of the cycle.
    pub(crate) now: u64,
    /// The instant it sleeps until; none: until woken.
    pub(crate) deadline: Option<u64>,
    /// Its cycles.
    pub(crate) cycles: u64,
    /// Its wakes at a deadline.
    pub(crate) wakes_at_deadline: u64,
    /// Its wakes before a deadline.
    pub(crate) wakes_woken: u64,
    /// The lots in flight.
    pub(crate) in_flight: u64,
    /// The beats of the external source received.
    pub(crate) source_beats: u64,
    /// The sleeps skipped because a lot was already back, or, at rest, because the system had
    /// asked for an image already: moved in play, by a lot back before the sleep.
    pub(crate) sleeps_skipped: u64,
}

/// The words of `CycleCounts`, one each.
#[derive(Debug, Default)]
struct CycleWords {
    now: AtomicU64,
    deadline: AtomicU64,
    cycles: AtomicU64,
    wakes_at_deadline: AtomicU64,
    wakes_woken: AtomicU64,
    in_flight: AtomicU64,
    source_beats: AtomicU64,
    sleeps_skipped: AtomicU64,
}

impl CycleWords {
    /// Writes `counts`: eight relaxed stores, no barrier.
    fn store(&self, counts: &CycleCounts) {
        self.now.store(counts.now, Ordering::Relaxed);
        self.deadline.store(opt(counts.deadline), Ordering::Relaxed);
        self.cycles.store(counts.cycles, Ordering::Relaxed);
        self.wakes_at_deadline
            .store(counts.wakes_at_deadline, Ordering::Relaxed);
        self.wakes_woken
            .store(counts.wakes_woken, Ordering::Relaxed);
        self.in_flight.store(counts.in_flight, Ordering::Relaxed);
        self.source_beats
            .store(counts.source_beats, Ordering::Relaxed);
        self.sleeps_skipped
            .store(counts.sleeps_skipped, Ordering::Relaxed);
    }

    /// Reads them, each on its own.
    fn load(&self) -> CycleCounts {
        CycleCounts {
            now: self.now.load(Ordering::Relaxed),
            deadline: read_opt(self.deadline.load(Ordering::Relaxed)),
            cycles: self.cycles.load(Ordering::Relaxed),
            wakes_at_deadline: self.wakes_at_deadline.load(Ordering::Relaxed),
            wakes_woken: self.wakes_woken.load(Ordering::Relaxed),
            in_flight: self.in_flight.load(Ordering::Relaxed),
            source_beats: self.source_beats.load(Ordering::Relaxed),
            sleeps_skipped: self.sleeps_skipped.load(Ordering::Relaxed),
        }
    }
}

/// Readers set once per number, found without a lock: chunks of `CHUNK` numbers, each made the
/// first time one of its numbers is seen.
struct ReaderTable<R: FixedRecord> {
    chunks: Box<[OnceLock<Chunk<R>>]>,
}

/// The readers of `CHUNK` numbers, each set once.
type Chunk<R> = Box<[OnceLock<RingReader<R>>]>;

impl<R: FixedRecord> ReaderTable<R> {
    fn new() -> Self {
        Self {
            chunks: (0..CHUNKS).map(|_| OnceLock::new()).collect(),
        }
    }

    /// The place of the number `at`.
    fn place(&self, at: usize) -> Option<&OnceLock<RingReader<R>>> {
        self.chunks.get(at / CHUNK)?.get()?.get(at % CHUNK)
    }

    /// Sets the reader of the number `at`, making its chunk if needed: off the steady state.
    fn set(&self, at: usize, reader: RingReader<R>) {
        let Some(chunk) = self.chunks.get(at / CHUNK) else {
            return;
        };
        let places = chunk.get_or_init(|| (0..CHUNK).map(|_| OnceLock::new()).collect());
        if let Some(place) = places.get(at % CHUNK) {
            // Set once: a number seen again keeps its ring.
            let _ = place.set(reader);
        }
    }

    /// The newest record of every number set, in the order of the numbers, until `visit`
    /// breaks: the records after it are not read.
    fn newest<B>(&self, mut visit: impl FnMut(R) -> ControlFlow<B>) -> ControlFlow<B> {
        for chunk in self.chunks.iter().filter_map(OnceLock::get) {
            for reader in chunk.iter().filter_map(OnceLock::get) {
                if let Some(record) = newest(reader) {
                    visit(record)?;
                }
            }
        }
        ControlFlow::Continue(())
    }
}

/// The readers of the runs of the views, by track: chunks of `CHUNK` tracks, each made the first
/// time one of its tracks has a view; each track a dense table, one reader per stage that may
/// skip, by its rank among them, which holds the number of the stage in its record. The table
/// of a track follows the stages there are: swapped whole when it grows, off the steady state,
/// and read without a lock. Every track a number may give has its place.
struct ViewTable {
    chunks: Box<[OnceLock<ViewChunk>]>,
}

/// The tables of `CHUNK` tracks, each made the first time its track has a view.
type ViewChunk = Box<[OnceLock<ArcSwap<Vec<RingReader<ViewRecord>>>>]>;

impl ViewTable {
    fn new() -> Self {
        Self {
            chunks: (0..CHUNKS).map(|_| OnceLock::new()).collect(),
        }
    }

    /// Gives the track numbered `track` the readers `readers`, one per stage that may skip:
    /// when its table grows or shrinks, off the steady state.
    fn publish(&self, track: usize, readers: Vec<RingReader<ViewRecord>>) {
        let Some(chunk) = self.chunks.get(track / CHUNK) else {
            return;
        };
        let tracks = chunk.get_or_init(|| (0..CHUNK).map(|_| OnceLock::new()).collect());
        if let Some(table) = tracks.get(track % CHUNK) {
            table
                .get_or_init(|| ArcSwap::from_pointee(Vec::new()))
                .store(Arc::new(readers));
        }
    }

    /// The newest record of every run, by track, then by rank.
    fn newest(&self, mut visit: impl FnMut(ViewRecord)) {
        for chunk in self.chunks.iter().filter_map(OnceLock::get) {
            for table in chunk.iter().filter_map(OnceLock::get) {
                for reader in table.load().iter() {
                    if let Some(record) = newest(reader) {
                        visit(record);
                    }
                }
            }
        }
    }

    /// The readers every table holds: what the tests bound.
    #[cfg(test)]
    fn cells(&self) -> usize {
        self.chunks
            .iter()
            .filter_map(OnceLock::get)
            .flat_map(|chunk| chunk.iter().filter_map(OnceLock::get))
            .map(|table| table.load().len())
            .sum()
    }
}

/// The newest record of `reader`: read again when the writer overwrote it meanwhile.
fn newest<R: FixedRecord>(reader: &RingReader<R>) -> Option<R> {
    loop {
        match reader.get(reader.newest()) {
            RingRead::Record(record) => return Some(record),
            RingRead::NotYet => return None,
            RingRead::Overwritten => {}
        }
    }
}

/// What the readers share: the ring of the conductor and the tables of the rings of the
/// tracks and of the stages.
struct BoardShared {
    conductor: RingReader<ConductorRecord>,
    cycle: CycleWords,
    /// The lateness of the wakes of the conductor, given once its board is set.
    lateness: OnceLock<LatenessReader>,
    tracks: ReaderTable<TrackRecord>,
    outputs: ReaderTable<OutputRecord>,
    /// The runs of the views, by track, then by stage.
    views: ViewTable,
    /// The records of tracks the board built: what proves a track not touched costs no record.
    #[cfg(test)]
    built: AtomicU64,
}

/// The reading end of the board, which the host publishes with the registry of the commands:
/// cloned at will, read from any thread, without a lock.
#[derive(Clone)]
pub struct StatusReader {
    shared: Arc<BoardShared>,
}

impl StatusReader {
    /// The newest record of the conductor; none before its first cycle.
    pub fn conductor(&self) -> Option<ConductorRecord> {
        newest(&self.shared.conductor)
    }

    /// What the last cycle of the conductor changed at once: its instant, its counts.
    pub(crate) fn cycle(&self) -> CycleCounts {
        self.shared.cycle.load()
    }

    /// The precision of the wakes of the conductor, its centiles computed now, on the calling
    /// thread; none before the board is set on a conductor.
    pub(crate) fn wait_precision(&self) -> Option<WaitPrecision> {
        self.shared.lateness.get().map(LatenessReader::precision)
    }

    /// The newest record of every track that exists, in the order of their numbers, until
    /// `visit` breaks: the tracks after it are not read.
    pub(crate) fn tracks<B>(
        &self,
        mut visit: impl FnMut(TrackRecord) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        self.shared.tracks.newest(|record| {
            if record.live {
                visit(record)
            } else {
                ControlFlow::Continue(())
            }
        })
    }

    /// The newest record of the track `track`, if it exists.
    pub(crate) fn track(&self, track: TrackId) -> Option<TrackRecord> {
        self.shared
            .tracks
            .place(usize::from(track.to_raw()))
            .and_then(OnceLock::get)
            .and_then(newest)
            .filter(|record| record.live)
    }

    /// The newest record of the run of every view on every track it was seen on.
    pub(crate) fn views(&self, visit: impl FnMut(ViewRecord)) {
        self.shared.views.newest(visit);
    }

    /// The newest record of every output stage, in the order of their numbers.
    pub(crate) fn outputs(&self, mut visit: impl FnMut(OutputRecord)) {
        let ControlFlow::<Infallible>::Continue(()) = self.shared.outputs.newest(|record| {
            visit(record);
            ControlFlow::Continue(())
        });
    }
}

/// The writing end of a ring of the board, with the record it wrote last.
struct Written<R: FixedRecord> {
    ring: SequencedRing<R>,
    last: R,
}

impl<R: FixedRecord + PartialEq> Written<R> {
    /// Writes `record` when it is not the last one written.
    fn write(&mut self, record: R) {
        if record != self.last {
            self.ring.push(record);
            self.last = record;
        }
    }
}

/// The writing end of the board, held by the conductor (`FrameConductor::set_status_board`),
/// which writes it at the end of each cycle.
pub struct StatusBoard {
    shared: Arc<BoardShared>,
    conductor: SequencedRing<ConductorRecord>,
    /// The record of the conductor written last; none before the first.
    conductor_last: Option<ConductorRecord>,
    /// How the conductor waits, read once from its waiter.
    wait_method: WaitMethod,
    tracks: Vec<Option<Written<TrackRecord>>>,
    outputs: Vec<Option<Written<OutputRecord>>>,
    /// The rings of the runs of the views, by track, then by the rank of the stage among those
    /// that may skip: as many as there are such stages.
    views: Vec<Vec<Written<ViewRecord>>>,
}

impl StatusBoard {
    /// A board, and its reading end, which the host publishes.
    pub fn new() -> (Self, StatusReader) {
        let conductor = SequencedRing::new(BOARD_RECORDS);
        let shared = Arc::new(BoardShared {
            conductor: conductor.reader(),
            cycle: CycleWords::default(),
            lateness: OnceLock::new(),
            tracks: ReaderTable::new(),
            outputs: ReaderTable::new(),
            views: ViewTable::new(),
            #[cfg(test)]
            built: AtomicU64::new(0),
        });
        let reader = StatusReader {
            shared: Arc::clone(&shared),
        };
        (
            Self {
                shared,
                conductor,
                conductor_last: None,
                wait_method: WaitMethod::Park,
                tracks: Vec::new(),
                outputs: Vec::new(),
                views: Vec::new(),
            },
            reader,
        )
    }

    /// Writes the state `conductor` holds at the cycle at `now`, which sleeps until
    /// `deadline`: the counts of the cycle, each track and stage it marked whose record
    /// changed, then the record of the conductor if it changed. The marks are cleared by the
    /// conductor once it is written.
    pub(crate) fn publish(
        &mut self,
        conductor: &mut FrameConductor,
        now: Nanos,
        deadline: Option<Nanos>,
    ) {
        let previous = self.service_counts();
        let service = conductor
            .main_service_load()
            .map_or(previous, |load| MainServiceCounts::of(load));
        let conductor = &*conductor;
        // Read once for the counts of the cycle and the record of the conductor.
        let status = conductor.status();
        let source = conductor.clock_source();
        self.shared
            .cycle
            .store(&cycle_counts(conductor, &status, source, now, deadline));
        let marks = conductor.touched();
        for at in marks.tracks.iter() {
            let Ok(raw) = u16::try_from(at) else {
                break;
            };
            let id = TrackId::from_raw(raw);
            match conductor.tracks().get(id) {
                Some(track) => {
                    #[cfg(test)]
                    self.shared.built.fetch_add(1, Ordering::Relaxed);
                    let record = track_record(conductor, id, track);
                    write_at(&mut self.tracks, &self.shared.tracks, at, record);
                    self.write_views(conductor, id, at);
                }
                // Removed: said once.
                None => self.retire_track(at),
            }
        }
        for rank in marks.stages.iter() {
            match output_record(conductor, rank) {
                Some(record) => write_at(&mut self.outputs, &self.shared.outputs, rank, record),
                // Its stage removed: said once.
                None => self.retire_output(rank),
            }
        }
        #[cfg(debug_assertions)]
        self.guard(conductor);
        let record = conductor_record(conductor, &status, source, service, self.wait_method);
        if self.conductor_last != Some(record) {
            self.conductor.push(record);
            self.conductor_last = Some(record);
        }
    }

    /// Reads the lateness of the wakes of the conductor through `lateness`, from its waiter:
    /// when the board is set on the conductor, off the frame. The commands compute its
    /// centiles; a cycle never walks its classes.
    pub(crate) fn read_lateness(&mut self, lateness: LatenessReader) {
        self.wait_method = lateness.method();
        // Set once: the board is set on one conductor, once, and never given back.
        let _ = self.shared.lateness.set(lateness);
    }

    /// The guard of a construction of debugging: every track and stage not marked is built
    /// again and must equal what the board wrote last, and no mark grew the room reserved. A
    /// place of the conductor that changes a track or a stage without marking it fails the test
    /// that takes its path.
    #[cfg(debug_assertions)]
    fn guard(&self, conductor: &FrameConductor) {
        let marks = conductor.touched();
        assert_eq!(
            (marks.tracks.capacity(), marks.stages.capacity()),
            marks.room,
            "a mark past the room reserved grew the marks in a cycle"
        );
        for (id, track) in conductor.tracks().iter() {
            let at = usize::from(id.to_raw());
            if marks.tracks.contains(at) {
                continue;
            }
            let written = self.tracks.get(at).and_then(Option::as_ref);
            assert_eq!(
                written.map(|written| written.last),
                Some(track_record(conductor, id, track)),
                "the track {at} changed and was not marked"
            );
            for output in 0..conductor.stage_places() {
                let written = conductor
                    .skipping_stages()
                    .iter()
                    .position(|&stage| usize::from(stage) == output)
                    .and_then(|rank| self.views.get(at)?.get(rank))
                    .map(|written| written.last);
                assert_eq!(
                    written,
                    view_record(conductor, id, output),
                    "the run of the view {output} on the track {at} changed and was not marked"
                );
            }
        }
        for (at, written) in self.tracks.iter().enumerate() {
            let Some(written) = written else {
                continue;
            };
            let gone = u16::try_from(at)
                .ok()
                .is_none_or(|raw| conductor.tracks().get(TrackId::from_raw(raw)).is_none());
            assert!(
                !gone || !written.last.live || marks.tracks.contains(at),
                "the track {at} was removed and not marked"
            );
        }
        for rank in 0..conductor.stage_places() {
            if marks.stages.contains(rank) {
                continue;
            }
            let written = self.outputs.get(rank).and_then(Option::as_ref);
            let record = output_record(conductor, rank);
            match record {
                Some(_) => assert_eq!(
                    written.map(|written| written.last),
                    record,
                    "the stage {rank} changed and was not marked"
                ),
                None => assert!(
                    written.is_none_or(|written| !written.last.live),
                    "the stage {rank} was removed and not marked"
                ),
            }
        }
    }

    /// The counts of the main service the board wrote last: the main track's state is not at
    /// home while its lot of service runs, and its counts are kept until it comes back.
    fn service_counts(&self) -> MainServiceCounts {
        self.conductor_last
            .map(|record| record.tallies.main_service)
            .unwrap_or_default()
    }

    /// Writes the run of each view on the track `id`, numbered `at`, whose record changed: the
    /// place of a pair is given the first time it is seen, off the steady state.
    fn write_views(&mut self, conductor: &FrameConductor, id: TrackId, at: usize) {
        if self.views.len() <= at {
            self.views.resize_with(at + 1, Vec::new);
        }
        let Some(rings) = self.views.get_mut(at) else {
            return;
        };
        let skipping = conductor.skipping_stages();
        if rings.len() != skipping.len() {
            // The stages that may skip changed in number: the table of the track follows them,
            // swapped whole, off the steady state.
            rings.truncate(skipping.len());
            for _ in rings.len()..skipping.len() {
                rings.push(Written {
                    ring: SequencedRing::new(BOARD_RECORDS),
                    last: ViewRecord::EMPTY,
                });
            }
            self.shared.views.publish(
                at,
                rings.iter().map(|written| written.ring.reader()).collect(),
            );
        }
        for (written, &output) in rings.iter_mut().zip(skipping) {
            let record = view_record(conductor, id, usize::from(output));
            debug_assert!(
                record.is_some(),
                "the stage {output}, which may skip, has no run on the track {at}"
            );
            if let Some(record) = record {
                written.write(record);
            }
        }
    }

    /// Writes once, for the stage numbered `at` that the board saw and the conductor no longer
    /// holds, that it is gone.
    fn retire_output(&mut self, at: usize) {
        if let Some(written) = self.outputs.get_mut(at).and_then(Option::as_mut)
            && written.last.live
        {
            let gone = OutputRecord {
                live: false,
                ..written.last
            };
            written.write(gone);
        }
    }

    /// Writes once, for the track numbered `at` that the board saw and the table no longer
    /// holds, that it is gone.
    fn retire_track(&mut self, at: usize) {
        if let Some(written) = self.tracks.get_mut(at).and_then(Option::as_mut)
            && written.last.live
        {
            let gone = TrackRecord {
                live: false,
                ..written.last
            };
            written.write(gone);
        }
    }
}

/// Writes `record` at the number `at` of `rings`, making its ring the first time the number is
/// seen, and telling the readers in `table`.
fn write_at<R: FixedRecord + PartialEq>(
    rings: &mut Vec<Option<Written<R>>>,
    table: &ReaderTable<R>,
    at: usize,
    record: R,
) {
    if rings.len() <= at {
        rings.resize_with(at + 1, || None);
    }
    let Some(place) = rings.get_mut(at) else {
        return;
    };
    match place {
        Some(written) => written.write(record),
        None => {
            let mut ring = SequencedRing::new(BOARD_RECORDS);
            ring.push(record);
            table.set(at, ring.reader());
            *place = Some(Written { ring, last: record });
        }
    }
}

/// The count of the kind `kind` in `counts`, kept in the order of `LotKind::rank`.
pub(super) fn count_of(counts: &[u64], kind: LotKind) -> u64 {
    counts.get(kind.rank()).copied().unwrap_or_default()
}

/// The record of the track `id`, `track` in the table of `conductor`.
fn track_record(conductor: &FrameConductor, id: TrackId, track: &SimTrack) -> TrackRecord {
    let clock = &track.clock;
    let (role, authority) = match track.role {
        TrackRole::Authority => (RoleWord::Authority, None),
        TrackRole::Mirror { authority } => (RoleWord::Mirror, Some(authority.to_raw())),
        TrackRole::Predicting { authority } => {
            (RoleWord::Predicting, authority.map(TrackId::to_raw))
        }
        TrackRole::View => (RoleWord::View, None),
    };
    let (state, state_tick, wakes_at) = match track.state {
        TrackState::Awake => (StateWord::Awake, None, None),
        TrackState::Asleep { since, until } => {
            (StateWord::Asleep, Some(since.0), until.map(|tick| tick.0))
        }
        TrackState::Paused { at } => (StateWord::Paused, Some(at.0), None),
    };
    let (due, due_at) = match clock.next_due() {
        Due::At(at) => (DueWord::At, Some(at.0)),
        Due::Now => (DueWord::Now, None),
        Due::NextImage => (DueWord::NextImage, None),
        Due::NextBeat => (DueWord::NextBeat, None),
    };
    let next = clock.next_tick();
    let limits = clock.limits();
    let dropped = clock.dropped();
    let counts = conductor.track_counts(id).unwrap_or_default();
    let narrow = |count: usize| t3dd_base::noise::saturated_u32(count);
    TrackRecord {
        live: true,
        track: id.to_raw(),
        name: track.name.raw(),
        role,
        authority,
        group: track.group().map(|group| group.to_raw()),
        state,
        state_tick,
        wakes_at,
        next_tick: next.0,
        sim_ns: tick_start(clock.anchor(), next).0,
        rate_num: clock.rate().num(),
        rate_den: clock.rate().den(),
        step_mode: clock.step_mode(),
        clock_mode: clock.mode(),
        speed_bits: clock.real_anchor().speed.as_f64().to_bits(),
        max_ticks_per_job: limits.max_ticks_per_job,
        max_backlog_ticks: limits.max_backlog_ticks,
        max_pending_ticks: limits.max_pending_ticks,
        lockstep_substeps: clock.lockstep_substeps(),
        drops: dropped.events,
        dropped_ticks: dropped.ticks,
        dropped_ns: dropped.real_ns,
        steps_played: counts.steps,
        steps_slept: track.steps_slept(),
        sleeps_held: counts.sleeps_held,
        slots_asked: narrow(counts.slots_asked),
        slots: narrow(counts.slots),
        in_flight: counts.in_flight,
        waits_for_output: clock.mode() == ClockMode::Lockstep && conductor.stage_count() == 0,
        step_lots: count_of(&counts.lots, LotKind::Step),
        service_lots: count_of(&counts.lots, LotKind::Service),
        step_lots_refused: count_of(&counts.refused, LotKind::Step),
        service_lots_refused: count_of(&counts.refused, LotKind::Service),
        dated: narrow(track.queue.len()),
        due,
        due_at,
    }
}

/// The record of the stage of rank `rank` of `conductor`, if it has one.
fn output_record(conductor: &FrameConductor, rank: usize) -> Option<OutputRecord> {
    let raw = u16::try_from(rank).ok()?;
    let output = OutputId(raw);
    let load = conductor.frame_load(output)?;
    let (images, images_refused) = conductor.output_images(output)?;
    let drawing = conductor.output_drawing(output)?;
    let (generation, leaving, group) = conductor.output_life(output)?;
    Some(OutputRecord {
        live: true,
        output: raw,
        generation,
        leaving,
        group,
        master: conductor
            .phase_master()
            .is_some_and(|(master, _)| master == output),
        images,
        images_refused,
        steps_skipped: conductor.steps_skipped(output).unwrap_or_default(),
        cpu_ns: load.cpu_ns,
        gpu_ns: load.gpu_ns,
        period_ns: load.period_ns,
        redraw: word_of(drawing.redraw.rank()),
        reason: drawing.reason.map(|reason| word_of(reason.rank())),
        last_image_ns: drawing.last_image.map(|at| at.0),
        rested_at_ns: drawing.rested_at.map(|at| at.0),
        hidden_after_ns: drawing.hidden_after.map(|at| at.0),
    })
}

/// The record of the run of the view of index `output` on the track `id` of `conductor`, if the
/// stage may skip.
fn view_record(conductor: &FrameConductor, id: TrackId, output: usize) -> Option<ViewRecord> {
    let (state, completes) = conductor.view_run(id, output)?;
    Some(ViewRecord {
        track: id.to_raw(),
        output: u16::try_from(output).ok()?,
        state,
        completes,
    })
}

/// What the cycle of `conductor` at `now`, which sleeps until `deadline`, changed at once; its
/// counts `status` and the state of its external source `source`.
fn cycle_counts(
    conductor: &FrameConductor,
    status: &ConductorStatus,
    source: Option<ClockSourceState>,
    now: Nanos,
    deadline: Option<Nanos>,
) -> CycleCounts {
    CycleCounts {
        now: now.0,
        deadline: deadline.map(|at| at.0),
        cycles: status.cycles,
        wakes_at_deadline: status.wakes_at_deadline,
        wakes_woken: status.wakes_woken,
        in_flight: u64::try_from(conductor.in_flight()).unwrap_or(u64::MAX),
        source_beats: source.map_or(0, |state| state.beats),
        sleeps_skipped: status.sleeps_skipped,
    }
}

/// The record of `conductor`, with its counts `status`, the state of its external source
/// `source` and the counts of its main service `service`, which waits by `wait_method`.
fn conductor_record(
    conductor: &FrameConductor,
    status: &ConductorStatus,
    source: Option<ClockSourceState>,
    service: MainServiceCounts,
    wait_method: WaitMethod,
) -> ConductorRecord {
    let master = conductor.phase_master();
    let requests = conductor.stage_request_counts();
    ConductorRecord {
        run_refused: status.run_refused,
        stage_failed: status.stage_failed,
        holds: ConductorHolds {
            settings_held_back: status.settings_held_back,
            settings_only_lots: status.settings_only_lots,
            woken_by_settings: status.woken_by_settings,
            slot_blocked: status.slot_blocked,
            pending_blocked: status.pending_blocked,
            service_graphs_refused: status.service_graphs_refused,
        },
        main_track: conductor.main_track().map(TrackId::to_raw),
        phase_master: master.map(|(output, _)| output.0),
        master_fell_back: master.is_some_and(|(_, fell_back)| fell_back),
        wait_method,
        frame_period_ns: conductor.target_frame_period().map(|period| period.0),
        source: source.map(|state| state.kind),
        source_num: source.map_or(0, |state| state.cadence.num()),
        source_den: source.map_or(0, |state| state.cadence.den()),
        source_lost: source.is_some_and(|state| state.lost),
        source_losses: source.map_or(0, |state| state.losses),
        source_restorations: source.map_or(0, |state| state.restorations),
        tallies: ConductorTallies {
            drains_refused: crate::idle::drains_refused(),
            main_service: service,
            births: status.births,
            births_refused: status.births_refused,
            step_graphs_refused: status.step_graphs_refused,
            clock_reloads: status.clock_reloads,
            clock_reloads_refused: status.clock_reloads_refused,
            system_image_requests: status.system_image_requests,
            system_image_wakes: status.system_image_wakes,
            service_lots_idle: status.service_lots_idle,
            stages_added: status.stages_added,
            stages_removed: status.stages_removed,
            stage_requests_refused: requests.refused,
            stage_requests_cancelled: requests.cancelled,
            stage_requests_in_flight: requests.in_flight,
            stage_requests_max: requests.bound,
            group_waits: status.group_waits,
        },
    }
}

#[cfg(test)]
mod tests;
