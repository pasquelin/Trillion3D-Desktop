//! A small font of dots, 5 wide and 7 high, drawn on the processor: digits, capital letters and a
//! few signs: what the text draws when no font of the system can be read.
//!
//! Each glyph is seven rows, top first; in a row, bit 4 is the leftmost dot. A sign the font does
//! not have is drawn as `?`.
//!
//! A small letter is drawn as its capital; the sign of times, `×`, is a small cross, for a size
//! (`2560×1600`).

use crate::canvas::{Canvas, Pixel};

/// Fixed (format): the dots of a glyph across.
pub const GLYPH_WIDTH: i64 = 5;

/// Fixed (format): the dots of a glyph down.
pub const GLYPH_HEIGHT: i64 = 7;

/// The dots from one glyph to the next: its width and one dot of space (a sum of constants).
pub const ADVANCE: i64 = GLYPH_WIDTH + 1;

/// Fixed (format): the bit of the leftmost dot of a row.
const LEFT_BIT: u8 = 1 << (GLYPH_WIDTH - 1);

/// Fixed (format): the rows of a glyph, top first, as many as its dots down.
const GLYPH_ROWS: usize = 7;

/// Fixed (format): the sign of times, the one sign of the font outside ASCII.
const TIMES_SIGN: char = '×';

/// Fixed (format): the glyph of the sign of times, a small cross.
const TIMES: [u8; GLYPH_ROWS] = [0, 0, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001];

/// Fixed (format): the signs of ASCII, as many as its codes.
const ASCII_CODES: usize = 128;

/// Fixed (format): the font of dots, data of a drawing as the outlines of the icons are
/// (docs/design/editeur.md §9, « Constantes gardées en dur »): each sign of ASCII it has and its
/// seven rows, top first; in a row, bit 4 is the leftmost dot.
const GLYPHS: &[(char, [u8; GLYPH_ROWS])] = &[
    (
        '0',
        [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
    ),
    (
        '1',
        [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
    ),
    (
        '2',
        [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
    ),
    (
        '3',
        [
            0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
        ],
    ),
    (
        '4',
        [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
    ),
    (
        '5',
        [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
    ),
    (
        '6',
        [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        '7',
        [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
    ),
    (
        '8',
        [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        '9',
        [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
    ),
    (
        'A',
        [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'B',
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
    ),
    (
        'C',
        [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
    ),
    (
        'D',
        [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
    ),
    (
        'E',
        [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
    ),
    (
        'F',
        [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
    ),
    (
        'G',
        [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
    ),
    (
        'H',
        [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'I',
        [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
    ),
    (
        'J',
        [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
    ),
    (
        'K',
        [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
    ),
    (
        'L',
        [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
    ),
    (
        'M',
        [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'N',
        [
            0b10001, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001,
        ],
    ),
    (
        'O',
        [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        'P',
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
    ),
    (
        'Q',
        [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
    ),
    (
        'R',
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
    ),
    (
        'S',
        [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
    ),
    (
        'T',
        [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
    ),
    (
        'U',
        [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        'V',
        [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
    ),
    (
        'W',
        [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010,
        ],
    ),
    (
        'X',
        [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
    ),
    (
        'Y',
        [
            0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100,
        ],
    ),
    (
        'Z',
        [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
    ),
    (' ', [0; 7]),
    ('.', [0, 0, 0, 0, 0, 0b01100, 0b01100]),
    (',', [0, 0, 0, 0, 0b01100, 0b00100, 0b01000]),
    (':', [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0]),
    ('-', [0, 0, 0, 0b11111, 0, 0, 0]),
    ('+', [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0]),
    ('=', [0, 0, 0b11111, 0, 0b11111, 0, 0]),
    (
        '/',
        [
            0b00001, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b10000,
        ],
    ),
    ('|', [0b00100; 7]),
    (
        '(',
        [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
    ),
    (
        ')',
        [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
    ),
    (
        '[',
        [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
    ),
    (
        ']',
        [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
    ),
    (
        '%',
        [
            0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011,
        ],
    ),
];

/// Fixed (format): the glyph of a sign the font does not have: `?`.
const UNKNOWN: [u8; GLYPH_ROWS] = [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100];

/// The glyphs of the font by the code of their sign, made once when compiled: the glyph of `?`
/// where the font has none. A sign of [`GLYPHS`] outside ASCII does not compile.
const BY_CODE: [[u8; GLYPH_ROWS]; ASCII_CODES] = {
    let mut table = [UNKNOWN; ASCII_CODES];
    let mut index = 0;
    while index < GLYPHS.len() {
        let (sign, rows) = GLYPHS[index];
        assert!(sign.is_ascii(), "the font of dots holds signs of ASCII");
        table[sign as usize] = rows;
        index += 1;
    }
    table
};

/// The glyph of `character`: a small letter drawn as its capital, `?` for a sign the font does
/// not have. Read in a table by its code, never searched.
fn glyph(character: char) -> [u8; GLYPH_ROWS] {
    if character == TIMES_SIGN {
        return TIMES;
    }
    if !character.is_ascii() {
        return UNKNOWN;
    }
    BY_CODE[usize::from(character.to_ascii_uppercase() as u8)]
}

/// The width of `text`, in dots.
pub fn width_in_dots(text: &str) -> i64 {
    let count = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
    (count * ADVANCE - 1).max(0)
}

/// Draws `text` on `canvas`, its top left corner at `x`, `y`, each dot a square of `dot` pixels.
/// What falls outside the canvas is not drawn. No allocation.
pub fn draw(canvas: &mut Canvas, x: i64, y: i64, dot: i64, color: Pixel, text: &str) {
    let mut left = x;
    for character in text.chars() {
        for (row, bits) in (0..).zip(glyph(character)) {
            for column in 0..GLYPH_WIDTH {
                if bits & (LEFT_BIT >> column) != 0 {
                    canvas.fill(left + column * dot, y + row * dot, dot, dot, color);
                }
            }
        }
        left += ADVANCE * dot;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;

    const INK: Pixel = rgb(255, 255, 255);

    fn lit(canvas: &Canvas) -> usize {
        canvas
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| **pixel == INK)
            .count()
    }

    #[test]
    fn every_glyph_fits_its_width() {
        for character in "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ× .,:-+=/|()%?".chars() {
            assert!(glyph(character).iter().all(|row| *row < 1 << GLYPH_WIDTH));
        }
    }

    #[test]
    fn every_sign_of_the_font_is_read_by_its_code() {
        for (sign, rows) in GLYPHS {
            assert_eq!(glyph(*sign), *rows, "{sign}");
        }
        assert_eq!(glyph('×'), TIMES);
        for other in ['é', '\u{7f}', '\0', '\u{10ffff}'] {
            assert_eq!(glyph(other), UNKNOWN, "{other:?}");
        }
    }

    #[test]
    fn small_letters_are_capitals_and_unknown_signs_are_asked() {
        assert_eq!(glyph('a'), glyph('A'));
        assert_eq!(glyph('x'), glyph('X'));
        assert_ne!(glyph('×'), glyph('X'));
        assert_eq!(glyph('#'), glyph('?'));
    }

    #[test]
    fn text_is_drawn_at_its_scale() {
        let mut canvas = Canvas::with_capacity(100 * 20);
        canvas.resize(100, 20);
        draw(&mut canvas, 0, 0, 1, INK, "I");
        // The glyph of `I`: 3 + 1 * 5 + 3 dots.
        assert_eq!(lit(&canvas), 11);
        let mut canvas = Canvas::with_capacity(100 * 20);
        canvas.resize(100, 20);
        draw(&mut canvas, 0, 0, 2, INK, "I");
        assert_eq!(lit(&canvas), 44, "each dot is two pixels by two");
        assert_eq!(width_in_dots("AB"), 11);
        assert_eq!(width_in_dots(""), 0);
    }
}
