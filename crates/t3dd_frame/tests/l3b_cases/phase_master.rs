//! The phase master named anew in play (`docs/design/frame.md` amendment 14 point 135): the
//! conductor reads `frame.output.phase_master` in the copies of the main track at the boundary
//! after a version, finds the master again, or falls back on `main` and says so, and each track
//! takes its steps per image and the order of the stages again as when a stage is added.

use std::sync::Arc;

use t3dd_base::test_support::name_key;
use t3dd_frame::conductor::MAIN_OUTPUT;
use t3dd_frame::settings::FrameOutputSettings;
use t3dd_settings::SettingType;

use super::home_settings::home_settings;
use super::service::{served, two_tracks_of};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::{ImageProbe, Rig, TestStage, image_graph, within};

/// Fixed (test): the steps played after each write, enough for a lot of service and a lot of
/// steps of the main track to come back.
const STEPS: u64 = 8;

/// Names `name` the phase master, by the session.
fn name_master(rig: &mut Rig, name: &str) {
    let entry = named_session_write(
        FrameOutputSettings::PHASE_MASTER_NAME,
        name_key(name).to_value(),
    );
    assert!(home_settings(rig).push(entry).is_ok());
}

#[test]
fn the_phase_master_follows_its_setting_in_play() {
    within(|| {
        let (mut rig, main, _) =
            two_tracks_of(&[("frame", FrameOutputSettings::DECL)], |_| {}, None);
        let images = Arc::new(ImageProbe::default());
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        let first = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let graph = image_graph(&rig.scheduler, &images);
        let side = rig.add_stage(name_key("side_stage"), TestStage::new(graph, 30, start));
        assert_eq!(rig.conductor.phase_master(), Some((first, false)));
        name_master(&mut rig, "side_stage");
        served(&mut rig, &[main], start, 0..STEPS);
        assert_eq!(
            rig.conductor.phase_master(),
            Some((side, false)),
            "the stage named is the master at the boundary"
        );
        name_master(&mut rig, "no_such_stage");
        served(&mut rig, &[main], start, STEPS..2 * STEPS);
        assert_eq!(
            rig.conductor.phase_master(),
            Some((first, true)),
            "a name no stage has falls back on the main stage, and says so"
        );
    });
}
