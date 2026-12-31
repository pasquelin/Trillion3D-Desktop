//! C-2 for time and tracks: what the conductor and node 1 do with a track's clock at every
//! cycle and every step — plan a lot, compute each step's clock, take the lot back, find
//! the step of an instant, pause, resume, change the speed, drop time, follow beats, play
//! frame by frame, play variable steps — allocates nothing (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §6).

use t3dd_base::test_support::allocations_of;
use t3dd_base::{NS_PER_MS, Nanos, Rate, TickIndex};
use t3dd_collections::intern;
use t3dd_frame::clock::{ClockMode, ClockSettings, Due, SimSpeed, StepMode, tick_at, tick_start};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::track::{SimTrack, TrackRole, TrackSpec};

/// The steps of an image when the track plays frame by frame: two, so that an image holds
/// more than one step.
const LOCKSTEP_SUBSTEPS: u32 = 2;

#[test]
fn lot_cycle_allocates_nothing() {
    let rate = Rate::whole(120);
    let spec = TrackSpec {
        name: intern("l1.allocation").unwrap_or_else(|error| panic!("{error}")),
        rate,
        step_mode: StepMode::Fixed,
        paused: false,
        role: TrackRole::Authority,
    };
    let defaults = FrameSettings::default();
    let settings = ClockSettings {
        lockstep_substeps: LOCKSTEP_SUBSTEPS,
        ..defaults
            .track_clock
            .clock_settings(defaults.clock_mode, rate, None)
    };
    let mut track = SimTrack::new(spec, settings, Nanos(0));
    let speeds = [0.5, 2.0].map(|scale| {
        let Some(speed) = SimSpeed::new(scale) else {
            panic!("{scale} is a speed");
        };
        speed
    });
    let mut now = 0;
    let mut played = 0_u64;
    let mut checksum = 0_u64;
    let alloc = allocations_of!(|| {
        for cycle in 0..10_000_u64 {
            // A hitch now and then: caught up, or dropped.
            now += match cycle % 500 {
                0 => 300 * NS_PER_MS,
                250 => 60 * NS_PER_MS,
                _ => 4 * NS_PER_MS,
            };
            match cycle % 1_000 {
                100 => {
                    track.pause(Nanos(now));
                }
                200 => track.resume(Nanos(now)),
                300 => track
                    .clock
                    .set_speed(speeds[usize::from(cycle % 2_000 < 1_000)], Nanos(now)),
                400 => track.clock.set_mode(ClockMode::Lockstep, Nanos(now)),
                500 => {
                    track.clock.set_external_source(rate);
                    track.clock.set_mode(ClockMode::External, Nanos(now));
                }
                600 => track.clock.set_mode(ClockMode::Realtime, Nanos(now)),
                _ => {}
            }
            if track.clock.mode() == ClockMode::External {
                track.clock.external_beat(None);
                track.clock.settle_beats();
            }
            let plan = track.plan_lot(Nanos(now), 0);
            for index in 0..plan.ticks {
                let clock = plan.clock(index);
                assert_eq!(tick_at(plan.anchor, clock.start), clock.tick);
                assert_eq!(tick_start(plan.anchor, clock.tick), clock.start);
                checksum = checksum.wrapping_add(clock.end.0);
            }
            track.clock.complete_lot(&plan, plan.ticks);
            played += u64::from(plan.ticks);
            if track.clock.next_due() == Due::Now {
                checksum = checksum.wrapping_add(1);
            }
        }
    });
    assert_eq!(alloc, 0);
    assert_eq!(track.clock.next_tick(), TickIndex(played));
    assert!(track.clock.dropped().events > 0 && checksum > 0);
}

#[test]
fn variable_step_and_external_beats_allocate_nothing() {
    let rate = Rate::new_const(24_000, 1_001);
    let spec = TrackSpec {
        name: intern("l1.allocation.variable").unwrap_or_else(|error| panic!("{error}")),
        rate,
        step_mode: StepMode::Variable,
        paused: false,
        role: TrackRole::Authority,
    };
    let defaults = FrameSettings::default();
    let settings = defaults
        .track_clock
        .clock_settings(ClockMode::Realtime, rate, None);
    let mut track = SimTrack::new(spec, settings, Nanos(0));
    let mut now = 0;
    let mut image = 0_u64;
    let mut played = 0_u64;
    let mut variable = 0_u64;
    let alloc = allocations_of!(|| {
        for cycle in 0..10_000_u64 {
            // Images of uneven length, a long one now and then.
            now += match cycle % 400 {
                0 => 200 * NS_PER_MS,
                _ => (3 + cycle % 9) * NS_PER_MS,
            };
            match cycle % 2_000 {
                // A variable step under an external source: its rate anchor moves at each lot.
                400 => {
                    track.clock.set_external_source(Rate::whole(30));
                    track.clock.set_mode(ClockMode::External, Nanos(now));
                }
                // A fixed step under that source: the steps due follow its beats, the lag dropped.
                800 => track.clock.set_step_mode(StepMode::Fixed, Nanos(now)),
                1_200 => track
                    .clock
                    .set_mode(ClockMode::AsFastAsPossible, Nanos(now)),
                1_600 => {
                    track.clock.set_mode(ClockMode::Realtime, Nanos(now));
                    track.clock.set_step_mode(StepMode::Variable, Nanos(now));
                }
                _ => {}
            }
            if track.clock.mode() == ClockMode::External {
                // A burst of beats now and then: more steps due than the lag allows.
                let beats = if cycle % 400 == 0 { 100 } else { 1 };
                for _ in 0..beats {
                    image += 1;
                    track.clock.external_beat(Some(image));
                }
                // Read before the burst is settled, as by a caller that does not settle it,
                // then after, as the conductor does.
                let _ = track.clock.next_due();
                track.clock.settle_beats();
                let _ = track.clock.next_due();
            }
            let plan = track.plan_lot(Nanos(now), 0);
            if plan.variable_ns.is_some() {
                variable += 1;
            }
            track.clock.complete_lot(&plan, plan.ticks);
            played += u64::from(plan.ticks);
        }
    });
    assert_eq!(alloc, 0);
    assert_eq!(track.clock.next_tick(), TickIndex(played));
    assert!(variable > 0 && track.clock.dropped().events > 0);
}
