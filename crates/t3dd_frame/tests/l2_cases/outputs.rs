//! The output stages: two at their own cadences and settings, the settings of a stage applied
//! at the start of its image, and the load of the graphics card in the load of a stage.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos, Rate};
use t3dd_frame::conductor::{FrameSettings, LoadLimit, MAIN_OUTPUT};
use t3dd_settings::SettingValue;

use crate::l2_common::settings::key;
use crate::l2_common::{
    ImageProbe, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, idle_service, image_graph,
    locked, main_service, within,
};

#[test]
fn two_output_stages_keep_their_rates() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let track = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let main_images = Arc::new(ImageProbe::default());
        let wall_images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &main_images));
        let main = match rig.conductor.add_output_stage(
            &rig.scheduler,
            MAIN_OUTPUT,
            Box::new(TestStage::new(graph, 120, start)),
        ) {
            Ok(output) => output,
            Err(error) => panic!("{error}"),
        };
        let graph = rig.install(image_graph(&rig.scheduler, &wall_images));
        let wall = match rig.conductor.add_output_stage(
            &rig.scheduler,
            key("wall"),
            Box::new(TestStage::new(graph, 24, start)),
        ) {
            Ok(output) => output,
            Err(error) => panic!("{error}"),
        };
        for (output, name) in [(main, "main"), (wall, "wall")] {
            let copies = locked(&script.settings).output_born(name);
            if let Some(input) = rig.conductor.image_input(output) {
                input.copies = copies;
            }
        }
        // One phase master, the main stage; the period given to the scheduler is the shorter.
        assert_eq!(rig.conductor.phase_master(), Some((main, false)));
        assert_eq!(
            rig.conductor.target_frame_period(),
            Some(NanoDuration(8_333_333))
        );
        // One second at one millisecond a cycle.
        for ms in 0..1_000 {
            rig.settle(Nanos(start.0 + ms * MS));
        }
        let count = |rig: &Rig, output| {
            rig.conductor
                .output_images(output)
                .map_or(0, |(images, _)| images)
        };
        let (main_count, wall_count) = (count(&rig, main), count(&rig, wall));
        assert!(
            (119..=121).contains(&main_count),
            "{main_count} images at 120"
        );
        assert!((23..=25).contains(&wall_count), "{wall_count} images at 24");
        // A setting of the scope of the wall: it takes 30 images a second, the main stage keeps
        // its own.
        script.write("trial.output.rate@output:wall", 30);
        if let Some(lot) = rig.conductor.track_lot(track) {
            lot.wants_service = true;
        }
        for ms in 1_000..2_000 {
            rig.settle(Nanos(start.0 + ms * MS));
        }
        let (main_after, wall_after) = (
            count(&rig, main) - main_count,
            count(&rig, wall) - wall_count,
        );
        assert!(
            (118..=121).contains(&main_after),
            "{main_after} images at 120"
        );
        assert!((28..=31).contains(&wall_after), "{wall_after} images at 30");
        let applied = locked(&wall_images.images)
            .iter()
            .find(|image| image.applied > 0)
            .map(|image| image.rate_setting.clone());
        assert_eq!(applied, Some(SettingValue::Unsigned(30)));
        assert!(
            locked(&main_images.images)
                .iter()
                .all(|image| image.applied == 0)
        );
    });
}

#[test]
fn output_settings_apply_at_image_start() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let track = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let main = match rig.conductor.add_output_stage(
            &rig.scheduler,
            MAIN_OUTPUT,
            Box::new(TestStage::new(graph, 120, start)),
        ) {
            Ok(output) => output,
            Err(error) => panic!("{error}"),
        };
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(main) {
            input.copies = copies;
        }
        rig.settle(start);
        script.write("trial.output.rate", 77);
        if let Some(lot) = rig.conductor.track_lot(track) {
            lot.wants_service = true;
        }
        for step in 1..4 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        // The first image after the version applied it before anything else: its root node
        // read the new value.
        let seen = locked(&images.images).clone();
        let first = seen.iter().position(|image| image.applied > 0);
        let Some(first) = first else {
            panic!("an image applied the version: {seen:?}");
        };
        assert_eq!(seen[first].applied, 1);
        assert_eq!(seen[first].rate_setting, SettingValue::Unsigned(77));
        assert!(
            seen[..first]
                .iter()
                .all(|image| image.rate_setting != SettingValue::Unsigned(77))
        );
        // The buffer went back to the service with the next lot of service of the main track.
        assert!(
            rig.conductor
                .image_input(main)
                .is_some_and(|input| input.returns.len() == 1)
        );
        if let Some(lot) = rig.conductor.track_lot(track) {
            lot.wants_service = true;
        }
        rig.settle(Nanos(start.0 + 4 * STEP_120));
        assert_eq!(script.given_back.load(Ordering::Acquire), 1);
        assert!(
            rig.conductor
                .image_input(main)
                .is_some_and(|input| input.returns.is_empty())
        );
    });
}

#[test]
fn frame_load_reports_gpu_when_given() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.load", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let main = match rig.conductor.add_output_stage(
            &rig.scheduler,
            MAIN_OUTPUT,
            Box::new(TestStage::new(graph, 120, start)),
        ) {
            Ok(output) => output,
            Err(error) => panic!("{error}"),
        };
        // Without a time of the graphics card, the processor limits.
        rig.settle(start);
        rig.settle(Nanos(start.0 + STEP_120));
        let load = rig.conductor.frame_load(main);
        assert!(load.is_some_and(|load| load.gpu_ns.is_none() && load.limit() == LoadLimit::Cpu));
        assert!(
            load.is_some_and(|load| load.period_ns == STEP_120 || load.period_ns + 1 == STEP_120)
        );
        // The stage reports five milliseconds on the graphics card: it limits.
        images.gpu_ns.store(5 * MS, Ordering::Release);
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        let load = rig.conductor.frame_load(main);
        assert!(
            load.is_some_and(|load| load.gpu_ns == Some(5 * MS) && load.limit() == LoadLimit::Gpu)
        );
    });
}
