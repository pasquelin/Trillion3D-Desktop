//! The settings of the debugging of the engine shown in the editor (`editor.debug.*`): how often it
//! reads, how much its charts keep, what each ink means, where its pill lies.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingChoice, Settings};

/// What the chart of the images shows of each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.debug_image_unit", version = 1, default)]
pub(crate) enum ImageUnit {
    /// The images a second it makes: the higher, the smoother.
    #[default]
    ImagesPerSecond,
    /// Its time, in milliseconds.
    Milliseconds,
}

/// The debugging of the engine (`editor.debug.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.debug_settings",
    version = 1,
    default,
    editor(title = "Debugging of the engine", category = "debug")
)]
#[settings(domain = "editor.debug", group = none)]
pub(crate) struct DebugSettings {
    /// The time between two readings of the engine, in milliseconds: the most often its panel and its
    /// pill are drawn again for themselves.
    #[reflect(range(50.0..=5000.0), unit = "ms", editor(title = "Time between two readings", category = "debug"))]
    #[setting(default = 500.0, machine = none,
              origin = "reasoning: two readings a second, slow enough to be read, fast enough to follow a gesture",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) refresh_ms: f64,

    /// The last images the charts of time keep.
    #[reflect(range(2..=4000), unit = "count(images)", editor(title = "Images kept by the charts", category = "debug"))]
    #[setting(default = 240, machine = none,
              origin = "reasoning: four seconds at 60 images a second, two at 120: a hitch stays in view long enough to be pointed",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) images: u32,

    /// The last readings the chart of memory keeps.
    #[reflect(range(2..=4000), unit = "count(readings)", editor(title = "Readings kept by the chart of memory", category = "debug"))]
    #[setting(default = 240, machine = none,
              origin = "reasoning: two minutes at the default time between two readings, long enough to see a leak rise",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) readings: u32,

    /// What the chart of the images shows of each, in the panel and in the pill: its images a second or
    /// its time.
    #[reflect(editor(title = "Unit of the chart of images", category = "debug"))]
    #[setting(default = ImageUnit::ImagesPerSecond, machine = none,
              origin = "reasoning: the images a second are what a person compares with the rate of the screen; the time is one choice away",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) image_unit: ImageUnit,

    /// The last images whose steps each reading asks, and those `editor.debug.get` lists.
    #[reflect(range(1..=64), unit = "count(images)", editor(title = "Images whose steps are read", category = "debug"))]
    #[setting(default = 8, machine = none,
              origin = "reasoning: a few images a reading show how the steps change, for a fraction of the cost of them all",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) step_images: u32,

    /// The most readings of the graphics card alone once the view stopped: the card gives the time of an
    /// image a few images after it, and a card that never gives it is asked no more. 0: none.
    #[reflect(range(0..=64), unit = "count(readings)", editor(title = "Last readings of the graphics card", category = "debug"))]
    #[setting(default = 8, machine = none,
              origin = "reasoning: four seconds at the default time between two readings, far past the few images a card is late by; bounded, so that a view at rest is left alone",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) card_readings: u32,

    /// The longest time without a want between two images of one movement: past it, the view rested, and
    /// the time between them is no time of an image.
    #[reflect(range(5.0..=250.0), unit = "ms", editor(title = "Longest pause within a movement", category = "debug"))]
    #[setting(default = 25.0, machine = none,
              origin = "reasoning: a pointer gives sixty places a second at least, a key held thirty letters at most: the first is a movement, the second is typing",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) follow_ms: f64,

    /// The longest answer of a command written in the log, in characters: past it, cut.
    #[reflect(range(50..=4000), unit = "count(characters)", editor(title = "Longest answer written in the log", category = "debug"))]
    #[setting(default = 400, machine = none,
              origin = "reasoning: a few lines of the log, the whole answer staying one command away",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) answer_characters: u32,

    /// Where the pill lies across the view, from its left (0) to its right (1).
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Place of the pill across the view", category = "debug"))]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: the top right corner, where the measures of the engine were",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) pill_x: f64,

    /// Where the pill lies down the view, from its top (0) to its bottom (1).
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Place of the pill down the view", category = "debug"))]
    #[setting(default = 0.0, machine = none,
              origin = "reasoning: the top right corner, where the measures of the engine were",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) pill_y: f64,

    /// The ink of the processor, the same in every chart.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ink of the processor", category = "debug"))]
    #[setting(default = 0x33_8c_ed, machine = none,
              origin = "reasoning: told apart by every eye on the ground of the panels, checked with the distances of colors for the three color blindnesses",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) processor_ink: u32,

    /// The ink of the graphics card, the same in every chart.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ink of the graphics card", category = "debug"))]
    #[setting(default = 0xe2_4d_8b, machine = none,
              origin = "reasoning: told apart by every eye on the ground of the panels, checked with the distances of colors for the three color blindnesses",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) card_ink: u32,

    /// The ink of the first step of an image, the same in every chart.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ink of the first step of an image", category = "debug"))]
    #[setting(default = 0x00_a8_88, machine = none,
              origin = "reasoning: told apart by every eye on the ground of the panels, checked with the distances of colors for the three color blindnesses",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) step_first_ink: u32,

    /// The ink of the second step of an image, the same in every chart.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ink of the second step of an image", category = "debug"))]
    #[setting(default = 0xe7_66_24, machine = none,
              origin = "reasoning: told apart by every eye on the ground of the panels, checked with the distances of colors for the three color blindnesses",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) step_second_ink: u32,

    /// The ink of the third step of an image, the same in every chart.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ink of the third step of an image", category = "debug"))]
    #[setting(default = 0x98_87_ef, machine = none,
              origin = "reasoning: told apart by every eye on the ground of the panels, checked with the distances of colors for the three color blindnesses",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) step_third_ink: u32,

    /// The ink of the fourth step of an image, the same in every chart.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ink of the fourth step of an image", category = "debug"))]
    #[setting(default = 0xa8_9a_1a, machine = none,
              origin = "reasoning: told apart by every eye on the ground of the panels, checked with the distances of colors for the three color blindnesses",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) step_fourth_ink: u32,
}
