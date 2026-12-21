//! The logic of the conductor proven in simulated time (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 9, point 34): the
//! cycles are led by hand at given instants, a long image is one held a given number of
//! cycles, and no assertion bounds a duration of real time. What the real-time tests of
//! `wakes.rs` show of the timing on a machine at rest, these show of the rules on any machine:
//! no blocking, a lot of steps leaves at the cycle of its step, no wake for a lot of steps due
//! after the next pass of a stage, the same waits an image whatever the tracks. The rigs of
//! each scenario are set up in `l2_common::scenarios`, for both.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos, Rate};
use t3dd_frame::conductor::{ConductorStatus, FrameSettings, LotKind, MAIN_OUTPUT, OutputId};
use t3dd_frame::ring::FrameRing;

use crate::l2_common::scenarios::{
    LongStages, ManyTracks, Recorded, Stages, long_stages, many_tracks, recorded, shown_steps,
};
use crate::l2_common::{
    ImageProbe, Probe, Rig, STEP_120, idle_service, images_made, settle_but_held, wait_for, within,
};
use t3dd_base::test_support::Lift;

/// The cycles a long image is held: four steps at 120 Hz, about 33 ms, longer than the period
/// of a stage at 144 or 60 images a second.
const LONG_CYCLES: u32 = 4;

/// The cycles each try plays.
const CYCLES: u64 = 60;

/// A long stage: its images held `LONG_CYCLES` cycles each.
struct Long<'a> {
    output: OutputId,
    images: &'a ImageProbe,
    /// The cycles its image in flight has been out.
    out_for: u32,
    /// The hold of its image in flight, lowered as it falls, even when an assertion fails
    /// first.
    held: Option<Lift<'a>>,
}

impl<'a> Long<'a> {
    /// The stage `output`, whose images record in `images`: held from now on.
    fn new(output: OutputId, images: &'a ImageProbe) -> Self {
        Long {
            output,
            images,
            out_for: 0,
            held: Some(Lift::holding(&images.hold)),
        }
    }

    /// One cycle at `now`, every lot and image taken back but the long image while it is held:
    /// let go once it has been out `LONG_CYCLES` cycles, then waited for. The next image, were
    /// it to leave at this cycle, is held in its turn: every image of the stage is long.
    fn cycle(&mut self, rig: &mut Rig, now: Nanos) {
        let made = images_made(rig, self.output);
        if made > self.images.done.load(Ordering::Acquire) {
            self.out_for += 1;
        } else {
            self.out_for = 0;
        }
        if self.out_for >= LONG_CYCLES {
            self.held = None;
            wait_for("the long image", || {
                self.images.done.load(Ordering::Acquire) >= made
            });
            self.held = Some(Lift::holding(&self.images.hold));
            self.out_for = 0;
        }
        settle_but_held(rig, now, self.output, self.images);
    }
}

/// An image longer than the period of its stage never delays the steps (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
/// amendment 9, points 23, 27, 28, 29 and 30; DEC-069), in simulated time: at every cycle the
/// lot of the step due leaves, at that cycle; never blocked for want of a slot; a master in time
/// never skips a step; a long stage, the master included, skips steps rather than hold the track.
#[test]
fn long_images_never_delay_the_steps_in_simulated_time() {
    within(|| {
        for stages in [
            Stages::One(3),
            Stages::One(8),
            Stages::MasterLong,
            Stages::SecondLong,
            Stages::MasterDeclaredSecond,
        ] {
            long_images_in_simulated_time(stages);
        }
    });
}

/// One try of `stages` under a track at 120 Hz, `CYCLES` cycles a step apart.
fn long_images_in_simulated_time(stages: Stages) {
    let LongStages {
        mut rig,
        probe,
        track,
        start,
        long,
        master,
        wall,
        ..
    } = long_stages(stages);
    let long_output = match stages {
        Stages::SecondLong => wall,
        _ => Some(master),
    };
    let Some(long_output) = long_output else {
        panic!("{stages:?}: the long stage");
    };
    let mut held = Long::new(long_output, &long);
    for step in 0..CYCLES {
        let now = start.saturating_add(NanoDuration(step * STEP_120));
        held.cycle(&mut rig, now);
        // The lot of the step due left at this cycle, and came back: no step waits.
        assert_eq!(
            probe.count_of(track) as u64,
            step + 1,
            "{stages:?}: the step {step} at its cycle"
        );
        // The loop would sleep at most to the next step, whatever image is out (points 19 and
        // 23): read after one more cycle at the same instant, which launches nothing.
        let report = rig.cycle(now);
        assert_eq!(
            report.launched, 0,
            "{stages:?}: the cycle of more, at the step {step}"
        );
        let next_step = start.0 + (step + 1) * STEP_120;
        let (_, until) = rig.conductor.wakes_awaited(report.deadline);
        assert!(
            until.is_some_and(|until| until.0 <= next_step),
            "{stages:?}: at the step {step}, a sleep to {until:?}, the next step at {next_step}"
        );
    }
    assert!(long.images_count() >= 8, "{stages:?}: the long images left");
    let status = rig.conductor.status();
    assert_eq!(status.holds.slot_blocked, 0, "{stages:?}: {status:?}");
    if stages == Stages::SecondLong {
        assert_eq!(
            rig.conductor.steps_skipped(master),
            Some(0),
            "{stages:?}: the master, in time, skips nothing"
        );
        // The second stage, long, skipped steps rather than hold the track; counted.
        let skipped = wall.and_then(|wall| rig.conductor.steps_skipped(wall));
        assert!(
            skipped.is_some_and(|skipped| skipped > 0),
            "{stages:?}: {skipped:?} steps skipped"
        );
    }
    if stages == Stages::MasterLong {
        // The master, long, skipped steps rather than hold the track; counted.
        let skipped = rig.conductor.steps_skipped(master);
        assert!(
            skipped.is_some_and(|skipped| skipped > 0),
            "{stages:?}: {skipped:?} steps skipped"
        );
    }
}

/// A stage that must show every step never skips one, in simulated time (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
/// amendment 9, points 28 and 30): its slots are never taken back, and it holds the track by
/// `max_pending_ticks` (`pending_blocked`) with slots to spare and few steps pending allowed,
/// never by the want of a slot; with the defaults, by neither. The want of a slot is checked by
/// each try, whatever its settings: in simulated time, the recording's slots never run out.
#[test]
fn a_stage_of_every_step_skips_nothing_in_simulated_time() {
    within(|| {
        assert_eq!(super::every_step_kept(every_step_in_simulated_time), Ok(()));
    });
}

/// A try of `recorded` with `settings`, its recording's images held `LONG_CYCLES` cycles: the
/// track goes on, the recording skips nothing and shows every step played, once; never more
/// steps wait than the limit in force. Gives what held the track.
fn every_step_in_simulated_time(settings: &FrameSettings) -> ConductorStatus {
    let Recorded {
        mut rig,
        probe,
        track,
        start,
        long,
        recorder,
        limit,
    } = recorded(settings);
    let mut held = Long::new(recorder, &long);
    let mut now = start.0;
    for _ in 0..CYCLES {
        held.cycle(&mut rig, Nanos(now));
        let pending = rig.conductor.ring(track).map(FrameRing::pending_ticks);
        assert!(
            pending.is_some_and(|pending| pending <= limit),
            "{pending:?} pending, {limit} at most"
        );
        now += STEP_120;
    }
    assert!(probe.count_of(track) >= 40, "the track goes on");
    assert_eq!(
        rig.conductor.steps_skipped(recorder),
        Some(0),
        "nothing skipped"
    );
    let status = rig.conductor.status();
    assert_eq!(
        status.holds.slot_blocked, 0,
        "held for want of a slot: {status:?}"
    );
    // Paused, the track publishes nothing more: the recording shows every step played.
    let _ = rig.sim_mut(track).pause(Nanos(now));
    let played = probe.count_of(track) as u64;
    drop(held);
    for _ in 0..CYCLES {
        if shown_steps(&long) >= played {
            break;
        }
        rig.settle(Nanos(now));
        now += STEP_120;
    }
    assert_eq!(shown_steps(&long), played, "every step, once");
    status
}

/// The length of an image of `wakes_in_simulated_time`: 2 ms, less than the period of its
/// stage at 240 images a second.
const IMAGE_NS: u64 = 2_000_000;

/// What the loop's waits were in `wakes_in_simulated_time`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Waits {
    /// The waits.
    waits: u64,
    /// Those a lot of steps would have ended.
    by_steps: u64,
    /// The images made.
    images: u64,
}

/// The waits of the conductor's loop, played in simulated time on `many_tracks`. After each
/// cycle, the loop would sleep to the instant `wakes_awaited` gives, or until a lot of a kind
/// it gives comes back: the lots of steps at once, the image `IMAGE_NS` after it left. The next
/// cycle is at the earliest of them.
fn wakes_in_simulated_time(tracks: u16) -> Waits {
    let ManyTracks {
        mut rig,
        start,
        images,
        output,
        ..
    } = many_tracks(tracks);
    let mut waits = Waits::default();
    let mut now = start;
    // The instant the image in flight comes back.
    let mut image_back: Option<Nanos> = None;
    // The image let go even when an assertion fails first.
    let mut held = Some(Lift::holding(&images.hold));
    while waits.images < 120 {
        // The image back by now: let go, then waited for at the port (the lots of steps of the
        // cycle before are there already), so that this cycle takes it back.
        if image_back.is_some_and(|back| back <= now) {
            drop(held.take());
            rig.wait_lots_back("the image");
            held = Some(Lift::holding(&images.hold));
            image_back = None;
        }
        let before = images_made(&rig, output);
        let report = rig.cycle(now);
        if images_made(&rig, output) > before {
            image_back = Some(now.saturating_add(NanoDuration(IMAGE_NS)));
            waits.images += 1;
        }
        // The lots of steps of this cycle come back at once.
        let held = u64::from(image_back.is_some());
        wait_for("the lots of steps", || {
            rig.conductor.lots_back() as u64 + held >= rig.conductor.in_flight() as u64
        });
        let steps_out = rig.conductor.in_flight() as u64 > held;
        let (kinds, until) = rig.conductor.wakes_awaited(report.deadline);
        waits.waits += 1;
        let next = if steps_out && kinds.contains(LotKind::Step) {
            waits.by_steps += 1;
            now.saturating_add(NanoDuration(1))
        } else {
            let by_image = image_back.filter(|_| kinds.contains(LotKind::Image));
            match (until, by_image) {
                (Some(until), Some(back)) => until.min(back),
                (Some(at), None) | (None, Some(at)) => at,
                (None, None) => panic!("a sleep without end: {kinds:?}"),
            }
        };
        now = Nanos(next.0.max(now.0 + 1));
    }
    waits
}

/// While the loop waits for an image, a lot of steps that comes back, not due before the next
/// pass of the stage, wakes nothing (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 9, point 17), in simulated time: no
/// wait is ended by a lot of steps, and the waits an image are the same with one track and
/// with eight.
#[test]
fn step_lots_do_not_wake_a_conductor_waiting_for_an_image_in_simulated_time() {
    within(|| {
        let one = wakes_in_simulated_time(1);
        let eight = wakes_in_simulated_time(8);
        assert_eq!(one.by_steps, 0, "{one:?}");
        assert_eq!(eight.by_steps, 0, "{eight:?}");
        assert_eq!(one.waits, eight.waits, "one track {one:?}, eight {eight:?}");
        // About two waits an image: to its return, then to the next pass of its stage.
        assert!(one.waits <= 3 * one.images, "{one:?}");
    });
}

/// Whether, a lot of a track B at 1 Hz held out, the loop would be woken by the return of a lot
/// of steps; `waiting`: a track A waits on B by its hook (« not yet »). A third track, at
/// 120 Hz, gives the loop a deadline long before B's next step.
fn steps_awaited_with_a_lot_held(waiting: bool) -> bool {
    let mut rig = Rig::new(4, &FrameSettings::default());
    let probe = Arc::new(Probe::default());
    let awaited_probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let a = rig.add_track("l2.waiting", Rate::whole(120), false, &probe, service);
    let service = idle_service(&rig.scheduler);
    let b = rig.add_track("l2.awaited", Rate::whole(1), false, &awaited_probe, service);
    let service = idle_service(&rig.scheduler);
    let _c = rig.add_track("l2.pacing", Rate::whole(120), false, &probe, service);
    if waiting {
        rig.hold_at_home(a, b);
    }
    let _lift = Lift::holding(&awaited_probe.hold);
    let start = rig.conductor.time();
    rig.cycle(start);
    // Every lot back but B's, then taken back: the deadline is the pacing track's next step.
    wait_for("every lot back but B's", || {
        rig.conductor.lots_back() + 1 >= rig.conductor.in_flight()
    });
    let report = rig.cycle(start);
    assert!(rig.conductor.in_flight_of(b), "B's lot out");
    assert_eq!(rig.conductor.in_flight(), 1, "B's lot alone");
    let (kinds, _) = rig.conductor.wakes_awaited(report.deadline);
    kinds.contains(LotKind::Step)
}

/// A lot another track waits on wakes the loop by its return, even when its own next step is
/// due long after the deadline (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 9, point 2), in simulated time; not
/// awaited when no track waits on it.
#[test]
fn a_lot_another_track_waits_on_is_awaited_in_simulated_time() {
    within(|| {
        assert!(steps_awaited_with_a_lot_held(true), "waited on: awaited");
        assert!(!steps_awaited_with_a_lot_held(false), "waited on by none");
    });
}

/// Whether, an image of a stage at `hz` held out under a track at 30 Hz, the loop would be
/// woken by its return.
fn image_awaited_with_a_stage_at(hz: u32) -> bool {
    let mut rig = Rig::new(4, &FrameSettings::default());
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let _track = rig.add_track("l2.slow", Rate::whole(30), false, &probe, service);
    let start = rig.conductor.time();
    let (images, output) = rig.add_image_stage(MAIN_OUTPUT, hz, start);
    let _lift = Lift::holding(&images.hold);
    settle_but_held(&mut rig, start, output, &images);
    assert_eq!(images_made(&rig, output), 1, "the image out");
    let report = rig.cycle(start);
    let (kinds, _) = rig.conductor.wakes_awaited(report.deadline);
    kinds.contains(LotKind::Image)
}

/// An image in flight whose stage is due again before the deadline wakes the loop by its
/// return (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 9, point 1), in simulated time: a stage at 240 images a second
/// under a track at 30 Hz; not one due again only after the deadline, at 10 images a second.
#[test]
fn an_image_due_again_before_the_deadline_is_awaited_in_simulated_time() {
    within(|| {
        assert!(
            image_awaited_with_a_stage_at(240),
            "due again before the deadline"
        );
        assert!(
            !image_awaited_with_a_stage_at(10),
            "due again after the deadline"
        );
    });
}
