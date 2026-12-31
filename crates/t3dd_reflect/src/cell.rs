//! The value of the kind `cell_key`: a level and three signed coordinates, and its text
//! form `L<level>:<x>,<y>,<z>` (`L3:12,-4,0`), the same in a document, a command and a log.
//! The key of the world (`CellKey`, packed in one word whose width the game chooses) turns
//! into and from it; the bits it holds are checked there.

use core::fmt;

use t3dd_base::{
    DECIMAL_64_BYTES, read_signed_decimal, read_unsigned_decimal, write_signed_decimal,
    write_unsigned_decimal,
};

use crate::error::ReflectError;

/// What precedes the level in the text form.
const LEVEL_MARK: u8 = b'L';
/// What follows the level.
const LEVEL_END: u8 = b':';
/// What separates two coordinates.
const COORDINATE_SEPARATOR: u8 = b',';

/// Fixed (format): the most bytes of the decimal form of a level, a `u8`.
const LEVEL_DIGITS: usize = u8::MAX.ilog10() as usize + 1;
/// Fixed (structure): the coordinates of a cell, `x`, `y` and `z`, each a field of
/// [`CellCoords`].
const CELL_COORDINATES: usize = 3;
/// The longest text form: the mark, the level, its end, the coordinates and a separator
/// between two of them.
pub const CELL_COORDS_TEXT_BYTES: usize =
    1 + LEVEL_DIGITS + 1 + CELL_COORDINATES * DECIMAL_64_BYTES + (CELL_COORDINATES - 1);

/// The level and the coordinates of a cell, carried by the kind `cell_key`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct CellCoords {
    /// The level of nesting.
    pub level: u8,
    /// The coordinate along x.
    pub x: i64,
    /// The coordinate along y.
    pub y: i64,
    /// The coordinate along z.
    pub z: i64,
}

impl CellCoords {
    /// Writes the text form at the start of `out`; returns its length in bytes.
    pub fn write_text(self, out: &mut [u8; CELL_COORDS_TEXT_BYTES]) -> usize {
        // Each part written in place: the buffer holds the longest form.
        out[0] = LEVEL_MARK;
        let mut len = 1;
        len += write_unsigned_decimal(u64::from(self.level), &mut out[len..]);
        out[len] = LEVEL_END;
        len += 1;
        for (at, coordinate) in [self.x, self.y, self.z].into_iter().enumerate() {
            if at > 0 {
                out[len] = COORDINATE_SEPARATOR;
                len += 1;
            }
            len += write_signed_decimal(coordinate, &mut out[len..]);
        }
        len
    }

    /// Reads the text form, strictly: canonical decimals, no blank, no `+`, no `-0`.
    pub fn parse(text: &str) -> Result<Self, ReflectError> {
        let rest = text
            .strip_prefix(char::from(LEVEL_MARK))
            .ok_or(ReflectError::TextInvalid)?;
        let (level, coordinates) = rest
            .split_once(char::from(LEVEL_END))
            .ok_or(ReflectError::TextInvalid)?;
        let level = read_unsigned_decimal(level)
            .and_then(|level| u8::try_from(level).ok())
            .ok_or(ReflectError::TextInvalid)?;
        let mut parts = coordinates.split(char::from(COORDINATE_SEPARATOR));
        let mut next = || {
            parts
                .next()
                .and_then(read_signed_decimal)
                .ok_or(ReflectError::TextInvalid)
        };
        let (x, y, z) = (next()?, next()?, next()?);
        if parts.next().is_some() {
            return Err(ReflectError::TextInvalid);
        }
        Ok(Self { level, x, y, z })
    }
}

impl fmt::Display for CellCoords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; CELL_COORDS_TEXT_BYTES];
        let len = self.write_text(&mut out);
        f.write_str(core::str::from_utf8(&out[..len]).map_err(|_| fmt::Error)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_has_its_count_of_coordinates() {
        // Every field named, none left out: a coordinate added or removed stops the compilation.
        let CellCoords { level: _, x, y, z } = CellCoords::default();
        assert_eq!([x, y, z].len(), CELL_COORDINATES);
    }

    #[test]
    fn cell_coords_text_round_trips() -> Result<(), ReflectError> {
        let cell = CellCoords {
            level: 3,
            x: 12,
            y: -4,
            z: 0,
        };
        assert_eq!(cell.to_string(), "L3:12,-4,0");
        assert_eq!(CellCoords::parse("L3:12,-4,0")?, cell);
        let widest = CellCoords {
            level: u8::MAX,
            x: i64::MIN,
            y: i64::MIN,
            z: i64::MIN,
        };
        let text = widest.to_string();
        assert_eq!(text.len(), CELL_COORDS_TEXT_BYTES);
        assert_eq!(CellCoords::parse(&text)?, widest);
        for refused in [
            "",
            "3:1,2,3",
            "L3:1,2",
            "L3:1,2,3,4",
            "L256:1,2,3",
            "L3:+1,2,3",
            "L3:01,2,3",
            "L3:-0,2,3",
            "L3: 1,2,3",
            "l3:1,2,3",
            "L3:1,,3",
            "L-1:1,2,3",
        ] {
            assert_eq!(
                CellCoords::parse(refused),
                Err(ReflectError::TextInvalid),
                "{refused}"
            );
        }
        Ok(())
    }
}
