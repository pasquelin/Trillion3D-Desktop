//! Who has the hand: where the keys that are no field's go (`docs/specs/editeur.md` §18.5: after a
//! press, what can take the keys and lies under the pointer, nearest first, has them; the window
//! itself at least). The zone of the last press of a button of the mouse has it: the view, the
//! tree of the scene, or anything else (a panel, the header, a rail, the status bar). A key of the
//! view plays only while the view has the hand; one that acts on what is chosen (remove it, frame
//! it, hide it) plays from the tree of the scene too, which lists what the view shows. A key of
//! the whole editor plays wherever the hand is.

use crate::command::{Action, KeyContext};
use crate::session::PanelId;

/// The zone that has the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hand {
    /// The 3D view: it has the hand at the opening, as the editor opens on it.
    View,
    /// The tree of the scene, in its zone or in a window of its own.
    SceneTree,
    /// Any other zone: a panel, the header, a rail, the status bar, the welcome.
    Elsewhere,
}

impl Hand {
    /// What has the hand after a press: in the window of its own of the panel `apart`, that
    /// panel; else in the view (`in_view`, its bars over it included), the view; else the panel
    /// open in the zone pressed, `under`, if one is.
    pub(crate) fn after_press(
        apart: Option<PanelId>,
        in_view: bool,
        under: Option<PanelId>,
    ) -> Self {
        match apart.or(if in_view { None } else { under }) {
            Some(PanelId::SceneTree) => Self::SceneTree,
            Some(_) => Self::Elsewhere,
            None if in_view => Self::View,
            None => Self::Elsewhere,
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

    /// A press in the view gives it the hand; in the tree of the scene (in its zone or its window
    /// of its own), to the tree; in Details, a window of its own of another panel, or anywhere
    /// else (a rail, the header, the tabs), to neither.
    #[test]
    fn a_press_gives_the_hand_to_the_zone_it_lands_in() {
        let tree = Some(PanelId::SceneTree);
        let details = Some(PanelId::Properties);
        assert_eq!(Hand::after_press(None, true, None), Hand::View);
        assert_eq!(Hand::after_press(None, false, tree), Hand::SceneTree);
        assert_eq!(Hand::after_press(tree, false, None), Hand::SceneTree);
        assert_eq!(Hand::after_press(None, false, details), Hand::Elsewhere);
        assert_eq!(Hand::after_press(details, false, tree), Hand::Elsewhere);
        assert_eq!(Hand::after_press(None, false, None), Hand::Elsewhere);
    }
}
