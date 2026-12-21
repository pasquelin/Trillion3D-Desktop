//! What a slot carries from the steps to the output (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.6, §3.9,
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.9): its lanes, exchanged against the cases of the blocks without a copy and
//! kept with their capacity from lot to lot, given back off the frame; and the copy, at
//! extraction, of the sets of settings the preparation of the render reads, made only when
//! their version advanced; and, played by the conductor, the steps published once for every
//! view, each under the real anchor of its lot; and the default of the threads of the
//! publication, read from the facts at start.

/// The host and the commands of the tests of the graph of a step, which its tracks use.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of the graph of a step, shared whole: this program adds tracks only"
)]
#[path = "l3_cases/commands.rs"]
mod commands;
/// The motion of the tests of the publication, shared with those of the crate.
#[path = "../src/publish/node/drift.rs"]
mod drift;
#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their worlds, their stages and their registry of settings only"
)]
mod l2_common;
#[expect(
    dead_code,
    reason = "the helpers of the programs of the publication, the interpolation and the cadence, shared whole: this program closes no step of the display sets by them"
)]
mod l4_common;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own tracks through them"
)]
#[path = "l3_cases/trial.rs"]
mod trial;

use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;

use t3dd_alloc::FrameBuffer;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{NanoDuration, Rate, RateAnchor, TickIndex};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{Component, ReflectedValues, TypeRegistry};
use t3dd_frame::clock::RealAnchor;
use t3dd_frame::conductor::{FrameSettings, OutputBoard, WakeHandle};
use t3dd_frame::publish::{
    CpuInterpolated, DISPLAY_SET_TYPES, LatePresented, SettingsExtraction, SlotSettings,
    TransformRecord, copy_saturation_threads, flags,
};
use t3dd_frame::ring::{FrameRing, FrameSlot, RingOrder};
use t3dd_frame::settings::{
    COPY_SATURATION_FACT, FrameCadenceSettings, FramePublishProbeSettings, FramePublishSettings,
    OutputBoardSettings, PUBLISH_SETS, publish_threads,
};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_settings::{
    CpuLevel, DefaultRule, FactSet, FactValue, FactView, PublishTarget, SettingSetDecl,
    SettingValue,
};
use t3dd_tasks::ExclusiveOutcome;

use drift::{DRIFT, DRIFT_TYPES, Drift};
use l2_common::settings::{TrialOutput, TrialSettings, TrialTrack};
use l2_common::{MS, Rig, TestStage, graph_of, within};
use l4_common::account;
use t3dd_base::TrackId;

/// The length of a step of the tests of a slot alone, in nanoseconds: ten, the steps no
/// clock reads.
const STEP_NS: u64 = 10;

#[test]
fn slot_lanes_keep_their_capacity_and_give_it_back_off_the_frame() {
    let account = account();
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let mut case = FrameBuffer::new(account, 0);
    let fill = |slot: &mut FrameSlot, case: &mut FrameBuffer<TransformRecord>, first: u64| {
        slot.restart(TickIndex(first));
        for step in 0..2_u64 {
            for block in 0..3_u32 {
                case.recycle();
                for row in 0..100_u32 {
                    case.push(TransformRecord::new(
                        block * 100 + row,
                        flags::APPEARED,
                        WorldPosition::ORIGIN,
                        Quat::IDENTITY,
                        Vec3::ONE,
                    ));
                }
                slot.publication_mut().transforms_mut().exchange(case);
            }
            assert!(
                slot.close_tick(l4_common::step_clock(first + step, STEP_NS))
                    .is_ok()
            );
        }
    };
    // The first lots make the lanes and their capacity.
    for first in [0, 2] {
        fill(&mut slot, &mut case, first);
    }
    let grown = slot.publication().transforms().grown();
    assert_eq!(grown, 6, "one lane per block and step");
    // Then the lots go round without allocating: the cases and the lanes trade buffers.
    let alloc = allocations_of!(|| {
        for lot in 0..200 {
            fill(&mut slot, &mut case, 4 + 2 * lot);
        }
    });
    assert_eq!(alloc, 0);
    assert_eq!(slot.publication().transforms().grown(), grown);
    // The steps of the last lot, in the order of their blocks, counted exactly.
    assert_eq!(slot.steps().len(), 2);
    let steps: Vec<usize> = slot
        .steps()
        .map(|step| step.transforms.iter().map(|lane| lane.len()).sum())
        .collect();
    assert_eq!(steps, [300, 300]);
    let first_rows: Vec<u32> = slot
        .steps()
        .flat_map(|step| step.transforms.iter().filter_map(|lane| lane.first()))
        .map(|record| record.instance)
        .collect();
    assert_eq!(first_rows, [0, 100, 200, 0, 100, 200]);
    // At rest, a trim at 0 thousandths of the need gives the room back; the lanes stay for the
    // next lot.
    assert!(slot.release_capacity_keeping(0) > 0);
    assert_eq!(slot.release_capacity_keeping(0), 0);
    assert_eq!(slot.steps().len(), 0);
    fill(&mut slot, &mut case, 1_000);
    assert_eq!(slot.publication().transforms().grown(), grown);
    // A lane made past the highest mark is made with the room of the case it takes, not with
    // the records it holds then: the case gets that room back in the exchange.
    let mut fresh = FrameSlot::new(TrackId::MAIN, 4);
    fresh.restart(TickIndex(0));
    let mut roomy = FrameBuffer::new(account, 1_000);
    for row in 0..100_u32 {
        roomy.push(TransformRecord::new(
            row,
            flags::APPEARED,
            WorldPosition::ORIGIN,
            Quat::IDENTITY,
            Vec3::ONE,
        ));
    }
    fresh
        .publication_mut()
        .transforms_mut()
        .exchange(&mut roomy);
    assert!(roomy.is_empty());
    assert!(roomy.capacity() >= 1_000);
}

/// The value of the set of the tests in a copy.
fn weight(settings: &SlotSettings, rank: usize) -> Option<SettingValue> {
    settings
        .advanced(rank)
        .map(|(_, copy)| copy.read(TrialTrack::WEIGHT.field))
}

#[test]
fn render_settings_are_copied_only_when_their_version_advanced() {
    let mut registry = TrialSettings::new();
    let mut world = l2_common::world();
    let copies = registry.track_born(TrackId::MAIN, "l4_world");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    // The preparation reads the two sets of the world, and one the world does not read.
    let mut extraction = SettingsExtraction::new(&[
        TrialTrack::DECL,
        TrialOutput::DECL,
        FrameCadenceSettings::DECL,
    ]);
    let mut first = SlotSettings::default();
    assert_eq!(extraction.extract(&world, &mut first), 2);
    assert!(weight(&first, 0).is_some());
    assert!(first.advanced(2).is_none());
    // Nothing changed: nothing copied, and no allocation for it.
    let mut second = SlotSettings::default();
    let alloc = allocations_of!(|| {
        for _ in 0..1_000 {
            assert_eq!(extraction.extract(&world, &mut second), 0);
        }
    });
    assert_eq!(alloc, 0);
    assert!(!second.any_advanced());
    // A version changes the set at a step: the next extraction copies it, and only it.
    let base = world.settings_changed_at().0;
    let step = VersionRange {
        start: WorldVersion(base + 1),
        end: WorldVersion(base + 3),
    };
    let time = t3dd_ecs::StepTime {
        tick: TickIndex(1),
        anchor: RateAnchor::at_birth(Rate::whole(120)),
        variable_step: false,
    };
    assert!(world.open_step(step, time).is_ok());
    let mut version = registry.written("trial.track.weight@l4_world", 7);
    let Some(mut delta) = version.take_delta(PublishTarget::Track(TrackId::MAIN)) else {
        panic!("a buffer for the track");
    };
    assert!(world.apply_settings_delta(&mut delta).is_ok());
    let _ = world.written_in(step, &NodeSet::with_capacity(0));
    first.restart();
    // Copied into the copy the slot already made: a set of numbers, no allocation.
    let alloc = allocations_of!(|| {
        assert_eq!(extraction.extract(&world, &mut first), 1);
    });
    assert_eq!(alloc, 0);
    assert_eq!(weight(&first, 0), Some(SettingValue::Unsigned(7)));
    assert!(
        first.advanced(1).is_none(),
        "the set that did not change is not copied"
    );
    // The same version again: nothing more.
    first.restart();
    assert_eq!(extraction.extract(&world, &mut first), 0);
    assert!(!first.any_advanced());
}

#[test]
fn display_sets_are_switches_of_the_world() {
    let mut types = TypeRegistry::new();
    types.declare(&DISPLAY_SET_TYPES);
    let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
    let mut both = ReflectedValues(&[
        (CpuInterpolated::DECL, &CpuInterpolated),
        (LatePresented::DECL, &LatePresented),
    ]);
    let Ok(entity) = world.create_now(&mut both) else {
        panic!("an entity in both sets");
    };
    let Some(cpu) = world.types().key_of::<CpuInterpolated>() else {
        panic!("the switch is a type of the world");
    };
    // On at its birth; flipped without moving the entity, and a flip that changes nothing
    // says so.
    assert_eq!(world.is_enabled(entity, cpu), Ok(true));
    assert_eq!(world.set_enabled_now(entity, cpu, false), Ok(true));
    assert_eq!(world.set_enabled_now(entity, cpu, false), Ok(false));
    assert_eq!(world.is_enabled(entity, cpu), Ok(false));
}

#[test]
fn a_channel_reads_each_step_apart() {
    let account = account();
    let board = OutputBoard::new(
        WakeHandle::of_current_thread(),
        t3dd_base::MonotonicClock::start(),
        0,
        &OutputBoardSettings::default(),
    );
    let channels = board.channels();
    let (Ok(lights), Ok(bones)) = (
        channels.declare::<u32>(
            name_key("lights"),
            t3dd_base::ModuleName("frame_test"),
            account,
        ),
        channels.declare::<u64>(
            name_key("bones"),
            t3dd_base::ModuleName("frame_test"),
            account,
        ),
    ) else {
        panic!("two channels");
    };
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let write = |slot: &mut FrameSlot, values: &[u32]| {
        if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(lights) {
            for &value in values {
                lane.push(value);
            }
        }
    };
    // Three steps in one slot, the second writing nothing; a channel made at the third.
    write(&mut slot, &[1, 2]);
    assert!(slot.close_tick(l4_common::step_clock(0, STEP_NS)).is_ok());
    assert!(slot.close_tick(l4_common::step_clock(1, STEP_NS)).is_ok());
    write(&mut slot, &[3]);
    if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(bones) {
        lane.push(9);
    }
    assert!(slot.close_tick(l4_common::step_clock(2, STEP_NS)).is_ok());
    let channels = slot.publication().channels();
    let by_step: Vec<(Vec<u32>, Vec<u64>)> = slot
        .steps()
        .map(|step| {
            (
                channels
                    .of_step(lights, step.rank)
                    .values()
                    .copied()
                    .collect(),
                channels
                    .of_step(bones, step.rank)
                    .values()
                    .copied()
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        by_step,
        [(vec![1, 2], vec![]), (vec![], vec![]), (vec![3], vec![9])]
    );
    assert!(channels.lane(lights).values().copied().eq([1, 2, 3]));
    // Started again, nothing of the former steps is read; the lanes keep their capacity.
    slot.restart(TickIndex(3));
    let alloc = allocations_of!(|| {
        for round in 0..1_000_u32 {
            write(&mut slot, &[round]);
            assert!(slot.close_tick(l4_common::step_clock(3, STEP_NS)).is_ok());
            assert!(
                slot.publication()
                    .channels()
                    .of_step(lights, 0)
                    .values()
                    .eq([round].iter())
            );
            slot.restart(TickIndex(3));
        }
    });
    assert_eq!(alloc, 0);
}

#[test]
fn a_skipped_slot_still_gives_its_settings() {
    let mut registry = TrialSettings::new();
    let mut world = l2_common::world();
    let copies = registry.track_born(TrackId::MAIN, "l4_skip");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    let mut extraction = SettingsExtraction::new(&[TrialTrack::DECL]);
    // The phase master, then a stage that may skip steps.
    let Ok(mut ring) = FrameRing::new(TrackId::MAIN, 4, 4, RingOrder::new(2, 1)) else {
        panic!("a ring");
    };
    // Two lots: the first copies the set, the second has nothing new.
    for first in 0..2_u64 {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let copied = extraction.extract(&world, slot.publication_mut().settings_mut());
        assert_eq!(copied, usize::from(first == 0));
        assert!(
            slot.close_tick(l4_common::step_clock(first, STEP_NS))
                .is_ok()
        );
        ring.publish(slot, &[]);
    }
    // The master reads both; the stage that may skip takes one slot, the two joined.
    let mut read = Vec::new();
    ring.take_for_image(0, false, |slot| {
        read.push(slot);
        Ok(())
    });
    for slot in read.drain(..) {
        ring.read_by(slot, 0, &[]);
    }
    ring.take_for_image(1, false, |slot| {
        read.push(slot);
        Ok(())
    });
    let [newest] = read.as_slice() else {
        panic!("one slot, the two joined");
    };
    assert_eq!((newest.first(), newest.ticks()), (TickIndex(0), 2));
    // It gives the settings of the older one, with their version.
    assert!(weight(newest.publication().settings(), 0).is_some());
}

#[test]
fn copy_saturation_is_the_first_count_without_gain() {
    let probe = FramePublishProbeSettings::default();
    let gain = probe.min_gain_permille;
    // The throughputs of the part D of the measure: rising to five threads, flat to seven,
    // falling at eleven and twelve. The declared threshold comes from this measure: under it,
    // the measure saturates at five.
    let measured = [10, 19, 27, 34, 40, 41, 41, 40, 39, 38, 30, 22];
    assert_eq!(copy_saturation_threads(&measured, gain), Some(5));
    // A gain just at the threshold counts; just under, it does not.
    assert_eq!(copy_saturation_threads(&[1_000, 1_050, 1_050], 50), Some(2));
    assert_eq!(copy_saturation_threads(&[1_000, 1_049], 50), Some(1));
    // Every thread gains: the last count; under a threshold of zero, a flat counts, a fall
    // never does.
    assert_eq!(copy_saturation_threads(&[1, 2, 4, 8], gain), Some(4));
    assert_eq!(copy_saturation_threads(&[5, 5], 0), Some(2));
    assert_eq!(copy_saturation_threads(&[40, 30, 10], 0), Some(1));
    // Nothing measured, or nothing copied: no fact.
    assert_eq!(copy_saturation_threads(&[], gain), None);
    assert_eq!(copy_saturation_threads(&[0, 3], gain), None);
}

/// The levels of a machine whose fastest has `fast` units the process may use, of `most`.
fn levels(fast: u32, most: u32) -> FactValue {
    let level = |name: &str, available, max| CpuLevel {
        name: name_key(name),
        available,
        max,
        l1d_bytes: 65_536,
        l2_bytes: 4_194_304,
        cores_per_l2: 4,
        threads_per_core: 0,
        available_cores: 0,
        frame_workers: 0,
    };
    FactValue::Levels(vec![level("fast", fast, most), level("slow", 4, 4)].into_boxed_slice())
}

#[test]
fn publish_threads_default_read_at_start() {
    let setting = &FramePublishSettings::DECL.settings[FramePublishSettings::THREADS.field.index()];
    let DefaultRule::Derived { rule, reads } = setting.default else {
        panic!("frame.publish.threads is derived from the facts");
    };
    assert!(reads.contains(&COPY_SATURATION_FACT));
    let derived = |facts: &FactSet| rule(&FactView::of_facts(facts, reads));
    // The saturation measured: it bounds the threads.
    let measured = FactSet::new()
        .with(COPY_SATURATION_FACT, FactValue::Unsigned(5))
        .with(t3dd_settings::fact_names::CPU_LEVELS, levels(8, 8));
    assert_eq!(derived(&measured), SettingValue::Unsigned(5));
    // Absent, until it is measured: the units of the fastest level.
    let unmeasured = FactSet::new().with(t3dd_settings::fact_names::CPU_LEVELS, levels(8, 8));
    assert_eq!(derived(&unmeasured), SettingValue::Unsigned(8));
    // The process may use none of the fastest cores (an affinity, a quota): the next level
    // in use bounds the threads, never the one it may not use.
    let kept_off = FactSet::new().with(t3dd_settings::fact_names::CPU_LEVELS, levels(0, 8));
    assert_eq!(derived(&kept_off), SettingValue::Unsigned(4));
    // Fewer units permitted than the level has: those permitted.
    let quota = FactSet::new().with(t3dd_settings::fact_names::CPU_LEVELS, levels(3, 8));
    assert_eq!(derived(&quota), SettingValue::Unsigned(3));
    // Both bounded by the frame workers, never all of them by principle when the bound is
    // lower; at least one on a machine that says nothing.
    assert_eq!(publish_threads(Some(6), Some(9), Some(8)), 6);
    assert_eq!(publish_threads(Some(6), None, Some(4)), 4);
    assert_eq!(publish_threads(Some(12), Some(5), Some(8)), 5);
    assert_eq!(publish_threads(None, None, None), 1);
}

/// What a view saw of one step: the step, the real anchor of its lot, where each lane of its
/// records is in memory and how many records it holds.
#[derive(Clone, PartialEq, Debug)]
struct StepSeen {
    tick: u64,
    real: Option<RealAnchor>,
    lanes: Vec<(usize, usize)>,
}

/// The entities that drift in the scene of the views.
const DRIFTERS: u32 = 2_000;

/// The milliseconds the views are played for, a cycle each: a dozen steps at 120 a second.
const VIEW_MS: u64 = 100;

/// Plays the scene of the views with `views` output stages, each showing every step: what each
/// saw of each step, in order.
fn seen_by(views: usize) -> Vec<Vec<StepSeen>> {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&DRIFT_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    let mut world = l2_common::world_of(&types, &l2_common::facts::test_rules());
    // A world that publishes holds the copy of `frame.publish`, as a host that inscribes the
    // sets of the publication gives it.
    let sets: Vec<(&'static str, &'static SettingSetDecl)> =
        PUBLISH_SETS.iter().map(|&set| ("frame", set)).collect();
    let mut registry = TrialSettings::of(&sets);
    let copies = registry.track_born(TrackId::MAIN, "l4_views");
    assert!(
        world
            .install_settings(copies, registry.decl_index())
            .is_ok()
    );
    for at in 0..DRIFTERS {
        let placed = Placement {
            position: WorldPosition::from_array([f64::from(at), 0.0, 0.0]),
            ..Placement::default()
        };
        let drift = Drift { metres: 0.5 };
        let made = world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placed),
            (GlobalPlacement::DECL, &GlobalPlacement::default()),
            (Drift::DECL, &drift),
        ]));
        assert!(made.is_ok());
    }
    let systems = [StepSystem::core(&DRIFT)];
    let service = trial::idle(&rig);
    let template = StepTemplate::ordinary();
    let _ = trial::add_track_in(
        &mut rig, "l4.views", template, &systems, false, service, world,
    );
    let start = rig.conductor.time();
    let seen: Vec<Arc<Mutex<Vec<StepSeen>>>> = (0..views).map(|_| Arc::default()).collect();
    for (view, log) in seen.iter().enumerate() {
        let log = Arc::clone(log);
        let graph = graph_of(&rig.scheduler, "l4.view", move |_, input| {
            let image = l2_common::image(input);
            image.apply_settings();
            for slot in &image.taken {
                for step in slot.steps() {
                    let lanes = step
                        .transforms
                        .iter()
                        .map(|lane| (lane.as_ptr().addr(), lane.len()))
                        .collect();
                    log.locked().push(StepSeen {
                        tick: step.clock.tick.0,
                        real: step.real,
                        lanes,
                    });
                }
            }
            Ok(ExclusiveOutcome::Finish)
        });
        let mut stage = TestStage::new(graph, 120, start);
        stage.every_step = true;
        stage.catch_up = true;
        let _ = rig.add_stage(name_key(&format!("view_{view}")), stage);
    }
    for ms in 0..VIEW_MS {
        rig.settle(start.saturating_add(NanoDuration(ms * MS)));
    }
    seen.iter().map(|log| log.locked().clone()).collect()
}

#[test]
fn publish_reads_world_once_for_n_views() {
    within(|| {
        for views in [1, 2, 8] {
            let seen = seen_by(views);
            let Some(first) = seen.first() else {
                panic!("a view");
            };
            assert!(first.len() >= 2, "steps seen: {}", first.len());
            // Every step past the first moved every entity: each record written once.
            for step in first.iter().skip(1) {
                let records: usize = step.lanes.iter().map(|(_, len)| len).sum();
                assert_eq!(records, DRIFTERS as usize, "step {}", step.tick);
            }
            // Every view read the same lanes, at the same place in memory: one publication per
            // step, whatever the views. The last image of a view may not have taken the last
            // step when the play ends: the steps both saw are compared.
            for (view, other) in seen.iter().enumerate().skip(1) {
                let both = first.len().min(other.len());
                assert!(both >= 2, "view {view} of {views} saw {both} steps");
                assert_eq!(
                    other.get(..both),
                    first.get(..both),
                    "view {view} of {views}"
                );
            }
        }
    });
}

#[test]
fn each_published_step_carries_the_anchor_of_its_lot() {
    within(|| {
        let seen = seen_by(1);
        let Some(steps) = seen.first() else {
            panic!("a view");
        };
        assert!(!steps.is_empty());
        for step in steps {
            // The conductor gave the lot its real anchor at its launch: each step keeps it,
            // and the anchor is of the track's steps, at or before this one.
            let Some(real) = step.real else {
                panic!("step {} without an anchor", step.tick);
            };
            assert!(real.tick.0 <= step.tick, "step {}", step.tick);
        }
    });
}
