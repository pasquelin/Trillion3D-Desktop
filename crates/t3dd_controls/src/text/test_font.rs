//! A font made by the tests, so that what they prove does not depend on the fonts of the machine:
//! each of its letters is a box of a width of its own, its digits have a second set at one width
//! (the feature `tnum`), and it has no other letter.

/// Fixed (test): the units of the square of a letter.
const UNITS: u16 = 1000;
/// Fixed (test): the advance of the first glyph; each next one is [`ADVANCE_STEP`] wider.
const ADVANCE: u16 = 300;
/// Fixed (test): what a glyph is wider than the one before it.
const ADVANCE_STEP: u16 = 8;
/// Fixed (test): the advance of every digit of the set at one width.
const TABULAR_ADVANCE: u16 = 640;
/// Fixed (test): the air at each side of a box.
const SIDE: u16 = 50;
/// Fixed (test): the height of a box.
const HEIGHT: u16 = 700;

/// A table of a font being written, its numbers from the most to the least significant byte.
#[derive(Default)]
struct Table(Vec<u8>);

impl Table {
    fn u16s(mut self, values: &[u16]) -> Self {
        for value in values {
            self.0.extend(value.to_be_bytes());
        }
        self
    }

    fn u32s(mut self, values: &[u32]) -> Self {
        for value in values {
            self.0.extend(value.to_be_bytes());
        }
        self
    }
}

/// A count or an offset of the font, which its tables hold in 16 bits.
fn short(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

/// A count or an offset of the font, which its tables hold in 32 bits.
fn long(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// The bytes of the file of a font of the family `family` that has the letters of `letters` (each
/// counted once) and no other.
pub(super) fn font_of(family: &str, letters: &str) -> Vec<u8> {
    let mut letters: Vec<char> = letters.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let digits: Vec<usize> = (0..letters.len())
        .filter(|at| letters[*at].is_ascii_digit())
        .collect();
    // The box of a letter lacking, then the letters, then the digits at one width.
    let mut advances: Vec<u16> = (0..=letters.len())
        .map(|glyph| ADVANCE + ADVANCE_STEP * short(glyph))
        .collect();
    advances.extend(digits.iter().map(|_| TABULAR_ADVANCE));
    let count = short(advances.len());

    let mut glyf = Table::default();
    let mut loca = Table::default().u32s(&[0]);
    let mut hmtx = Table::default();
    for (glyph, advance) in advances.iter().enumerate() {
        let empty = glyph > 0 && letters.get(glyph - 1).is_some_and(|letter| *letter == ' ');
        if !empty {
            let width = advance - 2 * SIDE;
            glyf = glyf
                // One outline, its bounds, its last point, no instruction.
                .u16s(&[1, SIDE, 0, SIDE + width, HEIGHT, 3, 0]);
            // Four points on the outline, then their steps across and up.
            glyf.0.extend([1; 4]);
            glyf = glyf
                .u16s(&[SIDE, 0, width, 0])
                .u16s(&[0, HEIGHT, 0, HEIGHT.wrapping_neg()]);
        }
        loca = loca.u32s(&[long(glyf.0.len())]);
        hmtx = hmtx.u16s(&[*advance, SIDE]);
    }

    let mut cmap = Table::default()
        .u16s(&[0, 1, 3, 10])
        .u32s(&[12])
        .u16s(&[12, 0])
        .u32s(&[long(16 + 12 * letters.len()), 0, long(letters.len())]);
    for (at, letter) in letters.iter().enumerate() {
        let number = u32::from(*letter);
        cmap = cmap.u32s(&[number, number, long(at + 1)]);
    }

    let widest = advances.iter().copied().max().unwrap_or(ADVANCE);
    let descent = (UNITS / 5).wrapping_neg();
    let head = Table::default()
        .u32s(&[0x0001_0000, 0x0001_0000, 0, 0x5F0F_3CF5])
        .u16s(&[0, UNITS])
        .u32s(&[0; 4])
        .u16s(&[0, 0, widest, HEIGHT, 0, 8, 2, 1, 0]);
    let hhea = Table::default()
        .u32s(&[0x0001_0000])
        .u16s(&[UNITS - UNITS / 5, descent, 0, widest, SIDE, SIDE, widest])
        .u16s(&[1, 0, 0, 0, 0, 0, 0, 0, count]);
    let maxp = Table::default()
        .u32s(&[0x0001_0000])
        .u16s(&[count, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);

    let tables = [
        (*b"GSUB", tabular_digits(&digits, letters.len())),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", names(family)),
    ];
    let mut directory = Table::default()
        .u32s(&[0x0001_0000])
        .u16s(&[short(tables.len()), 0, 0, 0]);
    let start = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, table) in tables {
        directory.0.extend(tag);
        directory = directory.u32s(&[0, long(start + body.len()), long(table.0.len())]);
        body.extend(table.0);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    directory.0.extend(body);
    directory.0
}

/// The names of the font: its family, its whole name and its name for a printer, all `family`.
fn names(family: &str) -> Table {
    let text: Vec<u16> = family.encode_utf16().collect();
    let length = short(2 * text.len());
    let kinds = [1, 4, 6];
    let mut table = Table::default().u16s(&[0, short(kinds.len()), short(6 + 12 * kinds.len())]);
    for kind in kinds {
        table = table.u16s(&[3, 1, 0x0409, kind, length, 0]);
    }
    table.u16s(&text)
}

/// The feature `tnum`: the digits whose places among the `letters` letters are `digits` give way to
/// those at one width, which follow the letters.
fn tabular_digits(digits: &[usize], letters: usize) -> Table {
    let from: Vec<u16> = digits.iter().map(|at| short(at + 1)).collect();
    let to: Vec<u16> = (0..digits.len())
        .map(|rank| short(letters + 1 + rank))
        .collect();
    let mut table = Table::default().u16s(&[1, 0, 10, 36, 50]);
    // The scripts: the default one and Devanagari, which the shaping orders by its own rules only in
    // a font that names it. The two share one table, whose only language takes the feature 0.
    table = table.u16s(&[2]);
    for script in [*b"DFLT", *b"dev2"] {
        table.0.extend(script);
        table = table.u16s(&[14]);
    }
    table = table.u16s(&[4, 0, 0, 0xFFFF, 1, 0]);
    // The features: `tnum`, by the lookup 0.
    table = table.u16s(&[1]);
    table.0.extend(*b"tnum");
    table = table.u16s(&[8, 0, 1, 0]);
    // The lookups: one glyph for another, by the list of those replaced.
    let replaced = 6 + 2 * to.len();
    table
        .u16s(&[1, 4, 1, 0, 1, 8])
        .u16s(&[2, short(replaced), short(to.len())])
        .u16s(&to)
        .u16s(&[1, short(from.len())])
        .u16s(&from)
}
