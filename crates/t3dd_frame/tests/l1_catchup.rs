//! Catching up, dropping time, resuming without a burst, the segment index of a slot that
//! never grows, and a time scale that changes nothing the simulation computes
//! (`docs/design/frame.md` §3.3, §3.6, §12). The conductor is played by the test: it wakes
//! when told, plans a lot, and the lot ends at once.

use t3dd_base::{Nanos, Rate, TickIndex};
use t3dd_collections::intern;
use t3dd_frame::clock::{
    CatchupLimits, ClockMode, ClockSettings, DropCause, LotPlan, SimSpeed, StepMode, TimeDropped,
    TrackClock, VariableBounds, ticks_per_job_for_span,
};
use t3dd_frame::settings::FrameSimSettings;
use t3dd_frame::track::{SimTrack, TrackRole, TrackSpec, TrackState};

/// The lots of lag a track tolerates: the declared default of `frame.sim.backlog_lots`.
const BACKLOG_LOTS: u32 = FrameSimSettings::BACKLOG_LOTS_DEFAULT;

/// The divisor of a variable step the tests take.
const MIN_STEP_FRACTION: core::num::NonZeroU32 = core::num::NonZeroU32::new(64).unwrap();

/// The default of `frame.sim.catchup_span_ms` (§9).
const CATCHUP_SPAN_MS: u32 = 67;

/// Nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// The settings of a clock at `rate`, every catch-up limit `auto`, at `speed`.
fn settings(rate: Rate, speed: SimSpeed) -> ClockSettings {
    ClockSettings {
        mode: ClockMode::Realtime,
        speed,
        limits: CatchupLimits::derived(ticks_per_job_for_span(rate, CATCHUP_SPAN_MS), BACKLOG_LOTS),
        variable: VariableBounds {
            min_step_fraction: MIN_STEP_FRACTION,
            max_step_ticks: 8,
        },
        lockstep_substeps: 1,
    }
}

/// A clock at `hz` per second, born at real instant zero.
fn clock(hz: u32) -> TrackClock {
    let rate = Rate::whole(hz);
    TrackClock::new(
        rate,
        StepMode::Fixed,
        settings(rate, SimSpeed::NORMAL),
        Nanos(0),
    )
}

/// What a conductor woken at `now` does: lots until none is due, each ending at once, with
/// no step pending at the output. The lots played and the time dropped.
fn wake(clock: &mut TrackClock, now: Nanos) -> (Vec<u32>, Vec<TimeDropped>) {
    let mut lots = Vec::new();
    let mut dropped = Vec::new();
    loop {
        let plan = clock.plan_lot(now, 0);
        dropped.extend(plan.dropped);
        if plan.ticks == 0 {
            return (lots, dropped);
        }
        lots.push(plan.ticks);
        clock.complete_lot(&plan, plan.ticks);
    }
}

/// Plays the steps on time for a second: one lot of one step at each due instant.
fn on_time_for_a_second(clock: &mut TrackClock, hz: u32) {
    for _ in 0..hz {
        let due = clock.due_at(clock.next_tick());
        let (lots, dropped) = wake(clock, due);
        assert_eq!(lots, [1]);
        assert!(dropped.is_empty());
    }
}

/// The real instant `lag_ms` after the next step was due.
fn late_by(clock: &TrackClock, lag_ms: u64) -> Nanos {
    Nanos(clock.due_at(clock.next_tick()).0 + lag_ms * NS_PER_MS)
}

#[test]
fn catchup_follows_rate() {
    for (hz, job) in [(60, 4), (120, 8), (240, 16)] {
        let mut clock = clock(hz);
        assert_eq!(clock.limits().max_ticks_per_job, job, "{hz}");
        assert_eq!(clock.limits().max_backlog_ticks, 2 * job, "{hz}");
        on_time_for_a_second(&mut clock, hz);

        // A hitch of 50 ms: caught up by lots of at most `job` steps, nothing dropped.
        let first = clock.next_tick();
        let now = late_by(&clock, 50);
        let (lots, dropped) = wake(&mut clock, now);
        assert!(dropped.is_empty(), "{hz}: 50 ms dropped nothing");
        assert!(lots.iter().all(|lot| *lot <= job), "{hz}: {lots:?}");
        assert_eq!(lots.first().copied(), Some(job.min(lots.iter().sum())));
        let played: u32 = lots.iter().sum();
        // Every step due by then is played: 50 ms of them, and the one due at the start.
        assert_eq!(u64::from(played), 50 * u64::from(hz) / 1_000 + 1, "{hz}");
        assert_eq!(clock.next_tick().0 - first.0, u64::from(played));
        assert!(clock.due_at(clock.next_tick()) > now, "{hz}: caught up");

        // The same lag is tolerated at every rate: 133 ms caught up, 134 ms dropped.
        on_time_for_a_second(&mut clock, hz);
        let now = late_by(&clock, 133);
        let (_, dropped) = wake(&mut clock, now);
        assert!(dropped.is_empty(), "{hz}: 133 ms dropped nothing");
        on_time_for_a_second(&mut clock, hz);
        let now = late_by(&clock, 134);
        let (_, dropped) = wake(&mut clock, now);
        assert_eq!(dropped.len(), 1, "{hz}: 134 ms dropped");

        // A hitch of 200 ms: dropped, counted, at every rate.
        on_time_for_a_second(&mut clock, hz);
        let before = clock.dropped();
        let now = late_by(&clock, 200);
        let (lots, dropped) = wake(&mut clock, now);
        assert_eq!(lots, [1], "{hz}: one step, now");
        let [drop] = dropped.as_slice() else {
            panic!("{hz}: one drop, not {dropped:?}");
        };
        assert_eq!(drop.ticks, 200 * u64::from(hz) / 1_000, "{hz}");
        assert!(drop.real_ns >= 133 * NS_PER_MS, "{hz}: {drop:?}");
        assert_eq!(drop.cause, DropCause::SimulationLate);
        assert_eq!(clock.dropped().events, before.events + 1);
        assert_eq!(clock.dropped().ticks, before.ticks + drop.ticks);
    }
}

#[test]
fn dropped_time_restarts_on_time() {
    let mut clock = clock(120);
    on_time_for_a_second(&mut clock, 120);
    let next = clock.next_tick();
    // 205 ms late: 205 ms dropped, the lag of the first step not begun — not the 200 ms the
    // 24 dropped steps last.
    let now = late_by(&clock, 205);
    let (lots, dropped) = wake(&mut clock, now);
    assert_eq!(lots, [1]);
    let [drop] = dropped.as_slice() else {
        panic!("one drop, not {dropped:?}");
    };
    assert_eq!((drop.ticks, drop.real_ns), (24, 205 * NS_PER_MS));
    // The step after the dropped lag is the next one, and nothing is skipped of what the
    // simulation computes: the steps go on from the same index, the next due one step on.
    assert_eq!(clock.next_tick(), TickIndex(next.0 + 1));
    let period = clock.due_at(clock.next_tick()).0 - now.0;
    assert!(period == 8_333_333 || period == 8_333_334, "{period}");
    on_time_for_a_second(&mut clock, 120);

    // A lag grown because the output takes no slot is dropped with that cause.
    let pending = clock.limits().max_pending_ticks;
    let plan = clock.plan_lot(late_by(&clock, 500), pending);
    assert_eq!(plan.ticks, 0);
    let Some(drop) = plan.dropped else {
        panic!("the lag is dropped");
    };
    assert_eq!(drop.cause, DropCause::OutputLate);
}

#[test]
fn resume_has_no_burst() {
    let rate = Rate::whole(120);
    let spec = TrackSpec {
        name: intern("l1.resume").unwrap_or_else(|error| panic!("{error}")),
        rate,
        step_mode: StepMode::Fixed,
        paused: false,
        role: TrackRole::Authority,
    };
    let mut track = SimTrack::new(spec, settings(rate, SimSpeed::NORMAL), Nanos(0));
    let plan = track.plan_lot(Nanos(0), 0);
    track.clock.complete_lot(&plan, plan.ticks);
    let at = track.pause();
    assert_eq!(track.state, TrackState::Paused { at });
    // Ten seconds in pause: no step.
    let later = Nanos(10_000 * NS_PER_MS);
    assert_eq!(track.plan_lot(later, 0).ticks, 0);
    // Resumed: one step, due now; no burst of the ten seconds, nothing dropped.
    track.resume(later);
    assert_eq!(track.clock.due_at(track.clock.next_tick()), later);
    let plan = track.plan_lot(later, 0);
    assert_eq!((plan.ticks, plan.dropped), (1, None));
    assert_eq!(plan.first, at);
    assert_eq!(track.clock.dropped().events, 0);
    // Resuming a track already awake changes nothing: its steps keep their time.
    track.clock.complete_lot(&plan, plan.ticks);
    let due = track.clock.due_at(track.clock.next_tick());
    track.resume(Nanos(later.0 + 1_000 * NS_PER_MS));
    assert_eq!(track.clock.due_at(track.clock.next_tick()), due);
}

/// The segment index of a slot: one place per step published, reserved for
/// `max_pending_ticks` places when the ring is loaded, and never more.
struct SegmentIndex {
    steps: Vec<TickIndex>,
}

impl SegmentIndex {
    fn reserved(capacity: u32) -> Self {
        Self {
            steps: Vec::with_capacity(usize::try_from(capacity).unwrap_or(usize::MAX)),
        }
    }

    fn pending(&self) -> u32 {
        u32::try_from(self.steps.len()).unwrap_or(u32::MAX)
    }

    /// What the lot of `plan` publishes; the output, stalled, takes nothing.
    fn publish(&mut self, plan: &LotPlan) {
        let capacity = self.steps.capacity();
        for index in 0..plan.ticks {
            self.steps.push(plan.clock(index).tick);
        }
        assert!(
            self.steps.len() <= capacity,
            "a slot holds its reserved steps"
        );
        assert_eq!(self.steps.capacity(), capacity, "the index never grows");
    }
}

/// The conductor with a stalled output, woken every `every_ms` ms for a second from
/// `start_ms`, playing every lot it may at each wake: the most steps in a lot.
fn stalled(clock: &mut TrackClock, index: &mut SegmentIndex, start_ms: u64, every_ms: u64) -> u32 {
    let mut largest = 0;
    for at in (start_ms..start_ms + 1_000).step_by(usize::try_from(every_ms).unwrap_or(1)) {
        loop {
            let plan = clock.plan_lot(Nanos(at * NS_PER_MS), index.pending());
            if plan.ticks == 0 {
                break;
            }
            index.publish(&plan);
            clock.complete_lot(&plan, plan.ticks);
            largest = largest.max(plan.ticks);
        }
    }
    largest
}

#[test]
fn segment_index_never_grows() {
    let rate = Rate::whole(120);
    let mut clock = clock(120);
    let mut index = SegmentIndex::reserved(clock.limits().max_pending_ticks);

    // The output stalls: the slot fills to its reserved steps, then the lag is dropped.
    let alloc = allocation_counter::measure(|| {
        assert_eq!(stalled(&mut clock, &mut index, 0, 100), 8);
    });
    assert_eq!(alloc.count_total, 0);
    assert_eq!(index.pending(), 16);
    assert!(clock.dropped().events > 0);

    // The author raises the three limits while the track runs. That a raised value waits
    // for the reload of the ring is the registry's, proved with the declarations (frame-L6);
    // what this proves is the clock's part: until it is given new limits, the running ones
    // hold, the slot never takes more steps, and nothing allocates.
    let raised = CatchupLimits {
        max_ticks_per_job: 12,
        max_backlog_ticks: 24,
        max_pending_ticks: 24,
    };
    index.steps.clear();
    let alloc = allocation_counter::measure(|| {
        assert!(stalled(&mut clock, &mut index, 1_000, 150) <= 8);
    });
    assert_eq!(alloc.count_total, 0);
    assert_eq!(index.pending(), 16);

    // The service point reloads the ring: the index is reserved for the new limit, then the
    // new limits run.
    index = SegmentIndex::reserved(raised.max_pending_ticks);
    clock.reload_limits(raised);
    let largest = stalled(&mut clock, &mut index, 2_000, 150);
    assert_eq!((largest, index.pending()), (12, 24));

    // The limits back to `auto`, and the rate from 120 to 240: the derived limits double
    // (8 to 16 steps per lot), but only from the reload of the clock and the ring.
    let doubled = Rate::whole(240);
    let derived = CatchupLimits::derived(
        ticks_per_job_for_span(doubled, CATCHUP_SPAN_MS),
        BACKLOG_LOTS,
    );
    assert_eq!(derived.max_ticks_per_job, 16);
    index.steps.clear();
    let largest = stalled(&mut clock, &mut index, 3_000, 150);
    assert_eq!((largest, index.pending()), (12, 24));
    assert_eq!(clock.rate(), rate);
    index = SegmentIndex::reserved(derived.max_pending_ticks);
    let first = clock.reload_rate(doubled, Nanos(4_000 * NS_PER_MS));
    clock.reload_limits(derived);
    assert_eq!(first, clock.next_tick());
    let largest = stalled(&mut clock, &mut index, 4_000, 100);
    assert_eq!((largest, index.pending()), (16, 32));
    assert_eq!(clock.rate(), doubled);
}

/// A world that integrates the clock and the step it is given, as the systems of a
/// simulation would: its state depends on what each step computes, never on when it ran.
#[derive(Clone, Debug, PartialEq)]
struct FakeWorld {
    position_bits: u64,
    fingerprint: u64,
}

impl FakeWorld {
    fn step(&mut self, plan: &LotPlan, index: u32) {
        let clock = plan.clock(index);
        let velocity = f64::from(u32::try_from(clock.tick.0 % 17).unwrap_or(0)) - 8.0;
        let position = f64::from_bits(self.position_bits) + velocity * plan.step.seconds_f64;
        self.position_bits = position.to_bits();
        for word in [
            clock.tick.0,
            clock.start.0,
            clock.end.0,
            plan.step.duration_ns,
        ] {
            self.fingerprint = (self.fingerprint ^ word).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[test]
fn time_scale_does_not_change_results() {
    let rate = Rate::whole(120);
    let mut results = Vec::new();
    let mut spans = Vec::new();
    for scale in [0.25, 1.0, 8.0] {
        let Some(speed) = SimSpeed::new(scale) else {
            panic!("{scale} is a speed");
        };
        let mut clock = TrackClock::new(rate, StepMode::Fixed, settings(rate, speed), Nanos(0));
        let mut world = FakeWorld {
            position_bits: 0.0_f64.to_bits(),
            fingerprint: 0xcbf2_9ce4_8422_2325,
        };
        // The conductor wakes at uneven instants, as a real one does.
        let mut now = 0;
        let mut draw = 0x9e37_79b9_u64;
        while clock.next_tick().0 < 1_000 {
            draw = draw.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            now += (draw >> 33) % (10 * NS_PER_MS) + 1;
            let plan = clock.plan_lot(Nanos(now), 0);
            let ticks = plan
                .ticks
                .min(u32::try_from(1_000 - plan.first.0).unwrap_or(0));
            for index in 0..ticks {
                world.step(&plan, index);
            }
            clock.complete_lot(&plan, ticks);
        }
        results.push(world);
        spans.push(now);
    }
    assert!(
        results.windows(2).all(|pair| pair[0] == pair[1]),
        "{results:?}"
    );
    // The scale spaced the steps: a quarter of the speed took about four times as long.
    assert!(
        spans[0] > 3 * spans[1] && spans[1] > 6 * spans[2],
        "{spans:?}"
    );
}

/// A track at 120 per second driven by a source at 24, at `speed`: the source jumps from
/// image 9 to image `to` while the conductor reads the real instant `skip_at`. The time
/// dropped.
fn external_skip(speed: SimSpeed, to: u64, skip_at: Nanos) -> TimeDropped {
    let rate = Rate::whole(120);
    let mut clock = TrackClock::new(rate, StepMode::Fixed, settings(rate, speed), Nanos(0));
    clock.set_mode(ClockMode::External, Nanos(0));
    clock.set_external_source(Rate::whole(24));
    let beat = |clock: &mut TrackClock, image: u64, now: Nanos| {
        clock.external_beat(Some(image));
        wake(clock, now).1
    };
    for image in 0..10 {
        assert!(beat(&mut clock, image, Nanos(image * 41 * NS_PER_MS)).is_empty());
    }
    // Five steps per image: steps 0 to 45 played, step 46 (383.3 ms) the next.
    assert_eq!(clock.next_tick(), TickIndex(46));
    let dropped = beat(&mut clock, to, skip_at);
    let [drop] = dropped.as_slice() else {
        panic!("one drop, not {dropped:?}");
    };
    *drop
}

#[test]
fn external_drop_is_measured_in_the_source_time() {
    // Image 15 is at 625 ms of the source, and step 46 starts at 383 333 333 ns: the lag of
    // the first step not begun, the five images skipped and the part of an image before
    // them, whatever real time the conductor reads.
    let expected = 625 * NS_PER_MS - 383_333_333;
    let on_time = external_skip(SimSpeed::NORMAL, 15, Nanos(625 * NS_PER_MS));
    assert_eq!(on_time.real_ns, expected);
    assert!(on_time.real_ns > 5 * 41_666_666 && on_time.real_ns <= 6 * 41_666_667);
    // The speed of the track does not pace a source: the same time.
    let Some(half) = SimSpeed::new(0.5) else {
        panic!("0.5 is a speed");
    };
    assert_eq!(
        external_skip(half, 15, Nanos(625 * NS_PER_MS)).real_ns,
        expected
    );
    // The source paused ten seconds of real time before it skipped: the same time.
    assert_eq!(
        external_skip(SimSpeed::NORMAL, 15, Nanos(10_625 * NS_PER_MS)).real_ns,
        expected
    );
    // Image 14 is at 583 333 333⅓ ns of the source, rounded up to the nanosecond:
    // 583 333 334 − 383 333 333 ns dropped, not a nanosecond less.
    assert_eq!(
        external_skip(SimSpeed::NORMAL, 14, Nanos(584 * NS_PER_MS)).real_ns,
        200_000_001
    );
}
