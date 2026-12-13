//! The menu of a panel, at a right click on its icon of a rail or on its head: « Move To » and
//! the places a panel takes (the one it stands in ticked), « Detach to Window » (the panel moves
//! to a window of the system of its own; « Attach » moves it back to its place), « Hide » (the
//! panel closes, its icon stays), « Remove from Rail » (its icon leaves the rail; the menu Window
//! finds it again). Each line plays a command: detaching and attaching are moves of the panel.

use crate::command::{Action, panel_title};
use crate::labels::{Label, Language};
use crate::session::{Editor, PanelId, PanelZone, ZONE_COUNT};
use t3dd_controls::widgets::{MenuEntry, MenuItem};
use t3dd_math::Rect;

/// The words of each place, in the order of [`PanelZone::ALL`].
const PLACES: [Label; ZONE_COUNT] = [
    Label::ZoneLeftTop,
    Label::ZoneLeftBottom,
    Label::ZoneLowStart,
    Label::ZoneLowStartSecond,
    Label::ZoneRightTop,
    Label::ZoneRightBottom,
    Label::ZoneLowEnd,
    Label::ZoneLowEndSecond,
];

/// Fixed (structure): the count of the lines: « Move To », a rule, « Detach to Window » (« Attach »
/// for a panel in a window of its own), « Hide », « Remove from Rail ».
pub(crate) const LINE_COUNT: usize = 5;

/// Fixed (structure): the place of the line « Move To ».
const MOVE_LINE: usize = 0;
/// Fixed (structure): the place of the line « Detach to Window ».
const DETACH_LINE: usize = 2;
/// Fixed (structure): the place of the line « Hide ».
const HIDE_LINE: usize = 3;
/// Fixed (structure): the place of the line « Remove from Rail ».
const UNRAIL_LINE: usize = 4;

/// The places `panel` may move to, the one it stands in ticked (none for a panel in a window of
/// its own): the lines of « Move To ».
pub(crate) fn places(
    language: Language,
    editor: &Editor,
    panel: PanelId,
) -> [MenuEntry<'static>; ZONE_COUNT] {
    let here = here(editor, panel);
    std::array::from_fn(|index| {
        MenuEntry::Item(MenuItem {
            tick: Some(Some(PanelZone::ALL[index]) == here),
            ..MenuItem::new(PLACES[index].text(language))
        })
    })
}

/// The place `panel` lies at on its rail, the one « Move To » ticks: none while it is detached.
fn here(editor: &Editor, panel: PanelId) -> Option<PanelZone> {
    editor
        .kept()
        .layout
        .window(panel)
        .is_none()
        .then(|| editor.kept().layout.zone(panel))
}

/// The lines of the menu of `panel`, « Move To » holding `places`: « Hide » greyed while it is
/// closed, with its title in the bubble of each line.
pub(crate) fn lines<'a>(
    language: Language,
    editor: &Editor,
    panel: PanelId,
    places: &'a [MenuEntry<'static>; ZONE_COUNT],
) -> [MenuEntry<'a>; LINE_COUNT] {
    let tip = panel_title(panel).text(language);
    [
        MenuEntry::Submenu(
            MenuItem {
                tip,
                ..MenuItem::new(Label::PanelMoveTo.text(language))
            },
            places,
        ),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem {
            tip,
            ..MenuItem::new(
                if editor.kept().layout.window(panel).is_some() {
                    Label::PanelAttach
                } else {
                    Label::PanelDetach
                }
                .text(language),
            )
        }),
        MenuEntry::Item(MenuItem {
            disabled: !editor.open(panel),
            tip,
            ..MenuItem::new(Label::PanelHide.text(language))
        }),
        MenuEntry::Item(MenuItem {
            tip,
            ..MenuItem::new(Label::PanelUnrail.text(language))
        }),
    ]
}

/// What a line chosen plays for `panel`: `line` of the menu, and `place` of its submenu if the
/// choice is there; detached, it moves to a window at `frame`; attached, back to its place on
/// its rail.
pub(crate) fn ask(
    (editor, panel): (&Editor, PanelId),
    line: usize,
    place: Option<usize>,
    frame: Rect,
) -> Option<Action> {
    match (line, place) {
        (MOVE_LINE, Some(place)) => {
            let zone = PanelZone::from_rank(place)?;
            // Its own place, ticked, leaves it where it is; another, last among its icons.
            (here(editor, panel) != Some(zone)).then_some(Action::PanelMove(panel, zone, u32::MAX))
        }
        (DETACH_LINE, None) if editor.kept().layout.window(panel).is_some() => {
            let (zone, rank) = crate::shell::rail_origin(&editor.kept().layout, panel);
            let rank = t3dd_base::noise::saturated_u32(rank);
            Some(Action::PanelMove(panel, zone, rank))
        }
        (DETACH_LINE, None) => Some(Action::PanelDetach(panel, frame)),
        (HIDE_LINE, None) => Some(Action::Panel(panel, false)),
        (UNRAIL_LINE, None) => Some(Action::PanelRail(panel, false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_of_a_panel_ticks_its_place_and_plays_a_command_by_line() {
        let mut editor = Editor::new(crate::history::DEPTH);
        let places = places(Language::French, &editor, PanelId::Quality);
        let ticked: Vec<bool> = places
            .iter()
            .map(|entry| matches!(entry, MenuEntry::Item(item) if item.tick == Some(true)))
            .collect();
        assert_eq!(
            ticked,
            [false, false, false, false, false, true, false, false],
            "Droite, en bas"
        );
        let words = |entry: &MenuEntry<'_>| match entry {
            MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => item.label.to_owned(),
            MenuEntry::Separator => "—".to_owned(),
        };
        let lines = lines(Language::French, &editor, PanelId::Quality, &places);
        let written: Vec<String> = lines.iter().map(words).collect();
        assert_eq!(
            written,
            [
                "Déplacer vers",
                "—",
                "Détacher dans une fenêtre",
                "Masquer",
                "Retirer du rail"
            ]
        );
        // Closed, « Hide » is greyed; open, it plays.
        assert!(matches!(lines[HIDE_LINE], MenuEntry::Item(item) if item.disabled));
        editor.set_open(crate::command::Writ::for_tests(), PanelId::Quality, true);
        let lines = super::lines(Language::French, &editor, PanelId::Quality, &places);
        assert!(matches!(lines[HIDE_LINE], MenuEntry::Item(item) if !item.disabled));
        let frame = Rect {
            left: 100.0,
            top: 80.0,
            width: 360.0,
            height: 400.0,
        };
        let ask =
            |editor: &Editor, line, place| ask((editor, PanelId::Quality), line, place, frame);
        assert_eq!(
            ask(&editor, MOVE_LINE, Some(2)),
            Some(Action::PanelMove(
                PanelId::Quality,
                PanelZone::LowStart,
                u32::MAX
            ))
        );
        // Each half of each end of the low band is a place of its own.
        assert_eq!(
            ask(&editor, MOVE_LINE, Some(7)),
            Some(Action::PanelMove(
                PanelId::Quality,
                PanelZone::LowEndSecond,
                u32::MAX
            ))
        );
        let written: Vec<String> = places.iter().map(words).collect();
        assert_eq!(
            written[2..4],
            ["Bas gauche, moitié gauche", "Bas gauche, moitié droite"]
        );
        assert_eq!(
            ask(&editor, DETACH_LINE, None),
            Some(Action::PanelDetach(PanelId::Quality, frame))
        );
        assert_eq!(
            ask(&editor, HIDE_LINE, None),
            Some(Action::Panel(PanelId::Quality, false))
        );
        assert_eq!(
            ask(&editor, UNRAIL_LINE, None),
            Some(Action::PanelRail(PanelId::Quality, false))
        );
        assert_eq!(ask(&editor, MOVE_LINE, None), None, "the submenu alone");
        // Its own place, the one ticked: it stays where it is, as an application does.
        assert_eq!(ask(&editor, MOVE_LINE, Some(5)), None, "where it is");
        // In a window of its own: no place ticked; « Attach » moves it back where its icon
        // stands, the second of the right column's second half.
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .layout
            .detach(PanelId::Quality, frame);
        let places = super::places(Language::French, &editor, PanelId::Quality);
        assert!(
            places
                .iter()
                .all(|entry| matches!(entry, MenuEntry::Item(item) if item.tick == Some(false)))
        );
        let lines = super::lines(Language::French, &editor, PanelId::Quality, &places);
        assert_eq!(words(&lines[DETACH_LINE]), "Rattacher");
        assert_eq!(
            ask(&editor, DETACH_LINE, None),
            Some(Action::PanelMove(
                PanelId::Quality,
                PanelZone::RightBottom,
                1
            ))
        );
    }
}
