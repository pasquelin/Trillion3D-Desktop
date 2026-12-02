//! The menu of a panel, at a right click on its icon of a rail or on its head: « Move To » and
//! the places a panel takes (the one it stands in ticked), « Hide » (the panel closes, its icon
//! stays), « Remove from Rail » (its icon leaves the rail; the menu Window finds it again). Each
//! line plays a command.

use crate::command::{Action, panel_title};
use crate::labels::{Label, Language};
use crate::session::{Editor, PanelId, PanelZone, ZONE_COUNT};
use crate::widgets::{MenuEntry, MenuItem};

/// The words of each place, in the order of [`PanelZone::ALL`].
const PLACES: [Label; ZONE_COUNT] = [
    Label::ZoneLeftTop,
    Label::ZoneLeftBottom,
    Label::ZoneLowStart,
    Label::ZoneRightTop,
    Label::ZoneRightBottom,
    Label::ZoneLowEnd,
];

/// The count of the lines: « Move To », a rule, « Hide », « Remove from Rail ».
pub(crate) const LINE_COUNT: usize = 4;

/// The place of each line.
const MOVE_LINE: usize = 0;
const HIDE_LINE: usize = 2;
const UNRAIL_LINE: usize = 3;

/// The places `panel` may move to, the one it stands in ticked: the lines of « Move To ».
pub(crate) fn places(
    language: Language,
    editor: &Editor,
    panel: PanelId,
) -> [MenuEntry<'static>; ZONE_COUNT] {
    let here = editor.layout.zone(panel);
    std::array::from_fn(|index| {
        MenuEntry::Item(MenuItem {
            tick: Some(PanelZone::ALL[index] == here),
            ..MenuItem::new(PLACES[index].text(language))
        })
    })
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
/// choice is there.
pub(crate) fn ask(panel: PanelId, line: usize, place: Option<usize>) -> Option<Action> {
    match (line, place) {
        (MOVE_LINE, Some(place)) => {
            let zone = *PanelZone::ALL.get(place)?;
            // Last among the icons of its new place.
            Some(Action::PanelMove(panel, zone, u32::MAX))
        }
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
            [false, false, false, false, true, false],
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
            ["Déplacer vers", "—", "Masquer", "Retirer du rail"]
        );
        // Closed, « Hide » is greyed; open, it plays.
        assert!(matches!(lines[HIDE_LINE], MenuEntry::Item(item) if item.disabled));
        editor.set_open(PanelId::Quality, true);
        let lines = super::lines(Language::French, &editor, PanelId::Quality, &places);
        assert!(matches!(lines[HIDE_LINE], MenuEntry::Item(item) if !item.disabled));
        assert_eq!(
            ask(PanelId::Quality, MOVE_LINE, Some(2)),
            Some(Action::PanelMove(
                PanelId::Quality,
                PanelZone::LowStart,
                u32::MAX
            ))
        );
        assert_eq!(
            ask(PanelId::Quality, HIDE_LINE, None),
            Some(Action::Panel(PanelId::Quality, false))
        );
        assert_eq!(
            ask(PanelId::Quality, UNRAIL_LINE, None),
            Some(Action::PanelRail(PanelId::Quality, false))
        );
        assert_eq!(
            ask(PanelId::Quality, MOVE_LINE, None),
            None,
            "the submenu alone"
        );
    }
}
