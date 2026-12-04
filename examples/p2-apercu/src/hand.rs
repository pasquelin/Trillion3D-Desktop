//! Who has the hand: where the keys that are no field's go (`docs/specs/editeur.md` §18.5: after a
//! press, what can take the keys and lies under the pointer, nearest first, has them). A press in
//! the document (the view, its bars, the band of its tabs) gives the hand to the document in front:
//! the keys of the view play there while the scene is in front. A press in the tree of the scene
//! gives it to the tree; one in the body of any other panel, to that panel, where no key of the
//! view plays. A press on a button that takes no key (a rail, the header, the status bar) leaves
//! the hand where it was, as a bar of tools of an application of the desktop does: the view keeps
//! its keys, and no click in it is needed again, which would change what is chosen. A key that
//! acts on what is chosen (remove it, frame it, hide it) plays from the tree too, which lists what
//! the view shows; a key of the whole editor plays wherever the hand is.

use crate::command::{Action, KeyContext};
use crate::session::PanelId;

/// The zone that has the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hand {
    /// The document in front, the 3D view when it is the scene: it has the hand at the opening,
    /// as the editor opens on it.
    View,
    /// The tree of the scene, in its zone or in a window of its own.
    SceneTree,
    /// Another panel.
    Elsewhere,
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
    /// What has the hand after a press that lands at `pressed`, it having it before.
    pub(crate) fn after_press(self, pressed: Pressed) -> Self {
        match pressed {
            Pressed::Document => Self::View,
            Pressed::Panel(Some(PanelId::SceneTree)) => Self::SceneTree,
            Pressed::Panel(_) => Self::Elsewhere,
            Pressed::Bar => self,
        }
    }

    /// Whether the key of `action` plays while it has the hand.
    pub(crate) fn hears(self, action: Action) -> bool {
        match action.context() {
            KeyContext::Everywhere => true,
            KeyContext::View => match self {
                Self::View => true,
                Self::SceneTree => action.acts_on_chosen(),
                Self::Elsewhere => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a press in a panel, Delete, F, S and the other keys of the view play nothing; in the
    /// tree, those on what is chosen play; in the view, all; the keys of the whole editor always.
    #[test]
    fn a_key_of_the_view_plays_only_where_the_hand_is() {
        for action in [Action::Remove, Action::FrameChosen, Action::HideChosen] {
            assert!(Hand::View.hears(action), "{action:?}");
            assert!(Hand::SceneTree.hears(action), "{action:?} from the tree");
            assert!(!Hand::Elsewhere.hears(action), "{action:?} from a panel");
        }
        for action in [Action::ToolMove, Action::CameraBack, Action::TogglePause] {
            assert!(Hand::View.hears(action), "{action:?}");
            assert!(!Hand::SceneTree.hears(action), "{action:?} from the tree");
            assert!(!Hand::Elsewhere.hears(action), "{action:?} from a panel");
        }
        for hand in [Hand::View, Hand::SceneTree, Hand::Elsewhere] {
            assert!(
                hand.hears(Action::Undo) && hand.hears(Action::Quit),
                "{hand:?}"
            );
        }
    }

    /// A press in the document gives the hand to it; in the tree of the scene (its zone or its
    /// window of its own), to the tree; in the body of another panel, to that panel; a button of
    /// a rail, of the header or of the status bar leaves it where it was, whichever had it.
    #[test]
    fn a_press_gives_the_hand_to_the_zone_it_lands_in_and_a_button_of_a_bar_leaves_it() {
        let tree = Pressed::Panel(Some(PanelId::SceneTree));
        let details = Pressed::Panel(Some(PanelId::Properties));
        for before in [Hand::View, Hand::SceneTree, Hand::Elsewhere] {
            assert_eq!(before.after_press(Pressed::Document), Hand::View);
            assert_eq!(before.after_press(tree), Hand::SceneTree);
            assert_eq!(before.after_press(details), Hand::Elsewhere);
            assert_eq!(before.after_press(Pressed::Panel(None)), Hand::Elsewhere);
            assert_eq!(before.after_press(Pressed::Bar), before, "a bar keeps it");
        }
    }
}
