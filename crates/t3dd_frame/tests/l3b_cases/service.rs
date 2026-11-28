//! Nodes S1 and S2 of the main track's lots of service (`docs/design/frame.md` §3.8,
//! amendment 13 points 82, 86 and 88 (b)): the saves due started at S1, the fan-out told at S2
//! of each buffer of a track with the step it applies at, the settings given while the main
//! service state is out placed when it comes back.

use std::sync::{Arc, Mutex};

use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{ServiceTemplate, SettingsFanout};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{SettingValue, SettingsVersion};

use super::commands::{test_commands, test_settings_service};
use super::trial::{SECOND, add_served_track, core, install_copies, main_settings, service_graph};
use crate::l2_common::facts::{registry_of, session_write};
use crate::l2_common::settings::{TRIAL_TRACK_SET, key};
use crate::l2_common::{Rig, STEP_120, locked, within};

/// What the fan-out of the tests was told: the track, the version, the step.
static TOLD: Mutex<Vec<(TrackId, u64, TickIndex)>> = Mutex::new(Vec::new());

/// A fan-out that writes down what it is told.
struct Told;

impl SettingsFanout for Told {
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex) {
        locked(&TOLD).push((track, version.number(), at));
    }
}

/// A rig with a main track and a second track, both born in the settings service of the sets
/// of the tests; the service, made by `prepare`, given to the conductor with `fanout`.
fn two_tracks(
    prepare: impl FnOnce(&mut SettingsService),
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, TrackId, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let registry = Arc::new(test_commands());
    let main_service = ServiceTemplate::main(Arc::clone(&registry), rig.scheduler.clock());
    let service = service_graph(&rig, main_service);
    let (main, _) = add_served_track(&mut rig, "l3b.main", &[core(&SECOND)], false, service);
    let service = service_graph(&rig, ServiceTemplate::track());
    let (other, _) = add_served_track(&mut rig, "l3b.other", &[core(&SECOND)], false, service);
    let mut settings = Box::new(test_settings_service(registry_of(&[(
        "trial",
        &TRIAL_TRACK_SET,
    )])));
    for (track, name) in [(main, "main"), (other, "other")] {
        let copies = settings
            .registry_mut()
            .track_born(track, Some(key(name)), None);
        install_copies(&mut rig, track, copies);
    }
    prepare(&mut settings);
    let mut given = main_settings(&registry, settings);
    given.fanout = fanout;
    rig.conductor.set_settings_service(given);
    (rig, main, other)
}

#[test]
fn fanout_gets_the_dated_step() {
    within(|| {
        locked(&TOLD).clear();
        let (mut rig, main, other) = two_tracks(
            |service| {
                let entry = session_write("trial.track.weight@other", SettingValue::Unsigned(7));
                assert!(service.push(entry).is_ok());
            },
            Some(Box::new(Told)),
        );
        let start = rig.conductor.time();
        // Three steps played first: the buffer of the other track is dated at its step 3.
        for step in 0..3 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        let told = locked(&TOLD).clone();
        let of_other: Vec<TickIndex> = told
            .iter()
            .filter(|(track, ..)| *track == other)
            .map(|&(_, _, at)| at)
            .collect();
        assert_eq!(of_other, vec![TickIndex(3)]);
        // The step it was told is the step the buffer waits for in the mailbox of the track.
        let waiting = rig
            .conductor
            .track_lot(other)
            .and_then(|lot| lot.mailbox.pop())
            .map(|(delta, at)| (delta.version(), at));
        let version = told.first().map(|&(_, version, _)| version);
        assert_eq!(waiting, version.map(|version| (version, TickIndex(3))));
    });
}

#[test]
fn user_save_never_spins_the_service() {
    within(|| {
        let mut due = Nanos(0);
        let (mut rig, main, _) = two_tracks(
            |service| {
                // The file of the player changed: its save is due after the delay.
                service.mark_user_changed(None);
                due = service
                    .user_saves()
                    .first()
                    .map_or(Nanos(0), |save| save.due);
            },
            None,
        );
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle(start);
        // At the instant the save is due, the lot of service it launches starts it: the save
        // is no longer due, and the cycles that follow at that instant launch no lot.
        let at = Nanos(start.0.max(due.0));
        rig.settle(at);
        let launched: u32 = (0..8).map(|_| rig.cycle(at).launched).sum();
        assert_eq!(launched, 0, "a save due launched lots of service");
        let next = rig
            .conductor
            .main_service_load()
            .and_then(|load| load.due.0);
        assert!(next.is_none_or(|next| next > at), "{next:?}");
    });
}
