//! What the tests of lot frame-L2 share: the bound of time, machines given rather than read,
//! a scheduler and a conductor on the test's thread, worlds, the graphs of test tracks and
//! stages made of one exclusive node each, a test stage at a cadence of its own, and the
//! settings of the tests. The one test program of the lot uses all of it.

pub mod settings;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::Instant;

use t3dd_base::{ModuleName, Nanos, Rate, TickIndex, TrackId};
use t3dd_collections::intern;
use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry, World};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{
    ConductorDrive, CycleReport, FrameConductor, FrameSettings, ImageInput, ImageReport,
    ImageRequest, NoServices, OutputStage, ParkWaiter, TrackGraphs, TrackLot,
};
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_settings::PublishedCopies;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, Count, ExclusiveOutcome, ExclusiveTask, GraphSlot,
    GraphSpec, NodeKind, NodeSpec, RunInput, Scheduler, SchedulerConfig, TaskContext, TaskFault,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The bound of time of a test.
pub const LIMIT: Duration = Duration::from_secs(120);

/// Nanoseconds in a millisecond.
pub const MS: u64 = 1_000_000;

/// The period of a step at 120 per second, the default rate: what the tests move their
/// synthetic time by.
pub const STEP_120: u64 = 8_333_334;

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(value) => value,
        Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(()) => panic!("the test ended without its result"),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// A machine of `cores` cores of one level, given rather than read.
pub fn one_level(cores: u16) -> CpuTopology {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", cores)],
        128,
        16_384,
    );
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

/// The settings of a scheduler of `frame` workers of frame and one of service, the probe off
/// unless `probe_ms` is given, small stacks.
pub fn config(frame: u32, probe_ms: Option<u64>) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = probe_ms.is_some();
    if let Some(interval) = probe_ms {
        config.throttle.interval = t3dd_base::NanoDuration(interval * MS);
    }
    config.frame_workers = Count::Set(frame);
    config.service_workers = Count::Set(1);
    config.max_participants = Count::Set(frame + 2);
    config.stack_bytes_frame = 256 << 10;
    config.stack_bytes_service = 256 << 10;
    config.arena_initial_bytes = Some(64 << 10);
    config
}

/// An empty world.
pub fn world() -> World {
    let types = match TypeRegistry::new().freeze() {
        Ok(types) => types,
        Err(error) => panic!("the types freeze: {error}"),
    };
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
    });
    match World::new(&types, &rules) {
        Ok(world) => world,
        Err(error) => panic!("a world: {error}"),
    }
}

/// The module of the nodes of the tests.
pub const MODULE: ModuleName = ModuleName("test");

/// What an exclusive node of a closure runs.
pub type RunWhole = dyn Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync;

/// An exclusive node of a closure.
pub struct Excl(pub Box<RunWhole>);

impl ExclusiveTask for Excl {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        (self.0)(ctx, input)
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
    let spec = GraphSpec {
        nodes: vec![NodeSpec::new(
            name,
            MODULE,
            NodeKind::Exclusive(Box::new(Excl(Box::new(run)))),
        )],
    };
    let compiled = match scheduler.compile_graph(spec) {
        Ok(compiled) => compiled,
        Err(error) => panic!("not compiled: {error}"),
    };
    match compiled.bind(&mut ()) {
        Ok(bound) => bound,
        Err(refused) => panic!("not bound: {}", refused.node),
    }
}

/// The lot of a track, in an input.
pub fn lot(input: &mut dyn RunInput) -> &mut TrackLot {
    match input.as_any_mut().downcast_mut::<TrackLot>() {
        Some(lot) => lot,
        None => panic!("the input of a track's lot"),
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
    /// While set, a step waits before it ends.
    pub hold: AtomicBool,
    /// Nanoseconds each step turns for.
    pub spin_ns: AtomicU64,
    /// When set, each lot ends with the track asleep, as a balance that found nothing written.
    pub sleep_after: AtomicBool,
}

/// Locks a mutex of the tests, whatever a panicked holder left.
pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Probe {
    /// The steps played by `track`.
    pub fn steps_of(&self, track: TrackId) -> Vec<u64> {
        locked(&self.ticks)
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
        locked(&probe.applied).push((lot.track(), delta.version(), at.0.max(first)));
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
    graph_of(scheduler, "test.step", move |_, input| {
        let lot = lot(input);
        let first = lot.plan.first.0;
        let ticks = lot.plan.ticks;
        if ticks == 0 {
            take_settings(&probe, lot, first);
            locked(&probe.empty_lots).push((lot.track(), first));
            return Ok(ExclusiveOutcome::EndRun);
        }
        let Some(slot) = lot.slot.as_ref() else {
            panic!("a lot of steps carries a slot");
        };
        let done = u32::try_from(slot.end().0.saturating_sub(first)).unwrap_or(u32::MAX);
        let start = Instant::now();
        if done == 0 {
            take_settings(&probe, lot, first);
        }
        let spin = probe.spin_ns.load(Ordering::Acquire);
        while start.elapsed() < Duration::from_nanos(spin) {
            core::hint::spin_loop();
        }
        while probe.hold.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        let track = lot.track();
        if let Some(slot) = lot.slot.as_mut()
            && slot.close_tick(done + 1).is_err()
        {
            panic!("a slot holds every step of its lot");
        }
        locked(&probe.ticks).push((track, first + u64::from(done)));
        if done == 0 {
            locked(&probe.lots).push(LotSeen {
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
        if let Some(seen) = locked(&probe.lots)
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
            clock,
        }
    }

    /// Queues a write for a later lot.
    pub fn write(&self, name: &'static str, value: u64) {
        locked(&self.writes).push_back((name, value));
    }
}

/// The graph of service of the main track, playing `script`.
pub fn main_service(scheduler: &Scheduler, script: &Arc<ServiceScript>) -> BoundGraph {
    let script = Arc::clone(script);
    graph_of(scheduler, "test.main_service", move |_, input| {
        let lot = lot(input);
        locked(&script.lots).push(script.clock.now());
        let mut settings = locked(&script.settings);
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
        }
        // S2: one write, one version, its buffers on the route.
        let write = locked(&script.writes).pop_front();
        if let Some((name, value)) = write
            && let Some(mut version) = settings.write(name, value)
        {
            locked(&script.versions).push(version.number());
            let deltas: Vec<_> = version.drain().collect();
            for delta in deltas {
                let target = delta.target();
                let at = match target {
                    t3dd_settings::PublishTarget::Track(track) => load
                        .first_unplanned
                        .iter()
                        .find(|(of, _)| *of == track)
                        .map_or(TickIndex(0), |(_, at)| *at),
                    _ => TickIndex(0),
                };
                if let Some(back) = load.route.push(target, delta, at) {
                    settings.give_back(back.delta);
                }
            }
            settings.give_back_version(version);
        }
        // S6: the deadline of the service.
        load.due = t3dd_frame::conductor::ServiceDue(locked(&script.dues).pop_front().flatten());
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A graph of service that does nothing.
pub fn idle_service(scheduler: &Scheduler) -> BoundGraph {
    graph_of(scheduler, "test.service", |_, _| {
        Ok(ExclusiveOutcome::Finish)
    })
}

/// What an image of a test stage saw.
#[derive(Clone, Debug)]
pub struct ImageSeen {
    /// The image.
    pub image: u64,
    /// The steps of the slots it took.
    pub ticks: u32,
    /// The buffers of settings it applied first.
    pub applied: u32,
    /// The value of `trial.output.rate` in its copies, after it applied them.
    pub rate_setting: t3dd_settings::SettingValue,
}

/// What the images of a test stage record, and what they report.
#[derive(Default)]
pub struct ImageProbe {
    /// The images, in their order.
    pub images: Mutex<Vec<ImageSeen>>,
    /// The time of the graphics card each image reports, when set.
    pub gpu_ns: AtomicU64,
}

/// The graph of the image of a test stage: its root node applies the stage's settings first,
/// then reads what it took.
pub fn image_graph(scheduler: &Scheduler, probe: &Arc<ImageProbe>) -> BoundGraph {
    let probe = Arc::clone(probe);
    graph_of(scheduler, "test.image", move |_, input| {
        let image = image(input);
        let applied = image.apply_settings();
        let ticks = image
            .taken
            .iter()
            .map(t3dd_frame::ring::FrameSlot::ticks)
            .sum();
        let rate_setting = settings::value_of(&image.copies, &settings::TRIAL_OUTPUT_SET);
        locked(&probe.images).push(ImageSeen {
            image: image.image.0,
            ticks,
            applied,
            rate_setting,
        });
        let gpu = probe.gpu_ns.load(Ordering::Acquire);
        if gpu > 0 {
            image.gpu_ns = Some(gpu);
        }
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A stage of the tests: an image every `period` nanoseconds of the time it is given, unless
/// stalled; it reads its cadence in its copies when a version sets it.
pub struct TestStage {
    graph: GraphSlot,
    period: Arc<AtomicU64>,
    next: u64,
    rate: Option<Rate>,
    /// While set, the stage asks for no image.
    pub stalled: Arc<AtomicBool>,
    /// The images back, and the last one's report: kept without allocation, since the
    /// conductor's thread calls the stage.
    pub reports: Arc<Mutex<(u64, Option<ImageReport>)>>,
}

impl TestStage {
    /// A stage at `hz` images per second, from `start`, its image graph in `graph`.
    pub fn new(graph: GraphSlot, hz: u32, start: Nanos) -> Self {
        let rate = Rate::whole(hz);
        let period = u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX);
        Self {
            graph,
            period: Arc::new(AtomicU64::new(period)),
            next: start.0,
            rate: Some(rate),
            stalled: Arc::new(AtomicBool::new(false)),
            reports: Arc::new(Mutex::new((0, None))),
        }
    }
}

impl OutputStage for TestStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.stalled.load(Ordering::Acquire) || now.0 < self.next {
            return None;
        }
        let period = self.period.load(Ordering::Acquire).max(1);
        while self.next <= now.0 {
            self.next += period;
        }
        Some(ImageRequest::at(now))
    }

    fn next_due(&self) -> Option<Nanos> {
        (!self.stalled.load(Ordering::Acquire)).then_some(Nanos(self.next))
    }

    fn rate(&self) -> Option<Rate> {
        self.rate
    }

    fn graph(&self) -> GraphSlot {
        self.graph
    }

    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies) {
        let mut reports = locked(&self.reports);
        reports.0 += 1;
        reports.1 = Some(*report);
        drop(reports);
        if let t3dd_settings::SettingValue::Unsigned(hz) =
            settings::value_of(copies, &settings::TRIAL_OUTPUT_SET)
            && let Ok(hz) = u32::try_from(hz)
            && hz > 0
        {
            let rate = Rate::whole(hz);
            self.rate = Some(rate);
            self.period.store(
                u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX),
                Ordering::Release,
            );
        }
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
        let scheduler = match Scheduler::start(config, &one_level(8)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("the scheduler did not start: {error}"),
        };
        let attached = match scheduler
            .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        {
            Ok(attached) => attached,
            Err(error) => panic!("the conductor was not attached: {error}"),
        };
        let waiter = ParkWaiter::new(
            scheduler.clock(),
            t3dd_base::NanoDuration(0),
            settings.wait_precision_window,
        );
        let conductor =
            match FrameConductor::new(settings, Box::new(waiter), attached, &scheduler, drive) {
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
        let spec = TrackSpec {
            name: intern(name).unwrap_or_else(|error| panic!("{error}")),
            rate,
            step_mode: StepMode::Fixed,
            paused,
            role: TrackRole::Authority,
        };
        let graphs = TrackGraphs {
            step: step_graph(&self.scheduler, probe),
            service,
            more: Vec::new(),
        };
        match self
            .conductor
            .add_track(&self.scheduler, spec, world(), graphs)
        {
            Ok(track) => track,
            Err(error) => panic!("the track was not added: {error}"),
        }
    }

    /// A slot of graph with `graph` installed in it.
    pub fn install(&self, graph: BoundGraph) -> GraphSlot {
        let slot = match self.scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("no slot: {error}"),
        };
        if let Err(refused) = self.scheduler.install_graph(slot, graph) {
            panic!("not installed: {}", refused.error);
        }
        slot
    }

    /// One cycle at `now`.
    pub fn cycle(&mut self, now: Nanos) -> CycleReport {
        match self
            .conductor
            .cycle(&self.scheduler, &mut self.services, now)
        {
            Ok(report) => report,
            Err(error) => panic!("a cycle failed: {error}"),
        }
    }

    /// Cycles at `now` until no lot is in flight: what `now` makes due is played, and taken
    /// back.
    pub fn settle(&mut self, now: Nanos) -> CycleReport {
        let started = Instant::now();
        let mut total = self.cycle(now);
        while self.conductor.in_flight() > 0 {
            std::thread::yield_now();
            let report = self.cycle(now);
            total.returned += report.returned;
            total.launched += report.launched;
            total.images += report.images;
            total.steps += report.steps;
            total.deadline = report.deadline;
            assert!(started.elapsed() < LIMIT, "the lots never came back");
        }
        total
    }
}

/// Whether two lots overlapped in time.
pub fn overlap(a: &LotSeen, b: &LotSeen) -> bool {
    a.start < b.end && b.start < a.end
}
