//! What the loop tells the rest of the engine (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.8, §9): the facts
//! `display.*` the registry of the settings takes (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6), pushed only when the list
//! of the displays changed, and the words of the events of the windows.

use t3dd_command::{EVENT_PAYLOAD_WORDS, EventPayload};
use t3dd_settings::FactValue;
use t3dd_settings::fact_names::{
    DISPLAY_ANY_HDR, DISPLAY_ANY_VARIABLE_REFRESH, DISPLAY_COUNT, DISPLAY_MAX_REFRESH_HZ,
};

use crate::client::WindowId;
use crate::display::{DisplayInfo, DisplayReads};

/// The facts the module `window` gives.
pub(crate) const FACTS: &[&str] = &[
    DISPLAY_COUNT,
    DISPLAY_MAX_REFRESH_HZ,
    DISPLAY_ANY_HDR,
    DISPLAY_ANY_VARIABLE_REFRESH,
];

/// The facts of `displays`, as `reads` says the source read them: each with its value, `None`
/// when the displays do not say it (no cadence read, no high range nor variable refresh read:
/// never assumed).
pub(crate) fn display_facts(
    displays: &[DisplayInfo],
    reads: DisplayReads,
) -> [(&'static str, Option<FactValue>); FACTS.len()] {
    let count = u64::try_from(displays.len()).unwrap_or(u64::MAX);
    let max_refresh = displays
        .iter()
        .filter_map(DisplayInfo::max_refresh_hz)
        .reduce(f64::max);
    [
        (DISPLAY_COUNT, Some(FactValue::Unsigned(count))),
        (DISPLAY_MAX_REFRESH_HZ, max_refresh.map(FactValue::Float)),
        (
            DISPLAY_ANY_HDR,
            reads
                .hdr
                .then(|| FactValue::Bool(displays.iter().any(|d| d.hdr.is_hdr()))),
        ),
        (
            DISPLAY_ANY_VARIABLE_REFRESH,
            reads
                .variable_range
                .then(|| FactValue::Bool(displays.iter().any(|d| d.variable_range.is_some()))),
        ),
    ]
}

/// An event of the windows: its rank among the emitters, in the order of the topics the set of
/// commands declares (`commands::TOPICS`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Topic {
    Created,
    Destroyed,
    Resized,
    Moved,
    FocusChanged,
    OcclusionChanged,
    VisibilityChanged,
    ModeChanged,
    CloseRequested,
    DisplayAdded,
    DisplayRemoved,
    DisplayChanged,
    WindowDisplayChanged,
    SurfaceRevoked,
    SurfaceRestored,
    SurfaceReleaseSlow,
    ChangeRefused,
    CreateRefused,
}

// Its rank among the emitters (`rank`).
t3dd_base::define_choice_table!(pub(crate) Topic {
    Created,
    Destroyed,
    Resized,
    Moved,
    FocusChanged,
    OcclusionChanged,
    VisibilityChanged,
    ModeChanged,
    CloseRequested,
    DisplayAdded,
    DisplayRemoved,
    DisplayChanged,
    WindowDisplayChanged,
    SurfaceRevoked,
    SurfaceRestored,
    SurfaceReleaseSlow,
    ChangeRefused,
    CreateRefused
});

/// The words of an event of the window `id`: its slot and its generation, then `second`, what the
/// event says (a size, a position packed, a flag), then zeros.
pub(crate) fn window_words(id: WindowId, second: u64) -> EventPayload {
    let raw = id.raw();
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[0] = u64::from(raw.index());
    words[1] = u64::from(raw.generation().get());
    words[2] = second;
    words
}

/// The words of an event of the displays: how many changed, then how many are read now.
pub(crate) fn count_words(changed: u32, now: usize) -> EventPayload {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[0] = u64::from(changed);
    words[1] = u64::try_from(now).unwrap_or(u64::MAX);
    words
}

#[cfg(test)]
mod tests {
    use t3dd_base::{NanoDuration, Rate};
    use t3dd_settings::FactValue;

    use super::display_facts;
    use crate::display::{DisplayInfo, DisplayKey, DisplayReads, HdrCaps};

    #[test]
    fn the_facts_say_what_is_read_and_nothing_assumed() {
        let plain = DisplayInfo {
            key: DisplayKey(1),
            name: None,
            position_px: [0, 0],
            size_px: [800, 600],
            scale: 1.0,
            nominal: None,
            variable_range: None,
            hdr: HdrCaps::default(),
        };
        let all = DisplayReads {
            hdr: true,
            variable_range: true,
        };
        let facts = display_facts(&[plain], all);
        assert_eq!(facts[0].1, Some(FactValue::Unsigned(1)));
        assert_eq!(facts[1].1, None);
        assert_eq!(facts[2].1, Some(FactValue::Bool(false)));
        // A source that reads neither: the two facts absent, never false.
        let facts = display_facts(&[plain], DisplayReads::default());
        assert_eq!(facts[2].1, None);
        assert_eq!(facts[3].1, None);
        let fast = DisplayInfo {
            nominal: Some(Rate::whole(120)),
            variable_range: Some((NanoDuration(8_333_333), NanoDuration(41_666_667))),
            hdr: HdrCaps {
                potential_headroom: Some(16.0),
                ..HdrCaps::default()
            },
            ..plain
        };
        let facts = display_facts(&[plain, fast], all);
        assert!(matches!(facts[1].1, Some(FactValue::Float(hz)) if hz > 119.0 && hz < 121.0));
        assert_eq!(facts[2].1, Some(FactValue::Bool(true)));
        assert_eq!(facts[3].1, Some(FactValue::Bool(true)));
    }
}
