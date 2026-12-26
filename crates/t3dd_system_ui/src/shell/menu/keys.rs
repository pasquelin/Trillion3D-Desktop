//! The keys that open the menu of the application, as in every program of Windows: Alt alone, F10,
//! Alt+Space. `winit` keeps them from the system, which would open nothing of ours by them.
//!
//! The menu opens once they are all up: open, it takes the keyboard, and the game would never hear
//! their release.

use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey, NamedKey, PlatformEvent, WindowId};

/// What keys pressed alone ask.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum KeysMenu {
    /// The menu of the application: Alt, F10.
    Application,
    /// The menu of the window: Alt+Space.
    Window,
}

/// Fixed (structure): the keys followed, a bit each in [`MenuKeys::held`].
const LEFT_ALT: u8 = 1;
const RIGHT_ALT: u8 = 1 << 1;
const SPACE: u8 = 1 << 2;
const F10: u8 = 1 << 3;

/// The keys of a menu held now, and what they ask once up.
#[derive(Default)]
pub(super) struct MenuKeys {
    held: u8,
    modifiers: KeyModifiers,
    asks: Option<KeysMenu>,
}

impl MenuKeys {
    /// Hears `event` of `window`: the menu to open now, the last key that asked it being up. Allocates
    /// nothing.
    pub(super) fn hear(
        &mut self,
        window: Option<WindowId>,
        event: &PlatformEvent<'_>,
    ) -> Option<(WindowId, KeysMenu)> {
        match *event {
            PlatformEvent::Modifiers { held, .. } => self.modifiers = held,
            PlatformEvent::Key { repeat: true, .. } => {}
            PlatformEvent::Focus { .. }
            | PlatformEvent::Key {
                synthetic: true, ..
            } => *self = Self::default(),
            PlatformEvent::Key {
                code,
                logical,
                down,
                ..
            } => {
                let key = match code.and_then(KeyPlace::of_usage) {
                    // On many keyboards it types signs, and is no Alt.
                    Some(KeyPlace::AltRight)
                        if matches!(logical, LogicalKey::Named(NamedKey::AltGraph)) =>
                    {
                        0
                    }
                    Some(KeyPlace::AltLeft) => LEFT_ALT,
                    Some(KeyPlace::AltRight) => RIGHT_ALT,
                    Some(KeyPlace::Space) => SPACE,
                    Some(KeyPlace::F10) => F10,
                    _ => 0,
                };
                self.key(key, down);
                if self.held == 0 {
                    return Some((window?, self.asks.take()?));
                }
            }
            // A pull with Alt held asks no menu.
            PlatformEvent::MouseButton { .. }
            | PlatformEvent::Wheel { .. }
            | PlatformEvent::Touch { .. } => self.asks = None,
            _ => {}
        }
        None
    }

    /// The key `key` went down or came up; 0 for one that asks no menu.
    fn key(&mut self, key: u8, down: bool) {
        let before = self.held;
        if !down {
            self.held &= !key;
            if key == 0 {
                self.asks = None;
            }
            return;
        }
        self.held |= key;
        let alone = before == 0 && self.modifiers.without(KeyModifiers::ALT) == KeyModifiers::NONE;
        self.asks = match (key, self.asks) {
            (LEFT_ALT | RIGHT_ALT | F10, _) if alone => Some(KeysMenu::Application),
            (SPACE, Some(KeysMenu::Application)) if before & (LEFT_ALT | RIGHT_ALT) != 0 => {
                Some(KeysMenu::Window)
            }
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use t3dd_platform::NativeWindowId;

    use super::*;
    use crate::menu::tests::window;

    /// The menu the keys `pressed` ask, by the events of Windows: a key, and whether it goes down.
    fn asked(modifiers: KeyModifiers, pressed: &[(KeyPlace, bool)]) -> Option<KeysMenu> {
        asked_with(modifiers, pressed, None)
    }

    /// The same, `between` heard before the last key.
    fn asked_with(
        modifiers: KeyModifiers,
        pressed: &[(KeyPlace, bool)],
        between: Option<PlatformEvent<'_>>,
    ) -> Option<KeysMenu> {
        let native = NativeWindowId(1);
        let mut keys = MenuKeys::default();
        let held = PlatformEvent::Modifiers {
            window: native,
            held: modifiers,
        };
        assert_eq!(keys.hear(Some(window()), &held), None);
        let mut came = None;
        for (at, (key, down)) in pressed.iter().enumerate() {
            assert_eq!(came, None, "before the last key is up");
            if at + 1 == pressed.len()
                && let Some(between) = &between
            {
                assert_eq!(keys.hear(Some(window()), between), None);
            }
            came = keys.hear(
                Some(window()),
                &PlatformEvent::Key {
                    window: native,
                    code: Some(key.usage()),
                    logical: LogicalKey::Unknown,
                    down: *down,
                    repeat: false,
                    synthetic: false,
                },
            );
        }
        came.map(|(of, asks)| {
            assert_eq!(of, window());
            asks
        })
    }

    /// Faults posed: the other keys not looked at, the buttons of the mouse, the keys held before: red.
    #[test]
    fn the_keys_of_windows_alone_open_the_menu_once_up() {
        use KeyPlace::{AltLeft, AltRight, F10, KeyW, Space};
        let none = KeyModifiers::NONE;
        let application = Some(KeysMenu::Application);
        for key in [AltLeft, AltRight, F10] {
            assert_eq!(asked(none, &[(key, true), (key, false)]), application);
        }
        let first_up = [Space, AltLeft].map(|key| (key, false));
        for up in [first_up, [first_up[1], first_up[0]]] {
            let keys = [(AltLeft, true), (Space, true), up[0], up[1]];
            assert_eq!(asked(none, &keys), Some(KeysMenu::Window), "{up:?}");
        }
        let with_another = [
            (AltLeft, true),
            (KeyW, true),
            (KeyW, false),
            (AltLeft, false),
        ];
        assert_eq!(asked(none, &with_another), None);
        let alt = [(AltLeft, true), (AltLeft, false)];
        for held in [KeyModifiers::SHIFT, KeyModifiers::CONTROL] {
            assert_eq!(asked(held, &alt), None, "{held:?}");
            assert_eq!(asked(held, &[(F10, true), (F10, false)]), None, "{held:?}");
        }
        assert_eq!(asked(none, &[(Space, true), (Space, false)]), None);
        let native = NativeWindowId(1);
        let pull = PlatformEvent::MouseButton {
            window: native,
            button: 0,
            down: true,
        };
        assert_eq!(asked_with(none, &alt, Some(pull)), None, "a pull");
        let gone = PlatformEvent::Focus {
            window: native,
            focused: false,
            minimized: None,
        };
        assert_eq!(asked_with(none, &alt, Some(gone)), None, "another program");
    }
}
