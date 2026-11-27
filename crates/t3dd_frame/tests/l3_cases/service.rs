//! The service lot of the main track (`docs/design/frame.md` §3.8, amendment 7): one version
//! at most per lot, published at the end of S2 through the route, dated at the first step not
//! planned of each track, applied by node 1 of the track, and given back to the service.

use std::sync::Arc;

use t3dd_base::{HostKind, HostProfile, ModuleName, Nanos, SessionSeed, TickIndex, TrackId};
use t3dd_command::{
    CallSource, Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder,
    ShippedOutput,
};
use t3dd_frame::conductor::{FrameSettings, SettingsMailbox};
use t3dd_frame::service::ServiceTemplate;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    EntryValue, FieldIndex, SettingTarget, SettingValue, SettingsBuilder, SettingsEntry, Source,
    WriteRequest,
};

use core::sync::atomic::{AtomicBool, Ordering};

use t3dd_ecs::{EcsError, World, system};
use t3dd_frame::step::StepSystem;

use super::trial::{SECOND, add_served_track, core};
use crate::l2_common::settings::{TRIAL_OUTPUT_SET, TRIAL_TRACK_SET, key};
use crate::l2_common::{Rig, STEP_120, wait_for, within};

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: 120,
        project_fingerprint: 0x5e7,
    }
}

/// A registry of commands with nothing declared.
pub fn commands() -> Registry {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    match RegistryBuilder::new(&[], &settings, host()).freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry of commands freezes: {error}"),
    }
}

/// A settings service of the sets of the tests.
fn settings() -> SettingsService {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    for set in [&TRIAL_TRACK_SET, &TRIAL_OUTPUT_SET] {
        if let Err(error) = builder.add_set(ModuleName("trial"), set) {
            panic!("a set of the tests: {error}");
        }
    }
    let registry = match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry of settings freezes: {error}"),
    };
    let compiler = registry.profile_compiler();
    SettingsService::new(registry, compiler, CallSource::interface(9).id())
}

/// The entry that writes `value` to `name`, in the session.
fn write(name: &str, value: u64) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: EntryValue::Value(SettingValue::Unsigned(value)),
        source: Source::Session,
        dry_run: false,
    })
}

/// The versions and steps of the buffers in `mailbox`, put back in their order.
fn waiting(mailbox: &mut SettingsMailbox) -> Vec<(u64, TickIndex)> {
    let mut seen = Vec::new();
    let mut held = Vec::new();
    while let Some((delta, at)) = mailbox.pop() {
        seen.push((delta.version(), at));
        held.push((delta, at));
    }
    for (delta, at) in held {
        if mailbox.push(delta, at).is_err() {
            panic!("a mailbox takes back what it held");
        }
    }
    seen
}

/// The versions of the buffers a track holds, waiting or applied, put back in their order.
fn held(rig: &mut Rig, track: TrackId) -> Vec<u64> {
    let Some(lot) = rig.conductor.track_lot(track) else {
        panic!("the track is home");
    };
    let mut versions: Vec<u64> = waiting(&mut lot.mailbox)
        .into_iter()
        .map(|(version, _)| version)
        .collect();
    let mut applied = Vec::new();
    while let Some(delta) = lot.returns.pop() {
        versions.push(delta.version());
        applied.push(delta);
    }
    for delta in applied {
        if lot.returns.push(delta).is_err() {
            panic!("a list of returns takes back what it held");
        }
    }
    versions
}

/// The value of the set of the tests in the world of `track`, at home.
fn weight(rig: &mut Rig, track: TrackId) -> SettingValue {
    let Some(lot) = rig.conductor.track_lot(track) else {
        panic!("the track is home");
    };
    let mut value = SettingValue::Empty;
    let read = lot.world.with_settings(&TRIAL_TRACK_SET, &mut |copy, _| {
        value = copy.read(FieldIndex(0));
    });
    assert!(matches!(read, Ok(true)));
    value
}

/// A rig with a main track and a second track, both born in a settings service that the
/// conductor holds, with `entries` waiting in it.
fn two_tracks(entries: Vec<SettingsEntry>) -> (Rig, TrackId, TrackId) {
    two_tracks_of(entries, &[core(&SECOND)])
}

/// As `two_tracks`, the second track playing `systems`.
fn two_tracks_of(entries: Vec<SettingsEntry>, systems: &[StepSystem]) -> (Rig, TrackId, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let registry = Arc::new(commands());
    let service = match ServiceTemplate::main(Arc::clone(&registry), rig.scheduler.clock())
        .bound(&rig.scheduler)
    {
        Ok(graph) => graph,
        Err(error) => panic!("the graph of service: {error}"),
    };
    let (main, _) = add_served_track(&mut rig, "l3.main", &[core(&SECOND)], false, service);
    let service = match ServiceTemplate::track().bound(&rig.scheduler) {
        Ok(graph) => graph,
        Err(error) => panic!("the graph of service: {error}"),
    };
    let (other, _) = add_served_track(&mut rig, "l3.other", systems, false, service);
    let mut settings = Box::new(settings());
    for (track, name) in [(main, "main"), (other, "other")] {
        let copies = settings
            .registry_mut()
            .track_born(track, Some(key(name)), None);
        let Some(lot) = rig.conductor.track_lot(track) else {
            panic!("the track is home");
        };
        assert!(lot.world.install_settings(copies).is_ok());
    }
    for entry in entries {
        if settings.push(entry).is_err() {
            panic!("the service takes the entry");
        }
    }
    assert!(
        rig.conductor
            .set_settings_service(settings, registry.open_global_record())
    );
    (rig, main, other)
}

#[test]
fn one_version_per_service_lot_published_after_s2() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![
            write("trial.track.weight@main", 5),
            write("trial.track.weight@other", 7),
        ]);
        rig.ask_service(main);
        let start = rig.conductor.time();
        rig.settle(start);
        // The two writes of the lot made one version, whose buffers reached each track when
        // the lot came back: waiting in its mailbox, or applied by its next step.
        let in_main = held(&mut rig, main);
        let in_other = held(&mut rig, other);
        assert_eq!(in_main.len(), 1);
        assert_eq!(in_other.len(), 1);
        assert_eq!(in_main, in_other, "one version for the lot");
        rig.settle(Nanos(start.0 + STEP_120));
        assert_eq!(weight(&mut rig, main), SettingValue::Unsigned(5));
        assert_eq!(weight(&mut rig, other), SettingValue::Unsigned(7));
        assert!(
            rig.conductor
                .main_service_load()
                .is_some_and(|load| load.route.is_empty())
        );
    });
}

#[test]
fn version_dated_at_first_unplanned_step() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![write("trial.track.weight@other", 7)]);
        let start = rig.conductor.time();
        // Three steps played first: the version is born when the track's step 3 is the first
        // it has not planned.
        for step in 0..3 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        let dated = rig
            .conductor
            .track_lot(other)
            .map(|lot| waiting(&mut lot.mailbox));
        assert_eq!(
            dated.map(|seen| seen.iter().map(|(_, at)| *at).collect::<Vec<_>>()),
            Some(vec![TickIndex(3)])
        );
        assert_eq!(weight(&mut rig, other), SettingValue::Unsigned(0));
        // Step 3 applies it: node 1 of the track's next lot.
        rig.settle(Nanos(start.0 + 3 * STEP_120));
        assert_eq!(weight(&mut rig, other), SettingValue::Unsigned(7));
    });
}

#[test]
fn applied_settings_go_back_to_the_service() {
    within(|| {
        let (mut rig, main, other) = two_tracks(vec![write("trial.track.weight@other", 7)]);
        let start = rig.conductor.time();
        rig.ask_service(main);
        rig.settle(start);
        rig.settle(Nanos(start.0 + STEP_120));
        // Applied: the buffer is in the track's list of returns, until the next lot of service.
        assert_eq!(weight(&mut rig, other), SettingValue::Unsigned(7));
        assert_eq!(
            rig.conductor.track_lot(other).map(|lot| lot.returns.len()),
            Some(1)
        );
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + STEP_120));
        // Exchanged at the launch of the lot, given back by S1: the lists are empty again.
        assert_eq!(
            rig.conductor.track_lot(other).map(|lot| lot.returns.len()),
            Some(0)
        );
        assert!(
            rig.conductor
                .main_service_load()
                .is_some_and(|load| load.returned.iter().all(|list| list.is_empty()))
        );
    });
}

/// While set, the step of `trial.holder` waits: its lot stays in flight.
static HOLD: AtomicBool = AtomicBool::new(false);

/// Set when `trial.holder` began a step held.
static ENTERED: AtomicBool = AtomicBool::new(false);

/// Holds its step while `HOLD` is set.
#[system(module = "trial", exclusive)]
fn holder(_world: &mut World) -> Result<(), EcsError> {
    if HOLD.load(Ordering::Acquire) {
        ENTERED.store(true, Ordering::Release);
    }
    while HOLD.load(Ordering::Acquire) {
        std::thread::yield_now();
    }
    Ok(())
}

#[test]
fn version_dated_at_first_unplanned_step_of_a_track_in_flight() {
    within(|| {
        let (mut rig, main, other) =
            two_tracks_of(vec![write("trial.track.weight@other", 7)], &[core(&HOLDER)]);
        let start = rig.conductor.time();
        for step in 0..3 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        // The second track takes a lot of three steps, 3 to 5, and is held in its first.
        HOLD.store(true, Ordering::Release);
        let now = Nanos(start.0 + 5 * STEP_120);
        rig.cycle(now);
        wait_for("the lot of the second track is in flight", || {
            ENTERED.load(Ordering::Acquire)
        });
        // The main track serves while the second is in flight.
        wait_for("the main track is home", || {
            rig.cycle(now);
            rig.conductor.track_lot(main).is_some()
        });
        rig.ask_service(main);
        wait_for("the lot of service came back", || {
            rig.cycle(now);
            rig.conductor.track_lot(main).is_some()
                && rig.conductor.main_service_load().is_some()
                && rig.conductor.in_flight() == 1
        });
        HOLD.store(false, Ordering::Release);
        rig.settle(now);
        // Dated at the first step the lot in flight had not planned: 6, never 3.
        let next = rig
            .conductor
            .tracks()
            .get(other)
            .map(|sim| sim.clock.next_tick());
        assert_eq!(next, Some(TickIndex(6)));
        let dated = rig
            .conductor
            .track_lot(other)
            .map(|lot| waiting(&mut lot.mailbox));
        assert_eq!(
            dated.map(|seen| seen.iter().map(|(_, at)| *at).collect::<Vec<_>>()),
            Some(vec![TickIndex(6)])
        );
        assert_eq!(weight(&mut rig, other), SettingValue::Unsigned(0));
        rig.settle(Nanos(start.0 + 6 * STEP_120));
        assert_eq!(weight(&mut rig, other), SettingValue::Unsigned(7));
    });
}
