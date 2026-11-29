//! The state of the loop, published by the conductor at the end of each of its cycles and read
//! by the commands without a lock (`docs/design/frame.md` §5, §9): one ring of records per
//! track and per output stage, and one for the conductor, each read at its newest record.
//!
//! The conductor builds the record of each track and stage from its own state and writes it
//! only when it changed: a cycle where a track moved writes that track, and one record of the
//! conductor. The ring of a track or a stage is made the first time its number is seen, as the
//! table of tracks grows, off the steady state; then a cycle allocates nothing. The readers find
//! the rings through a table set once per number, read without a lock.

use core::num::NonZeroUsize;
use std::sync::{Arc, OnceLock};

use t3dd_base::{Nanos, TrackId};
use t3dd_collections::{FixedRecord, RingRead, RingReader, SequencedRing};

use crate::clock::{ClockMode, Due, StepMode, tick_start};
use crate::clock_source::ClockSourceKind;
use crate::conductor::{FrameConductor, LotKind, OutputId, WaitMethod};
use crate::track::{SimTrack, TrackRole, TrackState};

/// Fixed (structure): the records a ring of the board keeps, the one a reader may be reading
/// and the ones written meanwhile; only the newest is ever read.
const BOARD_RECORDS: NonZeroUsize = NonZeroUsize::MIN.saturating_add(3);

/// Fixed (structure): the numbers of one chunk of the table of the readers, made when its
/// first number is seen.
const CHUNK: usize = 256;

/// Fixed (structure): the chunks of the table of the readers, enough for every number a track
/// or a stage may have.
const CHUNKS: usize = (u16::MAX as usize + 1) / CHUNK;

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
        u32::try_from(self.take()).unwrap_or(u32::MAX)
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

impl RoleWord {
    /// Fixed (structure): every role, in the order of their words.
    const ALL: [Self; 4] = [Self::Authority, Self::Mirror, Self::Predicting, Self::View];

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

impl StateWord {
    /// Fixed (structure): every state, in the order of their words.
    const ALL: [Self; 3] = [Self::Awake, Self::Asleep, Self::Paused];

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

impl DueWord {
    /// Fixed (structure): every cause, in the order of their words.
    const ALL: [Self; 4] = [Self::At, Self::Now, Self::NextImage, Self::NextBeat];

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

/// The variant of `all` numbered `word`, `absent` when the word names none.
fn variant<T: Copy, const N: usize>(all: [T; N], word: u64, absent: T) -> T {
    usize::try_from(word)
        .ok()
        .and_then(|rank| all.get(rank).copied())
        .unwrap_or(absent)
}

/// The word of the variant `value` of `all`.
fn rank_of<T: Copy + PartialEq, const N: usize>(all: [T; N], value: T) -> u64 {
    all.iter()
        .position(|&each| each == value)
        .map_or(ABSENT, |rank| rank as u64)
}

/// Fixed (structure): every clock mode, in the order of their words.
const CLOCK_MODES: [ClockMode; 4] = [
    ClockMode::Realtime,
    ClockMode::AsFastAsPossible,
    ClockMode::Lockstep,
    ClockMode::External,
];

/// Fixed (structure): every step mode, in the order of their words.
const STEP_MODES: [StepMode; 2] = [StepMode::Fixed, StepMode::Variable];

/// Fixed (structure): every way the conductor waits, in the order of their words.
pub(crate) const WAIT_METHODS: [WaitMethod; 4] = [
    WaitMethod::Park,
    WaitMethod::ParkThenSpin,
    WaitMethod::HelperSleep,
    WaitMethod::FutexDeadline,
];

/// Fixed (structure): every kind of external source, in the order of their words.
pub(crate) const SOURCE_KINDS: [ClockSourceKind; 6] = [
    ClockSourceKind::Test,
    ClockSourceKind::Genlock,
    ClockSourceKind::Timecode,
    ClockSourceKind::Ptp,
    ClockSourceKind::XrRuntime,
    ClockSourceKind::Audio,
];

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
    /// Its lots of steps launched.
    pub step_lots: u64,
    /// Its lots of service launched.
    pub service_lots: u64,
    /// Its lots of steps the scheduler refused.
    pub step_lots_refused: u64,
    /// Its lots of service the scheduler refused.
    pub service_lots_refused: u64,
    /// The entries of its dated queue.
    pub dated: u32,
    /// What its next step waits for.
    pub due: DueWord,
    /// The real instant its next step is due, when it is due at one.
    pub due_at: Option<u64>,
}

impl FixedRecord for TrackRecord {
    /// Fixed (format): the words of the record of a track, one per field.
    const WORDS: usize = 36;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        out.put(u64::from(self.live));
        out.put(u64::from(self.track));
        out.put(u64::from(self.name));
        out.put(rank_of(RoleWord::ALL, self.role));
        out.put(opt(self.authority.map(u64::from)));
        out.put(opt(self.group.map(u64::from)));
        out.put(rank_of(StateWord::ALL, self.state));
        out.put(opt(self.state_tick));
        out.put(opt(self.wakes_at));
        out.put(self.next_tick);
        out.put(self.sim_ns);
        out.put(u64::from(self.rate_num));
        out.put(u64::from(self.rate_den));
        out.put(rank_of(STEP_MODES, self.step_mode));
        out.put(rank_of(CLOCK_MODES, self.clock_mode));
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
        out.put(self.step_lots);
        out.put(self.service_lots);
        out.put(self.step_lots_refused);
        out.put(self.service_lots_refused);
        out.put(u64::from(self.dated));
        out.put(rank_of(DueWord::ALL, self.due));
        out.put(opt(self.due_at));
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        let narrow = |word: Option<u64>| word.and_then(|word| u16::try_from(word).ok());
        Self {
            live: words.flag(),
            track: u16::try_from(words.take()).unwrap_or(u16::MAX),
            name: words.small(),
            role: variant(RoleWord::ALL, words.take(), RoleWord::Authority),
            authority: narrow(read_opt(words.take())),
            group: narrow(read_opt(words.take())),
            state: variant(StateWord::ALL, words.take(), StateWord::Awake),
            state_tick: read_opt(words.take()),
            wakes_at: read_opt(words.take()),
            next_tick: words.take(),
            sim_ns: words.take(),
            rate_num: words.small(),
            rate_den: words.small(),
            step_mode: variant(STEP_MODES, words.take(), StepMode::Fixed),
            clock_mode: variant(CLOCK_MODES, words.take(), ClockMode::Realtime),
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
            step_lots: words.take(),
            service_lots: words.take(),
            step_lots_refused: words.take(),
            service_lots_refused: words.take(),
            dated: words.small(),
            due: variant(DueWord::ALL, words.take(), DueWord::Now),
            due_at: read_opt(words.take()),
        }
    }
}

/// The state of one output stage, as the last cycle left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutputRecord {
    /// Its number.
    pub output: u16,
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
}

impl FixedRecord for OutputRecord {
    /// Fixed (format): the words of the record of an output stage, one per field.
    const WORDS: usize = 8;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        out.put(u64::from(self.output));
        out.put(u64::from(self.master));
        out.put(self.images);
        out.put(self.images_refused);
        out.put(self.steps_skipped);
        out.put(self.cpu_ns);
        out.put(opt(self.gpu_ns));
        out.put(self.period_ns);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        Self {
            output: u16::try_from(words.take()).unwrap_or(u16::MAX),
            master: words.flag(),
            images: words.take(),
            images_refused: words.take(),
            steps_skipped: words.take(),
            cpu_ns: words.take(),
            gpu_ns: read_opt(words.take()),
            period_ns: words.take(),
        }
    }
}

/// The state of the conductor, as its last cycle left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConductorRecord {
    /// The instant of the cycle.
    pub now: u64,
    /// The instant it sleeps until; none: until woken.
    pub deadline: Option<u64>,
    /// Its cycles.
    pub cycles: u64,
    /// Its wakes at a deadline.
    pub wakes_at_deadline: u64,
    /// Its wakes before a deadline.
    pub wakes_woken: u64,
    /// The lots in flight.
    pub in_flight: u64,
    /// Its lots refused by the scheduler, by kind (steps, service, image).
    pub run_refused: [u64; LotKind::ALL.len()],
    /// Its lots that failed, by kind.
    pub stage_failed: [u64; LotKind::ALL.len()],
    /// The cycles the main track's service lot was held back.
    pub settings_held_back: u64,
    /// The lots of no step launched for a paused track with settings to apply.
    pub settings_only_lots: u64,
    /// The sleeping tracks woken by settings.
    pub woken_by_settings: u64,
    /// The lots that found no slot of their track to write in.
    pub slot_blocked: u64,
    /// The lots held back by `max_pending_ticks`.
    pub pending_blocked: u64,
    /// The graphs of service the scheduler refused to install.
    pub service_graphs_refused: u64,
    /// The main track, if any.
    pub main_track: Option<u16>,
    /// The stage that sets the phase, if any.
    pub phase_master: Option<u16>,
    /// Whether the name of the phase master named no stage and the loop fell back.
    pub master_fell_back: bool,
    /// The lateness of its wakes at the 99th centile, in nanoseconds.
    pub wait_p99_ns: u64,
    /// The lateness of its wakes at the 99.9th centile, in nanoseconds.
    pub wait_p999_ns: u64,
    /// How it waits.
    pub wait_method: WaitMethod,
    /// The wakes at a deadline the precision is measured on.
    pub wait_samples: u32,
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
    /// The beats it received.
    pub source_beats: u64,
    /// The times it was lost.
    pub source_losses: u64,
    /// The times it came back.
    pub source_restorations: u64,
    /// The drains of the journal refused at rest, in the process.
    pub drains_refused: u64,
    /// The swaps of the game code done.
    pub swaps: u64,
    /// The swaps of the game code that failed.
    pub swaps_failed: u64,
    /// The swaps whose pause or photo passed its cap.
    pub swaps_overran: u64,
}

impl FixedRecord for ConductorRecord {
    /// Fixed (format): the words of the record of the conductor, one per field.
    const WORDS: usize = 37;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut out = WordsOut { out, at: 0 };
        out.put(self.now);
        out.put(opt(self.deadline));
        out.put(self.cycles);
        out.put(self.wakes_at_deadline);
        out.put(self.wakes_woken);
        out.put(self.in_flight);
        for count in self.run_refused.iter().chain(&self.stage_failed) {
            out.put(*count);
        }
        out.put(self.settings_held_back);
        out.put(self.settings_only_lots);
        out.put(self.woken_by_settings);
        out.put(self.slot_blocked);
        out.put(self.pending_blocked);
        out.put(self.service_graphs_refused);
        out.put(opt(self.main_track.map(u64::from)));
        out.put(opt(self.phase_master.map(u64::from)));
        out.put(u64::from(self.master_fell_back));
        out.put(self.wait_p99_ns);
        out.put(self.wait_p999_ns);
        out.put(rank_of(WAIT_METHODS, self.wait_method));
        out.put(u64::from(self.wait_samples));
        out.put(opt(self.frame_period_ns));
        out.put(
            self.source
                .map_or(ABSENT, |kind| rank_of(SOURCE_KINDS, kind)),
        );
        out.put(u64::from(self.source_num));
        out.put(u64::from(self.source_den));
        out.put(u64::from(self.source_lost));
        out.put(self.source_beats);
        out.put(self.source_losses);
        out.put(self.source_restorations);
        out.put(self.drains_refused);
        out.put(self.swaps);
        out.put(self.swaps_failed);
        out.put(self.swaps_overran);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = WordsIn { words, at: 0 };
        let narrow = |word: Option<u64>| word.and_then(|word| u16::try_from(word).ok());
        let now = words.take();
        let deadline = read_opt(words.take());
        let cycles = words.take();
        let wakes_at_deadline = words.take();
        let wakes_woken = words.take();
        let in_flight = words.take();
        let mut run_refused = [0; LotKind::ALL.len()];
        for count in &mut run_refused {
            *count = words.take();
        }
        let mut stage_failed = [0; LotKind::ALL.len()];
        for count in &mut stage_failed {
            *count = words.take();
        }
        Self {
            now,
            deadline,
            cycles,
            wakes_at_deadline,
            wakes_woken,
            in_flight,
            run_refused,
            stage_failed,
            settings_held_back: words.take(),
            settings_only_lots: words.take(),
            woken_by_settings: words.take(),
            slot_blocked: words.take(),
            pending_blocked: words.take(),
            service_graphs_refused: words.take(),
            main_track: narrow(read_opt(words.take())),
            phase_master: narrow(read_opt(words.take())),
            master_fell_back: words.flag(),
            wait_p99_ns: words.take(),
            wait_p999_ns: words.take(),
            wait_method: variant(WAIT_METHODS, words.take(), WaitMethod::Park),
            wait_samples: words.small(),
            frame_period_ns: read_opt(words.take()),
            source: read_opt(words.take())
                .map(|word| variant(SOURCE_KINDS, word, ClockSourceKind::Test)),
            source_num: words.small(),
            source_den: words.small(),
            source_lost: words.flag(),
            source_beats: words.take(),
            source_losses: words.take(),
            source_restorations: words.take(),
            drains_refused: words.take(),
            swaps: words.take(),
            swaps_failed: words.take(),
            swaps_overran: words.take(),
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

    /// The newest record of every number set, in the order of the numbers.
    fn newest(&self, mut visit: impl FnMut(R)) {
        for chunk in self.chunks.iter().filter_map(OnceLock::get) {
            for reader in chunk.iter().filter_map(OnceLock::get) {
                if let Some(record) = newest(reader) {
                    visit(record);
                }
            }
        }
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
    tracks: ReaderTable<TrackRecord>,
    outputs: ReaderTable<OutputRecord>,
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

    /// The newest record of every track that exists, in the order of their numbers.
    pub(crate) fn tracks(&self, mut visit: impl FnMut(TrackRecord)) {
        self.shared.tracks.newest(|record| {
            if record.live {
                visit(record);
            }
        });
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

    /// The newest record of every output stage, in the order of their numbers.
    pub(crate) fn outputs(&self, visit: impl FnMut(OutputRecord)) {
        self.shared.outputs.newest(visit);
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
    tracks: Vec<Option<Written<TrackRecord>>>,
    outputs: Vec<Option<Written<OutputRecord>>>,
}

impl StatusBoard {
    /// A board, and its reading end, which the host publishes.
    pub fn new() -> (Self, StatusReader) {
        let conductor = SequencedRing::new(BOARD_RECORDS);
        let shared = Arc::new(BoardShared {
            conductor: conductor.reader(),
            tracks: ReaderTable::new(),
            outputs: ReaderTable::new(),
        });
        let reader = StatusReader {
            shared: Arc::clone(&shared),
        };
        (
            Self {
                shared,
                conductor,
                tracks: Vec::new(),
                outputs: Vec::new(),
            },
            reader,
        )
    }

    /// Writes the state `conductor` holds at the cycle at `now`, which sleeps until
    /// `deadline`: each track and stage whose record changed, then the conductor.
    pub fn publish(&mut self, conductor: &mut FrameConductor, now: Nanos, deadline: Option<Nanos>) {
        let previous = self.conductor_swaps();
        let swaps = conductor.main_service_load().map_or(previous, |load| {
            (load.swaps, load.swaps_failed, load.swaps_overran)
        });
        let conductor = &*conductor;
        let mut seen = 0;
        for (id, track) in conductor.tracks().iter() {
            let record = track_record(conductor, id, track);
            let at = usize::from(id.to_raw());
            // The tracks between the last seen and this one were removed.
            self.retire_tracks(seen, at);
            seen = at + 1;
            write_at(&mut self.tracks, &self.shared.tracks, at, record);
        }
        self.retire_tracks(seen, self.tracks.len());
        for rank in 0..conductor.stage_count() {
            let Ok(raw) = u16::try_from(rank) else {
                break;
            };
            let output = OutputId(raw);
            let load = conductor.frame_load(output).unwrap_or_default();
            let (images, images_refused) = conductor.output_images(output).unwrap_or_default();
            let record = OutputRecord {
                output: raw,
                master: conductor
                    .phase_master()
                    .is_some_and(|(master, _)| master == output),
                images,
                images_refused,
                steps_skipped: conductor.steps_skipped(output).unwrap_or_default(),
                cpu_ns: load.cpu_ns,
                gpu_ns: load.gpu_ns,
                period_ns: load.period_ns,
            };
            write_at(&mut self.outputs, &self.shared.outputs, rank, record);
        }
        self.conductor
            .push(conductor_record(conductor, now, deadline, swaps));
    }

    /// The counts of swaps the board wrote last: the main track's state is not at home while
    /// its lot of service runs, and its counts are kept until it comes back.
    fn conductor_swaps(&self) -> (u64, u64, u64) {
        newest(&self.shared.conductor).map_or((0, 0, 0), |record| {
            (record.swaps, record.swaps_failed, record.swaps_overran)
        })
    }

    /// Writes once, for each track numbered from `from` to before `to` that the board saw and
    /// the table no longer holds, that it is gone.
    fn retire_tracks(&mut self, from: usize, to: usize) {
        for written in self.tracks.iter_mut().take(to).skip(from).flatten() {
            if written.last.live {
                let gone = TrackRecord {
                    live: false,
                    ..written.last
                };
                written.write(gone);
            }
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
    let (slots_asked, slots) = conductor.pipeline_slots(id).unwrap_or_default();
    let (lots, refused) = conductor.track_lots(id).unwrap_or_default();
    let count = |counts: [u64; LotKind::TRACK_KINDS], kind: LotKind| {
        counts.get(kind.rank()).copied().unwrap_or_default()
    };
    let narrow = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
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
        steps_played: conductor.track_steps(id).unwrap_or_default(),
        steps_slept: track.steps_slept(),
        sleeps_held: conductor.sleeps_held(id).unwrap_or_default(),
        slots_asked: narrow(slots_asked),
        slots: narrow(slots),
        in_flight: conductor.in_flight_of(id),
        step_lots: count(lots, LotKind::Step),
        service_lots: count(lots, LotKind::Service),
        step_lots_refused: count(refused, LotKind::Step),
        service_lots_refused: count(refused, LotKind::Service),
        dated: narrow(track.queue.len()),
        due,
        due_at,
    }
}

/// The record of `conductor` at the cycle at `now`, which sleeps until `deadline`, with the
/// counts of the swaps of the game code `swaps`.
fn conductor_record(
    conductor: &FrameConductor,
    now: Nanos,
    deadline: Option<Nanos>,
    (swaps, swaps_failed, swaps_overran): (u64, u64, u64),
) -> ConductorRecord {
    let status = conductor.status();
    let precision = conductor.wait_precision();
    let source = conductor.clock_source();
    let master = conductor.phase_master();
    ConductorRecord {
        now: now.0,
        deadline: deadline.map(|at| at.0),
        cycles: status.cycles,
        wakes_at_deadline: status.wakes_at_deadline,
        wakes_woken: status.wakes_woken,
        in_flight: u64::try_from(conductor.in_flight()).unwrap_or(u64::MAX),
        run_refused: status.run_refused,
        stage_failed: status.stage_failed,
        settings_held_back: status.settings_held_back,
        settings_only_lots: status.settings_only_lots,
        woken_by_settings: status.woken_by_settings,
        slot_blocked: status.slot_blocked,
        pending_blocked: status.pending_blocked,
        service_graphs_refused: status.service_graphs_refused,
        main_track: conductor.main_track().map(TrackId::to_raw),
        phase_master: master.map(|(output, _)| output.0),
        master_fell_back: master.is_some_and(|(_, fell_back)| fell_back),
        wait_p99_ns: precision.p99_ns,
        wait_p999_ns: precision.p999_ns,
        wait_method: precision.method,
        wait_samples: precision.samples,
        frame_period_ns: conductor.target_frame_period().map(|period| period.0),
        source: source.map(|state| state.kind),
        source_num: source.map_or(0, |state| state.cadence.num()),
        source_den: source.map_or(0, |state| state.cadence.den()),
        source_lost: source.is_some_and(|state| state.lost),
        source_beats: source.map_or(0, |state| state.beats),
        source_losses: source.map_or(0, |state| state.losses),
        source_restorations: source.map_or(0, |state| state.restorations),
        drains_refused: crate::idle::drains_refused(),
        swaps,
        swaps_failed,
        swaps_overran,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_collections::FixedRecord;

    use super::{
        ClockMode, ClockSourceKind, ConductorRecord, DueWord, OutputRecord, RoleWord, StateWord,
        StepMode, TrackRecord, WaitMethod,
    };

    /// `record` written into its words and read back.
    fn again<R: FixedRecord>(record: &R) -> R {
        let mut words = R::EMPTY_WORDS;
        record.to_words(words.as_mut());
        R::from_words(words.as_mut())
    }

    /// Each field of each record a value of its own, none the default of its type: a word
    /// written in one place and read in another is seen.
    #[test]
    fn records_read_back_as_written() {
        let track = TrackRecord {
            live: true,
            track: 1,
            name: 2,
            role: RoleWord::Predicting,
            authority: Some(3),
            group: Some(4),
            state: StateWord::Asleep,
            state_tick: Some(5),
            wakes_at: Some(6),
            next_tick: 7,
            sim_ns: 8,
            rate_num: 9,
            rate_den: 10,
            step_mode: StepMode::Variable,
            clock_mode: ClockMode::External,
            speed_bits: 11,
            max_ticks_per_job: 12,
            max_backlog_ticks: 13,
            max_pending_ticks: 14,
            lockstep_substeps: 15,
            drops: 16,
            dropped_ticks: 17,
            dropped_ns: 18,
            steps_played: 19,
            steps_slept: 20,
            sleeps_held: 21,
            slots_asked: 22,
            slots: 23,
            in_flight: true,
            step_lots: 24,
            service_lots: 25,
            step_lots_refused: 26,
            service_lots_refused: 27,
            dated: 28,
            due: DueWord::NextBeat,
            due_at: Some(29),
        };
        assert_eq!(again(&track), track);
        let output = OutputRecord {
            output: 1,
            master: true,
            images: 2,
            images_refused: 3,
            steps_skipped: 4,
            cpu_ns: 5,
            gpu_ns: Some(6),
            period_ns: 7,
        };
        assert_eq!(again(&output), output);
        let conductor = ConductorRecord {
            now: 1,
            deadline: Some(2),
            cycles: 3,
            wakes_at_deadline: 4,
            wakes_woken: 5,
            in_flight: 6,
            run_refused: [7, 8, 9],
            stage_failed: [10, 11, 12],
            settings_held_back: 13,
            settings_only_lots: 14,
            woken_by_settings: 15,
            slot_blocked: 16,
            pending_blocked: 17,
            service_graphs_refused: 18,
            main_track: Some(19),
            phase_master: Some(20),
            master_fell_back: true,
            wait_p99_ns: 21,
            wait_p999_ns: 22,
            wait_method: WaitMethod::FutexDeadline,
            wait_samples: 23,
            frame_period_ns: Some(24),
            source: Some(ClockSourceKind::Audio),
            source_num: 25,
            source_den: 26,
            source_lost: true,
            source_beats: 27,
            source_losses: 28,
            source_restorations: 29,
            drains_refused: 30,
            swaps: 31,
            swaps_failed: 32,
            swaps_overran: 33,
        };
        assert_eq!(again(&conductor), conductor);
        // Absent values read back absent.
        let bare = TrackRecord {
            authority: None,
            group: None,
            state_tick: None,
            wakes_at: None,
            due_at: None,
            ..track
        };
        assert_eq!(again(&bare), bare);
    }
}
