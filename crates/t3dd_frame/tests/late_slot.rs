//! Criterion C-2 for a slot first taken late: no step allocates for it, on any thread. A program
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

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use l2_common::settings::TrialSettings;
use l2_common::{Rig, TestStage, graph_of, within};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::TrackId;
use t3dd_base::test_support::name_key;
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{Component, EcsError, Query, ReflectedValues, TypeRegistry, World, system};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::publish::DISPLAY_SET_TYPES;
use t3dd_frame::ring::FrameRing;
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
    for rank in 0..MOVERS {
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
    world
}

/// The free slots are taken last in, first out: a calm warm-up goes round two slots only, and the
/// steps that find both waiting for a late stage take a third no step ever wrote. Nothing is
/// allocated then, on any thread, nor at the images after: the conductor made that slot ready to
/// the marks of the reserve when a lot came back, never the step that takes it.
#[test]
fn a_slot_first_taken_late_allocates_nothing() {
    within(|| {
        let settings = FrameSettings {
            pipeline_slots: SLOTS,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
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
        // Its images are counted only: the probe of the shared stages lists each one it sees.
        let images = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&images);
        let graph = graph_of(&rig.scheduler, "late_slot.image", move |_, input| {
            l2_common::image(input).apply_settings();
            seen.fetch_add(1, Ordering::AcqRel);
            Ok(ExclusiveOutcome::Finish)
        });
        let stage = TestStage::new(graph, 120, start);
        let stalled = Arc::clone(&stage.stalled);
        rig.add_stage(name_key("late_slot_view"), stage);
        let free = |rig: &Rig| rig.conductor.ring(track).map_or(0, FrameRing::free_slots);
        // Warm: each image gives its slot back before the next step needs one.
        let mut calm = SLOTS;
        for step in 0..32 {
            trial::play(&mut rig, start, step..step + 1);
            calm = calm.min(free(&rig));
        }
        let drawn = images.load(Ordering::Acquire);
        let mut late = calm;
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        stalled.store(true, Ordering::Release);
        for step in 32..36 {
            trial::play(&mut rig, start, step..step + 1);
            late = late.min(free(&rig));
        }
        stalled.store(false, Ordering::Release);
        trial::play(&mut rig, start, 36..44);
        let allocated = window.allocated_bytes();
        assert!(
            late < calm,
            "the late stage took one more slot: {late} free at least, {calm} in the calm play"
        );
        assert!(
            images.load(Ordering::Acquire) > drawn,
            "the stage drew again"
        );
        assert_eq!(allocated, 0, "bytes a slot first taken late allocated");
    });
}
