//! Criterion C-2 for a slot taken late — never taken before, away while the marks of the reserve
//! rose, or added to the ring —: no step allocates for it, on any thread. A program
//! of its own: it counts the allocations of the whole process, the steps running on the workers.
//! Run without the standard harness, its tests one after the other on the main thread
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md`), so that nothing else allocates
//! while a window is open: the harness allocates at the end of a test (its line written, its thread
//! gone, the next started), after that test let go of its turn, which a loaded machine may delay
//! into the window of the next.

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
/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::process::ExitCode;
use std::sync::Arc;

use l2_common::settings::TrialSettings;
use l2_common::{Rig, TestStage, graph_of, within_alone};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::test_support::{Lift, held_while, name_key};
use t3dd_base::{NameKey, Nanos, TrackId};
use t3dd_ecs::query::RowsChanged;
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, ComponentSet, DeferredWriter, EcsError, Query, ReflectedValues, ResourceRead,
    TypeRegistry, World, component_set, system,
};
use t3dd_frame::clock::SimClock;
use t3dd_frame::conductor::{
    FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
use t3dd_frame::publish::{ChannelOut, ChannelValue, DISPLAY_SET_TYPES, flags};
use t3dd_frame::ring::FrameRing;
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::PUBLISH_SETS;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate};
use t3dd_math::WorldPosition;
use t3dd_reflect::Reflect;
use t3dd_tasks::ExclusiveOutcome;

t3dd_alloc::install_counting_allocator!();

/// Runs the tests of the program one after the other on the main thread, as the arguments choose
/// them.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[
        (
            "a_slot_first_taken_late_allocates_nothing",
            a_slot_first_taken_late_allocates_nothing,
        ),
        (
            "deep_backlogs_in_a_row_allocate_nothing",
            deep_backlogs_in_a_row_allocate_nothing,
        ),
        (
            "the_lanes_of_a_long_delay_come_back_to_the_reserve",
            the_lanes_of_a_long_delay_come_back_to_the_reserve,
        ),
        (
            "slots_a_join_emptied_allocate_nothing_after_the_delay",
            slots_a_join_emptied_allocate_nothing_after_the_delay,
        ),
        (
            "two_views_late_at_once_allocate_nothing",
            two_views_late_at_once_allocate_nothing,
        ),
        (
            "what_a_delay_adds_to_a_step_allocates_nothing",
            what_a_delay_adds_to_a_step_allocates_nothing,
        ),
        (
            "slots_away_while_the_marks_rose_allocate_nothing",
            slots_away_while_the_marks_rose_allocate_nothing,
        ),
        (
            "a_slot_added_with_a_stage_allocates_nothing",
            a_slot_added_with_a_stage_allocates_nothing,
        ),
        (
            "a_track_served_at_a_place_past_the_limit_allocates_nothing",
            a_track_served_at_a_place_past_the_limit_allocates_nothing,
        ),
        (
            "a_record_written_in_play_allocates_nothing",
            a_record_written_in_play_allocates_nothing,
        ),
    ])
}

/// Fixed (test): the entities of the world, each moved at every step.
const MOVERS: u32 = 32;

/// Fixed (test): the slots of the ring: the two the calm play goes round, the one no step took
/// before the stage is late, and the last free one, which the ring spares.
const SLOTS: usize = 4;

/// Moves every entity at every step, so that each step publishes as many records.
#[system(module = "late_slot_test", always)]
fn drift(mut rows: Query<'_, &mut Placement>) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        let mut placements = view.split();
        placements.write_tracked(|placement| {
            let [x, y, z] = placement.position.to_array();
            Placement {
                position: WorldPosition::from_array([x + 1.0, y, z]),
                ..*placement
            }
        });
    })
}

/// The step an entity of a scene of births and ends goes at.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "late_slot_test.span")]
struct Span {
    ends_at: u64,
}

/// The place of an entity among those that move in turn.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "late_slot_test.turn")]
struct Turn {
    rank: u64,
}

static TYPES: ComponentSet = component_set!(late_slot_test: Span, Turn);

/// Fixed (test): the entities born at each step, and those that end at it.
const BORN: u64 = 8;

/// Fixed (test): the steps an entity lives. They are still: a step publishes those born and those
/// that end, 16 records at most, a room the ends of two steps more pass.
const LIFE: u64 = 6;

/// Fixed (test): the steps of a delay longer than the reserve holds.
const LONGER: u64 = 12;

/// Fixed (test): the most bytes the first such delay may make: what its steps say, 16 records of
/// 64 bytes a step, in each of the three slots that say it again at once (`SLOTS` less the one the
/// image reads). The reserve made again takes far more.
const LONGER_BYTES: u64 = 3 * 64 * 2 * BORN * LONGER;

/// The ends the images read.
static ENDS_READ: AtomicU64 = AtomicU64::new(0);

/// Fixed (test): the steps between two moves of an entity that moves in turn, the entities that move
/// at each step, and the steps at the start that add as many. A step publishes 16 records at most,
/// those added and those that move: the entities three steps moved pass that room.
const TURNS: u64 = 8;

/// `BORN` entities born at every step. Without a query, which would leave out the steps of a world
/// that holds none.
#[system(
    module = "late_slot_test",
    always,
    touches(Placement, GlobalPlacement, Span),
    destroys_with()
)]
fn bear(clock: ResourceRead<'_, SimClock>, deferred: &mut DeferredWriter<'_>) {
    let span = Span {
        ends_at: clock.tick.0 + LIFE,
    };
    for _ in 0..BORN {
        let _born = deferred.create(&mut ReflectedValues(&[
            (Placement::DECL, &Placement::default()),
            (GlobalPlacement::DECL, &GlobalPlacement::default()),
            (Span::DECL, &span),
        ]));
    }
}

/// Ends each entity whose span is over.
#[system(
    module = "late_slot_test",
    always,
    touches(),
    destroys_with(Placement, GlobalPlacement, Span)
)]
fn expire(
    clock: ResourceRead<'_, SimClock>,
    mut rows: Query<'_, &Span>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let now = clock.tick.0;
    rows.for_each_chunk(|view| {
        for ((_, entity), span) in view.rows().zip(view.split()) {
            if span.ends_at <= now {
                deferred.destroy(entity);
            }
        }
    })
}

/// Moves the entities whose turn it is.
#[system(module = "late_slot_test", always)]
fn take_turns(
    clock: ResourceRead<'_, SimClock>,
    mut rows: Query<'_, (&Turn, &mut Placement)>,
) -> Result<(), EcsError> {
    let turn = clock.tick.0 % TURNS;
    rows.for_each_chunk(|view| {
        let (turns, mut placements) = view.split();
        placements.write_tracked_with(turns, |placement, of| {
            let [x, y, z] = placement.position.to_array();
            let step = if of.rank == turn { 1.0 } else { 0.0 };
            Placement {
                position: WorldPosition::from_array([x + step, y, z]),
                ..*placement
            }
        });
    })
}

/// A channel of a module: a head per step, and the first coordinate of each entity that moved.
struct Heights;

impl ChannelValue for Heights {
    type Value = f64;
    const NAME: NameKey = match NameKey::new("late_slot_test_heights") {
        Ok(name) => name,
        Err(_) => panic!("the name of the channel of the tests"),
    };
    const ACCOUNT: &'static str = "late_slot_test.heights";
    const MOST_PER_ROW: u32 = 1;
    const PER_REMOVAL: u32 = 0;
    const HEAD: u32 = 1;
}

/// Writes the channel at every step: its head, and each entity that moved.
#[system(module = "late_slot_test", phase = "publish")]
fn write_heights(
    mut rows: Query<'_, &GlobalPlacement, RowsChanged<GlobalPlacement>>,
    mut out: ChannelOut<'_, Heights>,
) -> Result<(), EcsError> {
    out.head(|fill| fill.push(0.0));
    rows.for_each_run(|view| {
        let block = view.block();
        let placed = view.split();
        out.fill(block, |fill| {
            for global in placed {
                let [x, _, _] = global.position.to_array();
                fill.push(x);
            }
        });
    })
}

/// While set, the steps write the channel `Rare`: a channel a long delay writes for the first time.
static RARE_WRITTEN: AtomicBool = AtomicBool::new(false);

/// A channel of a module written in some steps only: a head per step.
struct Rare;

impl ChannelValue for Rare {
    type Value = f64;
    const NAME: NameKey = match NameKey::new("late_slot_test_rare") {
        Ok(name) => name,
        Err(_) => panic!("the name of the rare channel of the tests"),
    };
    const ACCOUNT: &'static str = "late_slot_test.rare";
    const MOST_PER_ROW: u32 = 1;
    const PER_REMOVAL: u32 = 0;
    const HEAD: u32 = 1;
}

/// Writes the channel `Rare` while `RARE_WRITTEN` is set: its head, and each entity that moved.
#[system(module = "late_slot_test", phase = "publish")]
fn write_rare(
    mut rows: Query<'_, &GlobalPlacement, RowsChanged<GlobalPlacement>>,
    mut out: ChannelOut<'_, Rare>,
) -> Result<(), EcsError> {
    if !RARE_WRITTEN.load(Ordering::Acquire) {
        return Ok(());
    }
    out.head(|fill| fill.push(1.0));
    rows.for_each_run(|view| {
        let block = view.block();
        let placed = view.split();
        out.fill(block, |fill| {
            for global in placed {
                let [_, y, _] = global.position.to_array();
                fill.push(y);
            }
        });
    })
}

/// Makes `count` movers in `world`.
fn add_movers(world: &mut World, count: u32) {
    for rank in 0..count {
        let placed = Placement {
            position: WorldPosition::from_array([0.0, f64::from(rank), 0.0]),
            ..Placement::default()
        };
        let made = world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placed),
            (GlobalPlacement::DECL, &GlobalPlacement::default()),
        ]));
        assert!(made.is_ok(), "an entity of the scene");
    }
}

/// The world of the test, its movers made.
fn scene() -> World {
    let mut world = empty_scene();
    add_movers(&mut world, MOVERS);
    world
}

/// Adds to `world` an entity of each turn.
fn add_in_turn(world: &mut World) {
    for rank in 0..TURNS {
        let made = world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &Placement::default()),
            (GlobalPlacement::DECL, &GlobalPlacement::default()),
            (Turn::DECL, &Turn { rank }),
        ]));
        assert!(made.is_ok(), "an entity of the scene");
    }
}

/// The world of the tests, without an entity.
fn empty_scene() -> World {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
    let sets: Vec<_> = PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = TrialSettings::of(&sets);
    let copies = registry.track_born(TrackId::MAIN, "late_slot_world");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    world
}

/// A track of moving entities, its ring, and a stage that draws it.
struct Trial {
    rig: Rig,
    track: TrackId,
    start: Nanos,
    /// While set, the stage is late: it asks for no image, and its slots wait.
    stalled: Arc<AtomicBool>,
    /// The images drawn.
    images: Arc<AtomicU64>,
    /// The next step to play.
    step: u64,
}

impl Trial {
    /// The trial, its ring of `slots` slots.
    fn new(slots: usize) -> Self {
        Self::under(&Self::of_slots(slots), &[StepSystem::core(&DRIFT)], false)
    }

    /// The trial, its ring of `slots` slots, whose steps write the channel `Heights` too, its
    /// stage shown every step when `every_step`.
    fn with_channel(slots: usize, every_step: bool) -> Self {
        let systems = [StepSystem::core(&DRIFT), StepSystem::core(&WRITE_HEIGHTS)];
        Self::under(&Self::of_slots(slots), &systems, every_step)
    }

    /// The settings of a ring of `slots` slots.
    fn of_slots(slots: usize) -> FrameSettings {
        FrameSettings {
            pipeline_slots: slots,
            ..FrameSettings::default()
        }
    }

    /// The trial, its conductor under `settings`, its track played by `systems`, its stage shown
    /// every step when `every_step`.
    fn under(settings: &FrameSettings, systems: &[StepSystem], every_step: bool) -> Self {
        Self::of_world(settings, systems, every_step, scene())
    }

    /// `under`, its track playing `world`.
    fn of_world(
        settings: &FrameSettings,
        systems: &[StepSystem],
        every_step: bool,
        world: World,
    ) -> Self {
        let mut rig = Rig::new(2, settings);
        let service = trial::idle(&rig);
        let board = rig.conductor.output_board();
        let (track, _) = trial::add_track_in(
            &mut rig,
            "late_slot.track",
            StepTemplate::ordinary().with_channels(board),
            systems,
            false,
            service,
            world,
        );
        let start = rig.conductor.time();
        let (stalled, images) = add_view(&mut rig, "late_slot_view", start, false, every_step);
        Self {
            rig,
            track,
            start,
            stalled,
            images,
            step: 0,
        }
    }

    /// Plays `steps` steps: the fewest slots free after one of them.
    fn play(&mut self, steps: u64) -> usize {
        let mut least = usize::MAX;
        for _ in 0..steps {
            trial::play(&mut self.rig, self.start, self.step..self.step + 1);
            self.step += 1;
            least = least.min(self.free());
        }
        least
    }

    /// The slots free now.
    fn free(&self) -> usize {
        self.rig
            .conductor
            .ring(self.track)
            .map_or(0, FrameRing::free_slots)
    }

    fn stall(&self, late: bool) {
        self.stalled.store(late, Ordering::Release);
    }
}

/// Adds a stage whose images are counted only — the probe of the shared stages lists each image
/// it sees —, late from the start when `late`, shown every step when `every_step`: what makes it late, and
/// its images.
fn add_view(
    rig: &mut Rig,
    name: &str,
    start: Nanos,
    late: bool,
    every_step: bool,
) -> (Arc<AtomicBool>, Arc<AtomicU64>) {
    let images = Arc::new(AtomicU64::new(0));
    let seen = Arc::clone(&images);
    let graph = graph_of(&rig.scheduler, "late_slot.image", move |_, input| {
        let image = l2_common::image(input);
        image.apply_settings();
        let steps = image.taken.iter().flat_map(|slot| slot.steps());
        let records = steps.flat_map(|step| step.transforms.iter().flat_map(|lane| lane.iter()));
        let ends = records.filter(|record| record.has(flags::VANISHED)).count();
        ENDS_READ.fetch_add(u64::try_from(ends).unwrap_or(u64::MAX), Ordering::AcqRel);
        seen.fetch_add(1, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    });
    let mut stage = TestStage::new(graph, 120, start);
    stage.every_step = every_step;
    let stalled = Arc::clone(&stage.stalled);
    stalled.store(late, Ordering::Release);
    rig.add_stage(name_key(name), stage);
    (stalled, images)
}

/// The free slots are taken last in, first out: a calm warm-up goes round two slots only, and the
/// steps that find both waiting for a late stage take a third no step ever wrote. Nothing is
/// allocated then, on any thread, nor at the images after: the reserve made the part of that slot
/// when the marks rose.
fn a_slot_first_taken_late_allocates_nothing() {
    for with_channel in [false, true] {
        within_alone(move || {
            first_taken_late(if with_channel {
                Trial::with_channel(SLOTS, false)
            } else {
                Trial::new(SLOTS)
            });
        });
    }
}

/// `a_slot_first_taken_late_allocates_nothing` in `trial`.
fn first_taken_late(mut trial: Trial) {
    let calm = trial.play(32);
    let drawn = trial.images.load(Ordering::Acquire);
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    trial.stall(true);
    let late = trial.play(4);
    trial.stall(false);
    trial.play(8);
    let allocated = window.allocated_bytes();
    assert!(
        late < calm,
        "the late stage took one more slot: {late} free at least, {calm} in the calm play"
    );
    assert!(
        trial.images.load(Ordering::Acquire) > drawn,
        "the stage drew again"
    );
    assert_eq!(allocated, 0, "bytes a slot first taken late allocated");
}

/// Fixed (test): the steps of a late stage, past the most steps a track keeps pending: each
/// backlog is as deep as a backlog may be.
const DEEPEST: u64 = 24;

/// Several backlogs as deep as they may be, one after the other, each in the slots the ring gives
/// it, the placements and a channel written at every step: no step allocates, the lanes of the
/// slots read before going back to the reserve; for the phase master alone, which shows every step,
/// and with a second stage, which may skip, late through all of them: the values of the channel wait
/// for it, every step, in a room that grew once, off the steps, at the first delay as long.
fn deep_backlogs_in_a_row_allocate_nothing() {
    for skipping in [false, true] {
        within_alone(move || {
            let mut trial = Trial::with_channel(SLOTS, true);
            let second = skipping.then(|| {
                let start = trial.start;
                add_view(&mut trial.rig, "late_slot_skipping", start, false, false)
            });
            let stall_second = |late: bool| {
                if let Some((stalled, _)) = &second {
                    stalled.store(late, Ordering::Release);
                }
            };
            trial.play(32);
            let delays = |trial: &mut Trial| {
                stall_second(true);
                for calm in [1, 2, 3, 1, 2, 3] {
                    trial.stall(true);
                    trial.play(DEEPEST);
                    trial.stall(false);
                    trial.play(calm);
                }
                stall_second(false);
                trial.play(3);
            };
            if skipping {
                // The room grows once, at the first delay as long.
                delays(&mut trial);
            }
            let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
            delays(&mut trial);
            let allocated = window.allocated_bytes();
            if let Some((_, images)) = &second {
                assert!(images.load(Ordering::Acquire) > 0, "the second stage drew");
            }
            assert_eq!(
                allocated, 0,
                "bytes deep backlogs in a row allocated, a stage that may skip: {skipping}"
            );
        });
    }
}

/// A long delay of a stage that may skip, beside the phase master that shows every step, a
/// channel written for the first time in its second half, past the steps a slot holds; the stage
/// catches up. The lanes of that delay went back to the reserve: a second delay as long, in the
/// free slots, allocates nothing, on any thread, nor at the images after.
fn the_lanes_of_a_long_delay_come_back_to_the_reserve() {
    within_alone(|| {
        let systems = [
            StepSystem::core(&DRIFT),
            StepSystem::core(&WRITE_HEIGHTS),
            StepSystem::core(&WRITE_RARE),
        ];
        let mut trial = Trial::under(&Trial::of_slots(SLOTS), &systems, true);
        let start = trial.start;
        let (stalled, images) = add_view(&mut trial.rig, "late_slot_long", start, false, false);
        let calm = trial.play(32);
        let delay = |trial: &mut Trial| {
            RARE_WRITTEN.store(false, Ordering::Release);
            stalled.store(true, Ordering::Release);
            let half = trial.play(DEEPEST / 2);
            RARE_WRITTEN.store(true, Ordering::Release);
            let late = trial.play(DEEPEST - DEEPEST / 2).min(half);
            stalled.store(false, Ordering::Release);
            trial.play(8);
            late
        };
        delay(&mut trial);
        let back = trial.free();
        assert!(
            back >= calm,
            "the slots of the first delay came back: {back} free, {calm} in the calm play"
        );
        let drawn = images.load(Ordering::Acquire);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        let late = delay(&mut trial);
        let allocated = window.allocated_bytes();
        RARE_WRITTEN.store(false, Ordering::Release);
        assert!(
            late < back,
            "the second delay took a free slot: {late} free at least, {back} before"
        );
        assert!(
            images.load(Ordering::Acquire) > drawn,
            "the stage that may skip drew again"
        );
        assert_eq!(allocated, 0, "bytes a second long delay allocated");
    });
}

/// A long delay of the only stage, which may skip: each slot that waits is joined into the oldest,
/// and goes back free with no lane left. The calm steps after it take those slots, no stage late:
/// they write in them and allocate nothing, on any thread, nor at the images after.
fn slots_a_join_emptied_allocate_nothing_after_the_delay() {
    for with_channel in [false, true] {
        within_alone(move || {
            let mut trial = if with_channel {
                Trial::with_channel(SLOTS, false)
            } else {
                Trial::new(SLOTS)
            };
            let calm = trial.play(32);
            trial.stall(true);
            let late = trial.play(DEEPEST);
            trial.stall(false);
            let drawn = trial.images.load(Ordering::Acquire);
            let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
            trial.play(32);
            let allocated = window.allocated_bytes();
            assert!(
                late < calm,
                "the delay took the slots: {late} free, {calm} calm"
            );
            assert!(
                trial.images.load(Ordering::Acquire) > drawn,
                "the stage drew again"
            );
            assert_eq!(
                allocated, 0,
                "bytes the slots a join emptied allocated, a channel: {with_channel}"
            );
        });
    }
}

/// Two stages that may skip, late at once beside the phase master that shows every step, as a
/// stall of the graphics card delays every window: each join finds its own room. A second delay
/// as long, whatever slots it falls in, allocates nothing, on any thread, nor at the images after.
fn two_views_late_at_once_allocate_nothing() {
    within_alone(|| {
        let mut trial = Trial::with_channel(SLOTS, true);
        let start = trial.start;
        let views = [
            add_view(&mut trial.rig, "late_slot_first", start, false, false),
            add_view(&mut trial.rig, "late_slot_second", start, false, false),
        ];
        let stall = |late: bool| {
            for (stalled, _) in &views {
                stalled.store(late, Ordering::Release);
            }
        };
        trial.play(32);
        let delay = |trial: &mut Trial| {
            stall(true);
            trial.play(DEEPEST);
            stall(false);
            trial.play(8);
        };
        // The room grows once, at the first delay as long.
        delay(&mut trial);
        let drawn: Vec<u64> = views
            .iter()
            .map(|(_, images)| images.load(Ordering::Acquire))
            .collect();
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        delay(&mut trial);
        let allocated = window.allocated_bytes();
        for ((_, images), before) in views.iter().zip(drawn) {
            assert!(
                images.load(Ordering::Acquire) > before,
                "each view drew again"
            );
        }
        assert_eq!(allocated, 0, "bytes a second delay of two views allocated");
    });
}

/// A step played for a late view says again what the steps the view missed said: each entity ended
/// since, and each that moved, not the same ones from one step to the next. It publishes more than
/// any step of a calm play, and allocates nothing, on any thread, nor at the images after: from the
/// first delay within the steps the reserve holds. A longer one makes the lanes of what it says
/// once, never the reserve again; the next as long allocates nothing.
fn what_a_delay_adds_to_a_step_allocates_nothing() {
    for ends in [true, false] {
        within_alone(move || {
            let turns = [StepSystem::core(&TAKE_TURNS)];
            let churn = [StepSystem::core(&BEAR), StepSystem::core(&EXPIRE)];
            let systems: &[StepSystem] = if ends { &churn } else { &turns };
            let settings = Trial::of_slots(SLOTS);
            let mut trial = Trial::of_world(&settings, systems, false, empty_scene());
            if !ends {
                // Added a few at a step: no step publishes them all.
                for _ in 0..TURNS {
                    add_in_turn(&mut trial.rig.home_lot(trial.track).world);
                    trial.play(1);
                }
            }
            trial.play(64);
            let drawn = trial.images.load(Ordering::Acquire);
            ENDS_READ.store(0, Ordering::Release);
            let bytes_of = |trial: &mut Trial, delays: &[u64]| {
                let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
                for &late in delays {
                    trial.stall(true);
                    trial.play(late);
                    trial.stall(false);
                    trial.play(8);
                }
                window.allocated_bytes()
            };
            let covered = bytes_of(&mut trial, &[3, 4, 6]);
            let longer = bytes_of(&mut trial, &[LONGER]);
            let again = bytes_of(&mut trial, &[LONGER, 3, LONGER]);
            assert!(
                trial.images.load(Ordering::Acquire) > drawn,
                "the stage drew again"
            );
            let read = ENDS_READ.load(Ordering::Acquire);
            assert!(
                read >= if ends { 60 * BORN } else { 0 },
                "the ends of every step reached the stage: {read}"
            );
            assert_eq!(
                (covered, again),
                (0, 0),
                "bytes the delays the reserve covers, then those as long as one before, allocated, \
                 entities that end: {ends}"
            );
            assert!(
                u64::try_from(longer).is_ok_and(|longer| longer <= LONGER_BYTES),
                "{longer} bytes made for the first longer delay, entities that end: {ends}"
            );
        });
    }
}

/// Slots that waited for a late stage while the marks rose come back with their older lanes: the
/// steps that take them then allocate nothing.
fn slots_away_while_the_marks_rose_allocate_nothing() {
    within_alone(|| {
        // Shown every step: its slots wait one by one.
        let mut trial = Trial::with_channel(SLOTS, true);
        trial.play(32);
        trial.stall(true);
        trial.play(3);
        // Every slot used so far waits; the world grows, and the steps raise the marks elsewhere.
        add_movers(&mut trial.rig.home_lot(trial.track).world, 8 * MOVERS);
        let held = trial.play(4);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        trial.stall(false);
        let back = trial.play(8);
        trial.stall(true);
        trial.play(3);
        trial.stall(false);
        trial.play(4);
        let allocated = window.allocated_bytes();
        assert!(held < back, "the slots came back: {held} free, then {back}");
        assert_eq!(allocated, 0, "bytes a slot back from a rise allocated");
    });
}

/// A stage added grows the ring by a slot, which the next lot takes first, before any lot comes
/// back: no step allocates for it.
fn a_slot_added_with_a_stage_allocates_nothing() {
    within_alone(|| {
        // The fewest slots, each taken by a step since the marks rose: no part is left.
        let mut trial = Trial::new(2);
        trial.play(32);
        trial.stall(true);
        trial.play(3);
        trial.stall(false);
        trial.play(4);
        let slots = |trial: &Trial| trial.rig.conductor.pipeline_slots(trial.track);
        let before = slots(&trial);
        let mut asked = 0;
        while slots(&trial) == before {
            let name = format!("late_slot_wall_{asked}");
            add_view(&mut trial.rig, &name, trial.start, true, false);
            asked += 1;
            assert!(asked < SLOTS, "the ring never grew");
        }
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        trial.play(1);
        assert_eq!(window.allocated_bytes(), 0, "bytes a slot added allocated");
    });
}

/// A facade that asks the removal of one track, and nothing else.
struct RemoveOnce {
    /// The track whose removal is still to ask.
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

/// A track at a place made past the limit, that of a track removed being still held, its every
/// lot of steps with a lot of service, whose head node gives the answers: once warm, nothing is
/// allocated, on any thread.
fn a_track_served_at_a_place_past_the_limit_allocates_nothing() {
    within_alone(|| {
        let settings = FrameSettings {
            tracks_initial: 2,
            tracks_limit: 2,
            ..FrameSettings::default()
        };
        let mut trial = Trial::under(&settings, &[StepSystem::core(&DRIFT)], false);
        let add = |trial: &mut Trial, name: &'static str| {
            let service = trial::service_graph(&trial.rig, ServiceTemplate::track());
            trial::add_track_in(
                &mut trial.rig,
                name,
                StepTemplate::ordinary(),
                &[StepSystem::core(&DRIFT)],
                false,
                service,
                scene(),
            )
            .0
        };
        let gone = add(&mut trial, "late_slot.gone");
        trial.play(2);
        let mut facade = RemoveOnce {
            asked: Some(gone),
            removed: false,
        };
        let now = trial.rig.conductor.time();
        l2_common::wait_for("the track removed", || {
            let Rig {
                conductor,
                scheduler,
                ..
            } = &mut trial.rig;
            l2_common::cycle_with(conductor, scheduler, &mut facade, now);
            facade.removed
        });
        let served = add(&mut trial, "late_slot.served");
        assert!(
            usize::from(served.to_raw()) >= settings.tracks_limit,
            "a place past the limit: {served}"
        );
        let play = |trial: &mut Trial, steps: u64| {
            for _ in 0..steps {
                trial.rig.ask_service(served);
                trial.play(1);
            }
        };
        play(&mut trial, 32);
        let lots = l2_common::service_lots(&trial.rig, served);
        let steps = trial.rig.conductor.track_steps(served);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        play(&mut trial, 16);
        assert_eq!(
            window.allocated_bytes(),
            0,
            "bytes a track served allocated"
        );
        assert!(l2_common::service_lots(&trial.rig, served) >= lots + 16);
        assert!(trial.rig.conductor.track_steps(served) > steps, "it plays");
    });
}

/// Fixed (test): the threads born while the track plays: with their rings, the tables of the drain
/// pass the room their first growth gave them.
const LATE_THREADS: usize = 20;

/// Fixed (test): the budget of the rings, far above theirs: a ring cut down says so by a record,
/// whose drain would take the new rings in before the window and hide the fault.
const LATE_RINGS_BYTES: u64 = 64 << 20;

/// The one site of the records of this program.
fn write_record() {
    t3dd_journal::journal!(info, "test.late_slot", "written while the track plays");
}

/// Threads born in play, then a record: the drain of the play, which takes their rings in,
/// allocates nothing, because each thread made the room of its ring. Fault seen failing: that
/// drain grew the table of the rings and the heap of their heads, in the images that followed the
/// record.
fn a_record_written_in_play_allocates_nothing() {
    within_alone(|| {
        t3dd_journal::apply_journal_settings(&t3dd_journal::JournalSettingsValues {
            rings_max_bytes: LATE_RINGS_BYTES,
            ..t3dd_journal::JournalSettingsValues::with_rules(
                LATE_RINGS_BYTES,
                t3dd_base::HostProfile::Development,
            )
        });
        write_record();
        let mut trial = Trial::with_channel(SLOTS, true);
        trial.play(32);
        t3dd_journal::test_support::drain_until_idle();
        let living = AtomicBool::new(false);
        let born = std::sync::Barrier::new(LATE_THREADS + 1);
        std::thread::scope(|scope| {
            // Lowered as it falls, a failure included: the threads end before the scope waits.
            let _living = Lift::holding(&living);
            for _ in 0..LATE_THREADS {
                scope.spawn(|| {
                    assert!(t3dd_journal::register_current_thread().is_ok());
                    born.wait();
                    held_while(&living);
                });
            }
            born.wait();
            trial.play(32);
            let mark = t3dd_journal::newest_sequence();
            let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
            write_record();
            l2_common::wait_for("the record drained in play", || {
                trial.play(1);
                t3dd_journal::newest_sequence() > mark
            });
            assert_eq!(
                window.allocated_bytes(),
                0,
                "bytes a record written in play allocated"
            );
        });
    });
}
