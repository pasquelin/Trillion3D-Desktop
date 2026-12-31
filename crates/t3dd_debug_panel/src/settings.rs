//! The settings `debug_panel.*`.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingList, Settings};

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

    /// The dots between the panel and the top left corner of its window, or the sides of the view of
    /// an editor.
    #[reflect(range(0..=100), unit = "count(dots)")]
    #[setting(default = 6, machine = none,
              origin = "reasoning: near the height of a letter, so that the panel reads apart from the edge",
              sources = "project, user, session", writer = author)]
    pub margin_dots: u32,

    /// The letters of a line of the panel, which sets its width; what passes them is cut.
    #[reflect(range(20..=120), unit = "count(letters)")]
    #[setting(default = 34, machine = none,
              origin = "reasoning: the longest line, every figure at its most, holds in them",
              sources = "project, user, session", writer = author)]
    pub columns: u32,

    /// The share of the cadence of the screen from which the panel says that the images follow it.
    #[reflect(range(0.5..=1.0), unit = "ratio")]
    #[setting(default = 0.97, machine = none,
              origin = "reasoning: the instants read move by a few hundredths from one image to the next",
              sources = "project, user, session", writer = author)]
    pub screen_share_least: f64,

    /// The images handed over in a row, none of them told as shown by the system, past which the
    /// panel counts them by the time they were handed over, and says so.
    #[reflect(range(1..=240), unit = "count(images)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: more than are ever in flight between the engine and the system",
              sources = "project, user, session", writer = author)]
    pub untold_most: u32,

    /// The ground of the panel: its red, its green and its blue, as the screen takes them.
    #[reflect(range(0.0..=1.0), unit = "ratio", length(3..=3), color_space = "srgb", editor(display = "color"))]
    #[setting(default = SettingList::of(&[0.055, 0.063, 0.078]), machine = none,
              origin = "reasoning: near black, so that light letters read over any image",
              sources = "project, user, session", writer = author)]
    pub ground_color: SettingList<f64>,

    /// The figures: their red, their green and their blue, as the screen takes them.
    #[reflect(range(0.0..=1.0), unit = "ratio", length(3..=3), color_space = "srgb", editor(display = "color"))]
    #[setting(default = SettingList::of(&[0.94, 0.957, 0.973]), machine = none,
              origin = "reasoning: near white, the highest contrast with the ground",
              sources = "project, user, session", writer = author)]
    pub figure_color: SettingList<f64>,

    /// The names of the lines and the note: their red, their green and their blue, as the screen
    /// takes them.
    #[reflect(range(0.0..=1.0), unit = "ratio", length(3..=3), color_space = "srgb", editor(display = "color"))]
    #[setting(default = SettingList::of(&[0.588, 0.659, 0.729]), machine = none,
              origin = "reasoning: under the figures, which stand out, and over the contrast of 4.5 that WCAG 2.2 asks of a text",
              sources = "project, user, session", writer = author)]
    pub name_color: SettingList<f64>,
}
