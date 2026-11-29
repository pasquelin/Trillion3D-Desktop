//! What a slot carries from the steps to the output (`docs/design/frame.md` §3.6, §3.9,
//! `reglages.md` §3.9): its lanes, exchanged against the cases of the blocks without a copy and
//! kept with their capacity from lot to lot, given back off the frame; and the copy, at
//! extraction, of the sets of settings the preparation of the render reads, made only when
//! their version advanced.

#[expect(
    dead_code,
    reason = "the helpers of the conductor's tests, shared whole: this program uses their worlds and their registry of settings only"
)]
mod l2_common;

use t3dd_alloc::{FrameBuffer, declare_account};
use t3dd_base::{Rate, RateAnchor, TickIndex, TrackId};
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{Component, ReflectedValues, TypeRegistry};
use t3dd_frame::clock::{SimClock, SimInstant};
use t3dd_frame::publish::{
    ChannelDecls, CpuInterpolated, DISPLAY_SET_TYPES, LatePresented, SettingsExtraction,
    SlotSettings, TransformRecord, copy_saturation_threads, flags,
};
use t3dd_frame::ring::{FrameRing, FrameSlot, RingOrder};
use t3dd_frame::settings::{FrameCadenceSettings, FramePublishProbeSettings};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_settings::{FieldIndex, PublishTarget, SettingValue};

use l2_common::settings::{TRIAL_OUTPUT_SET, TRIAL_TRACK_SET, TrialSettings};

/// The track of the tests.
const TRACK: TrackId = TrackId::from_raw(0);

/// The clock of step `tick`, of ten nanoseconds.
fn step_of_ten_ns(tick: u64) -> SimClock {
    SimClock {
        tick: TickIndex(tick),
        start: SimInstant(tick * 10),
        end: SimInstant(tick * 10 + 10),
    }
}

#[test]
fn slot_lanes_keep_their_capacity_and_give_it_back_off_the_frame() {
    let account = declare_account("test.frame.l4.lanes").unwrap_or_else(|_| panic!("an account"));
    let mut slot = FrameSlot::new(TRACK, 4);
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
            assert!(slot.close_tick(step_of_ten_ns(first + step)).is_ok());
        }
    };
    // The first lots make the lanes and their capacity.
    for first in [0, 2] {
        fill(&mut slot, &mut case, first);
    }
    let grown = slot.publication().transforms().grown();
    assert_eq!(grown, 6, "one lane per block and step");
    // Then the lots go round without allocating: the cases and the lanes trade buffers.
    let alloc = allocation_counter::measure(|| {
        for lot in 0..200 {
            fill(&mut slot, &mut case, 4 + 2 * lot);
        }
    });
    assert_eq!(alloc.count_total, 0);
    assert_eq!(slot.publication().transforms().grown(), grown);
    // The steps of the last lot, in the order of their blocks.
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
    // At rest, the capacity above what is kept goes back; the lanes stay for the next lot.
    assert!(slot.release_capacity(10) > 0);
    assert_eq!(slot.release_capacity(10), 0);
    assert_eq!(slot.steps().len(), 0);
    fill(&mut slot, &mut case, 1_000);
    assert_eq!(slot.publication().transforms().grown(), grown);
}

/// The value of the set of the tests in a copy.
fn weight(settings: &SlotSettings, rank: usize) -> Option<SettingValue> {
    settings
        .advanced(rank)
        .map(|(_, copy)| copy.read(FieldIndex(0)))
}

#[test]
fn render_settings_are_copied_only_when_their_version_advanced() {
    let mut registry = TrialSettings::new();
    let mut world = l2_common::world();
    let copies = registry.track_born(TRACK, "l4_world");
    assert!(world.install_settings(copies).is_ok());
    // The preparation reads the two sets of the world, and one the world does not read.
    let mut extraction = SettingsExtraction::new(&[
        &TRIAL_TRACK_SET,
        &TRIAL_OUTPUT_SET,
        FrameCadenceSettings::DECL,
    ]);
    let mut first = SlotSettings::default();
    assert_eq!(extraction.extract(&world, &mut first), 2);
    assert!(weight(&first, 0).is_some());
    assert!(first.advanced(2).is_none());
    // Nothing changed: nothing copied, and no allocation for it.
    let mut second = SlotSettings::default();
    let alloc = allocation_counter::measure(|| {
        for _ in 0..1_000 {
            assert_eq!(extraction.extract(&world, &mut second), 0);
        }
    });
    assert_eq!(alloc.count_total, 0);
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
    let Some(mut version) = registry.write("trial.track.weight@l4_world", 7) else {
        panic!("a version");
    };
    let Some(mut delta) = version.take_delta(PublishTarget::Track(TRACK)) else {
        panic!("a buffer for the track");
    };
    assert!(world.apply_settings_delta(&mut delta).is_ok());
    let _ = world.written_in(step, &NodeSet::with_capacity(0));
    first.restart();
    assert_eq!(extraction.extract(&world, &mut first), 1);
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
    let account =
        declare_account("test.frame.l4.channels").unwrap_or_else(|_| panic!("an account"));
    let mut decls = ChannelDecls::new();
    let (Ok(lights), Ok(bones)) = (decls.declare::<u32>(account), decls.declare::<u64>(account))
    else {
        panic!("two channels");
    };
    let mut slot = FrameSlot::new(TRACK, 4);
    let write = |slot: &mut FrameSlot, values: &[u32]| {
        if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(lights) {
            for &value in values {
                lane.push(value);
            }
        }
    };
    // Three steps in one slot, the second writing nothing; a channel made at the third.
    write(&mut slot, &[1, 2]);
    assert!(slot.close_tick(step_of_ten_ns(0)).is_ok());
    assert!(slot.close_tick(step_of_ten_ns(1)).is_ok());
    write(&mut slot, &[3]);
    if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(bones) {
        lane.push(9);
    }
    assert!(slot.close_tick(step_of_ten_ns(2)).is_ok());
    let channels = slot.publication().channels();
    let by_step: Vec<(Vec<u32>, Vec<u64>)> = slot
        .steps()
        .map(|step| {
            (
                channels.of_step(lights, step.rank).to_vec(),
                channels.of_step(bones, step.rank).to_vec(),
            )
        })
        .collect();
    assert_eq!(
        by_step,
        [(vec![1, 2], vec![]), (vec![], vec![]), (vec![3], vec![9])]
    );
    assert_eq!(channels.lane(lights), [1, 2, 3]);
    // Started again, nothing of the former steps is read; the lanes keep their capacity.
    slot.restart(TickIndex(3));
    let alloc = allocation_counter::measure(|| {
        for round in 0..1_000_u32 {
            write(&mut slot, &[round]);
            assert!(slot.close_tick(step_of_ten_ns(3)).is_ok());
            assert_eq!(slot.publication().channels().of_step(lights, 0), [round]);
            slot.restart(TickIndex(3));
        }
    });
    assert_eq!(alloc.count_total, 0);
}

#[test]
fn a_skipped_slot_still_gives_its_settings() {
    let mut registry = TrialSettings::new();
    let mut world = l2_common::world();
    let copies = registry.track_born(TRACK, "l4_skip");
    assert!(world.install_settings(copies).is_ok());
    let mut extraction = SettingsExtraction::new(&[&TRIAL_TRACK_SET]);
    // The phase master, then a stage that may skip steps.
    let Ok(mut ring) = FrameRing::new(TRACK, 4, 4, RingOrder::new(2, 1)) else {
        panic!("a ring");
    };
    // Two lots: the first copies the set, the second has nothing new.
    for first in 0..2_u64 {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let copied = extraction.extract(&world, slot.publication_mut().settings_mut());
        assert_eq!(copied, usize::from(first == 0));
        assert!(slot.close_tick(step_of_ten_ns(first)).is_ok());
        ring.publish(slot);
    }
    // The master reads both; the stage that skips takes the newest only.
    let mut read = Vec::new();
    ring.take_for_image(0, |slot| {
        read.push(slot);
        Ok(())
    });
    for slot in read.drain(..) {
        ring.read_by(slot, 0);
    }
    let skipped = ring.take_for_image(1, |slot| {
        read.push(slot);
        Ok(())
    });
    assert_eq!(skipped, 1);
    let [newest] = read.as_slice() else {
        panic!("the newest slot only");
    };
    assert_eq!(newest.first(), TickIndex(1));
    // It gives the settings of the slot skipped, with their version.
    assert!(weight(newest.publication().settings(), 0).is_some());
}

#[test]
fn copy_saturation_is_the_first_count_without_gain() {
    let probe = FramePublishProbeSettings::default();
    let gain = probe.min_gain_permille;
    // The throughputs of the part D of the measure: rising to five threads, flat to seven,
    // falling at eleven and twelve.
    let measured = [10, 19, 27, 34, 40, 41, 41, 40, 39, 38, 30, 22];
    assert_eq!(copy_saturation_threads(&measured, gain), Some(5));
    // A gain just at the threshold counts; just under, it does not.
    assert_eq!(copy_saturation_threads(&[1_000, 1_050, 1_050], 50), Some(2));
    assert_eq!(copy_saturation_threads(&[1_000, 1_049], 50), Some(1));
    // Every thread gains: the last count; a threshold of zero, any rise is a gain.
    assert_eq!(copy_saturation_threads(&[1, 2, 4, 8], gain), Some(4));
    assert_eq!(copy_saturation_threads(&[5, 5], 0), Some(2));
    // Nothing measured, or nothing copied: no fact.
    assert_eq!(copy_saturation_threads(&[], gain), None);
    assert_eq!(copy_saturation_threads(&[0, 3], gain), None);
    // The three settings and their bounds, as declared.
    assert_eq!(
        (probe.bytes, probe.rounds, probe.min_gain_permille),
        (64 << 20, 5, 50)
    );
}
