//! The output stage of trial of the example (design of the frame loop §3.13 and §12; spec 343,
//! point 2): what the preparation of an image does, on the processor and without a window. Served
//! by the module of the game (`world_demo`): its preparation asks for its service, its service
//! deposits the stage on the board of the outputs while a cadence holds, and keeps its lease.
//!
//! The stage is `main`, the phase master by default. It draws at its cadence, the setting
//! `frame.output.rate_hz` of its scope, read in the copies of its scope by the root of its image.
//! Empty, there is no output. The module does not add the stage while the copy of the world holds
//! no cadence (the value of `main`: an output that does not live has no value of its own). It
//! removes the stage when its image reads none: at once when the copy of the world holds none
//! either, after one more image that reads none otherwise (a value of `main` of its own, not an
//! old reading). It adds the stage back when the version of that copy moves and a cadence holds
//! (`demo.take_rules` asks the module then). The graph of its image has two exclusive nodes:
//!
//! 1. the root: the settings of the stage applied (`ImageInput::apply_settings`), the delays of the
//!    steps taken measured (`OutputCadence::take_slot`), the case chosen again when the cadence of
//!    the stage, the rate of the steps or a rule changed (`OutputCadence::choose`), the instant
//!    shown placed (`OutputCadence::instant`), the steps taken queued (`CpuInterpolation::apply`)
//!    and the movers sampled at that instant (`CpuInterpolation::sample`);
//! 2. the fingerprint of the transforms shown, a hash of their bytes (`ContentHasher`), kept with
//!    the number of its image in a ring reserved when the stage is added: the images of
//!    `frame.history.span_ms` at `frame.history.image_rate_ceiling_hz`. Full, the oldest leaves
//!    and is counted.
//!
//! What the nodes change from one image to the next (the cadence, the interpolation, the
//! transforms shown) lives in one box, taken by each node from a queue of one place and given back
//! at its end: no lock and no allocation in an image once the box is made. The box is reserved for
//! the swarm the stage shows: when the movers near its reserve, the root asks the service of the
//! module, which makes a larger box off the image (`demo.output_records_most` bounds the records
//! of the steps queued); the root takes it at its next image and hands the old one back to the
//! service, which drops it.
//!
//! The rate of the steps of the main track is a setting of the track, out of the copies of a
//! stage: the module of the game reads it in the copies of the world at its service. The root asks
//! that service again when the newest step it takes does not last a period of the rate it holds.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{
    AtomicRate, ErrorCode, HasErrorCode, MS_PER_SECOND, NS_PER_SECOND, Nanos, Rate, TrackId,
};
use t3dd_collections::{BoundedQueue, ContentHash, ContentHasher};
use t3dd_ecs::{EcsError, World};
use t3dd_frame::cadence::{CadenceInputs, OutputCadence, StageRules, choose_cadence};
use t3dd_frame::clock::{RealAnchor, SimClock};
use t3dd_frame::conductor::{
    FrameSettings, ImageInput, ImageReport, ImageRequest, MAIN_OUTPUT, OutputBoard, OutputStage,
    StageLease, StageRequest, StageState, TrackClockSettings,
};
use t3dd_frame::interp::{CpuInterpolation, DisplayInstant, InterpolatedTransform};
use t3dd_frame::pacing::DisplayCadence;
use t3dd_frame::ring::FrameSlot;
use t3dd_frame::settings::{
    FrameCadenceSettings, FrameHistorySettings, FrameInterpolationBlendSettings,
    FrameInterpolationSettings, FrameOutputRateSettings, FramePipelineSettings, FrameSimSettings,
};
use t3dd_module::ServiceRequester;
use t3dd_settings::{PublishedCopies, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{
    BoundGraph, ExclusiveOutcome, ExclusiveTask, GraphCompiler, GraphSpec, NodeKind, NodeSpec,
    OrderConstraint, RunInput, TaskContext, TaskFault,
};

use crate::world_demo::{DEMO_CHANNEL, DemoSettings, MODULE_NAME};

/// Fixed (structure): a bit of `TrialShared::reading`: the last image read no cadence, no
/// output; the module removes the stage.
const READ_EMPTY: u8 = 1;

/// Fixed (structure): a bit of `TrialShared::reading`: the module asked one more image, to read
/// the copies of the stage again.
const CONFIRM_ASKED: u8 = 2;

/// Fixed (structure): a bit of `TrialShared::reading`: an image asked read no cadence either, the
/// empty value is the stage's own.
const CONFIRMED_EMPTY: u8 = 4;

/// The word `reading` after an image that read `changed` (`None` nothing new, `Some(rate)` a
/// cadence moved): an empty cadence read by an image asked is confirmed; the request taken.
fn image_read(reading: u8, changed: Option<Option<Rate>>) -> u8 {
    let read = match changed {
        Some(rate) => {
            if rate.is_none() {
                READ_EMPTY
            } else {
                0
            }
        }
        None => reading & (READ_EMPTY | CONFIRMED_EMPTY),
    };
    if reading & CONFIRM_ASKED != 0 && read & READ_EMPTY != 0 {
        read | CONFIRMED_EMPTY
    } else {
        read
    }
}

/// What the service reads in the word `reading`: `None` a cadence; `Some(confirmed)` none, read
/// again by an image asked or not.
fn service_read(reading: u8) -> Option<bool> {
    (reading & READ_EMPTY != 0).then_some(reading & CONFIRMED_EMPTY != 0)
}

/// Fixed (format): the name of the memory account of the stage of trial.
pub(crate) const ACCOUNT: &str = "demo.output_stage";

/// Fixed (format): the name of the graph of its image.
const GRAPH: &str = "demo.output_image";

/// Fixed (format): the name of the root of the graph of its image.
const ROOT_NODE: &str = "demo.output_root";

/// Fixed (format): the name of the node that takes the fingerprint of the transforms shown.
const PRINT_NODE: &str = "demo.output_print";

/// Fixed (structure): the rank of the root among the nodes of the graph, which the fingerprint
/// follows.
const ROOT_RANK: usize = 0;

/// Fixed (structure): the places of the queue of the box of the image, one: the images of a stage
/// never overlap, so the box is in one node at a time.
const ONE_BOX: NonZeroUsize = NonZeroUsize::MIN;

/// Fixed (structure): the least movers a box is reserved for, one: a box of none never reaches
/// the share that asks a larger one, so the first mover the root follows would never ask, even
/// under a bound of the records below the steps pending.
const LEAST_MOVERS: usize = 1;

/// Fixed (math): the hundredths of a whole, of `demo.output_ask_at_percent`.
const PERCENT: usize = 100;

/// Fixed (format): the bytes of one transform shown in its fingerprint, little-endian: the
/// instance (one `u32`), the position (three `f64`), the rotation (four `f32`) and the scale
/// (three `f32`).
const PRINT_BYTES: usize = 4 + 3 * 8 + 4 * 4 + 3 * 4;

/// The fingerprint of the transforms one image showed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShownPrint {
    /// The number of the image.
    pub image: u64,
    /// The newest step the image had taken, if it had taken one.
    pub newest_step: Option<u64>,
    /// The hash of the transforms shown, in the order the interpolation gives them.
    pub hash: ContentHash,
}

/// What a reader of the stage sees: its fingerprints, its cadence, the images it showed. Kept
/// apart from the box of the image, so that a reader holds no reserve of the image.
#[derive(Debug)]
pub struct TrialReadout {
    /// The cadence of the stage, as its last image read it; empty: no cadence of its own.
    cadence: AtomicRate,
    /// The fingerprints of the images, the oldest first.
    prints: BoundedQueue<ShownPrint>,
    /// The fingerprints that left the full ring for a newer one.
    prints_lost: AtomicU64,
    /// The images whose fingerprint was taken.
    shown: AtomicU64,
    /// The nodes that found no box: a fault, never an ordinary image.
    box_missing: AtomicU64,
    /// The distance that cuts the interpolation the root applies, the bits of an `f64`.
    snap_distance_m: AtomicU64,
    /// `demo.output_ask_at_percent`, as the module of the game last gave it.
    ask_at_percent: AtomicUsize,
}

impl TrialReadout {
    /// The next fingerprint kept, the oldest first.
    pub fn next_print(&self) -> Option<ShownPrint> {
        self.prints.pop()
    }

    /// The fingerprints the full ring let go.
    pub fn prints_lost(&self) -> u64 {
        self.prints_lost.load(Ordering::Acquire)
    }

    /// The images whose fingerprint was taken.
    pub fn images_shown(&self) -> u64 {
        self.shown.load(Ordering::Acquire)
    }

    /// The nodes that found no box: zero, but for a fault.
    pub fn boxes_missing(&self) -> u64 {
        self.box_missing.load(Ordering::Acquire)
    }

    /// The cadence of the stage as its last image read it.
    pub fn cadence(&self) -> Option<Rate> {
        self.cadence.load()
    }

    /// The distance that cuts the interpolation the root applies, in metres.
    pub fn snap_distance_m(&self) -> f64 {
        f64::from_bits(self.snap_distance_m.load(Ordering::Acquire))
    }

    /// The share of the reserve at which the root asks a larger box, in hundredths.
    pub fn ask_at_percent(&self) -> usize {
        self.ask_at_percent.load(Ordering::Acquire)
    }
}

/// What the stage, its nodes and the module that serves it share.
#[derive(Debug)]
struct TrialShared {
    /// What a reader sees.
    readout: Arc<TrialReadout>,
    /// The rate of the steps of the main track, as the module of the game last read it.
    steps: AtomicRate,
    /// `frame.interpolation.snap_distance_m` of the main track, as the module of the game last
    /// read it: the bits of an `f64`.
    snap_distance_m: AtomicU64,
    /// The length of the step the root asked the service for last; 0 before any, and again
    /// each time the module reads another rate.
    asked_for_length: AtomicU64,
    /// The box of what the nodes change from one image to the next.
    image_box: BoundedQueue<Box<ImageState>>,
    /// A larger box the service made, which the root takes at its next image.
    next_box: BoundedQueue<Box<ImageState>>,
    /// The box the root left for a larger one, which the service drops off the image.
    retired_box: BoundedQueue<Box<ImageState>>,
    /// The places the interpolation of the root held at its last image: the movers it follows
    /// and the places they left free, what a larger box must hold.
    members_seen: AtomicUsize,
    /// The reserve of movers for which the root asked a larger box last; 0 before any.
    room_asked: AtomicUsize,
    /// The movers of the reserve of the box in force, or of the one made and not yet taken.
    reserved_movers: AtomicUsize,
    /// The records of that reserve.
    reserved_records: AtomicUsize,
    /// What the images read of the cadence, one word written and read at once: `READ_EMPTY`,
    /// `CONFIRM_ASKED`, `CONFIRMED_EMPTY`.
    reading: AtomicU8,
}

impl TrialShared {
    /// What the stage of `sizes`, reserved for `reserve`, shares, its box not given yet.
    fn new(sizes: &TrialSizes, reserve: Reserve) -> Self {
        Self {
            readout: Arc::new(TrialReadout {
                cadence: AtomicRate::empty(),
                prints: BoundedQueue::new(sizes.prints),
                prints_lost: AtomicU64::new(0),
                shown: AtomicU64::new(0),
                box_missing: AtomicU64::new(0),
                snap_distance_m: AtomicU64::new(sizes.snap_distance_m.to_bits()),
                ask_at_percent: AtomicUsize::new(sizes.ask_at_percent),
            }),
            steps: AtomicRate::empty(),
            snap_distance_m: AtomicU64::new(sizes.snap_distance_m.to_bits()),
            asked_for_length: AtomicU64::new(0),
            image_box: BoundedQueue::new(ONE_BOX),
            next_box: BoundedQueue::new(ONE_BOX),
            retired_box: BoundedQueue::new(ONE_BOX),
            members_seen: AtomicUsize::new(0),
            room_asked: AtomicUsize::new(0),
            reserved_movers: AtomicUsize::new(reserve.movers),
            reserved_records: AtomicUsize::new(reserve.records),
            reading: AtomicU8::new(0),
        }
    }

    /// Takes the box of the image, counting a node that found none.
    fn take_box(&self) -> Option<Box<ImageState>> {
        let taken = self.image_box.pop();
        if taken.is_none() {
            self.readout.box_missing.fetch_add(1, Ordering::AcqRel);
        }
        taken
    }

    /// Gives the box back. The queue holds its one place: it never refuses, but for a fault.
    fn give_box(&self, state: Box<ImageState>) {
        if self.image_box.push(state).is_err() {
            self.readout.box_missing.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// The root follows `members` movers in a box reserved for `reserve`: said to the service;
    /// whether to ask the service for a larger box, once per reserve, as they near it.
    fn wants_room(&self, members: usize, reserve: usize) -> bool {
        self.members_seen.store(members, Ordering::Release);
        let ask_at = self.readout.ask_at_percent();
        members.saturating_mul(PERCENT) >= reserve.saturating_mul(ask_at)
            && self.room_asked.swap(reserve, Ordering::AcqRel) != reserve
    }

    /// The reserve in force, or the one made and not yet taken.
    fn reserved(&self) -> Reserve {
        Reserve {
            movers: self.reserved_movers.load(Ordering::Acquire),
            records: self.reserved_records.load(Ordering::Acquire),
        }
    }

    /// The values the module of the game read in the copies of the world at its service: the
    /// rate of the steps (a new one lets the root ask again for a length it asked before) and the
    /// distance that cuts the interpolation.
    fn follow(&self, sizes: &TrialSizes) {
        if self.steps.load() != Some(sizes.steps) {
            self.steps.store(sizes.steps);
            self.asked_for_length.store(0, Ordering::Release);
        }
        self.snap_distance_m
            .store(sizes.snap_distance_m.to_bits(), Ordering::Release);
        self.readout
            .ask_at_percent
            .store(sizes.ask_at_percent, Ordering::Release);
    }

    /// At a service, off the image: the box the root left dropped here; a larger box made for
    /// `sizes` when the swarm the root saw asks more than the reserve, `make` making it. Nothing
    /// while a box made waits for the root.
    fn follow_reserve(
        &self,
        sizes: &TrialSizes,
        make: impl FnOnce(Reserve) -> Result<ImageState, ErrorCode>,
    ) {
        // A place of one box: one pop empties it.
        drop(self.retired_box.pop());
        if !self.next_box.is_empty() {
            return;
        }
        let held = self.reserved();
        let wanted = sizes.reserve(self.members_seen.load(Ordering::Acquire));
        if wanted.movers <= held.movers && wanted.records <= held.records {
            return;
        }
        let wanted = Reserve {
            movers: wanted.movers.max(held.movers),
            records: wanted.records.max(held.records),
        };
        if let Ok(state) = make(wanted)
            && self.next_box.push(Box::new(state)).is_ok()
        {
            self.reserved_movers.store(wanted.movers, Ordering::Release);
            self.reserved_records
                .store(wanted.records, Ordering::Release);
        }
    }

    /// At the start of an image: the larger box the service made, if one waits, takes the place
    /// of `state`, which goes back to the service. A box that would not hold what `state` holds
    /// now (the swarm grew since the service) goes back unused, and the root asks again: never an
    /// allocation in the image.
    fn take_larger(&self, mut state: Box<ImageState>) -> Box<ImageState> {
        let Some(mut larger) = self.next_box.pop() else {
            return state;
        };
        // The service empties this place before it makes a box: it has room, but for a fault,
        // where the box falls here.
        if !larger.reserve.holds(state.interpolation.held_slots()) {
            let _full = self.retired_box.push(larger);
            self.reserved_movers
                .store(state.reserve.movers, Ordering::Release);
            self.reserved_records
                .store(state.reserve.records, Ordering::Release);
            self.room_asked.store(0, Ordering::Release);
            return state;
        }
        larger.carry_on_from(&mut state);
        let _full = self.retired_box.push(state);
        larger
    }
}

/// What a reader sees of the stage the module of the game of this process deposited last, once
/// it did: never its box.
static LAST_SERVED: Mutex<Option<Arc<TrialReadout>>> = Mutex::new(None);

/// What a reader sees of the stage the module of the game deposited last: its fingerprints, its
/// cadence, the images it showed. Read off the image, by whoever follows the output.
pub fn last_served() -> Option<Arc<TrialReadout>> {
    LAST_SERVED.locked().clone()
}

/// What the nodes of the image change from one image to the next.
struct ImageState {
    /// The case and the instant shown.
    cadence: OutputCadence,
    /// The rules of the cadence of the stage.
    rules: StageRules,
    /// Whether an image read the copies of the stage whole: the first does, the others read
    /// what changed.
    copies_read: bool,
    /// The cadence and the rate of the steps the case was chosen for; `None` before any choice.
    chosen_for: Option<(Rate, Rate)>,
    /// The movers of the main track, interpolated.
    interpolation: CpuInterpolation,
    /// The transforms shown by the image.
    shown: FrameBuffer<InterpolatedTransform>,
    /// The bytes of the transforms shown, hashed in one piece: the hasher works on many blocks
    /// at once only on a long piece.
    print_bytes: FrameBuffer<[u8; PRINT_BYTES]>,
    /// The newest step taken, and the anchor of its lot, none when the steps do not follow the
    /// real time (`as_fast_as_possible`, `lockstep`, `external`).
    newest: Option<(SimClock, Option<RealAnchor>)>,
    /// The image before was the first to pass the newest step: this one raises the delay.
    raise_due: bool,
    /// The newest step taken had its raise.
    raised: bool,
    /// The distance that cuts the interpolation, as given it last.
    snap_distance_m: f64,
    /// What the box was reserved for.
    reserve: Reserve,
}

impl ImageState {
    /// What a larger box takes from `before`, the box it replaces: the case and the rules of the
    /// cadence, what the copies said, the newest step, and the whole state of its interpolation,
    /// its steps queued included, so that the image after the change shows what the old box
    /// would have shown. No allocation: the larger box holds at least what the old one held.
    fn carry_on_from(&mut self, before: &mut ImageState) {
        core::mem::swap(&mut self.cadence, &mut before.cadence);
        self.rules = before.rules;
        self.copies_read = before.copies_read;
        self.chosen_for = before.chosen_for;
        self.newest = before.newest;
        self.interpolation.carry_on_from(&mut before.interpolation);
        self.raise_due = before.raise_due;
        self.raised = before.raised;
        self.snap_distance_m = before.snap_distance_m;
    }

    /// Takes `slot` in the image that starts at `now`: its delays measured, its steps queued, its
    /// last step the newest, whether it follows the real time or not.
    fn take(&mut self, slot: &FrameSlot, now: Nanos) {
        self.cadence.take_slot(slot, now);
        self.interpolation.apply(slot);
        if let Some(step) = slot.step_index().last() {
            self.newest = Some((step.clock, step.real));
            self.raised = false;
        }
    }

    /// Takes `rules`, the case to be chosen again; a rule out of its range keeps those before.
    fn follow_rules(&mut self, rules: StageRules) {
        if self.cadence.meter_mut().set_rules(rules.delay).is_err() {
            return;
        }
        self.rules = rules;
        self.chosen_for = None;
        self.cadence
            .set_extrapolate_max_ticks(rules.extrapolate_max_ticks);
    }

    /// Samples the movers at the instant the image that starts at `now` shows, and gives that
    /// instant, placed by the cadence. An image past the newest step raises the delay at the next
    /// one, once per step taken: a pause, or a step long missing, never raises it without end.
    /// `None` before the first step.
    fn show(&mut self, now: Nanos) -> Option<DisplayInstant> {
        let (newest, real) = self.newest?;
        let starved = core::mem::take(&mut self.raise_due);
        let instant = self.cadence.instant(now, real, newest, starved);
        if instant.tau > newest.end && !self.raised {
            self.raised = true;
            self.raise_due = true;
        }
        self.interpolation
            .set_extrapolate_max_ticks(self.cadence.drawn_ahead_ticks());
        self.interpolation
            .sample(instant, self.cadence.mode(), &mut self.shown);
        Some(instant)
    }
}

/// What the box of the image is reserved for: the movers its interpolation follows, the records
/// of the steps it queues.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Reserve {
    movers: usize,
    records: usize,
}

impl Reserve {
    /// Whether a box of this reserve takes on, without an allocation, an interpolation whose
    /// columns hold `held_slots` places (the entities followed and the places left free).
    fn holds(self, held_slots: usize) -> bool {
        self.movers >= held_slots
    }
}

/// What the stage is made for, read by the module of the game in the copies of the main track at
/// its service.
#[derive(Clone, Copy, Debug)]
pub struct TrialSizes {
    /// The rate of the steps of the main track.
    pub steps: Rate,
    /// The copy of `frame.output.*` of the world, its cadence and its version read together;
    /// `None` while the copies are being written (`Busy`): the service decides nothing then.
    pub output: Option<OutputCopy>,
    /// The movers the swarm holds at its rules: the interpolation is reserved for them.
    pub movers: usize,
    /// The steps published and not yet taken at most (`frame.pipeline.max_pending_ticks`, or its
    /// rule `auto`): what the queue of the interpolation holds after a catch-up, reserved for
    /// them.
    pub pending_steps: usize,
    /// The fingerprints the ring keeps: the images of `frame.history.span_ms` at
    /// `frame.history.image_rate_ceiling_hz`.
    pub prints: NonZeroUsize,
    /// The most records of the steps queued the interpolation reserves
    /// (`demo.output_records_most`).
    pub records_most: usize,
    /// The distance that cuts the interpolation (`frame.interpolation.snap_distance_m` of the
    /// main track).
    pub snap_distance_m: f64,
    /// How many times the swarm seen a larger box reserves (`demo.output_growth`).
    pub growth: usize,
    /// The share of the reserve, in hundredths, at which the root asks a larger box
    /// (`demo.output_ask_at_percent`).
    pub ask_at_percent: usize,
}

/// The copy of `frame.output.*` of a world, its cadence and its version read together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutputCopy {
    /// `frame.output.rate_hz`, its common value: none, no output.
    pub rate: Option<Rate>,
    /// The version of the copy; `None` when the world holds none.
    pub version: Option<u64>,
}

impl OutputCopy {
    /// The copy `world` holds, the declared default when it holds none.
    ///
    /// # Errors
    ///
    /// The copies are being written (`Busy`).
    pub fn of_world(world: &World) -> Result<Self, EcsError> {
        let version = world
            .settings_version(FrameOutputRateSettings::DECL)?
            .map(|version| version.0);
        let mut rate = FrameOutputRateSettings::default().rate_hz;
        world.with_settings(FrameOutputRateSettings::DECL, &mut |copy, _| {
            if let Some(read) = t3dd_reflect::value_as::<FrameOutputRateSettings>(copy) {
                rate = read.rate_hz;
            }
        })?;
        Ok(Self { rate, version })
    }
}

/// What the settings `demo.*` ask of the stage.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DemoSizes {
    /// `TrialSizes::movers`.
    pub movers: usize,
    /// `TrialSizes::records_most`.
    pub records_most: usize,
    /// `TrialSizes::growth`.
    pub growth: usize,
    /// `TrialSizes::ask_at_percent`.
    pub ask_at_percent: usize,
}

impl DemoSizes {
    /// The sizes the copy of `demo.*` of `world` asks, the declared defaults when it holds none.
    pub fn of_world(world: &World) -> Self {
        Self::of(&demo_copy(world))
    }

    /// The sizes `demo` asks.
    pub fn of(demo: &DemoSettings) -> Self {
        let movers = u64::from(demo.spawn_per_step) * u64::from(demo.lifespan_steps);
        Self {
            movers: usize::try_from(movers).unwrap_or(usize::MAX),
            records_most: usize::try_from(demo.output_records_most).unwrap_or(usize::MAX),
            growth: usize::try_from(demo.output_growth).unwrap_or(usize::MAX),
            ask_at_percent: usize::try_from(demo.output_ask_at_percent).unwrap_or(usize::MAX),
        }
    }
}

impl TrialSizes {
    /// The sizes the copies of `world` give, the declared defaults for a set it has no copy of.
    pub fn of_world(world: &World) -> Self {
        Self::of_world_with(world, &demo_copy(world))
    }

    /// The same, with the settings `demo` of the module of the game in place of those of the
    /// world: the values a change of `demo.*` brings at node S3, before node 1 of the next step
    /// writes them in the world.
    pub fn of_world_with(world: &World, demo: &DemoSettings) -> Self {
        let sim = world_copy::<FrameSimSettings>(world, FrameSimSettings::DECL);
        let history = world_copy::<FrameHistorySettings>(world, FrameHistorySettings::DECL);
        // Rounded up, as the history of the images counts them.
        let images = (u64::from(history.span_ms) * u64::from(history.image_rate_ceiling_hz))
            .div_ceil(MS_PER_SECOND);
        let asked = DemoSizes::of(demo);
        let pipeline = world_copy::<FramePipelineSettings>(world, FramePipelineSettings::DECL);
        let clock = TrackClockSettings {
            catchup_span_ms: sim.catchup_span_ms,
            max_ticks_per_job: sim.max_ticks_per_job,
            max_backlog_ticks: sim.max_backlog_ticks,
            backlog_lots: sim.backlog_lots,
            max_pending_ticks: pipeline.max_pending_ticks,
            ..FrameSettings::default().track_clock
        };
        let pending = clock.catchup_limits(sim.rate_hz).max_pending_ticks;
        let interpolation =
            world_copy::<FrameInterpolationSettings>(world, FrameInterpolationSettings::DECL);
        Self {
            steps: sim.rate_hz,
            output: OutputCopy::of_world(world).ok(),
            movers: asked.movers,
            pending_steps: usize::try_from(pending).unwrap_or(usize::MAX),
            prints: NonZeroUsize::new(usize::try_from(images).unwrap_or(usize::MAX))
                .unwrap_or(NonZeroUsize::MIN),
            records_most: asked.records_most,
            snap_distance_m: interpolation.snap_distance_m,
            growth: asked.growth,
            ask_at_percent: asked.ask_at_percent,
        }
    }

    /// The reserve of the box for a swarm of `seen` movers: twice the swarm, at least the movers
    /// whose steps pending fit `records_most`, never more than the rules of the game let live,
    /// one at least;
    /// the records of their steps pending, never more than `records_most`.
    fn reserve(&self, seen: usize) -> Reserve {
        let pending = self.pending_steps.max(1);
        let movers = (self.records_most / pending)
            .max(seen.saturating_mul(self.growth))
            .min(self.movers)
            .max(LEAST_MOVERS);
        Reserve {
            movers,
            records: movers.saturating_mul(pending).min(self.records_most),
        }
    }
}

/// The copy of the set `set` that `world` holds, read as `T`; the declared defaults when it holds
/// none, or while its copies are being written.
fn world_copy<T: SettingSetValue + Clone + Default>(
    world: &World,
    set: &'static SettingSetDecl,
) -> T {
    let mut read = None;
    let _busy = world.with_settings(set, &mut |copy, _| {
        read = t3dd_reflect::value_as::<T>(copy).cloned();
    });
    read.unwrap_or_default()
}

/// The copy of `demo.*` that `world` holds, as `world_copy` reads it.
pub fn demo_copy(world: &World) -> DemoSettings {
    world_copy::<DemoSettings>(world, DemoSettings::DECL)
}

/// The nanoseconds of one period of `rate`, at least one.
fn period_ns(rate: Rate) -> u64 {
    u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX).max(1)
}

/// Whether a step of `length_ns` nanoseconds lasts one period of `rate`: the exact period, or its
/// rounding below or above, as the instants of the steps fall on whole nanoseconds.
fn fits(length_ns: u64, rate: Rate) -> bool {
    let length = u128::from(length_ns) * u128::from(rate.num());
    let period = u128::from(NS_PER_SECOND) * u128::from(rate.den());
    length.abs_diff(period) < u128::from(rate.num())
}

/// When the images of the stage are due: at each period of its cadence, the first, and those
/// the system asks.
#[derive(Debug, Default)]
struct ImageClock {
    /// Its cadence, as its last image read it, taken when the image came back: the conductor
    /// sees it change only at a return it marks, never in the middle of an image.
    cadence: Option<Rate>,
    /// When its next image is due; `None` before the first at its cadence.
    next: Option<u64>,
    /// Whether its first image, which reads its copies, left.
    first_done: bool,
    /// Whether the system asked an image.
    asked: bool,
}

impl ImageClock {
    /// The image due at `now`, if one is.
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        let asked = core::mem::take(&mut self.asked);
        if let Some(rate) = self.cadence {
            let next = *self.next.get_or_insert(now.0);
            if now.0 < next {
                if !asked {
                    return None;
                }
                // An image the system asks before the period: the period stays as it was.
            } else {
                // One period on, never in the past: a late image skips the periods it missed.
                let period = period_ns(rate);
                let following = next.saturating_add(period);
                self.next = Some(if following <= now.0 {
                    now.0.saturating_add(period)
                } else {
                    following
                });
            }
        } else if !asked && self.first_done {
            // No cadence of its own: its first image, and those the system asks.
            return None;
        }
        self.first_done = true;
        Some(ImageRequest {
            redraw: asked,
            ..ImageRequest::at(now)
        })
    }

    /// When its next image is due.
    fn next_due(&self) -> Option<Nanos> {
        if !self.first_done {
            return Some(Nanos(0));
        }
        self.cadence?;
        self.next.map(Nanos)
    }
}

/// The output stage of trial: due at each period of its cadence.
struct TrialStage {
    shared: Arc<TrialShared>,
    /// When its images are due.
    clock: ImageClock,
}

impl OutputStage for TrialStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        self.clock.image_due(now)
    }

    fn next_due(&self) -> Option<Nanos> {
        self.clock.next_due()
    }

    fn rate(&self) -> Option<Rate> {
        self.clock.cadence
    }

    fn image_done(&mut self, _report: &ImageReport, copies: &PublishedCopies) {
        self.clock.cadence = self.shared.readout.cadence.load();
        // The root stored the cadence its image read: a new one is due from now, at its period.
        if FrameOutputRateSettings::rate_changed(copies).is_some() {
            self.clock.next = None;
        }
    }

    fn system_image_requested(&mut self) {
        self.clock.asked = true;
    }
}

/// Stores `rate` in `word`, or empties it.
fn store_rate(word: &AtomicRate, rate: Option<Rate>) {
    match rate {
        Some(rate) => word.store(rate),
        None => word.clear(),
    }
}

/// The set `set` of the copies of a stage, read as `T`; `None` when the stage has no copy of it.
fn stage_copy<'a, T: SettingSetValue>(
    copies: &'a PublishedCopies,
    set: &'static SettingSetDecl,
) -> Option<&'a T> {
    copies
        .get(set)
        .and_then(|copy| t3dd_reflect::value_as::<T>(copy))
}

/// The steps of the blend of the stage, at the rate `steps` of the track it shows.
fn blend_ticks(copies: &PublishedCopies, steps: Rate) -> u32 {
    stage_copy::<FrameInterpolationBlendSettings>(copies, FrameInterpolationBlendSettings::DECL)
        .map_or_else(
            || FrameInterpolationBlendSettings::default().ticks_at(steps),
            |blend| blend.ticks_at(steps),
        )
}

/// The inputs of the choice of the case for a stage at `cadence`, steps at `steps`, `rules`.
fn cadence_inputs(cadence: Rate, steps: Rate, rules: &StageRules) -> CadenceInputs {
    CadenceInputs {
        display: DisplayCadence {
            nominal_ns: period_ns(cadence),
            variable_range: None,
        },
        steps,
        may_follow_sim: false,
        mode: rules.mode,
        lock: rules.lock,
        tolerance_ppm: rules.tolerance_ppm,
    }
}

/// The root of the image: settings, cadence, interpolation.
struct RootNode {
    shared: Arc<TrialShared>,
    /// What asks the service of the module of the game.
    service: ServiceRequester,
}

impl RootNode {
    /// What the root does for `input`.
    fn root(&self, input: &mut ImageInput) {
        input.apply_settings();
        let Some(state) = self.shared.take_box() else {
            return;
        };
        let mut state = self.shared.take_larger(state);
        let now = input.request.at;
        let changed = self.read_copies(&mut state, &input.copies);
        self.store_reading(changed);
        let snap_bits = self.shared.snap_distance_m.load(Ordering::Acquire);
        if snap_bits != state.snap_distance_m.to_bits() {
            let snap = f64::from_bits(snap_bits);
            state.interpolation.set_snap_distance(snap);
            state.snap_distance_m = snap;
            self.shared
                .readout
                .snap_distance_m
                .store(snap_bits, Ordering::Release);
        }
        for slot in &input.taken {
            state.take(slot, now);
        }
        self.follow_swarm(&state);
        let steps = self.shared.steps.load();
        if let (Some((newest, _)), Some(steps)) = (state.newest, steps) {
            let length = newest.end.0.saturating_sub(newest.start.0);
            if !fits(length, steps) {
                self.ask_steps_again(length);
            }
        }
        if let (Some(cadence), Some(steps)) = (self.shared.readout.cadence.load(), steps)
            && state.chosen_for != Some((cadence, steps))
        {
            if state.chosen_for.is_none_or(|(_, before)| before != steps) {
                state.cadence.meter_mut().set_step(period_ns(steps));
            }
            let inputs = cadence_inputs(cadence, steps, &state.rules);
            let blend = blend_ticks(&input.copies, steps);
            // A case refused (`follow_sim` forced where the display does not allow it) keeps the
            // case before.
            if state.cadence.choose(&inputs, blend, now).is_ok() {
                state.chosen_for = Some((cadence, steps));
            }
        }
        state.show(now);
        self.shared.give_box(state);
    }

    /// Asks the module of the game to read the rate of the steps again, once per length of step
    /// that does not fit the rate held.
    fn ask_steps_again(&self, length_ns: u64) {
        if self
            .shared
            .asked_for_length
            .swap(length_ns, Ordering::AcqRel)
            != length_ns
        {
            self.service.request();
        }
    }

    /// The movers the interpolation follows, said to the service; a larger box asked once per
    /// reserve when they near it.
    fn follow_swarm(&self, state: &ImageState) {
        if self
            .shared
            .wants_room(state.interpolation.held_slots(), state.reserve.movers)
        {
            self.service.request();
        }
    }

    /// Stores what the image read of the cadence (`changed`), in one write of the word
    /// `reading`. The service of the module is asked when none is read (no output: it removes the
    /// stage), and after an image it asked (what the image read is said to it).
    fn store_reading(&self, changed: Option<Option<Rate>>) {
        if let Some(rate) = changed {
            store_rate(&self.shared.readout.cadence, rate);
        }
        let before = self
            .shared
            .reading
            .update(Ordering::AcqRel, Ordering::Acquire, |reading| {
                image_read(reading, changed)
            });
        if before & CONFIRM_ASKED != 0 || changed.is_some_and(|rate| rate.is_none()) {
            self.service.request();
        }
    }

    /// Reads the copies of the stage: whole at the first image, what changed at the others. A
    /// rule out of its range keeps the rules before. The cadence read, when it moved.
    fn read_copies(
        &self,
        state: &mut ImageState,
        copies: &PublishedCopies,
    ) -> Option<Option<Rate>> {
        let changed;
        let rules = if state.copies_read {
            changed = FrameOutputRateSettings::rate_changed(copies);
            state.rules.read_changed(copies)
        } else {
            state.copies_read = true;
            changed = Some(FrameOutputRateSettings::rate_in(copies));
            let interpolation =
                stage_copy::<FrameInterpolationSettings>(copies, FrameInterpolationSettings::DECL);
            let cadence = stage_copy::<FrameCadenceSettings>(copies, FrameCadenceSettings::DECL);
            Some(StageRules::of(
                &interpolation.cloned().unwrap_or_default(),
                &cadence.cloned().unwrap_or_default(),
            ))
        };
        if let Some(rules) = rules {
            state.follow_rules(rules);
        }
        changed
    }
}

impl ExclusiveTask for RootNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if let Some(input) = input.as_any_mut().downcast_mut::<ImageInput>() {
            self.root(input);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The node that takes the fingerprint of the transforms shown.
struct PrintNode {
    shared: Arc<TrialShared>,
}

/// The bytes of `shown` in its fingerprint, little-endian.
fn transform_bytes(shown: &InterpolatedTransform) -> [u8; PRINT_BYTES] {
    let mut bytes = [0_u8; PRINT_BYTES];
    let mut at = 0;
    let mut put = |part: &[u8]| {
        if let Some(place) = bytes.get_mut(at..at + part.len()) {
            place.copy_from_slice(part);
        }
        at += part.len();
    };
    put(&shown.instance.to_le_bytes());
    for axis in shown.position.to_array() {
        put(&axis.to_le_bytes());
    }
    for part in shown.rotation.to_array() {
        put(&part.to_le_bytes());
    }
    for axis in shown.scale.to_array() {
        put(&axis.to_le_bytes());
    }
    bytes
}

impl PrintNode {
    /// The fingerprint of the image `image`.
    fn print(&self, image: u64) {
        let Some(mut state) = self.shared.take_box() else {
            return;
        };
        let ImageState {
            shown, print_bytes, ..
        } = &mut *state;
        print_bytes.recycle();
        for transform in shown.iter() {
            print_bytes.push(transform_bytes(transform));
        }
        let mut hasher = ContentHasher::new();
        hasher.update(print_bytes.as_flattened());
        let print = ShownPrint {
            image,
            newest_step: state.newest.map(|(clock, _)| clock.tick.0),
            hash: hasher.finish(),
        };
        // A ring: full, the oldest leaves for the newest, counted.
        let readout = &self.shared.readout;
        if let Err(print) = readout.prints.push(print) {
            let _oldest = readout.prints.pop();
            readout.prints_lost.fetch_add(1, Ordering::AcqRel);
            if readout.prints.push(print).is_err() {
                readout.prints_lost.fetch_add(1, Ordering::AcqRel);
            }
        }
        readout.shown.fetch_add(1, Ordering::AcqRel);
        self.shared.give_box(state);
    }
}

impl ExclusiveTask for PrintNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if let Some(input) = input.as_any_mut().downcast_mut::<ImageInput>() {
            self.print(input.image.0);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// What a service of the module does with the stage of trial (spec 343, point 2: no cadence, no
/// output).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Presence {
    /// The stage stays, or is added: the service goes on.
    Follow,
    /// The stage leaves: `main` has no cadence.
    Withdraw,
    /// The stage read no cadence while the copy of the world holds one: one more image reads its
    /// copies again before it leaves.
    Confirm,
    /// No stage, and none to add.
    Away,
    /// The copies of the world are being written: nothing decided, the service asked again.
    Later,
}

/// What the service does: `held`, whether the stage is held; `read`, what its last image read
/// (`None` a cadence; `Some(confirmed)` none, read again by the image the module asked or not);
/// `copy`, the copy of `frame.output.*` of the world (`None` while it is being written);
/// `withdrawn_at`, the version at which the stage left for an empty value of its own.
fn presence(
    held: bool,
    read: Option<bool>,
    copy: Option<OutputCopy>,
    withdrawn_at: Option<Option<u64>>,
) -> Presence {
    let Some(OutputCopy { rate, version }) = copy else {
        return Presence::Later;
    };
    match (held, read) {
        (true, None) => Presence::Follow,
        (true, Some(confirmed)) if rate.is_none() || confirmed => Presence::Withdraw,
        (true, Some(_)) => Presence::Confirm,
        // Not again at the version it left at: its own empty value went with it.
        (false, _) if rate.is_none() || withdrawn_at == Some(version) => Presence::Away,
        (false, _) => Presence::Follow,
    }
}

/// The stage of trial as the module of the game keeps it: its lease, once deposited.
pub struct TrialOutput {
    /// The memory account of the stage.
    account: MemoryAccount,
    /// What asks the service of the module.
    service: ServiceRequester,
    /// The lease of the stage deposited, until it drops.
    lease: Option<StageLease>,
    /// What the stage shares, once made.
    shared: Option<Arc<TrialShared>>,
    /// The request the board gave back full, deposited again at the next service as it is.
    waiting: Option<StageRequest>,
    /// The code the stage was refused or failed with, said once.
    failed: Option<ErrorCode>,
    /// The version of the copy of `frame.output.*` when the stage left for a cadence of its own
    /// that was empty: not added again before that version moves.
    withdrawn_at: Option<Option<u64>>,
}

impl TrialOutput {
    /// The stage of trial, not made yet: its memory counted under `account`, the service of its
    /// module asked by `service`.
    pub fn new(account: MemoryAccount, service: ServiceRequester) -> Self {
        Self {
            account,
            service,
            lease: None,
            shared: None,
            waiting: None,
            failed: None,
            withdrawn_at: None,
        }
    }

    /// Deposits the stage once on `board`, made for `sizes`, then follows the rate of the steps,
    /// the distance that cuts the interpolation and the swarm it shows: at a service of the module
    /// of the game, off the image. Asks the service of the module again while the board is full,
    /// its compiler not lent yet, or its answer not come. Without a cadence there is no output: the
    /// stage is not added while the copy of the world holds none, and is removed once its image
    /// read none; added again at a later service whose copy holds one.
    pub fn serve(&mut self, board: &OutputBoard, sizes: &TrialSizes) {
        if self.deposit(board, sizes) {
            self.service.request();
        }
    }

    /// `serve` without the request: whether the module asks to be served again.
    fn deposit(&mut self, board: &OutputBoard, sizes: &TrialSizes) -> bool {
        if self.failed.is_some() {
            return false;
        }
        let read = self
            .shared
            .as_ref()
            .filter(|_| self.lease.is_some())
            .and_then(|shared| service_read(shared.reading.load(Ordering::Acquire)));
        match presence(self.lease.is_some(), read, sizes.output, self.withdrawn_at) {
            Presence::Withdraw => {
                // The lease dropped removes the stage.
                self.withdraw();
                self.withdrawn_at = sizes.output.map(|copy| copy.version);
                return false;
            }
            Presence::Later => return true,
            Presence::Confirm => {
                self.confirm(board);
                return false;
            }
            Presence::Away => {
                // A request not deposited yet forgotten.
                self.withdraw();
                return false;
            }
            Presence::Follow => self.withdrawn_at = None,
        }
        if let Some(shared) = &self.shared {
            shared.follow(sizes);
        }
        if let Some(lease) = self.lease.as_mut() {
            return match lease.state() {
                StageState::Waiting => true,
                StageState::Added { .. } => {
                    if let Some(shared) = &self.shared {
                        let account = self.account;
                        shared
                            .follow_reserve(sizes, |reserve| image_state(account, sizes, reserve));
                    }
                    false
                }
                StageState::Refused(code) => {
                    self.fail(code);
                    false
                }
            };
        }
        let request = match self.waiting.take() {
            Some(request) => request,
            None => match self.make(board, sizes) {
                Some(Ok(request)) => request,
                Some(Err(code)) => {
                    self.fail(code);
                    return false;
                }
                // The compiler not lent yet: asked again at the next service.
                None => return true,
            },
        };
        match board.add_stage(request) {
            Ok(lease) => {
                if let Some(shared) = &self.shared {
                    *LAST_SERVED.locked() = Some(Arc::clone(&shared.readout));
                }
                self.lease = Some(lease);
                true
            }
            // The board full: the same request deposited again at the next service.
            Err(request) => {
                self.waiting = Some(request);
                true
            }
        }
    }

    /// What asks the service of the module, for the look of the world at the cadence of the
    /// output.
    pub fn service(&self) -> ServiceRequester {
        self.service.clone()
    }

    /// Asks the stage one more image, once, so that its root reads its copies again.
    fn confirm(&mut self, board: &OutputBoard) {
        let (Some(shared), Some(lease)) = (&self.shared, self.lease.as_mut()) else {
            return;
        };
        if shared.reading.fetch_or(CONFIRM_ASKED, Ordering::AcqRel) & CONFIRM_ASKED != 0 {
            return;
        }
        if let StageState::Added { output, .. } = lease.state() {
            board.image_requests().request(output);
        }
    }

    /// Removes the stage, or forgets the request not deposited yet: what it shares goes with it.
    fn withdraw(&mut self) {
        self.lease = None;
        self.waiting = None;
        self.shared = None;
    }

    /// The request of the stage made for `sizes`, what it shares kept; none while the board lends
    /// no compiler.
    fn make(
        &mut self,
        board: &OutputBoard,
        sizes: &TrialSizes,
    ) -> Option<Result<StageRequest, ErrorCode>> {
        let compiler = board.graph_compiler()?;
        let reserve = sizes.reserve(0);
        let made = image_state(self.account, sizes, reserve).and_then(|state| {
            let shared = Arc::new(TrialShared::new(sizes, reserve));
            shared.follow(sizes);
            shared.give_box(Box::new(state));
            image_graph(compiler, &shared, &self.service).map(|graph| (shared, graph))
        });
        Some(made.map(|(shared, graph)| {
            let stage = TrialStage {
                shared: Arc::clone(&shared),
                clock: ImageClock::default(),
            };
            self.shared = Some(shared);
            StageRequest {
                name: MAIN_OUTPUT,
                stage: Box::new(stage),
                graph,
            }
        }))
    }

    /// The stage failed or was refused by `code`: said once, never asked again.
    fn fail(&mut self, code: ErrorCode) {
        self.failed = Some(code);
        t3dd_journal::journal!(
            warn,
            DEMO_CHANNEL,
            "the stage of trial was not added ({})",
            code.as_str()
        );
    }
}

/// The box of the image, reserved for `reserve` of the swarm of `sizes`: its first case chosen
/// for a display at the rate of the steps, chosen again at its first image with a cadence.
fn image_state(
    account: MemoryAccount,
    sizes: &TrialSizes,
    reserve: Reserve,
) -> Result<ImageState, ErrorCode> {
    let rules = StageRules::default();
    let first = cadence_inputs(sizes.steps, sizes.steps, &rules);
    let choice = choose_cadence(&first).map_err(|error| error.code)?;
    let mut cadence = OutputCadence::new(choice, rules.delay, period_ns(sizes.steps))
        .map_err(|error| error.code)?;
    cadence.set_extrapolate_max_ticks(rules.extrapolate_max_ticks);
    let mut interpolation = CpuInterpolation::with_records(
        TrackId::MAIN,
        account,
        (reserve.movers, sizes.pending_steps),
        reserve.records,
    );
    interpolation.set_snap_distance(sizes.snap_distance_m);
    Ok(ImageState {
        cadence,
        rules,
        copies_read: false,
        chosen_for: None,
        interpolation,
        shown: FrameBuffer::new(account, reserve.movers),
        print_bytes: FrameBuffer::new(account, reserve.movers),
        newest: None,
        raise_due: false,
        raised: false,
        snap_distance_m: sizes.snap_distance_m,
        reserve,
    })
}

/// The graph of the image of the stage, compiled and bound by `compiler`: the root, then the
/// fingerprint.
fn image_graph(
    compiler: GraphCompiler,
    shared: &Arc<TrialShared>,
    service: &ServiceRequester,
) -> Result<BoundGraph, ErrorCode> {
    let root = NodeSpec::new(
        ROOT_NODE,
        MODULE_NAME,
        NodeKind::Exclusive(Box::new(RootNode {
            shared: Arc::clone(shared),
            service: service.clone(),
        })),
    );
    let mut print = NodeSpec::new(
        PRINT_NODE,
        MODULE_NAME,
        NodeKind::Exclusive(Box::new(PrintNode {
            shared: Arc::clone(shared),
        })),
    );
    print.order.push(OrderConstraint::After(ROOT_RANK));
    let compiled = compiler
        .compile_graph(GraphSpec::new(GRAPH, vec![root, print]))
        .map_err(|error| error.code())?;
    compiled.bind(&mut ()).map_err(|error| error.error.code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::{SimInstant, TickIndex};
    use t3dd_frame::clock::{RateAnchor, SimSpeed};
    use t3dd_frame::interp::InterpolationMode;

    /// Fixed (test): a millisecond, in nanoseconds.
    const MS: u64 = 1_000_000;

    /// Fixed (test): the sizes of a stage whose rules let 15 360 movers live, 64 steps pending,
    /// the default bound of the records, growth and share that asks.
    fn sizes() -> TrialSizes {
        let demo = DemoSettings::default();
        TrialSizes {
            steps: Rate::whole(120),
            output: copy(Some(Rate::whole(120)), None),
            movers: 15_360,
            pending_steps: 64,
            prints: NonZeroUsize::MIN,
            records_most: 262_144,
            snap_distance_m: 0.0,
            growth: demo.output_growth as usize,
            ask_at_percent: demo.output_ask_at_percent as usize,
        }
    }

    /// Fixed (test): the code of a box the test does not make.
    const NO_BOX: ErrorCode = ErrorCode::declare("test.no_box");

    /// The box of `sizes` reserved for `reserve`.
    fn image_box(sizes: &TrialSizes, reserve: Reserve) -> Result<ImageState, String> {
        let account = t3dd_alloc::declare_account(ACCOUNT).map_err(|_| "an account")?;
        image_state(account, sizes, reserve).map_err(|code| code.as_str().to_owned())
    }

    #[test]
    fn the_reserve_follows_the_swarm_within_its_bounds() {
        let sizes = sizes();
        // No swarm seen: the movers whose steps pending fill the bound of the records.
        let first = sizes.reserve(0);
        assert_eq!(
            first,
            Reserve {
                movers: 4_096,
                records: 262_144
            }
        );
        // A swarm near it: twice the swarm, the records still bounded.
        let grown = sizes.reserve(3_500);
        assert_eq!(
            grown,
            Reserve {
                movers: 7_000,
                records: 262_144
            }
        );
        // Never more movers than the rules let live.
        assert_eq!(sizes.reserve(10_000).movers, 15_360);
        // The bounds of the rules at their most: the records stay bounded (no 3.8 GB reserve).
        let most = TrialSizes {
            movers: 1024 * 3600,
            ..sizes
        };
        assert!(most.reserve(1024 * 3600).records <= most.records_most);
    }

    #[test]
    fn a_larger_box_is_made_at_the_service_and_taken_by_the_root() -> Result<(), String> {
        let sizes = sizes();
        let reserve = sizes.reserve(0);
        let shared = TrialShared::new(&sizes, reserve);
        shared.give_box(Box::new(image_box(&sizes, reserve)?));
        let mut made = 0;
        // A swarm far from the reserve: no box made.
        shared.members_seen.store(1_000, Ordering::Release);
        shared.follow_reserve(&sizes, |reserve| {
            made += 1;
            image_box(&sizes, reserve).map_err(|_| NO_BOX)
        });
        assert_eq!(made, 0);
        // The swarm grew past the reserve (`demo.spawn_per_step` raised in play): a larger box,
        // made at the service, waits for the root.
        shared.members_seen.store(4_000, Ordering::Release);
        shared.follow_reserve(&sizes, |reserve| {
            made += 1;
            image_box(&sizes, reserve).map_err(|_| NO_BOX)
        });
        assert_eq!(made, 1);
        assert_eq!(shared.reserved().movers, 8_000);
        // The root takes it at its next image, the old box handed back to the service.
        let state = shared.take_box().ok_or("the box")?;
        let state = shared.take_larger(state);
        assert_eq!(state.reserve.movers, 8_000);
        shared.give_box(state);
        assert!(!shared.retired_box.is_empty());
        // The next service drops the old box, and makes nothing more for the same swarm.
        shared.follow_reserve(&sizes, |_| Err(NO_BOX));
        assert!(shared.retired_box.is_empty());
        assert!(shared.next_box.is_empty());
        assert_eq!(shared.readout.boxes_missing(), 0);
        Ok(())
    }

    #[test]
    fn steps_without_an_anchor_still_move_the_image() -> Result<(), String> {
        let sizes = sizes();
        let mut state = image_box(&sizes, sizes.reserve(0))?;
        let steps = RateAnchor::at_birth(sizes.steps);
        let clock_of = |tick| SimClock::of_tick(steps, TickIndex(tick));
        let anchored = |tick, real| RealAnchor {
            tick: TickIndex(tick),
            sim: clock_of(tick).start,
            real,
            speed: SimSpeed::NORMAL,
        };
        // The image of a step starts as the step is due, later than its simulated instant.
        let at = |tick| Nanos(100 * MS + clock_of(tick).start.0);
        // The mode placed by the delay, where an image could go back at the return.
        let rules = StageRules {
            mode: InterpolationMode::Interpolate,
            ..state.rules
        };
        let inputs = cadence_inputs(sizes.steps, sizes.steps, &rules);
        let choice = state.cadence.choose(&inputs, 0, at(0));
        assert!(choice.is_ok_and(|choice| choice.mode == InterpolationMode::Interpolate));
        assert_eq!(state.show(at(0)), None, "no step taken");
        // Real time, then lockstep, then real time again, its anchor set anew at the return.
        let (left, back, end) = (20, 40, 60);
        let mut before = SimInstant(0);
        for tick in 0..end {
            let real = if tick < left {
                Some(anchored(0, at(0)))
            } else if tick < back {
                None
            } else {
                Some(anchored(back, at(back)))
            };
            let clock = clock_of(tick);
            let mut slot = FrameSlot::new(TrackId::MAIN, 1);
            slot.restart(TickIndex(tick));
            let mut slot = slot.anchored(real);
            slot.close_tick(clock).map_err(|_| "a full slot")?;
            state.take(&slot, at(tick));
            let shown = state.show(at(tick)).ok_or("an instant")?.tau;
            if real.is_none() {
                assert_eq!(shown, clock.end, "step {tick}: its end is shown");
            }
            assert!(shown >= before, "step {tick}: the image goes back");
            before = shown;
        }
        assert!(
            before > clock_of(back).end,
            "the image goes on after the return"
        );
        Ok(())
    }

    #[test]
    fn a_long_pause_neither_takes_the_image_back_nor_holds_it_long() -> Result<(), String> {
        let sizes = sizes();
        let steps = RateAnchor::at_birth(sizes.steps);
        let clock_of = |tick| SimClock::of_tick(steps, TickIndex(tick));
        // An image per step; steps, then two seconds without any, then steps again.
        let (left, pause) = (20, 240);
        let resumed = left + pause;
        let at = |image| Nanos(100 * MS + clock_of(image).start.0);
        let anchored = |tick, image| RealAnchor {
            tick: TickIndex(tick),
            sim: clock_of(tick).start,
            real: at(image),
            speed: SimSpeed::NORMAL,
        };
        let take = |state: &mut ImageState, tick, real, image| {
            let mut slot = FrameSlot::new(TrackId::MAIN, 1);
            slot.restart(TickIndex(tick));
            let mut slot = slot.anchored(real);
            slot.close_tick(clock_of(tick)).map_err(|_| "a full slot")?;
            state.take(&slot, at(image));
            Ok::<_, String>(())
        };
        // The first step after the pause follows the real time, or does not (`lockstep`).
        for first in [Some(anchored(left, resumed)), None] {
            let mut state = image_box(&sizes, sizes.reserve(0))?;
            // Two steps extrapolated, given as the copies of the settings give them.
            let ahead = 2;
            state.follow_rules(StageRules {
                mode: InterpolationMode::Extrapolate,
                extrapolate_max_ticks: ahead,
                ..state.rules
            });
            let inputs = cadence_inputs(sizes.steps, sizes.steps, &state.rules);
            let choice = state.cadence.choose(&inputs, 0, Nanos(0));
            assert!(choice.is_ok_and(|choice| choice.mode == InterpolationMode::Extrapolate));
            for tick in 0..left {
                take(&mut state, tick, Some(anchored(0, 0)), tick)?;
                state.show(at(tick)).ok_or("an instant")?;
            }
            for image in left..resumed {
                state.show(at(image)).ok_or("an instant")?;
            }
            // Where the image was extrapolated to, held until the steps reach it.
            let last = clock_of(left - 1);
            let step_ns = last.end.0 - last.start.0;
            let held = SimInstant(last.end.0 + u64::from(ahead) * step_ns);
            take(&mut state, left, first, resumed)?;
            let shown = state.show(at(resumed)).ok_or("an instant")?.tau;
            assert_eq!(shown, held, "the image goes back, or on");
            assert_eq!(state.cadence.mode(), InterpolationMode::Extrapolate);
            // The delay is still under a step: the image moves again a few steps after.
            let few = 6;
            for step in 1..=few {
                let (tick, image) = (left + step, resumed + step);
                take(&mut state, tick, Some(anchored(left, resumed)), image)?;
                let shown = state.show(at(image)).ok_or("an instant")?.tau;
                assert!(shown >= held, "step {tick}: the image goes back");
                assert!(step < few || shown > held, "the image stays held");
            }
        }
        Ok(())
    }

    #[test]
    fn a_box_is_taken_only_when_it_holds_what_the_root_holds() -> Result<(), String> {
        let sizes = sizes();
        let reserve = sizes.reserve(0);
        let shared = TrialShared::new(&sizes, reserve);
        shared.give_box(Box::new(image_box(&sizes, reserve)?));
        assert!(!reserve.holds(reserve.movers + 1));
        assert!(reserve.holds(reserve.movers));
        // A box that holds what the root holds is taken; the old one goes to the service.
        shared.members_seen.store(reserve.movers, Ordering::Release);
        shared.follow_reserve(&sizes, |reserve| {
            image_box(&sizes, reserve).map_err(|_| NO_BOX)
        });
        let state = shared.take_box().ok_or("the box")?;
        let state = shared.take_larger(state);
        assert!(state.reserve.movers > reserve.movers);
        Ok(())
    }

    #[test]
    fn a_bound_below_the_steps_pending_still_asks_a_larger_box() {
        // Fewer records than steps pending: no mover fits the bound.
        let sizes = TrialSizes {
            records_most: 8,
            ..sizes()
        };
        let reserve = sizes.reserve(0);
        let shared = TrialShared::new(&sizes, reserve);
        // The first mover asks the service, which makes a box for the swarm.
        assert!(shared.wants_room(1, reserve.movers));
        assert!(!shared.wants_room(1, reserve.movers), "asked once");
    }

    #[test]
    fn the_service_gives_the_snap_distance_and_a_new_rate_lets_the_root_ask_again() {
        let mut sizes = sizes();
        let shared = TrialShared::new(&sizes, sizes.reserve(0));
        shared.follow(&sizes);
        shared.asked_for_length.store(7, Ordering::Release);
        sizes.snap_distance_m = 2.5;
        shared.follow(&sizes);
        assert_eq!(
            f64::from_bits(shared.snap_distance_m.load(Ordering::Acquire)),
            2.5
        );
        // The same rate: the length asked stays asked.
        assert_eq!(shared.asked_for_length.load(Ordering::Acquire), 7);
        // Another rate: the root may ask again.
        sizes.steps = Rate::whole(60);
        shared.follow(&sizes);
        assert_eq!(shared.asked_for_length.load(Ordering::Acquire), 0);
    }

    #[test]
    fn an_image_the_system_asks_early_never_skips_the_next_regular_one() {
        let mut clock = ImageClock {
            cadence: Some(Rate::whole(100)),
            ..ImageClock::default()
        };
        assert!(clock.image_due(Nanos(0)).is_some(), "the first image");
        assert_eq!(clock.next_due(), Some(Nanos(10 * MS)));
        // The system asks an image before the next period: it leaves, the period stays.
        clock.asked = true;
        let asked = clock.image_due(Nanos(3 * MS));
        assert!(asked.is_some_and(|request| request.redraw));
        assert_eq!(clock.next_due(), Some(Nanos(10 * MS)));
        assert!(clock.image_due(Nanos(5 * MS)).is_none());
        assert!(
            clock.image_due(Nanos(10 * MS)).is_some(),
            "the regular image"
        );
        assert_eq!(clock.next_due(), Some(Nanos(20 * MS)));
    }

    /// The copy of `frame.output.*` of the world read: its cadence `rate`, its version `version`.
    fn copy(rate: Option<Rate>, version: Option<u64>) -> Option<OutputCopy> {
        Some(OutputCopy { rate, version })
    }

    #[test]
    fn an_empty_cadence_read_then_a_cadence_written_keeps_the_stage() {
        let cadence = Some(Rate::whole(60));
        // `null`, then a cadence at the next boundary, no service between: the image read the
        // empty value, the copy of the world holds the cadence again. The stage reads its copies
        // once more; it does not leave.
        assert_eq!(
            presence(true, Some(false), copy(cadence, Some(2)), None),
            Presence::Confirm
        );
        // Read again with the cadence: the stage stays.
        assert_eq!(
            presence(true, None, copy(cadence, Some(2)), None),
            Presence::Follow
        );
        // The service came between the two boundaries: the stage left, and comes back with the
        // cadence, its copy moved.
        assert_eq!(
            presence(true, Some(false), copy(None, Some(1)), None),
            Presence::Withdraw
        );
        assert_eq!(
            presence(false, None, copy(cadence, Some(2)), Some(Some(1))),
            Presence::Follow
        );
    }

    #[test]
    fn the_cadence_of_main_decides_and_its_own_empty_value_keeps_the_stage_out() {
        let common = Some(Rate::whole(60));
        // `main` at a cadence of its own, the common one empty: its image reads a cadence.
        assert_eq!(
            presence(true, None, copy(None, Some(3)), None),
            Presence::Follow
        );
        // `main` empty of its own, the common one at 60: confirmed, the stage leaves...
        assert_eq!(
            presence(true, Some(true), copy(common, Some(3)), None),
            Presence::Withdraw
        );
        // ...and is not added again while the copy of the world does not move.
        assert_eq!(
            presence(false, None, copy(common, Some(3)), Some(Some(3))),
            Presence::Away
        );
        // No stage and no cadence: none.
        assert_eq!(
            presence(false, None, copy(None, Some(4)), None),
            Presence::Away
        );
    }

    #[test]
    fn the_reading_of_the_stage_is_one_word_written_and_read_at_once() {
        let none = Some(None);
        let cadence = Some(Some(Rate::whole(60)));
        // An image reads an empty cadence: read empty, not confirmed.
        let read = image_read(0, none);
        assert_eq!(service_read(read), Some(false));
        // The module asks one more image; it reads nothing new: confirmed empty.
        let asked = read | CONFIRM_ASKED;
        let confirmed = image_read(asked, None);
        assert_eq!(service_read(confirmed), Some(true));
        assert_eq!(confirmed & CONFIRM_ASKED, 0, "the request is taken");
        // The image asked reads a cadence: never empty, never confirmed.
        let back = image_read(asked, cadence);
        assert_eq!(service_read(back), None);
        // A cadence read after a confirmation clears it in the same write.
        assert_eq!(service_read(image_read(confirmed, cadence)), None);
        // An image not asked keeps what was read.
        assert_eq!(service_read(image_read(confirmed, None)), Some(true));
        assert_eq!(service_read(image_read(read, None)), Some(false));
    }

    #[test]
    fn copies_being_written_decide_nothing_and_ask_again() {
        // The copy of the world not read (`Busy`): the stage neither leaves nor comes.
        assert_eq!(presence(true, Some(false), None, None), Presence::Later);
        assert_eq!(presence(false, None, None, None), Presence::Later);
    }
}
