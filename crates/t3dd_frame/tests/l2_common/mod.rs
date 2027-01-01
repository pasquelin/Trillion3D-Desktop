//! What the tests of the conductor share: the bound of time, machines given rather than read,
//! a scheduler and a conductor on the test's thread, worlds, the graphs of test tracks and
//! stages made of one exclusive node each, a test stage at a cadence of its own, and the
//! settings of the tests. Each test program of the conductor takes the part it needs.

pub mod facts;
pub mod journal;
pub mod scenarios;
pub mod settings;
pub mod source;
pub mod trim;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, RwLock};
use std::thread::ThreadId;
use std::time::Instant;
use t3dd_base::test_support::{TEST_MODULE, TEST_WAIT_LIMIT, held_while};
use t3dd_tasks::test_support::exclusive_node;

use t3dd_base::sync::{MutexThroughPoison, RwLockThroughPoison};
use t3dd_base::{NameKey, NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_collections::intern;
use t3dd_command::{Registry, ServiceWaker};
use t3dd_ecs::{EcsRules, TypeRegistry, World};
use t3dd_frame::clock::{StepMode, TrackClock};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorStop, ConductorWaiter, CycleReport, FrameConductor, FrameSettings,
    ImageInput, ImageReport, ImageRequest, LotChoice, LotKind, NoServices, OutputId, OutputRedraw,
    OutputStage, ParkWaiter, ServiceBundle, ServiceDemand, ServiceSource, StageLease, StageRequest,
    TrackGraphs, TrackHook, TrackLot, WakeHandle,
};
use t3dd_frame::service::ServiceGraph;
use t3dd_frame::track::{SimTrack, TrackRole, TrackSpec, TrackState};
use t3dd_settings::PublishedCopies;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, GraphSlot, GraphSpec, RunInput,
    Scheduler, SchedulerConfig, TaskContext, TaskFault,
};

/// How often `wait_for` looks at its state: it sleeps between two looks, so that it leaves
/// the cores to the workers of the tests that run in real time.
const LOOK: Duration = Duration::from_micros(200);

/// Waits until `done`, failing with `what` past `TEST_WAIT_LIMIT`: a test waits for a state,
/// never for a fixed time.
pub fn wait_for(what: &str, done: impl FnMut() -> bool) {
    wait_by(Instant::now() + TEST_WAIT_LIMIT, what, done);
}

/// Waits until `done`, failing with `what` past `deadline`: the waits that follow one another
/// inside one other wait share one deadline, shorter than that wait, rather than a bound each
/// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
pub fn wait_by(deadline: Instant, what: &str, mut done: impl FnMut() -> bool) {
    assert!(
        t3dd_base::test_support::until_within(
            deadline.saturating_duration_since(Instant::now()),
            LOOK,
            &mut done
        ),
        "never came: {what}"
    );
}

/// Lets the loop of a test go when the steps of `Rig::run_until` fall, done or not: the one guard
/// of the holds a test raises inside those steps, where a `Lift` (`t3dd_base::test_support`),
/// which borrows its flag, cannot follow. Moved into the steps, it falls with them as the watch
/// of the loop ends, and runs `lower`, which lowers those holds: a loop held by a step that never
/// came is let go, drains, and the test fails with its own message, at its own bound. The stop of
/// the loop when a check of a step fails is asked by the watch of `run_until` alone, its own
/// guard: the loop drains and the test fails at once, with the message of that check (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
pub struct LetGo {
    lower: Option<Box<dyn FnOnce() + Send>>,
    /// The stop of the loop, for the watch of `run_until` only.
    stop: Option<ConductorStop>,
}

impl LetGo {
    /// The guard of the steps of a loop that runs `lower` as it falls.
    pub fn new(lower: impl FnOnce() + Send + 'static) -> Self {
        Self {
            lower: Some(Box::new(lower)),
            stop: None,
        }
    }
}

impl Drop for LetGo {
    fn drop(&mut self) {
        if let Some(lower) = self.lower.take() {
            lower();
        }
        // Asked only on a failed check: otherwise `run_until` asked it, and a stop asked once
        // the loop ended would be kept for a later run.
        if let Some(stop) = &self.stop
            && std::thread::panicking()
        {
            stop.request();
        }
    }
}

/// Nanoseconds in a millisecond.
pub const MS: u64 = 1_000_000;

/// The period of a step at 120 per second, the default rate: what the tests move their
/// synthetic time by.
pub const STEP_120: u64 = 8_333_334;

/// The steps `Rig::fill_ring` plays at most before it says the ring never filled: far more
/// than a ring holds slots.
const RING_FILL_STEPS: u64 = 64;

/// The period of an image at 60 per second, in nanoseconds, rounded up: what the tests of a
/// host move its time by.
pub const IMAGE_60: u64 = 16_666_667;

/// Held to read by every test, to write by a test of real time: such a test runs with no
/// other of the program beside it, for their load on the cores not to make its lots late.
static REAL_TIME: RwLock<()> = RwLock::new(());

/// Runs `body` on a thread of its own, and fails if it does not end within the bound of a test
/// (`t3dd_base::test_support::TEST_RUN_LIMIT`).
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    within_as(false, body)
}

/// The same for a test that runs alone among the tests of the program: a test of real time, or
/// one that counts lines of the journal that other tests also write.
pub fn within_alone<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    within_as(true, body)
}

/// Runs `body` on a thread of its own, alone or beside the others, within the bound of a test
/// (`t3dd_base::test_support::TEST_RUN_LIMIT`).
fn within_as<T: Send + 'static>(alone: bool, body: impl FnOnce() -> T + Send + 'static) -> T {
    t3dd_base::test_support::within_limit(move || {
        if alone {
            let _alone = REAL_TIME.write_locked();
            body()
        } else {
            let _beside = REAL_TIME.read_locked();
            body()
        }
    })
}

/// A window of `count` wakes for the precision of a wait: never none.
pub fn wakes(count: usize) -> core::num::NonZeroUsize {
    match core::num::NonZeroUsize::new(count) {
        Some(window) => window,
        None => panic!("a window of no wake"),
    }
}

/// The settings of a scheduler of `frame` workers of frame and one of service, the probe off
/// unless `probe_ms` is given, small stacks.
pub fn config(frame: u32, probe_ms: Option<u64>) -> SchedulerConfig {
    let mut config = SchedulerConfig::for_tests(frame, 1);
    config.throttle.probe = probe_ms.is_some();
    if let Some(interval) = probe_ms {
        config.throttle.interval = NanoDuration(interval * MS);
    }
    config
}

/// A scheduler of one frame worker on a machine of two cores.
pub fn one_worker() -> Scheduler {
    match Scheduler::start(
        &config(1, None),
        &t3dd_topology::test_support::one_level_machine(2),
    ) {
        Ok(scheduler) => scheduler,
        Err(error) => panic!("{error}"),
    }
}

/// An empty world.
pub fn world() -> World {
    world_of(&TypeRegistry::new(), &facts::test_rules())
}

/// A world of the types `types`, made under `rules`.
pub fn world_of(types: &TypeRegistry, rules: &EcsRules) -> World {
    let types = match types.freeze() {
        Ok(types) => types,
        Err(error) => panic!("the types freeze: {error}"),
    };
    match World::new(&types, rules) {
        Ok(world) => world,
        Err(error) => panic!("a world: {error}"),
    }
}

/// A graph of one exclusive node running `run`, compiled and bound without storage.
pub fn graph_of(
    scheduler: &Scheduler,
    name: &'static str,
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync
    + 'static,
) -> BoundGraph {
    t3dd_tasks::test_support::bound(
        scheduler,
        GraphSpec::new(name, vec![exclusive_node(name, TEST_MODULE, run)]),
    )
}

/// The lot of a track, in an input.
pub fn lot(input: &mut dyn RunInput) -> &mut TrackLot {
    match input.as_any_mut().downcast_mut::<TrackLot>() {
        Some(lot) => lot,
        None => panic!("the input of a track's lot"),
    }
}

/// The time of the first step `lot` plays, as node 1 gives it to the world it opens a step on.
pub fn first_step_time(lot: &TrackLot) -> t3dd_ecs::StepTime {
    t3dd_ecs::StepTime {
        tick: lot.plan.first,
        anchor: lot.plan.anchor,
        variable_step: lot.plan.variable_ns.is_some(),
    }
}

/// The image of a stage, in an input.
pub fn image(input: &mut dyn RunInput) -> &mut ImageInput {
    match input.as_any_mut().downcast_mut::<ImageInput>() {
        Some(image) => image,
        None => panic!("the input of an image"),
    }
}

/// A lot of steps, as the test nodes saw it.
#[derive(Clone, Copy, Debug)]
pub struct LotSeen {
    /// Its track.
    pub track: TrackId,
    /// Its first step.
    pub first: u64,
    /// Its steps.
    pub ticks: u32,
    /// When its first step began.
    pub start: Instant,
    /// When its last step ended.
    pub end: Instant,
    /// The thread it ran on.
    pub thread: ThreadId,
}

/// What the step nodes of the test tracks do and record.
#[derive(Default)]
pub struct Probe {
    /// Every step played, with its track.
    pub ticks: Mutex<Vec<(TrackId, u64)>>,
    /// Every lot of steps of at least one step.
    pub lots: Mutex<Vec<LotSeen>>,
    /// Every buffer of settings applied: track, version, step.
    pub applied: Mutex<Vec<(TrackId, u64, u64)>>,
    /// Every lot of no step: track, step.
    pub empty_lots: Mutex<Vec<(TrackId, u64)>>,
    /// The version of each step played, in order (`TaskContext::version`).
    pub versions: Mutex<Vec<u64>>,
    /// The steps played, by track (the tracks of a test are fewer than its places).
    pub counts: [AtomicU64; 16],
    /// While set, a step waits before it ends.
    pub hold: AtomicBool,
    /// Nanoseconds each step turns for.
    pub spin_ns: AtomicU64,
    /// When set, each lot ends with the track asleep, as a closing node that found nothing written.
    pub sleep_after: AtomicBool,
}

impl Probe {
    /// The count of the steps played by `track`: one read, no lock.
    pub fn count_of(&self, track: TrackId) -> usize {
        self.counts
            .get(usize::from(track.to_raw()))
            .map_or(0, |count| {
                usize::try_from(count.load(Ordering::Acquire)).unwrap_or(usize::MAX)
            })
    }

    /// The steps played by `track`.
    pub fn steps_of(&self, track: TrackId) -> Vec<u64> {
        self.ticks
            .locked()
            .iter()
            .filter(|(of, _)| *of == track)
            .map(|(_, tick)| *tick)
            .collect()
    }
}

/// Moves the mailbox of a lot into its list of returns, as node 1 would apply it: the
/// buffers applied, recorded.
fn take_settings(probe: &Probe, lot: &mut TrackLot, first: u64) {
    while lot.returns.free() > 0 {
        let Some((delta, at)) = lot.mailbox.pop() else {
            break;
        };
        probe
            .applied
            .locked()
            .push((lot.track(), delta.version(), at.0.max(first)));
        if let Err(delta) = lot.returns.push(delta) {
            let _ = lot.mailbox.push(delta, at);
            break;
        }
    }
}

/// The graph of the steps of a test track: one exclusive node that plays each step of its
/// lot (it closes the step in the slot, records it), re-arms for the next, and takes the
/// mailbox at the first; a lot of no step takes the mailbox and ends before opening a step.
pub fn step_graph(scheduler: &Scheduler, probe: &Arc<Probe>) -> BoundGraph {
    let probe = Arc::clone(probe);
    graph_of(scheduler, "test.step", move |ctx, input| {
        let lot = lot(input);
        let first = lot.plan.first.0;
        let ticks = lot.plan.ticks;
        if ticks == 0 {
            take_settings(&probe, lot, first);
            probe.empty_lots.locked().push((lot.track(), first));
            return Ok(ExclusiveOutcome::EndRun);
        }
        let Some(slot) = lot.slot.as_ref() else {
            panic!("a lot of steps carries a slot");
        };
        let done = t3dd_base::saturated_u32_of(slot.end().0.saturating_sub(first));
        let start = Instant::now();
        if done == 0 {
            take_settings(&probe, lot, first);
        }
        let spin = probe.spin_ns.load(Ordering::Acquire);
        while start.elapsed() < Duration::from_nanos(spin) {
            core::hint::spin_loop();
        }
        held_while(&probe.hold);
        let track = lot.track();
        if let Some(slot) = lot.slot.as_mut()
            && slot
                .close_tick(t3dd_frame::clock::SimClock::default())
                .is_err()
        {
            panic!("a slot holds every step of its lot");
        }
        probe.ticks.locked().push((track, first + u64::from(done)));
        probe.versions.locked().push(ctx.version());
        let Some(count) = probe.counts.get(usize::from(track.to_raw())) else {
            panic!("a probe counts 16 tracks at most: {track:?}");
        };
        count.fetch_add(1, Ordering::AcqRel);
        if done == 0 {
            probe.lots.locked().push(LotSeen {
                track,
                first,
                ticks,
                start,
                end: start,
                thread: std::thread::current().id(),
            });
        }
        if done + 1 < ticks {
            return Ok(ExclusiveOutcome::RepeatStep);
        }
        if let Some(seen) = probe
            .lots
            .locked()
            .iter_mut()
            .rev()
            .find(|seen| seen.track == track)
        {
            seen.end = Instant::now();
        }
        if probe.sleep_after.load(Ordering::Acquire) {
            lot.sleep = t3dd_frame::conductor::SleepRequest::Indefinitely;
        }
        Ok(ExclusiveOutcome::Finish)
    })
}

/// What the main track's service lot of a test does, lot after lot: node S1 gives back the
/// buffers the tracks and stages applied; then, as node S2 would, the next write of the script
/// makes a version, whose buffers go to the route, dated at the first step not planned of
/// their track; node S6 writes the deadline of the script, if any.
pub struct ServiceScript {
    /// The registry of the tests.
    pub settings: Mutex<settings::TrialSettings>,
    /// The writes to make, one per lot: setting with its address, value.
    pub writes: Mutex<std::collections::VecDeque<(&'static str, u64)>>,
    /// The deadlines to give back, one per lot; none left: no deadline.
    pub dues: Mutex<std::collections::VecDeque<Option<Nanos>>>,
    /// When each lot ran, on the engine's clock.
    pub lots: Mutex<Vec<Nanos>>,
    /// The buffers given back to the service.
    pub given_back: AtomicU64,
    /// The versions made.
    pub versions: Mutex<Vec<u64>>,
    /// The buffers the route refused, given back at once.
    pub route_refused: AtomicU64,
    /// The buffers a lot found left on the route, given back.
    pub route_leftovers: AtomicU64,
    /// While set, a lot of service waits before it ends.
    pub hold: AtomicBool,
    /// While set, each lot of service asks for the next one (`wants_service`).
    pub ask_again: AtomicBool,
    /// The engine's clock.
    pub clock: t3dd_base::MonotonicClock,
}

impl ServiceScript {
    /// A script with nothing to write, on `clock`.
    pub fn new(clock: t3dd_base::MonotonicClock) -> Self {
        Self {
            settings: Mutex::new(settings::TrialSettings::new()),
            writes: Mutex::new(std::collections::VecDeque::new()),
            dues: Mutex::new(std::collections::VecDeque::new()),
            lots: Mutex::new(Vec::new()),
            given_back: AtomicU64::new(0),
            versions: Mutex::new(Vec::new()),
            route_refused: AtomicU64::new(0),
            route_leftovers: AtomicU64::new(0),
            hold: AtomicBool::new(false),
            ask_again: AtomicBool::new(false),
            clock,
        }
    }

    /// Queues a write for a later lot.
    pub fn write(&self, name: &'static str, value: u64) {
        self.writes.locked().push_back((name, value));
    }
}

/// The graph of service of the main track, playing `script`.
pub fn main_service(scheduler: &Scheduler, script: &Arc<ServiceScript>) -> BoundGraph {
    let script = Arc::clone(script);
    graph_of(scheduler, "test.main_service", move |_, input| {
        held_while(&script.hold);
        let lot = lot(input);
        script.lots.locked().push(script.clock.now());
        let mut settings = script.settings.locked();
        // S1: the buffers applied go back to the service.
        while let Some(delta) = lot.returns.pop() {
            settings.give_back(delta);
            script.given_back.fetch_add(1, Ordering::AcqRel);
        }
        let Some(load) = lot.service.main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Finish);
        };
        for list in &mut load.returned {
            while let Some(delta) = list.pop() {
                settings.give_back(delta);
                script.given_back.fetch_add(1, Ordering::AcqRel);
            }
        }
        // What the route kept from a lot before (a target gone) goes back too.
        for entry in load.route.drain() {
            settings.give_back(entry.delta);
            script.route_leftovers.fetch_add(1, Ordering::AcqRel);
        }
        // S2: one write, one version, its buffers on the route.
        let write = script.writes.locked().pop_front();
        if let Some((name, value)) = write
            && let Ok(mut version) = settings.write(name, value)
        {
            script.versions.locked().push(version.number());
            for delta in version.drain() {
                let target = delta.target();
                let at = match target {
                    t3dd_settings::PublishTarget::Track(track) => load
                        .first_unplanned
                        .get(usize::from(track.to_raw()))
                        .copied()
                        .unwrap_or(TickIndex(0)),
                    _ => TickIndex(0),
                };
                if let Some(back) = load.route.push(target, delta, at) {
                    settings.give_back(back.delta);
                    script.route_refused.fetch_add(1, Ordering::AcqRel);
                }
            }
            settings.give_back_version(version);
        }
        // S6: the deadline of the service.
        load.due = t3dd_frame::conductor::ServiceDue(script.dues.locked().pop_front().flatten());
        // As a node that accepted global commands would: the next lot is a lot of service.
        if script.ask_again.load(Ordering::Acquire) {
            lot.wants_service = true;
        }
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A graph of service that does nothing.
pub fn idle_service(scheduler: &Scheduler) -> BoundGraph {
    graph_of(scheduler, "test.service", |_, _| {
        Ok(ExclusiveOutcome::Finish)
    })
}

/// `graph`, a graph of service of the tests, standing for the main graph of service: any track
/// of the tests may be main.
pub fn main_graph(graph: BoundGraph) -> ServiceGraph {
    ServiceGraph {
        graph,
        main: true,
        trim: None,
    }
}

/// What an image of a test stage saw.
#[derive(Clone, Debug)]
pub struct ImageSeen {
    /// The image.
    pub image: u64,
    /// The first step and the steps of each slot it took, in the order it took them.
    pub spans: Vec<(u64, u32)>,
    /// The buffers of settings it applied first.
    pub applied: u32,
    /// The value of `trial.output.rate` in its copies, after it applied them, when they hold
    /// its set.
    pub rate_setting: Option<t3dd_settings::SettingValue>,
}

impl ImageSeen {
    /// The steps of the slots it took.
    pub fn ticks(&self) -> u32 {
        self.spans.iter().map(|(_, ticks)| *ticks).sum()
    }
}

/// What the images of a test stage record, and what they report.
#[derive(Default)]
pub struct ImageProbe {
    /// The images, in their order.
    pub images: Mutex<Vec<ImageSeen>>,
    /// The time of the graphics card each image reports, when set.
    pub gpu_ns: AtomicU64,
    /// While set, an image waits before it ends.
    pub hold: AtomicBool,
    /// Nanoseconds each image turns for.
    pub spin_ns: AtomicU64,
    /// While set, an image fails.
    pub fail: AtomicBool,
    /// The images ended, held or not.
    pub done: AtomicU64,
}

impl ImageProbe {
    /// The images made.
    pub fn images_count(&self) -> usize {
        self.images.locked().len()
    }

    /// The buffers of settings its images applied, all told.
    pub fn applied_count(&self) -> u32 {
        self.images.locked().iter().map(|image| image.applied).sum()
    }
}

/// The graph of the image of a test stage: its root node applies the stage's settings first,
/// then reads what it took.
pub fn image_graph(scheduler: &Scheduler, probe: &Arc<ImageProbe>) -> BoundGraph {
    let probe = Arc::clone(probe);
    graph_of(scheduler, "test.image", move |_, input| {
        let image = image(input);
        let applied = image.apply_settings();
        let spans = image
            .taken
            .iter()
            .map(|slot| (slot.first().0, slot.ticks()))
            .collect();
        let rate_setting = settings::value_of(&image.copies, settings::TrialOutput::RATE);
        probe.images.locked().push(ImageSeen {
            image: image.image.0,
            spans,
            applied,
            rate_setting,
        });
        let gpu = probe.gpu_ns.load(Ordering::Acquire);
        if gpu > 0 {
            image.gpu_ns = Some(gpu);
        }
        let started = Instant::now();
        let spin = Duration::from_nanos(probe.spin_ns.load(Ordering::Acquire));
        while started.elapsed() < spin {
            core::hint::spin_loop();
        }
        held_while(&probe.hold);
        probe.done.fetch_add(1, Ordering::AcqRel);
        if probe.fail.load(Ordering::Acquire) {
            return Err(TaskFault {
                code: t3dd_frame::track::codes::UNKNOWN_TRACK,
            });
        }
        Ok(ExclusiveOutcome::Finish)
    })
}

/// What a test stage divides the time of an image by to say its work.
pub const WORK_SHARE: u64 = 2;

/// A stage of the tests: an image every period of its rate, on the time it is given, unless
/// stalled; it reads its cadence in its copies when a version sets it.
pub struct TestStage {
    /// The graph of its image, bound, until the rig gives it to the conductor with the stage
    /// (`Rig::add_stage`), which installs it.
    graph: Option<BoundGraph>,
    next: u64,
    rate: Rate,
    /// While set, the stage asks for no image.
    pub stalled: Arc<AtomicBool>,
    /// Whether its images are drawn even without news.
    pub redraw: bool,
    /// Whether a late image is still asked for, one period after the other, rather than
    /// skipped: its images then count periods, whatever the load of the machine.
    pub catch_up: bool,
    /// Whether it must show every step (`OutputStage::every_step`).
    pub every_step: bool,
    /// Whether it says no cadence (`OutputStage::rate`): a master in lockstep, which follows
    /// the steps.
    pub rateless: bool,
    /// How it draws (`OutputStage::redraw`): the rule of transition by default.
    pub rule: OutputRedraw,
    /// The work it says of the last image it was told of.
    pub worked: Option<NanoDuration>,
}

impl TestStage {
    /// A stage at `hz` images per second, from `start`, its image graph in `graph`.
    pub fn new(graph: BoundGraph, hz: u32, start: Nanos) -> Self {
        Self {
            graph: Some(graph),
            next: start.0,
            rate: Rate::whole(hz),
            stalled: Arc::new(AtomicBool::new(false)),
            redraw: false,
            catch_up: false,
            every_step: false,
            rateless: false,
            rule: OutputRedraw::WhileAwake,
            worked: None,
        }
    }
}

impl OutputStage for TestStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.stalled.load(Ordering::Acquire) || now.0 < self.next {
            return None;
        }
        let period = u64::try_from(self.rate.instant_ns(1))
            .unwrap_or(u64::MAX)
            .max(1);
        self.next += period;
        while !self.catch_up && self.next <= now.0 {
            self.next += period;
        }
        Some(ImageRequest {
            redraw: self.redraw,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        (!self.stalled.load(Ordering::Acquire)).then_some(Nanos(self.next))
    }

    fn rate(&self) -> Option<Rate> {
        (!self.rateless).then_some(self.rate)
    }

    fn every_step(&self) -> bool {
        self.every_step
    }

    fn redraw(&self) -> OutputRedraw {
        self.rule
    }

    fn processor_work(&self) -> Option<NanoDuration> {
        self.worked
    }

    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies) {
        self.worked = Some(NanoDuration(
            report.returned.saturating_since(report.launched).0 / WORK_SHARE,
        ));
        if let Some(hz) = settings::value_of(copies, settings::TrialOutput::RATE)
            .as_ref()
            .and_then(settings::as_u32)
            && hz > 0
        {
            self.rate = Rate::whole(hz);
        }
    }
}

/// A scheduler of `config` started on the machine of the tests.
pub fn start_scheduler(config: &SchedulerConfig) -> Scheduler {
    match Scheduler::start(config, &t3dd_topology::test_support::one_level_machine(8)) {
        Ok(scheduler) => scheduler,
        Err(error) => panic!("the scheduler did not start: {error}"),
    }
}

/// What wakes the conductor when work comes for its service: its own handle.
struct ConductorWake(WakeHandle);

impl ServiceWaker for ConductorWake {
    fn wake(&self) {
        self.0.wake();
    }
}

/// A scheduler and a conductor on the test's thread.
pub struct Rig {
    /// The conductor.
    pub conductor: FrameConductor,
    /// The scheduler.
    pub scheduler: Scheduler,
    /// A facade with nothing to serve.
    pub services: NoServices,
}

impl Rig {
    /// A scheduler of `frame` workers of frame and a conductor of `settings`, which owns its
    /// loop, on the calling thread.
    pub fn new(frame: u32, settings: &FrameSettings) -> Self {
        Self::with(&config(frame, None), settings, ConductorDrive::Owned)
    }

    /// A scheduler of `config` and a conductor driven as `drive`.
    pub fn with(config: &SchedulerConfig, settings: &FrameSettings, drive: ConductorDrive) -> Self {
        let window = wakes(settings.wait_precision_window);
        Self::with_waiter(config, settings, drive, |scheduler| {
            Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), window))
        })
    }

    /// A scheduler of `config` and a conductor driven as `drive`, which sleeps by the waiter
    /// `waiter` makes on the calling thread.
    pub fn with_waiter(
        config: &SchedulerConfig,
        settings: &FrameSettings,
        drive: ConductorDrive,
        waiter: impl FnOnce(&Scheduler) -> Box<dyn ConductorWaiter>,
    ) -> Self {
        let scheduler = start_scheduler(config);
        let attached = match scheduler
            .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        {
            Ok(attached) => attached,
            Err(error) => panic!("the conductor was not attached: {error}"),
        };
        let waiter = waiter(&scheduler);
        let conductor = match FrameConductor::new(settings, waiter, attached, &scheduler, drive) {
            Ok(conductor) => conductor,
            Err(error) => panic!("the conductor did not start: {error}"),
        };
        Self {
            conductor,
            scheduler,
            services: NoServices,
        }
    }

    /// Adds a track `name` at `rate`, paused or not, with the graph of steps of `probe` and a
    /// graph of service `service`.
    pub fn add_track(
        &mut self,
        name: &str,
        rate: Rate,
        paused: bool,
        probe: &Arc<Probe>,
        service: BoundGraph,
    ) -> TrackId {
        self.add_track_with(
            spec(name, rate, StepMode::Fixed, paused),
            probe,
            service,
            Vec::new(),
        )
    }

    /// Adds the track `spec`, with the graph of steps of `probe`, a graph of service
    /// `service`, and the graphs `more`.
    pub fn add_track_with(
        &mut self,
        spec: TrackSpec,
        probe: &Arc<Probe>,
        service: BoundGraph,
        more: Vec<BoundGraph>,
    ) -> TrackId {
        let graphs = TrackGraphs {
            step: step_graph(&self.scheduler, probe),
            service: main_graph(service),
            more,
        };
        match self
            .conductor
            .add_track(&self.scheduler, spec, world(), graphs)
        {
            Ok(track) => track,
            Err(error) => panic!("the track was not added: {error}"),
        }
    }

    /// Installs in `registry` the wake of the conductor when work comes for its service, as the
    /// engine does: what a boundary or node 2 leaves asks for the next lot. Whether it was the
    /// first waker of `registry`.
    pub fn wake_for_calls_of(&self, registry: &Registry) -> bool {
        registry.set_service_waker(Box::new(ConductorWake(self.conductor.wake_handle())))
    }

    /// One cycle at `now`, and what it did.
    pub fn cycle(&mut self, now: Nanos) -> CycleReport {
        cycle_with(
            &mut self.conductor,
            &self.scheduler,
            &mut self.services,
            now,
        )
    }

    /// One cycle at `now`, then every lot back before the next: the order of a cycle decides.
    /// What the cycle did.
    pub fn cycle_then_back(&mut self, now: Nanos) -> CycleReport {
        let report = self.cycle(now);
        self.wait_lots_back("the lots back");
        report
    }

    /// Waits until every lot in flight came back, without a cycle: none is taken back yet.
    /// `what` names the wait in the message of a test that waits too long.
    pub fn wait_lots_back(&self, what: &str) {
        wait_for(what, || {
            self.conductor.lots_back() >= self.conductor.in_flight()
        });
    }

    /// One cycle at the instant the clock of the scheduler reads.
    pub fn cycle_now(&mut self) {
        let now = self.scheduler.clock().now();
        self.cycle(now);
    }

    /// Cycles at `now` until no lot is in flight: what `now` makes due is played, and taken
    /// back.
    pub fn settle(&mut self, now: Nanos) {
        self.settle_with(&mut NoServices, now);
    }

    /// Cycles at the instant of each step from `from`, `steps` of them, at 120 steps a second
    /// from `start`: each step due is played and taken back before the next.
    pub fn play_steps(&mut self, start: Nanos, from: u64, steps: u64) {
        for step in from..from + steps {
            self.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
    }

    /// Cycles at the instant of each step from `from`, `steps` of them, at 120 steps a second
    /// from `start`, asking for the service of `track` before each: each lot of service and
    /// each step due is played and taken back before the next.
    pub fn play_steps_asking_service(
        &mut self,
        track: TrackId,
        start: Nanos,
        from: u64,
        steps: u64,
    ) {
        for step in from..from + steps {
            self.ask_service(track);
            self.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
    }

    /// Cycles at `now` as `settle` does, `source` the facade of the lots of service. Without a worker of
    /// the frame, this thread plays their tasks between two cycles, as the loop does.
    pub fn settle_with(
        &mut self,
        source: &mut dyn t3dd_frame::conductor::ServiceSource,
        now: Nanos,
    ) {
        // A cycle at each look, the thread yielded between two (a pause of nothing).
        let back =
            t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                cycle_with(&mut self.conductor, &self.scheduler, source, now);
                let back = self.conductor.in_flight() == 0;
                if !back && self.scheduler.worker_counts().frame == 0 {
                    let played = self.conductor.help_service(&self.scheduler);
                    assert!(played.is_ok(), "{played:?}");
                }
                back
            });
        assert!(back, "the lots never came back");
    }

    /// Plays and takes back the steps of `track` at 120 a second from `start` until no slot of
    /// its ring is free, then `then` steps more: the instant of the last step played.
    pub fn fill_ring(&mut self, track: TrackId, start: Nanos, then: u64) -> Nanos {
        let mut now = start.0;
        while self
            .conductor
            .ring(track)
            .is_some_and(|ring| ring.free_slots() > 0)
        {
            now += STEP_120;
            self.settle(Nanos(now));
            assert!(
                now < start.0 + RING_FILL_STEPS * STEP_120,
                "the ring never filled"
            );
        }
        for _ in 0..then {
            now += STEP_120;
            self.settle(Nanos(now));
        }
        Nanos(now)
    }

    /// A test stage at `hz` images a second from `start`, its image graph made on the
    /// scheduler, not yet added: what its images record, and the stage, whose rules the test
    /// may still set.
    pub fn image_stage(&self, hz: u32, start: Nanos) -> (Arc<ImageProbe>, TestStage) {
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&self.scheduler, &images);
        (images, TestStage::new(graph, hz, start))
    }

    /// Adds under `name` a test stage at `hz` images a second from `start`, of the default
    /// rules: what its images record, and its place.
    pub fn add_image_stage(
        &mut self,
        name: NameKey,
        hz: u32,
        start: Nanos,
    ) -> (Arc<ImageProbe>, OutputId) {
        let (images, stage) = self.image_stage(hz, start);
        (images, self.add_stage(name, stage))
    }

    /// Deposits on the board of the conductor a test stage under `name`, at `hz` images a second
    /// from `start`: added when the board is next read, removed once its lease drops.
    pub fn deposit_image_stage(&self, name: NameKey, hz: u32, start: Nanos) -> StageLease {
        let (_, mut stage) = self.image_stage(hz, start);
        let Some(graph) = stage.graph.take() else {
            panic!("a test stage is made with the graph of its image");
        };
        let request = StageRequest {
            name,
            stage: Box::new(stage),
            graph,
        };
        match self.conductor.output_board().add_stage(request) {
            Ok(lease) => lease,
            Err(request) => panic!("the request of {} came back", request.name.as_str()),
        }
    }

    /// Adds the output stage `stage` under `name`, with the graph of its image, which the
    /// conductor installs and holds.
    pub fn add_stage(&mut self, name: NameKey, stage: TestStage) -> OutputId {
        match self.try_add_stage(name, stage) {
            Ok((output, _)) => output,
            Err(error) => panic!("the stage was not added: {error}"),
        }
    }

    /// Adds the test stage `stage` under `name`, with the graph of its image: its place and the
    /// generation of that place, or why the conductor refused it.
    pub fn try_add_stage(
        &mut self,
        name: NameKey,
        mut stage: TestStage,
    ) -> Result<(OutputId, u32), t3dd_frame::track::FrameError> {
        let Some(graph) = stage.graph.take() else {
            panic!("a test stage is made with the graph of its image");
        };
        self.conductor
            .add_output_stage(&self.scheduler, name, Box::new(stage), graph)
    }

    /// Adds the output stage `stage` under `name`, with `graph`, the graph of its image: its
    /// place and the generation of that place.
    pub fn add_output(
        &mut self,
        name: NameKey,
        stage: Box<dyn OutputStage>,
        graph: BoundGraph,
    ) -> (OutputId, u32) {
        self.conductor
            .add_output_stage(&self.scheduler, name, stage, graph)
            .unwrap_or_else(|error| panic!("the stage was not added: {error}"))
    }

    /// Runs the conductor's own loop until `done` holds, or `bound` passed (the test then
    /// says what it misses), or the loop ended by itself (an error, said at once): the stop is
    /// asked once, and kept by the loop even when it comes before the loop began.
    pub fn run_until(&mut self, bound: Duration, done: impl Fn() -> bool + Send + 'static) {
        let stop = self.conductor.stop_handle();
        let ended = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&ended);
        let stopper = std::thread::spawn(move || {
            // A check of a step that fails stops the loop as it unwinds.
            let watch = LetGo {
                lower: None,
                stop: Some(stop),
            };
            // Looked at each millisecond: `done` takes the locks the workers record under.
            let _came = t3dd_base::test_support::until_within(
                bound,
                t3dd_base::test_support::TEST_PAUSE,
                &mut || done() || seen.load(Ordering::Acquire),
            );
            if let Some(stop) = &watch.stop
                && !seen.load(Ordering::Acquire)
            {
                stop.request();
            }
        });
        let ran = self.conductor.run(&self.scheduler, &mut self.services);
        ended.store(true, Ordering::Release);
        // A check of a step that failed fails the test with its own message.
        if let Err(payload) = stopper.join() {
            std::panic::resume_unwind(payload);
        }
        if let Err(error) = ran {
            panic!("the loop failed: {error}");
        }
    }

    /// The lot of `track`, at home: the test fails here when it is out.
    pub fn home_lot(&mut self, track: TrackId) -> &mut TrackLot {
        match self.conductor.track_lot(track) {
            Some(lot) => lot,
            None => panic!("the track {track} is not home"),
        }
    }

    /// The track `track`, which the test made: the test fails here when it is missing.
    pub fn sim(&self, track: TrackId) -> &SimTrack {
        match self.conductor.tracks().get(track) {
            Some(sim) => sim,
            None => panic!("no track {track}"),
        }
    }

    /// The state of the track `track`: the test fails here when it is missing.
    pub fn track_state(&self, track: TrackId) -> TrackState {
        self.sim(track).state
    }

    /// The clock of the track `track`: the test fails here when it is missing.
    pub fn track_clock(&self, track: TrackId) -> TrackClock {
        self.sim(track).clock
    }

    /// The track `track`, which the test made: the test fails here when it is missing.
    pub fn sim_mut(&mut self, track: TrackId) -> &mut SimTrack {
        match self.conductor.track_mut(track) {
            Some(sim) => sim,
            None => panic!("no track {track}"),
        }
    }

    /// Asks for the lot of service of `track` at its next cycle at home.
    pub fn ask_service(&mut self, track: TrackId) {
        if let Some(lot) = self.conductor.track_lot(track) {
            lot.wants_service = true;
        }
    }

    /// Gives `track` a `Holding` hook: held at home, waiting on `wake_on`, while the flag it
    /// gives back is set (set at first).
    pub fn hold_at_home(&mut self, track: TrackId, wake_on: TrackId) -> Arc<AtomicBool> {
        let Some(graph) = self.conductor.track_slots(track).map(|slots| slots.step) else {
            panic!("the slots");
        };
        let holding = Arc::new(AtomicBool::new(true));
        let hook = Holding {
            graph,
            wake_on,
            holding: Arc::clone(&holding),
        };
        if let Err(error) = self.conductor.set_track_hook(track, Some(Box::new(hook))) {
            panic!("{error}");
        }
        holding
    }
}

/// One cycle of `conductor` at `now`, `source` the facade of the lots of service, and what it
/// did: the test fails here when the cycle fails.
pub fn cycle_with(
    conductor: &mut FrameConductor,
    scheduler: &Scheduler,
    source: &mut dyn t3dd_frame::conductor::ServiceSource,
    now: Nanos,
) -> CycleReport {
    match conductor.cycle(scheduler, source, now) {
        Ok(report) => report,
        Err(error) => panic!("a cycle failed: {error}"),
    }
}

/// The images of `output` launched so far.
pub fn images_made(rig: &Rig, output: OutputId) -> u64 {
    rig.conductor
        .output_images(output)
        .map_or(0, |(made, _)| made)
}

/// Cycles at `now` until every lot and image is back but a held image of `held`: what `now`
/// makes due is played, and taken back.
pub fn settle_but_held(rig: &mut Rig, now: Nanos, held: OutputId, held_images: &ImageProbe) {
    // A cycle at each look, the thread yielded between two (a pause of nothing).
    let back = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        rig.cycle(now);
        let made = images_made(rig, held);
        let out = made.saturating_sub(held_images.done.load(Ordering::Acquire));
        rig.conductor.in_flight() as u64 <= out
    });
    assert!(back, "lots never back");
}

/// A hook that holds its track at home while `holding`, waiting on `wake_on`, then plays
/// `graph`.
pub struct Holding {
    /// The graph it plays once let go.
    pub graph: GraphSlot,
    /// The track whose lots ask it again.
    pub wake_on: TrackId,
    /// While set, it answers « not yet ».
    pub holding: Arc<AtomicBool>,
}

impl TrackHook for Holding {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        lot_unless(
            self.holding.load(Ordering::Acquire),
            self.wake_on,
            self.graph,
        )
    }
}

/// The lot a hook of the tests chooses: none yet, woken by `wake_on`, while `held`; otherwise a
/// run of `graph` without a bound of ticks.
pub fn lot_unless(held: bool, wake_on: TrackId, graph: GraphSlot) -> LotChoice {
    if held {
        LotChoice::NotYet { wake_on }
    } else {
        LotChoice::Run {
            graph,
            max_ticks: u32::MAX,
        }
    }
}

/// The spec of a track of the tests, an authority.
pub fn spec(name: &str, rate: Rate, step_mode: StepMode, paused: bool) -> TrackSpec {
    TrackSpec {
        name: intern(name).unwrap_or_else(|error| panic!("{error}")),
        rate,
        step_mode,
        paused,
        role: TrackRole::Authority,
    }
}

/// Whether two lots overlapped in time.
pub fn overlap(a: &LotSeen, b: &LotSeen) -> bool {
    a.start < b.end && b.start < a.end
}

/// The lots of service `track` launched.
pub fn service_lots(rig: &Rig, track: TrackId) -> u64 {
    rig.conductor
        .track_lots(track)
        .map_or(0, |(lots, _)| lots[LotKind::Service.rank()])
}

/// The lots of steps `track` launched.
pub fn step_lots(rig: &Rig, track: TrackId) -> u64 {
    rig.conductor
        .track_lots(track)
        .map_or(0, |(lots, _)| lots[LotKind::Step.rank()])
}

/// A facade that asks the trim of `track` once, and nothing else.
pub struct TrimOnce {
    /// The track whose trim is still to ask.
    pub track: Option<TrackId>,
}

impl ServiceSource for TrimOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if self.track == Some(track) {
            ServiceDemand::TRIM
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        if demand.contains(ServiceDemand::TRIM) {
            self.track = None;
        }
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}
