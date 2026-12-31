//! The keys as an interface reads them
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/020-presentation-suite-les-manettes-gilrs-est-le-chem.md`
//! §3.9.1): the place of a key on the keyboard ([`KeyPlace`]), what it means under the layout of the
//! keyboard ([`LogicalKey`]), and the keys held that change it ([`KeyModifiers`]).
//!
//! **Which one to read.** A game binds the place: W, A, S and D stay under the same fingers on every
//! layout. A shortcut written by its sign (`?`, `+`) reads the logical key. A text field reads neither:
//! it reads the text (`PlatformEvent::Text`), which alone holds what a dead key or a method of input
//! composed.

/// What a key means under the layout of the keyboard, borrowed for the length of the call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogicalKey<'a> {
    /// A key of a name, the same on every layout.
    Named(NamedKey),
    /// The sign it types, with Shift and the third level of the layout applied: a text, for some
    /// layouts give more than one character to a key.
    Sign(&'a str),
    /// A dead key: it types nothing alone, and changes the sign of the next key; its accent when the
    /// system gives it.
    Dead(Option<char>),
    /// A key the system does not say, or whose name no interface reads: its place alone names it.
    Unknown,
}

/// A key of a name, the same on every layout: those an interface reads.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NamedKey {
    /// The return, that of the keypad too.
    Enter,
    /// `Escape`.
    Escape,
    /// `Tab`.
    Tab,
    /// `Backspace`.
    Backspace,
    /// `Delete`.
    Delete,
    /// `Insert`.
    Insert,
    /// `Space`.
    Space,
    /// `ArrowLeft`.
    ArrowLeft,
    /// `ArrowRight`.
    ArrowRight,
    /// `ArrowUp`.
    ArrowUp,
    /// `ArrowDown`.
    ArrowDown,
    /// `Home`.
    Home,
    /// `End`.
    End,
    /// `PageUp`.
    PageUp,
    /// `PageDown`.
    PageDown,
    /// `ContextMenu`.
    ContextMenu,
    /// `Shift`.
    Shift,
    /// `Control`.
    Control,
    /// Option under macOS.
    Alt,
    /// The right key that gives the third sign of a key.
    AltGraph,
    /// Command under macOS, the key of Windows, the Super key of X11 and Wayland.
    Super,
    /// `CapsLock`.
    CapsLock,
    /// `F1`.
    F1,
    /// `F2`.
    F2,
    /// `F3`.
    F3,
    /// `F4`.
    F4,
    /// `F5`.
    F5,
    /// `F6`.
    F6,
    /// `F7`.
    F7,
    /// `F8`.
    F8,
    /// `F9`.
    F9,
    /// `F10`.
    F10,
    /// `F11`.
    F11,
    /// `F12`.
    F12,
    /// `F13`.
    F13,
    /// `F14`.
    F14,
    /// `F15`.
    F15,
    /// `F16`.
    F16,
    /// `F17`.
    F17,
    /// `F18`.
    F18,
    /// `F19`.
    F19,
    /// `F20`.
    F20,
    /// `F21`.
    F21,
    /// `F22`.
    F22,
    /// `F23`.
    F23,
    /// `F24`.
    F24,
}

/// The keys held that change the meaning of another, one bit each: either side of the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct KeyModifiers(u8);

impl KeyModifiers {
    /// None held.
    pub const NONE: Self = Self(0);
    /// Fixed (format): Shift.
    pub const SHIFT: Self = Self(1);
    /// Fixed (format): Control.
    pub const CONTROL: Self = Self(1 << 1);
    /// Fixed (format): Alt, or Option under macOS.
    pub const ALT: Self = Self(1 << 2);
    /// Fixed (format): Command under macOS, the key of Windows, the Super key elsewhere.
    pub const SUPER: Self = Self(1 << 3);

    /// These, and `other` when `on`.
    #[must_use]
    pub const fn with(self, other: Self, on: bool) -> Self {
        if on { Self(self.0 | other.0) } else { self }
    }

    /// These without `other`.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Whether every one of `other` is held.
    pub const fn holds(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// Fixed (format): the place of a key on the keyboard, whatever the layout writes on it, numbered by
/// its usage on the page of the keyboard of HID (0x07), the code of its records. Each is named as the
/// web names it (`KeyboardEvent.code`): `KeyQ` is the key right of the tabulation, which types « a »
/// on a French keyboard. One key per usage: the star of the keypad of some keyboards is its
/// multiplication, which the table names.
#[expect(
    missing_docs,
    reason = "each place is named by the standard of the web, which its name repeats: a line of documentation would say the name again"
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u16)]
pub enum KeyPlace {
    KeyA = 0x04,
    KeyB = 0x05,
    KeyC = 0x06,
    KeyD = 0x07,
    KeyE = 0x08,
    KeyF = 0x09,
    KeyG = 0x0A,
    KeyH = 0x0B,
    KeyI = 0x0C,
    KeyJ = 0x0D,
    KeyK = 0x0E,
    KeyL = 0x0F,
    KeyM = 0x10,
    KeyN = 0x11,
    KeyO = 0x12,
    KeyP = 0x13,
    KeyQ = 0x14,
    KeyR = 0x15,
    KeyS = 0x16,
    KeyT = 0x17,
    KeyU = 0x18,
    KeyV = 0x19,
    KeyW = 0x1A,
    KeyX = 0x1B,
    KeyY = 0x1C,
    KeyZ = 0x1D,
    Digit1 = 0x1E,
    Digit2 = 0x1F,
    Digit3 = 0x20,
    Digit4 = 0x21,
    Digit5 = 0x22,
    Digit6 = 0x23,
    Digit7 = 0x24,
    Digit8 = 0x25,
    Digit9 = 0x26,
    Digit0 = 0x27,
    Enter = 0x28,
    Escape = 0x29,
    Backspace = 0x2A,
    Tab = 0x2B,
    Space = 0x2C,
    Minus = 0x2D,
    Equal = 0x2E,
    BracketLeft = 0x2F,
    BracketRight = 0x30,
    Backslash = 0x31,
    Semicolon = 0x33,
    Quote = 0x34,
    Backquote = 0x35,
    Comma = 0x36,
    Period = 0x37,
    Slash = 0x38,
    CapsLock = 0x39,
    F1 = 0x3A,
    F2 = 0x3B,
    F3 = 0x3C,
    F4 = 0x3D,
    F5 = 0x3E,
    F6 = 0x3F,
    F7 = 0x40,
    F8 = 0x41,
    F9 = 0x42,
    F10 = 0x43,
    F11 = 0x44,
    F12 = 0x45,
    PrintScreen = 0x46,
    ScrollLock = 0x47,
    Pause = 0x48,
    Insert = 0x49,
    Home = 0x4A,
    PageUp = 0x4B,
    Delete = 0x4C,
    End = 0x4D,
    PageDown = 0x4E,
    ArrowRight = 0x4F,
    ArrowLeft = 0x50,
    ArrowDown = 0x51,
    ArrowUp = 0x52,
    NumLock = 0x53,
    NumpadDivide = 0x54,
    NumpadMultiply = 0x55,
    NumpadSubtract = 0x56,
    NumpadAdd = 0x57,
    NumpadEnter = 0x58,
    Numpad1 = 0x59,
    Numpad2 = 0x5A,
    Numpad3 = 0x5B,
    Numpad4 = 0x5C,
    Numpad5 = 0x5D,
    Numpad6 = 0x5E,
    Numpad7 = 0x5F,
    Numpad8 = 0x60,
    Numpad9 = 0x61,
    Numpad0 = 0x62,
    NumpadDecimal = 0x63,
    IntlBackslash = 0x64,
    ContextMenu = 0x65,
    Power = 0x66,
    NumpadEqual = 0x67,
    F13 = 0x68,
    F14 = 0x69,
    F15 = 0x6A,
    F16 = 0x6B,
    F17 = 0x6C,
    F18 = 0x6D,
    F19 = 0x6E,
    F20 = 0x6F,
    F21 = 0x70,
    F22 = 0x71,
    F23 = 0x72,
    F24 = 0x73,
    Help = 0x75,
    Select = 0x77,
    Again = 0x79,
    Undo = 0x7A,
    Cut = 0x7B,
    Copy = 0x7C,
    Paste = 0x7D,
    Find = 0x7E,
    AudioVolumeMute = 0x7F,
    AudioVolumeUp = 0x80,
    AudioVolumeDown = 0x81,
    NumpadComma = 0x85,
    IntlRo = 0x87,
    KanaMode = 0x88,
    IntlYen = 0x89,
    Convert = 0x8A,
    NonConvert = 0x8B,
    Lang1 = 0x90,
    Lang2 = 0x91,
    Lang3 = 0x92,
    Lang4 = 0x93,
    Lang5 = 0x94,
    NumpadParenLeft = 0xB6,
    NumpadParenRight = 0xB7,
    NumpadBackspace = 0xBB,
    NumpadHash = 0xCC,
    NumpadMemoryStore = 0xD0,
    NumpadMemoryRecall = 0xD1,
    NumpadMemoryClear = 0xD2,
    NumpadMemoryAdd = 0xD3,
    NumpadMemorySubtract = 0xD4,
    NumpadClear = 0xD8,
    NumpadClearEntry = 0xD9,
    ControlLeft = 0xE0,
    ShiftLeft = 0xE1,
    AltLeft = 0xE2,
    SuperLeft = 0xE3,
    ControlRight = 0xE4,
    ShiftRight = 0xE5,
    AltRight = 0xE6,
    SuperRight = 0xE7,
}

/// Gives the names of the keys of a name to the macro `$then`: their one list.
#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
macro_rules! with_named_keys {
    ($then:ident) => {
        $then! {
            Enter,
            Escape,
            Tab,
            Backspace,
            Delete,
            Insert,
            Space,
            ArrowLeft,
            ArrowRight,
            ArrowUp,
            ArrowDown,
            Home,
            End,
            PageUp,
            PageDown,
            ContextMenu,
            Shift,
            Control,
            Alt,
            AltGraph,
            Super,
            CapsLock,
            F1,
            F2,
            F3,
            F4,
            F5,
            F6,
            F7,
            F8,
            F9,
            F10,
            F11,
            F12,
            F13,
            F14,
            F15,
            F16,
            F17,
            F18,
            F19,
            F20,
            F21,
            F22,
            F23,
            F24,
        }
    };
}

/// Gives the names of the places to the macro `$then`: their one list, held equal to [`KeyPlace`] by
/// the match without a remainder of [`KeyPlace::name`].
macro_rules! with_key_places {
    ($then:ident) => {
        $then! {
            KeyA,
            KeyB,
            KeyC,
            KeyD,
            KeyE,
            KeyF,
            KeyG,
            KeyH,
            KeyI,
            KeyJ,
            KeyK,
            KeyL,
            KeyM,
            KeyN,
            KeyO,
            KeyP,
            KeyQ,
            KeyR,
            KeyS,
            KeyT,
            KeyU,
            KeyV,
            KeyW,
            KeyX,
            KeyY,
            KeyZ,
            Digit1,
            Digit2,
            Digit3,
            Digit4,
            Digit5,
            Digit6,
            Digit7,
            Digit8,
            Digit9,
            Digit0,
            Enter,
            Escape,
            Backspace,
            Tab,
            Space,
            Minus,
            Equal,
            BracketLeft,
            BracketRight,
            Backslash,
            Semicolon,
            Quote,
            Backquote,
            Comma,
            Period,
            Slash,
            CapsLock,
            F1,
            F2,
            F3,
            F4,
            F5,
            F6,
            F7,
            F8,
            F9,
            F10,
            F11,
            F12,
            PrintScreen,
            ScrollLock,
            Pause,
            Insert,
            Home,
            PageUp,
            Delete,
            End,
            PageDown,
            ArrowRight,
            ArrowLeft,
            ArrowDown,
            ArrowUp,
            NumLock,
            NumpadDivide,
            NumpadMultiply,
            NumpadSubtract,
            NumpadAdd,
            NumpadEnter,
            Numpad1,
            Numpad2,
            Numpad3,
            Numpad4,
            Numpad5,
            Numpad6,
            Numpad7,
            Numpad8,
            Numpad9,
            Numpad0,
            NumpadDecimal,
            IntlBackslash,
            ContextMenu,
            Power,
            NumpadEqual,
            F13,
            F14,
            F15,
            F16,
            F17,
            F18,
            F19,
            F20,
            F21,
            F22,
            F23,
            F24,
            Help,
            Select,
            Again,
            Undo,
            Cut,
            Copy,
            Paste,
            Find,
            AudioVolumeMute,
            AudioVolumeUp,
            AudioVolumeDown,
            NumpadComma,
            IntlRo,
            KanaMode,
            IntlYen,
            Convert,
            NonConvert,
            Lang1,
            Lang2,
            Lang3,
            Lang4,
            Lang5,
            NumpadParenLeft,
            NumpadParenRight,
            NumpadBackspace,
            NumpadHash,
            NumpadMemoryStore,
            NumpadMemoryRecall,
            NumpadMemoryClear,
            NumpadMemoryAdd,
            NumpadMemorySubtract,
            NumpadClear,
            NumpadClearEntry,
            ControlLeft,
            ShiftLeft,
            AltLeft,
            SuperLeft,
            ControlRight,
            ShiftRight,
            AltRight,
            SuperRight,
        }
    };
}

#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
pub(crate) use {with_key_places, with_named_keys};

/// Writes what is read of a place from the one list of their names.
macro_rules! places {
    ($($place:ident,)*) => {
        impl KeyPlace {
            /// Every place.
            pub const ALL: &[Self] = &[$(Self::$place,)*];

            /// Fixed (format): its name, as the web writes it.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$place => stringify!($place),)*
                }
            }
        }
    };
}

with_key_places!(places);

impl KeyPlace {
    /// Its usage on the page of the keyboard of HID: the code of `PlatformEvent::Key`.
    pub const fn usage(self) -> u16 {
        self as u16
    }

    /// The place of the usage `usage`; none for a usage of the page without a name here. One walk of
    /// the table: at a key, never at an image.
    pub fn of_usage(usage: u16) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|place| place.usage() == usage)
    }
}

/// The first place [`KeySigns`] holds, and how many: the letters, the digits and the signs around
/// them, whose sign follows the layout.
const FIRST_SIGN: u16 = KeyPlace::KeyA as u16;
const SIGN_PLACES: usize = (KeyPlace::Slash as u16 - FIRST_SIGN) as usize + 1;

/// The sign each key types alone under the layout of the keyboard, by its place: what an interface
/// writes for a key it reads by its place (`Z` for the key [`KeyPlace::KeyW`] of a French keyboard).
/// What the system did not say yet is unknown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeySigns([Option<char>; SIGN_PLACES]);

impl KeySigns {
    /// Nothing known.
    pub const UNKNOWN: Self = Self([None; SIGN_PLACES]);

    fn at(place: KeyPlace) -> Option<usize> {
        let at = usize::from(place.usage().checked_sub(FIRST_SIGN)?);
        (at < SIGN_PLACES).then_some(at)
    }

    /// Whether the sign of the key at `place` follows the layout.
    pub(crate) fn holds(place: KeyPlace) -> bool {
        Self::at(place).is_some()
    }

    /// The sign of the key at `place`, if it is known.
    pub fn sign_of(&self, place: KeyPlace) -> Option<char> {
        self.0[Self::at(place)?]
    }

    /// Whether the keys type the letters of another alphabet than the Latin one: such a keyboard carries
    /// the Latin letters too, at the places of the reference layout.
    pub fn of_another_alphabet(&self) -> bool {
        (self.0.iter().flatten()).any(|sign| sign.is_alphabetic() && !Self::is_latin_letter(*sign))
    }

    /// Whether `sign` is a letter of the Latin alphabet, accented or not.
    pub fn is_latin_letter(sign: char) -> bool {
        /// Fixed (format): the end of the blocks of the Latin letters of Unicode, its second extension
        /// comprised.
        const LATIN_END: char = '\u{250}';
        sign.is_alphabetic() && sign < LATIN_END
    }

    /// The key at `place` types `typed`: whether that is news. One known to type another sign says that
    /// the layout changed: what the other keys typed is unknown again. A key that types nothing, more than one
    /// sign, a space or a control character (Enter, Tab), or that no layout changes, says nothing.
    pub fn learn(&mut self, place: KeyPlace, typed: &str) -> bool {
        let mut signs = typed.chars();
        let (Some(at), Some(sign), None) = (Self::at(place), signs.next(), signs.next()) else {
            return false;
        };
        if sign.is_control() || sign.is_whitespace() || self.0[at] == Some(sign) {
            return false;
        }
        if self.0[at].is_some() {
            *self = Self::UNKNOWN;
        }
        self.0[at] = Some(sign);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{KeyModifiers, KeyPlace, KeySigns};

    /// A French keyboard is learned key by key; what types no sign of its own says nothing.
    #[test]
    fn the_signs_of_a_layout_are_learned_by_the_places_of_the_keys() {
        let mut signs = KeySigns::UNKNOWN;
        assert_eq!(signs.sign_of(KeyPlace::KeyQ), None);
        assert!(signs.learn(KeyPlace::KeyQ, "a") && signs.learn(KeyPlace::Slash, "="));
        assert!(!signs.learn(KeyPlace::KeyQ, "a"), "known already");
        assert_eq!(signs.sign_of(KeyPlace::KeyQ), Some('a'));
        for (place, typed) in [
            (KeyPlace::KeyQ, ""),
            (KeyPlace::KeyQ, "ab"),
            (KeyPlace::Enter, "\r"),
            (KeyPlace::Space, " "),
            (KeyPlace::Numpad1, "1"),
        ] {
            assert!(!signs.learn(place, typed), "{place:?} {typed:?}");
        }
        assert_eq!(signs.sign_of(KeyPlace::Numpad1), None);
        assert_eq!(signs.sign_of(KeyPlace::Slash), Some('='));
        // Another layout: nothing of the one before stays.
        assert!(signs.learn(KeyPlace::KeyQ, "q"));
        assert_eq!(signs.sign_of(KeyPlace::KeyQ), Some('q'));
        assert_eq!(signs.sign_of(KeyPlace::Slash), None);
    }

    /// One letter says the alphabet; a sign of punctuation or an accented letter does not.
    #[test]
    fn a_keyboard_of_another_alphabet_is_known_by_a_letter() {
        for (typed, other) in [
            ("q", false),
            (";", false),
            ("é", false),
            ("ц", true),
            ("ש", true),
        ] {
            let mut signs = KeySigns::UNKNOWN;
            assert!(signs.learn(KeyPlace::KeyQ, typed));
            assert_eq!(signs.of_another_alphabet(), other, "{typed}");
        }
    }

    #[test]
    fn every_place_is_read_back_from_its_usage_and_keeps_its_name() {
        for place in KeyPlace::ALL {
            assert_eq!(KeyPlace::of_usage(place.usage()), Some(*place));
            assert_eq!(place.name(), format!("{place:?}"));
        }
        // The usage 0 of the page says that no key is there.
        assert_eq!(KeyPlace::of_usage(0), None);
    }

    #[test]
    fn the_keys_held_are_read_together_or_one_by_one() {
        let both = KeyModifiers::NONE
            .with(KeyModifiers::SHIFT, true)
            .with(KeyModifiers::SUPER, true)
            .with(KeyModifiers::ALT, false);
        assert!(both.holds(KeyModifiers::SHIFT) && both.holds(KeyModifiers::SUPER));
        assert!(!both.holds(KeyModifiers::ALT) && !both.holds(KeyModifiers::CONTROL));
        assert!(both.holds(KeyModifiers::NONE));
        let left = both.without(KeyModifiers::SHIFT);
        assert_eq!(left, KeyModifiers::SUPER);
        assert!(!left.holds(both), "one of the two is missing");
    }
}
