//! C-2 for the conductor (`docs/design/frame.md` §6): its passages — a cycle with nothing to
//! do, a lot launched and taken back, a slot published and read, an image, a pause and a
//! resume, catching up and dropping time — allocate nothing on its thread in a steady state.

use std::sync::Arc;

use t3dd_base::{Nanos, Rate};
use t3dd_frame::conductor::{FrameSettings, MAIN_OUTPUT};
use t3dd_frame::track::TrackState;

use crate::l2_common::{
    ImageProbe, Probe, Rig, STEP_120, TestStage, idle_service, image_graph, within,
};

#[test]
fn conductor_passages_allocate_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let first = Arc::new(Probe::default());
        let second = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.alloc_a", Rate::whole(120), false, &first, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.alloc_b", Rate::whole(60), false, &second, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 90, start));
        let mut now = start.0;
        let mut paused = 0_u32;
        let mut play = |rig: &mut Rig, cycles: u64| {
            for cycle in 0..cycles {
                // A hitch now and then: caught up, or dropped.
                now += match cycle % 500 {
                    0 => 300 * 1_000_000,
                    250 => 60 * 1_000_000,
                    _ => STEP_120 / 3,
                };
                match cycle % 1_000 {
                    100 => {
                        if let Some(track) = rig.conductor.tracks_mut().get_mut(b) {
                            let _ = track.pause();
                            if matches!(track.state, TrackState::Paused { .. }) {
                                paused += 1;
                            }
                        }
                    }
                    200 => {
                        if let Some(track) = rig.conductor.tracks_mut().get_mut(b) {
                            track.resume(Nanos(now));
                        }
                    }
                    _ => {}
                }
                rig.settle(Nanos(now));
            }
        };
        play(&mut rig, 1_000);
        let dropped = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(a)
                .map_or(0, |track| track.clock.dropped().events)
        };
        let images = |rig: &Rig| {
            rig.conductor
                .output_images(stage)
                .map_or(0, |(made, _)| made)
        };
        let (dropped_before, images_before) = (dropped(&rig), images(&rig));
        let allocations = allocation_counter::measure(|| play(&mut rig, 10_000));
        assert_eq!(
            allocations.count_total, 0,
            "the conductor's passages allocate nothing"
        );
        // Each passage took place in the window measured.
        assert!(dropped(&rig) > dropped_before, "time was dropped");
        assert!(images(&rig) > images_before, "images were made");
        assert_eq!(paused, 11, "the track paused at each thousand cycles");
        assert!(first.steps_of(a).len() > 1_000);
        assert!(!second.steps_of(b).is_empty());
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}
