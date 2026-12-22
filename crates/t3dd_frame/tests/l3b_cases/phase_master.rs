//! The phase master named anew in play (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 14 point 135): the
//! conductor reads `frame.output.phase_master` in the copies of the main track at the boundary
//! after a version, finds the master again, or falls back on `main` and says so, and each track
//! takes its steps per image and the order of the stages again as when a stage is added.
//! `frame.status` says the name asked beside the stage in effect.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{NameKey, Nanos};
use t3dd_command::Registry;
use t3dd_command::test_support::result_at_once;
use t3dd_frame::commands::{FrameStatus, FrameStatusCommand};
use t3dd_frame::conductor::MAIN_OUTPUT;
use t3dd_frame::settings::FrameOutputSettings;
use t3dd_settings::SettingType;
use t3dd_tasks::ExclusiveOutcome;

use super::home_settings::home_settings;
use super::service::{pause, served, status_registry, two_tracks_of};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::{Rig, TestStage, graph_of, image, within};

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

/// What `frame.status` says of the phase master: the stage in effect, whether it fell back,
/// the name asked.
fn said_master(registry: &Registry) -> (Option<u32>, bool, String) {
    let said: FrameStatus = result_at_once(registry, FrameStatusCommand::NAME, "{}");
    let conductor = said.conductor;
    (
        conductor.phase_master,
        conductor.phase_master_fallback,
        conductor.phase_master_asked,
    )
}

#[test]
fn the_phase_master_follows_its_setting_in_play() {
    within(|| {
        let (mut rig, main, _) =
            two_tracks_of(&[("frame", FrameOutputSettings::DECL)], |_| {}, None);
        let registry = status_registry(&mut rig);
        let start = rig.conductor.time();
        let (_, first) = rig.add_image_stage(MAIN_OUTPUT, 60, start);
        let (_, side) = rig.add_image_stage(name_key("side_stage"), 30, start);
        assert_eq!(rig.conductor.phase_master(), Some((first, false)));
        name_master(&mut rig, "side_stage");
        served(&mut rig, &[main], start, 0..STEPS);
        assert_eq!(
            rig.conductor.phase_master(),
            Some((side, false)),
            "the stage named is the master at the boundary"
        );
        assert_eq!(
            said_master(&registry),
            (
                Some(u32::from(side.to_raw())),
                false,
                "side_stage".to_owned()
            )
        );
        name_master(&mut rig, "no_such_stage");
        served(&mut rig, &[main], start, STEPS..2 * STEPS);
        assert_eq!(
            rig.conductor.phase_master(),
            Some((first, true)),
            "a name no stage has falls back on the main stage, and says so"
        );
        assert_eq!(
            said_master(&registry),
            (
                Some(u32::from(first.to_raw())),
                true,
                "no_such_stage".to_owned()
            ),
            "the name asked is said beside the stage in effect"
        );
    });
}

/// Fixed (test): the images a second of the stages that show every step, one a step.
const IMAGES_HZ: u32 = 120;

/// Adds a stage `name` that shows every step, whose images write in `first_seen` the stage that
/// first took each step.
fn add_witness(
    rig: &mut Rig,
    name: NameKey,
    start: Nanos,
    first_seen: &Arc<Mutex<BTreeMap<u64, NameKey>>>,
) {
    let seen = Arc::clone(first_seen);
    let graph = graph_of(&rig.scheduler, "test.witness", move |_, input| {
        let image = image(input);
        image.apply_settings();
        let mut seen = seen.locked();
        for slot in &image.taken {
            for step in slot.first().0..slot.end().0 {
                seen.entry(step).or_insert(name);
            }
        }
        Ok(ExclusiveOutcome::Finish)
    });
    let mut stage = TestStage::new(graph, IMAGES_HZ, start);
    stage.every_step = true;
    rig.add_stage(name, stage);
}

/// Two stages that show every step: a slot goes to the phase master first, then to the other. The
/// master named anew in play, the slots go to the new one first.
#[test]
fn master_change_reorders_the_rings() {
    within(|| {
        // One track plays: the steps of the two would mix in what the stages see.
        let (mut rig, main, other) =
            two_tracks_of(&[("frame", FrameOutputSettings::DECL)], |_| {}, None);
        pause(&mut rig, other);
        let start = rig.conductor.time();
        let side = name_key("side_stage");
        let first_seen = Arc::new(Mutex::new(BTreeMap::new()));
        for name in [MAIN_OUTPUT, side] {
            add_witness(&mut rig, name, start, &first_seen);
        }
        served(&mut rig, &[main], start, 0..STEPS);
        let before = core::mem::take(&mut *first_seen.locked());
        assert!(before.len() > 1, "steps shown under the first master");
        assert!(
            before.values().all(|&name| name == MAIN_OUTPUT),
            "the master takes each slot first: {before:?}"
        );
        name_master(&mut rig, "side_stage");
        served(&mut rig, &[main], start, STEPS..2 * STEPS);
        first_seen.locked().clear();
        served(&mut rig, &[main], start, 2 * STEPS..3 * STEPS);
        let after = first_seen.locked();
        assert!(after.len() > 1, "steps shown under the new master");
        assert!(
            after.values().all(|&name| name == side),
            "the new master takes each slot first: {after:?}"
        );
    });
}
