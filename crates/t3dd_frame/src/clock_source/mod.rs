//! External clock sources: the ticks a source outside the engine delivers, the kinds of
//! source, and the visible fallback when a source is lost.
//!
//! Written by the lot frame-L2 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.16 points 3 and 7).
//!
//! A sync card, a broadcast time code, a precision clock of the network, the runtime of a
//! headset or the clock of the sound may say when a step or an image is due. One door for
//! all: an `ExternalClockSource`, filled by a module, runs on a peripheral thread of the
//! scheduler, pushes each beat into a ring of one producer, and wakes the conductor. The
//! conductor counts the beats: the steps due at a beat follow from the beat and the rate of
//! the source, without drift. Losing the source stops nothing: without a beat for
//! `frame.clock.external_timeout_periods` periods of the source, the tracks it drives fall
//! back to real time, and the feed says so; they take the source again at its next beat.

use core::num::NonZeroUsize;

use t3dd_base::{Nanos, Rate, Timecode, TimecodeFormat, WallTime};
use t3dd_collections::{SpscConsumer, SpscRing};
use t3dd_tasks::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, Scheduler,
    TaskOwner,
};

use crate::commands::{SourceStanding, SourceTally};
use crate::conductor::WakeHandle;
use crate::track::FrameError;

/// Fixed (structure): the beats the ring of a source holds for each period of its delay of
/// loss (`frame.clock.external_timeout_periods`,
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A8.8):
/// the window the source writes and the window the conductor reads, so that a source that
/// beats through a whole delay of loss never finds the ring full.
const BEATS_PER_TIMEOUT_PERIOD: usize = 2;

/// A beat of an external source: the monotonic instant it came at and, when the source
/// knows them, the number of its image, its time code (in the format the source declares),
/// a wall time, and the instant the image is to be shown at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ExternalTick {
    /// The instant of the beat, on the engine's monotonic clock.
    pub at: Nanos,
    /// The number of the image the beat is for, when the source numbers them.
    pub image: Option<u64>,
    /// The time code of the beat, read in the source's `timecode_format`.
    pub timecode: Option<Timecode>,
    /// The wall time of the beat, when the source keeps one.
    pub wall: Option<WallTime>,
    /// The instant the image of the beat is to be shown at (the runtime of a headset).
    pub display_at: Option<Nanos>,
}

/// What kind of device a source is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClockSourceKind {
    /// A source of the tests, pushed by them.
    Test,
    /// A sync card.
    Genlock,
    /// A broadcast time code.
    Timecode,
    /// A precision clock of the network.
    Ptp,
    /// The runtime of a headset.
    XrRuntime,
    /// The clock of the sound device.
    Audio,
}

// Every kind at its rank, the word the board of the state keeps it as.
t3dd_base::define_choice_table!(pub(crate) ClockSourceKind {
    Test,
    Genlock,
    Timecode,
    Ptp,
    XrRuntime,
    Audio
} read wide);

/// A source of beats outside the engine, filled by a module. It runs on a peripheral thread
/// of the scheduler (`DedicatedRole::Peripheral { clock: true }`), never on the conductor.
pub trait ExternalClockSource: Send {
    /// What it is.
    fn kind(&self) -> ClockSourceKind;
    /// The rate of its beats.
    fn cadence(&self) -> Rate;
    /// The format of its time codes, read once when it is registered; a change of format is
    /// a loss, then a new registration.
    fn timecode_format(&self) -> Option<TimecodeFormat>;
    /// Pushes each beat into `out`, then wakes the conductor by `wake`, until
    /// `stop.should_stop()` says so. `stop` is the context of the peripheral thread the source
    /// runs on, the one stop token of the engine: it is raised when the feed is dropped or the
    /// engine stops. A beat the ring has no room for is the source's to drop.
    fn run(&mut self, out: &mut SpscRing<ExternalTick>, wake: &WakeHandle, stop: &DedicatedContext);
}

/// What the conductor knows of the source that drives it: whether it is lost, and its
/// counts, as `frame.status` reads them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClockSourceState {
    /// What the source is, the rate of its beats, and whether it is lost: what the record of
    /// the board keeps.
    pub standing: SourceStanding,
    /// The format of its time codes.
    pub timecode_format: Option<TimecodeFormat>,
    /// The beats received.
    pub beats: u64,
    /// The times it was lost and came back.
    pub tally: SourceTally,
    /// The last beat received.
    pub last: Option<ExternalTick>,
}

/// What a cycle of the conductor learnt from the source.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) enum SourceChange {
    /// Nothing changed.
    #[default]
    None,
    /// The source was lost at this cycle.
    Lost,
    /// The source came back at this cycle.
    Restored,
}

/// The feed of a source: the consumer side of its ring, its thread, and its state. Kept by
/// the conductor; read at each cycle without a lock.
pub(crate) struct ExternalClockFeed {
    ticks: SpscConsumer<ExternalTick>,
    thread: DedicatedThread,
    timeout_ns: u64,
    last_beat: Nanos,
    state: ClockSourceState,
}

impl ExternalClockFeed {
    /// Starts `source` on a peripheral thread of `scheduler`, with a ring for
    /// `BEATS_PER_TIMEOUT_PERIOD` beats per period of the delay of loss (`periods`,
    /// `frame.clock.external_timeout_periods`, checked against the bounds of the setting when
    /// the conductor was made): beats wait there for the conductor, which reads them at each
    /// cycle. The delay of loss starts at `now`, the instant of the pose in the conductor's
    /// own time (`007-temps-du-film-et-horloges.md` A9.9): its clock now, never before its last cycle. The thread is
    /// opened for `owner`, the life of the module the source comes from, when it has one.
    pub(crate) fn start(
        scheduler: &Scheduler,
        owner: Option<TaskOwner>,
        mut source: Box<dyn ExternalClockSource>,
        wake: WakeHandle,
        periods: u32,
        now: Nanos,
    ) -> Result<Self, FrameError> {
        let cadence = source.cadence();
        let state = ClockSourceState {
            standing: SourceStanding {
                kind: source.kind(),
                cadence,
                lost: false,
            },
            timecode_format: source.timecode_format(),
            beats: 0,
            tally: SourceTally::default(),
            last: None,
        };
        let timeout_ns = u64::try_from(cadence.instant_ns(u64::from(periods))).unwrap_or(u64::MAX);
        let capacity = usize::try_from(periods)
            .ok()
            .and_then(|periods| periods.checked_mul(BEATS_PER_TIMEOUT_PERIOD))
            .and_then(NonZeroUsize::new)
            .unwrap_or(NonZeroUsize::MIN);
        let (mut producer, ticks) = SpscRing::new(capacity);
        let spec = DedicatedSpec {
            name: "t3dd-frame-clock-source",
            role: DedicatedRole::Peripheral { clock: true },
            class: None,
            waited: false,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        let body = Box::new(move |context: &DedicatedContext| {
            source.run(&mut producer, &wake, context);
        });
        let thread = match owner {
            Some(owner) => scheduler
                .task_opener()
                .spawn_dedicated_for(owner, spec, body),
            None => scheduler.spawn_dedicated(spec, body),
        }
        .map_err(|error| super::conductor::errors::scheduler(&error))?;
        Ok(Self {
            ticks,
            thread,
            timeout_ns,
            last_beat: now,
            state,
        })
    }

    /// What the conductor knows of the source.
    pub(crate) fn state(&self) -> ClockSourceState {
        self.state
    }

    /// The next beat waiting, if any; a beat after a loss restores the source.
    #[inline]
    pub(crate) fn next_beat(&mut self) -> Option<(ExternalTick, SourceChange)> {
        let tick = self.ticks.pop()?;
        self.state.beats = self.state.beats.saturating_add(1);
        self.state.last = Some(tick);
        self.last_beat = self.last_beat.max(tick.at);
        let change = if self.state.standing.lost {
            self.state.standing.lost = false;
            self.state.tally.restorations = self.state.tally.restorations.saturating_add(1);
            SourceChange::Restored
        } else {
            SourceChange::None
        };
        Some((tick, change))
    }

    /// Counts the delay of loss from `now` again: the host's first image gives the time of
    /// the conductor its origin (`002-architecture-conducteur-et-lots.md` A9.26).
    pub(crate) fn count_loss_from(&mut self, now: Nanos) {
        self.last_beat = now;
    }

    /// Whether the source is lost at `now`: no beat for the delay of loss. Said once, at the
    /// cycle it happens.
    #[inline]
    pub(crate) fn check_loss(&mut self, now: Nanos) -> SourceChange {
        if self.state.standing.lost || now.saturating_since(self.last_beat).0 <= self.timeout_ns {
            return SourceChange::None;
        }
        self.state.standing.lost = true;
        self.state.tally.losses = self.state.tally.losses.saturating_add(1);
        SourceChange::Lost
    }

    /// The instant the source is lost at without a beat: a deadline of the conductor's
    /// sleep while it is not lost.
    #[inline]
    pub(crate) fn loss_deadline(&self) -> Option<Nanos> {
        (!self.state.standing.lost).then(|| {
            Nanos(
                self.last_beat
                    .0
                    .saturating_add(self.timeout_ns)
                    .saturating_add(1),
            )
        })
    }
}

impl Drop for ExternalClockFeed {
    fn drop(&mut self) {
        self.thread.request_stop();
    }
}
