//! The one reading of a numeric build setting (docs/design/reglages.md §3.13, amendment 19
//! points 10 and 34): a whole number given by a variable of the build, read at compile time
//! by `option_env!`, its default when the variable is not set. The variable may also give
//! one of two words, [`BUILD_VALUE_LEAST`] and [`BUILD_VALUE_MOST`], which stand for the
//! least and the most value the setting admits, whatever they are: a check of the build
//! compiles every setting of a crate at either bound without knowing them. A key that is not
//! a name of the engine, a variable that is not the one of its key, a default outside its own
//! bounds, a text that is neither a whole number in canonical decimal nor one of the two words,
//! or a value outside the bounds stops the compilation, the key, the variable and the bounds
//! in the message; nothing is ever brought back within the bounds. The text is read once, when the setting is
//! declared, and its value kept. The same refusal is given at run time by
//! `BuildSetting::declare`, for the tests. Only `core` is used, and nothing allocates: a
//! crate of derivation reads its build settings with it too.

use crate::label::{DOTTED_NAME_MIN_SEGMENTS, NAME_MAX_BYTES, is_dotted_name, same_text};
use crate::text::{DECIMAL_64_BYTES, DECIMAL_BASE, decimal_digits, write_unsigned_decimal};

/// Fixed (format): what the variable of a build setting starts with, before its key in
/// capitals, each dot an underscore: the form of the variables of the build that the
/// configuration of a project writes (docs/design/reglages.md §3.13).
pub const BUILD_VARIABLE_PREFIX: &str = "T3DD_";

/// Fixed (format): the word the variable of a build setting gives for the least value the
/// setting admits, resolved when the setting is declared, at compile time.
pub const BUILD_VALUE_LEAST: &str = "least";

/// Fixed (format): the word the variable of a build setting gives for the most value the
/// setting admits, resolved when the setting is declared, at compile time.
pub const BUILD_VALUE_MOST: &str = "most";

/// Fixed (format): the text of a refusal before the key.
const REFUSAL_OPENING: &str = "the build setting `";

/// Fixed (format): the text of a refusal between the key and the variable.
const REFUSAL_VARIABLE: &str = "` (`";

/// Fixed (format): the text of a refusal between the variable and the least value.
const REFUSAL_RANGE: &str = "`) takes a whole number from ";

/// Fixed (format): the text of a refusal between the two bounds.
const REFUSAL_RANGE_END: &str = " to ";

/// Fixed (format): the refusal of a key that is not a name of the engine, before the most
/// bytes. The numbers come first, before the rule of a segment: each keeps the room
/// `number` asks for.
const REFUSAL_KEY: &str = ": its key is not a name of the engine: at most ";

/// Fixed (format): the refusal of a key, between the most bytes and the fewest segments.
const REFUSAL_KEY_SEGMENTS: &str = " bytes, at least ";

/// Fixed (format): the end of the refusal of a key, after the fewest segments: the rule of
/// a segment, as `is_dotted_name` reads it.
const REFUSAL_KEY_END: &str = " segments joined by single dots, each a lowercase letter, then any lowercase letters, digits or `_`";

/// Fixed (format): the refusal of a variable that is not the one of its key, before the
/// prefix of a variable.
const REFUSAL_NAME: &str = ": its variable is not `";

/// Fixed (format): the end of the refusal of a variable, after the prefix.
const REFUSAL_NAME_END: &str = "` and its key in capitals, each dot an underscore";

/// Fixed (format): the text of the refusal of a default outside its bounds, before it.
const REFUSAL_DEFAULT_OPENING: &str = ": its default, ";

/// Fixed (format): the end of the refusal of a default outside its bounds.
const REFUSAL_DEFAULT_CLOSING: &str = ", is outside them";

/// Fixed (format): the refusal of a text that is neither a whole number nor a word of a
/// bound, before the word of the least value.
const REFUSAL_NOT_WHOLE: &str =
    ": the build gives a text that is neither a whole number in canonical decimal nor `";

/// Fixed (format): the refusal of a text that is neither a whole number nor a word of a
/// bound, between the two words.
const REFUSAL_NOT_WHOLE_WORDS: &str = "` nor `";

/// Fixed (format): the end of the refusal of a text that is neither a whole number nor a word
/// of a bound, after the word of the most value.
const REFUSAL_NOT_WHOLE_END: &str = "`";

/// Fixed (format): the text of the refusal of a value outside the bounds, before the value.
const REFUSAL_OUTSIDE: &str = ": the build gives ";

/// Fixed (format): the text of the refusal of a number past 64 bits, before the most value.
const REFUSAL_ABOVE: &str = ": the build gives a number above ";

/// Fixed (format): the refusal of a setting read in a narrower width, before the bits of the
/// width. The bits come before the bound: each number keeps the room `number` asks for.
const REFUSAL_WIDTH: &str = ": it is read in ";

/// Fixed (format): the refusal of a setting read in a narrower width, before its most value.
const REFUSAL_WIDTH_BOUND: &str = " bits, which do not hold its most value, ";

/// The longest of `lengths`.
const fn longest(lengths: &[usize]) -> usize {
    let mut most = 0;
    let mut at = 0;
    while at < lengths.len() {
        if lengths[at] > most {
            most = lengths[at];
        }
        at += 1;
    }
    most
}

/// Fixed (format): the most bytes of the message of a refusal: a key of the longest name of
/// the engine, its variable, two bounds and the longest of the ends, each number at its
/// widest, the two numbers of the rule of a key at their own digits.
const BUILD_SETTING_MESSAGE_BYTES: usize = REFUSAL_OPENING.len()
    + NAME_MAX_BYTES
    + REFUSAL_VARIABLE.len()
    + BUILD_VARIABLE_PREFIX.len()
    + NAME_MAX_BYTES
    + REFUSAL_RANGE.len()
    + DECIMAL_64_BYTES
    + REFUSAL_RANGE_END.len()
    + DECIMAL_64_BYTES
    + longest(&[
        // Widening casts: exact.
        REFUSAL_KEY.len()
            + decimal_digits(NAME_MAX_BYTES as u64)
            + REFUSAL_KEY_SEGMENTS.len()
            + decimal_digits(DOTTED_NAME_MIN_SEGMENTS as u64)
            + REFUSAL_KEY_END.len(),
        REFUSAL_NAME.len() + BUILD_VARIABLE_PREFIX.len() + REFUSAL_NAME_END.len(),
        REFUSAL_DEFAULT_OPENING.len() + DECIMAL_64_BYTES + REFUSAL_DEFAULT_CLOSING.len(),
        REFUSAL_NOT_WHOLE.len()
            + BUILD_VALUE_LEAST.len()
            + REFUSAL_NOT_WHOLE_WORDS.len()
            + BUILD_VALUE_MOST.len()
            + REFUSAL_NOT_WHOLE_END.len(),
        REFUSAL_OUTSIDE.len() + DECIMAL_64_BYTES,
        REFUSAL_ABOVE.len() + DECIMAL_64_BYTES,
        REFUSAL_WIDTH.len() + DECIMAL_64_BYTES + REFUSAL_WIDTH_BOUND.len() + DECIMAL_64_BYTES,
    ]);

/// A numeric build setting, declared: its key, the name of its variable of the build, its
/// default and its bounds, each the public constant that the declaration of the setting
/// names (docs/design/reglages.md, amendment 19 point 34), and the value the build gave it,
/// read once. Made in a constant by `build_setting!`, which reads the variable once and
/// stops the compilation on any refusal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuildSetting {
    key: &'static str,
    variable: &'static str,
    default: u64,
    least: u64,
    most: u64,
    value: u64,
}

/// Why a build setting is refused; `BuildSettingRefusal::message` says it in words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuildSettingFault {
    /// The key is not a name of the engine, lowercase segments joined by dots, or is longer
    /// than one.
    KeyNotAName,
    /// The variable is not `T3DD_` and the key in capitals, each dot an underscore.
    VariableNotOfKey,
    /// The default is outside its own bounds.
    DefaultOutside,
    /// The text is neither a whole number in canonical decimal (digits only, no sign, no
    /// leading zero but for `0` itself) nor one of the words [`BUILD_VALUE_LEAST`] and
    /// [`BUILD_VALUE_MOST`], written as such.
    NotWhole,
    /// The value is outside the bounds.
    Outside(u64),
    /// The number is past 64 bits, so above the most value.
    Above,
    /// The most value, read in a width of `bits` bits (`value_u16`, `value_u32`,
    /// `value_usize`), does
    /// not fit it, whatever the value the build gave: never `declare`'s, only a narrower
    /// reading's.
    PastWidth {
        /// The most value the setting admits.
        most: u64,
        /// The bits of the width it is read in.
        bits: u32,
    },
}

/// A build setting refused: its declaration and why, the words of the message drawn from
/// them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuildSettingRefusal {
    key: &'static str,
    variable: &'static str,
    default: u64,
    least: u64,
    most: u64,
    fault: BuildSettingFault,
}

impl BuildSetting {
    /// The setting `key`, read from the variable `variable`, which gave `given`, with its
    /// default and bounds; the refusal when any of them is refused, the key and the
    /// variable first. `given` is a whole number, or [`BUILD_VALUE_LEAST`] or
    /// [`BUILD_VALUE_MOST`], which give the least or the most value admitted. Prefer `build_setting!`, which takes `given` from `option_env!` of
    /// that same variable, at compile time.
    pub const fn declare(
        key: &'static str,
        variable: &'static str,
        given: Option<&str>,
        default: u64,
        (least, most): (u64, u64),
    ) -> Result<Self, BuildSettingRefusal> {
        let refused = BuildSettingRefusal {
            key,
            variable,
            default,
            least,
            most,
            fault: BuildSettingFault::KeyNotAName,
        };
        if !(key.len() <= NAME_MAX_BYTES && is_dotted_name(key)) {
            return Err(refused);
        }
        if !variable_follows_key(key, variable) {
            return Err(BuildSettingRefusal {
                fault: BuildSettingFault::VariableNotOfKey,
                ..refused
            });
        }
        if default < least || default > most {
            return Err(BuildSettingRefusal {
                fault: BuildSettingFault::DefaultOutside,
                ..refused
            });
        }
        let value = match given {
            None => default,
            Some(text) if same_text(text.as_bytes(), BUILD_VALUE_LEAST.as_bytes()) => least,
            Some(text) if same_text(text.as_bytes(), BUILD_VALUE_MOST.as_bytes()) => most,
            Some(text) => match canonical_decimal(text) {
                Ok(value) => value,
                Err(fault) => return Err(BuildSettingRefusal { fault, ..refused }),
            },
        };
        if value < least || value > most {
            return Err(BuildSettingRefusal {
                fault: BuildSettingFault::Outside(value),
                ..refused
            });
        }
        Ok(Self {
            key,
            variable,
            default,
            least,
            most,
            value,
        })
    }

    /// The setting as `declare` makes it; a refusal stops the compilation in a constant,
    /// its message the refusal's. What `build_setting!` calls.
    ///
    /// # Panics
    ///
    /// When `declare` refuses the setting; in a constant, at compile time.
    pub const fn read(
        key: &'static str,
        variable: &'static str,
        given: Option<&str>,
        default: u64,
        bounds: (u64, u64),
    ) -> Self {
        match Self::declare(key, variable, given, default, bounds) {
            Ok(setting) => setting,
            Err(refusal) => {
                let message = refusal.message();
                panic!("{}", message.as_str())
            }
        }
    }

    /// The value this build was compiled with: what its variable gave, the bound its word
    /// names, or its default when the variable was not set, read once when the setting was
    /// declared.
    #[inline]
    pub const fn value(&self) -> u64 {
        self.value
    }

    /// The value, in 16 bits, for a crate that keeps it in a `u16`. The width is judged on
    /// the most value the setting admits, not on the value the build gave: once the most
    /// value fits, every permitted value reads.
    ///
    /// # Panics
    ///
    /// When the most value does not fit 16 bits, whatever the value, with the key, the
    /// variable, the width and the bound in the message; in a constant, at compile time.
    /// Never cut in silence.
    pub const fn value_u16(&self) -> u16 {
        // Widening casts: exact.
        if self.most as u128 > u16::MAX as u128 {
            self.past_width(u16::BITS)
        }
        // The value is at most `most`, checked above: the cast is exact.
        self.value as u16
    }

    /// The value, in 32 bits, for a crate that keeps it in a `u32`. The width is judged on
    /// the most value the setting admits, not on the value the build gave: once the most
    /// value fits, every permitted value reads.
    ///
    /// # Panics
    ///
    /// When the most value does not fit 32 bits, whatever the value, with the key, the
    /// variable, the width and the bound in the message; in a constant, at compile time.
    /// Never cut in silence.
    pub const fn value_u32(&self) -> u32 {
        // Widening casts: exact.
        if self.most as u128 > u32::MAX as u128 {
            self.past_width(u32::BITS)
        }
        // The value is at most `most`, checked above: the cast is exact.
        self.value as u32
    }

    /// The value, in a `usize`, for a crate that keeps it as a length or a count. The width
    /// is judged on the most value the setting admits, not on the value the build gave: a
    /// permitted value reads on every target where the crate compiles.
    ///
    /// # Panics
    ///
    /// When the most value does not fit a `usize` of this target, whatever the value, with
    /// the key, the variable, the width and the bound in the message; in a constant, at
    /// compile time. Never cut in silence.
    pub const fn value_usize(&self) -> usize {
        // Widening casts: exact.
        if self.most as u128 > usize::MAX as u128 {
            self.past_width(usize::BITS)
        }
        // The value is at most `most`, checked above: the cast is exact.
        self.value as usize
    }

    /// Stops on the most value read in `bits` bits, which do not hold it.
    const fn past_width(&self, bits: u32) -> ! {
        let refusal = BuildSettingRefusal {
            key: self.key,
            variable: self.variable,
            default: self.default,
            least: self.least,
            most: self.most,
            fault: BuildSettingFault::PastWidth {
                most: self.most,
                bits,
            },
        };
        let message = refusal.message();
        panic!("{}", message.as_str())
    }

    /// The key, `domain.name`.
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// The name of the variable of the build.
    pub const fn variable(&self) -> &'static str {
        self.variable
    }

    /// The default, the value when the variable is not set.
    pub const fn default(&self) -> u64 {
        self.default
    }

    /// The least and the most value admitted.
    pub const fn bounds(&self) -> (u64, u64) {
        (self.least, self.most)
    }
}

/// Whether `variable` is `T3DD_` then `key` in capitals, each dot an underscore.
const fn variable_follows_key(key: &str, variable: &str) -> bool {
    let variable = variable.as_bytes();
    let prefix = BUILD_VARIABLE_PREFIX.as_bytes();
    let key = key.as_bytes();
    if variable.len() != prefix.len() + key.len() {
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

/// The whole number `text` writes in canonical decimal, as every text form of the crate:
/// digits only, no sign, no blank, no leading zero but for `0` itself. A number past 64
/// bits is `Above`.
const fn canonical_decimal(text: &str) -> Result<u64, BuildSettingFault> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || matches!(bytes, [b'0', _, ..]) {
        return Err(BuildSettingFault::NotWhole);
    }
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            return Err(BuildSettingFault::NotWhole);
        }
        at += 1;
    }
    // Digits only: the reading can fail only past 64 bits. Widening cast: exact.
    match u64::from_str_radix(text, DECIMAL_BASE as u32) {
        Ok(value) => Ok(value),
        Err(_) => Err(BuildSettingFault::Above),
    }
}

impl BuildSettingRefusal {
    /// Why the setting is refused.
    pub const fn fault(&self) -> BuildSettingFault {
        self.fault
    }

    /// The refusal in words: the key, the variable, the bounds, and what is wrong. Written
    /// in place, at compile time as at run time.
    pub const fn message(&self) -> BuildSettingMessage {
        let message = BuildSettingMessage::new()
            .text(REFUSAL_OPENING)
            .text(self.key)
            .text(REFUSAL_VARIABLE)
            .text(self.variable)
            .text(REFUSAL_RANGE)
            .number(self.least)
            .text(REFUSAL_RANGE_END)
            .number(self.most);
        match self.fault {
            // Widening casts: exact.
            BuildSettingFault::KeyNotAName => message
                .text(REFUSAL_KEY)
                .number(NAME_MAX_BYTES as u64)
                .text(REFUSAL_KEY_SEGMENTS)
                .number(DOTTED_NAME_MIN_SEGMENTS as u64)
                .text(REFUSAL_KEY_END),
            BuildSettingFault::VariableNotOfKey => message
                .text(REFUSAL_NAME)
                .text(BUILD_VARIABLE_PREFIX)
                .text(REFUSAL_NAME_END),
            BuildSettingFault::DefaultOutside => message
                .text(REFUSAL_DEFAULT_OPENING)
                .number(self.default)
                .text(REFUSAL_DEFAULT_CLOSING),
            BuildSettingFault::NotWhole => message
                .text(REFUSAL_NOT_WHOLE)
                .text(BUILD_VALUE_LEAST)
                .text(REFUSAL_NOT_WHOLE_WORDS)
                .text(BUILD_VALUE_MOST)
                .text(REFUSAL_NOT_WHOLE_END),
            BuildSettingFault::Outside(value) => message.text(REFUSAL_OUTSIDE).number(value),
            BuildSettingFault::Above => message.text(REFUSAL_ABOVE).number(self.most),
            // Widening cast: exact.
            BuildSettingFault::PastWidth { most, bits } => message
                .text(REFUSAL_WIDTH)
                .number(bits as u64)
                .text(REFUSAL_WIDTH_BOUND)
                .number(most),
        }
    }
}

/// The message of a refused build setting, written in place, at compile time as at run
/// time: no formatting runs in a constant, and nothing is allocated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BuildSettingMessage {
    bytes: [u8; BUILD_SETTING_MESSAGE_BYTES],
    len: usize,
}

impl BuildSettingMessage {
    /// A message that says nothing yet.
    const fn new() -> Self {
        Self {
            bytes: [0; BUILD_SETTING_MESSAGE_BYTES],
            len: 0,
        }
    }

    /// The message with `text` after what it says; cut at its room, which only a refused key
    /// or variable, longer than a name of the engine and its variable, could reach.
    const fn text(mut self, text: &str) -> Self {
        let text = text.as_bytes();
        let mut at = 0;
        while at < text.len() && self.len < BUILD_SETTING_MESSAGE_BYTES {
            self.bytes[self.len] = text[at];
            self.len += 1;
            at += 1;
        }
        self
    }

    /// The message with `number` after what it says, in decimal; left out when it has no
    /// room.
    const fn number(mut self, number: u64) -> Self {
        let (_, rest) = self.bytes.split_at_mut(self.len);
        if rest.len() >= DECIMAL_64_BYTES {
            self.len += write_unsigned_decimal(number, rest);
        }
        self
    }

    /// What the message says.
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

/// A numeric build setting, read at compile time wherever the macro stands:
/// `build_setting!("scene.diff.window", "T3DD_SCENE_DIFF_WINDOW", DEFAULT, LEAST, MOST)`
/// reads the variable once, by `option_env!`, which takes only a text written as such, and
/// gives the `BuildSetting` whose `value` the build was compiled with. The variable gives a
/// whole number, or `least` or `most` for the least or the most value the setting admits.
/// Any refusal of `BuildSetting::declare` stops the compilation, its message the refusal's:
/// the caller need not read the value in a constant for the check to run.
///
/// The one form of a crate (docs/design/reglages.md, amendment 19 point 34): the default
/// and each bound in a public constant of its own, named by the declaration of the
/// setting; the macro reads them; the compiled value in a public constant apart, which
/// `setting.get` gives.
///
/// ```
/// use t3dd_base::{BuildSetting, build_setting};
///
/// /// Setting default (base.example.window): the window when the build gives none.
/// pub const EXAMPLE_WINDOW_DEFAULT: u64 = 64;
///
/// /// Setting bound (base.example.window): the least window.
/// pub const EXAMPLE_WINDOW_LEAST: u64 = 1;
///
/// /// Setting bound (base.example.window): the most window.
/// pub const EXAMPLE_WINDOW_MOST: u64 = 4096;
///
/// /// The build setting `base.example.window`, read once, at compile time.
/// const EXAMPLE_WINDOW_SETTING: BuildSetting = build_setting!(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_WINDOW",
///     EXAMPLE_WINDOW_DEFAULT,
///     EXAMPLE_WINDOW_LEAST,
///     EXAMPLE_WINDOW_MOST
/// );
///
/// /// The window this build was compiled with: the build setting `base.example.window`, a
/// /// length, read as a `usize` (a most value past it would stop the compilation).
/// pub const EXAMPLE_WINDOW: usize = EXAMPLE_WINDOW_SETTING.value_usize();
///
/// assert_eq!(EXAMPLE_WINDOW_SETTING.value(), EXAMPLE_WINDOW_DEFAULT);
/// assert_eq!(EXAMPLE_WINDOW, 64);
/// ```
///
/// `value_u16` and `value_u32` read it in 16 and 32 bits the same way, and `value` in 64.
///
/// A reading narrower than the most value the setting admits does not compile, whatever
/// the value the build gives:
///
/// ```compile_fail
/// const WIDE: t3dd_base::BuildSetting =
///     t3dd_base::build_setting!("base.example.wide", "T3DD_BASE_EXAMPLE_WIDE", 64, 1, u64::MAX);
/// const WIDE_IN_32_BITS: u32 = WIDE.value_u32();
/// ```
///
/// A variable that is not the one of its key does not compile:
///
/// ```compile_fail
/// let window = t3dd_base::build_setting!(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_SIZE",
///     64,
///     1,
///     4096
/// );
/// ```
///
/// Nor does a key that is not a name of the engine:
///
/// ```compile_fail
/// let window = t3dd_base::build_setting!("Base.Window", "T3DD_BASE_WINDOW", 64, 1, 4096);
/// ```
///
/// Nor a default outside its own bounds:
///
/// ```compile_fail
/// let window = t3dd_base::build_setting!(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_WINDOW",
///     0,
///     1,
///     4096
/// );
/// ```
///
/// Nor what the variable gives when it is neither a whole number nor `least` or `most`, or
/// when it is outside the bounds: the macro reads it by `BuildSetting::read`, here given the
/// text the build would give.
///
/// ```compile_fail
/// const WINDOW: t3dd_base::BuildSetting = t3dd_base::BuildSetting::read(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_WINDOW",
///     Some("abc"),
///     64,
///     (1, 4096),
/// );
/// ```
///
/// ```compile_fail
/// const WINDOW: t3dd_base::BuildSetting = t3dd_base::BuildSetting::read(
///     "base.example.window",
///     "T3DD_BASE_EXAMPLE_WINDOW",
///     Some("99999"),
///     64,
///     (1, 4096),
/// );
/// ```
#[macro_export]
macro_rules! build_setting {
    ($key:literal, $variable:literal, $default:expr, $least:expr, $most:expr $(,)?) => {{
        // A constant: read at compile time, wherever the macro stands. A name no caller
        // writes, so that it never hides one of the caller's.
        const T3DD_BUILD_SETTING_READ: $crate::BuildSetting = $crate::BuildSetting::read(
            $key,
            $variable,
            ::core::option_env!($variable),
            $default,
            ($least, $most),
        );
        T3DD_BUILD_SETTING_READ
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "scene.test.window";
    const VARIABLE: &str = "T3DD_SCENE_TEST_WINDOW";
    const BOUNDS: (u64, u64) = (1, 4096);

    /// The opening of every refusal of the setting `KEY`: its key, its variable, its bounds.
    const RANGE: &str = "the build setting `scene.test.window` (`T3DD_SCENE_TEST_WINDOW`) takes a whole number from 1 to 4096";

    /// The end of the refusal of a key that is not a name of the engine: the whole rule.
    const KEY_RULE: &str = ": its key is not a name of the engine: at most 64 bytes, at least 2 segments joined by single dots, each a lowercase letter, then any lowercase letters, digits or `_`";

    /// The end of the refusal of a variable that is not the one of its key.
    const VARIABLE_RULE: &str =
        ": its variable is not `T3DD_` and its key in capitals, each dot an underscore";

    /// The value `given` gives the setting `KEY`, of default 64, or what its refusal says.
    fn read(given: Option<&str>) -> Result<u64, String> {
        declared(KEY, VARIABLE, given, 64)
    }

    /// The value of a declaration, or what its refusal says.
    fn declared(
        key: &'static str,
        variable: &'static str,
        given: Option<&str>,
        default: u64,
    ) -> Result<u64, String> {
        BuildSetting::declare(key, variable, given, default, BOUNDS)
            .map(|setting| setting.value())
            .map_err(|refusal| refusal.message().as_str().to_owned())
    }

    /// What `read` stops a compilation with: its panic, here at run time.
    fn stopped(given: Option<&'static str>, default: u64) -> Option<String> {
        std::panic::catch_unwind(|| BuildSetting::read(KEY, VARIABLE, given, default, BOUNDS))
            .err()
            .and_then(|payload| payload.downcast_ref::<String>().cloned())
    }

    #[test]
    fn the_default_without_a_variable() {
        assert_eq!(read(None), Ok(64));
        const MADE: BuildSetting =
            crate::build_setting!("base.test.never_set", "T3DD_BASE_TEST_NEVER_SET", 7, 1, 8);
        assert_eq!(MADE.value(), 7);
        assert_eq!(
            (MADE.key(), MADE.variable(), MADE.default(), MADE.bounds()),
            ("base.test.never_set", "T3DD_BASE_TEST_NEVER_SET", 7, (1, 8))
        );
    }

    #[test]
    fn a_value_within_the_bounds() {
        assert_eq!(read(Some("8")), Ok(8));
        assert_eq!(read(Some("1")), Ok(1));
        assert_eq!(read(Some("4096")), Ok(4096));
        let given = BuildSetting::read(KEY, VARIABLE, Some("512"), 64, BOUNDS);
        assert_eq!(given.value(), 512);
    }

    /// A setting whose most value fits a narrower width is read in it, the same value, the
    /// most value included.
    #[test]
    fn a_setting_whose_bound_fits_a_narrower_width_is_read_in_it() {
        let widest_u32 = BuildSetting::read(
            KEY,
            VARIABLE,
            Some("4294967295"),
            64,
            (1, u64::from(u32::MAX)),
        );
        assert_eq!(widest_u32.value_u32(), u32::MAX);
        assert_eq!(widest_u32.value_usize(), 4_294_967_295);
        const READ: BuildSetting = BuildSetting::read(KEY, VARIABLE, None, 64, BOUNDS);
        const IN_32_BITS: u32 = READ.value_u32();
        const IN_A_USIZE: usize = READ.value_usize();
        assert_eq!((IN_32_BITS, IN_A_USIZE), (64, 64));
    }

    /// A setting whose most value fits 16 bits is read in them, the same value, at either
    /// bound, in a constant too.
    #[test]
    fn a_setting_whose_bound_fits_16_bits_is_read_in_them() {
        let widest_u16 = (u64::MIN, u64::from(u16::MAX));
        let least = BuildSetting::read(KEY, VARIABLE, Some("0"), 64, widest_u16);
        assert_eq!(least.value_u16(), u16::MIN);
        let most = BuildSetting::read(KEY, VARIABLE, Some("65535"), 64, widest_u16);
        assert_eq!(most.value_u16(), u16::MAX);
        const READ: BuildSetting = BuildSetting::read(KEY, VARIABLE, None, 64, BOUNDS);
        const IN_16_BITS: u16 = READ.value_u16();
        assert_eq!(IN_16_BITS, 64);
    }

    /// A setting whose most value is past 16 bits is never read in 16 bits, even when the
    /// value the build gave fits: the reading stops, with the key, the variable, the width
    /// and the bound in the message.
    #[test]
    #[should_panic(
        expected = "the build setting `scene.test.window` (`T3DD_SCENE_TEST_WINDOW`) takes a whole number from 1 to 65536: it is read in 16 bits, which do not hold its most value, 65536"
    )]
    fn a_setting_whose_bound_is_past_16_bits_is_refused_in_16_bits() {
        BuildSetting::read(KEY, VARIABLE, None, 64, (1, u64::from(u16::MAX) + 1)).value_u16();
    }

    /// On a target of 64 bits, a setting whose most value is past 32 bits is read in a
    /// `usize`, the exact value, in a constant too.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_setting_whose_bound_is_past_32_bits_is_read_in_a_usize_of_64_bits() {
        let wide = BuildSetting::read(KEY, VARIABLE, Some("4294967296"), 64, (1, u64::MAX));
        assert_eq!(wide.value_usize(), 4_294_967_296);
        const WIDE: BuildSetting = BuildSetting::read(
            KEY,
            VARIABLE,
            Some("18446744073709551615"),
            64,
            (1, u64::MAX),
        );
        const WIDE_IN_A_USIZE: usize = WIDE.value_usize();
        assert_eq!(WIDE_IN_A_USIZE, usize::MAX);
    }

    /// A setting whose most value is past 32 bits is never read in 32 bits, even when the
    /// value the build gave fits: the reading stops, with the key, the variable, the width
    /// and the bound in the message, so a permitted value never stops a build that compiled.
    #[test]
    #[should_panic(
        expected = "the build setting `scene.test.window` (`T3DD_SCENE_TEST_WINDOW`) takes a whole number from 1 to 4294967296: it is read in 32 bits, which do not hold its most value, 4294967296"
    )]
    fn a_setting_whose_bound_is_past_32_bits_is_refused_in_32_bits() {
        BuildSetting::read(KEY, VARIABLE, None, 64, (1, u64::from(u32::MAX) + 1)).value_u32();
    }

    #[test]
    fn a_value_outside_the_bounds_is_refused_with_them() {
        assert_eq!(
            BuildSetting::declare(KEY, VARIABLE, Some("5000"), 64, BOUNDS).map_err(|r| r.fault()),
            Err(BuildSettingFault::Outside(5000))
        );
        assert_eq!(
            read(Some("5000")),
            Err(format!("{RANGE}: the build gives 5000"))
        );
        assert_eq!(read(Some("0")), Err(format!("{RANGE}: the build gives 0")));
        assert_eq!(
            stopped(Some("5000"), 64),
            Some(format!("{RANGE}: the build gives 5000"))
        );
    }

    /// A number past 64 bits is a whole number, only too big: refused as above the bounds.
    #[test]
    fn a_number_past_64_bits_is_above_the_bounds() {
        assert_eq!(
            read(Some("18446744073709551616")),
            Err(format!("{RANGE}: the build gives a number above 4096"))
        );
        assert_eq!(
            read(Some("18446744073709551615")),
            Err(format!("{RANGE}: the build gives 18446744073709551615"))
        );
    }

    /// The end of the refusal of a text that is neither a whole number nor a word of a bound:
    /// the two words named.
    const NOT_WHOLE_RULE: &str = ": the build gives a text that is neither a whole number in canonical decimal nor `least` nor `most`";

    /// The two words give the least and the most value the setting admits, whatever the
    /// default, at run time as in a constant, read in any width the bound fits.
    #[test]
    fn the_words_of_the_bounds_give_the_bounds() {
        assert_eq!(read(Some("least")), Ok(1));
        assert_eq!(read(Some("most")), Ok(4096));
        assert_eq!(declared(KEY, VARIABLE, Some("least"), 4096), Ok(1));
        assert_eq!(declared(KEY, VARIABLE, Some("most"), 1), Ok(4096));
        const LEAST: BuildSetting = BuildSetting::read(KEY, VARIABLE, Some("least"), 64, BOUNDS);
        const MOST: BuildSetting = BuildSetting::read(KEY, VARIABLE, Some("most"), 64, BOUNDS);
        const MOST_IN_16_BITS: u16 = MOST.value_u16();
        assert_eq!((LEAST.value(), MOST_IN_16_BITS), (1, 4096));
        let widest = BuildSetting::read(KEY, VARIABLE, Some("most"), 64, (0, u64::MAX));
        assert_eq!(widest.value(), u64::MAX);
        assert_eq!(
            BuildSetting::read(KEY, VARIABLE, Some("least"), 64, (0, u64::MAX)).value(),
            0
        );
    }

    #[test]
    fn a_text_that_is_not_a_whole_number_in_canonical_decimal_is_refused() {
        let refused = format!("{RANGE}{NOT_WHOLE_RULE}");
        for text in [
            "eight", "", "-1", "1.5", "+1", "+8", "08", "0008", " 8", "8 ", "0x10", "Least",
            "MOST", " least", "most ", "lowest", "max",
        ] {
            assert_eq!(read(Some(text)), Err(refused.clone()), "{text:?}");
        }
        assert_eq!(stopped(Some("abc"), 64), Some(refused));
    }

    #[test]
    fn a_default_outside_its_own_bounds_is_refused() {
        let refused = format!("{RANGE}: its default, 0, is outside them");
        assert_eq!(declared(KEY, VARIABLE, None, 0), Err(refused.clone()));
        // Whatever the variable gives.
        assert_eq!(declared(KEY, VARIABLE, Some("8"), 0), Err(refused.clone()));
        assert_eq!(stopped(None, 0), Some(refused));
    }

    #[test]
    fn the_variable_is_the_name_drawn_from_the_key() {
        assert_eq!(read(None), Ok(64));
        for variable in [
            "T3DD_SCENE_TEST_WINDOW_",
            "T3DD_SCENE.TEST_WINDOW",
            "T3DD_scene_test_window",
            "SCENE_TEST_WINDOW",
            "T3DD_SCENE_TEST_WIDTH",
        ] {
            let refused = BuildSetting::declare(KEY, variable, None, 64, BOUNDS);
            assert_eq!(
                refused.map_err(|r| r.fault()),
                Err(BuildSettingFault::VariableNotOfKey),
                "{variable}"
            );
        }
        assert_eq!(
            read_refused(KEY, "SCENE_TEST_WINDOW"),
            format!(
                "the build setting `scene.test.window` (`SCENE_TEST_WINDOW`) takes a whole number from 1 to 4096{VARIABLE_RULE}"
            )
        );
    }

    /// What the refusal of the setting `key` read from `variable` says.
    fn read_refused(key: &'static str, variable: &'static str) -> String {
        declared(key, variable, None, 64).err().unwrap_or_default()
    }

    #[test]
    fn the_key_is_a_name_of_the_engine() {
        for (key, variable) in [
            ("Scene.Window", "T3DD_SCENE_WINDOW"),
            ("a..b", "T3DD_A__B"),
            ("", "T3DD_"),
            (".x", "T3DD__X"),
            ("scene", "T3DD_SCENE"),
            ("scene.", "T3DD_SCENE_"),
            ("scene.9lives", "T3DD_SCENE_9LIVES"),
            (TOO_LONG_KEY, TOO_LONG_VARIABLE),
        ] {
            let refused = BuildSetting::declare(key, variable, None, 64, BOUNDS);
            assert_eq!(
                refused.map_err(|r| r.fault()),
                Err(BuildSettingFault::KeyNotAName),
                "{key}"
            );
        }
        assert_eq!(TOO_LONG_KEY.len(), NAME_MAX_BYTES + 1);
        assert!(read_refused("Scene.Window", "T3DD_SCENE_WINDOW").ends_with(KEY_RULE));
        // A key of one segment is told the whole rule, the fewest segments in it.
        assert_eq!(
            read_refused("scene", "T3DD_SCENE"),
            format!(
                "the build setting `scene` (`T3DD_SCENE`) takes a whole number from 1 to 4096{KEY_RULE}"
            )
        );
        // A segment that starts with a digit is told the rule of a segment.
        assert_eq!(
            read_refused("scene.9lives", "T3DD_SCENE_9LIVES"),
            format!(
                "the build setting `scene.9lives` (`T3DD_SCENE_9LIVES`) takes a whole number from 1 to 4096{KEY_RULE}"
            )
        );
        assert_eq!(declared(LONGEST_KEY, LONGEST_VARIABLE, None, 64), Ok(64));
    }

    /// A key of the longest name of the engine, and one byte longer, with their variables.
    const LONGEST_KEY: &str = "a.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const LONGEST_VARIABLE: &str =
        "T3DD_A_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const TOO_LONG_KEY: &str = "a.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const TOO_LONG_VARIABLE: &str =
        "T3DD_A_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    /// The longest message, every number at its widest, is written whole.
    #[test]
    fn the_widest_message_fits_its_room() {
        assert_eq!(LONGEST_KEY.len(), NAME_MAX_BYTES);
        let widest = 10_000_000_000_000_000_000;
        let refusal = |fault| BuildSettingRefusal {
            key: LONGEST_KEY,
            variable: LONGEST_VARIABLE,
            default: widest,
            least: u64::MAX,
            most: u64::MAX,
            fault,
        };
        for (fault, end) in [
            (
                BuildSettingFault::DefaultOutside,
                ": its default, 10000000000000000000, is outside them".to_owned(),
            ),
            (
                BuildSettingFault::Outside(widest),
                ": the build gives 10000000000000000000".to_owned(),
            ),
            (
                BuildSettingFault::Above,
                ": the build gives a number above 18446744073709551615".to_owned(),
            ),
            (BuildSettingFault::NotWhole, NOT_WHOLE_RULE.to_owned()),
            (
                BuildSettingFault::PastWidth {
                    most: u64::MAX,
                    bits: u32::BITS,
                },
                ": it is read in 32 bits, which do not hold its most value, 18446744073709551615"
                    .to_owned(),
            ),
            (BuildSettingFault::KeyNotAName, KEY_RULE.to_owned()),
            (
                BuildSettingFault::VariableNotOfKey,
                VARIABLE_RULE.to_owned(),
            ),
        ] {
            let message = refusal(fault).message();
            let text = message.as_str();
            assert!(text.len() <= BUILD_SETTING_MESSAGE_BYTES, "{text}");
            assert!(text.starts_with("the build setting `a.aaaa"), "{text}");
            assert!(
                text.ends_with(&format!("to 18446744073709551615{end}")),
                "{text}"
            );
        }
    }
}
