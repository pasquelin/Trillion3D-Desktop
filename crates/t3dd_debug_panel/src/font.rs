//! The letters of the panel: a font of 5 by 7 dots drawn for it, capitals, digits and a few signs.
//! The one text the engine draws is that of the editor, through its interface: a game has none. This panel works without a shader, without a file and without the text of the editor.

/// Fixed (format): the rows of dots of a letter.
const LETTER_ROWS: usize = 7;
/// Fixed (format): the dots of a letter, across and down.
pub(crate) const LETTER_DOTS: [u32; 2] = [5, 7];

/// Fixed (format): the rows of a letter, a byte each.
type Rows = [u8; LETTER_ROWS];

/// Fixed (format): the drawing of each letter: its rows from the top, the leftmost dot in the highest of
/// their five bits.
const LETTERS: &[(char, Rows)] = &[
    (
        ',',
        [
            0b0_0000, 0b0_0000, 0b0_0000, 0b0_0000, 0b0_1100, 0b0_0100, 0b0_1000,
        ],
    ),
    (
        '-',
        [
            0b0_0000, 0b0_0000, 0b0_0000, 0b1_1111, 0b0_0000, 0b0_0000, 0b0_0000,
        ],
    ),
    (
        '.',
        [
            0b0_0000, 0b0_0000, 0b0_0000, 0b0_0000, 0b0_0000, 0b0_1100, 0b0_1100,
        ],
    ),
    (
        '/',
        [
            0b0_0001, 0b0_0001, 0b0_0010, 0b0_0100, 0b0_1000, 0b1_0000, 0b1_0000,
        ],
    ),
    (
        '0',
        [
            0b0_1110, 0b1_0001, 0b1_0011, 0b1_0101, 0b1_1001, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        '1',
        [
            0b0_0100, 0b0_1100, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_1110,
        ],
    ),
    (
        '2',
        [
            0b0_1110, 0b1_0001, 0b0_0001, 0b0_0110, 0b0_1000, 0b1_0000, 0b1_1111,
        ],
    ),
    (
        '3',
        [
            0b1_1110, 0b0_0001, 0b0_0001, 0b0_1110, 0b0_0001, 0b0_0001, 0b1_1110,
        ],
    ),
    (
        '4',
        [
            0b0_0010, 0b0_0110, 0b0_1010, 0b1_0010, 0b1_1111, 0b0_0010, 0b0_0010,
        ],
    ),
    (
        '5',
        [
            0b1_1111, 0b1_0000, 0b1_1110, 0b0_0001, 0b0_0001, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        '6',
        [
            0b0_1110, 0b1_0000, 0b1_0000, 0b1_1110, 0b1_0001, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        '7',
        [
            0b1_1111, 0b0_0001, 0b0_0010, 0b0_0100, 0b0_1000, 0b0_1000, 0b0_1000,
        ],
    ),
    (
        '8',
        [
            0b0_1110, 0b1_0001, 0b1_0001, 0b0_1110, 0b1_0001, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        '9',
        [
            0b0_1110, 0b1_0001, 0b1_0001, 0b0_1111, 0b0_0001, 0b0_0001, 0b0_1110,
        ],
    ),
    (
        ':',
        [
            0b0_0000, 0b0_1100, 0b0_1100, 0b0_0000, 0b0_1100, 0b0_1100, 0b0_0000,
        ],
    ),
    (
        'A',
        [
            0b0_1110, 0b1_0001, 0b1_0001, 0b1_1111, 0b1_0001, 0b1_0001, 0b1_0001,
        ],
    ),
    (
        'B',
        [
            0b1_1110, 0b1_0001, 0b1_0001, 0b1_1110, 0b1_0001, 0b1_0001, 0b1_1110,
        ],
    ),
    (
        'C',
        [
            0b0_1110, 0b1_0001, 0b1_0000, 0b1_0000, 0b1_0000, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        'D',
        [
            0b1_1110, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_1110,
        ],
    ),
    (
        'E',
        [
            0b1_1111, 0b1_0000, 0b1_0000, 0b1_1110, 0b1_0000, 0b1_0000, 0b1_1111,
        ],
    ),
    (
        'F',
        [
            0b1_1111, 0b1_0000, 0b1_0000, 0b1_1110, 0b1_0000, 0b1_0000, 0b1_0000,
        ],
    ),
    (
        'G',
        [
            0b0_1110, 0b1_0001, 0b1_0000, 0b1_0111, 0b1_0001, 0b1_0001, 0b0_1111,
        ],
    ),
    (
        'H',
        [
            0b1_0001, 0b1_0001, 0b1_0001, 0b1_1111, 0b1_0001, 0b1_0001, 0b1_0001,
        ],
    ),
    (
        'I',
        [
            0b0_1110, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_1110,
        ],
    ),
    (
        'J',
        [
            0b0_0111, 0b0_0010, 0b0_0010, 0b0_0010, 0b0_0010, 0b1_0010, 0b0_1100,
        ],
    ),
    (
        'K',
        [
            0b1_0001, 0b1_0010, 0b1_0100, 0b1_1000, 0b1_0100, 0b1_0010, 0b1_0001,
        ],
    ),
    (
        'L',
        [
            0b1_0000, 0b1_0000, 0b1_0000, 0b1_0000, 0b1_0000, 0b1_0000, 0b1_1111,
        ],
    ),
    (
        'M',
        [
            0b1_0001, 0b1_1011, 0b1_0101, 0b1_0101, 0b1_0001, 0b1_0001, 0b1_0001,
        ],
    ),
    (
        'N',
        [
            0b1_0001, 0b1_1001, 0b1_0101, 0b1_0011, 0b1_0001, 0b1_0001, 0b1_0001,
        ],
    ),
    (
        'O',
        [
            0b0_1110, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        'P',
        [
            0b1_1110, 0b1_0001, 0b1_0001, 0b1_1110, 0b1_0000, 0b1_0000, 0b1_0000,
        ],
    ),
    (
        'Q',
        [
            0b0_1110, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0101, 0b1_0010, 0b0_1101,
        ],
    ),
    (
        'R',
        [
            0b1_1110, 0b1_0001, 0b1_0001, 0b1_1110, 0b1_0100, 0b1_0010, 0b1_0001,
        ],
    ),
    (
        'S',
        [
            0b0_1111, 0b1_0000, 0b1_0000, 0b0_1110, 0b0_0001, 0b0_0001, 0b1_1110,
        ],
    ),
    (
        'T',
        [
            0b1_1111, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100,
        ],
    ),
    (
        'U',
        [
            0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b0_1110,
        ],
    ),
    (
        'V',
        [
            0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b1_0001, 0b0_1010, 0b0_0100,
        ],
    ),
    (
        'W',
        [
            0b1_0001, 0b1_0001, 0b1_0001, 0b1_0101, 0b1_0101, 0b1_1011, 0b1_0001,
        ],
    ),
    (
        'X',
        [
            0b1_0001, 0b1_0001, 0b0_1010, 0b0_0100, 0b0_1010, 0b1_0001, 0b1_0001,
        ],
    ),
    (
        'Y',
        [
            0b1_0001, 0b1_0001, 0b0_1010, 0b0_0100, 0b0_0100, 0b0_0100, 0b0_0100,
        ],
    ),
    (
        'Z',
        [
            0b1_1111, 0b0_0001, 0b0_0010, 0b0_0100, 0b0_1000, 0b1_0000, 0b1_1111,
        ],
    ),
];

/// The rows of `letter`; a letter the font does not hold is blank.
pub(crate) fn rows_of(letter: char) -> Rows {
    LETTERS
        .iter()
        .find(|(drawn, _)| *drawn == letter)
        .map_or(Rows::default(), |(_, rows)| *rows)
}

/// Whether the dot of `row`, `across` from the left, is drawn.
pub(crate) const fn is_drawn(row: u8, across: u32) -> bool {
    let last = LETTER_DOTS[0] - 1;
    across <= last && (row >> (last - across)) & 1 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter a line may write is drawn, and no two are the same. Fault seen failing: the
    /// digit 8 written as the letter B.
    #[test]
    fn every_letter_is_drawn_and_apart() {
        let letters: Vec<char> = ('A'..='Z')
            .chain('0'..='9')
            .chain(".,-/:".chars())
            .collect();
        for (at, one) in letters.iter().enumerate() {
            assert_ne!(rows_of(*one), Rows::default(), "{one}");
            for other in &letters[at + 1..] {
                assert_ne!(rows_of(*one), rows_of(*other), "{one} and {other}");
            }
        }
        assert_eq!(rows_of(' '), Rows::default());
    }

    #[test]
    fn the_leftmost_dot_is_the_highest_bit() {
        let [top, ..] = rows_of('L');
        assert!(is_drawn(top, 0) && !is_drawn(top, 1) && !is_drawn(top, 5));
    }
}
