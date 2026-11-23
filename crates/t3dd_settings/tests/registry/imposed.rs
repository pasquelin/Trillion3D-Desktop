//! DEC-136: in a world that does not decide, the `simulation` settings take the values of its
//! authority, at the same step, through a fake of the hook of the frame loop.

use t3dd_base::{HostProfile, ModuleName, TickIndex, TrackId};
use t3dd_settings::{
    Address, Position, PublishTarget, Refusal, ReloadTarget, Reloaded, SettingValue, SettingsEntry,
    SettingsRegistry, SettingsVersion, TrackName,
};

use crate::sets::key as name_key;
use crate::{builder, freeze, key, run, set, write};

const AUTHORITY: TrackId = TrackId::from_raw(0);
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
    assert_eq!(
        registry.simulation_fingerprint(MIRROR),
        registry.simulation_fingerprint(AUTHORITY)
    );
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
    assert_ne!(
        registry.simulation_fingerprint(MIRROR),
        registry.simulation_fingerprint(AUTHORITY)
    );
}
