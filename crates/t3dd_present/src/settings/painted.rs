//! The settings `present.painted.*`: how the image the processor paints for a window reaches its
//! output (`crate::painted`).

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `present.painted.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "present.painted_settings", version = 1, default)]
#[settings(domain = "present.painted", group = none)]
pub struct PresentPaintedSettings {
    /// The rectangles changed a painted image sends at most: past them, the pair whose union adds
    /// the fewest pixels is joined.
    #[reflect(range(1..=64), unit = "count(rectangles)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: as a compositor bounds the rectangles of its damage (wlroots, WLR_DAMAGE_RING_MAX_RECTS, 20): 16 hold the parts of an interface an image changes, a copy each",
              sources = "project, platform, user, session", writer = author)]
    pub changed_rects_most: u32,

    /// The images asked again in a row for a painted image that did not reach the output (the
    /// upload ring too small, an image lost); past them, it waits for the next one painted. As many
    /// in a row that lack what lies over their view are not shown; past them, they are.
    #[reflect(range(1..=600), unit = "count(images)")]
    #[setting(default = 30, machine = none,
              origin = "reasoning: the upload ring grows in two points of service, once the card gave its regions back: a few images; half a second at 60 Hz holds them, and a cause that stays never keeps a window at rest drawing",
              sources = "project, platform, user, session", writer = author)]
    pub retries_most: u32,
}
