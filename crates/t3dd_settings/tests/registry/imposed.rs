//! DEC-136: in a world that does not decide, the `simulation` settings take the values of its
//! authority, at the same step, through a fake of the hook of the frame loop.

use t3dd_base::{HostProfile, ModuleName, TickIndex, TrackId};
use t3dd_settings::{
    Address, ImposedSettings, ImposedValues, Position, PublishTarget, Refusal, ReloadTarget,
    Reloaded, SettingValue, SettingsEntry, SettingsRegistry, SettingsVersion, TrackName,
};

use crate::allocation::StrideSettings;
use crate::{builder, freeze, key, run, set, write};
use t3dd_base::test_support::{allocations_of, name_key};

const AUTHORITY: TrackId = TrackId::MAIN;
const MIRROR: TrackId = TrackId::from_raw(1);

/// The hook of the frame loop at node S1: when a version reaches the authority, the same
/// `simulation` values are imposed on the mirror, valid from the first step neither began.
fn fan_out(registry: &mut SettingsRegistry, version: &SettingsVersion, step: TickIndex) {
    if version
        .deltas()
        .iter()
        .any(|delta| delta.target() == PublishTarget::Track(AUTHORITY))
    {
        let values = registry.simulation_values(AUTHORITY);
        if let Err(error) = registry.impose(MIRROR, &values, step) {
            panic!("imposed: {error}");
        }
    }
}

#[test]
fn mirror_track_simulation_settings_imposed() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(AUTHORITY, Some(name_key("authority")), None);
    registry.track_born(MIRROR, Some(name_key("mirror")), None);
    let step = TickIndex(42);
    let (_, version, _) = run(
        &mut registry,
        vec![
            set(
                "frame.play.max_per_second@authority",
                SettingValue::Unsigned(300),
            ),
            set("frame.sim.rate_hz@authority", SettingValue::Unsigned(60)),
        ],
        0,
    );
    let Some(version) = version else {
        panic!("a version for the authority");
    };
    fan_out(&mut registry, &version, step);
    // The imposed values go out at the next batch, dated.
    let (_, imposed, _) = run(&mut registry, vec![], 0);
    let Some(mut imposed) = imposed else {
        panic!("a version for the mirror");
    };
    let Some(delta) = imposed.take_delta(PublishTarget::Track(MIRROR)) else {
        panic!("a buffer for the mirror");
    };
    assert_eq!(delta.at(), Some(step));
    let per_second = key(&registry, "frame.play.max_per_second");
    let mirror = Address::Track(TrackName::Id(MIRROR));
    let authority = Address::Track(TrackName::Id(AUTHORITY));
    assert_eq!(
        registry.running(per_second, mirror),
        Some(&SettingValue::Unsigned(300))
    );
    assert_eq!(
        registry.position(per_second, mirror),
        Some(Position::Imposed {
            authority: AUTHORITY
        })
    );
    // The rate waits for the clock of each world; once both reload, they match.
    let reload = |track| {
        SettingsEntry::Reloaded(Reloaded {
            target: ReloadTarget::Resource("track_clock"),
            module: Some(ModuleName("frame")),
            track: Some(track),
        })
    };
    let (_, version, _) = run(&mut registry, vec![reload(AUTHORITY)], 0);
    let Some(version) = version else {
        panic!("the clock of the authority reloads");
    };
    fan_out(&mut registry, &version, TickIndex(50));
    run(&mut registry, vec![], 0);
    run(&mut registry, vec![reload(MIRROR)], 0);
    let rate = key(&registry, "frame.sim.rate_hz");
    assert_eq!(
        registry.running(rate, mirror),
        registry.running(rate, authority)
    );
    let (Some(mirrored), Some(deciding)) = (
        registry.simulation_fingerprint(MIRROR),
        registry.simulation_fingerprint(AUTHORITY),
    ) else {
        panic!("both worlds have a fingerprint");
    };
    assert_eq!(mirrored, deciding);
    // A write aimed at the imposed value of the mirror is refused, naming the authority.
    let refused = write(
        &mut registry,
        "frame.play.max_per_second@mirror",
        SettingValue::Unsigned(10),
    );
    assert!(
        matches!(refused, Err(Refusal::ImposedByAuthority { authority }) if authority == AUTHORITY)
    );
    // Released, the mirror decides again from its own sources.
    registry.release_imposed(MIRROR);
    run(&mut registry, vec![], 0);
    assert_eq!(
        registry.running(per_second, mirror),
        Some(&SettingValue::Unsigned(600))
    );
    let (Some(mirrored), Some(deciding)) = (
        registry.simulation_fingerprint(MIRROR),
        registry.simulation_fingerprint(AUTHORITY),
    ) else {
        panic!("both worlds have a fingerprint");
    };
    assert_ne!(mirrored, deciding);
}

/// Two worlds of a pair: the settings of simulation of one on the other, and one setting of the
/// clock, of no such class, the other way; to look whether they stand allocates nothing. Faults
/// caught: a setting of another class that no world may be imposed, a change of the world that gives
/// it unseen, a write to a value imposed taken.
#[test]
fn a_pair_has_one_value_of_each_setting() {
    let mut building = builder(HostProfile::Development);
    if let Err(error) = building.add_set(ModuleName("stride"), StrideSettings::DECL) {
        panic!("the set of the stride: {error}");
    }
    let mut registry = freeze(building);
    registry.track_born(AUTHORITY, Some(name_key("authority")), None);
    registry.track_born(MIRROR, Some(name_key("mirror")), None);
    run(
        &mut registry,
        vec![
            set("stride.rate@authority", SettingValue::Unsigned(5)),
            set("stride.cap@mirror", SettingValue::Unsigned(9)),
        ],
        0,
    );
    let cap = [StrideSettings::CAP];
    let ways = [
        (MIRROR, AUTHORITY, ImposedSettings::Simulation),
        (AUTHORITY, MIRROR, ImposedSettings::Named(&cap)),
    ];
    for (on, from, which) in ways {
        assert!(!registry.imposition_stands(on, from, which));
        if let Err(error) = registry.impose_from(on, from, which, TickIndex(7)) {
            panic!("imposed: {error}");
        }
    }
    run(&mut registry, vec![], 0);
    for (name, value) in [("stride.rate", 5), ("stride.cap", 9)] {
        let setting = key(&registry, name);
        for world in [AUTHORITY, MIRROR] {
            assert_eq!(
                registry.running(setting, Address::Track(TrackName::Id(world))),
                Some(&SettingValue::Unsigned(value)),
                "{name} of {world}"
            );
        }
    }
    for (on, from, which) in ways {
        let mut stands = false;
        let allocated = allocations_of!(|| stands = registry.imposition_stands(on, from, which));
        assert!(stands, "{which:?}");
        assert_eq!(allocated, 0, "{which:?}");
    }
    for (target, by) in [
        ("stride.rate@mirror", AUTHORITY),
        ("stride.cap@authority", MIRROR),
    ] {
        let refused = write(&mut registry, target, SettingValue::Unsigned(2));
        assert!(
            matches!(refused, Err(Refusal::ImposedByAuthority { authority }) if authority == by),
            "{target}"
        );
    }
    run(
        &mut registry,
        vec![set("stride.rate@authority", SettingValue::Unsigned(6))],
        0,
    );
    assert!(!registry.imposition_stands(MIRROR, AUTHORITY, ImposedSettings::Simulation));
    assert!(registry.imposition_stands(AUTHORITY, MIRROR, ImposedSettings::Named(&cap)));
}

/// The value 77 of `frame.play.max_per_second`, imposed by `authority`.
fn seventy_seven(registry: &SettingsRegistry, authority: TrackId) -> ImposedValues {
    let mut values = ImposedValues::new(authority);
    values.push(
        key(registry, "frame.play.max_per_second"),
        SettingValue::Unsigned(77),
    );
    values
}

#[test]
fn imposed_values_follow_their_world_when_another_goes() {
    let mut registry = freeze(builder(HostProfile::Development));
    let worlds = [TrackId::MAIN, TrackId::from_raw(1), TrackId::from_raw(2)];
    for world in worlds {
        registry.track_born(world, None, None);
    }
    let values = seventy_seven(&registry, worlds[2]);
    if let Err(error) = registry.impose(worlds[1], &values, TickIndex(9)) {
        panic!("imposed: {error}");
    }
    // The first world goes before the batch that applies the values.
    registry.track_removed(worlds[0]);
    let (_, version, _) = run(&mut registry, vec![], 0);
    let Some(mut version) = version else {
        panic!("the imposed values go out");
    };
    let per_second = key(&registry, "frame.play.max_per_second");
    let address = |world| Address::Track(TrackName::Id(world));
    assert_eq!(
        registry.running(per_second, address(worlds[1])),
        Some(&SettingValue::Unsigned(77))
    );
    assert_eq!(
        registry.running(per_second, address(worlds[2])),
        Some(&SettingValue::Unsigned(600))
    );
    assert!(
        version
            .take_delta(PublishTarget::Track(worlds[1]))
            .is_some()
    );
    assert!(
        version
            .take_delta(PublishTarget::Track(worlds[2]))
            .is_none()
    );
}

#[test]
fn a_step_given_by_the_authority_dates_one_version_only() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(AUTHORITY, Some(name_key("authority")), None);
    registry.track_born(MIRROR, Some(name_key("mirror")), None);
    let values = seventy_seven(&registry, AUTHORITY);
    for step in [TickIndex(42), TickIndex(50)] {
        if let Err(error) = registry.impose(MIRROR, &values, step) {
            panic!("imposed: {error}");
        }
        let (_, version, _) = run(&mut registry, vec![], 0);
        // The first time, the values change and their buffer is dated with their step.
        if step == TickIndex(42) {
            let Some(mut version) = version else {
                panic!("the imposed values go out");
            };
            let at = version
                .take_delta(PublishTarget::Track(MIRROR))
                .and_then(|delta| delta.at());
            assert_eq!(at, Some(TickIndex(42)));
        } else {
            assert!(version.is_none());
        }
    }
    // The second time, the values were the same: nothing went out, and the next change of
    // the mirror is not dated with the step 50.
    let (_, version, _) = run(
        &mut registry,
        vec![set("shadow.cascades@mirror", SettingValue::Unsigned(2))],
        0,
    );
    let Some(mut version) = version else {
        panic!("a version for the mirror");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(MIRROR)) else {
        panic!("a buffer for the mirror");
    };
    assert_eq!(delta.at(), None);
}
