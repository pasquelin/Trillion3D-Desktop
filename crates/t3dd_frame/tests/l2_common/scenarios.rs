//! The rigs of the scenarios that the tests in simulated time (`l2_cases::simulated`) and their
//! real-time twins (`l2_cases::wakes`, run by the step `frame-realtime`) share: set up here,
//! once; each test gives the images their length.

use std::sync::Arc;

use t3dd_base::{Nanos, Rate, TrackId};
use t3dd_frame::conductor::{FrameSettings, MAIN_OUTPUT, OutputId};

use super::settings::key;
use super::{ImageProbe, Probe, Rig, TestStage, idle_service, image_graph, locked};

/// The stages of a try with long images, under a track at 120 Hz: for the tests in simulated
/// time and their real-time twins, which give the images their length.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stages {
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
pub struct LongStages {
    /// The rig.
    pub rig: Rig,
    /// What the steps of the track record.
    pub probe: Arc<Probe>,
    /// The track, at 120 Hz.
    pub track: TrackId,
    /// The time the track and the stages start from.
    pub start: Nanos,
    /// What the images of the long stage record.
    pub long: Arc<ImageProbe>,
    /// The master.
    pub master: OutputId,
    /// The second stage, if any.
    pub wall: Option<OutputId>,
}

/// Sets up a try of `stages` under a track at 120 Hz, with room for the steps published while
/// an image is long: no back-pressure holds them. What holds whatever the time is checked here,
/// for both tests: the master declared second still the master, the slots in effect.
pub fn long_stages(stages: Stages) -> LongStages {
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
    if stages == Stages::MasterDeclaredSecond {
        assert_eq!(
            rig.conductor.phase_master().map(|(master, _)| master),
            Some(master),
            "the master, declared second (amendment 9, point 29)"
        );
    }
    // One step an image of 144 Hz: 1 + 1 + the stages, or what was asked when more
    // (amendment 9, point 27).
    let effective = (2 + rig.conductor.stage_count()).max(asked);
    assert_eq!(
        rig.conductor.pipeline_slots(track),
        Some((asked, effective)),
        "{stages:?}: the slots asked and in effect"
    );
    LongStages {
        rig,
        probe,
        track,
        start,
        long,
        master,
        wall,
    }
}

/// A try of a recording that shows every step, set up, before its first cycle: a track at
/// 120 Hz under a quick master at 144 Hz and a recording at 60 Hz whose images are long; here,
/// and in the real-time test of `wakes.rs`, which gives the images their length.
pub struct Recorded {
    /// The rig.
    pub rig: Rig,
    /// What the steps of the track record.
    pub probe: Arc<Probe>,
    /// The track, at 120 Hz.
    pub track: TrackId,
    /// The time the track and the stages start from.
    pub start: Nanos,
    /// What the images of the recording record.
    pub long: Arc<ImageProbe>,
    /// The recording.
    pub recorder: OutputId,
    /// The steps pending at most, in force on the track's clock: the limit asked, if any.
    pub limit: u32,
}

/// Sets up a try of a recording that shows every step, with `settings`.
pub fn recorded(settings: &FrameSettings) -> Recorded {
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
pub fn shown_steps(images: &ImageProbe) -> u64 {
    locked(&images.images)
        .iter()
        .map(|image| u64::from(image.ticks()))
        .sum()
}

/// `tracks` tracks at 120 steps a second and a stage at 240 images a second, set up, before
/// their first cycle; here, and in the real-time test of `wakes.rs`, which gives the steps and
/// the images their length.
pub struct ManyTracks {
    /// The rig.
    pub rig: Rig,
    /// What the steps of the tracks record.
    pub probe: Arc<Probe>,
    /// The time the tracks and the stage start from.
    pub start: Nanos,
    /// What the images of the stage record.
    pub images: Arc<ImageProbe>,
    /// The stage, which still asks for a late image rather than skip it.
    pub output: OutputId,
}

/// Sets up `tracks` tracks at 120 steps a second under a stage at 240 images a second.
pub fn many_tracks(tracks: u16) -> ManyTracks {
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
