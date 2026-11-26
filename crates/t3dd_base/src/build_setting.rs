//! The one reading of a numeric build setting (docs/design/reglages.md §3.13, amendment 19
//! points 10 and 34): a whole number given by a variable of the build, read at compile time
//! by `option_env!`, its default when the variable is not set. A text that is not a whole
//! number, a value outside the bounds, or a default outside its own bounds stops the
//! compilation, the key, the variable and the bounds in the message; nothing is ever brought
//! back within the bounds. The same refusal is given at run time by `BuildSetting::check`,
//! for the tests. Only `core` is used, and nothing allocates: a crate of derivation reads its
//! build settings with it too.

use crate::label::NAME_MAX_BYTES;
use crate::text::{DECIMAL_64_BYTES, DECIMAL_BASE, write_unsigned_decimal};

/// Fixed (format): what the variable of a build setting starts with, before its key in
/// capitals, each dot an underscore: the form of the variables of the build that the
/// configuration of a project writes (docs/design/reglages.md §3.13).
pub const BUILD_VARIABLE_PREFIX: &str = "T3DD_";

/// Fixed (format): the text of a refusal before the key.
const REFUSAL_OPENING: &str = "the build setting `";

/// Fixed (format): the text of a refusal between the key and the variable.
const REFUSAL_VARIABLE: &str = "` (`";

/// Fixed (format): the text of a refusal between the variable and the least value.
const REFUSAL_RANGE: &str = "`) takes a whole number from ";

/// Fixed (format): the text of a refusal between the two bounds.
const REFUSAL_RANGE_END: &str = " to ";

/// Fixed (format): the end of the refusal of a text that is not a whole number.
const REFUSAL_NOT_WHOLE: &str = ": the build gives a text that is not one";

/// Fixed (format): the text of the refusal of a value outside the bounds, before the value.
const REFUSAL_OUTSIDE: &str = ": the build gives ";

/// Fixed (format): the text of the refusal of a default outside its bounds, before it.
const REFUSAL_DEFAULT_OPENING: &str = ": its default, ";

/// Fixed (format): the end of the refusal of a default outside its bounds.
const REFUSAL_DEFAULT_CLOSING: &str = ", is outside them";

/// The longer of two lengths.
const fn longer(first: usize, second: usize) -> usize {
    if first > second { first } else { second }
}

/// Fixed (format): the most bytes of a refusal: a key of the longest name of the engine, its
/// variable, two bounds and the longest of the three ends, each number at its widest.
const BUILD_SETTING_REFUSAL_BYTES: usize = REFUSAL_OPENING.len()
    + NAME_MAX_BYTES
    + REFUSAL_VARIABLE.len()
    + BUILD_VARIABLE_PREFIX.len()
    + NAME_MAX_BYTES
    + REFUSAL_RANGE.len()
    + DECIMAL_64_BYTES
    + REFUSAL_RANGE_END.len()
    + DECIMAL_64_BYTES
    + longer(
        REFUSAL_NOT_WHOLE.len(),
        longer(
            REFUSAL_OUTSIDE.len() + DECIMAL_64_BYTES,
            REFUSAL_DEFAULT_OPENING.len() + DECIMAL_64_BYTES + REFUSAL_DEFAULT_CLOSING.len(),
        ),
    );

/// A numeric build setting: its key, the name of its variable of the build and what the
/// variable gave, its default and its bounds, each the public constant that the declaration
/// of the setting names (docs/design/reglages.md, amendment 19 point 34). Made in a constant
/// by `build_setting!`, which reads the variable once and checks its name against the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuildSetting {
    key: &'static str,
    variable: &'static str,
    given: Option<&'static str>,
    default: u64,
    least: u64,
    most: u64,
}

/// Why a build setting refuses what it is given; `BuildSetting::refusal` says it in words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuildSettingFault {
    /// The text is not a whole number.
    NotWhole,
    /// The value is outside the bounds.
    Outside(u64),
    /// The default is outside its own bounds.
    DefaultOutside,
}

impl BuildSetting {
    /// The setting `key`, read from the variable `variable`, which gave `given`: prefer
    /// `build_setting!`, which takes `given` from `option_env!` of that same variable and
    /// checks the name of the variable at compile time.
    pub const fn declare(
        key: &'static str,
        variable: &'static str,
        given: Option<&'static str>,
        default: u64,
        (least, most): (u64, u64),
    ) -> Self {
        Self {
            key,
            variable,
            given,
            default,
            least,
            most,
        }
    }

    /// The key, `domain.name`.
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// The name of the variable of the build.
    pub const fn variable(&self) -> &'static str {
        self.variable
    }

    /// The value this build was compiled with: what its variable gave, or its default when
    /// the variable was not set. In a constant, a refusal of `check` stops the compilation,
    /// its message the refusal's.
    ///
    /// # Panics
    ///
    /// When `check` refuses what the variable gave; in a constant, at compile time.
    pub const fn value(&self) -> u64 {
        match self.check(self.given) {
            Ok(value) => value,
            Err(fault) => {
                let refusal = self.refusal(fault);
                panic!("{}", refusal.as_str())
            }
        }
    }

    /// The value the text `given` gives this setting, a whole number in decimal within the
    /// bounds, or the default when there is no text; why it is refused otherwise, and always
    /// when the default lies outside the bounds.
    pub const fn check(&self, given: Option<&str>) -> Result<u64, BuildSettingFault> {
        if self.default < self.least || self.default > self.most {
            return Err(BuildSettingFault::DefaultOutside);
        }
        let value = match given {
            None => self.default,
            // Widening cast: exact.
            Some(text) => match u64::from_str_radix(text, DECIMAL_BASE as u32) {
                Ok(value) => value,
                Err(_) => return Err(BuildSettingFault::NotWhole),
            },
        };
        if value < self.least || value > self.most {
            return Err(BuildSettingFault::Outside(value));
        }
        Ok(value)
    }

    /// Whether the name of the variable is `T3DD_` then the key in capitals, each dot an
    /// underscore, and the key no longer than a name of the engine.
    pub const fn variable_follows_key(&self) -> bool {
        let variable = self.variable.as_bytes();
        let prefix = BUILD_VARIABLE_PREFIX.as_bytes();
        let key = self.key.as_bytes();
        if key.len() > NAME_MAX_BYTES || variable.len() != prefix.len() + key.len() {
            return false;
        }
        let mut at = 0;
        while at < variable.len() {
            let expected = if at < prefix.len() {
                prefix[at]
            } else {
                match key[at - prefix.len()] {
                    b'.' => b'_',
                    other => other.to_ascii_uppercase(),
                }
            };
            if variable[at] != expected {
                return false;
            }
            at += 1;
        }
        true
    }

    /// The refusal for `fault`, in words: the key, the variable, the bounds, and what is
    /// wrong. Written in place, at compile time as at run time.
    pub const fn refusal(&self, fault: BuildSettingFault) -> BuildSettingRefusal {
        let refusal = BuildSettingRefusal::new()
            .text(REFUSAL_OPENING)
            .text(self.key)
            .text(REFUSAL_VARIABLE)
            .text(self.variable)
            .text(REFUSAL_RANGE)
            .number(self.least)
            .text(REFUSAL_RANGE_END)
            .number(self.most);
        match fault {
            BuildSettingFault::NotWhole => refusal.text(REFUSAL_NOT_WHOLE),
            BuildSettingFault::Outside(value) => refusal.text(REFUSAL_OUTSIDE).number(value),
            BuildSettingFault::DefaultOutside => refusal
                .text(REFUSAL_DEFAULT_OPENING)
                .number(self.default)
                .text(REFUSAL_DEFAULT_CLOSING),
        }
    }
}

/// The refusal of a build setting, written in place, at compile time as at run time: no
/// formatting runs in a constant, and nothing is allocated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuildSettingRefusal {
    bytes: [u8; BUILD_SETTING_REFUSAL_BYTES],
    len: usize,
}

impl BuildSettingRefusal {
    /// A refusal that says nothing yet.
    const fn new() -> Self {
        Self {
            bytes: [0; BUILD_SETTING_REFUSAL_BYTES],
            len: 0,
        }
    }

    /// The refusal with `text` after what it says; cut at its room, which a key longer than
    /// a name of the engine alone could reach.
    const fn text(mut self, text: &str) -> Self {
        let text = text.as_bytes();
        let mut at = 0;
        while at < text.len() && self.len < BUILD_SETTING_REFUSAL_BYTES {
            self.bytes[self.len] = text[at];
            self.len += 1;
            at += 1;
        }
        self
    }

    /// The refusal with `number` after what it says, in decimal; left out when it has no
    /// room.
    const fn number(mut self, number: u64) -> Self {
        let (_, rest) = self.bytes.split_at_mut(self.len);
        if rest.len() >= DECIMAL_64_BYTES {
            self.len += write_unsigned_decimal(number, rest);
        }
        self
    }

    /// What the refusal says.
    pub const fn as_str(&self) -> &str {
        let (said, _) = self.bytes.split_at(self.len);
        match core::str::from_utf8(said) {
            Ok(text) => text,
            // Only whole texts and digits are written, unless a text was cut inside a
            // character: what precedes the cut stays readable.
            Err(error) => match core::str::from_utf8(said.split_at(error.valid_up_to()).0) {
                Ok(text) => text,
                Err(_) => "",
            },
        }
    }
}

/// A numeric build setting, in a constant: `build_setting!("scene.diff.window",
/// "T3DD_SCENE_DIFF_WINDOW", DEFAULT, LEAST, MOST)` reads the variable once, by `option_env!`,
/// which takes only a text written as such, and stops the compilation when the name of the
/// variable is not the one the key gives (`T3DD_`, the key in capitals, each dot an
/// underscore). Its value is `BuildSetting::value`, in a constant of its own.
///
/// ```
/// const WINDOW: t3dd_base::BuildSetting = t3dd_base::build_setting!(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_WINDOW",
///     64,
///     1,
///     4096
/// );
/// const WINDOW_VALUE: u64 = WINDOW.value();
/// assert_eq!(WINDOW_VALUE, 64);
/// ```
///
/// A variable that is not the one of its key does not compile:
///
/// ```compile_fail
/// const WINDOW: t3dd_base::BuildSetting = t3dd_base::build_setting!(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_SIZE",
///     64,
///     1,
///     4096
/// );
/// ```
///
/// Nor does a default outside its own bounds:
///
/// ```compile_fail
/// const WINDOW: t3dd_base::BuildSetting = t3dd_base::build_setting!(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_WINDOW",
///     0,
///     1,
///     4096
/// );
/// ```
#[macro_export]
macro_rules! build_setting {
    ($key:literal, $variable:literal, $default:expr, $least:expr, $most:expr $(,)?) => {{
        const SETTING: $crate::BuildSetting = $crate::BuildSetting::declare(
            $key,
            $variable,
            ::core::option_env!($variable),
            $default,
            ($least, $most),
        );
        const _: () = ::core::assert!(
            SETTING.variable_follows_key(),
            "the variable of a build setting is `T3DD_` and its key in capitals, each dot an underscore"
        );
        const _: () = ::core::assert!(
            SETTING.check(::core::option::Option::None).is_ok(),
            "the default of a build setting lies within its bounds"
        );
        SETTING
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "scene.test.window";
    const VARIABLE: &str = "T3DD_SCENE_TEST_WINDOW";
    const SETTING: BuildSetting = BuildSetting::declare(KEY, VARIABLE, None, 64, (1, 4096));

    /// What the refusal of `setting` for `fault` says.
    fn said(setting: &BuildSetting, fault: BuildSettingFault) -> String {
        setting.refusal(fault).as_str().to_owned()
    }

    /// The value `given` gives `setting`, or what its refusal says.
    fn read(setting: &BuildSetting, given: Option<&str>) -> Result<u64, String> {
        setting.check(given).map_err(|fault| said(setting, fault))
    }

    /// The opening of every refusal of `SETTING`: its key, its variable, its bounds.
    const RANGE: &str = "the build setting `scene.test.window` (`T3DD_SCENE_TEST_WINDOW`) takes a whole number from 1 to 4096";

    #[test]
    fn the_default_without_a_variable() {
        assert_eq!(read(&SETTING, None), Ok(64));
        assert_eq!(SETTING.value(), 64);
        const MADE: BuildSetting =
            crate::build_setting!("base.test.never_set", "T3DD_BASE_TEST_NEVER_SET", 7, 1, 8);
        const MADE_VALUE: u64 = MADE.value();
        assert_eq!(MADE_VALUE, 7);
        assert_eq!(
            (MADE.key(), MADE.variable()),
            ("base.test.never_set", "T3DD_BASE_TEST_NEVER_SET")
        );
    }

    #[test]
    fn a_value_within_the_bounds() {
        assert_eq!(read(&SETTING, Some("8")), Ok(8));
        assert_eq!(read(&SETTING, Some("1")), Ok(1));
        assert_eq!(read(&SETTING, Some("4096")), Ok(4096));
        let given = BuildSetting::declare(KEY, VARIABLE, Some("512"), 64, (1, 4096));
        assert_eq!(given.value(), 512);
    }

    #[test]
    fn a_value_outside_the_bounds_is_refused_with_them() {
        assert_eq!(
            SETTING.check(Some("5000")),
            Err(BuildSettingFault::Outside(5000))
        );
        assert_eq!(
            read(&SETTING, Some("5000")),
            Err(format!("{RANGE}: the build gives 5000"))
        );
        assert_eq!(
            read(&SETTING, Some("0")),
            Err(format!("{RANGE}: the build gives 0"))
        );
        // What a constant would stop the compilation with.
        let refused = std::panic::catch_unwind(|| {
            BuildSetting::declare(KEY, VARIABLE, Some("5000"), 64, (1, 4096)).value()
        });
        let message = refused
            .err()
            .and_then(|payload| payload.downcast_ref::<String>().cloned());
        assert_eq!(message, Some(format!("{RANGE}: the build gives 5000")));
    }

    #[test]
    fn a_text_that_is_not_a_whole_number_is_refused() {
        for text in ["eight", "", "-1", "1.5", "18446744073709551616"] {
            assert_eq!(
                SETTING.check(Some(text)),
                Err(BuildSettingFault::NotWhole),
                "{text}"
            );
            assert_eq!(
                read(&SETTING, Some(text)),
                Err(format!("{RANGE}: the build gives a text that is not one")),
                "{text}"
            );
        }
    }

    #[test]
    fn a_default_outside_its_own_bounds_is_refused() {
        let setting = BuildSetting::declare(KEY, VARIABLE, None, 0, (1, 4096));
        let refused = format!("{RANGE}: its default, 0, is outside them");
        assert_eq!(read(&setting, None), Err(refused.clone()));
        // Whatever the variable gives.
        assert_eq!(read(&setting, Some("8")), Err(refused));
        assert_eq!(
            setting.check(Some("8")),
            Err(BuildSettingFault::DefaultOutside)
        );
    }

    #[test]
    fn the_variable_is_the_name_drawn_from_the_key() {
        assert!(SETTING.variable_follows_key());
        for variable in [
            "T3DD_SCENE_TEST_WINDOW_",
            "T3DD_SCENE.TEST_WINDOW",
            "T3DD_scene_test_window",
            "SCENE_TEST_WINDOW",
            "T3DD_SCENE_TEST_WIDTH",
        ] {
            let setting = BuildSetting::declare(KEY, variable, None, 64, (1, 4096));
            assert!(!setting.variable_follows_key(), "{variable}");
        }
        assert_eq!(TOO_LONG_KEY.len(), NAME_MAX_BYTES + 1);
        let setting = BuildSetting::declare(TOO_LONG_KEY, TOO_LONG_VARIABLE, None, 64, (1, 4096));
        assert!(!setting.variable_follows_key());
    }

    /// A key of the longest name of the engine, and one byte longer, with their variables.
    const LONGEST_KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const LONGEST_VARIABLE: &str =
        "T3DD_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const TOO_LONG_KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const TOO_LONG_VARIABLE: &str =
        "T3DD_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    /// The longest refusal, every number at its widest, is written whole.
    #[test]
    fn the_widest_refusal_fits_its_room() {
        assert_eq!(LONGEST_KEY.len(), NAME_MAX_BYTES);
        let widest = 10_000_000_000_000_000_000;
        let setting = BuildSetting::declare(
            LONGEST_KEY,
            LONGEST_VARIABLE,
            None,
            widest,
            (u64::MAX, u64::MAX),
        );
        assert!(setting.variable_follows_key());
        for (fault, end) in [
            (
                BuildSettingFault::DefaultOutside,
                ": its default, 10000000000000000000, is outside them",
            ),
            (
                BuildSettingFault::Outside(widest),
                ": the build gives 10000000000000000000",
            ),
            (
                BuildSettingFault::NotWhole,
                ": the build gives a text that is not one",
            ),
        ] {
            let text = said(&setting, fault);
            assert!(text.len() <= BUILD_SETTING_REFUSAL_BYTES, "{text}");
            assert!(text.starts_with("the build setting `aaaa"), "{text}");
            assert!(
                text.ends_with(&format!("to 18446744073709551615{end}")),
                "{text}"
            );
        }
    }
}
