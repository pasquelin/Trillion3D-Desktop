//! The output stages: two at their own cadences and settings, the settings of a stage applied
//! at the start of its image, and the load of the graphics card in the load of a stage.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{NanoDuration, Rate};
use t3dd_frame::conductor::{ConductorDrive, FrameSettings, LoadLimit, MAIN_OUTPUT};
use t3dd_frame::track::TrackState;
use t3dd_settings::SettingValue;
use t3dd_tasks::TaskFault;

use crate::l2_common::settings::key;
use crate::l2_common::{
    ImageProbe, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, config, graph_of, idle_service,
    image_graph, images_made, locked, main_service, take_graph, within,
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
        let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let graph = rig.install(image_graph(&rig.scheduler, &wall_images));
        let wall = rig.add_stage(key("wall"), TestStage::new(graph, 24, start));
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
            rig.settle(start.saturating_add(NanoDuration(ms * MS)));
        }
        let (main_count, wall_count) = (images_made(&rig, main), images_made(&rig, wall));
        assert!(
            (119..=121).contains(&main_count),
            "{main_count} images at 120"
        );
        assert!((23..=25).contains(&wall_count), "{wall_count} images at 24");
        // A setting of the scope of the wall: it takes 30 images a second, the main stage keeps
        // its own.
        script.write("trial.output.rate@output:wall", 30);
        rig.ask_service(track);
        for ms in 1_000..2_000 {
            rig.settle(start.saturating_add(NanoDuration(ms * MS)));
        }
        let (main_after, wall_after) = (
            images_made(&rig, main) - main_count,
            images_made(&rig, wall) - wall_count,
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
        let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(main) {
            input.copies = copies;
        }
        rig.settle(start);
        script.write("trial.output.rate", 77);
        rig.ask_service(track);
        // The stage takes its new cadence when the image that applied the version comes back:
        // the period of an image given to the scheduler follows it at once (12.99 ms at 77
        // images a second), read before any other image comes back.
        let period = |hz: u32| {
            NanoDuration(u64::try_from(Rate::whole(hz).instant_ns(1)).unwrap_or(u64::MAX))
        };
        assert_ne!(period(77), period(120));
        assert_eq!(rig.conductor.target_frame_period(), Some(period(120)));
        let mut followed = false;
        for step in 1..4 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            if !followed && images.applied_count() > 0 {
                assert_eq!(rig.conductor.target_frame_period(), Some(period(77)));
                followed = true;
            }
        }
        assert!(followed, "an image applied the version");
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
        // The master's list of returns was gathered when its image came back (`frame.md`
        // amendment 9, point 32); the buffer goes back to the service with the next lot of
        // service of the main track.
        assert!(
            rig.conductor
                .image_input(main)
                .is_some_and(|input| input.returns.is_empty())
        );
        assert_eq!(script.given_back.load(Ordering::Acquire), 0);
        rig.ask_service(track);
        rig.settle(start.saturating_add(NanoDuration(4 * STEP_120)));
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
        let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        // Without a time of the graphics card, the processor limits.
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        let load = rig.conductor.frame_load(main);
        assert!(load.is_some_and(|load| load.gpu_ns.is_none() && load.limit() == LoadLimit::Cpu));
        assert!(
            load.is_some_and(|load| load.period_ns == STEP_120 || load.period_ns + 1 == STEP_120)
        );
        // The stage reports five milliseconds on the graphics card: it limits.
        images.gpu_ns.store(5 * MS, Ordering::Release);
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        let load = rig.conductor.frame_load(main);
        assert!(
            load.is_some_and(|load| load.gpu_ns == Some(5 * MS) && load.limit() == LoadLimit::Gpu)
        );
    });
}

#[test]
fn resting_stage_draws_to_apply_its_settings() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let track = rig.add_track("l2.main", Rate::whole(120), true, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(main) {
            input.copies = copies;
        }
        // Nothing new: the stage at rest draws nothing.
        for step in 0..5 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert!(locked(&images.images).is_empty());
        // A setting of its scope arrives: one image, which applies it.
        script.write("trial.output.rate", 50);
        rig.ask_service(track);
        for step in 5..10 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let seen = locked(&images.images).clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].applied, 1);
        assert_eq!(seen[0].rate_setting, SettingValue::Unsigned(50));
    });
}

#[test]
fn failed_image_is_counted_and_failed_service_pauses() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = graph_of(&rig.scheduler, "test.failing_service", |_, _| {
            Err(TaskFault {
                code: t3dd_frame::track::codes::UNKNOWN_TRACK,
            })
        });
        let track = rig.add_track("l2.failing", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        // Each image fails: counted, and the stage goes on.
        images.fail.store(true, Ordering::Release);
        for step in 0..5 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let failed = rig.conductor.status().stage_failed[2];
        assert!(failed >= 4, "{failed} images failed");
        assert_eq!(
            rig.conductor.output_images(main).map(|(made, _)| made),
            Some(failed)
        );
        images.fail.store(false, Ordering::Release);
        rig.settle(start.saturating_add(NanoDuration(5 * STEP_120)));
        assert_eq!(rig.conductor.status().stage_failed[2], failed);
        // A lot of service that fails pauses its track.
        rig.ask_service(track);
        rig.settle(start.saturating_add(NanoDuration(6 * STEP_120)));
        assert_eq!(rig.conductor.status().stage_failed[1], 1);
        assert!(matches!(
            rig.conductor.tracks().get(track).map(|track| track.state),
            Some(TrackState::Paused { .. })
        ));
    });
}

#[test]
fn stage_refused_by_the_port_adds_nothing() {
    within(|| {
        // One place of port: the conductor's own. A second stage needs a larger port.
        let mut config = config(2, None);
        config.graph.ports_max = 1;
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let main = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let refused = rig.conductor.add_output_stage(
            &rig.scheduler,
            key("wall"),
            Box::new(TestStage::new(graph, 24, start)),
            take_graph(&rig.scheduler, graph),
        );
        assert!(refused.is_err());
        // Nothing of it is left: no second stage, the same master and period.
        assert_eq!(rig.conductor.stage_count(), 1);
        assert_eq!(rig.conductor.phase_master(), Some((main, false)));
        assert_eq!(
            rig.conductor.target_frame_period(),
            Some(NanoDuration(8_333_333))
        );
    });
}
