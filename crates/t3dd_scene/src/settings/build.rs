//! The reading of a numeric build setting of the scene (docs/design/reglages.md §3.13,
//! amendment 19 point 10): a whole number read at compile time from the configuration of
//! Cargo of the project, by `option_env!`, its default when the variable is absent. A value
//! outside its bounds stops the build, and the error names the setting, the value and its
//! bounds; a text that is not a whole number stops it too, and the error names the setting.

/// Fixed (math): the base of the decimal numbers a build setting is written in.
const DECIMAL_BASE: u32 = 10;

/// Fixed (math): the most decimal digits of a `u32`, whose greatest value is 4 294 967 295.
const U32_DIGITS: usize = 10;

/// What follows the key in the refusal of a value outside its bounds, before the value.
const IS: &str = " is ";

/// What follows the value, before its bounds.
const OUTSIDE: &str = ", outside ";

/// What joins the two bounds.
const THROUGH: &str = "..=";

/// What follows the key in the refusal of a value that is not a whole number.
const NOT_WHOLE: &str = ": the build gives a value that is not a whole number";

/// The bytes of a refusal of a value of `key`: the longer of its two forms, the key, its
/// parts and three numbers of a `u32`.
pub(crate) const fn refusal_bytes(key: &str) -> usize {
    let bounds = IS.len() + OUTSIDE.len() + THROUGH.len() + U32_DIGITS + U32_DIGITS + U32_DIGITS;
    let tail = if bounds > NOT_WHOLE.len() {
        bounds
    } else {
        NOT_WHOLE.len()
    };
    key.len() + tail
}

/// The text of a refusal, written at compile time into `N` bytes, its length.
struct Refusal<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Refusal<N> {
    /// A refusal that says nothing yet.
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    /// The refusal with `part` written after what it says.
    const fn with(mut self, part: &str) -> Self {
        let part = part.as_bytes();
        let mut at = 0;
        while at < part.len() && self.len < N {
            self.bytes[self.len] = part[at];
            self.len += 1;
            at += 1;
        }
        self
    }

    /// The refusal with `value` written in decimal after what it says.
    const fn with_number(mut self, mut value: u32) -> Self {
        let mut digits = [0_u8; U32_DIGITS];
        let mut count = 0;
        loop {
            // The remainder of a division by the base is a digit: it fits a byte.
            digits[count] = b'0' + (value % DECIMAL_BASE) as u8;
            count += 1;
            value /= DECIMAL_BASE;
            if value == 0 || count == U32_DIGITS {
                break;
            }
        }
        while count > 0 && self.len < N {
            count -= 1;
            self.bytes[self.len] = digits[count];
            self.len += 1;
        }
        self
    }

    /// Stops the build with what the refusal says.
    const fn stop(self) -> ! {
        let (said, _) = self.bytes.split_at(self.len);
        match core::str::from_utf8(said) {
            Ok(text) => panic!("{}", text),
            Err(_) => panic!("a build setting of the scene is refused"),
        }
    }
}

/// The value of the build setting `key`: `text` read in decimal, or `default` when the build
/// gives none; a text that is not a whole number, or a value outside `least` to `most`, stops
/// the build. `N` is `refusal_bytes(key)`.
pub(crate) const fn build_count<const N: usize>(
    key: &str,
    text: Option<&str>,
    default: u32,
    (least, most): (u32, u32),
) -> u32 {
    let value = match text {
        None => default,
        Some(text) => match u32::from_str_radix(text, DECIMAL_BASE) {
            Ok(value) => value,
            Err(_) => Refusal::<N>::new().with(key).with(NOT_WHOLE).stop(),
        },
    };
    if value < least || value > most {
        Refusal::<N>::new()
            .with(key)
            .with(IS)
            .with_number(value)
            .with(OUTSIDE)
            .with_number(least)
            .with(THROUGH)
            .with_number(most)
            .stop();
    }
    value
}

#[cfg(test)]
mod tests {
    use super::{build_count, refusal_bytes};

    const KEY: &str = "scene.test.window";
    const BYTES: usize = refusal_bytes(KEY);

    #[test]
    fn build_value_read_or_defaulted() {
        assert_eq!(build_count::<BYTES>(KEY, None, 64, (1, 4096)), 64);
        assert_eq!(build_count::<BYTES>(KEY, Some("8"), 64, (1, 4096)), 8);
        assert_eq!(build_count::<BYTES>(KEY, Some("4096"), 64, (1, 4096)), 4096);
    }

    #[test]
    fn build_value_outside_its_bounds_refused_with_them() {
        let refused =
            std::panic::catch_unwind(|| build_count::<BYTES>(KEY, Some("5000"), 64, (1, 4096)));
        let message = refused
            .err()
            .and_then(|payload| payload.downcast_ref::<String>().cloned());
        assert_eq!(
            message.as_deref(),
            Some("scene.test.window is 5000, outside 1..=4096")
        );
        let refused =
            std::panic::catch_unwind(|| build_count::<BYTES>(KEY, Some("0"), 64, (1, 4096)));
        assert!(refused.is_err());
    }

    #[test]
    fn build_value_not_whole_refused() {
        let refused =
            std::panic::catch_unwind(|| build_count::<BYTES>(KEY, Some("eight"), 64, (1, 4096)));
        let message = refused
            .err()
            .and_then(|payload| payload.downcast_ref::<String>().cloned());
        assert_eq!(
            message.as_deref(),
            Some("scene.test.window: the build gives a value that is not a whole number")
        );
    }
}
