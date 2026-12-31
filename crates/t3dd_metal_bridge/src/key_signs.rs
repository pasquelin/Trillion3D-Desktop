//! The signs the keys of the keyboard type under the layout chosen, as AppKit says them
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-gestes-commandes-et-menus.md`,
//! « Profils de navigation »).
//!
//! winit says what a key types as it is pressed; a menu writes it before. A key made here, never sent
//! to a window, answers what it types under the layout of now. Safe methods of `objc2-app-kit`, on the
//! main thread; no `unsafe` is here.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSTextInputContext};
use objc2_foundation::{NSPoint, NSString};

/// The layout of the keyboard last seen.
#[derive(Debug, Default)]
pub struct KeyLayout {
    /// Its name, as AppKit gives it to the view that has the keyboard.
    name: Option<Retained<NSString>>,
    /// Whether [`Self::changed`] was asked once.
    asked: bool,
}

impl KeyLayout {
    /// Whether the signs of the keys are to be read: the first time, then as the person chooses another
    /// layout. While no window of the application has the keyboard, AppKit names none, and nothing
    /// changed. Allocates nothing.
    pub fn changed(&mut self, main: MainThreadMarker) -> bool {
        let first = !core::mem::replace(&mut self.asked, true);
        let name = NSTextInputContext::currentInputContext(main)
            .and_then(|context| context.selectedKeyboardInputSource());
        if name.is_none() || name == self.name {
            return first;
        }
        self.name = name;
        true
    }
}

/// What the key of the code `code` of macOS types alone, no key held; none for a key that types nothing
/// (a dead one). It allocates: read as the layout changes, never at an image.
pub fn sign_of_key(code: u16, _main: MainThreadMarker) -> Option<String> {
    let none = NSString::new();
    let key = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        &none,
        &none,
        false,
        code,
    )?;
    let typed = key.charactersByApplyingModifiers(NSEventModifierFlags::empty())?;
    (!typed.is_empty()).then(|| typed.to_string())
}
