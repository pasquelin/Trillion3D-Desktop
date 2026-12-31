//! A window late on its track joins its recent state (`004-point-de-service-et-publication.md`
//! §3.9): the two last states of each entity are kept for it, never one per step; creations,
//! removals and the events of the channels all reach it, once, in their order; a stage that shows
//! every step receives each of them; and the steps never wait for it.

/// The host and the commands of the tests of the graph of a step, which its tracks use.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of the graph of a step, shared whole: this program adds a track only"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their scheduler, their conductor, their stages and their registry of settings only"
)]
mod l2_common;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own track through them"
)]
#[path = "l3_cases/trial.rs"]
mod trial;

use core::sync::atomic::{AtomicBool, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use l2_common::settings::TrialSettings;
use l2_common::{Rig, STEP_120, TestStage, TrimOnce, graph_of, within};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{NameKey, NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_ecs::query::RowsChanged;
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EntityHandle, Query, ReflectedValues, ResourceRead,
    TypeRegistry, World, component_set, system,
};
use t3dd_frame::clock::{ClockMode, SimClock};
use t3dd_frame::conductor::{
    FrameSettings, OutputId, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
use t3dd_frame::publish::{
    ChannelOut, ChannelValue, DISPLAY_SET_TYPES, PublishChannel, TransformRecord, flags,
};
use t3dd_frame::ring::{FrameRing, RingOrder};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::PUBLISH_SETS;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate};
use t3dd_math::WorldPosition;
use t3dd_reflect::Reflect;
use t3dd_tasks::ExclusiveOutcome;

/// When an entity of the scene moves: at the step `at` alone, or at every step for `ALWAYS`.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "late_view_test.mover")]
struct Mover {
    at: u64,
}

/// What an entity takes during a delay, which puts it in another group of memory.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "late_view_test.mark")]
struct Mark {
    value: u64,
}

static TYPES: ComponentSet = component_set!(late_view_test: Mover, Mark);

/// Fixed (test): the `at` of an entity that moves at every step.
const ALWAYS: u64 = u64::MAX;

/// Moves each entity whose step it is by a metre.
#[system(module = "late_view_test", always)]
fn advance(
    clock: ResourceRead<'_, SimClock>,
    mut rows: Query<'_, (&Mover, &mut Placement)>,
) -> Result<(), EcsError> {
    let tick = clock.tick.0;
    rows.for_each_chunk(|view| {
        let (movers, mut placements) = view.split();
        placements.write_tracked_with(movers, |placement, mover| {
            if mover.at != ALWAYS && mover.at != tick {
                return *placement;
            }
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x + 1.0, y, z]),
                ..*placement
            }
        });
    })
}

/// An event a step, whose value is the step.
struct Events;

impl ChannelValue for Events {
    type Value = u64;
    const NAME: NameKey = match NameKey::new("late_view_test_events") {
        Ok(name) => name,
        Err(_) => panic!("the name of the channel of the tests"),
    };
    const ACCOUNT: &'static str = "late_view_test.events";
    const MOST_PER_ROW: u32 = 1;
    const PER_REMOVAL: u32 = 0;
    const HEAD: u32 = 1;
}

#[system(module = "late_view_test", phase = "publish")]
fn tell(
    clock: ResourceRead<'_, SimClock>,
    _rows: Query<'_, &GlobalPlacement, RowsChanged<GlobalPlacement>>,
    mut out: ChannelOut<'_, Events>,
) {
    out.head(|fill| fill.push(clock.tick.0));
}

/// What a stage read, image after image.
#[derive(Default)]
struct Seen {
    rows: BTreeMap<u32, f64>,
    events: Vec<u64>,
    /// Each step read, and the records it held.
    steps: Vec<(u64, usize)>,
    /// The most records one image read.
    most: usize,
    gaps: usize,
}

struct View {
    output: OutputId,
    stalled: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
}

impl View {
    fn stall(&self, late: bool) {
        self.stalled.store(late, Ordering::Release);
    }

    fn rows(&self) -> BTreeMap<u32, f64> {
        self.seen.locked().rows.clone()
    }

    fn events(&self) -> Vec<u64> {
        self.seen.locked().events.clone()
    }

    fn ticks(&self) -> Vec<u64> {
        self.seen.locked().steps.iter().map(|step| step.0).collect()
    }

    /// The records of every step read, together.
    fn records(&self) -> usize {
        self.seen.locked().steps.iter().map(|step| step.1).sum()
    }

    /// The most bytes of placements one image read, and forgets it.
    fn take_most_bytes(&self) -> usize {
        core::mem::take(&mut self.seen.locked().most) * size_of::<TransformRecord>()
    }
}

/// The steps `0..steps`, each once in order.
fn whole(steps: u64) -> Vec<u64> {
    (0..steps).collect()
}

/// The memory accounts are those of the process: one trial at a time, so that a test reads its own.
static ALONE: Mutex<()> = Mutex::new(());

/// The bytes the publication holds, whatever slot or reserve they are in.
fn bytes_held() -> u64 {
    match t3dd_alloc::declare_account("frame.publish") {
        Ok(account) => account.stats().reserved_bytes,
        Err(error) => panic!("the account of the publication: {error}"),
    }
}

struct Trial {
    rig: Rig,
    track: TrackId,
    start: Nanos,
    events: PublishChannel<u64>,
    entities: Vec<EntityHandle>,
    step: u64,
    /// Last: the next trial starts once the tracks of this one are gone.
    _alone: MutexGuard<'static, ()>,
}

/// Fixed (test): the entities of a scene, besides those that move at one step alone.
const ENTITIES: u32 = 32;

/// Fixed (test): a delay of display no test reaches: the most the setting admits.
const NEVER_HIDDEN_MS: u32 = 600_000;

fn never_hidden() -> FrameSettings {
    FrameSettings {
        hidden_after_ms: NEVER_HIDDEN_MS,
        ..FrameSettings::default()
    }
}

impl Trial {
    /// A track whose entities move at the steps `movers` says, one each, and whose windows are
    /// never taken for hidden.
    fn new(movers: &[u64]) -> Self {
        Self::under(&never_hidden(), movers, false)
    }

    /// The same under `settings`; its lots of service trim its memory when `trims`.
    fn under(settings: &FrameSettings, movers: &[u64], trims: bool) -> Self {
        let alone = ALONE.locked();
        let mut types = TypeRegistry::new();
        types.declare(&SPATIAL_TYPES);
        types.declare_resources(&SPATIAL_RESOURCES);
        types.declare(&DISPLAY_SET_TYPES);
        types.declare(&TYPES);
        types.declare_resources(&STEP_RESOURCES);
        let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
        let sets: Vec<_> = PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
        let mut registry = TrialSettings::of(&sets);
        let copies = registry.track_born(TrackId::MAIN, "late_view_world");
        assert!(
            world
                .install_settings(copies, registry.decl_index())
                .is_ok()
        );
        let entities = movers.iter().map(|&at| make(&mut world, at)).collect();
        let mut rig = Rig::new(2, settings);
        let service = if trims {
            trial::service_graph(&rig, ServiceTemplate::track())
        } else {
            trial::idle(&rig)
        };
        let board = rig.conductor.output_board();
        let (track, _) = trial::add_track_in(
            &mut rig,
            "late_view.track",
            StepTemplate::ordinary().with_channels(board.clone()),
            &[StepSystem::core(&ADVANCE), StepSystem::core(&TELL)],
            false,
            service,
            world,
        );
        let Ok(events) = board
            .channels()
            .declare_value::<Events>(t3dd_base::ModuleName("late_view_test"))
        else {
            panic!("the channel of the events");
        };
        let start = rig.conductor.time();
        Self {
            rig,
            track,
            start,
            events,
            entities,
            step: 0,
            _alone: alone,
        }
    }

    /// Adds a stage of `hz` images a second, shown every step when `every_step`.
    fn view(&mut self, name: &str, hz: u32, every_step: bool) -> View {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (into, events) = (Arc::clone(&seen), self.events);
        let graph = graph_of(&self.rig.scheduler, "late_view.image", move |_, input| {
            let image = l2_common::image(input);
            image.apply_settings();
            let mut seen = into.locked();
            let mut read = 0;
            for slot in &image.taken {
                for step in slot.steps() {
                    if step.complete {
                        seen.rows.clear();
                    }
                    seen.gaps += usize::from(step.after_gap);
                    let mut records = 0;
                    for record in step.transforms.iter().flat_map(|lane| lane.iter()) {
                        records += 1;
                        if record.has(flags::VANISHED) {
                            seen.rows.remove(&record.instance);
                        } else {
                            let [x, _, _] = record.position().to_array();
                            seen.rows.insert(record.instance, x);
                        }
                    }
                    read += records;
                    seen.steps.push((step.clock.tick.0, records));
                    let said = slot.publication().channels().of_step(events, step.rank);
                    seen.events.extend(said.values());
                }
            }
            seen.most = seen.most.max(read);
            Ok(ExclusiveOutcome::Finish)
        });
        let mut stage = TestStage::new(graph, hz, self.start);
        stage.every_step = every_step;
        let stalled = Arc::clone(&stage.stalled);
        let output = self.rig.add_stage(name_key(name), stage);
        View {
            output,
            stalled,
            seen,
        }
    }

    fn now(&self) -> Nanos {
        self.start
            .saturating_add(NanoDuration(self.step * STEP_120))
    }

    fn play(&mut self, steps: u64) {
        trial::play(&mut self.rig, self.start, self.step..self.step + steps);
        self.step += steps;
    }

    /// Pauses the track, then draws until every stage read what is left for it.
    fn rest(&mut self) {
        let now = self.now();
        let _last = self.rig.sim_mut(self.track).pause(now);
        self.play(4);
    }

    fn world(&mut self) -> &mut World {
        &mut self.rig.home_lot(self.track).world
    }

    fn dropped(&self) -> u64 {
        self.rig.track_clock(self.track).dropped().ticks
    }
}

fn make(world: &mut World, at: u64) -> EntityHandle {
    let made = world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (GlobalPlacement::DECL, &GlobalPlacement::default()),
        (Mover::DECL, &Mover { at }),
    ]));
    made.unwrap_or_else(|error| panic!("an entity of the scene: {error}"))
}

/// The steps each entity of a scene moves at: some at every step, the others at one each, through
/// a delay of `delay` steps from the step `from`.
fn movers(from: u64, delay: u64) -> Vec<u64> {
    let mut movers = vec![ALWAYS; ENTITIES as usize];
    movers.extend(from..from + delay);
    movers
}

/// Fixed (test): the steps played before a delay.
const CALM: u64 = 12;

/// After a delay, however long, the window shows the state a stage never late shows; every event
/// reached it once, in its order; the steps never waited; and what it read then holds two states
/// of each entity, never one per step.
#[test]
fn a_late_window_joins_the_recent_state() {
    within(|| {
        let (mut most, mut held) = (Vec::new(), Vec::new());
        for delay in [20, 240] {
            let mut trial = Trial::new(&movers(CALM, 20));
            let window = trial.view("late_view_window", 120, false);
            let recorder = trial.view("late_view_recorder", 120, true);
            trial.play(CALM);
            let _ = window.take_most_bytes();
            window.stall(true);
            trial.play(delay);
            let read = recorder.ticks().len() as u64;
            assert!(read + 1 >= CALM + delay, "the recorder keeps up: {read}");
            held.push(bytes_held());
            window.stall(false);
            trial.play(6);
            trial.rest();
            let steps = CALM + delay + 6;
            assert_eq!(trial.dropped(), 0, "the steps never waited");
            assert_eq!(recorder.ticks(), whole(steps), "the recorder has each step");
            assert_eq!(recorder.events(), whole(steps));
            assert_eq!(
                window.rows(),
                recorder.rows(),
                "the state of a window in time"
            );
            assert_eq!(window.events(), whole(steps), "each event once, in order");
            assert!(window.seen.locked().gaps > 0, "steps left out, and said");
            assert!(trial.rig.conductor.steps_skipped(window.output) > Some(0));
            most.push(window.take_most_bytes());
        }
        let state = (ENTITIES as usize + 20) * size_of::<TransformRecord>();
        println!("bytes held by the publication after 20, then 240 steps late: {held:?}");
        assert!(
            held[1] <= held[0],
            "what is kept never follows the delay: {held:?}"
        );
        println!("bytes read after a delay of 20, then 240 steps: {most:?}; one state {state}");
        assert!(
            most.iter().all(|&bytes| bytes <= 2 * state),
            "two states whatever the delay: {most:?}, one state {state}"
        );
    });
}

/// The bytes of placements kept for a stage late by 4, then 8 steps, one that must show every
/// step: what a late window kept before it joined the recent state, one copy per step.
#[test]
fn a_stage_of_every_step_keeps_a_state_a_step() {
    within(|| {
        for delay in [4, 8] {
            let mut trial = Trial::new(&[ALWAYS; ENTITIES as usize]);
            let recorder = trial.view("late_view_recorder", 120, true);
            trial.play(CALM);
            let _ = recorder.take_most_bytes();
            recorder.stall(true);
            trial.play(delay);
            recorder.stall(false);
            trial.play(2);
            let bytes = recorder.take_most_bytes();
            let state = ENTITIES as usize * size_of::<TransformRecord>();
            println!("bytes kept for every step, {delay} steps late: {bytes}");
            assert!(bytes >= state * usize::try_from(delay).unwrap_or(usize::MAX));
        }
    });
}

/// An entity created then destroyed during the delay leaves nothing; one that only went to another
/// group of memory, one that left and one that came are as a stage never late shows them.
#[test]
fn what_changes_in_the_world_during_a_delay_reaches_the_window() {
    within(|| {
        let mut trial = Trial::new(&movers(CALM, 30));
        let window = trial.view("late_view_window", 120, false);
        let recorder = trial.view("late_view_recorder", 120, true);
        trial.play(CALM);
        window.stall(true);
        trial.play(5);
        let before = recorder.rows().len();
        let brief = make(trial.world(), ALWAYS);
        trial.play(5);
        assert_eq!(recorder.rows().len(), before + 1, "the recorder saw it");
        // To another group: one that moves at each step, one still for long.
        let (moving, still, gone) = (trial.entities[0], trial.entities[33], trial.entities[1]);
        for entity in [moving, still] {
            assert!(trial.world().insert_now(entity, Mark { value: 1 }).is_ok());
        }
        assert!(trial.world().destroy_now(brief).is_ok());
        assert!(trial.world().destroy_now(gone).is_ok());
        trial.play(5);
        let _come = make(trial.world(), CALM + 16);
        trial.play(10);
        window.stall(false);
        trial.play(4);
        trial.rest();
        assert_eq!(recorder.rows().len(), before);
        assert_eq!(window.rows(), recorder.rows());
        assert_eq!(window.events(), whole(CALM + 29));
        assert_eq!(recorder.ticks(), whole(CALM + 29));
    });
}

/// Three windows and a recorder, each at its pace: all come to the same state, each event once.
#[test]
fn windows_at_several_paces_each_join_the_state() {
    within(|| {
        let mut trial = Trial::new(&movers(CALM, 100));
        let recorder = trial.view("late_view_recorder", 120, true);
        let windows = [
            trial.view("late_view_fast", 120, false),
            trial.view("late_view_slow", 7, false),
            trial.view("late_view_middle", 40, false),
        ];
        trial.play(CALM + 120);
        trial.rest();
        // The slowest draws once more.
        trial.play(40);
        assert_eq!(recorder.ticks(), whole(CALM + 120));
        assert_eq!(trial.dropped(), 0);
        for window in &windows {
            assert_eq!(window.rows(), recorder.rows());
            assert_eq!(
                window.events(),
                recorder.events(),
                "each event once, in order"
            );
        }
    });
}

/// The memory of the track trimmed while a window is late: nothing it waits for is lost.
#[test]
fn a_trim_during_a_delay_loses_nothing() {
    within(|| {
        let mut trial = Trial::under(&never_hidden(), &movers(CALM, 40), true);
        let window = trial.view("late_view_window", 120, false);
        let recorder = trial.view("late_view_recorder", 120, true);
        trial.play(CALM);
        window.stall(true);
        for _ in 0..3 {
            trial.play(10);
            let now = trial.now();
            let mut facade = TrimOnce {
                track: Some(trial.track),
            };
            l2_common::wait_for("the lot that trims", || {
                let rig = &mut trial.rig;
                l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, now);
                facade.track.is_none() && rig.conductor.in_flight() == 0
            });
        }
        window.stall(false);
        trial.play(4);
        trial.rest();
        assert_eq!(window.rows(), recorder.rows());
        assert_eq!(window.events(), recorder.events());
        assert_eq!(recorder.ticks(), whole(CALM + 34));
    });
}

/// A facade that asks the removal of one track.
struct RemoveOnce {
    asked: Option<TrackId>,
    removed: bool,
}

impl ServiceSource for RemoveOnce {
    fn pending(&self, track: TrackId) -> ServiceDemand {
        if track == TrackId::MAIN && self.asked.is_some() {
            ServiceDemand::TRACKS
        } else {
            ServiceDemand::NONE
        }
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        let mut bundle = ServiceBundle::new(track, demand);
        if demand.contains(ServiceDemand::TRACKS) {
            bundle
                .removals
                .extend(self.asked.take().map(TrackRemoval::new));
        }
        bundle
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn track_removed(&mut self, _track: TrackId) {
        self.removed = true;
    }
}

/// A track removed while a window is late on it leaves with what waited, and the other goes on.
#[test]
fn a_track_leaves_while_a_window_is_late_on_it() {
    within(|| {
        let mut trial = Trial::new(&[ALWAYS; 4]);
        let mut types = TypeRegistry::new();
        types.declare_resources(&STEP_RESOURCES);
        let world = l2_common::world_of(&types, &l2_common::facts::test_rules());
        let service = trial::service_graph(&trial.rig, ServiceTemplate::track());
        let (gone, _) = trial::add_track_in(
            &mut trial.rig,
            "late_view.gone",
            StepTemplate::ordinary(),
            &[],
            false,
            service,
            world,
        );
        let window = trial.view("late_view_window", 120, false);
        trial.play(CALM);
        window.stall(true);
        trial.play(20);
        let mut facade = RemoveOnce {
            asked: Some(gone),
            removed: false,
        };
        let now = trial.now();
        l2_common::wait_for("the track removed", || {
            let rig = &mut trial.rig;
            l2_common::cycle_with(&mut rig.conductor, &rig.scheduler, &mut facade, now);
            facade.removed
        });
        assert!(trial.rig.conductor.ring(gone).is_none());
        trial.play(10);
        window.stall(false);
        trial.play(4);
        trial.rest();
        assert_eq!(window.events(), whole(CALM + 34));
    });
}

/// A window taken for hidden receives no past event, and the whole scene when it draws again.
#[test]
fn a_hidden_window_receives_the_whole_scene_back() {
    within(|| {
        let settings = FrameSettings {
            hidden_after_ms: 100,
            ..FrameSettings::default()
        };
        let mut trial = Trial::under(&settings, &movers(CALM, 60), false);
        let window = trial.view("late_view_window", 120, false);
        let recorder = trial.view("late_view_recorder", 120, true);
        trial.play(CALM);
        window.stall(true);
        trial.play(60);
        // The recorder is the first stage of the ring, the window the second.
        let ring = trial.rig.conductor.ring(trial.track);
        assert!(
            ring.is_some_and(|ring| !ring.has_for(1)),
            "nothing kept for it"
        );
        window.stall(false);
        trial.play(6);
        trial.rest();
        assert_eq!(window.rows(), recorder.rows(), "the whole scene");
        let (seen, told) = (window.events(), recorder.events());
        assert!(seen.len() + 30 < told.len(), "{} events", seen.len());
        assert!(seen.is_sorted_by(|a, b| a < b), "{seen:?}");
        assert_eq!(seen.last(), told.last());
    });
}

/// The records the steps publish, and the steps left out, by a window in time, then by one late
/// for `delay` steps during which one entity moves at each step.
fn records_published(delay: u64, late: bool) -> (usize, usize) {
    let moves: Vec<u64> = (CALM..CALM + delay).collect();
    let mut trial = Trial::new(&moves);
    let window = trial.view("late_view_window", 120, false);
    let recorder = trial.view("late_view_recorder", 120, true);
    trial.play(CALM);
    let before = recorder.records();
    window.stall(late);
    trial.play(delay);
    window.stall(false);
    trial.play(4);
    let gaps = window.seen.locked().gaps;
    (recorder.records() - before, gaps)
}

/// What a window in time costs: each change published once. What a late one costs: each step says
/// again what changed since the window last read.
#[test]
fn only_a_late_window_has_records_published_again() {
    within(|| {
        let delay = 24;
        let (in_time, gaps) = records_published(delay, false);
        assert_eq!(
            (in_time, gaps),
            (24, 0),
            "each change once, nothing left out"
        );
        let (late, gaps) = records_published(delay, true);
        println!("records published in {delay} steps: {in_time} in time, {late} late");
        assert!(gaps > 0);
        assert!(
            late > in_time,
            "the late window has its changes said again: {late}"
        );
        // At most the changes since the window last read, at each step.
        assert!(late <= 24 * 25 / 2 + 24, "{late}");
    });
}

/// A scene that stops moving publishes nothing more, however long the window stays late.
#[test]
fn a_still_scene_publishes_nothing_for_a_late_window() {
    within(|| {
        let mut trial = Trial::new(&movers(CALM, 10)[ENTITIES as usize..]);
        let window = trial.view("late_view_window", 120, false);
        let recorder = trial.view("late_view_recorder", 120, true);
        trial.play(CALM);
        window.stall(true);
        trial.play(12);
        let published = recorder.records();
        trial.play(40);
        assert_eq!(recorder.records(), published, "nothing said again");
        window.stall(false);
        trial.play(4);
        trial.rest();
        assert_eq!(window.rows(), recorder.rows());
    });
}

/// A track that enters lockstep, then leaves it, changes the order its slots pass the stages in:
/// each stage still reads each step once, in order.
#[test]
fn each_step_is_read_once_through_a_change_of_order() {
    within(|| {
        let mut trial = Trial::new(&movers(CALM, 60));
        let window = trial.view("late_view_window", 120, false);
        let recorder = trial.view("late_view_recorder", 120, true);
        trial.play(CALM);
        for mode in [
            ClockMode::Lockstep,
            ClockMode::Realtime,
            ClockMode::Lockstep,
            ClockMode::Realtime,
        ] {
            let now = trial.now();
            let track = trial.track;
            trial.rig.sim_mut(track).clock.set_mode(mode, now);
            trial.play(10);
        }
        let steps = recorder.ticks();
        assert_eq!(steps, whole(steps.len() as u64), "each step once, in order");
        assert!(steps.len() > 30, "{} steps", steps.len());
        let events = window.events();
        assert_eq!(
            events,
            whole(events.len() as u64),
            "each event once, in order"
        );
        assert!(events.len() + 3 >= steps.len());
    });
}

/// A value written by hand in a channel (`SlotChannels::lane_mut`) at each step of a delay: each
/// reaches the window once, in order, nothing publishing it again.
#[test]
fn a_value_written_by_hand_is_never_lost() {
    let rig = Rig::new(1, &FrameSettings::default());
    let board = rig.conductor.output_board();
    let channels = board.channels();
    let Ok(account) = t3dd_alloc::declare_account("test.frame.late_view") else {
        panic!("an account");
    };
    let Ok(sounds) = channels.declare::<u64>(
        name_key("sounds"),
        t3dd_base::ModuleName("frame_test"),
        account,
    ) else {
        panic!("a channel");
    };
    // One window alone, then one behind a stage that shows every step.
    for (order, stage) in [(RingOrder::new(1, 0), 0), (RingOrder::new(2, 1), 1)] {
        let Ok(mut ring) = FrameRing::new(TrackId::MAIN, 4, 8, order) else {
            panic!("a ring");
        };
        for step in 0..50 {
            let Some(mut slot) = ring.take_for_steps(TickIndex(step)) else {
                panic!("a slot at step {step}");
            };
            if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(sounds) {
                lane.push(step);
            }
            if slot.close_tick(SimClock::default()).is_err() {
                panic!("room for step {step}");
            }
            ring.publish(slot, &[]);
            if stage == 1 {
                read(&mut ring, 0, sounds);
            }
        }
        assert_eq!(read(&mut ring, stage, sounds), whole(50));
        assert_eq!(read(&mut ring, stage, sounds), Vec::<u64>::new());
    }
}

/// The values of `channel` the image of the stage of rank `stage` reads.
fn read(ring: &mut FrameRing, stage: u16, channel: PublishChannel<u64>) -> Vec<u64> {
    let mut taken = Vec::new();
    ring.take_for_image(stage, false, |slot| {
        taken.push(slot);
        Ok(())
    });
    let mut values = Vec::new();
    for slot in taken {
        for step in slot.steps() {
            let said = slot.publication().channels().of_step(channel, step.rank);
            values.extend(said.values());
        }
        ring.read_by(slot, stage, &[]);
    }
    values
}
