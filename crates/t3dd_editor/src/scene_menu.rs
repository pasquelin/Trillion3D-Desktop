//! The menu of a right click on a row of the tree of the scene: what can be done with the entity of
//! the row, which the right click chose first. The lines of the editor of the style, in its order,
//! with no rule between them, each with its glyph and its shortcut; the line that locks the moves
//! carries a tick. A line the engine plays is played by its command; one it has not yet is greyed,
//! and its bubble says so.

use crate::command::{Action, Held, SLOTS, Shortcuts};
use crate::labels::{Label, Language};
use t3dd_controls::icons::Icon;
use t3dd_controls::widgets::{MenuEntry, MenuItem};

/// What a line of the menu plays, when the engine has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SceneAsk {
    /// The name of the entity opened in its row, to be typed over.
    Rename,
    /// The camera framing the entity.
    Frame,
    /// The entity shown, or hidden.
    Show,
    /// What is chosen removed.
    Remove,
}

impl SceneAsk {
    /// Whether it edits the world: refused while one is being made.
    fn edits_the_world(self) -> bool {
        matches!(self, Self::Rename | Self::Show | Self::Remove)
    }
}

/// The shortcut said at the end of a line.
#[derive(Clone, Copy, Debug)]
enum Shortcut {
    None,
    /// A chord, written alike in every language.
    Chord(&'static str),
    /// A key whose name is a word of the language.
    Key(Label),
    /// The keys of an action the shortcuts of the session play: written as `default` says while
    /// both its places keep their keys by default (the words of the web editor), else as the
    /// session writes its first combination.
    Held(Action, &'static Shortcut),
}

/// A line of the menu: its words, its glyph, its shortcut, and what it plays with the words of its
/// bubble (none: the engine has it not yet).
#[derive(Clone, Copy, Debug)]
struct Line {
    label: Label,
    icon: Icon,
    shortcut: Shortcut,
    plays: Option<(SceneAsk, Label)>,
}

const fn waits(label: Label, icon: Icon, shortcut: Shortcut) -> Line {
    Line {
        label,
        icon,
        shortcut,
        plays: None,
    }
}

/// Fixed (structure): the place of the line that shows or hides the entity: its words follow the entity.
const SHOW_LINE: usize = 16;
/// Fixed (structure): the place of the line that locks the moves: it carries a tick.
const LOCK_LINE: usize = 15;

/// Fixed (structure): the count of the lines.
pub(crate) const LINE_COUNT: usize = 18;

/// The lines, in the order of the editor of the style.
const LINES: [Line; LINE_COUNT] = [
    Line {
        label: Label::RenameObject,
        icon: Icon::Rename,
        shortcut: Shortcut::Chord("F2"),
        plays: Some((SceneAsk::Rename, Label::RenameObjectHelp)),
    },
    waits(Label::MenuCut, Icon::Scissors, Shortcut::Chord("⌘X")),
    waits(Label::SceneCopy, Icon::Clipboard, Shortcut::Chord("⌘C")),
    waits(Label::MenuPaste, Icon::Clipboard, Shortcut::Chord("⌘V")),
    waits(Label::MenuDuplicate, Icon::Copy, Shortcut::Chord("⌘D")),
    waits(Label::MenuGroup, Icon::FolderPlus, Shortcut::Chord("⌘G")),
    waits(
        Label::MenuUngroup,
        Icon::FolderRemove,
        Shortcut::Chord("⇧⌘G"),
    ),
    waits(
        Label::MenuSelectChildren,
        Icon::Tree,
        Shortcut::Chord("⌃⌥D"),
    ),
    waits(
        Label::MenuSelectDescendants,
        Icon::Descendants,
        Shortcut::Chord("⇧⌘D"),
    ),
    waits(
        Label::MenuSelectSameKind,
        Icon::DotGrid,
        Shortcut::Chord("⇧⌘A"),
    ),
    waits(
        Label::MenuFindInFiles,
        Icon::FolderSearch,
        Shortcut::Chord("⌘B"),
    ),
    Line {
        label: Label::FrameSelection,
        icon: Icon::CropFree,
        shortcut: Shortcut::Held(Action::FrameChosen, &Shortcut::Chord("F")),
        plays: Some((SceneAsk::Frame, Label::FrameSelectionHelp)),
    },
    waits(Label::MenuIsolate, Icon::EyeCheck, Shortcut::Chord("/")),
    waits(
        Label::MenuSnapToFloor,
        Icon::Ground,
        Shortcut::Key(Label::KeyEnd),
    ),
    waits(
        Label::MenuViewThrough,
        Icon::Airplane,
        Shortcut::Chord("⇧⌘P"),
    ),
    waits(Label::MenuLockMovement, Icon::Padlock, Shortcut::None),
    Line {
        label: Label::HideObject,
        icon: Icon::EyeOff,
        shortcut: Shortcut::None,
        plays: Some((SceneAsk::Show, Label::HideObjectHelp)),
    },
    Line {
        label: Label::ToolDelete,
        icon: Icon::Trash,
        shortcut: Shortcut::Held(Action::Remove, &Shortcut::Key(Label::KeyDelete)),
        plays: Some((SceneAsk::Remove, Label::DeleteSelectionHelp)),
    },
];

/// What the menu shows of its entity: whether it is shown (the line that hides it, else the one
/// that shows it), and whether every axis of its moves is held (the tick of the lock); why what
/// edits the world is refused for now, if it is (its lines greyed, their bubble saying why).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SceneState {
    pub(crate) shown: bool,
    pub(crate) locked: bool,
    pub(crate) refused: Option<Label>,
}

impl Shortcut {
    /// Its words in `language`, the keys of an action as `shortcuts` hold them.
    fn words(self, language: Language, shortcuts: &Shortcuts) -> &str {
        match self {
            Self::None => "",
            Self::Chord(chord) => chord,
            Self::Key(key) => key.text(language),
            Self::Held(action, default) if shortcuts.places(action) == [Held::Default; SLOTS] => {
                default.words(language, shortcuts)
            }
            Self::Held(action, _) => shortcuts.words(action).unwrap_or_default(),
        }
    }
}

/// The lines of the menu in `language`, for an entity as `state` says, the keys of the actions
/// as `shortcuts` hold them. No list is built for them.
pub(crate) fn lines(
    language: Language,
    state: SceneState,
    shortcuts: &Shortcuts,
) -> [MenuEntry<'_>; LINE_COUNT] {
    let mut entries = [MenuEntry::Separator; LINE_COUNT];
    for (index, (slot, line)) in entries.iter_mut().zip(LINES).enumerate() {
        let (label, icon, plays) = if index == SHOW_LINE && !state.shown {
            (
                Label::ShowObject,
                Icon::Eye,
                line.plays.map(|(ask, _)| (ask, Label::ShowObjectHelp)),
            )
        } else {
            (line.label, line.icon, line.plays)
        };
        let shortcut = line.shortcut.words(language, shortcuts);
        let refused = state
            .refused
            .filter(|_| plays.is_some_and(|(ask, _)| ask.edits_the_world()));
        let tip = match (plays, refused) {
            (_, Some(why)) => why,
            (Some((_, help)), None) => help,
            (None, None) => Label::NotYet,
        };
        *slot = MenuEntry::Item(MenuItem {
            shortcut,
            icon: Some((icon, None)),
            tick: (index == LOCK_LINE).then_some(state.locked),
            disabled: plays.is_none() || refused.is_some(),
            tip: tip.text(language),
            ..MenuItem::new(label.text(language))
        });
    }
    entries
}

/// What the line `line` plays, if the engine plays it.
pub(crate) fn ask(line: usize) -> Option<SceneAsk> {
    LINES.get(line)?.plays.map(|(ask, _)| ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(entry: MenuEntry<'_>) -> MenuItem<'_> {
        match entry {
            MenuEntry::Item(item) => item,
            other => panic!("not a line: {other:?}"),
        }
    }

    const SHOWN: SceneState = SceneState {
        shown: true,
        locked: false,
        refused: None,
    };

    #[test]
    fn the_lines_are_the_web_editor_s_in_its_order_words_and_shortcuts_without_a_rule() {
        let shortcuts = Shortcuts::new();
        let lines = lines(Language::French, SHOWN, &shortcuts);
        let said: Vec<(&str, &str)> = lines
            .iter()
            .map(|entry| {
                let item = item(*entry);
                (item.label, item.shortcut)
            })
            .collect();
        assert_eq!(
            said,
            [
                ("Renommer l’objet", "F2"),
                ("Couper", "⌘X"),
                ("Copier", "⌘C"),
                ("Coller", "⌘V"),
                ("Dupliquer", "⌘D"),
                ("Grouper", "⌘G"),
                ("Dégrouper", "⇧⌘G"),
                ("Sélectionner les enfants", "⌃⌥D"),
                ("Sélectionner tous les descendants", "⇧⌘D"),
                ("Sélectionner la même sorte", "⇧⌘A"),
                ("Rechercher dans le navigateur de contenu", "⌘B"),
                ("Cadrer la sélection", "F"),
                ("Isoler la sélection", "/"),
                ("Poser au sol", "Fin"),
                ("Piloter l’acteur", "⇧⌘P"),
                ("Verrouiller le déplacement", ""),
                ("Masquer l’objet", ""),
                ("Supprimer", "Suppr"),
            ]
        );
        let english = super::lines(Language::English, SHOWN, &shortcuts);
        assert_eq!(item(english[11]).label, "Frame selection");
        assert_eq!(item(english[17]).shortcut, "Delete");
    }

    /// The lines that frame and remove write the keys the shortcuts of the session give them,
    /// once one of their places is changed; back to their defaults, the words of the web editor.
    #[test]
    fn the_keys_of_framing_and_removing_follow_the_shortcuts_of_the_session() {
        let mut shortcuts = Shortcuts::new();
        let Some(j) = t3dd_controls::widgets::single_key("j") else {
            panic!("j is one key");
        };
        assert!(shortcuts.set(Action::FrameChosen, 0, Held::Given(Some(j))));
        assert!(shortcuts.set(Action::Remove, 0, Held::Given(None)));
        let changed = lines(Language::French, SHOWN, &shortcuts);
        assert_eq!(item(changed[11]).shortcut, "J");
        assert_eq!(item(changed[17]).shortcut, "⌦", "its other place");
        assert!(shortcuts.set(Action::Remove, 0, Held::Default));
        let back = lines(Language::French, SHOWN, &shortcuts);
        assert_eq!(item(back[17]).shortcut, "Suppr");
    }

    #[test]
    fn what_the_engine_plays_is_live_with_its_help_the_rest_greyed_saying_why() {
        let shortcuts = Shortcuts::new();
        let lines = lines(Language::French, SHOWN, &shortcuts);
        let playable: Vec<usize> = (0..LINE_COUNT)
            .filter(|line| !item(lines[*line]).disabled)
            .collect();
        assert_eq!(playable, [0, 11, 16, 17]);
        for (line, entry) in lines.iter().enumerate() {
            let item = item(*entry);
            assert_eq!(ask(line).is_some(), !item.disabled, "line {line}");
            if item.disabled {
                assert_eq!(item.tip, "Pas encore développé", "line {line}");
            }
        }
        assert_eq!(
            item(lines[11]).tip,
            Label::FrameSelectionHelp.text(Language::French)
        );
        assert_eq!(ask(0), Some(SceneAsk::Rename));
        assert_eq!(ask(11), Some(SceneAsk::Frame));
        assert_eq!(ask(16), Some(SceneAsk::Show));
        assert_eq!(ask(17), Some(SceneAsk::Remove));
        assert_eq!(ask(LINE_COUNT), None);
    }

    /// While a world is being made, the lines that edit it (rename, show or hide, remove) are
    /// greyed, their bubble saying why; framing still plays.
    #[test]
    fn the_lines_that_edit_the_world_are_greyed_while_one_is_being_made() {
        let shortcuts = Shortcuts::new();
        let why = Label::RefusedMaking;
        let state = SceneState {
            refused: Some(why),
            ..SHOWN
        };
        let lines = lines(Language::French, state, &shortcuts);
        let playable: Vec<usize> = (0..LINE_COUNT)
            .filter(|line| !item(lines[*line]).disabled)
            .collect();
        assert_eq!(playable, [11], "framing alone");
        for line in [0, SHOW_LINE, 17] {
            assert_eq!(item(lines[line]).tip, why.text(Language::French), "{line}");
        }
    }

    #[test]
    fn a_hidden_entity_offers_to_show_it_and_the_lock_carries_its_tick() {
        let state = SceneState {
            shown: false,
            locked: true,
            refused: None,
        };
        let shortcuts = Shortcuts::new();
        let lines = lines(Language::French, state, &shortcuts);
        let show = item(lines[SHOW_LINE]);
        assert_eq!(show.label, "Afficher l’objet");
        assert_eq!(show.icon, Some((Icon::Eye, None)));
        assert_eq!(show.tip, Label::ShowObjectHelp.text(Language::French));
        assert_eq!(item(lines[LOCK_LINE]).tick, Some(true));
        let ticked = lines.iter().filter(|entry| item(**entry).tick.is_some());
        assert_eq!(ticked.count(), 1, "only the lock carries a tick");
        let shown = super::lines(Language::French, SHOWN, &shortcuts);
        assert_eq!(item(shown[SHOW_LINE]).icon, Some((Icon::EyeOff, None)));
        assert_eq!(item(shown[LOCK_LINE]).tick, Some(false));
    }
}
