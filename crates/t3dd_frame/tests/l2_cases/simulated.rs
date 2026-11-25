//! The logic of the conductor proven in simulated time (`frame.md` amendment 9, point 34): the
//! cycles are led by hand at given instants, a long image is one held a given number of
//! cycles, and no assertion bounds a duration of real time. What the real-time tests of
//! `wakes.rs` show of the timing on a machine at rest, these show of the rules on any machine:
//! no blocking, a lot of steps leaves at the cycle of its step, no wake for a lot of steps due
//! after the next pass of a stage, the same waits an image whatever the tracks. The rigs of
//! each scenario are set up here, for both.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{Nanos, Rate, TrackId};
use t3dd_frame::conductor::{ConductorStatus, FrameSettings, LotKind, MAIN_OUTPUT, OutputId};
use t3dd_frame::ring::FrameRing;

use crate::l2_common::settings::key;
use crate::l2_common::{
    ImageProbe, Lift, Probe, Rig, STEP_120, TestStage, idle_service, image_graph, locked,
    settle_but_held, wait_for, within,
};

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
}

impl Long<'_> {
    /// One cycle at `now`, every lot and image taken back but the long image while it is held:
    /// let go once it has been out `LONG_CYCLES` cycles, then waited for.
    fn cycle(&mut self, rig: &mut Rig, now: Nanos) {
        let made = rig
            .conductor
            .output_images(self.output)
            .map_or(0, |(made, _)| made);
        if made > self.images.done.load(Ordering::Acquire) {
            self.out_for += 1;
        } else {
            self.out_for = 0;
        }
        let held = self.out_for < LONG_CYCLES;
        self.images.hold.store(held, Ordering::Release);
        if !held {
            wait_for("the long image", || {
                self.images.done.load(Ordering::Acquire) >= made
            });
        }
        settle_but_held(rig, now, self.output, self.images);
    }
}

/// The stages of a try with long images, under a track at 120 Hz: here, and in the real-time
/// test of `wakes.rs`, which gives the images their length.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stages {
    /// One stage at 144 Hz, its images long, with `frame.pipeline.slots` asked.
    One(usize),
    /// The master at 144 Hz, its images long; a second at 60 Hz, quick.
    MasterLong,
    /// The master at 144 Hz, quick; a second at 60 Hz, its images long. When the master's
    /// images come back late (in real time, on a loaded machine), the master leaves its newest
    /// slot rather than let the track want one (amendment 9, point 30; without that rule, a
    /// load of 70 to 100 blocked the track at every try).
    SecondLong,
    /// A stage at 144 Hz, quick, declared first; the master at 144 Hz, its images long,
    /// declared second: it still reads first in the ring (amendment 9, point 29).
    MasterDeclaredSecond,
}

/// A try of `Stages`, set up, before its first cycle.
pub(super) struct LongStages {
    /// The rig.
    pub(super) rig: Rig,
    /// What the steps of the track record.
    pub(super) probe: Arc<Probe>,
    /// The track, at 120 Hz.
    pub(super) track: TrackId,
    /// The time the track and the stages start from.
    pub(super) start: Nanos,
    /// What the images of the long stage record.
    pub(super) long: Arc<ImageProbe>,
    /// The master.
    pub(super) master: OutputId,
    /// The second stage, if any.
    pub(super) wall: Option<OutputId>,
    /// The slots asked (`frame.pipeline.slots`).
    pub(super) asked: usize,
}

/// Sets up a try of `stages` under a track at 120 Hz, with room for the steps published while
/// an image is long: no back-pressure holds them.
pub(super) fn long_stages(stages: Stages) -> LongStages {
    let defaults = FrameSettings::default();
    let asked = match stages {
        Stages::One(slots) => slots,
        Stages::MasterLong | Stages::SecondLong | Stages::MasterDeclaredSecond => {
            defaults.pipeline_slots
        }
    };
    let settings = FrameSettings {
        max_pending_ticks: Some(64),
        max_backlog_ticks: Some(256),
        pipeline_slots: asked,
        ..defaults
    };
    let mut rig = Rig::new(4, &settings);
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track("l2.on_time", Rate::whole(120), false, &probe, service);
    let start = rig.conductor.time();
    let long = Arc::new(ImageProbe::default());
    let quick = Arc::new(ImageProbe::default());
    let (first, second) = match stages {
        Stages::One(_) => (&long, None),
        Stages::MasterLong | Stages::MasterDeclaredSecond => (&long, Some(&quick)),
        Stages::SecondLong => (&quick, Some(&long)),
    };
    let declared_first = (stages == Stages::MasterDeclaredSecond).then(|| {
        let graph = rig.install(image_graph(&rig.scheduler, &quick));
        rig.add_stage(key("wall"), TestStage::new(graph, 144, start))
    });
    let graph = rig.install(image_graph(&rig.scheduler, first));
    let master = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 144, start));
    let wall = declared_first.or_else(|| {
        second.map(|images| {
            let graph = rig.install(image_graph(&rig.scheduler, images));
            rig.add_stage(key("wall"), TestStage::new(graph, 60, start))
        })
    });
    LongStages {
        rig,
        probe,
        track,
        start,
        long,
        master,
        wall,
        asked,
    }
}

/// An image longer than the period of its stage never delays the steps (`frame.md`
/// amendment 9, points 23, 27, 28, 29 and 30; DEC-069), in simulated time: at every cycle the
/// lot of the step due leaves, at that cycle; never blocked for want of a slot; the master
/// never skips a step; a second stage, long, skips steps rather than hold the track.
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
    // A long image let go even when an assertion fails first.
    let _lift = Lift::new(&long.hold, false);
    let mut held = Long {
        output: long_output,
        images: &long,
        out_for: 0,
    };
    for step in 0..CYCLES {
        held.cycle(&mut rig, Nanos(start.0 + step * STEP_120));
        // The lot of the step due left at this cycle, and came back: no step waits.
        assert_eq!(
            probe.count_of(track) as u64,
            step + 1,
            "{stages:?}: the step {step} at its cycle"
        );
    }
    assert!(long.images_count() >= 8, "{stages:?}: the long images left");
    let status = rig.conductor.status();
    assert_eq!(status.slot_blocked, 0, "{stages:?}: {status:?}");
    assert_eq!(
        rig.conductor.steps_skipped(master),
        Some(0),
        "{stages:?}: the master skips nothing"
    );
    if stages == Stages::SecondLong {
        // The second stage, long, skipped steps rather than hold the track; counted.
        let skipped = wall.and_then(|wall| rig.conductor.steps_skipped(wall));
        assert!(
            skipped.is_some_and(|skipped| skipped > 0),
            "{stages:?}: {skipped:?} steps skipped"
        );
    }
}

/// A try of a recording that shows every step, set up, before its first cycle: a track at
/// 120 Hz under a quick master at 144 Hz and a recording at 60 Hz whose images are long; here,
/// and in the real-time test of `wakes.rs`, which gives the images their length.
pub(super) struct Recorded {
    /// The rig.
    pub(super) rig: Rig,
    /// What the steps of the track record.
    pub(super) probe: Arc<Probe>,
    /// The track, at 120 Hz.
    pub(super) track: TrackId,
    /// The time the track and the stages start from.
    pub(super) start: Nanos,
    /// What the images of the recording record.
    pub(super) long: Arc<ImageProbe>,
    /// The recording.
    pub(super) recorder: OutputId,
    /// The steps pending at most, in force on the track's clock: the limit asked, if any.
    pub(super) limit: u32,
}

/// Sets up a try of a recording that shows every step, with `settings`.
pub(super) fn recorded(settings: &FrameSettings) -> Recorded {
    let mut rig = Rig::new(4, settings);
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track("l2.recorded", Rate::whole(120), false, &probe, service);
    let start = rig.conductor.time();
    let quick = Arc::new(ImageProbe::default());
    let graph = rig.install(image_graph(&rig.scheduler, &quick));
    rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 144, start));
    let long = Arc::new(ImageProbe::default());
    let graph = rig.install(image_graph(&rig.scheduler, &long));
    let mut recording = TestStage::new(graph, 60, start);
    recording.every_step = true;
    let recorder = rig.add_stage(key("recording"), recording);
    let limit = rig
        .conductor
        .tracks()
        .get(track)
        .map(|track| track.clock.limits().max_pending_ticks);
    let Some(limit) = limit else {
        panic!("the track");
    };
    if let Some(asked) = settings.max_pending_ticks {
        assert_eq!(limit, asked, "the limit asked is the one in force");
    }
    Recorded {
        rig,
        probe,
        track,
        start,
        long,
        recorder,
        limit,
    }
}

/// The steps the images of `images` showed, all told.
pub(super) fn shown_steps(images: &ImageProbe) -> u64 {
    locked(&images.images)
        .iter()
        .map(|image| u64::from(image.ticks()))
        .sum()
}

/// A stage that must show every step never skips one, in simulated time (`frame.md`
/// amendment 9, points 28 and 30): its slots are never taken back, and it holds the track by
/// `max_pending_ticks` (`pending_blocked`) with slots to spare and few steps pending allowed,
/// never by the want of a slot; with the defaults, by neither.
#[test]
fn a_stage_of_every_step_skips_nothing_in_simulated_time() {
    within(|| {
        let defaults = FrameSettings::default();
        let status = every_step_in_simulated_time(&defaults);
        assert_eq!(status.pending_blocked, 0, "{status:?}");
        let settings = FrameSettings {
            max_pending_ticks: Some(4),
            pipeline_slots: 16,
            ..defaults
        };
        let status = every_step_in_simulated_time(&settings);
        assert_eq!(status.slot_blocked, 0, "{status:?}");
        assert!(status.pending_blocked > 0, "{status:?}");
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
    // A long image let go even when an assertion fails first.
    let _lift = Lift::new(&long.hold, false);
    let mut held = Long {
        output: recorder,
        images: &long,
        out_for: 0,
    };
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
    // Paused, the track publishes nothing more: the recording shows every step played.
    if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
        let _ = track.pause();
    }
    let played = probe.count_of(track) as u64;
    long.hold.store(false, Ordering::Release);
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

/// `tracks` tracks at 120 steps a second and a stage at 240 images a second, set up, before
/// their first cycle; here, and in the real-time test of `wakes.rs`, which gives the steps and
/// the images their length.
pub(super) struct ManyTracks {
    /// The rig.
    pub(super) rig: Rig,
    /// What the steps of the tracks record.
    pub(super) probe: Arc<Probe>,
    /// The time the tracks and the stage start from.
    pub(super) start: Nanos,
    /// What the images of the stage record.
    pub(super) images: Arc<ImageProbe>,
    /// The stage, which still asks for a late image rather than skip it.
    pub(super) output: OutputId,
}

/// Sets up `tracks` tracks at 120 steps a second under a stage at 240 images a second.
pub(super) fn many_tracks(tracks: u16) -> ManyTracks {
    let mut rig = Rig::new(4, &FrameSettings::default());
    let probe = Arc::new(Probe::default());
    for rank in 0..tracks {
        let service = idle_service(&rig.scheduler);
        let _ = rig.add_track(
            &format!("l2.many{rank}"),
            Rate::whole(120),
            false,
            &probe,
            service,
        );
    }
    let start = rig.conductor.time();
    let images = Arc::new(ImageProbe::default());
    let graph = rig.install(image_graph(&rig.scheduler, &images));
    let mut stage = TestStage::new(graph, 240, start);
    stage.catch_up = true;
    let output = rig.add_stage(MAIN_OUTPUT, stage);
    ManyTracks {
        rig,
        probe,
        start,
        images,
        output,
    }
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
    let made = |rig: &Rig| {
        rig.conductor
            .output_images(output)
            .map_or(0, |(made, _)| made)
    };
    let mut waits = Waits::default();
    let mut now = start;
    // The instant the image in flight comes back.
    let mut image_back: Option<Nanos> = None;
    images.hold.store(true, Ordering::Release);
    while waits.images < 120 {
        // The image back by now: let go, waited for, taken back by this cycle.
        if image_back.is_some_and(|back| back <= now) {
            images.hold.store(false, Ordering::Release);
            let out = made(&rig);
            wait_for("the image", || images.done.load(Ordering::Acquire) >= out);
            images.hold.store(true, Ordering::Release);
            image_back = None;
        }
        let before = made(&rig);
        let report = match rig.conductor.cycle(&rig.scheduler, &mut rig.services, now) {
            Ok(report) => report,
            Err(error) => panic!("{error}"),
        };
        if made(&rig) > before {
            image_back = Some(Nanos(now.0 + IMAGE_NS));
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
        let next = if steps_out && kinds.has(LotKind::Step) {
            waits.by_steps += 1;
            Nanos(now.0 + 1)
        } else {
            let by_image = image_back.filter(|_| kinds.has(LotKind::Image));
            match (until, by_image) {
                (Some(until), Some(back)) => until.min(back),
                (Some(at), None) | (None, Some(at)) => at,
                (None, None) => panic!("a sleep without end: {kinds:?}"),
            }
        };
        now = Nanos(next.0.max(now.0 + 1));
    }
    images.hold.store(false, Ordering::Release);
    waits
}

/// While the loop waits for an image, a lot of steps that comes back, not due before the next
/// pass of the stage, wakes nothing (`frame.md` amendment 9, point 17), in simulated time: no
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
