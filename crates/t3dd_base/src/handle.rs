//! Generational handles: an index and a generation, eight bytes, never valid again once
//! their slot is reused.

use core::fmt;
use core::num::NonZeroU32;

use crate::error::BaseError;
use crate::text::{LeadingZeros, decimal_digits, read_number, write_ascii, write_unsigned_decimal};

/// Fixed (format): the longest text of a handle, `4294967295v4294967295`: an index and a
/// generation of 32 bits, and the `v` between them.
pub const RAW_HANDLE_TEXT_BYTES: usize = 2 * decimal_digits(u32::MAX as u64) + 1;

/// Fixed (format): the form named by `base.text_invalid` when a handle cannot be read.
const RAW_HANDLE_TEXT_FORM: &str =
    "`<index>v<generation>`, both in canonical decimal, the generation above zero";

/// A generational handle: the index of a slot and the generation of its occupant. Eight
/// bytes, and `Option<RawHandle>` too (the generation is never zero). The owner of the
/// slots retires a slot whose generation would pass `u32::MAX` instead of wrapping it, so
/// that a stale handle never becomes valid again.
///
/// Text form, stable from one version to the next: `<index>v<generation>` in decimal
/// (`17v3`), read and written without allocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RawHandle {
    index: u32,
    generation: NonZeroU32,
}

impl RawHandle {
    /// A handle to slot `index`, occupant `generation`.
    #[inline]
    pub const fn new(index: u32, generation: NonZeroU32) -> Self {
        Self { index, generation }
    }

    /// The index of the slot.
    #[inline]
    pub const fn index(self) -> u32 {
        self.index
    }

    /// The generation of the occupant.
    #[inline]
    pub const fn generation(self) -> NonZeroU32 {
        self.generation
    }

    /// The handle as one number: the index in the high half, the generation in the low; never
    /// 0, and ordered as the handles (the index, then the generation).
    #[inline]
    pub const fn code(self) -> u64 {
        ((self.index as u64) << 32) | self.generation.get() as u64
    }

    /// Writes the text form, `<index>v<generation>`, at the start of `out`; returns its
    /// length in bytes.
    pub fn write_text(self, out: &mut [u8; RAW_HANDLE_TEXT_BYTES]) -> usize {
        let mut len = write_unsigned_decimal(u64::from(self.index), out);
        out[len] = b'v';
        len += 1;
        len + write_unsigned_decimal(u64::from(self.generation.get()), &mut out[len..])
    }

    /// Reads the text form. Only the canonical text is accepted: no leading zero, no sign,
    /// no space, a generation above zero.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: RAW_HANDLE_TEXT_FORM,
        };
        let read = |part: &str| read_number::<u32>(part.as_bytes(), LeadingZeros::Refused);
        let (index, generation) = text.split_once('v').ok_or(invalid)?;
        let index = read(index).ok_or(invalid)?;
        let generation = read(generation).and_then(NonZeroU32::new).ok_or(invalid)?;
        Ok(Self { index, generation })
    }

    /// The handle as one word of 64 bits, the one layout of the engine: its generation in the
    /// high half, its index in the low half. Never zero in the high half.
    #[inline]
    pub const fn to_word(self) -> u64 {
        // Widening casts: exact.
        ((self.generation.get() as u64) << u32::BITS) | self.index as u64
    }

    /// The handle a word written by `to_word` holds; `None` when its high half, the
    /// generation, is zero.
    #[inline]
    pub const fn from_word(word: u64) -> Option<RawHandle> {
        let [i0, i1, i2, i3, g0, g1, g2, g3] = word.to_le_bytes();
        match NonZeroU32::new(u32::from_le_bytes([g0, g1, g2, g3])) {
            Some(generation) => Some(Self {
                index: u32::from_le_bytes([i0, i1, i2, i3]),
                generation,
            }),
            None => None,
        }
    }
}

impl fmt::Display for RawHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; RAW_HANDLE_TEXT_BYTES];
        let len = self.write_text(&mut out);
        write_ascii(&out[..len], f)
    }
}

impl fmt::Debug for RawHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RawHandle({self})")
    }
}

/// Declares a typed handle: a concrete newtype over `RawHandle`, one per use, so that no
/// public interface is generic over the type it points to.
///
/// ```
/// t3dd_base::define_handle! { pub struct SoundHandle; }
/// let handle = SoundHandle::parse("17v3")?;
/// assert_eq!(handle.raw().index(), 17);
/// assert_eq!(handle.to_string(), "17v3");
/// # Ok::<(), t3dd_base::BaseError>(())
/// ```
///
/// The type gets `from_raw`, `raw`, `write_text`, `parse`, the comparisons, hashing, and
/// `Display` in the text form of `RawHandle`. Meant for public handle types: its methods
/// are public, and a private type that leaves one unused gets a dead-code warning.
#[macro_export]
macro_rules! define_handle {
    ($(#[$meta:meta])* $vis:vis struct $name:ident;) => {
        $(#[$meta])*
        #[doc = concat!("Generational handle `", stringify!($name), "`, over a raw handle of `t3dd_base`.")]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis struct $name($crate::RawHandle);

        impl $name {
            /// Wraps a raw handle.
            #[inline]
            pub const fn from_raw(raw: $crate::RawHandle) -> Self {
                Self(raw)
            }

            /// The raw handle.
            #[inline]
            pub const fn raw(self) -> $crate::RawHandle {
                self.0
            }

            /// Writes the text form, `<index>v<generation>`; returns its length in bytes.
            #[inline]
            pub fn write_text(self, out: &mut [u8; $crate::RAW_HANDLE_TEXT_BYTES]) -> usize {
                self.0.write_text(out)
            }

            /// Reads the text form.
            pub fn parse(text: &str) -> ::core::result::Result<Self, $crate::BaseError> {
                $crate::RawHandle::parse(text).map(Self)
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)
            }
        }

        impl ::core::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::write!(f, "{}({})", ::core::stringify!($name), self.0)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::Outcome;

    crate::define_handle! { pub struct ProbeHandle; }

    /// A handle to `index`, generation `generation` (1 or more).
    fn handle(index: u32, generation: u32) -> RawHandle {
        RawHandle::new(
            index,
            NonZeroU32::MIN.saturating_add(generation.saturating_sub(1)),
        )
    }

    #[test]
    fn a_handle_word_round_trips() {
        for raw in [
            handle(0, 1),
            handle(1, 1),
            handle(0, u32::MAX),
            handle(u32::MAX, 1),
            handle(u32::MAX, u32::MAX),
            handle(17, 3),
        ] {
            assert_eq!(RawHandle::from_word(raw.to_word()), Some(raw), "{raw}");
        }
        // The layout: the generation above the index.
        assert_eq!(handle(17, 3).to_word(), (3 << 32) | 17);
        // A word whose high half is zero holds no handle.
        assert_eq!(RawHandle::from_word(0), None);
        assert_eq!(RawHandle::from_word(u64::from(u32::MAX)), None);
        assert!(RawHandle::from_word(u64::MAX).is_some());
    }

    #[test]
    fn handle_text_roundtrip() {
        for (raw, text) in [
            (handle(17, 3), "17v3"),
            (handle(0, 1), "0v1"),
            (handle(u32::MAX, u32::MAX), "4294967295v4294967295"),
        ] {
            let mut out = [0u8; RAW_HANDLE_TEXT_BYTES];
            let len = raw.write_text(&mut out);
            assert_eq!(&out[..len], text.as_bytes());
            assert_eq!(RawHandle::parse(text), Ok(raw));
            assert_eq!(raw.to_string(), text);
        }
        assert_eq!(size_of::<RawHandle>(), 8);
        assert_eq!(size_of::<Option<RawHandle>>(), 8);
    }

    #[test]
    fn handle_text_refused_unless_canonical() {
        for text in [
            "",
            "v",
            "17",
            "17v",
            "v3",
            "17v0",
            "017v3",
            "17v03",
            "+17v3",
            "17 v3",
            "17V3",
            "4294967296v1",
            "1v4294967296",
            "17v3v1",
        ] {
            assert_eq!(
                RawHandle::parse(text).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{text}"
            );
        }
    }

    #[test]
    fn typed_handle_wraps_its_raw_handle() -> Outcome {
        let typed = ProbeHandle::from_raw(handle(5, 9));
        assert_eq!(typed.raw(), handle(5, 9));
        let mut out = [0u8; RAW_HANDLE_TEXT_BYTES];
        let len = typed.write_text(&mut out);
        assert_eq!(
            ProbeHandle::parse(core::str::from_utf8(&out[..len])?),
            Ok(typed)
        );
        assert_eq!(typed.to_string(), "5v9");
        assert_eq!(format!("{typed:?}"), "ProbeHandle(5v9)");
        Ok(())
    }
}
