//! The base settings of the input (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9): the rings, the table of
//! the devices, the time of an event, the bounded reads, the grouped reports, the release on a
//! loss of focus and the injection.

use t3dd_base::MS_PER_SECOND;
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// Setting bound (input.ring_records): the fewest records of a ring.
pub const RING_RECORDS_LEAST: u32 = 256;

/// Setting bound (input.ring_records): the most records of a ring.
pub const RING_RECORDS_MOST: u32 = 16_777_216;

/// Setting bound (input.inject.max_events): the most events a call may be set to inject,
/// declared once, read by the range of the setting and by the bound of the text of a call.
pub(crate) const INJECT_MAX_EVENTS_MOST: u32 = 65_536;

/// Whether a producer dates an event by the system's time where its path gives one.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
)]
#[reflect(name = "input.os_timestamp_choice")]
#[setting_choice(table, crate)]
pub enum OsTimestamp {
    /// The system's time when the path gives one, within `input.timestamp.max_skew_ms`.
    Auto,
    /// The receipt's time always.
    Reception,
}

/// What the producers write while the process has not the focus.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
)]
#[reflect(name = "input.background_choice")]
pub enum Background {
    /// No press, axis, motion, wheel, touch nor text is written until the focus comes back; a
    /// release always is.
    Ignore,
    /// Everything is written: for a tool, or a game played with a gamepad beside another
    /// application.
    Keep,
}

/// The settings `input.*` of the rings and the reads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "input.base_settings", version = 1, default)]
#[settings(domain = "input", group = none)]
pub struct InputBaseSettings {
    /// The most events a second the rings are sized for.
    #[reflect(range(125..=1_000_000), unit = "Hz")]
    #[setting(default = 16_000, machine = none,
              origin = "reasoning: two mice at 8 000 Hz",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the rings are reserved when the module starts"))]
    pub max_event_rate_hz: u32,

    /// The time a ring holds at the most rate: a step or an image frozen that long loses no
    /// event.
    #[reflect(range(10..=10_000), unit = "ms")]
    #[setting(default = 250, machine = none,
              origin = "to_measure: B6 bench/entree-haute-frequence; a step or an image frozen a quarter of a second loses no event",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the rings are reserved when the module starts"))]
    pub ring_span_ms: u32,

    /// The records of each ring and of the injection queue. Empty (`{}` in a file, `null` in
    /// JSON): the rule, `max_event_rate_hz` × `ring_span_ms` ÷ 1 000 rounded up to a power of
    /// two, within the bounds.
    #[reflect(range(RING_RECORDS_LEAST..=RING_RECORDS_MOST), unit = "count(records)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the most rate over the span of a ring",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the rings are reserved when the module starts"))]
    pub ring_records: Option<u32>,

    /// Whether an event takes the system's time where its path gives one.
    #[setting(default = OsTimestamp::Auto, machine = none,
              origin = "reasoning: the system's time where the path gives it, the receipt's otherwise",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub os_timestamp: OsTimestamp,

    /// What the producers write while the process has not the focus.
    #[setting(default = Background::Ignore, machine = none,
              origin = "reasoning: nothing typed for another application reaches the game, and nothing stays held",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub background: Background,

    /// The least time between two grouped events (`input.ring_overflowed`) of one producer:
    /// the overflows seen within it are said together at its end, in one event, the module
    /// being served again at that end.
    #[reflect(range(100..=60_000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: one grouped event a second at most, not to drown the subscribers; the module reads its own, as it lives without the presentation in a host of tools",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub report_interval_ms: u32,

    /// The tries a read under a sequence number makes again when it crosses a write, before
    /// it gives the previous reading back.
    #[reflect(range(1..=64), unit = "count(tries)")]
    #[setting(default = 4, machine = none,
              origin = "to_measure: B6 bench/entree-haute-frequence; a read that crosses four writes in a row gives the previous reading, so the read of the start of an image stays bounded even at 8 000 Hz",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub read_retries: u32,
}

/// The settings `input.devices.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "input.devices_settings", version = 1, default)]
#[settings(domain = "input.devices", group = none)]
pub struct InputDevicesSettings {
    /// The slots of the table of the devices for the real devices; the injected devices have
    /// their slots beside them (`input.inject.devices`).
    #[reflect(range(4..=4_096), unit = "count(devices)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: four local players, their devices, and adapted peripherals; the injected devices have their slots besides (input.inject.devices)",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table and the board are reserved when the module starts"))]
    pub max: u16,
}

/// The settings `input.touch.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "input.touch_settings", version = 1, default)]
#[settings(domain = "input.touch", group = none)]
pub struct InputTouchSettings {
    /// The fingers followed at once on a touch surface.
    #[reflect(range(1..=256), unit = "count(points)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: ten fingers, and the margin of the tablets; the places are reserved when each ring opens; a finger more is refused and counted",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the places of the fingers are reserved when each ring opens"))]
    pub max_points: u16,
}

/// The settings `input.timestamp.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "input.timestamp_settings", version = 1, default)]
#[settings(domain = "input.timestamp", group = none)]
pub struct InputTimestampSettings {
    /// How much earlier than its receipt a time of the system may be; later than its receipt,
    /// or earlier by more, it is refused and the receipt's is taken.
    #[reflect(range(1..=10_000), unit = "ms")]
    #[setting(default = 50, machine = none,
              origin = "to_measure: B6 bench/entree-haute-frequence; past it, a jump of the clock and not a late event",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub max_skew_ms: u32,
}

/// The settings `input.focus_loss.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "input.focus_loss_settings", version = 1, default)]
#[settings(domain = "input.focus_loss", group = none)]
pub struct InputFocusLossSettings {
    /// Whether a window that loses the focus releases every key and button it holds.
    #[setting(default = true, machine = none,
              origin = "reasoning: no key stuck when the player comes back",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub release: bool,
}

/// The settings `input.inject.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "input.inject_settings", version = 1, default)]
#[settings(domain = "input.inject", group = none)]
pub struct InputInjectSettings {
    /// The most events one call of `input.event.simulate` injects.
    #[reflect(range(1..=INJECT_MAX_EVENTS_MOST), unit = "count(events)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a call of an agent does not fill the ring at once",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub max_events: u32,

    /// The injected devices the module opens with the door of the injection: `injected-0` to
    /// `injected-<n − 1>`, each its own source.
    #[reflect(range(1..=64), unit = "count(devices)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: four local players, each its injected source, so that an agent plays each (the reason of input.devices.max)",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the injected devices are opened with the door of the injection when the module starts"))]
    pub devices: u16,

    /// How far from the moment a call is accepted, before or after, the time an event of the
    /// call gives (`at_ns`) may be; farther, the call is refused.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 10_000, machine = none,
              origin = "reasoning: a replay sends in one call a recorded sequence of a few seconds, dated on the clock of the engine; past it, a fault of unit or the clock of another process, and an event dated far ahead would hold back every injection after it",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub time_window_ms: u32,

    /// The most a motion or a wheel of one injected event moves on each of its two values, in
    /// the unit of the device; farther, the call is refused.
    #[reflect(range(1..=1_000_000), unit = "count(units)")]
    #[setting(default = 100_000, machine = none,
              origin = "reasoning: a motion or a wheel of one event stays far below, even read over an image of a fast mouse; at the top bound, a queue full of motions at that bound stays below the units where the difference of two sums wraps",
              sources = "project, platform, user, session", writer = author,
              takes_effect = next_boundary)]
    pub max_motion: u32,
}

/// The records of each ring: `ring_records` when given (the registry holds it within its
/// bounds), otherwise the rule, the most rate over the span of a ring rounded up to a power of
/// two, within the bounds of the setting.
pub fn ring_records(settings: &InputBaseSettings) -> u32 {
    if let Some(records) = settings.ring_records {
        return records;
    }
    let events = u64::from(settings.max_event_rate_hz) * u64::from(settings.ring_span_ms);
    let records = events.div_ceil(MS_PER_SECOND).next_power_of_two();
    u32::try_from(records)
        .unwrap_or(RING_RECORDS_MOST)
        .clamp(RING_RECORDS_LEAST, RING_RECORDS_MOST)
}

#[cfg(test)]
mod tests {
    use super::{InputBaseSettings, RING_RECORDS_LEAST, RING_RECORDS_MOST, ring_records};

    #[test]
    fn the_rule_sizes_a_ring_on_the_rate_and_its_span() {
        let mut settings = InputBaseSettings::default();
        // 16 000 Hz over 250 ms: 4 000 records, rounded up to 4 096.
        assert_eq!(ring_records(&settings), 4_096);
        settings.max_event_rate_hz = 125;
        settings.ring_span_ms = 10;
        assert_eq!(ring_records(&settings), RING_RECORDS_LEAST);
        settings.max_event_rate_hz = 1_000_000;
        settings.ring_span_ms = 10_000;
        assert_eq!(ring_records(&settings), RING_RECORDS_MOST);
        settings.ring_records = Some(1_000);
        assert_eq!(ring_records(&settings), 1_000);
    }
}
