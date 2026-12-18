//! The output stage of trial of the example (design of the frame loop §3.13 and §12; spec 343,
//! point 2): what the preparation of an image does, on the processor and without a window. Served
//! by the module of the game (`world_demo`): its preparation asks for its service, its service
//! deposits the stage once on the board of the outputs and keeps its lease.
//!
//! The stage is `main`, the phase master by default. It draws at its cadence, the setting
//! `frame.output.rate_hz` of its scope, read in the copies of its scope by the root of its image;
//! empty, it has no due image of its own: only its first image, which reads its copies, and those
//! the system asks. The graph of its image has two exclusive nodes:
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
//! at its end: no lock and no allocation in an image once the box is made.
//!
//! The rate of the steps of the main track is a setting of the track, out of the copies of a
//! stage: the module of the game reads it in the copies of the world at its service. The root asks
//! that service again when the newest step it takes does not last a period of the rate it holds.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{
    AtomicRate, ErrorCode, HasErrorCode, MS_PER_SECOND, NS_PER_SECOND, Nanos, Rate, TrackId,
};
use t3dd_collections::{BoundedQueue, ContentHash, ContentHasher};
use t3dd_ecs::World;
use t3dd_frame::cadence::{CadenceInputs, OutputCadence, StageRules, choose_cadence};
use t3dd_frame::clock::{RealAnchor, SimClock};
use t3dd_frame::conductor::{
    FrameSettings, ImageInput, ImageReport, ImageRequest, MAIN_OUTPUT, OutputBoard, OutputStage,
    StageLease, StageRequest, StageState, TrackClockSettings,
};
use t3dd_frame::interp::{CpuInterpolation, InterpolatedTransform};
use t3dd_frame::pacing::DisplayCadence;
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

/// What the stage, its nodes, the module that serves it and a reader share.
#[derive(Debug)]
pub struct TrialShared {
    /// The cadence of the stage, as its last image read it; empty: no cadence of its own.
    cadence: AtomicRate,
    /// The rate of the steps of the main track, as the module of the game last read it.
    steps: AtomicRate,
    /// What asks the service of the module of the game.
    service: ServiceRequester,
    /// The length of the step the root asked the service for last; 0 before any.
    asked_for_length: AtomicU64,
    /// The fingerprints of the images, the oldest first.
    prints: BoundedQueue<ShownPrint>,
    /// The fingerprints that left the full ring for a newer one.
    prints_lost: AtomicU64,
    /// The images whose fingerprint was taken.
    shown: AtomicU64,
    /// The box of what the nodes change from one image to the next.
    image_box: BoundedQueue<Box<ImageState>>,
    /// The nodes that found no box: a fault, never an ordinary image.
    box_missing: AtomicU64,
}

impl TrialShared {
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

    /// Takes the box of the image, counting a node that found none.
    fn take_box(&self) -> Option<Box<ImageState>> {
        let taken = self.image_box.pop();
        if taken.is_none() {
            self.box_missing.fetch_add(1, Ordering::AcqRel);
        }
        taken
    }

    /// Gives the box back. The queue holds its one place: it never refuses, but for a fault.
    fn give_box(&self, state: Box<ImageState>) {
        if self.image_box.push(state).is_err() {
            self.box_missing.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Asks the module of the game to read the rate of the steps again, once per length of step
    /// that does not fit the rate held.
    fn ask_steps_again(&self, length_ns: u64) {
        if self.asked_for_length.swap(length_ns, Ordering::AcqRel) != length_ns {
            self.service.request();
        }
    }
}

/// The stage the module of the game of this process deposited last, once it did.
static LAST_SERVED: Mutex<Option<Arc<TrialShared>>> = Mutex::new(None);

/// What the stage the module of the game deposited last shares: its fingerprints, its cadence,
/// the images it showed. Read off the image, by whoever follows the output.
pub fn last_served() -> Option<Arc<TrialShared>> {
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
    /// The newest step taken, and the anchor of its lot.
    newest: Option<(SimClock, RealAnchor)>,
    /// The images starved, as counted after the image before.
    starved_before: u64,
}

/// What the stage is made for, read by the module of the game in the copies of the main track at
/// its service.
#[derive(Clone, Copy, Debug)]
pub struct TrialSizes {
    /// The rate of the steps of the main track.
    pub steps: Rate,
    /// The movers the swarm holds at its rules: the interpolation is reserved for them.
    pub movers: usize,
    /// The steps published and not yet taken at most (`frame.pipeline.max_pending_ticks`, or its
    /// rule `auto`): what the queue of the interpolation holds after a catch-up, reserved for
    /// them.
    pub pending_steps: usize,
    /// The fingerprints the ring keeps: the images of `frame.history.span_ms` at
    /// `frame.history.image_rate_ceiling_hz`.
    pub prints: NonZeroUsize,
}

impl TrialSizes {
    /// The sizes the copies of `world` give, the declared defaults for a set it has no copy of.
    pub fn of_world(world: &World) -> Self {
        let sim = world_copy::<FrameSimSettings>(world, FrameSimSettings::DECL);
        let history = world_copy::<FrameHistorySettings>(world, FrameHistorySettings::DECL);
        let demo = world_copy::<DemoSettings>(world, DemoSettings::DECL);
        // Rounded up, as the history of the images counts them.
        let images = (u64::from(history.span_ms) * u64::from(history.image_rate_ceiling_hz))
            .div_ceil(MS_PER_SECOND);
        let movers = u64::from(demo.spawn_per_step) * u64::from(demo.lifespan_steps);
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
        Self {
            steps: sim.rate_hz,
            movers: usize::try_from(movers).unwrap_or(usize::MAX),
            pending_steps: usize::try_from(pending).unwrap_or(usize::MAX),
            prints: NonZeroUsize::new(usize::try_from(images).unwrap_or(usize::MAX))
                .unwrap_or(NonZeroUsize::MIN),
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

/// The output stage of trial: due at each period of its cadence.
struct TrialStage {
    shared: Arc<TrialShared>,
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

impl OutputStage for TrialStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        let asked = core::mem::take(&mut self.asked);
        if let Some(rate) = self.cadence {
            let next = *self.next.get_or_insert(now.0);
            if now.0 < next && !asked {
                return None;
            }
            // One period on, never in the past: a late image skips the periods it missed.
            let period = period_ns(rate);
            let following = next.saturating_add(period);
            self.next = Some(if following <= now.0 {
                now.0.saturating_add(period)
            } else {
                following
            });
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

    fn next_due(&self) -> Option<Nanos> {
        if !self.first_done {
            return Some(Nanos(0));
        }
        self.cadence?;
        self.next.map(Nanos)
    }

    fn rate(&self) -> Option<Rate> {
        self.cadence
    }

    fn image_done(&mut self, _report: &ImageReport, copies: &PublishedCopies) {
        self.cadence = self.shared.cadence.load();
        // The root stored the cadence its image read: a new one is due from now, at its period.
        if FrameOutputRateSettings::rate_changed(copies).is_some() {
            self.next = None;
        }
    }

    fn system_image_requested(&mut self) {
        self.asked = true;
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
}

impl RootNode {
    /// What the root does for `input`.
    fn root(&self, input: &mut ImageInput) {
        input.apply_settings();
        let Some(mut state) = self.shared.take_box() else {
            return;
        };
        let now = input.request.at;
        self.read_copies(&mut state, &input.copies);
        for slot in &input.taken {
            state.cadence.take_slot(slot, now);
            state.interpolation.apply(slot);
            if let Some(step) = slot.step_index().last()
                && let Some(real) = step.real
            {
                state.newest = Some((step.clock, real));
            }
        }
        let steps = self.shared.steps.load();
        if let (Some((newest, _)), Some(steps)) = (state.newest, steps) {
            let length = newest.end.0.saturating_sub(newest.start.0);
            if !fits(length, steps) {
                self.shared.ask_steps_again(length);
            }
        }
        if let (Some(cadence), Some(steps)) = (self.shared.cadence.load(), steps)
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
        if let Some((newest, real)) = state.newest {
            let starved = state.interpolation.starved() > state.starved_before;
            let instant = state.cadence.instant(now, real, newest, starved);
            let mode = state.cadence.mode();
            state.starved_before = state.interpolation.starved();
            let ImageState {
                interpolation,
                shown,
                ..
            } = &mut *state;
            interpolation.sample(instant, mode, shown);
        }
        self.shared.give_box(state);
    }

    /// Reads the copies of the stage: whole at the first image, what changed at the others. A
    /// rule out of its range keeps the rules before.
    fn read_copies(&self, state: &mut ImageState, copies: &PublishedCopies) {
        let rules = if state.copies_read {
            if let Some(rate) = FrameOutputRateSettings::rate_changed(copies) {
                store_rate(&self.shared.cadence, rate);
            }
            state.rules.read_changed(copies)
        } else {
            state.copies_read = true;
            store_rate(
                &self.shared.cadence,
                FrameOutputRateSettings::rate_in(copies),
            );
            let interpolation =
                stage_copy::<FrameInterpolationSettings>(copies, FrameInterpolationSettings::DECL);
            let cadence = stage_copy::<FrameCadenceSettings>(copies, FrameCadenceSettings::DECL);
            Some(StageRules::of(
                &interpolation.cloned().unwrap_or_default(),
                &cadence.cloned().unwrap_or_default(),
            ))
        };
        if let Some(rules) = rules
            && state.cadence.meter_mut().set_rules(rules.delay).is_ok()
        {
            state.rules = rules;
            state.chosen_for = None;
            state
                .interpolation
                .set_extrapolate_max_ticks(rules.extrapolate_max_ticks);
        }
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
        if let Err(print) = self.shared.prints.push(print) {
            let _oldest = self.shared.prints.pop();
            self.shared.prints_lost.fetch_add(1, Ordering::AcqRel);
            if self.shared.prints.push(print).is_err() {
                self.shared.prints_lost.fetch_add(1, Ordering::AcqRel);
            }
        }
        self.shared.shown.fetch_add(1, Ordering::AcqRel);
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
    /// The code the stage was refused or failed with, said once.
    failed: Option<ErrorCode>,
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
            failed: None,
        }
    }

    /// Deposits the stage once on `board`, made for `sizes`, then follows the rate of the steps:
    /// at a service of the module of the game, off the image. Asks the service of the module
    /// again while the board is full, its compiler not lent yet, or its answer not come.
    pub fn serve(&mut self, board: &OutputBoard, sizes: &TrialSizes) {
        if self.deposit(board, sizes) {
            self.service.request();
        }
    }

    /// `serve` without the request: whether the module asks to be served again.
    fn deposit(&mut self, board: &OutputBoard, sizes: &TrialSizes) -> bool {
        if let Some(shared) = &self.shared {
            shared.steps.store(sizes.steps);
        }
        if self.failed.is_some() {
            return false;
        }
        if let Some(lease) = self.lease.as_mut() {
            return match lease.state() {
                StageState::Waiting => true,
                StageState::Added { .. } => false,
                StageState::Refused(code) => {
                    self.fail(code);
                    false
                }
            };
        }
        let Some(compiler) = board.graph_compiler() else {
            return true;
        };
        let made = image_state(self.account, sizes).and_then(|state| {
            let shared = Arc::new(TrialShared {
                cadence: AtomicRate::empty(),
                steps: AtomicRate::empty(),
                service: self.service.clone(),
                asked_for_length: AtomicU64::new(0),
                prints: BoundedQueue::new(sizes.prints),
                prints_lost: AtomicU64::new(0),
                shown: AtomicU64::new(0),
                image_box: BoundedQueue::new(ONE_BOX),
                box_missing: AtomicU64::new(0),
            });
            shared.steps.store(sizes.steps);
            shared.give_box(Box::new(state));
            image_graph(compiler, &shared).map(|graph| (shared, graph))
        });
        let (shared, graph) = match made {
            Ok(made) => made,
            Err(code) => {
                self.fail(code);
                return false;
            }
        };
        let stage = TrialStage {
            shared: Arc::clone(&shared),
            cadence: None,
            next: None,
            first_done: false,
            asked: false,
        };
        match board.add_stage(StageRequest {
            name: MAIN_OUTPUT,
            stage: Box::new(stage),
            graph,
        }) {
            Ok(lease) => {
                *LAST_SERVED.locked() = Some(Arc::clone(&shared));
                self.lease = Some(lease);
                self.shared = Some(shared);
                true
            }
            // The board full: asked again at the next service.
            Err(_) => true,
        }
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

/// The box of the image, reserved for `sizes`: its first case chosen for a display at the rate
/// of the steps, chosen again at its first image with a cadence.
fn image_state(account: MemoryAccount, sizes: &TrialSizes) -> Result<ImageState, ErrorCode> {
    let rules = StageRules::default();
    let first = cadence_inputs(sizes.steps, sizes.steps, &rules);
    let choice = choose_cadence(&first).map_err(|error| error.code)?;
    let cadence = OutputCadence::new(choice, rules.delay, period_ns(sizes.steps))
        .map_err(|error| error.code)?;
    Ok(ImageState {
        cadence,
        rules,
        copies_read: false,
        chosen_for: None,
        interpolation: CpuInterpolation::new(
            TrackId::MAIN,
            account,
            sizes.movers,
            sizes.pending_steps,
        ),
        shown: FrameBuffer::new(account, sizes.movers),
        print_bytes: FrameBuffer::new(account, sizes.movers),
        newest: None,
        starved_before: 0,
    })
}

/// The graph of the image of the stage, compiled and bound by `compiler`: the root, then the
/// fingerprint.
fn image_graph(
    compiler: GraphCompiler,
    shared: &Arc<TrialShared>,
) -> Result<BoundGraph, ErrorCode> {
    let root = NodeSpec::new(
        ROOT_NODE,
        MODULE_NAME,
        NodeKind::Exclusive(Box::new(RootNode {
            shared: Arc::clone(shared),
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
