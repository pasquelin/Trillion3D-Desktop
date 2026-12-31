//! The direct line: the readouts that change at every image (the images a second, the place of
//! the camera, a value being dragged) are drawn glyph by glyph, each character's glyph and advance
//! taken from a table filled once from Parley, with no new layout and no allocation. Each
//! character is drawn alone, by its own advance: digits (at one width, by the feature `tnum`
//! applied when the table is filled), signs, separators, spaces and the ASCII letters (of units,
//! axes, hexadecimal colors), with no kerning and no ligature between neighbours. A text with any
//! other character goes through the layout of Parley.

use std::collections::HashMap;

use parley::fontique::Blob;

use super::glyphs::MAX_COORDS;

/// Whether `character` is drawn on the direct line: one glyph of its own, with no kerning and no
/// ligature.
pub(super) fn is_direct(character: char) -> bool {
    character == ' '
        || character.is_ascii_graphic()
        || matches!(
            character,
            '\u{a0}' | '·' | '°' | '×' | '−' | '±' | 'µ' | '…' | '€' | '£'
        )
}

/// What a character of a style draws: its glyph in its font, and its advance.
#[derive(Clone, Debug)]
pub(super) struct CharGlyph {
    /// The data of the font of its glyph and its index; `None` when it draws nothing.
    pub(super) font: Option<(Blob<u8>, u32)>,
    /// Its glyph.
    pub(super) glyph: u32,
    /// Its advance, in pixels.
    pub(super) advance: f32,
    /// The size of its glyph in pixels, as the bits of a float.
    pub(super) size: u32,
    /// The coordinates of variation of its font, their bits.
    pub(super) coords: [i16; MAX_COORDS],
    /// The coordinates used.
    pub(super) count: usize,
    /// A digest of its coordinates.
    pub(super) digest: u64,
}

/// The characters of the direct styles, by style and character.
pub(super) struct Chars {
    /// The characters held at most.
    limit: usize,
    /// The table.
    index: HashMap<(usize, char), CharGlyph>,
}

impl Chars {
    /// An empty table of up to `limit` characters. Off the images: it allocates its bounds.
    pub(super) fn new(limit: usize) -> Self {
        let limit = limit.max(1);
        Self {
            limit,
            index: HashMap::with_capacity(limit),
        }
    }

    /// Empties the table; its storage stays.
    pub(super) fn clear(&mut self) {
        self.index.clear();
    }

    /// Whether the character `character` of the style at `style` is held.
    pub(super) fn holds(&self, style: usize, character: char) -> bool {
        self.index.contains_key(&(style, character))
    }

    /// The character `character` of the style at `style`, if held.
    pub(super) fn get(&self, style: usize, character: char) -> Option<&CharGlyph> {
        self.index.get(&(style, character))
    }

    /// Keeps `glyph` for the character `character` of the style at `style`; empties the table
    /// first when it is full.
    pub(super) fn keep(&mut self, style: usize, character: char, glyph: CharGlyph) {
        if self.index.len() >= self.limit {
            self.index.clear();
        }
        self.index.insert((style, character), glyph);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readouts_are_direct_and_other_scripts_are_not() {
        assert!(
            "-1 234,56 FPS · 171 Mio · 90° × 2 #33363B"
                .chars()
                .all(is_direct)
        );
        assert!(!"Scène".chars().all(is_direct));
        assert!(!"属性".chars().all(is_direct));
        assert!(!"\n".chars().all(is_direct));
    }
}
