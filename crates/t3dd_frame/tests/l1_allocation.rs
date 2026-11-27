//! C-2 for time and tracks: what the conductor and node 1 do with a track's clock at every
//! cycle and every step — plan a lot, compute each step's clock, take the lot back, find
//! the step of an instant, pause, resume, change the speed, drop time, follow beats, play
//! frame by frame — allocates nothing (`docs/design/frame.md` §6).

use t3dd_base::{Nanos, Rate, TickIndex};
use t3dd_collections::intern;
use t3dd_frame::clock::{
    CatchupLimits, ClockMode, ClockSettings, Due, SimSpeed, StepMode, VariableBounds, tick_at,
    tick_start, ticks_per_job_for_span,
};
use t3dd_frame::settings::FrameSimSettings;
use t3dd_frame::track::{SimTrack, TrackRole, TrackSpec};

/// The lots of lag a track tolerates: the declared default of `frame.sim.backlog_lots`.
const BACKLOG_LOTS: u32 = FrameSimSettings::BACKLOG_LOTS_DEFAULT;

/// The divisor of a variable step the tests take.
const MIN_STEP_FRACTION: core::num::NonZeroU32 = core::num::NonZeroU32::new(64).unwrap();

/// Nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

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
    let settings = ClockSettings {
        mode: ClockMode::Realtime,
        speed: SimSpeed::NORMAL,
        limits: CatchupLimits::derived(ticks_per_job_for_span(rate, 67), BACKLOG_LOTS),
        variable: VariableBounds {
            min_step_fraction: MIN_STEP_FRACTION,
            max_step_ticks: 8,
        },
        lockstep_substeps: 2,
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
    let alloc = allocation_counter::measure(|| {
        for cycle in 0..10_000_u64 {
            // A hitch now and then: caught up, or dropped.
            now += match cycle % 500 {
                0 => 300 * NS_PER_MS,
                250 => 60 * NS_PER_MS,
                _ => 4 * NS_PER_MS,
            };
            match cycle % 1_000 {
                100 => {
                    track.pause();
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
    assert_eq!(alloc.count_total, 0);
    assert_eq!(track.clock.next_tick(), TickIndex(played));
    assert!(track.clock.dropped().events > 0 && checksum > 0);
}
