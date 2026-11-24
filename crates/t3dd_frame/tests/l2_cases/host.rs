//! The conductor driven by a host (§3.17 point 9): one image per call, at the host's time,
//! never a wait.

use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{Nanos, Rate};
use t3dd_frame::conductor::{ConductorDrive, FrameSettings, MAIN_OUTPUT};

use crate::l2_common::{
    ImageProbe, LIMIT, Probe, Rig, TestStage, config, idle_service, image_graph, locked, within,
};

/// The period of an image at 60 per second, in nanoseconds, rounded up.
const IMAGE_60: u64 = 16_666_667;

#[test]
fn host_driven_image_never_waits() {
    within(|| {
        let mut rig = Rig::with(
            &config(2, None),
            &FrameSettings::default(),
            ConductorDrive::Host,
        );
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.host", Rate::whole(120), false, &probe, service);
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = TestStage::new(graph, 60, Nanos(0));
        if let Err(error) =
            rig.conductor
                .add_output_stage(&rig.scheduler, MAIN_OUTPUT, Box::new(stage))
        {
            panic!("{error}");
        }
        // The owner's loop is refused on a conductor a host drives.
        assert!(
            rig.conductor
                .run(&rig.scheduler, &mut rig.services)
                .is_err()
        );
        let images_count = 10_000_u64;
        let mut steps = 0_u64;
        for image in 0..images_count {
            // The page calls with its own time, from its own origin.
            let host_time = Nanos(1_000_000_000 + image * IMAGE_60);
            let outcome = match rig.conductor.run_one_image(
                &rig.scheduler,
                &mut rig.services,
                host_time,
                None,
            ) {
                Ok(outcome) => outcome,
                Err(error) => panic!("{error}"),
            };
            assert!(outcome.image.is_some(), "an image at each call");
            let expected = if image == 0 { 1 } else { 2 };
            assert_eq!(
                outcome.steps, expected,
                "two steps of 120 per image of 60, at image {image}"
            );
            steps += u64::from(outcome.steps);
            // Between two calls, the page does its own work; the lots end meanwhile.
            let started = Instant::now();
            while rig.conductor.lots_back() < rig.conductor.in_flight() {
                std::thread::yield_now();
                assert!(started.elapsed() < LIMIT);
            }
        }
        assert_eq!(
            rig.conductor.status().waits,
            0,
            "the conductor never waited"
        );
        let played = probe.steps_of(track);
        // The last lot is still in the port: every step launched is played once, in order.
        assert!(played.len() as u64 <= steps);
        assert_eq!(played, (0..played.len() as u64).collect::<Vec<_>>());
        assert!(locked(&images.images).len() as u64 >= images_count - 1);
    });
}
