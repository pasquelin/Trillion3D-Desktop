//! The settings of the module `game` the tests of the copies of the settings install beside the
//! set they change, never changed themselves: written once for the programs of tests that hold
//! them.

use t3dd_settings::Settings;

/// Other settings of the module `game`, not changed by the test.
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
