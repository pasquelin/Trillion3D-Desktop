//! The keys that open the menu of the application, as in every program of Windows: Alt alone, F10.
//! Alt+Space is left to Windows, which opens the menu of the window by itself.
//!
//! The menu opens once they are all up: open, it takes the keyboard, and the game would never hear
//! their release.

use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey, NamedKey, PlatformEvent, WindowId};

/// Fixed (structure): the keys followed, a bit each in [`MenuKeys::held`].
const LEFT_ALT: u8 = 1;
const RIGHT_ALT: u8 = 1 << 1;
const F10: u8 = 1 << 2;

/// The keys of the menu held now, and whether they ask it once up.
#[derive(Default)]
pub(super) struct MenuKeys {
    held: u8,
    modifiers: KeyModifiers,
    asks: bool,
    /// The window whose menu Windows opens by itself, at Alt+Space.
    by_windows: Option<WindowId>,
}

impl MenuKeys {
    /// Hears `event` of `window`: that window when the menu opens now, the last key that asked it being
    /// up. Allocates nothing.
    pub(super) fn hear(
        &mut self,
        window: Option<WindowId>,
        event: &PlatformEvent<'_>,
    ) -> Option<WindowId> {
        match *event {
            PlatformEvent::Modifiers { held, .. } => self.modifiers = held,
            PlatformEvent::Key { repeat: true, .. } => {}
            // The modifiers held are said just before the focus, and not again while they stay the same.
            PlatformEvent::Focus { .. }
            | PlatformEvent::Key {
                synthetic: true, ..
            } => {
                *self = Self {
                    modifiers: self.modifiers,
                    ..Self::default()
                }
            }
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
                    Some(KeyPlace::F10) => F10,
                    _ => 0,
                };
                let space = code == Some(KeyPlace::Space.usage());
                if space && down && self.modifiers.holds(KeyModifiers::ALT) {
                    self.by_windows = window;
                }
                self.key(key, down);
                if self.held == 0 && core::mem::take(&mut self.asks) {
                    return window;
                }
            }
            // A pull with Alt held asks no menu, nor does Alt+F4: the press of F4 is never told, the
            // closing alone is.
            PlatformEvent::MouseButton { .. }
            | PlatformEvent::CloseRequested { .. }
            | PlatformEvent::Wheel { .. }
            | PlatformEvent::Touch { .. } => self.asks = false,
            _ => {}
        }
        None
    }

    /// The window whose menu Windows opens by itself, once.
    pub(super) fn opened_by_windows(&mut self) -> Option<WindowId> {
        self.by_windows.take()
    }

    /// A menu opens and takes the releases, or the header took a press no event tells: the keys held ask
    /// nothing any more.
    pub(super) fn forget(&mut self) {
        self.held = 0;
        self.asks = false;
    }

    /// The key `key` went down or came up; 0 for one that asks no menu.
    fn key(&mut self, key: u8, down: bool) {
        let others = self.held & !key;
        if !down {
            self.held = others;
            if key == 0 {
                self.asks = false;
            }
            return;
        }
        self.held |= key;
        let alone = others == 0 && self.modifiers.without(KeyModifiers::ALT) == KeyModifiers::NONE;
        self.asks = key != 0 && alone;
    }
}

#[cfg(test)]
mod tests {
    use t3dd_platform::NativeWindowId;

    use super::*;
    use crate::menu::tests::window;

    /// Whether the keys `pressed` ask the menu, by the events of Windows: a key, and whether it goes down.
    fn asked(modifiers: KeyModifiers, pressed: &[(KeyPlace, bool)]) -> bool {
        asked_with(modifiers, pressed, None)
    }

    /// The same, `between` heard before the last key.
    fn asked_with(
        modifiers: KeyModifiers,
        pressed: &[(KeyPlace, bool)],
        between: Option<PlatformEvent<'_>>,
    ) -> bool {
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
        came.inspect(|of| assert_eq!(*of, window())).is_some()
    }

    /// Faults posed: the other keys not looked at, the buttons of the mouse, the keys held before: red.
    #[test]
    fn the_keys_of_windows_alone_open_the_menu_once_up() {
        use KeyPlace::{AltLeft, AltRight, F10, KeyW, Space};
        let none = KeyModifiers::NONE;
        for key in [AltLeft, AltRight, F10] {
            assert!(asked(none, &[(key, true), (key, false)]), "{key:?}");
        }
        for with_alt in [KeyW, Space] {
            let keys = [
                (AltLeft, true),
                (with_alt, true),
                (with_alt, false),
                (AltLeft, false),
            ];
            assert!(!asked(none, &keys), "{with_alt:?}");
        }
        let alt = [(AltLeft, true), (AltLeft, false)];
        let lost = [&[(AltLeft, true), (Space, true)], &alt[..]].concat();
        assert!(
            asked(none, &lost),
            "the releases taken by a menu of Windows"
        );
        for held in [KeyModifiers::SHIFT, KeyModifiers::CONTROL] {
            assert!(!asked(held, &alt), "{held:?}");
            assert!(!asked(held, &[(F10, true), (F10, false)]), "{held:?}");
        }
        assert!(!asked(none, &[(Space, true), (Space, false)]));
        let native = NativeWindowId(1);
        let pull = PlatformEvent::MouseButton {
            window: native,
            button: 0,
            down: true,
        };
        assert!(!asked_with(none, &alt, Some(pull)), "a pull");
        let gone = PlatformEvent::Focus {
            window: native,
            focused: false,
            minimized: None,
        };
        assert!(!asked_with(none, &alt, Some(gone)), "another program");
        let closing = PlatformEvent::CloseRequested { window: native };
        assert!(!asked_with(none, &alt, Some(closing)), "Alt+F4");
    }

    /// A window comes in front with Shift held, which nothing says again. Fault seen failing: the
    /// modifiers forgotten with the keys.
    #[test]
    fn the_modifiers_held_as_the_window_comes_in_front_count() {
        let native = NativeWindowId(1);
        let mut keys = MenuKeys::default();
        let mut hear = |event: PlatformEvent<'_>| keys.hear(Some(window()), &event);
        let held = |held| PlatformEvent::Modifiers {
            window: native,
            held,
        };
        let f10 = |down| PlatformEvent::Key {
            window: native,
            code: Some(KeyPlace::F10.usage()),
            logical: LogicalKey::Unknown,
            down,
            repeat: false,
            synthetic: false,
        };
        assert_eq!(hear(held(KeyModifiers::SHIFT)), None);
        let front = PlatformEvent::Focus {
            window: native,
            focused: true,
            minimized: None,
        };
        assert_eq!(hear(front), None);
        assert_eq!([hear(f10(true)), hear(f10(false))], [None; 2]);
        assert_eq!(hear(held(KeyModifiers::NONE)), None);
        assert_eq!([hear(f10(true)), hear(f10(false))], [None, Some(window())]);
    }
}
