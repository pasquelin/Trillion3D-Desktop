//! The values of steps a replay gives (`docs/design/frame.md` amendment 14 point 129 (b); spec
//! 343, point 4): the duration of a variable step, recorded by a run whose images come at one
//! pace, given back to a run whose images come at another, gives the same clock at every step,
//! the conductor following the duration the replay gave.

use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{Nanos, Rate, TickIndex};
use t3dd_ecs::{EcsError, World, system};
use t3dd_frame::clock::{SimClock, StepMode};
use t3dd_frame::conductor::{FrameSettings, MAIN_OUTPUT, TrackGraphs};
use t3dd_frame::step::{StepSystem, StepTemplate};
use t3dd_frame::track::{ReplayedValues, StepValue};

use super::trial::{bound_step, idle, trial_world};
use crate::l2_common::{Rig, spec, within};

/// The clock of each step the system of the test saw: its step, its start, its end.
static CLOCKS: Mutex<Vec<(u64, u64, u64)>> = Mutex::new(Vec::new());

/// Notes the clock of the step.
#[system(module = "trial", exclusive)]
fn note_clock(world: &mut World) -> Result<(), EcsError> {
    let clock = *world.resource::<SimClock>()?;
    CLOCKS
        .locked()
        .push((clock.tick.0, clock.start.0, clock.end.0));
    Ok(())
}

/// Fixed (test): the images of a run, one variable step each.
const IMAGES: u64 = 24;

/// Fixed (test): the cycles at each instant, enough for the image and its step to come back.
const CYCLES_AN_IMAGE: u32 = 8;

/// Fixed (test): the cadence of the stage, whose each image lets one variable step play.
const STAGE_HZ: u32 = 60;

/// Fixed (test): a millisecond, in nanoseconds.
const MS: u64 = 1_000_000;

/// The clocks of a run of a track at a variable step, the real time going on by `gap(image)`
/// nanoseconds before each image, the values `replayed` given to its world.
fn variable_run(gap: impl Fn(u64) -> u64, replayed: &[(u64, u64)]) -> Vec<(u64, u64, u64)> {
    CLOCKS.locked().clear();
    let mut rig = Rig::new(2, &FrameSettings::default());
    let mut world = trial_world();
    let mut values = ReplayedValues::with_capacity(replayed.len().max(1));
    for &(tick, duration) in replayed {
        if values
            .push(TickIndex(tick), StepValue::Duration(duration))
            .is_err()
        {
            panic!("the values have room");
        }
    }
    if let Err(error) = world.insert_resource(values) {
        panic!("the values enter the world: {error}");
    }
    let step = bound_step(
        &rig,
        &mut world,
        StepTemplate::ordinary(),
        &[StepSystem::core(&NOTE_CLOCK)],
    );
    let graphs = TrackGraphs {
        step,
        service: idle(&rig),
        more: Vec::new(),
    };
    let spec = spec("l7.variable", Rate::whole(120), StepMode::Variable, false);
    if let Err(error) = rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
        panic!("the track was not added: {error}");
    }
    let start = rig.conductor.time();
    let _stage = rig.add_image_stage(MAIN_OUTPUT, STAGE_HZ, start);
    let mut now = start.0;
    for image in 1..=IMAGES {
        now += gap(image);
        for _ in 0..CYCLES_AN_IMAGE {
            rig.cycle_then_back(Nanos(now));
        }
    }
    rig.settle(Nanos(now));
    CLOCKS.locked().clone()
}

#[test]
fn variable_step_is_recorded_and_replayed() {
    within(|| {
        // A machine whose images come irregularly: each step lasts what the real time gave.
        let recorded = variable_run(|image| 17 * MS + (image % 5) * 3 * MS, &[]);
        assert!(
            recorded.len() >= 8,
            "the variable steps played: {recorded:?}"
        );
        let durations: Vec<(u64, u64)> = recorded
            .iter()
            .map(|&(tick, start, end)| (tick, end - start))
            .collect();
        let mut lengths: Vec<u64> = durations.iter().map(|&(_, length)| length).collect();
        lengths.sort_unstable();
        lengths.dedup();
        assert!(lengths.len() > 1, "the steps lasted more than one length");
        // Another machine, whose images come at a steady pace, given the durations recorded.
        let replayed = variable_run(|_| 20 * MS, &durations);
        let common = recorded.len().min(replayed.len());
        assert!(common >= 8, "the replay played its steps: {replayed:?}");
        assert_eq!(
            replayed.get(..common),
            recorded.get(..common),
            "the same clock at every step"
        );
    });
}

/// Fixed (test): the steps a second of the track without the setting of its fingerprints.
const PRINT_TRACK_HZ: u32 = 120;

/// Fixed (test): the cycles the track without the setting of its fingerprints plays, one step
/// due at each.
const PRINT_CYCLES: u64 = 12;

#[test]
fn a_world_without_its_fingerprint_setting_takes_none() {
    within(|| {
        // A world whose copies hold no `frame.fingerprint.every_ticks`: the value of a game
        // shipped, no fingerprint, never the value of development.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let mut world = trial_world();
        let step = bound_step(
            &rig,
            &mut world,
            StepTemplate::ordinary(),
            &[StepSystem::core(&super::trial::SECOND)],
        );
        let graphs = TrackGraphs {
            step,
            service: idle(&rig),
            more: Vec::new(),
        };
        let spec = spec(
            "l7.prints",
            Rate::whole(PRINT_TRACK_HZ),
            StepMode::Fixed,
            false,
        );
        let track = rig
            .conductor
            .add_track(&rig.scheduler, spec, world, graphs)
            .unwrap_or_else(|error| panic!("the track was not added: {error}"));
        let (board, reader) = t3dd_frame::commands::StatusBoard::new();
        rig.conductor.set_status_board(Some(Box::new(board)));
        let registry = t3dd_command::test_support::test_registry(
            &[&t3dd_frame::commands::FRAME_SET],
            vec![Box::new(reader)],
        )
        .unwrap_or_else(|said| panic!("{said}"));
        let start = rig.conductor.time().0;
        let step_ns = 1_000_000_000 / u64::from(PRINT_TRACK_HZ);
        for cycle in 0..PRINT_CYCLES {
            rig.cycle_then_back(Nanos(start + cycle * step_ns));
        }
        rig.settle(Nanos(start + PRINT_CYCLES * step_ns));
        let page: t3dd_frame::commands::HistoryPage = t3dd_command::test_support::result_now(
            &registry,
            t3dd_frame::commands::FrameHistoryReadCommand::NAME,
            &format!(r#"{{"track":"{}","kind":"fingerprint"}}"#, track.to_raw()),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        assert!(page.fingerprints.is_empty(), "no fingerprint: {page:?}");
    });
}
