//! The state of the loop, published by the conductor at the end of each of its cycles and read
//! by the commands without a lock
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` and
//! `009-surface-de-commande.md` §5, §9): one ring of records per track and per output stage, and
//! one for the conductor, each read at its newest record.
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

#[cfg(feature = "paired-tracks")]
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NameKey, Nanos, Rate, TrackId};
use t3dd_collections::{BitSet, ContentHash, FixedRecord, RingRead, RingReader, SequencedRing};

use words::{Words, WordsIn, WordsOut, fixed_records, in_words};

use crate::clock::{ClockMode, Due, StepMode, tick_start};
use crate::clock_source::{ClockSourceKind, ClockSourceState};
use crate::conductor::{
    ConductorStatus, FrameConductor, FrameLoad, LatenessReader, LotKind, OutputId, PublishRequest,
    ViewRunState, WaitMethod, WaitPrecision,
};
use crate::history::{HistoryLimits, HistoryPost, ImageRecord, PrintRecord, QuotaRecord};
use crate::idle::{AWAKE_NAMES_SAID, AwakeBy};
use crate::track::{SimTrack, TrackRole, TrackState, TrackTable};
use t3dd_base::TickIndex;
use t3dd_command::{InvocationId, Registry, TopicId};

/// Fixed (structure): the records a ring of the board keeps, the one a reader may be reading
/// and the ones written meanwhile; only the newest is ever read.
const BOARD_RECORDS: NonZeroUsize = NonZeroUsize::MIN.saturating_add(3);

/// Fixed (structure): the numbers of one chunk of the table of the readers, made when its
/// first number is seen.
const CHUNK: usize = 256;

/// Fixed (structure): the chunks of the table of the readers, enough for every number a track
/// may have; the number of a stage has the same width.
const CHUNKS: usize = TrackId::NUMBERS / CHUNK;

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
} read wide);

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
} read wide);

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

/// The control that holds a track, as the board keeps it
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137 (e)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoldWord {
    /// No control holds it.
    Free,
    /// A track alone plays the steps of a `frame.step`.
    Stepping,
    /// A track alone plays the steps of a `frame.idle.check`.
    IdleChecking,
    /// Its group stops at a common step.
    GroupStopping,
    /// Its group plays the steps of a `frame.step`.
    GroupStepping,
    /// Its group is checked before it plays again.
    GroupChecking,
    /// A lot of its group failed: each track stops, and the calls fail.
    GroupFailing,
}

// Every variant at its rank, the word the board keeps it as.
t3dd_base::define_choice_table!(pub(crate) HoldWord {
    Free,
    Stepping,
    IdleChecking,
    GroupStopping,
    GroupStepping,
    GroupChecking,
    GroupFailing
} read wide);

impl HoldWord {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "none",
            Self::Stepping => "stepping",
            Self::IdleChecking => "idle_checking",
            Self::GroupStopping => "group_stopping",
            Self::GroupStepping => "group_stepping",
            Self::GroupChecking => "group_checking",
            Self::GroupFailing => "group_failing",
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
    /// Once its graph of steps is installed: its slot is empty while its mode of authority changes.
    Graph,
}

// Every variant at its rank, the word the board keeps it as.
t3dd_base::define_choice_table!(pub(crate) DueWord {
    At,
    Now,
    NextImage,
    NextBeat,
    Graph
} read wide);

impl DueWord {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::At => "at",
            Self::Now => "now",
            Self::NextImage => "next_image",
            Self::NextBeat => "next_beat",
            Self::Graph => "graph",
        }
    }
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

in_words! {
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
        /// Where it is in its steps.
        pub progress: TrackProgress,
        /// Its rate, steps per second.
        pub rate: Rate,
        /// Fixed or variable steps.
        pub step_mode: StepMode,
        /// How its steps become due.
        pub clock_mode: ClockMode,
        /// The bits of its speed against real time.
        pub speed_bits: u64,
        /// Its limits in effect, its counts and its lots.
        pub counts: TrackCounts,
        /// What its next step waits for.
        pub due: DueWord,
        /// The real instant its next step is due, when it is due at one.
        pub due_at: Option<u64>,
        /// The control that holds it.
        pub hold: TrackHold,
        /// The values of the settings of its clock that may be `auto`, as asked.
        pub asked: TrackAsked,
        /// The systems present that kept it awake at its last decision.
        pub awake: TrackAwake,
        /// Its lots that failed, by kind (steps, service): what `frame.stage_failed` says.
        pub failed: [u64; LotKind::TRACK_KINDS],
        /// Its lots of service that failed in a row, the next one held back by a wait.
        pub service_failures: u32,
    }
}

in_words! {
    /// The values of the settings of the clock of a track that may be `auto`, as asked, beside
    /// the values in effect (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137 (b)): none is the rule `auto`. Kept in its record, and flattened into
    /// the tracks of `frame.status` and `frame.track.describe`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.track_asked", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct TrackAsked {
        /// `frame.sim.max_ticks_per_job` as asked; none: the rule `auto`.
        pub max_ticks_per_job_asked: Option<u32>,
        /// `frame.sim.max_backlog_ticks` as asked; none: the rule `auto`.
        pub max_backlog_ticks_asked: Option<u32>,
        /// `frame.pipeline.max_pending_ticks` as asked; none: the rule `auto`.
        pub max_pending_ticks_asked: Option<u32>,
        /// `frame.sim.variable.max_step_ticks` as asked; none: the rule `auto`.
        pub max_step_ticks_asked: Option<u32>,
        /// `frame.lockstep.substeps` as asked; none: the rule `auto`.
        pub lockstep_substeps_asked: Option<u32>,
        /// `frame.sim.step_mode` as asked, beside the step mode in effect, which is fixed in
        /// `lockstep`; none: the step mode the track was added with.
        pub step_mode_asked: Option<StepMode>,
    }
}

impl TrackAsked {
    /// The values `clock` asks.
    pub(crate) fn of(clock: &crate::conductor::TrackClockSettings) -> Self {
        Self {
            max_ticks_per_job_asked: clock.max_ticks_per_job,
            max_backlog_ticks_asked: clock.max_backlog_ticks,
            max_pending_ticks_asked: clock.max_pending_ticks,
            max_step_ticks_asked: clock.max_step_ticks,
            lockstep_substeps_asked: clock.lockstep_substeps,
            step_mode_asked: clock.step_mode,
        }
    }
}

/// Fixed (format): the names a word of `TrackAwake` holds, one in each half of 32 bits.
const NAMES_PER_WORD: usize = 2;

/// Fixed (format): the words of the names of the systems that keep a track awake, two names to
/// a word.
const AWAKE_WORDS: usize = AWAKE_NAMES_SAID.div_ceil(NAMES_PER_WORD);

/// Fixed (format): the words an event of the board carries, the first ones of its payload, the
/// others zero.
const BOARD_EVENT_WORDS: usize = 4;

/// Fixed (format): the half of a word of names where no name is.
const NO_NAME: u64 = u32::MAX as u64;

in_words! {
    /// The systems present that kept a track awake at the last decision of its node 10
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (a)): how many, and the numbers of the names of the first `AWAKE_NAMES_SAID`, two to a word.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(crate) struct TrackAwake {
        /// How many systems present kept it awake.
        pub(crate) count: u32,
        /// The numbers of their names, two to a word, the low half first.
        pub(crate) names: [u64; AWAKE_WORDS],
    }
}

impl TrackAwake {
    /// What `by` says.
    pub(crate) fn of(by: &AwakeBy) -> Self {
        let mut names = [NO_NAME | (NO_NAME << 32); AWAKE_WORDS];
        for (word, pair) in names.iter_mut().zip(by.names.chunks(NAMES_PER_WORD)) {
            let half =
                |name: Option<&Option<u32>>| name.copied().flatten().map_or(NO_NAME, u64::from);
            *word = half(pair.first()) | (half(pair.get(1)) << 32);
        }
        Self {
            count: by.count,
            names,
        }
    }

    /// The numbers of the names it holds, in their order.
    pub(crate) fn numbers(&self) -> impl Iterator<Item = u32> + '_ {
        self.names
            .iter()
            .flat_map(|word| [*word & NO_NAME, *word >> 32])
            .filter(|half| *half != NO_NAME)
            .filter_map(|half| u32::try_from(half).ok())
    }
}

impl Default for TrackAwake {
    fn default() -> Self {
        Self::of(&AwakeBy::default())
    }
}

in_words! {
    /// The control that holds a track, and the answers it holds for the calls the track
    /// received: kept in its record
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (e)).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct TrackHold {
        /// What holds it.
        pub kind: HoldWord,
        /// The step it pauses at, or stops at, under the control; none when free.
        pub until: Option<u64>,
        /// The step the steps of the control began at, for steps played under it (a
        /// `frame.step` of a track alone or of a group, a `frame.idle.check` of a track alone);
        /// none otherwise, the check of a group included: what `frame.stepped` says they began
        /// at.
        pub since: Option<u64>,
        /// Where the last steps played under a control (a `frame.step` or a
        /// `frame.idle.check`) ended: the next step of the track when the control ended them,
        /// by their last step, a pause, a resume or a fault; none until then. What
        /// `frame.stepped` says they ended at.
        pub ended: Option<u64>,
        /// The answers the control holds for the calls the track received.
        pub receipts: u32,
    }
}

impl TrackHold {
    /// No control.
    pub const FREE: Self = Self {
        kind: HoldWord::Free,
        until: None,
        since: None,
        ended: None,
        receipts: 0,
    };
}

in_words! {
    /// Where a track is in its steps: kept in its record, and flattened into the tracks of
    /// `frame.status` and `frame.track.describe`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.track_progress", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct TrackProgress {
        /// Asleep, the first step not played; paused, the first step it has not played.
        pub state_tick: Option<u64>,
        /// Asleep, the step it wakes at by itself, if one was asked.
        pub wakes_at: Option<u64>,
        /// Its next step.
        pub next_tick: u64,
        /// The simulated instant its next step starts at, in nanoseconds.
        pub sim_time_ns: u64,
    }
}

in_words! {
    /// The limits in effect of a track, its counts and its lots: kept in its record, and flattened
    /// into the tracks of `frame.status` and `frame.track.describe`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.track_counts", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct TrackCounts {
        /// The most steps one lot plays, in effect: the setting, or its rule within its bounds.
        pub max_ticks_per_job: u32,
        /// The most steps due and not begun before the rest is dropped, in effect.
        pub max_backlog_ticks: u32,
        /// The most steps published and not yet shown, in effect.
        pub max_pending_ticks: u32,
        /// In lockstep, the steps of one image, in effect.
        pub lockstep_substeps: u32,
        /// The times it dropped time (`frame.time_dropped`).
        pub drops: u64,
        /// The steps it dropped.
        pub dropped_ticks: u64,
        /// The real time it dropped, in nanoseconds.
        pub dropped_ns: u64,
        /// The steps it played.
        pub steps_played: u64,
        /// The steps it skipped asleep, as if they were played.
        pub steps_slept: u64,
        /// The sleeps it asked that the loop held awake (in lockstep before a step of its next
        /// turn, or while it owes a stage what it lost).
        pub sleeps_held: u64,
        /// The slots of its ring asked (`frame.pipeline.slots`).
        pub pipeline_slots_asked: u32,
        /// The slots of its ring in effect: at least those its rate needs under the phase
        /// master.
        pub pipeline_slots: u32,
        /// Whether a lot of it is in flight.
        pub in_flight: bool,
        /// Whether, in lockstep, it waits for an output stage: none is held, so it plays no step
        /// and its game time stays still until a stage is added.
        pub waits_for_output: bool,
        /// Its lots of steps launched.
        pub step_lots: u64,
        /// Its lots of service launched.
        pub service_lots: u64,
        /// Its lots of steps the scheduler refused, tried again.
        pub step_lots_refused: u64,
        /// Its lots of service the scheduler refused, tried again.
        pub service_lots_refused: u64,
        /// How many entries wait in its dated queue.
        pub dated_entries: u32,
        /// The rows its steps published sheared since its birth: each shown by the nearest
        /// position, rotation and scale.
        pub sheared_rows: u64,
    }
}

in_words! {
    /// The state of one output stage, as the last cycle left it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct OutputRecord {
        /// Whether a stage holds the place: a stage removed leaves one record that says it is gone.
        pub live: bool,
        /// Its number.
        pub output: u16,
        /// The number of its interned name, kept when it was added; none when the conductor did
        /// not keep it (`frame.output.names_limit`, or a refusal of the table of names).
        pub name: Option<u32>,
        /// Its place, its group and whether it sets the phase.
        pub place: OutputPlace,
        /// Its images and their times.
        pub images: OutputImages,
        /// How it draws (`frame.output.redraw`), by the rank of its rule (`OutputRedraw::rank`).
        pub redraw: u64,
        /// Why its last image left (`ImageReason`, by its rank), if one did.
        pub reason: Option<u64>,
        /// When its last image left, on the clock of the engine.
        pub last_image_ns: Option<u64>,
        /// Since when it rests, if it does, on the clock of the engine.
        pub rested_at_ns: Option<u64>,
        /// A stage that may skip and does not rest: the instant after which it counts as hidden
        /// if no image shows it before, on the clock of the engine.
        pub hidden_after_ns: Option<u64>,
        /// Its images that failed: what `frame.stage_failed` says.
        pub failed: u64,
        /// The changes of the case of its cadences its last image said: what
        /// `frame.cadence_changed` follows.
        pub case_changes: u64,
        /// That case, by its rank, when an image said it.
        pub case: Option<u64>,
        /// The period of its images, in nanoseconds, when it has a cadence of its own.
        pub period_ns: Option<u64>,
    }
}

in_words! {
    /// The place of an output stage, its group, whether it sets the phase, and the exchanges of the
    /// graph of its image: kept in its record, and flattened into the outputs of `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_place", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct OutputPlace {
        /// The generation of its place: one higher for each stage that held it before.
        pub generation: u32,
        /// Whether it leaves: the lease of its module dropped, and it goes once its image is
        /// home.
        pub leaving: bool,
        /// Its group of images, if it has one: the outputs of one graphics card, whose images
        /// are never out together and leave in turn.
        pub group: Option<u32>,
        /// Whether it sets the phase of the simulation.
        pub phase_master: bool,
        /// The times a module replaced the graph of its image (`frame.output_graph_replaced`).
        pub graphs_replaced: u64,
        /// Whether a graph a module deposited to replace its own is taken and waits for its image
        /// to be home: the one before draws.
        pub graph_waiting: bool,
    }
}

in_words! {
    /// The images of an output stage and their times: kept in its record, and flattened into the
    /// outputs of `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_images", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct OutputImages {
        /// Its images launched.
        pub images: u64,
        /// Its images the scheduler refused, tried again.
        pub images_refused: u64,
        /// The steps it skipped to show newer ones (`frame.output.steps_skipped`).
        pub steps_skipped: u64,
        /// The load of its last image, as the conductor publishes it.
        #[reflect(flatten)]
        pub load: FrameLoad,
    }
}

in_words! {
    /// The run of publications of one view on one track, as the last cycle left it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.15 (e)).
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

fixed_records!(TrackRecord, OutputRecord, ViewRecord, ConductorRecord);

in_words! {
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
        /// The name `frame.output.phase_master` asks, the value in effect being `phase_master`.
        pub master_asked: NameKey,
        /// How it waits.
        pub wait_method: WaitMethod,
        /// The period of an image it aims at, in nanoseconds, if any.
        pub frame_period_ns: Option<u64>,
        /// What the external source that drives the loop is, if one does: its kind, its rate,
        /// whether it is lost.
        pub source: Option<SourceStanding>,
        /// The times it was lost and came back; none while no source drives the loop.
        pub source_tally: SourceTally,
        /// Its tallies: the journal, the main service, the births, the clocks, the images asked by
        /// the system and the output stages.
        pub tallies: ConductorTallies,
    }
}

in_words! {
    /// What held the lots of the conductor back, and the lots it launched for settings: held by
    /// the conductor itself (`ConductorStatus`), kept in its record, and flattened into the
    /// conductor of `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.conductor_holds", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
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
        /// The times a track reached the step a replay of `script.run` holds it at, and waited
        /// there for the line of that step (`script.hold_max_ms` at most).
        pub replay_waits: u64,
    }
}

in_words! {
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
}

in_words! {
    /// What the conductor counts as it goes: the births, the reloads of the clocks, the images
    /// asked by the system, the lots of service for nothing and the output stages. Held by the
    /// conductor itself (`ConductorStatus`), kept in its record, and flattened into the conductor
    /// of `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.conductor_events", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub struct ConductorEvents {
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
        /// The tracks whose worlds the global commands that wait asked for at the last lot of
        /// service of the main track (`entity.move`): held at their next return, then lent.
        pub lend_wanted: u64,
        /// The global commands served on the worlds lent to a lot of service of the main track.
        pub lend_holds: u64,
        /// The longest a track was held for a loan, from the lot that asked for its world to the
        /// return of the one that had it, in nanoseconds: no step of it is played meanwhile, those
        /// due are caught up after.
        pub lend_held_ns_max: u64,
        /// The output stages added: before the loop, or at the request of a module through the
        /// board of the outputs.
        pub stages_added: u64,
        /// The output stages removed: the lease of their module dropped, or the conductor
        /// closed.
        pub stages_removed: u64,
        /// The output stages added whose name was not kept, so said by no name: past
        /// `frame.output.names_limit` new names, or refused by the table of names.
        pub stage_names_not_kept: u64,
        /// The exchanges of the graph of an output stage the scheduler put off, each tried again:
        /// a worker still held the place, or the list of the graphs retired was full.
        pub graph_swaps_put_off: u64,
    }
}

in_words! {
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
        /// The births, the clocks, the images asked by the system and the output stages.
        #[reflect(flatten)]
        pub events: ConductorEvents,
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
        /// The graphs that replace the one of a stage given back to their module (its stage not
        /// added or gone, every case of answer or place of the queue taken, or the conductor
        /// closed), or answered refused: the graph before draws.
        pub graph_requests_refused: u64,
        /// The graphs let go before their exchange: their lease dropped, or a newer one deposited.
        pub graph_requests_cancelled: u64,
        /// The graphs in flight: deposited, and whose answer their module has not read yet.
        pub graph_requests_in_flight: u32,
        /// The bound of the graphs in flight (`frame.output.graph_requests_max`).
        pub graph_requests_max: u32,
        /// The cycles at which a stage due waited for the image of its group out: two outputs of
        /// one graphics card, whose images leave in turn.
        pub group_waits: u64,
    }
}

in_words! {
    /// What an external source is to the conductor apart from its beats and its losses: held by
    /// its feed (`ClockSourceState`), and kept in the record of the conductor.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct SourceStanding {
        /// What the source is.
        pub kind: ClockSourceKind,
        /// The rate of its beats.
        pub cadence: Rate,
        /// Whether it is lost: the tracks it drove run in real time.
        pub lost: bool,
    }
}

in_words! {
    /// The times an external source was lost and came back: held by its feed
    /// (`ClockSourceState`), kept in the record of the conductor, and flattened into the source of
    /// `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.source_tally", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub struct SourceTally {
        /// The times it was lost (`frame.clock_source_lost`).
        pub losses: u64,
        /// The times it came back (`frame.clock_source_restored`).
        pub restorations: u64,
    }
}

in_words! {
    /// The cycles of the conductor, its wakes and the sleeps it skipped: held by the conductor
    /// itself (`ConductorStatus`), taken whole into what its last cycle changed
    /// (`ConductorCycle`), and flattened into the conductor of `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.cycle_tally", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub struct CycleTally {
        /// Its cycles.
        pub cycles: u64,
        /// Its wakes at a deadline.
        pub wakes_at_deadline: u64,
        /// Its wakes before a deadline, by a lot that came back or a command.
        pub wakes_woken: u64,
        /// The sleeps it skipped because a lot was already back, or, at rest, because the
        /// system had asked for an image already: a cycle followed at once.
        pub sleeps_skipped: u64,
    }
}

in_words! {
    /// What the last cycle of the conductor changed at once: its instant, its sleep, its wakes and
    /// its lots in flight. Read apart from its record, and flattened into the conductor of
    /// `frame.status`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.conductor_cycle", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct ConductorCycle {
        /// The instant of its last cycle, in nanoseconds.
        pub now_ns: u64,
        /// The instant it sleeps until, in nanoseconds; none: until something wakes it.
        pub deadline_ns: Option<u64>,
        /// Its cycles, its wakes and the sleeps it skipped.
        #[reflect(flatten)]
        pub tally: CycleTally,
        /// The lots in flight.
        pub in_flight: u64,
        /// The time its last cycle took, from its instant to its end, in nanoseconds; none
        /// while `frame.history.step_times` is off.
        pub cycle_ns: Option<u64>,
    }
}

in_words! {
    /// What changes at each cycle of the conductor, read apart from its record: written by plain
    /// relaxed stores, read without any agreement between them (counters that go up, but
    /// `in_flight`, a number of the moment, and two instants).
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub(crate) struct CycleCounts {
        /// Its instant, its sleep, its wakes and its lots in flight.
        pub(crate) conductor: ConductorCycle,
        /// The beats of the external source received.
        pub(crate) source_beats: u64,
    }
}

/// The words of `CycleCounts`, in their order.
#[derive(Debug, Default)]
struct CycleWords {
    words: [AtomicU64; CycleCounts::LEN],
}

impl CycleWords {
    /// Writes `counts`: a relaxed store a word, no barrier.
    fn store(&self, counts: &CycleCounts) {
        let mut words = [0; CycleCounts::LEN];
        counts.put(&mut WordsOut::new(&mut words));
        for (cell, word) in self.words.iter().zip(words) {
            cell.store(word, Ordering::Relaxed);
        }
    }

    /// Reads them, each on its own.
    fn load(&self) -> CycleCounts {
        let words = self
            .words
            .each_ref()
            .map(|cell| cell.load(Ordering::Relaxed));
        CycleCounts::take(&mut WordsIn::new(&words))
    }
}

/// Values set once per number, found without a lock: chunks of `CHUNK` numbers, each made the
/// first time one of its numbers is set. The readers of the rings of the board, and the boxes
/// of the history of the tracks (`crate::history::HistoryPost`).
pub(crate) struct OnceTable<T> {
    chunks: Box<[OnceLock<OnceChunk<T>>]>,
}

/// The values of `CHUNK` numbers, each set once.
type OnceChunk<T> = Box<[OnceLock<T>]>;

/// The readers of the rings of the board, by number.
type ReaderTable<R> = OnceTable<RingReader<R>>;

impl<T> OnceTable<T> {
    pub(crate) fn new() -> Self {
        Self {
            chunks: (0..CHUNKS).map(|_| OnceLock::new()).collect(),
        }
    }

    /// The value of the number `at`, once set.
    pub(crate) fn get(&self, at: usize) -> Option<&T> {
        self.chunks.get(at / CHUNK)?.get()?.get(at % CHUNK)?.get()
    }

    /// The value of the number `at`, set by `make` the first time, making its chunk if needed:
    /// off the steady state. None for a number past the table.
    pub(crate) fn get_or_set(&self, at: usize, make: impl FnOnce() -> T) -> Option<&T> {
        let chunk = self.chunks.get(at / CHUNK)?;
        let places = chunk.get_or_init(|| (0..CHUNK).map(|_| OnceLock::new()).collect());
        places.get(at % CHUNK).map(|place| place.get_or_init(make))
    }

    /// Every value set, in the order of the numbers.
    fn values(&self) -> impl Iterator<Item = &T> {
        self.chunks
            .iter()
            .filter_map(OnceLock::get)
            .flat_map(|chunk| chunk.iter().filter_map(OnceLock::get))
    }
}

impl<R: FixedRecord> ReaderTable<R> {
    /// Sets the reader of the number `at`: off the steady state. Set once: a number seen again
    /// keeps its ring.
    fn set(&self, at: usize, reader: RingReader<R>) {
        let _ = self.get_or_set(at, || reader);
    }

    /// The newest record of every number set, in the order of the numbers, until `visit`
    /// breaks: the records after it are not read.
    fn newest<B>(&self, mut visit: impl FnMut(R) -> ControlFlow<B>) -> ControlFlow<B> {
        for reader in self.values() {
            if let Some(record) = newest(reader) {
                visit(record)?;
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
    /// The request that the loop publish its state, given once its board is set: what a wait
    /// whose condition is not true asks by.
    publish: OnceLock<PublishRequest>,
    tracks: ReaderTable<TrackRecord>,
    outputs: ReaderTable<OutputRecord>,
    /// The runs of the views, by track, then by stage.
    views: ViewTable,
    /// The boxes of the history of the tracks, given once the board is set on a conductor.
    history: OnceLock<Arc<OnceTable<Arc<HistoryPost>>>>,
    /// The boxes of the history of the images of the stages, given with those of the tracks.
    image_history: OnceLock<Arc<OnceTable<Arc<HistoryPost<ImageRecord>>>>>,
    /// The boxes of the history of the quotas of the tracks, given with those of the tracks.
    quota_history: OnceLock<Arc<OnceTable<Arc<HistoryPost<QuotaRecord>>>>>,
    /// The boxes of the history of the fingerprints of the tracks, given with those of the
    /// tracks.
    print_history: OnceLock<Arc<OnceTable<Arc<HistoryPost<PrintRecord>>>>>,
    /// The limits of every read of the history, given with the boxes.
    history_limits: OnceLock<Arc<HistoryLimits>>,
    /// The pairs formed, each with what its two sides share. Locked as a pair forms or ends and as
    /// `frame.pairing.status` reads, never by a step.
    #[cfg(feature = "paired-tracks")]
    pairs: std::sync::Mutex<Vec<crate::pairing::SharedPair>>,
    /// The records of tracks the board built: what proves a track not touched costs no record.
    #[cfg(test)]
    built: AtomicU64,
}

/// A pair of tracks, as `frame.pairing.status` reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PairRecord {
    /// The track that holds the truth.
    pub authority: TrackId,
    /// Its copy, the track the player plays.
    pub mirror: TrackId,
    /// The step the authority plays next.
    pub authority_tick: TickIndex,
    /// The step the mirror plays next.
    pub mirror_tick: TickIndex,
    /// The most steps the mirror leads by.
    pub lead: u32,
    /// The actions copied that the authority applied.
    pub copied: u64,
    /// Those applied past their step.
    pub late: u64,
    /// What may make the worlds differ: copies refused or lost.
    pub differing: u64,
}

/// What the two worlds of a pair hold under one name: a type of component or a resource of the
/// simulation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PairPrint {
    /// The stable name.
    pub name: &'static str,
    /// The fingerprint in the authority.
    pub authority: Option<ContentHash>,
    /// The fingerprint in the mirror.
    pub mirror: Option<ContentHash>,
}

/// The two worlds of a pair, compared under `frame.pairing.compare`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PairPrints {
    /// The step both opened last: what is compared is the state it starts from.
    pub tick: TickIndex,
    /// Each name both worlds know, sorted.
    pub rows: Vec<PairPrint>,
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

    /// Asks the loop to publish its state at its next cycle (`frame.state_published`), waking
    /// it if it sleeps: what a wait whose condition is not true does once it counted itself
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A19.176). Nothing before the board is set on a conductor.
    pub(crate) fn ask_publication(&self) {
        if let Some(request) = self.shared.publish.get() {
            request.ask();
        }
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
            .get(usize::from(track.to_raw()))
            .and_then(newest)
            .filter(|record| record.live)
    }

    /// Whether a track lives at the number `track`, as the last cycle of the conductor wrote it:
    /// whatever its place, past `frame.tracks.limit` too. Read without a lock, nothing allocated.
    pub fn lives(&self, track: TrackId) -> bool {
        self.track(track).is_some()
    }

    /// Whether `track` is paused before its first step, as the last cycle of the conductor wrote it.
    pub fn waits_for_its_first_step(&self, track: TrackId) -> bool {
        self.track(track).is_some_and(|record| {
            record.state == StateWord::Paused && record.progress.next_tick == 0
        })
    }

    /// The pairs of tracks formed now, in their order; none without the option `paired-tracks`.
    pub fn pairs(&self) -> Vec<PairRecord> {
        #[cfg(feature = "paired-tracks")]
        return self
            .shared
            .pairs
            .locked()
            .iter()
            .map(crate::pairing::SharedPair::record)
            .collect();
        #[cfg(not(feature = "paired-tracks"))]
        Vec::new()
    }

    /// The two worlds of the pair of `authority` at the last step both opened; none while
    /// `frame.pairing.compare` is off, or without the option `paired-tracks`.
    pub fn pair_prints(&self, authority: TrackId) -> Option<PairPrints> {
        #[cfg(feature = "paired-tracks")]
        return self
            .shared
            .pairs
            .locked()
            .iter()
            .find(|pair| pair.record().authority == authority)
            .and_then(crate::pairing::SharedPair::compared);
        #[cfg(not(feature = "paired-tracks"))]
        {
            let _ = authority;
            None
        }
    }

    /// The newest record of the run of every view on every track it was seen on.
    pub(crate) fn views(&self, visit: impl FnMut(ViewRecord)) {
        self.shared.views.newest(visit);
    }

    /// The box of the history of the track numbered `track`, once a track was born there.
    pub(crate) fn history(&self, track: TrackId) -> Option<&HistoryPost> {
        self.shared
            .history
            .get()?
            .get(usize::from(track.to_raw()))
            .map(|post| &**post)
    }

    /// The records a read of the history takes when it names no limit, and the most it takes:
    /// the declared values before the board is set on a conductor.
    pub(crate) fn history_limits(&self) -> (u32, u32) {
        match self.shared.history_limits.get() {
            Some(limits) => limits.limits(),
            None => HistoryLimits::new().limits(),
        }
    }

    /// The box of the history of the quotas of the track numbered `track`, once a track was
    /// born there.
    pub(crate) fn quota_history(&self, track: TrackId) -> Option<&HistoryPost<QuotaRecord>> {
        self.shared
            .quota_history
            .get()?
            .get(usize::from(track.to_raw()))
            .map(|post| &**post)
    }

    /// The box of the history of the fingerprints of the track numbered `track`, once a track
    /// was born there.
    pub(crate) fn print_history(&self, track: TrackId) -> Option<&HistoryPost<PrintRecord>> {
        self.shared
            .print_history
            .get()?
            .get(usize::from(track.to_raw()))
            .map(|post| &**post)
    }

    /// The box of the history of the images of the stage at place `output`, once a stage was
    /// added there.
    pub(crate) fn image_history(&self, output: u16) -> Option<&HistoryPost<ImageRecord>> {
        self.shared
            .image_history
            .get()?
            .get(usize::from(output))
            .map(|post| &**post)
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
    /// The topics it says what it sees change on, once the host gave their registry.
    topics: Option<BoardTopics>,
}

/// The topics of the loop the board says
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A14.133, `005-scene-immobile-et-latence.md` A14.133), found once in the
/// registry the host gives: a topic the registry does not declare is never said.
struct BoardTopics {
    registry: Arc<Registry>,
    ticked: Option<TopicId>,
    paused: Option<TopicId>,
    resumed: Option<TopicId>,
    slept: Option<TopicId>,
    woke: Option<TopicId>,
    rate_changed: Option<TopicId>,
    role_changed: Option<TopicId>,
    stepped: Option<TopicId>,
    time_dropped: Option<TopicId>,
    stage_failed: Option<TopicId>,
    reload_overran: Option<TopicId>,
    source_lost: Option<TopicId>,
    source_restored: Option<TopicId>,
    master_fallback: Option<TopicId>,
    cadence_changed: Option<TopicId>,
    state_published: Option<TopicId>,
    /// The looks at whether a topic is read: what proves a topic nobody reads costs one.
    #[cfg(test)]
    looks: Arc<AtomicU64>,
}

/// Fixed (format): the word of a value an event does not hold (no group, no end to a sleep).
const NO_WORD: u64 = u64::MAX;

/// The word an event gives the kind of a lot by: its rank (0 steps, 1 service, 2 image).
fn lot_word(rank: usize) -> u64 {
    u64::try_from(rank).unwrap_or(NO_WORD)
}

impl BoardTopics {
    /// The topics of `registry`.
    fn of(registry: Arc<Registry>) -> Self {
        let topic = |name: &str| registry.topic(name);
        Self {
            ticked: topic(super::TRACK_TICKED.name),
            paused: topic(super::TRACK_PAUSED.name),
            resumed: topic(super::TRACK_RESUMED.name),
            slept: topic(super::TRACK_SLEPT.name),
            woke: topic(super::TRACK_WOKE.name),
            rate_changed: topic(super::TRACK_RATE_CHANGED.name),
            role_changed: topic(super::TRACK_ROLE_CHANGED.name),
            stepped: topic(super::TRACK_STEPPED.name),
            time_dropped: topic(super::TRACK_TIME_DROPPED.name),
            stage_failed: topic(super::STAGE_FAILED.name),
            reload_overran: topic(super::RELOAD_OVERRAN.name),
            source_lost: topic(super::CLOCK_SOURCE_LOST.name),
            source_restored: topic(super::CLOCK_SOURCE_RESTORED.name),
            master_fallback: topic(super::PHASE_MASTER_FALLBACK.name),
            cadence_changed: topic(super::CADENCE_CHANGED.name),
            state_published: topic(super::STATE_PUBLISHED.name),
            #[cfg(test)]
            looks: Arc::default(),
            registry,
        }
    }

    /// Emits `words` on `topic`, if the registry declares it, for the track `track` at its step
    /// `tick`, carrying `invocation`. No barrier: a wait that is not true at once asks the loop
    /// to publish its state (`frame.state_published`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A19.176), which is what makes a transition it missed seen.
    fn emit(
        &self,
        topic: Option<TopicId>,
        (track, tick): (TrackId, u64),
        invocation: InvocationId,
        words: [u64; BOARD_EVENT_WORDS],
    ) {
        let Some(topic) = topic else {
            return;
        };
        #[cfg(test)]
        self.looks.fetch_add(1, Ordering::Relaxed);
        let [first, second, third, fourth] = words;
        let _ = self.registry.emit(
            topic,
            track,
            TickIndex(tick),
            invocation,
            [first, second, third, fourth, 0, 0],
        );
    }

    /// Emits `words` on `topic` for the whole loop: on the main track, at no step, for no call.
    fn emit_loop(&self, topic: Option<TopicId>, words: [u64; BOARD_EVENT_WORDS]) {
        self.emit(topic, (TrackId::MAIN, 0), InvocationId::NONE, words);
    }

    /// Says what changed of the stage `now` from the record `before`, written last: an image
    /// that failed, the case of its cadences. Two comparisons when nothing did.
    fn say_output(&self, before: &OutputRecord, now: &OutputRecord) {
        if now.case_changes != before.case_changes {
            self.emit_loop(
                self.cadence_changed,
                [
                    u64::from(now.output),
                    now.period_ns.unwrap_or(NO_WORD),
                    now.case.unwrap_or(NO_WORD),
                    now.case_changes,
                ],
            );
        }
        if now.failed > before.failed {
            self.emit_loop(
                self.stage_failed,
                [
                    lot_word(LotKind::Image.rank()),
                    u64::from(now.output),
                    now.failed,
                    0,
                ],
            );
        }
    }

    /// Says what changed of the conductor from the record `before`, written last, to `now`: a
    /// swap past its cap, the external source lost or back, the phase master fallen back. A few
    /// comparisons when nothing did.
    fn say_conductor(&self, before: &ConductorRecord, now: &ConductorRecord) {
        let overran = now.tallies.main_service.swaps_overran;
        if overran > before.tallies.main_service.swaps_overran {
            self.emit_loop(self.reload_overran, [overran, 0, 0, 0]);
        }
        let kind = now
            .source
            .or(before.source)
            .map_or(NO_WORD, |source| source.kind.wide_word());
        if now.source_tally.losses > before.source_tally.losses {
            self.emit_loop(self.source_lost, [kind, 0, 0, 0]);
        }
        if now.source_tally.restorations > before.source_tally.restorations {
            self.emit_loop(self.source_restored, [kind, 0, 0, 0]);
        }
        // Fallen back, or fallen back on another stage (the one taken removed).
        if now.master_fell_back
            && (!before.master_fell_back || now.phase_master != before.phase_master)
        {
            self.emit_loop(
                self.master_fallback,
                [now.phase_master.map_or(NO_WORD, u64::from), 0, 0, 0],
            );
        }
    }

    /// Says what changed on the track `id` of `conductor` from the record `before`, written
    /// last, to `now`, written just before: a step played, a state left or entered, a rate.
    /// No allocation; one atomic read for a topic nobody reads.
    fn say(
        &self,
        conductor: &FrameConductor,
        (id, sim): (TrackId, &SimTrack),
        before: &TrackRecord,
        now: &TrackRecord,
    ) {
        let track = u64::from(now.track);
        let next = now.progress.next_tick;
        let emit = |topic: Option<TopicId>, invocation, words: [u64; BOARD_EVENT_WORDS]| {
            self.emit(topic, (id, next), invocation, words);
        };
        if next > before.progress.next_tick {
            emit(
                self.ticked,
                InvocationId::NONE,
                [track, before.progress.next_tick, next - 1, 0],
            );
        }
        if matches!(
            before.hold.kind,
            HoldWord::Stepping | HoldWord::GroupStepping
        ) && now.hold.kind != before.hold.kind
        {
            // The steps of a `frame.step` ended: said before the pause they end in, where the
            // control ended them; a track resumed may have played on since.
            let to = now.hold.ended.or(now.progress.state_tick).unwrap_or(next);
            let cut_short = before.hold.until.is_some_and(|until| to < until);
            emit(
                self.stepped,
                InvocationId::NONE,
                [
                    track,
                    before.hold.since.unwrap_or(NO_WORD),
                    to,
                    u64::from(cut_short),
                ],
            );
        }
        if now.state != before.state {
            match before.state {
                StateWord::Paused => emit(self.resumed, InvocationId::NONE, [track, next, 0, 0]),
                StateWord::Asleep => emit(self.woke, InvocationId::NONE, [track, next, 0, 0]),
                StateWord::Awake => {}
            }
            match now.state {
                StateWord::Paused => {
                    let at = now.progress.state_tick.unwrap_or(next);
                    let group = sim.group();
                    // The tracks of its group paused: a walk of the tracks, on a pause only.
                    let members = group.map_or(0, |group| {
                        conductor
                            .tracks()
                            .iter()
                            .filter(|(_, other)| {
                                other.group() == Some(group)
                                    && matches!(other.state, TrackState::Paused { .. })
                            })
                            .count()
                    });
                    emit(
                        self.paused,
                        conductor.paused_by(id),
                        [
                            track,
                            at,
                            now.group.map_or(NO_WORD, u64::from),
                            u64::try_from(members).unwrap_or(u64::MAX),
                        ],
                    );
                }
                StateWord::Asleep => emit(
                    self.slept,
                    InvocationId::NONE,
                    [
                        track,
                        now.progress.state_tick.unwrap_or(next),
                        now.progress.wakes_at.unwrap_or(NO_WORD),
                        0,
                    ],
                ),
                StateWord::Awake => {}
            }
        }
        if now.counts.drops > before.counts.drops {
            emit(
                self.time_dropped,
                InvocationId::NONE,
                [
                    track,
                    now.counts
                        .dropped_ticks
                        .saturating_sub(before.counts.dropped_ticks),
                    now.counts
                        .dropped_ns
                        .saturating_sub(before.counts.dropped_ns),
                    0,
                ],
            );
        }
        for (rank, (&failed, &was)) in now.failed.iter().zip(&before.failed).enumerate() {
            if failed > was {
                emit(
                    self.stage_failed,
                    InvocationId::NONE,
                    [lot_word(rank), track, failed, 0],
                );
            }
        }
        if now.rate != before.rate {
            emit(
                self.rate_changed,
                InvocationId::NONE,
                [
                    track,
                    u64::from(now.rate.num()),
                    u64::from(now.rate.den()),
                    next,
                ],
            );
        }
        if (now.role, now.authority) != (before.role, before.authority) {
            emit(
                self.role_changed,
                InvocationId::NONE,
                [
                    track,
                    u64::try_from(now.role.rank()).unwrap_or(NO_WORD),
                    now.authority.map_or(NO_WORD, u64::from),
                    0,
                ],
            );
        }
    }
}

impl StatusBoard {
    /// A board, and its reading end, which the host publishes.
    pub fn new() -> (Self, StatusReader) {
        let conductor = SequencedRing::new(BOARD_RECORDS);
        let shared = Arc::new(BoardShared {
            conductor: conductor.reader(),
            cycle: CycleWords::default(),
            lateness: OnceLock::new(),
            publish: OnceLock::new(),
            tracks: ReaderTable::new(),
            outputs: ReaderTable::new(),
            views: ViewTable::new(),
            history: OnceLock::new(),
            image_history: OnceLock::new(),
            quota_history: OnceLock::new(),
            print_history: OnceLock::new(),
            history_limits: OnceLock::new(),
            #[cfg(feature = "paired-tracks")]
            pairs: std::sync::Mutex::default(),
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
                topics: None,
            },
            reader,
        )
    }

    /// `pair` formed: `StatusReader::pairs` gives it from now on.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn pair_formed(&self, pair: crate::pairing::SharedPair) {
        self.shared.pairs.locked().push(pair);
    }

    /// The pair of the authority `authority` ended.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn pair_ended(&self, authority: TrackId) {
        self.shared
            .pairs
            .locked()
            .retain(|pair| pair.record().authority != authority);
    }

    /// Gives the board the registry the topics of the loop are said in: the host, once, before
    /// the board is set on the conductor. The topics are found here, never in a cycle.
    pub fn with_topics(&mut self, registry: Arc<Registry>) {
        self.topics = Some(BoardTopics::of(registry));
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
        let service = conductor
            .main_service_load()
            .map_or_else(|| self.service_counts(), |load| load.counts);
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
                    // A number a removed track held is a new track: compared with nothing.
                    let before = self
                        .tracks
                        .get(at)
                        .and_then(Option::as_ref)
                        .map(|written| written.last)
                        .filter(|last| last.live);
                    write_at(&mut self.tracks, &self.shared.tracks, at, record);
                    // Said once the record is written: a wait that hears it reads the state.
                    if let (Some(topics), Some(before)) = (&self.topics, before) {
                        topics.say(conductor, (id, track), &before, &record);
                    }
                    self.write_views(conductor, id, at);
                }
                // Removed: said once.
                None => self.retire_track(at),
            }
        }
        for rank in marks.stages.iter() {
            match output_record(conductor, rank) {
                Some(record) => {
                    // A place a removed stage held is a new stage: compared with nothing.
                    let before = self
                        .outputs
                        .get(rank)
                        .and_then(Option::as_ref)
                        .map(|written| written.last)
                        .filter(|last| {
                            last.live && last.place.generation == record.place.generation
                        });
                    write_at(&mut self.outputs, &self.shared.outputs, rank, record);
                    if let (Some(topics), Some(before)) = (&self.topics, before) {
                        topics.say_output(&before, &record);
                    }
                }
                // Its stage removed: said once.
                None => self.retire_output(rank),
            }
        }
        #[cfg(debug_assertions)]
        self.guard(conductor);
        let record = conductor_record(conductor, &status, source, service, self.wait_method);
        if self.conductor_last != Some(record) {
            self.conductor.push(record);
            let before = self.conductor_last.replace(record);
            if let (Some(topics), Some(before)) = (&self.topics, before) {
                topics.say_conductor(&before, &record);
            }
        }
        // Asked by a wait, after every record of the cycle: the event that makes it judge the
        // state again. Never said otherwise.
        if conductor.publication_asked()
            && let Some(topics) = &self.topics
        {
            topics.emit_loop(topics.state_published, [status.tally.cycles, 0, 0, 0]);
        }
    }

    /// Gives the board the request that the loop publish its state, when the board is set on
    /// the conductor, off the frame.
    pub(crate) fn read_requests(&mut self, request: PublishRequest) {
        // Set once: the board is set on one conductor, once, and never given back.
        let _ = self.shared.publish.set(request);
    }

    /// Reads the history of the tracks of the conductor through `history`, that of the images
    /// of its stages through `images`, that of the quotas of its tracks through `quotas` and that
    /// of the fingerprints of their worlds through `prints`, each read taking `limits`, when the
    /// board is set on it, off the frame.
    pub(crate) fn read_history(
        &mut self,
        history: Arc<OnceTable<Arc<HistoryPost>>>,
        images: Arc<OnceTable<Arc<HistoryPost<ImageRecord>>>>,
        quotas: Arc<OnceTable<Arc<HistoryPost<QuotaRecord>>>>,
        prints: Arc<OnceTable<Arc<HistoryPost<PrintRecord>>>>,
        limits: Arc<HistoryLimits>,
    ) {
        // Set once: the board is set on one conductor, once, and never given back.
        let _ = self.shared.history.set(history);
        let _ = self.shared.image_history.set(images);
        let _ = self.shared.quota_history.set(quotas);
        let _ = self.shared.print_history.set(prints);
        let _ = self.shared.history_limits.set(limits);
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
            .as_ref()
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
pub(crate) fn count_of(counts: &[u64], kind: LotKind) -> u64 {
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
        _ if conductor.waits_for_graph(id) => (DueWord::Graph, None),
        Due::At(at) => (DueWord::At, Some(at.0)),
        Due::Now => (DueWord::Now, None),
        Due::NextImage => (DueWord::NextImage, None),
        Due::NextBeat => (DueWord::NextBeat, None),
    };
    let next = clock.next_tick();
    let (asked, awake_by) = conductor.track_asked(id);
    TrackRecord {
        live: true,
        track: id.to_raw(),
        name: track.name.raw(),
        role,
        authority,
        group: track.group().map(|group| group.to_raw()),
        state,
        progress: TrackProgress {
            state_tick,
            wakes_at,
            next_tick: next.0,
            sim_time_ns: tick_start(clock.anchor(), next).0,
        },
        rate: clock.rate(),
        step_mode: clock.step_mode(),
        clock_mode: clock.mode(),
        speed_bits: clock.real_anchor().speed.as_f64().to_bits(),
        counts: conductor.track_counts(id, track),
        due,
        due_at,
        hold: conductor.track_hold(id),
        asked,
        awake: TrackAwake::of(&awake_by),
        failed: conductor.track_failed(id),
        service_failures: conductor.service_failures(id),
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
    let (graphs_replaced, graph_waiting) = conductor.output_graph_swaps(output)?;
    let (case_changes, case, period_ns) = conductor.output_cadence(output)?;
    Some(OutputRecord {
        live: true,
        output: raw,
        name: conductor.output_name(output),
        place: OutputPlace {
            generation,
            leaving,
            group,
            phase_master: conductor
                .phase_master()
                .is_some_and(|(master, _)| master == output),
            graphs_replaced,
            graph_waiting,
        },
        images: OutputImages {
            images,
            images_refused,
            steps_skipped: conductor.steps_skipped(output).unwrap_or_default(),
            load,
        },
        redraw: drawing.redraw.wide_word(),
        reason: drawing.reason.map(|reason| reason.wide_word()),
        last_image_ns: drawing.last_image.map(|at| at.0),
        rested_at_ns: drawing.rested_at.map(|at| at.0),
        hidden_after_ns: drawing.hidden_after.map(|at| at.0),
        failed: conductor.output_failed(output).unwrap_or_default(),
        case_changes,
        case: case.map(u64::from),
        period_ns,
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
        // The counts of the cycle are the conductor's own part (`ConductorStatus::tally`), taken
        // whole with the instant, the sleep and the lots in flight, which it does not hold.
        conductor: ConductorCycle {
            now_ns: now.0,
            deadline_ns: deadline.map(|at| at.0),
            tally: status.tally,
            in_flight: u64::try_from(conductor.in_flight()).unwrap_or(u64::MAX),
            cycle_ns: conductor.cycle_ns(),
        },
        source_beats: source.map_or(0, |state| state.beats),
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
    let graphs = conductor.graph_request_counts();
    ConductorRecord {
        run_refused: status.run_refused,
        stage_failed: status.stage_failed,
        holds: status.holds,
        main_track: conductor.main_track().map(TrackId::to_raw),
        phase_master: master.map(|(output, _)| output.0),
        master_fell_back: master.is_some_and(|(_, fell_back)| fell_back),
        master_asked: conductor.phase_master_asked(),
        wait_method,
        frame_period_ns: conductor.target_frame_period().map(|period| period.0),
        source: source.map(|state| state.standing),
        source_tally: source.map(|state| state.tally).unwrap_or_default(),
        tallies: ConductorTallies {
            drains_refused: crate::idle::drains_refused(),
            main_service: service,
            events: status.events,
            stage_requests_refused: requests.refused,
            stage_requests_cancelled: requests.cancelled,
            stage_requests_in_flight: requests.in_flight,
            stage_requests_max: requests.bound,
            graph_requests_refused: graphs.refused,
            graph_requests_cancelled: graphs.cancelled,
            graph_requests_in_flight: graphs.in_flight,
            graph_requests_max: graphs.bound,
            group_waits: status.group_waits,
        },
    }
}

pub(super) mod words;

#[cfg(test)]
mod tests;
