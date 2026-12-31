//! The settings of the module `game` the tests of the copies of the settings install: the set
//! they change, the set beside it they never change, and the version of the settings of a track
//! the registry makes for them, off the world. Written once for the programs of tests that hold
//! them.

use t3dd_base::TrackId;
use t3dd_base::test_support::Outcome;
use t3dd_settings::test_support::session_write;
use t3dd_settings::{
    Address, FieldIndex, PublishTarget, SettingRef, SettingValue, Settings, SettingsBatch,
    SettingsRegistry, TrackDelta, TrackName, VersionOut,
};

/// The settings of the module `game`, changed by the tests.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.settings", version = 1, default)]
#[settings(domain = "game", group = none)]
pub struct GameSettings {
    /// A count of lanes.
    #[reflect(range(1..=8), unit = "count(lanes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    pub lanes: u8,
    /// A banner: a text, whose copy moves the new text in and the old one out.
    #[reflect(length(1..=32))]
    #[setting(default = String::from("start"), machine = none,
              origin = "reasoning: a value of a test", scope = track,
              sources = "project, session", writer = player)]
    pub banner: String,
}

/// Other settings of the module `game`, not changed by the tests.
#[derive(Clone, Debug, PartialEq, Settings, t3dd_reflect::Reflect)]
#[reflect(name = "game.view_settings", version = 1, default)]
#[settings(domain = "game", group = none)]
pub struct ViewSettings {
    /// A width.
    #[reflect(range(1..=8), unit = "count(columns)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a value of a test",
              scope = track, sources = "project, session", writer = player)]
    pub width: u8,
}

/// The version of the settings of `track` that writes `values` in the fields of
/// [`GameSettings`] by the session: made by `registry`, off the world.
pub fn track_delta(
    registry: &mut SettingsRegistry,
    track: TrackId,
    values: impl IntoIterator<Item = (FieldIndex, SettingValue)>,
) -> Outcome<TrackDelta> {
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    for (field, value) in values {
        batch.push(
            1,
            session_write(
                SettingRef {
                    set: GameSettings::DECL,
                    field,
                },
                Address::Track(TrackName::Id(track)),
                value,
            ),
        );
    }
    let mut version = registry
        .apply_batch(&mut batch, &mut out)
        .ok_or("no version")?;
    Ok(version
        .take_delta(PublishTarget::Track(track))
        .ok_or("no delta")?)
}
