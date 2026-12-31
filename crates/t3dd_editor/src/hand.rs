//! Who has the hand: where the keys that are no field's go (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` §18.5,
//! §18.19). A key a field taking typing does not take goes up to the editor of the scene, which
//! holds three sorts of keys:
//!
//! - those that act on what is chosen in the scene (remove it, hide it, frame it, choose nothing)
//!   play while the hand is in the view, in the tree of the scene, or in any other panel of the
//!   editor of the scene (the properties, the log, the history, the things to place…), in its zone
//!   or in a window of its own;
//! - the panels of content (the file browser, the library) keep these keys for themselves, even
//!   while nothing is chosen in them, so that no entity is removed from there by the way;
//! - those of the view alone (the letters of the tools, the flight of the camera, the keys of the
//!   swarm) play only while the view has the hand.
//!
//! A key of the whole editor (undo and redo on the document in front, the settings) plays wherever
//! the hand is. A press in the document (the view, its bars, the band of its tabs) gives the hand
//! to the document in front; one in a panel, to that panel. A press on a button that takes no key
//! (a rail, the header, the status bar) gives it to the editor of the scene, as a panel of it: the
//! keys on what is chosen still play, the letters of the tools and the flight wait for the next
//! press in the view.

use crate::command::{Action, KeyContext};
use crate::session::PanelId;

/// The zone that has the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hand {
    /// The document in front, the 3D view when it is the scene: it has the hand at the opening,
    /// as the editor opens on it. Every key of the scene plays.
    View,
    /// A panel of the editor of the scene, the tree among them (none: a bar of the frame): the
    /// keys that act on what is chosen play, not those of the view alone.
    ScenePanel(Option<PanelId>),
    /// A panel of content (the file browser, the library): no key of the scene plays.
    ContentPanel(PanelId),
}

/// Where a press lands, as the hand reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// The document in front: the view, its bars, the band of its tabs, the welcome.
    Document,
    /// The zone of a panel, the panel open there if one is; or the window of its own of a panel.
    Panel(Option<PanelId>),
    /// A button that takes no key: on a rail, in the header, in the status bar.
    Bar,
}

impl Hand {
    /// What has the hand after a press that lands at `pressed`, whatever had it before.
    pub(crate) fn after_press(pressed: Pressed) -> Self {
        match pressed {
            Pressed::Document => Self::View,
            Pressed::Panel(Some(panel @ (PanelId::Files | PanelId::Library))) => {
                Self::ContentPanel(panel)
            }
            Pressed::Panel(panel) => Self::ScenePanel(panel),
            Pressed::Bar => Self::ScenePanel(None),
        }
    }

    /// What has the hand once the panels shown changed: the view, when the panel that had it is
    /// shown no more (`shown` says which are: closed, its tab closed, hidden for the view to take
    /// the room), or when the view takes the room of every panel (`maximized`) while a bar had it;
    /// else the same. A key never goes to what no one sees.
    pub(crate) fn following(self, shown: impl Fn(PanelId) -> bool, maximized: bool) -> Self {
        match self {
            Self::ScenePanel(Some(panel)) | Self::ContentPanel(panel) if !shown(panel) => {
                Self::View
            }
            Self::ScenePanel(None) if maximized => Self::View,
            other => other,
        }
    }

    /// Whether the key of `action` plays while it has the hand.
    pub(crate) fn hears(self, action: Action) -> bool {
        if action.acts_on_chosen() || action == Action::ChooseAll {
            return !matches!(self, Self::ContentPanel(_));
        }
        match action.context() {
            KeyContext::Everywhere => true,
            KeyContext::View | KeyContext::Flight => self == Self::View,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What acts on what is chosen plays from the view and from every panel of the scene (the
    /// properties as the tree), never from the file browser nor the library; the keys of the view
    /// alone only from the view; those of the whole editor from everywhere.
    #[test]
    fn a_key_plays_where_its_sort_of_hand_is() {
        let on_chosen = [
            Action::Remove,
            Action::FrameChosen,
            Action::HideChosen,
            Action::ChooseNone,
        ];
        let properties = Hand::ScenePanel(Some(PanelId::Properties));
        let browser = Hand::ContentPanel(PanelId::Files);
        for action in on_chosen {
            assert!(Hand::View.hears(action), "{action:?}");
            assert!(properties.hears(action), "{action:?} from the properties");
            assert!(!browser.hears(action), "{action:?} from the browser");
        }
        for action in [Action::ToolMove, Action::CameraBack, Action::TogglePause] {
            assert!(Hand::View.hears(action), "{action:?}");
            assert!(!properties.hears(action), "{action:?} from a panel");
            assert!(!browser.hears(action), "{action:?} from the browser");
        }
        for hand in [Hand::View, properties, browser] {
            assert!(
                hand.hears(Action::Undo) && hand.hears(Action::Settings(true)),
                "{hand:?}"
            );
        }
    }

    /// A press in the document gives the hand to it; in the tree, the properties or any other panel
    /// of the scene (its zone or its window of its own), to a panel of the scene; in the file
    /// browser or the library, to a panel of content; a button of a rail, of the header or of the
    /// status bar, to the editor of the scene: the view loses its letters of tools, Delete stays.
    #[test]
    fn a_press_gives_the_hand_to_the_zone_it_lands_in_and_a_button_of_a_bar_to_the_scene() {
        let panel = |panel| Pressed::Panel(Some(panel));
        assert_eq!(Hand::after_press(Pressed::Document), Hand::View);
        for scene in [PanelId::SceneTree, PanelId::Properties, PanelId::Log] {
            let after = Hand::after_press(panel(scene));
            assert_eq!(after, Hand::ScenePanel(Some(scene)), "{scene:?}");
        }
        for content in [PanelId::Files, PanelId::Library] {
            let after = Hand::after_press(panel(content));
            assert_eq!(after, Hand::ContentPanel(content), "{content:?}");
        }
        assert_eq!(
            Hand::after_press(Pressed::Panel(None)),
            Hand::ScenePanel(None)
        );
        let bar = Hand::after_press(Pressed::Bar);
        assert!(
            !bar.hears(Action::ToolMove),
            "the view loses G after a rail"
        );
        assert!(bar.hears(Action::Remove), "Delete still plays");
    }

    /// The panel that had the hand shown no more (closed, hidden for the view to take the room),
    /// the view has it: Shift and Space gives the panels back; a panel still shown keeps it; a
    /// bar's hand goes to the view once the view takes the room.
    #[test]
    fn the_hand_of_a_panel_shown_no_more_goes_to_the_view() {
        let properties = Hand::ScenePanel(Some(PanelId::Properties));
        let browser = Hand::ContentPanel(PanelId::Files);
        let none_shown = |_: PanelId| false;
        let all_shown = |_: PanelId| true;
        for hand in [properties, browser] {
            assert_eq!(hand.following(none_shown, false), Hand::View, "{hand:?}");
            assert_eq!(hand.following(all_shown, false), hand, "{hand:?}");
        }
        let maximized = properties.following(none_shown, true);
        assert!(
            maximized.hears(Action::ToggleMaximize),
            "⇧Space gives it back"
        );
        let bar = Hand::ScenePanel(None);
        assert_eq!(bar.following(all_shown, false), bar);
        assert_eq!(bar.following(all_shown, true), Hand::View);
    }
}
