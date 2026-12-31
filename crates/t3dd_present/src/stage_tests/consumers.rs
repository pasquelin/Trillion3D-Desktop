//! The consumers of the simulation on the stage of a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PC.17): fed once per image by the head of its graph, after the settings and before the plan; a
//! consumer at fault; two windows of one key; the followers of the outputs, which inscribe them.

use core::num::NonZeroU32;
use core::sync::atomic::AtomicBool;
use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, FrameIndex, ModuleName, NameKey, TickIndex};
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, Query, ReflectedValues, TypeRegistry, component_set, system,
};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{ConsumerLease, ConsumerState, TrackGraphs};
use t3dd_frame::interp::InterpolationMode;
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, DISPLAY_SET_TYPES,
    SlotConsumer, SlotFeed,
};
use t3dd_frame::service::ServiceGraph;
use t3dd_frame::settings::{FrameInterpolationSettings, PUBLISH_SETS};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, RunningModule,
    ServiceRequester, StartOutput, StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::{project_swap, registry_of_sets};
use t3dd_settings::{
    PublishTarget, SettingSetDecl, SettingsBatch, SettingsRegistry, TrackDelta, VersionOut,
};
use t3dd_tasks::test_support::{bound, exclusive_node};
use t3dd_tasks::{ExclusiveOutcome, GraphSpec, NodeOrigin};

use super::*;
use crate::follow::OutputFollow;

/// Fixed (test): the module of the tests, of its consumers and of its track.
const MODULE: ModuleName = ModuleName("present_test");
/// Fixed (test): the steps a second of a simulation at its usual rate.
const STEPS_HZ: u32 = 120;
/// Fixed (test): the steps a second of a slow simulation: twelve images of the display of the tests
/// from one step to the next.
const SLOW_STEPS_HZ: u32 = 5;
/// Fixed (test): the images a second of a display whose cadence is no multiple of the steps.
const OTHER_HZ: u32 = 90;
/// Fixed (test): the images before a delay of display is looked at: it settles.
const SETTLING_IMAGES: u32 = 60;
/// Fixed (test): the images of the measure of the allocations.
const MEASURED_IMAGES: u64 = 1_000;
/// Fixed (test): the panics of the consumer on a form on trial.
const PANICS: u32 = 3;
/// Fixed (test): the run that counts as healthy, the shortest the setting takes.
const HEALTHY_RUN_MS: u64 = 1_000;
/// Fixed (test): the rounding of an instant to a nanosecond, twice per image and once per step.
const ROUNDING_NS: u64 = 4;

/// What a step of the tests changes, so that their track never sleeps.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "present_test.pace")]
struct Pace {
    steps: u64,
}

/// The types of the track of the tests.
static PACE_TYPES: ComponentSet = component_set!(present_test: Pace);

/// Counts each step on each entity.
#[system(module = "present_test", always)]
fn pace_on(mut rows: Query<'_, (&GlobalPlacement, &mut Pace)>) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        let (placed, mut paces) = view.split();
        paces.write_tracked_with(placed, |pace, _| Pace {
            steps: pace.steps + 1,
        });
    })
}

/// A world that publishes: one entity that never moves, counting the steps.
fn paced_world() -> World {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&PACE_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut world = test_world(types).unwrap_or_else(|error| panic!("the world: {error}"));
    let sets: Vec<(&'static str, &'static SettingSetDecl)> =
        PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = registry_of(&sets);
    let copies = registry.track_born(TrackId::MAIN, Some(name_key("paced_world")), None);
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok(),
        "the settings of the world"
    );
    let made = world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (GlobalPlacement::DECL, &GlobalPlacement::default()),
        (Pace::DECL, &Pace::default()),
    ]));
    assert!(made.is_ok(), "the entity");
    world
}

/// The registry of `sets`, each under its module.
fn registry_of(sets: &[(&'static str, &'static SettingSetDecl)]) -> SettingsRegistry {
    registry_of_sets(HostKind::Game, sets, FactSet::new(), None)
        .unwrap_or_else(|error| panic!("the settings: {error}"))
}

/// The settings of the stage of a window, written in the file of the project.
struct StageSettings {
    registry: SettingsRegistry,
    batch: SettingsBatch,
    name: NameKey,
    made: u64,
}

impl StageSettings {
    /// Those of the stage `stage` of `window`, its input at home, whose copies are made here.
    fn of(bench: &mut Bench, window: WindowId, stage: OutputId) -> Self {
        let name = crate::graph::output_name(window)
            .unwrap_or_else(|code| panic!("the name of the stage: {}", code.as_str()));
        let mut registry = registry_of(&[("frame", FrameInterpolationSettings::DECL)]);
        let copies = registry.output_born(name);
        bench.input_of(stage).copies = copies;
        Self {
            registry,
            batch: SettingsBatch::new(),
            name,
            made: 0,
        }
    }

    /// Writes `mode`, given to the stage `stage` for its next image.
    fn write_mode(&mut self, bench: &mut Bench, stage: OutputId, mode: InterpolationMode) {
        self.made += 1;
        let entry = project_swap(
            self.registry.decl_index(),
            &[(
                FrameInterpolationSettings::MODE_NAME,
                SettingValue::Choice(mode as u16),
            )],
            self.made,
        );
        self.batch.push(self.made, entry);
        let mut out = VersionOut::new();
        let delta: TrackDelta = self
            .registry
            .apply_batch(&mut self.batch, &mut out)
            .and_then(|mut version| version.take_delta(PublishTarget::Output(self.name)))
            .unwrap_or_else(|| panic!("the mode written: {:?}", out.replies));
        let pushed = bench.input_of(stage).mailbox.push(delta, TickIndex(0));
        assert!(pushed.is_ok(), "the mode given to the stage");
    }
}

/// One call of a consumer of the tests.
#[derive(Clone, Debug, Default)]
struct CallSeen {
    /// The image.
    image: u64,
    /// The instant of the conductor the image was asked at.
    at: u64,
    /// The instant shown.
    tau: u64,
    /// The steps taken here first, each with whether it is a complete publication.
    taken: Vec<(u64, bool)>,
    /// The steps the key had taken already.
    already: Vec<u64>,
    /// Whether one of its steps, taken here or already, is a complete publication.
    whole: bool,
    /// The end of the newest step received so far.
    newest_end: u64,
}

/// What a test reads of its consumer, and what it asks of it.
#[derive(Default)]
struct Watched {
    /// The calls, those that panicked comprised.
    calls: AtomicU64,
    /// The calls that panic from now on; `ALL_FAIL`, every one.
    panics: AtomicU32,
    /// The image of the last call.
    image: AtomicU64,
    /// The instant of the conductor, written by the test before each cycle.
    at: AtomicU64,
    /// Whether the calls are counted alone, without a note of what they saw.
    blind: AtomicBool,
    /// What each call saw.
    seen: Mutex<Vec<CallSeen>>,
    /// Whether the consumer was dropped.
    dropped: AtomicBool,
}

impl Watched {
    /// The calls so far.
    fn calls(&self) -> u64 {
        self.calls.load(Ordering::Acquire)
    }

    /// What the last call saw.
    #[track_caller]
    fn last(&self) -> CallSeen {
        self.seen
            .locked()
            .last()
            .cloned()
            .unwrap_or_else(|| panic!("a call"))
    }
}

/// A consumer of the tests: it gives back at each image the packages of the image before.
struct Watching {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    watched: Arc<Watched>,
}

impl Watching {
    /// A consumer of `key`, read by `watched`.
    fn of(key: &str, watched: &Arc<Watched>) -> Self {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key(key)),
            module: MODULE,
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let four = NonZeroU32::MIN.saturating_add(3);
        let reserve = ConsumerReserve::new(&wants, four, four)
            .unwrap_or_else(|error| panic!("a reserve: {error}"));
        Self {
            wants,
            reserve,
            watched: Arc::clone(watched),
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.watched.dropped.store(true, Ordering::Release);
    }
}

impl SlotConsumer for Watching {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, feed: &SlotFeed<'_>) {
        let watched = &self.watched;
        let image = feed.image.0;
        watched.image.store(image, Ordering::Release);
        if let Some(before) = image.checked_sub(1) {
            let _ = self.reserve.release_through(FrameIndex(before));
        }
        let left = watched.panics.load(Ordering::Acquire);
        if left > 0 {
            if left != ALL_FAIL {
                watched.panics.store(left - 1, Ordering::Release);
            }
            watched.calls.fetch_add(1, Ordering::AcqRel);
            panic!("a consumer of the tests, as asked");
        }
        if !watched.blind.load(Ordering::Acquire) {
            let mut seen = watched.seen.locked();
            let mut call = CallSeen {
                image,
                at: watched.at.load(Ordering::Acquire),
                tau: feed.instant.tau.0,
                newest_end: seen.last().map_or(0, |before| before.newest_end),
                ..CallSeen::default()
            };
            for slot in feed.taken() {
                for step in slot.steps() {
                    call.newest_end = step.clock.end.0;
                    call.whole |= step.complete;
                    if slot.already_taken() {
                        call.already.push(step.clock.tick.0);
                    } else {
                        call.taken.push((step.clock.tick.0, step.complete));
                    }
                }
            }
            seen.push(call);
        }
        // Last: who reads the count finds what the call saw.
        watched.calls.fetch_add(1, Ordering::AcqRel);
    }
}

impl Bench {
    /// Plays a simulation of `hz` steps a second on the conductor, its main track.
    fn play_track(&mut self, hz: u32) {
        let mut world = paced_world();
        let graph = StepTemplate::ordinary()
            .assemble(&StepTarget::of(&world), &[StepSystem::core(&PACE_ON)])
            .unwrap_or_else(|error| panic!("the step is assembled: {error}"));
        let step = graph
            .compile(&self.scheduler, None)
            .unwrap_or_else(|error| panic!("the step compiles: {error}"))
            .bind(&mut world)
            .unwrap_or_else(|refused| panic!("the step is bound: {}", refused.error));
        let service = GraphSpec::new(
            "present_test.service",
            vec![exclusive_node("present_test.service", MODULE, |_, _| {
                Ok(ExclusiveOutcome::Finish)
            })],
        );
        let spec = TrackSpec {
            name: t3dd_collections::intern("present_test.track")
                .unwrap_or_else(|error| panic!("the name of the track: {error}")),
            rate: Rate::whole(hz),
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let graphs = TrackGraphs {
            step,
            service: ServiceGraph {
                graph: bound(&self.scheduler, service),
                main: true,
                trim: None,
            },
            more: Vec::new(),
        };
        self.conductor
            .add_track(&self.scheduler, spec, world, graphs)
            .unwrap_or_else(|error| panic!("the track: {error}"));
        // The track counts from the clock of the conductor, which may be ahead of the bench.
        self.now = self.now.max(self.conductor.time());
    }

    /// The input of the images of the stage `stage`, at home.
    #[track_caller]
    fn input_of(&mut self, stage: OutputId) -> &mut t3dd_frame::conductor::ImageInput {
        self.conductor
            .image_input(stage)
            .unwrap_or_else(|| panic!("the input of the stage at home"))
    }

    /// Deposits a consumer of `key`, read by `watched`, on the stage of `window`, as a module that
    /// follows the outputs does at its point of service.
    #[track_caller]
    fn deposit_consumer(
        &self,
        window: WindowId,
        key: &str,
        watched: &Arc<Watched>,
    ) -> ConsumerLease {
        let (stage, generation) = self
            .output_of(window)
            .and_then(|(stage, _)| stage)
            .unwrap_or_else(|| panic!("the stage of the window"));
        self.board
            .add_consumer(stage, generation, Box::new(Watching::of(key, watched)))
            .unwrap_or_else(|_| panic!("the board takes the consumer"))
    }

    /// Inscribes a consumer of `key` on the stage of `window`: its lease, and what it sees.
    #[track_caller]
    fn inscribe(&mut self, window: WindowId, key: &str) -> (ConsumerLease, Arc<Watched>) {
        let watched = Arc::new(Watched::default());
        let mut lease = self.deposit_consumer(window, key, &watched);
        assert!(
            self.until(|_| lease.state() == ConsumerState::Added),
            "the consumer inscribed: {:?}",
            lease.state()
        );
        // An image may be on its way since: called now, never beside the next one.
        self.settle();
        (lease, watched)
    }

    /// One image of the display, its instant noted for `watched`: a point of service, an image
    /// asked, then cycles at that instant until every lot is back and the threads of presentation,
    /// which run at the pace of the machine, handled every notice: the clock of the bench never
    /// goes on while they hold the next image.
    fn play_image(&mut self, watched: &Watched) {
        self.serve();
        self.show_everywhere();
        self.ask_images();
        self.now = self.now.saturating_add(self.period);
        watched.at.store(self.now.0, Ordering::Release);
        self.settle();
    }

    /// Cycles at the instant of the last cycle until every lot is back and its notice handled.
    #[track_caller]
    fn settle(&mut self) {
        let back = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            self.cycle_now();
            self.conductor.in_flight() == 0 && self.notices_waiting() == 0
        });
        assert!(back, "every lot comes back, its notice handled");
    }

    /// The notices the threads of presentation have not handled.
    fn notices_waiting(&self) -> u32 {
        let state = self.world.resource::<PresentState>();
        state.map_or(0, |state| {
            let outputs = state.shared.outputs();
            outputs
                .iter()
                .map(|record| record.shared.in_flight.waiting())
                .sum()
        })
    }

    /// Plays images until `watched` is called once more: an image the bound of the images in flight
    /// holds is asked again at the next one.
    #[track_caller]
    fn next_call(&mut self, watched: &Watched) {
        let before = watched.calls();
        let called = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            self.play_image(watched);
            watched.calls() > before
        });
        assert!(called, "the consumer called: {}", self.status());
        assert_eq!(watched.calls(), before + 1, "once per image");
    }

    /// `next_call`, and what that call saw.
    #[track_caller]
    fn next_seen(&mut self, watched: &Watched) -> CallSeen {
        self.next_call(watched);
        watched.last()
    }

    /// Plays until a call that takes a new step: what it saw.
    #[track_caller]
    fn next_steps(&mut self, watched: &Watched) -> CallSeen {
        let mut last = CallSeen::default();
        let received = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            last = self.next_seen(watched);
            !last.taken.is_empty()
        });
        assert!(received, "steps received: {last:?}");
        last
    }

    /// The first call of `watched` since it was inscribed that took a step, played until it comes:
    /// a call made while the inscription ended counts, whatever the machine's load made of it.
    #[track_caller]
    fn first_steps(&mut self, watched: &Watched) -> CallSeen {
        let first = |watched: &Watched| {
            let seen = watched.seen.locked();
            seen.iter().find(|call| !call.taken.is_empty()).cloned()
        };
        first(watched).unwrap_or_else(|| self.next_steps(watched))
    }

    /// The stage of `window`, once published.
    fn stage_of(&self, window: WindowId) -> Option<OutputId> {
        self.output_of(window)
            .and_then(|(stage, _)| stage)
            .map(|(stage, _)| stage)
    }

    /// Plays until a call that took a new step is followed by one that took none: what the second
    /// saw. At `SLOW_STEPS_HZ`, the calls after it take none either.
    #[track_caller]
    fn after_a_step(&mut self, watched: &Watched) -> CallSeen {
        let mut fresh = false;
        let mut last = CallSeen::default();
        let found = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            last = self.next_seen(watched);
            let quiet = last.taken.is_empty();
            let found = fresh && quiet;
            fresh = !quiet;
            found
        });
        assert!(found, "a step, then an image without one: {last:?}");
        last
    }
}

/// A bench whose simulation plays `hz` steps a second, with a window that presents and its stage.
fn paced(setup: &Setup, hz: u32) -> (Bench, WindowId, OutputId) {
    let mut bench = Bench::of(setup);
    bench.play_track(hz);
    let window = bench.window();
    let (stage, _) = bench
        .stage_added(window)
        .unwrap_or_else(|| panic!("the stage: {}", bench.status()));
    assert!(bench.presented(window, 1), "{}", bench.status());
    assert!(bench.proved(window), "{}", bench.status());
    (bench, window, stage)
}

/// The faults of the consumers `present.output.list` counts for `window`.
fn consumer_faults(bench: &Bench, window: WindowId) -> u64 {
    bench.listed(window).consumer_faults
}

/// A pass of the window reads, at its image, what the consumer took at that same image: the head
/// feeds before the plan. Fault: the feeding in the hook after the submission (the pass finds the
/// image before).
#[test]
fn a_window_feeds_its_consumer_before_the_plan() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    let shared = bench.shared_of(window);
    let reads = Arc::new((AtomicU64::new(0), AtomicU64::new(0)));
    let work = OtherWork {
        recorded: Some(Box::new({
            let (reads, watched) = (Arc::clone(&reads), Arc::clone(&watched));
            move |_| {
                let drawn = shared.image.load(Ordering::Acquire);
                let count = if watched.image.load(Ordering::Acquire) == drawn {
                    &reads.0
                } else {
                    &reads.1
                };
                count.fetch_add(1, Ordering::AcqRel);
            }
        })),
        ..OtherWork::default()
    };
    bench.deposit_other(window, &Arc::new(work));
    let read = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        bench.next_call(&watched);
        reads.0.load(Ordering::Acquire) + reads.1.load(Ordering::Acquire) >= IMAGES
    });
    assert!(read, "the pass drew: {}", bench.status());
    assert_eq!(
        reads.1.load(Ordering::Acquire),
        0,
        "each image drawn after its consumer was fed"
    );
}

/// A mode written for the stage applies to the instant of the very image that applies it. From the
/// mode that shows the last step to the one that goes past it, on an image without a new step: the
/// instant passes the end of the step at once. Fault: the instant placed and fed before
/// `apply_settings` (the instant stays at the end of the step for one image more).
#[test]
fn the_settings_are_applied_before_the_feed() {
    let (mut bench, window, stage) = paced(&Setup::new(true), SLOW_STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    let mut settings = StageSettings::of(&mut bench, window, stage);
    settings.write_mode(&mut bench, stage, InterpolationMode::Latest);
    // Past the blend from the mode before: the image shows the end of the newest step.
    let mut before = CallSeen::default();
    let latest = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        before = bench.after_a_step(&watched);
        before.tau == before.newest_end
    });
    assert!(latest, "the last step shown: {before:?}");
    settings.write_mode(&mut bench, stage, InterpolationMode::Extrapolate);
    let after = bench.next_seen(&watched);
    assert!(after.taken.is_empty(), "no new step: {after:?}");
    assert!(
        after.tau > before.tau,
        "the mode of this image places it: {before:?}, {after:?}"
    );
}

/// An image without a new step feeds its consumer all the same: one call per image, no slot, a
/// later instant. Fault: the feeding skipped when no slot was taken.
#[test]
fn a_window_feeds_once_per_image_without_a_new_step() {
    let (mut bench, window, _) = paced(&Setup::new(true), SLOW_STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    // The first steps received, the delay of display follows its measure.
    bench.after_a_step(&watched);
    let shared = bench.shared_of(window);
    let mut before = bench.after_a_step(&watched);
    let (rendered, calls) = (
        OutputCounters::read(&shared.counters.rendered),
        watched.calls(),
    );
    for _ in 0..IMAGES {
        let now = bench.next_seen(&watched);
        assert!(
            now.taken.is_empty() && now.already.is_empty(),
            "no slot: {now:?}"
        );
        assert_eq!(now.image, before.image + 1, "every image feeds");
        assert!(now.tau > before.tau, "a later instant: {before:?}, {now:?}");
        before = now;
    }
    assert_eq!(
        OutputCounters::read(&shared.counters.rendered) - rendered,
        watched.calls() - calls,
        "one call per image"
    );
}

/// A new graph in the place of the one that draws changes nothing for a consumer: it is kept, it
/// receives no complete publication again, and the instants go on at the pace of the display, 90
/// images for 120 steps a second, but for what the delay of display may move in one image. What is
/// at a constant speed is shown at that speed times the instant: it goes on evenly. Fault: the
/// state of the placing or the consumers held by the hook of the graph (made anew with each form).
#[test]
fn the_instant_goes_on_through_a_new_graph() {
    let setup = Setup {
        cadence: Some(Rate::whole(OTHER_HZ)),
        ..Setup::new(true)
    };
    let (mut bench, window, stage) = paced(&setup, STEPS_HZ);
    bench.period = period_at(OTHER_HZ);
    let (mut lease, watched) = bench.inscribe(window, "scene");
    for _ in 0..SETTLING_IMAGES {
        bench.next_call(&watched);
    }
    let compiled = bench.graph_facts(window).compiled;
    let settled = watched.calls();
    bench.deposit_other(window, &Arc::new(OtherWork::default()));
    let replaced = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        bench.next_call(&watched);
        let facts = bench.graph_facts(window);
        facts.compiled > compiled && facts.trial == TrialState::Proved
    });
    assert!(replaced, "the new graph draws: {}", bench.status());
    for _ in 0..SETTLING_IMAGES {
        bench.next_call(&watched);
    }
    assert_eq!(lease.state(), ConsumerState::Added, "the consumer kept");
    assert_eq!(bench.stage_of(window), Some(stage), "the stage kept");
    assert!(watched.calls() > settled + u64::from(SETTLING_IMAGES));
    let seen = watched.seen.locked();
    let replacing = usize::try_from(settled).unwrap_or(usize::MAX);
    let completes = seen
        .get(replacing..)
        .unwrap_or_default()
        .iter()
        .flat_map(|call| &call.taken)
        .filter(|(_, complete)| *complete)
        .count();
    assert_eq!(completes, 0, "no complete publication for the new graph");
    let most = period_at(STEPS_HZ).0
        / u64::from(FrameInterpolationSettings::DELAY_SLEW_FRACTION_DEFAULT)
        + ROUNDING_NS;
    let settling = usize::try_from(SETTLING_IMAGES).unwrap_or(usize::MAX);
    for pair in seen.get(settling..).unwrap_or_default().windows(2) {
        let [before, after] = pair else { continue };
        let (shown, passed) = (after.tau - before.tau, after.at - before.at);
        assert!(
            shown.abs_diff(passed) <= most,
            "{shown} ns shown for {passed} ns: {before:?}, {after:?}"
        );
    }
}

/// The head of an image that applies the settings, places the instant and feeds a consumer never
/// allocates: `MEASURED_IMAGES` images, their steps taken. Fault: a `Vec` made in the head.
#[test]
fn feeding_a_window_allocates_nothing() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    for _ in 0..SETTLING_IMAGES {
        bench.next_call(&watched);
    }
    watched.blind.store(true, Ordering::Release);
    let shared = bench.shared_of(window);
    shared.head_measured.store(true, Ordering::Release);
    let calls = watched.calls();
    while watched.calls() < calls + MEASURED_IMAGES {
        bench.next_call(&watched);
    }
    assert_eq!(shared.head_allocations.load(Ordering::Acquire), 0);
}

/// The panic of a consumer fails its image alone: said to the host as a fault of the head of the
/// image, never as a panic, which would suspend the head; the head runs at the next image, and
/// feeds the consumer again. Fault: the panic let out of the head (no run fails, the consumer is
/// never called again).
#[test]
fn a_consumer_panic_fails_its_image_alone() {
    let (mut bench, window, stage) = paced(&Setup::new(true), STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    let shared = bench.shared_of(window);
    bench.failures.0.clear();
    watched.panics.store(1, Ordering::Release);
    bench.next_call(&watched);
    assert!(
        matches!(
            bench.failures.0.as_slice(),
            [(
                RunOwner::Output(owner),
                RunOutcome::Failed {
                    node: "present.root",
                    origin: NodeOrigin::System,
                    code,
                },
            )] if *owner == stage && *code == crate::codes::CONSUMER_PANICKED
        ),
        "one run failed, by the fault of its head: {:?}",
        bench.failures.0
    );
    assert_eq!(consumer_faults(&bench, window), 1);
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 1);
    // Called at the images after it, which leave.
    bench.next_call(&watched);
    assert!(bench.presents_more(window, &shared, IMAGES));
    assert_eq!(bench.failures.0.len(), 1, "no run failed after it");
    assert_eq!(consumer_faults(&bench, window), 1);
}

/// The image a consumer panics at took its steps away from every consumer: the one at fault, and
/// the one after it, of the same key, never called. Both receive a complete publication after it.
/// Fault: the image lost said to its stage alone (what moved at that step stays where it was for
/// both).
#[test]
fn a_consumer_panic_costs_no_consumer_its_scene() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    let (_at_fault, first) = bench.inscribe(window, "scene");
    let (_after, second) = bench.inscribe(window, "scene");
    // Past the complete publications of the inscriptions.
    for _ in 0..SETTLING_IMAGES {
        bench.next_call(&first);
    }
    first.panics.store(1, Ordering::Release);
    let called = second.calls();
    bench.next_call(&first);
    assert_eq!(second.calls(), called, "the image stopped at the first");
    let before = [&first, &second].map(|watched| watched.seen.locked().len());
    let whole = |watched: &Watched, from: usize| {
        let seen = watched.seen.locked();
        seen.iter().skip(from).any(|call| call.whole)
    };
    for _ in 0..SETTLING_IMAGES {
        bench.next_call(&first);
    }
    assert!(whole(&first, before[0]), "the one at fault");
    assert!(whole(&second, before[1]), "the one never called");
}

/// A form on trial whose consumer panics three times in a row stays: it drew nothing, it is neither
/// rejected nor proved, and the first image that leaves proves it. The bound of the images lost is
/// raised above three, which reach the default one
/// (`a_consumer_that_always_panics_fails_its_output` holds it). Fault: `OutputOutcome::last` read
/// before `consumer_fault` (the images charged to the form, no fault of a consumer counted).
#[test]
fn a_consumer_that_panics_never_rejects_a_form() {
    let setup = Setup {
        trial_lost_images: Some(PANICS + 2),
        ..Setup::new(true)
    };
    let (mut bench, window, stage) = paced(&setup, STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    // Its first image lost by its own pass says it in force and on trial.
    let work = Arc::new(OtherWork::failing(1));
    bench.deposit_other(window, &work);
    let on_trial = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        bench.next_call(&watched);
        work.faults.load(Ordering::Acquire) == 0
    });
    assert!(on_trial, "the new form draws: {}", bench.status());
    let form = bench.form_of(window).number();
    watched.panics.store(PANICS, Ordering::Release);
    for _ in 0..PANICS {
        bench.next_call(&watched);
    }
    let facts = bench.graph_facts(window);
    assert_eq!(
        (facts.trial, facts.forms_rejected),
        (TrialState::OnTrial, 0),
        "{}",
        bench.status()
    );
    assert_eq!(consumer_faults(&bench, window), u64::from(PANICS));
    assert!(bench.proved(window), "{}", bench.status());
    assert_eq!(bench.form_of(window).number(), form, "the same form");
    assert_eq!(bench.graph_facts(window).forms_rejected, 0);
    let listed = bench.listed(window);
    assert_eq!((listed.restarts, listed.failure), (0, None));
    assert_eq!(bench.stage_of(window), Some(stage), "the stage kept");
}

/// A consumer that panics at every image fails its output by its own code, which starts again
/// within `present.output.max_restarts`, the consumer inscribed again each time, then stays failed,
/// each failure said; no form is rejected. Fault: the images lost by a consumer never counted
/// against the bound (the window asks images without end, nothing said).
#[test]
fn a_consumer_that_always_panics_fails_its_output() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    let mut listener = bench.listen(&["present.output_failed"]);
    let watched = Arc::new(Watched::default());
    watched.panics.store(ALL_FAIL, Ordering::Release);
    let (mut fed, mut leases, mut heard) = (None, Vec::new(), Vec::new());
    let mut rejected = 0;
    let failed = bench.until(|bench| {
        // As a module that follows the outputs: its consumer on each stage added.
        let stage = bench.output_of(window).and_then(|(stage, _)| stage);
        if stage.is_some() && stage != fed {
            leases.push(bench.deposit_consumer(window, "scene", &watched));
            fed = stage;
        }
        if bench.graph_of(window).is_some() {
            rejected += bench.graph_facts(window).forms_rejected;
        }
        heard.extend(bench.heard(&mut listener));
        heard
            .iter()
            .any(|(_, words)| of_window(window, words) && words[5] == 0)
    });
    assert!(
        failed,
        "failed past its bound: {heard:?} {}",
        bench.status()
    );
    let bound = crate::settings::PresentOutputSettings::default().max_restarts;
    assert_eq!(
        heard.len(),
        usize::try_from(bound + 1).unwrap_or(usize::MAX),
        "each failure said, not one more: {heard:?}"
    );
    let listed = bench.listed(window);
    assert_eq!(listed.state, "failed");
    assert_eq!(
        listed.failure.as_deref(),
        Some(crate::codes::CONSUMER_PANICKED.as_str())
    );
    assert_eq!(rejected, 0, "no form is at fault");
    let lost =
        u64::from(t3dd_render_graph::settings::RenderGraphTrialSettings::default().lost_images);
    assert_eq!(
        listed.consumer_faults,
        lost * u64::from(bound + 1),
        "the images of the bound at each start, never one more"
    );
}

/// An output its consumer fails, started again with its thread kept, runs healthy, then fails again:
/// the restarts count from nothing. Fault: the start noted with its thread alone (failures an hour
/// apart add up, until the window stays failed).
#[test]
fn failures_apart_never_add_up() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    bench.change_setting(
        crate::settings::PresentOutputSettings::HEALTHY_RUN_MS_NAME,
        SettingValue::Unsigned(HEALTHY_RUN_MS),
    );
    let mut leases = Vec::new();
    for restarts in 1..=2 {
        let watched = Arc::new(Watched::default());
        watched.panics.store(ALL_FAIL, Ordering::Release);
        leases.push(bench.deposit_consumer(window, "scene", &watched));
        let again = bench.until(|bench| {
            bench.listed(window).restarts == restarts && bench.stage_of(window).is_some()
        });
        assert!(again, "started again: {}", bench.status());
        assert_eq!(
            bench.status_now(window).restarts_counted,
            1,
            "a healthy run before each failure"
        );
        assert!(bench.proved(window), "{}", bench.status());
        thread::sleep(Duration::from_millis(HEALTHY_RUN_MS));
    }
}

/// Two windows of one device whose consumers share a key: each step goes to one of them alone, the
/// other finds it taken already. Fault: one key per window (each step given twice).
#[test]
fn two_windows_share_one_key() {
    let (mut bench, first, _) = paced(&Setup::new(true), STEPS_HZ);
    let second = bench.window();
    assert!(bench.stage_added(second).is_some(), "{}", bench.status());
    let (_of_first, one) = bench.inscribe(first, "scene");
    let (_of_second, other) = bench.inscribe(second, "scene");
    let steps = |watched: &Watched, already: bool| -> Vec<u64> {
        let seen = watched.seen.locked();
        if already {
            seen.iter().flat_map(|call| call.already.clone()).collect()
        } else {
            seen.iter()
                .flat_map(|call| call.taken.iter().map(|(tick, _)| *tick))
                .collect()
        }
    };
    let shared = bench.until(|_| {
        steps(&one, true).len() + steps(&other, true).len()
            >= usize::try_from(IMAGES).unwrap_or(usize::MAX)
    });
    assert!(shared, "steps taken already: {}", bench.status());
    let taken = steps(&one, false);
    for tick in steps(&other, false) {
        assert!(!taken.contains(&tick), "the step {tick} given twice");
    }
}

/// A consumer whose lease is dropped leaves, its window presenting on; inscribed again on the same
/// stage, it receives a complete publication first. Fault: the consumer kept past its lease; the
/// changes alone given to the one that comes back.
#[test]
fn a_consumer_leaves_and_comes_back_without_the_window() {
    let (mut bench, window, stage) = paced(&Setup::new(true), STEPS_HZ);
    let (lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    drop(lease);
    assert!(
        bench.until(|_| watched.dropped.load(Ordering::Acquire)),
        "the consumer taken out"
    );
    let calls = watched.calls();
    let shared = bench.shared_of(window);
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "the window presents on"
    );
    assert_eq!(watched.calls(), calls, "no call after it left");
    let (_lease, again) = bench.inscribe(window, "scene");
    let received = bench.first_steps(&again);
    assert_eq!(
        received.taken.first().map(|(_, complete)| *complete),
        Some(true),
        "a complete publication first: {received:?}"
    );
    assert_eq!(bench.stage_of(window), Some(stage), "the stage kept");
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
}

/// A window made larger keeps its stage and its consumer: each image feeds it once, before, during
/// and after the resizes, and what is shown never goes back. Fault: the stage added again as the
/// output is made again (the consumer gone with the first).
#[test]
fn a_window_resized_keeps_its_consumer() {
    let (mut bench, window, stage) = paced(&Setup::new(true), STEPS_HZ);
    let (mut lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    let shared = bench.shared_of(window);
    let (rendered, calls) = (
        OutputCounters::read(&shared.counters.rendered),
        watched.calls(),
    );
    for times in [2, 1] {
        let _ = bench.timed_resize(window, &shared, SIZE.map(|side| side * times));
        bench.settle();
        bench.next_call(&watched);
    }
    assert_eq!(
        OutputCounters::read(&shared.counters.rendered) - rendered,
        watched.calls() - calls,
        "one call per image"
    );
    assert_eq!(lease.state(), ConsumerState::Added, "the consumer kept");
    assert_eq!(bench.stage_of(window), Some(stage), "the stage kept");
    let seen = watched.seen.locked();
    assert!(
        seen.windows(2)
            .all(|pair| matches!(pair, [before, after] if after.tau >= before.tau)),
        "never back: {seen:?}"
    );
}

/// A window hidden calls no consumer while the simulation goes on; shown again, its consumer
/// receives a complete publication first: nothing was kept for it. Fault: the changes alone given
/// on the return (what moved while hidden stays where it was).
#[test]
fn a_hidden_window_feeds_no_consumer_then_the_whole_scene() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    let (_lease, watched) = bench.inscribe(window, "scene");
    bench.next_steps(&watched);
    let entry = bench.entry_of(window);
    entry.hide_for_tests(true);
    // The image under way as the window was hidden ends.
    bench.cycle();
    bench.settle();
    let calls = watched.calls();
    for _ in 0..SETTLING_IMAGES {
        bench.play_image(&watched);
    }
    assert_eq!(watched.calls(), calls, "no call while hidden");
    entry.hide_for_tests(false);
    let received = bench.next_steps(&watched);
    assert_eq!(
        received.taken.first().map(|(_, complete)| *complete),
        Some(true),
        "a complete publication first: {received:?}"
    );
}

/// `present` stopped takes its stage and the consumers of it away; started again, the consumer
/// inscribed on the new stage receives a complete publication first. Fault: the consumer kept past
/// its stage; the changes alone given on the new one.
#[test]
fn a_reload_of_present_drops_the_consumer_and_feeds_the_next_whole() {
    let (mut bench, window, _) = paced(&Setup::new(true), STEPS_HZ);
    let (lease, watched) = bench.inscribe(window, "scene");
    bench.next_call(&watched);
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    assert!(
        bench.until(|_| watched.dropped.load(Ordering::Acquire)),
        "the consumer gone with its stage"
    );
    drop(lease);
    bench.switch_present(SwitchSense::On, ModuleState::On);
    assert!(bench.stage_added(window).is_some(), "{}", bench.status());
    let (_lease, again) = bench.inscribe(window, "scene");
    let received = bench.first_steps(&again);
    assert_eq!(
        received.taken.first().map(|(_, complete)| *complete),
        Some(true),
        "a complete publication first: {received:?}"
    );
}

/// A module of the tests that follows the outputs of `present`, as one that draws for the windows
/// does.
struct Follower {
    /// Its points of service.
    serves: AtomicU32,
    /// The lease of its follow, which the test may drop.
    follow: Mutex<Option<OutputFollow>>,
    /// Whether the test dropped it: the module follows no more.
    left: AtomicBool,
}

impl Follower {
    const fn new() -> Self {
        Self {
            serves: AtomicU32::new(0),
            follow: Mutex::new(None),
            left: AtomicBool::new(false),
        }
    }

    /// Its points of service so far.
    fn serves(&self) -> u32 {
        self.serves.load(Ordering::Acquire)
    }
}

/// One life of a follower.
struct Following {
    follower: &'static Follower,
    service: ServiceRequester,
}

impl ModuleDefinition for &'static Follower {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Following {
            follower: self,
            service: context.opener().service_requester(),
        }))
    }
}

impl PreparedModule for Following {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        self.service.request();
        Ok(self)
    }
}

impl RunningModule for Following {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        self.follower.serves.fetch_add(1, Ordering::AcqRel);
        let mut follow = self.follower.follow.locked();
        if follow.is_none()
            && !self.follower.left.load(Ordering::Acquire)
            && let Some(present) = crate::module::present_outputs(ctx.world)
        {
            *follow = Some(present.follow_outputs(self.service.clone()));
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        *self.follower.follow.locked() = None;
    }
}

static FIRST_FOLLOWER: Follower = Follower::new();
static SECOND_FOLLOWER: Follower = Follower::new();
static FIRST_MODULE: &Follower = &FIRST_FOLLOWER;
static SECOND_MODULE: &Follower = &SECOND_FOLLOWER;
static PRESENT_FIRST: PresentModule = PresentModule::new(
    ModuleName("test_follower_first"),
    &[crate::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &FIRST_MODULE,
);
static PRESENT_SECOND: PresentModule = PresentModule::new(
    ModuleName("test_follower_second"),
    &[crate::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &SECOND_MODULE,
);

/// The two followers.
static FOLLOWERS: [&PresentModule; 2] = [&PRESENT_FIRST, &PRESENT_SECOND];

/// Two modules follow the outputs: a window opened asks the service of both; the lease of one
/// dropped, the next window asks the other alone. Faults: one place for the last follower given
/// (the first never told); the follower kept past its lease.
#[test]
fn every_follower_hears_of_a_new_output() {
    let mut bench = Bench::of(&Setup {
        more: &FOLLOWERS,
        ..Setup::new(true)
    });
    let present = bench.present_shared();
    assert!(
        bench.until(|_| present.followers_count() == 2),
        "both follow"
    );
    // What each asked itself, and the ask of its follow, served.
    for _ in 0..STILL_CYCLES {
        bench.serve();
    }
    let serves = || (FIRST_FOLLOWER.serves(), SECOND_FOLLOWER.serves());
    let before = serves();
    bench.serve();
    assert_eq!(serves(), before, "nothing asked while no output changes");
    let window = bench.window();
    assert!(bench.stage_added(window).is_some(), "{}", bench.status());
    assert!(
        bench.until(|_| {
            let now = serves();
            now.0 > before.0 && now.1 > before.1
        }),
        "both told of the output: {before:?}, {:?}",
        serves()
    );
    SECOND_FOLLOWER.left.store(true, Ordering::Release);
    let lease = SECOND_FOLLOWER.follow.locked().take();
    assert!(lease.is_some(), "the lease of the second");
    drop(lease);
    assert_eq!(present.followers_count(), 1, "the second left the list");
    // What was asked of it before it left, served.
    for _ in 0..STILL_CYCLES {
        bench.serve();
    }
    let before = serves();
    let other = bench.window();
    assert!(bench.stage_added(other).is_some(), "{}", bench.status());
    assert!(
        bench.until(|_| serves().0 > before.0),
        "the first told again"
    );
    assert_eq!(serves().1, before.1, "the second never asked again");
}
