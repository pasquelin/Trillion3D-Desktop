//! The key of a cell of a world cut into nested cells (docs/design/ecs.md §3.22.1, T-MON-1):
//! (level, x, y, z), signed integers packed in one word. Two widths, chosen when the game is
//! built by the option `cell-key-128`, never at run time: `CellKey` is the one the world uses.
//!
//! Each signed coordinate is stored offset by half its range, never in two's complement, so
//! that the order of the word is the order of the coordinates, field by field (level, then x,
//! y, z): x = −1 and x = 0 are neighbors in a table as in the world. No conversion is implicit:
//! no `From`, no `Into`, no operator; a width passes to the other by a named function.
//!
//! `cell_key_no_implicit_conversion`: the three refusals below, checked by the compiler.
//!
//! ```compile_fail
//! // No conversion from an integer.
//! let key = t3dd_ecs::CellKey64::from(5_u64);
//! ```
//!
//! ```compile_fail
//! // No implicit widening.
//! fn wide(key: t3dd_ecs::CellKey128) -> t3dd_ecs::CellKey128 { key }
//! let narrow = t3dd_ecs::CellKey64::new(0, 0, 0, 0).ok();
//! let _ = narrow.map(|key| wide(key.into()));
//! ```
//!
//! ```compile_fail
//! // No arithmetic.
//! let key = t3dd_ecs::CellKey64::new(0, 1, 2, 3).ok();
//! let _ = key.map(|key| key + key);
//! ```

use core::fmt;

use t3dd_math::draw;
use t3dd_reflect::{CELL_COORDS_TEXT_BYTES, CellCoords};

use crate::registry::decl::GroupKey;
use crate::registry::error::{CellKeyPart, EcsError};

/// The text of a key of a cell, `L<level>:<x>,<y>,<z>`, written in place.
pub type CellKeyText = [u8; CELL_COORDS_TEXT_BYTES];

/// The bits of a field of a packed key: the level, x, y, z.
#[derive(Clone, Copy)]
struct Widths {
    level: u32,
    x: u32,
    y: u32,
    z: u32,
}

/// Fixed (format): the key of 64 bits: level 6, x 20, y 18, z 20 bits — a world the size of
/// the Earth at cells of 64 m (DEC-217, §3.22.1); the fields of a key written in a document.
const WIDTHS_64: Widths = Widths {
    level: 6,
    x: 20,
    y: 18,
    z: 20,
};

/// Fixed (format): the key of 128 bits: level 8, x, y and z 40 bits each — the whole range of
/// the positions of the world at any size of cell (DEC-217, §3.22.1); the fields of a key
/// written in a document.
const WIDTHS_128: Widths = Widths {
    level: 8,
    x: 40,
    y: 40,
    z: 40,
};

impl Widths {
    /// The greatest level.
    fn level_max(self) -> i64 {
        (1_i64 << self.level) - 1
    }

    /// The bounds of a signed coordinate of `bits`.
    fn bounds(bits: u32) -> (i64, i64) {
        let half = 1_i64 << (bits - 1);
        (-half, half - 1)
    }

    /// Packs the four parts, checked; the word is wide enough for every width here.
    fn pack(self, level: u8, x: i64, y: i64, z: i64) -> Result<u128, EcsError> {
        let level = i64::from(level);
        if level > self.level_max() {
            return Err(EcsError::CellKeyOutOfRange {
                part: CellKeyPart::Level,
                value: level,
                min: 0,
                max: self.level_max(),
            });
        }
        let mut word = u128::try_from(level).unwrap_or(0);
        for (part, value, bits) in [
            (CellKeyPart::X, x, self.x),
            (CellKeyPart::Y, y, self.y),
            (CellKeyPart::Z, z, self.z),
        ] {
            let (min, max) = Self::bounds(bits);
            if !(min..=max).contains(&value) {
                return Err(EcsError::CellKeyOutOfRange {
                    part,
                    value,
                    min,
                    max,
                });
            }
            // Offset by half the range: non-negative, under 2^bits.
            let stored = u128::try_from(value - min).unwrap_or(0);
            word = (word << bits) | stored;
        }
        Ok(word)
    }

    /// The four parts of a packed word.
    fn unpack(self, word: u128) -> (u8, i64, i64, i64) {
        let field = |shift: u32, bits: u32| -> i64 {
            let mask = (1_u128 << bits) - 1;
            i64::try_from((word >> shift) & mask).unwrap_or(0)
        };
        let z = field(0, self.z) + Self::bounds(self.z).0;
        let y = field(self.z, self.y) + Self::bounds(self.y).0;
        let x = field(self.z + self.y, self.x) + Self::bounds(self.x).0;
        let level = u8::try_from(field(self.z + self.y + self.x, self.level)).unwrap_or(u8::MAX);
        (level, x, y, z)
    }
}

/// The key of a cell on 64 bits: level 6, x 20, y 18, z 20 bits. Its order is that of
/// (level, x, y, z), compared field by field, negative coordinates included.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellKey64(pub(super) u64);

/// The key of a cell on 128 bits: level 8, x, y and z 40 bits each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellKey128(pub(super) u128);

/// The key of a cell the world uses: 64 bits, or 128 with the option `cell-key-128`.
#[cfg(not(feature = "cell-key-128"))]
pub type CellKey = CellKey64;

/// The key of a cell the world uses: 64 bits, or 128 with the option `cell-key-128`.
#[cfg(feature = "cell-key-128")]
pub type CellKey = CellKey128;

impl CellKey64 {
    /// The key of the cell (level, x, y, z); `ecs.cell_key_out_of_range` when a part does not
    /// fit its bits.
    pub fn new(level: u8, x: i64, y: i64, z: i64) -> Result<Self, EcsError> {
        let word = WIDTHS_64.pack(level, x, y, z)?;
        u64::try_from(word)
            .map(Self)
            .map_err(|_| EcsError::CellKeyOutOfRange {
                part: CellKeyPart::Level,
                value: i64::from(level),
                min: 0,
                max: WIDTHS_64.level_max(),
            })
    }

    /// The level.
    pub fn level(self) -> u8 {
        WIDTHS_64.unpack(u128::from(self.0)).0
    }

    /// The coordinate along x.
    pub fn x(self) -> i64 {
        WIDTHS_64.unpack(u128::from(self.0)).1
    }

    /// The coordinate along y.
    pub fn y(self) -> i64 {
        WIDTHS_64.unpack(u128::from(self.0)).2
    }

    /// The coordinate along z.
    pub fn z(self) -> i64 {
        WIDTHS_64.unpack(u128::from(self.0)).3
    }

    /// The packed word: what the groups are ordered by, and the fingerprint of the cell in the
    /// identity of a generated object.
    pub const fn word(self) -> u64 {
        self.0
    }

    /// The same key on 128 bits.
    pub fn widen(self) -> CellKey128 {
        let (level, x, y, z) = WIDTHS_64.unpack(u128::from(self.0));
        // Every key of 64 bits fits in 128.
        CellKey128(WIDTHS_128.pack(level, x, y, z).unwrap_or(0))
    }

    /// The level and the coordinates, as the reflection carries them.
    pub fn to_coords(self) -> CellCoords {
        let (level, x, y, z) = WIDTHS_64.unpack(u128::from(self.0));
        CellCoords { level, x, y, z }
    }

    /// The key of `coords`, checked.
    pub fn from_coords(coords: CellCoords) -> Result<Self, EcsError> {
        Self::new(coords.level, coords.x, coords.y, coords.z)
    }

    /// Writes the text form `L<level>:<x>,<y>,<z>` at the start of `out`; returns its length.
    pub fn write_text(self, out: &mut CellKeyText) -> usize {
        self.to_coords().write_text(out)
    }

    /// Reads the text form, strictly; a part out of its bits is refused.
    pub fn parse(text: &str) -> Result<Self, EcsError> {
        Self::from_coords(CellCoords::parse(text)?)
    }
}

impl CellKey128 {
    /// The key of the cell (level, x, y, z); `ecs.cell_key_out_of_range` when a part does not
    /// fit its bits.
    pub fn new(level: u8, x: i64, y: i64, z: i64) -> Result<Self, EcsError> {
        WIDTHS_128.pack(level, x, y, z).map(Self)
    }

    /// The level.
    pub fn level(self) -> u8 {
        WIDTHS_128.unpack(self.0).0
    }

    /// The coordinate along x.
    pub fn x(self) -> i64 {
        WIDTHS_128.unpack(self.0).1
    }

    /// The coordinate along y.
    pub fn y(self) -> i64 {
        WIDTHS_128.unpack(self.0).2
    }

    /// The coordinate along z.
    pub fn z(self) -> i64 {
        WIDTHS_128.unpack(self.0).3
    }

    /// The packed word.
    pub const fn word(self) -> u128 {
        self.0
    }

    /// The same key on 64 bits, when every part fits there.
    pub fn try_narrow(self) -> Result<CellKey64, EcsError> {
        let (level, x, y, z) = WIDTHS_128.unpack(self.0);
        CellKey64::new(level, x, y, z)
    }

    /// The level and the coordinates, as the reflection carries them.
    pub fn to_coords(self) -> CellCoords {
        let (level, x, y, z) = WIDTHS_128.unpack(self.0);
        CellCoords { level, x, y, z }
    }

    /// The key of `coords`, checked.
    pub fn from_coords(coords: CellCoords) -> Result<Self, EcsError> {
        Self::new(coords.level, coords.x, coords.y, coords.z)
    }

    /// Writes the text form `L<level>:<x>,<y>,<z>` at the start of `out`; returns its length.
    pub fn write_text(self, out: &mut CellKeyText) -> usize {
        self.to_coords().write_text(out)
    }

    /// Reads the text form, strictly; a part out of its bits is refused.
    pub fn parse(text: &str) -> Result<Self, EcsError> {
        Self::from_coords(CellCoords::parse(text)?)
    }

    /// The word folded on 64 bits by one block of the generator of the engine
    /// (`t3dd_math::draw::block`), every bit of the key mixed into every bit of the fold, so
    /// that two keys whose fields differ never cross into one fold the way the halves of an
    /// exclusive or would: the fingerprint of the cell in the identity of a generated object,
    /// the same width as the key of 64 bits.
    pub fn folded(self) -> u64 {
        let block: [u32; draw::BLOCK_WORDS] = draw::block(FOLD_KEY, self.0);
        let [low, high, ..] = block;
        u64::from(low) | (u64::from(high) << 32)
    }
}

impl GroupKey for CellKey64 {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

impl GroupKey for CellKey128 {
    fn group_value(&self) -> u128 {
        self.0
    }
}

impl fmt::Display for CellKey64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.to_coords(), f)
    }
}

impl fmt::Debug for CellKey64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CellKey64({self})")
    }
}

impl fmt::Display for CellKey128 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.to_coords(), f)
    }
}

impl fmt::Debug for CellKey128 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CellKey128({self})")
    }
}

/// Fixed (format): the key of the block that folds a key of 128 bits, a constant of the
/// identities generated under `cell-key-128`, never of the machine; changing it changes them
/// all.
const FOLD_KEY: u64 = 0;

/// The fingerprint of the cell `cell` in the identity of a generated object: its word, on 64
/// bits.
#[cfg(not(feature = "cell-key-128"))]
pub(crate) fn cell_fingerprint(cell: CellKey) -> u64 {
    cell.word()
}

/// The fingerprint of the cell `cell` in the identity of a generated object: its word folded
/// on 64 bits.
#[cfg(feature = "cell-key-128")]
pub(crate) fn cell_fingerprint(cell: CellKey) -> u64 {
    // The marker of the option, read by its code: in the binary if and only if this code is.
    core::hint::black_box(CELL_KEY_128_MARKER);
    cell.folded()
}

/// The marker of the option `cell-key-128`.
#[cfg(feature = "cell-key-128")]
const CELL_KEY_128_MARKER: &str = "t3dd-option:t3dd_ecs:cell-key-128";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_mixes_the_fields() -> Result<(), EcsError> {
        // By exclusive or of the halves, these two keys fold to the same word: the bit of x
        // in the low half meets the bit of z in the high one.
        let first = CellKey128::new(0, 0, 0, 0)?;
        let second = CellKey128::new(0, 1, 0, 65_536)?;
        assert_ne!(first.folded(), second.folded());
        assert_eq!(first.folded(), CellKey128::new(0, 0, 0, 0)?.folded());
        Ok(())
    }

    #[test]
    fn parts_round_trip_at_their_bounds() -> Result<(), EcsError> {
        for (level, x, y, z) in [
            (0, 0, 0, 0),
            (63, -(1 << 19), -(1 << 17), -(1 << 19)),
            (63, (1 << 19) - 1, (1 << 17) - 1, (1 << 19) - 1),
            (3, 12, -4, 0),
        ] {
            let key = CellKey64::new(level, x, y, z)?;
            assert_eq!((key.level(), key.x(), key.y(), key.z()), (level, x, y, z));
            let wide = key.widen();
            assert_eq!(
                (wide.level(), wide.x(), wide.y(), wide.z()),
                (level, x, y, z)
            );
            assert_eq!(wide.try_narrow()?, key);
        }
        assert!(matches!(
            CellKey64::new(64, 0, 0, 0),
            Err(EcsError::CellKeyOutOfRange {
                part: CellKeyPart::Level,
                ..
            })
        ));
        assert!(matches!(
            CellKey64::new(0, 1 << 19, 0, 0),
            Err(EcsError::CellKeyOutOfRange {
                part: CellKeyPart::X,
                ..
            })
        ));
        assert!(matches!(
            CellKey64::new(0, 0, -(1 << 17) - 1, 0),
            Err(EcsError::CellKeyOutOfRange {
                part: CellKeyPart::Y,
                ..
            })
        ));
        let far = CellKey128::new(255, 1 << 30, 0, 0)?;
        assert!(matches!(
            far.try_narrow(),
            Err(EcsError::CellKeyOutOfRange { .. })
        ));
        Ok(())
    }
}
