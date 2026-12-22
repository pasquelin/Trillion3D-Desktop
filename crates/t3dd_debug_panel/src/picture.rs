//! The picture of the panel: its lines written in light letters on a dark ground, opaque, so that it
//! reads the same over any image.

use t3dd_gpu::{EXTENT_AXES, TextureFormat};

use crate::font::{LETTER_DOTS, is_drawn, rows_of};
use crate::lines::{COLUMNS, NAME_COLUMNS, ROWS};

/// Fixed (look): the red, the green and the blue of the ground, of the figures, and of the names and
/// the note: the figures stand out, all read over the ground.
const GROUND: [u8; 3] = [14, 16, 20];
const FIGURE: [u8; 3] = [240, 244, 248];
const NAME: [u8; 3] = [150, 168, 186];

/// Fixed (look): the dots between two letters, between two lines, and around them all.
const LETTER_GAP: u32 = 1;
const LINE_GAP: u32 = 3;
const BORDER: u32 = 4;

/// Fixed (format): the bytes of a texel of the formats of a window of the standard range.
const TEXEL: usize = 4;

/// The dots of the panel, across and down.
const DOTS: [u32; EXTENT_AXES] = [
    2 * BORDER + COLUMNS * (LETTER_DOTS[0] + LETTER_GAP) - LETTER_GAP,
    2 * BORDER + ROWS * (LETTER_DOTS[1] + LINE_GAP) - LINE_GAP,
];

/// The size of the panel whose dots are `dot` pixels wide.
pub(crate) const fn extent_of(dot: u32) -> [u32; EXTENT_AXES] {
    [DOTS[0].saturating_mul(dot), DOTS[1].saturating_mul(dot)]
}

/// Whether a panel is drawn in `format`: the formats of a window of the standard range.
pub(crate) const fn draws_in(format: TextureFormat) -> bool {
    matches!(
        format,
        TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm
    )
}

/// The colour of the dot `[x, y]` of the panel that shows `lines`.
fn colour_at(lines: &[String], [x, y]: [u32; 2]) -> [u8; 3] {
    let drawn = || {
        let (x, y) = (x.checked_sub(BORDER)?, y.checked_sub(BORDER)?);
        let [wide, high] = [LETTER_DOTS[0] + LETTER_GAP, LETTER_DOTS[1] + LINE_GAP];
        let (row, column) = (y / high, x / wide);
        // Every letter the panel writes takes one byte.
        let line = lines.get(usize::try_from(row).ok()?)?;
        let letter = *line.as_bytes().get(usize::try_from(column).ok()?)?;
        let bits = *rows_of(char::from(letter)).get(usize::try_from(y % high).ok()?)?;
        let name = usize::try_from(column).ok()? < NAME_COLUMNS || row + 1 == ROWS;
        (column < COLUMNS && is_drawn(bits, x % wide)).then_some(if name { NAME } else { FIGURE })
    };
    drawn().unwrap_or(GROUND)
}

/// The texels of the panel that shows `lines`, in `format`, its dots `dot` pixels wide, each row
/// taking `row_bytes`. Off the image.
pub(crate) fn texels_of(
    lines: &[String],
    format: TextureFormat,
    dot: u32,
    row_bytes: u32,
) -> Vec<u8> {
    let [across, down] = DOTS;
    let row_bytes = usize::try_from(row_bytes).unwrap_or(0);
    let dot = usize::try_from(dot).unwrap_or(1);
    let mut texels = Vec::new();
    let mut row = Vec::new();
    for y in 0..down {
        row.clear();
        for x in 0..across {
            let [red, green, blue] = colour_at(lines, [x, y]);
            let texel: [u8; TEXEL] = if matches!(format, TextureFormat::Bgra8Unorm) {
                [blue, green, red, u8::MAX]
            } else {
                [red, green, blue, u8::MAX]
            };
            for _ in 0..dot {
                row.extend_from_slice(&texel);
            }
        }
        // The end of a row is never read; a row is never cut.
        row.resize(row.len().max(row_bytes), 0);
        for _ in 0..dot {
            texels.extend_from_slice(&row);
        }
    }
    texels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour of the texel `[x, y]` of `texels`, of a panel of dots of `dot` pixels.
    fn texel(texels: &[u8], [x, y]: [u32; 2], dot: u32) -> [u8; TEXEL] {
        let at = usize::try_from(y * extent_of(dot)[0] + x).unwrap_or(0) * TEXEL;
        core::array::from_fn(|part| texels[at + part])
    }

    /// The letter `L` of the first line: its left stroke drawn, its right side not; the same picture
    /// at each size of dot, and the red and the blue in their place. Faults seen failing: the size of
    /// a dot not applied down; no swap of the red and the blue.
    #[test]
    fn a_letter_is_drawn_at_its_place() {
        let lines = [String::from("L")];
        for dot in [1, 3] {
            for (format, red) in [
                (TextureFormat::Rgba8Unorm, 0),
                (TextureFormat::Bgra8Unorm, 2),
            ] {
                let texels = texels_of(&lines, format, dot, 0);
                let [width, height] = extent_of(dot);
                assert_eq!(texels.len(), (width * height) as usize * TEXEL);
                let at = |x: u32, y: u32| texel(&texels, [x * dot, y * dot], dot);
                let stroke = at(BORDER, BORDER);
                assert_eq!((stroke[red], stroke[2 - red]), (NAME[0], NAME[2]));
                assert_eq!(at(BORDER + 1, BORDER)[red], GROUND[0]);
                assert_eq!(at(BORDER + 4, BORDER + 6)[red], NAME[0], "its foot");
                assert_eq!(at(0, 0)[3], u8::MAX, "opaque");
            }
        }
    }

    /// The letters stand out of the ground by the ratio of contrast of a text of WCAG 2.2 (4.5).
    #[test]
    fn the_letters_contrast_with_the_ground() {
        let light = |colour: [u8; 3]| {
            let [red, green, blue] = colour.map(|part| {
                let part = f64::from(part) / 255.0;
                if part <= 0.040_45 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * red + 0.7152 * green + 0.0722 * blue
        };
        for colour in [NAME, FIGURE] {
            let ratio = (light(colour) + 0.05) / (light(GROUND) + 0.05);
            assert!(ratio >= 4.5, "{ratio}");
        }
    }
}
