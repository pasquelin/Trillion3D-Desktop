//! Criterion C-2 for a slot taken late — never taken before, away while the marks of the reserve
//! rose, or added to the ring —: no step allocates for it, on any thread. A program
//! of its own: it counts the allocations of the whole process, the steps running on the workers.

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

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use l2_common::settings::TrialSettings;
use l2_common::{Rig, TestStage, graph_of, within_alone};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::test_support::name_key;
use t3dd_base::{Nanos, TrackId};
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{Component, EcsError, Query, ReflectedValues, TypeRegistry, World, system};
use t3dd_frame::conductor::{
    FrameSettings, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
use t3dd_frame::publish::DISPLAY_SET_TYPES;
use t3dd_frame::ring::FrameRing;
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::PUBLISH_SETS;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate};
use t3dd_math::WorldPosition;
use t3dd_tasks::ExclusiveOutcome;

t3dd_alloc::install_counting_allocator!();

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
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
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
    add_movers(&mut world, MOVERS);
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
        Self::under(&FrameSettings {
            pipeline_slots: slots,
            ..FrameSettings::default()
        })
    }

    /// The trial, its conductor under `settings`.
    fn under(settings: &FrameSettings) -> Self {
        let mut rig = Rig::new(2, settings);
        let service = trial::idle(&rig);
        let (track, _) = trial::add_track_in(
            &mut rig,
            "late_slot.track",
            StepTemplate::ordinary(),
            &[StepSystem::core(&DRIFT)],
            false,
            service,
            scene(),
        );
        let start = rig.conductor.time();
        let (stalled, images) = add_view(&mut rig, "late_slot_view", start, false);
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
/// it sees —, late from the start when `late`: what makes it late, and its images.
fn add_view(
    rig: &mut Rig,
    name: &str,
    start: Nanos,
    late: bool,
) -> (Arc<AtomicBool>, Arc<AtomicU64>) {
    let images = Arc::new(AtomicU64::new(0));
    let seen = Arc::clone(&images);
    let graph = graph_of(&rig.scheduler, "late_slot.image", move |_, input| {
        l2_common::image(input).apply_settings();
        seen.fetch_add(1, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    });
    let stage = TestStage::new(graph, 120, start);
    let stalled = Arc::clone(&stage.stalled);
    stalled.store(late, Ordering::Release);
    rig.add_stage(name_key(name), stage);
    (stalled, images)
}

/// The free slots are taken last in, first out: a calm warm-up goes round two slots only, and the
/// steps that find both waiting for a late stage take a third no step ever wrote. Nothing is
/// allocated then, on any thread, nor at the images after: the reserve made the part of that slot
/// when the marks rose.
#[test]
fn a_slot_first_taken_late_allocates_nothing() {
    within_alone(|| {
        let mut trial = Trial::new(SLOTS);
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
    });
}

/// Slots that waited for a late stage while the marks rose come back with their older lanes: the
/// steps that take them then allocate nothing.
#[test]
fn slots_away_while_the_marks_rose_allocate_nothing() {
    within_alone(|| {
        let mut trial = Trial::new(SLOTS);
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
#[test]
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
            add_view(&mut trial.rig, &name, trial.start, true);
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
#[test]
fn a_track_served_at_a_place_past_the_limit_allocates_nothing() {
    within_alone(|| {
        let settings = FrameSettings {
            tracks_initial: 2,
            tracks_limit: 2,
            ..FrameSettings::default()
        };
        let mut trial = Trial::under(&settings);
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
