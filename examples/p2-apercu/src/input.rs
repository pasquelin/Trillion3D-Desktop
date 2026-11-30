//! What the keys and the mouse do, apart from the window: functions of a key, of a position, that
//! the tests call without a window nor a system.

use winit::dpi::PhysicalPosition;
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};

/// What a key pressed asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Close the preview: Escape, or Cmd+Q.
    Quit,
    /// Show the next pattern: Space.
    NextPattern,
    /// Ten times the entities: `+` (or `=`, its key without Shift), the `+` of the keypad, the
    /// up arrow.
    MoreEntities,
    /// A tenth of the entities: `-`, the `-` of the keypad, the down arrow.
    FewerEntities,
    /// Stop the world, or start it again: P.
    TogglePause,
    /// Nothing.
    Nothing,
}

/// The action of the key `logical` (its meaning under the layout of the keyboard), `physical` (its
/// place on the keyboard), pressed with `modifiers`.
pub(crate) fn key_action(
    logical: &Key,
    physical: PhysicalKey,
    modifiers: ModifiersState,
) -> Action {
    let command = modifiers.super_key();
    if *logical == Key::Named(NamedKey::Escape)
        || (command && physical == PhysicalKey::Code(KeyCode::KeyQ))
    {
        Action::Quit
    } else if *logical == Key::Named(NamedKey::Space) {
        Action::NextPattern
    } else if *logical == Key::Named(NamedKey::ArrowUp)
        || physical == PhysicalKey::Code(KeyCode::NumpadAdd)
        || is_character(logical, &["+", "="])
    {
        Action::MoreEntities
    } else if *logical == Key::Named(NamedKey::ArrowDown)
        || physical == PhysicalKey::Code(KeyCode::NumpadSubtract)
        || is_character(logical, &["-"])
    {
        Action::FewerEntities
    } else if physical == PhysicalKey::Code(KeyCode::KeyP) {
        Action::TogglePause
    } else {
        Action::Nothing
    }
}

/// Whether `key` gives one of `characters`.
fn is_character(key: &Key, characters: &[&str]) -> bool {
    match key {
        Key::Character(text) => characters.contains(&text.as_str()),
        _ => false,
    }
}

/// The place in the image of a position of the mouse in the window: both in pixels, from the top
/// left corner, so one is the other.
pub(crate) fn cursor_in_image(position: PhysicalPosition<f64>) -> (f64, f64) {
    (position.x, position.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{Canvas, Pixel};
    use crate::card::Pattern;
    use crate::overlay::{CROSS, MARK, Overlay};

    /// The pixel at `x`, `y` of `canvas`.
    fn at(canvas: &Canvas, x: u32, y: u32) -> Pixel {
        let index = (y as usize * canvas.width() as usize + x as usize) * 4;
        let bytes = &canvas.bytes()[index..index + 4];
        [bytes[0], bytes[1], bytes[2], bytes[3]]
    }

    fn canvas() -> Canvas {
        let mut canvas = Canvas::with_capacity(400 * 300);
        canvas.resize(400, 300);
        canvas
    }

    #[test]
    fn keys_give_their_actions() {
        let none = ModifiersState::empty();
        let escape = Key::Named(NamedKey::Escape);
        let space = Key::Named(NamedKey::Space);
        let q = Key::Character("q".into());
        let q_place = PhysicalKey::Code(KeyCode::KeyQ);
        let elsewhere = PhysicalKey::Code(KeyCode::Escape);
        assert_eq!(key_action(&escape, elsewhere, none), Action::Quit);
        assert_eq!(
            key_action(&space, PhysicalKey::Code(KeyCode::Space), none),
            Action::NextPattern
        );
        assert_eq!(key_action(&q, q_place, ModifiersState::SUPER), Action::Quit);
        assert_eq!(key_action(&q, q_place, none), Action::Nothing);
        assert_eq!(
            key_action(&q, q_place, ModifiersState::CONTROL),
            Action::Nothing
        );
        for more in [
            key_action(&Key::Character("+".into()), elsewhere, none),
            key_action(&Key::Character("=".into()), elsewhere, none),
            key_action(&Key::Named(NamedKey::ArrowUp), elsewhere, none),
            key_action(&q, PhysicalKey::Code(KeyCode::NumpadAdd), none),
        ] {
            assert_eq!(more, Action::MoreEntities);
        }
        for fewer in [
            key_action(&Key::Character("-".into()), elsewhere, none),
            key_action(&Key::Named(NamedKey::ArrowDown), elsewhere, none),
            key_action(&q, PhysicalKey::Code(KeyCode::NumpadSubtract), none),
        ] {
            assert_eq!(fewer, Action::FewerEntities);
        }
        assert_eq!(
            key_action(
                &Key::Character("p".into()),
                PhysicalKey::Code(KeyCode::KeyP),
                none
            ),
            Action::TogglePause
        );
        // Space goes through the patterns and comes back.
        assert_eq!(Pattern::Card.next(), Pattern::Field);
        assert_eq!(Pattern::Field.next(), Pattern::Card);
    }

    #[test]
    fn the_cross_follows_the_mouse() {
        let mut overlay = Overlay::new();
        overlay.set_cursor(Some(cursor_in_image(PhysicalPosition::new(120.0, 80.0))));
        let mut image = canvas();
        overlay.draw(&mut image, 1.0, 8.3);
        assert_eq!(at(&image, 120, 80), CROSS);
        assert_eq!(at(&image, 125, 80), CROSS, "an arm of the cross");
        overlay.set_cursor(None);
        let mut image = canvas();
        overlay.draw(&mut image, 1.0, 8.3);
        assert_ne!(at(&image, 120, 80), CROSS, "no cross once the mouse left");
    }

    #[test]
    fn a_click_leaves_a_mark_where_the_mouse_was() {
        let mut overlay = Overlay::new();
        overlay.set_cursor(Some(cursor_in_image(PhysicalPosition::new(50.0, 40.0))));
        overlay.mark();
        overlay.set_cursor(Some(cursor_in_image(PhysicalPosition::new(300.0, 40.0))));
        let mut image = canvas();
        overlay.draw(&mut image, 1.0, 8.3);
        assert_eq!(
            at(&image, 50, 40),
            MARK,
            "the mark stays where the click was"
        );
        assert_eq!(at(&image, 300, 40), CROSS, "the cross moved on");
    }
}
