//! The settings `present.in_flight.*`: when `present.images_in_flight = auto` goes from one image
//! in flight to two and back
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md`
//! §3.12).

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `present.in_flight.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "present.in_flight_settings", version = 1, default)]
#[settings(domain = "present.in_flight", group = none)]
pub struct PresentInFlightSettings {
    /// The share of the period of the display, in thousandths, the known work of an image (the
    /// processor, then the card where it says its time) must hold in for `auto` to keep one image
    /// in flight.
    #[reflect(range(100..=1_000), unit = "count(permille)")]
    #[setting(default = 900, machine = none,
              origin = "to_measure: bench/pacing; a tenth of the period left for what the work does not say",
              sources = "project, platform, user, session", writer = author)]
    pub auto_budget_permille: u32,

    /// How long `auto` keeps the images in flight it has before it changes them again: the time the
    /// images late are counted over at one image, the time without an image late at two.
    #[reflect(range(10..=60_000), unit = "ms")]
    #[setting(default = 500, machine = none,
              origin = "to_measure: bench/pacing, the slips of a switch; half a second is not seen as a hesitation",
              sources = "project, platform, user, session", writer = author)]
    pub hysteresis_ms: u32,

    /// The images late (still in flight at the next refresh), or past the share of the period,
    /// within `present.in_flight.hysteresis_ms` that make `auto` go to two images in flight.
    #[reflect(range(1..=1_000), unit = "count(images)")]
    #[setting(default = 3, machine = none,
              origin = "to_measure: bench/pacing; one or two images late are an incident, three in half a second a rate not held",
              sources = "project, platform, user, session", writer = author)]
    pub auto_late_images: u32,
}
