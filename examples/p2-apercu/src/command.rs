//! The commands of the preview: every action has a name, written our way (`preview.world.grow`),
//! the keys that play it, and the label of its button. One table feeds the keys, the buttons of
//! the panel and the band at the bottom of the image that says the last command played and its
//! answer. It is local to the preview: the engine's registry of commands is not wired here.

use std::fmt::Write as _;

use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use crate::canvas::{Canvas, Pixel, rgb};
use crate::editor::palette;
use crate::font;
use crate::panel::Rect;

/// What a command does: one action, whether a key or a button plays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Stop the world, or start it again.
    TogglePause,
    /// Ten times the entities.
    MoreEntities,
    /// A tenth of the entities.
    FewerEntities,
    /// Show the next pattern.
    NextPattern,
    /// Hide the panel, or show it again.
    TogglePanel,
    /// Close the preview.
    Quit,
    /// Put the camera of the view in space back where it started.
    ResetCamera,
    /// Turn the camera around the world, to the left or to the right.
    TurnLeft,
    TurnRight,
    /// Raise the camera, or lower it.
    TiltUp,
    TiltDown,
    /// Bring the camera closer to the world, or take it farther.
    Closer,
    Farther,
    /// Make an entity, and choose it.
    CreateEntity,
    /// Remove the entity chosen.
    RemoveEntity,
    /// Undo the last edit of the world, or redo the last undone.
    Undo,
    Redo,
    /// Hide the list of the entities, or show it again.
    ToggleList,
    /// The tool of the mouse in the view: choose an entity (and turn the camera), or move the
    /// entity chosen along one of its axes.
    ChooseTool,
    MoveTool,
    /// Move the entity chosen where a drag along one of its axes took it.
    MoveEntity,
    /// Give the entity chosen the next colour of the palette.
    RecolourEntity,
    /// The value of the entity chosen that the keys change: the next one; and change it up or
    /// down by a step.
    NextValue,
    RaiseValue,
    LowerValue,
}

/// A key that plays a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyMatch {
    /// A key of this name, under any layout of the keyboard.
    Named(NamedKey),
    /// A key that gives this sign, under the layout of the keyboard.
    Sign(&'static str),
    /// The key at this place of the keyboard.
    Place(KeyCode),
    /// The key at this place, with Command held.
    CommandPlace(KeyCode),
    /// The key at this place, with Command and Shift held.
    CommandShiftPlace(KeyCode),
}

impl KeyMatch {
    /// Whether the key `logical`, at `physical`, pressed with `modifiers`, is this one.
    fn matches(self, logical: &Key, physical: PhysicalKey, modifiers: ModifiersState) -> bool {
        match self {
            Self::Named(name) => *logical == Key::Named(name),
            Self::Sign(sign) => matches!(logical, Key::Character(text) if text.as_str() == sign),
            Self::Place(code) => physical == PhysicalKey::Code(code),
            Self::CommandPlace(code) => {
                modifiers.super_key() && physical == PhysicalKey::Code(code)
            }
            Self::CommandShiftPlace(code) => {
                modifiers.super_key()
                    && modifiers.shift_key()
                    && physical == PhysicalKey::Code(code)
            }
        }
    }
}

/// A command: its name, its action, the keys that play it, and its button.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Command {
    /// Its name, which a key, a button or a terminal would call.
    pub(crate) name: &'static str,
    /// What it does.
    pub(crate) action: Action,
    /// The keys that play it.
    pub(crate) keys: &'static [KeyMatch],
    /// The key its button shows.
    pub(crate) key_label: &'static str,
    /// What its button says.
    pub(crate) label: &'static str,
    /// What its button says while its action holds (the world paused), if something else.
    pub(crate) label_on: Option<&'static str>,
}

/// The commands that have a button on the panel: the first ones of [`COMMANDS`], top first. The
/// others are played by their keys alone.
pub(crate) const BUTTONS: usize = 7;

/// The commands: those with a button first, in the order of the buttons of the panel, top first.
/// A key is read in this order: a key with Command and Shift comes before the same with Command,
/// which comes before the same alone.
pub(crate) const COMMANDS: [Command; 25] = [
    Command {
        name: "preview.world.pause",
        action: Action::TogglePause,
        keys: &[KeyMatch::Place(KeyCode::KeyP)],
        key_label: "P",
        label: "PAUSE THE WORLD",
        label_on: Some("RESUME THE WORLD"),
    },
    Command {
        name: "preview.world.grow",
        action: Action::MoreEntities,
        keys: &[
            KeyMatch::Sign("+"),
            KeyMatch::Sign("="),
            KeyMatch::Place(KeyCode::NumpadAdd),
            KeyMatch::Named(NamedKey::ArrowUp),
        ],
        key_label: "+",
        label: "10× MORE ENTITIES",
        label_on: None,
    },
    Command {
        name: "preview.world.shrink",
        action: Action::FewerEntities,
        keys: &[
            KeyMatch::Sign("-"),
            KeyMatch::Place(KeyCode::NumpadSubtract),
            KeyMatch::Named(NamedKey::ArrowDown),
        ],
        key_label: "-",
        label: "10× FEWER ENTITIES",
        label_on: None,
    },
    Command {
        name: "preview.pattern.next",
        action: Action::NextPattern,
        keys: &[KeyMatch::Named(NamedKey::Space)],
        key_label: "SPACE",
        label: "NEXT PATTERN",
        label_on: None,
    },
    Command {
        name: "preview.camera.reset",
        action: Action::ResetCamera,
        keys: &[
            KeyMatch::Place(KeyCode::KeyC),
            KeyMatch::Named(NamedKey::Home),
        ],
        key_label: "C",
        label: "CAMERA BACK",
        label_on: None,
    },
    Command {
        name: "preview.panel.toggle",
        action: Action::TogglePanel,
        keys: &[KeyMatch::Place(KeyCode::KeyH)],
        key_label: "H",
        label: "HIDE THE COLUMN",
        label_on: None,
    },
    Command {
        name: "preview.app.quit",
        action: Action::Quit,
        keys: &[
            KeyMatch::Named(NamedKey::Escape),
            KeyMatch::CommandPlace(KeyCode::KeyQ),
        ],
        key_label: "ESC",
        label: "QUIT",
        label_on: None,
    },
    Command {
        name: "preview.edit.redo",
        action: Action::Redo,
        keys: &[KeyMatch::CommandShiftPlace(KeyCode::KeyZ)],
        key_label: "CMD SHIFT Z",
        label: "REDO",
        label_on: None,
    },
    Command {
        name: "preview.edit.undo",
        action: Action::Undo,
        keys: &[KeyMatch::CommandPlace(KeyCode::KeyZ)],
        key_label: "CMD Z",
        label: "UNDO",
        label_on: None,
    },
    Command {
        name: "preview.entity.create",
        action: Action::CreateEntity,
        keys: &[KeyMatch::Place(KeyCode::KeyN)],
        key_label: "N",
        label: "NEW",
        label_on: None,
    },
    Command {
        name: "preview.entity.remove",
        action: Action::RemoveEntity,
        keys: &[
            KeyMatch::Named(NamedKey::Delete),
            KeyMatch::Named(NamedKey::Backspace),
        ],
        key_label: "DELETE",
        label: "DELETE",
        label_on: None,
    },
    Command {
        name: "preview.list.toggle",
        action: Action::ToggleList,
        keys: &[KeyMatch::Place(KeyCode::KeyL)],
        key_label: "L",
        label: "LIST",
        label_on: None,
    },
    Command {
        name: "preview.camera.left",
        action: Action::TurnLeft,
        keys: &[KeyMatch::Place(KeyCode::KeyA)],
        key_label: "A",
        label: "TURN LEFT",
        label_on: None,
    },
    Command {
        name: "preview.camera.right",
        action: Action::TurnRight,
        keys: &[KeyMatch::Place(KeyCode::KeyD)],
        key_label: "D",
        label: "TURN RIGHT",
        label_on: None,
    },
    Command {
        name: "preview.camera.up",
        action: Action::TiltUp,
        keys: &[KeyMatch::Place(KeyCode::KeyW)],
        key_label: "W",
        label: "RAISE THE CAMERA",
        label_on: None,
    },
    Command {
        name: "preview.camera.down",
        action: Action::TiltDown,
        keys: &[KeyMatch::Place(KeyCode::KeyS)],
        key_label: "S",
        label: "LOWER THE CAMERA",
        label_on: None,
    },
    Command {
        name: "preview.camera.closer",
        action: Action::Closer,
        keys: &[KeyMatch::Place(KeyCode::KeyZ)],
        key_label: "Z",
        label: "CLOSER",
        label_on: None,
    },
    Command {
        name: "preview.camera.farther",
        action: Action::Farther,
        keys: &[KeyMatch::Place(KeyCode::KeyX)],
        key_label: "X",
        label: "FARTHER",
        label_on: None,
    },
    Command {
        name: "preview.tool.choose",
        action: Action::ChooseTool,
        keys: &[KeyMatch::Place(KeyCode::KeyV)],
        key_label: "V",
        label: "CHOOSE",
        label_on: None,
    },
    Command {
        name: "preview.tool.move",
        action: Action::MoveTool,
        keys: &[KeyMatch::Place(KeyCode::KeyM)],
        key_label: "M",
        label: "MOVE",
        label_on: None,
    },
    // Played by a drag along an axis of the entity chosen, with the tool that moves; no key.
    Command {
        name: "preview.entity.move",
        action: Action::MoveEntity,
        keys: &[],
        key_label: "DRAG",
        label: "MOVE ALONG AN AXIS",
        label_on: None,
    },
    Command {
        name: "preview.entity.recolour",
        action: Action::RecolourEntity,
        keys: &[KeyMatch::Place(KeyCode::KeyK)],
        key_label: "K",
        label: "COLOUR",
        label_on: None,
    },
    Command {
        name: "preview.value.next",
        action: Action::NextValue,
        keys: &[KeyMatch::Named(NamedKey::Tab)],
        key_label: "TAB",
        label: "NEXT VALUE",
        label_on: None,
    },
    Command {
        name: "preview.value.raise",
        action: Action::RaiseValue,
        keys: &[KeyMatch::Place(KeyCode::BracketRight)],
        key_label: "]",
        label: "RAISE THE VALUE",
        label_on: None,
    },
    Command {
        name: "preview.value.lower",
        action: Action::LowerValue,
        keys: &[KeyMatch::Place(KeyCode::BracketLeft)],
        key_label: "[",
        label: "LOWER THE VALUE",
        label_on: None,
    },
];

/// The command of `action`.
pub(crate) fn command_of(action: Action) -> &'static Command {
    let index = COMMANDS
        .iter()
        .position(|command| command.action == action)
        .unwrap_or_default();
    &COMMANDS[index]
}

/// The action of the key `logical` (its meaning under the layout of the keyboard), `physical` (its
/// place on the keyboard), pressed with `modifiers`, if a command has that key.
pub(crate) fn key_action(
    logical: &Key,
    physical: PhysicalKey,
    modifiers: ModifiersState,
) -> Option<Action> {
    COMMANDS
        .iter()
        .find(|command| {
            command
                .keys
                .iter()
                .any(|key| key.matches(logical, physical, modifiers))
        })
        .map(|command| command.action)
}

/// Why a command was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The world already has the most entities a command asks.
    Most(u64),
    /// The world already has the fewest.
    Fewest(u64),
    /// A world of that many entities is being made: one at a time.
    Making(u64),
    /// No entity is chosen.
    NoneChosen,
    /// Nothing to undo, or to redo.
    NothingToUndo,
    NothingToRedo,
    /// The entity the edit names is gone.
    Gone,
}

/// What a command answered.
pub(crate) type Answer = Result<(), Refusal>;

/// What played a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// A key.
    Key,
    /// A button of the panel.
    Button,
    /// A button of the bar of tools.
    Tool,
    /// The mouse, in the view.
    Mouse,
}

/// The room reserved for the text of the band, in bytes.
const BAND_BYTES: usize = 128;

/// The side of a dot of the band, in points: the banner's.
const DOT_POINTS: f64 = 1.5;

/// The space around the text of the band, in dots.
const PADDING_DOTS: i64 = 3;

/// What the band says before any command.
const NO_COMMAND: &str = "NONE YET";

/// What the band says before the command.
const HEAD: &str = "LAST COMMAND  ";

/// The background of the band, the words that say what it shows, the name of the command: the
/// colors of the window.
const BACKGROUND: Pixel = palette::BAR;
const HEAD_INK: Pixel = palette::NAME;
const INK: Pixel = palette::INK;

/// The answer of a command played.
const DONE_INK: Pixel = rgb(60, 210, 90);

/// The answer of a command refused.
const REFUSED_INK: Pixel = rgb(255, 150, 40);

/// The band at the bottom of the image: the last command played, what played it, and its answer.
/// Its text is written when a command plays, in a room reserved once; it is painted in the layer
/// the images are copied from, again only when it changed.
#[derive(Debug)]
pub(crate) struct Band {
    /// The last command, if one played, and its answer.
    last: Option<(Action, Answer)>,
    /// Its name and what played it, then its answer.
    command: String,
    answer: String,
    /// Whether the layer holds what it says.
    stale: bool,
}

impl Band {
    /// A band that says no command played yet.
    pub(crate) fn new() -> Self {
        let mut command = String::with_capacity(BAND_BYTES);
        command.push_str(NO_COMMAND);
        Self {
            last: None,
            command,
            answer: String::with_capacity(BAND_BYTES),
            stale: true,
        }
    }

    /// The last command played and its answer, if one played.
    pub(crate) fn last(&self) -> Option<(Action, Answer)> {
        self.last
    }

    /// Writes that `action`, played by `source`, answered `answer`. When a command plays, never
    /// at every image; in the room reserved.
    pub(crate) fn record(&mut self, action: Action, source: Source, answer: Answer) {
        self.last = Some((action, answer));
        let by = match source {
            Source::Key => "KEY",
            Source::Button => "BUTTON",
            Source::Tool => "TOOL",
            Source::Mouse => "MOUSE",
        };
        self.command.clear();
        let _ = write!(self.command, "{} ({by})", command_of(action).name);
        self.answer.clear();
        let _ = match answer {
            Ok(()) => write!(self.answer, "OK"),
            Err(Refusal::Most(most)) => {
                write!(self.answer, "REFUSED: ALREADY {most} ENTITIES, THE MOST")
            }
            Err(Refusal::Fewest(fewest)) => {
                write!(
                    self.answer,
                    "REFUSED: ALREADY {fewest} ENTITIES, THE FEWEST"
                )
            }
            Err(Refusal::Making(making)) => {
                write!(self.answer, "REFUSED: A WORLD OF {making} IS BEING MADE")
            }
            Err(Refusal::NoneChosen) => write!(self.answer, "REFUSED: NO ENTITY CHOSEN"),
            Err(Refusal::NothingToUndo) => write!(self.answer, "REFUSED: NOTHING TO UNDO"),
            Err(Refusal::NothingToRedo) => write!(self.answer, "REFUSED: NOTHING TO REDO"),
            Err(Refusal::Gone) => write!(self.answer, "REFUSED: THE ENTITY IS GONE"),
        };
        self.stale = true;
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.stale = true;
    }

    /// Paints the band in `rect` of `layer`, `scale` pixels to the point, if what it says changed
    /// since. No allocation.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, rect: Rect, scale: f64) {
        if !self.stale {
            return;
        }
        self.stale = false;
        let dot = dot_px(scale);
        layer.fill(rect.x, rect.y, rect.width, rect.height, BACKGROUND);
        let y = rect.y + PADDING_DOTS * dot;
        let mut x = rect.x + PADDING_DOTS * dot;
        for (text, ink) in [
            (HEAD, HEAD_INK),
            (self.command.as_str(), INK),
            ("  ", INK),
            (
                self.answer.as_str(),
                match self.last {
                    Some((_, Err(_))) => REFUSED_INK,
                    _ => DONE_INK,
                },
            ),
        ] {
            font::draw(layer, x, y, dot, ink, text);
            x += (font::width_in_dots(text) + 1) * dot;
        }
    }
}

/// The side of a dot of the band, in pixels, at `scale` pixels to the point.
fn dot_px(scale: f64) -> i64 {
    (DOT_POINTS * scale).round().max(1.0) as i64
}

/// The height of the band, in pixels, at `scale` pixels to the point.
pub(crate) fn height_px(scale: f64) -> i64 {
    (font::GLYPH_HEIGHT + 2 * PADDING_DOTS) * dot_px(scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_give_their_actions() {
        let none = ModifiersState::empty();
        let escape = Key::Named(NamedKey::Escape);
        let space = Key::Named(NamedKey::Space);
        let q = Key::Character("q".into());
        let q_place = PhysicalKey::Code(KeyCode::KeyQ);
        let elsewhere = PhysicalKey::Code(KeyCode::Escape);
        assert_eq!(key_action(&escape, elsewhere, none), Some(Action::Quit));
        assert_eq!(
            key_action(&space, PhysicalKey::Code(KeyCode::Space), none),
            Some(Action::NextPattern)
        );
        assert_eq!(
            key_action(&q, q_place, ModifiersState::SUPER),
            Some(Action::Quit)
        );
        assert_eq!(key_action(&q, q_place, none), None);
        assert_eq!(key_action(&q, q_place, ModifiersState::CONTROL), None);
        for more in [
            key_action(&Key::Character("+".into()), elsewhere, none),
            key_action(&Key::Character("=".into()), elsewhere, none),
            key_action(&Key::Named(NamedKey::ArrowUp), elsewhere, none),
            key_action(&q, PhysicalKey::Code(KeyCode::NumpadAdd), none),
        ] {
            assert_eq!(more, Some(Action::MoreEntities));
        }
        for fewer in [
            key_action(&Key::Character("-".into()), elsewhere, none),
            key_action(&Key::Named(NamedKey::ArrowDown), elsewhere, none),
            key_action(&q, PhysicalKey::Code(KeyCode::NumpadSubtract), none),
        ] {
            assert_eq!(fewer, Some(Action::FewerEntities));
        }
        let p = Key::Character("p".into());
        assert_eq!(
            key_action(&p, PhysicalKey::Code(KeyCode::KeyP), none),
            Some(Action::TogglePause)
        );
        let h = Key::Character("h".into());
        assert_eq!(
            key_action(&h, PhysicalKey::Code(KeyCode::KeyH), none),
            Some(Action::TogglePanel)
        );
    }

    #[test]
    fn every_action_has_one_command_with_a_name_of_ours() {
        for (index, command) in COMMANDS.iter().enumerate() {
            assert_eq!(command_of(command.action).name, command.name);
            assert!(command.name.starts_with("preview."));
            // A key for each, but the move, which a drag plays.
            assert_eq!(
                command.keys.is_empty(),
                command.action == Action::MoveEntity
            );
            assert!(
                COMMANDS[index + 1..]
                    .iter()
                    .all(|other| other.action != command.action && other.name != command.name),
                "one command per action, one name per command"
            );
            // Every sign of the name is in the font, which writes it in the band.
            assert!(
                command
                    .name
                    .chars()
                    .all(|sign| sign == '.' || sign.is_ascii_alphanumeric())
            );
        }
    }

    #[test]
    fn the_band_says_the_command_and_its_answer_in_its_room() {
        let mut band = Band::new();
        let rooms = (band.command.capacity(), band.answer.capacity());
        assert_eq!(band.last(), None);
        band.record(Action::MoreEntities, Source::Button, Ok(()));
        assert_eq!(band.command, "preview.world.grow (BUTTON)");
        assert_eq!(band.answer, "OK");
        band.record(
            Action::FewerEntities,
            Source::Key,
            Err(Refusal::Fewest(400)),
        );
        assert_eq!(band.command, "preview.world.shrink (KEY)");
        assert_eq!(band.answer, "REFUSED: ALREADY 400 ENTITIES, THE FEWEST");
        assert_eq!(
            band.last(),
            Some((Action::FewerEntities, Err(Refusal::Fewest(400))))
        );
        assert_eq!((band.command.capacity(), band.answer.capacity()), rooms);
        let mut layer = Canvas::with_capacity(640 * 400);
        layer.resize(640, 400);
        let rect = Rect {
            x: 0,
            y: 400 - height_px(1.0),
            width: 640,
            height: height_px(1.0),
        };
        band.paint(&mut layer, rect, 1.0);
        assert_eq!(layer.pixel(0, 399), Some(BACKGROUND));
        assert_eq!(
            layer.pixel(0, rect.y - 1),
            Some(Pixel::default()),
            "nothing above"
        );
        // Painted once: not again while nothing changed.
        layer.fill(0, 399, 1, 1, INK);
        band.paint(&mut layer, rect, 1.0);
        assert_eq!(layer.pixel(0, 399), Some(INK));
    }
}
