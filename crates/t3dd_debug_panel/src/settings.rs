//! The settings `debug_panel.*`.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings of the panel, each in force at the next point of service of the module.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "debug_panel.settings", version = 1, default)]
#[settings(domain = "debug_panel", group = none)]
pub struct DebugPanelSettings {
    /// Whether the panel of measures is drawn over the windows. Hidden, it measures nothing.
    #[setting(default = true, machine = none,
              origin = "reasoning: a project that takes the module in development wants its measures on the image; the command debug_panel.visibility.set hides them",
              sources = "project, user, session", writer = author)]
    pub visible: bool,

    /// How often its figures change, while the window draws.
    #[reflect(range(100..=2_000), unit = "ms")]
    #[setting(default = 500, machine = none,
              origin = "reasoning: a figure that changes twice a second is read without effort",
              sources = "project, user, session", writer = author)]
    pub refresh_ms: u32,

    /// The time its images per second, its mean and its worst image are taken over.
    #[reflect(range(250..=10_000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: the last second, the window the panels of measures of the systems show",
              sources = "project, user, session", writer = author)]
    pub window_ms: u32,

    /// The time between two images past which a window that had nothing new to show was at rest: that
    /// time is no slow image, and counts in no figure. A shorter one always counts.
    #[reflect(range(50..=5_000), unit = "ms")]
    #[setting(default = 250, machine = none,
              origin = "reasoning: under four images a second, a window that asks for none is still, not slow",
              sources = "project, user, session", writer = author)]
    pub rest_gap_ms: u32,

    /// The side of one dot of its letters, of five by seven dots, at a scale of the window of one.
    #[reflect(range(1..=8), unit = "px")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: letters of fourteen points, read at arm's length on a dense screen",
              sources = "project, user, session", writer = author)]
    pub dot_px: u32,
}
