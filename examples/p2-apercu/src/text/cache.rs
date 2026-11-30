//! The cache of the glyphs: each character of a style keeps the face that draws it, its glyph, its
//! advance, and its coverage once rasterized at each of the positions within a pixel it was drawn
//! at.
//!
//! Its storage is reserved once, at its bounds: a table of entries, an index from key to entry and
//! one block of coverage bytes for all the glyphs. A glyph already seen is found and drawn with no
//! allocation. When a new glyph does not fit, the cache is emptied whole and fills again (its
//! storage kept): with the few characters and styles of an interface, its bounds are far
//! above what one image draws, so it does not empty from one image to the next.

use std::collections::HashMap;

/// Fixed (quality): the positions within a pixel a glyph is rasterized at, across. Four steps of a
/// quarter of a pixel: the spacing of the letters stays that of the font, to a quarter of a pixel.
pub(super) const SUBPIXEL_STEPS: usize = 4;

/// The coverage of a glyph rasterized at one position within a pixel.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Bitmap {
    /// Its left edge, in pixels from the origin of the glyph.
    pub(super) left: i32,
    /// Its top edge, in pixels from the baseline (negative above it).
    pub(super) top: i32,
    /// Its width, in pixels.
    pub(super) width: u32,
    /// Its height, in pixels.
    pub(super) height: u32,
    /// Where its coverage starts in the block, rows packed top to bottom.
    pub(super) start: usize,
}

/// A character of a style.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    /// Its key (see [`key`]).
    pub(super) key: u64,
    /// The face that draws it (its own, or the other when its own lacks it).
    pub(super) face: usize,
    /// The glyph of the character in its font.
    pub(super) glyph: u16,
    /// Its advance, in pixels.
    pub(super) advance: f32,
    /// Its coverage at each position within a pixel, once rasterized.
    pub(super) bitmaps: [Option<Bitmap>; SUBPIXEL_STEPS],
}

/// The cache: see the head of the module.
pub(super) struct GlyphCache {
    /// The characters it holds at most.
    limit: usize,
    /// From a key (see [`key`]) to its place in `entries`.
    index: HashMap<u64, u32>,
    /// The entries, in the order they were seen.
    entries: Vec<Entry>,
    /// The coverage of every bitmap, one byte a pixel.
    coverage: Vec<u8>,
}

impl GlyphCache {
    /// An empty cache that holds up to `entries` characters and `coverage_bytes` bytes of
    /// coverage. Off the image: it allocates its bounds.
    pub(super) fn new(entries: usize, coverage_bytes: usize) -> Self {
        Self {
            limit: entries,
            index: HashMap::with_capacity(entries),
            entries: Vec::with_capacity(entries),
            coverage: Vec::with_capacity(coverage_bytes),
        }
    }

    /// Empties the cache; its storage stays.
    pub(super) fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
        self.coverage.clear();
    }

    /// The place of the entry of `key`, if cached.
    #[inline]
    pub(super) fn find(&self, key: u64) -> Option<u32> {
        self.index.get(&key).copied()
    }

    /// The entry at `place`.
    #[inline]
    pub(super) fn entry(&self, place: u32) -> &Entry {
        &self.entries[place as usize]
    }

    /// Adds `entry` and gives its place; empties the cache first when it is full.
    pub(super) fn insert(&mut self, entry: Entry) -> u32 {
        if self.entries.len() >= self.limit {
            self.clear();
        }
        let place = u32::try_from(self.entries.len()).unwrap_or(u32::MAX);
        self.index.insert(entry.key, place);
        self.entries.push(entry);
        place
    }

    /// Whether `bytes` more bytes of coverage fit.
    pub(super) fn has_room(&self, bytes: usize) -> bool {
        self.coverage.capacity() - self.coverage.len() >= bytes
    }

    /// Reserves `bytes` zeroed bytes of coverage and gives their start and the bytes, to be
    /// written. The caller made sure of the room ([`Self::has_room`]).
    pub(super) fn reserve_coverage(&mut self, bytes: usize) -> (usize, &mut [u8]) {
        let start = self.coverage.len();
        self.coverage.resize(start + bytes, 0);
        (start, &mut self.coverage[start..])
    }

    /// Records the bitmap of the entry at `place` for the position `step`.
    pub(super) fn set_bitmap(&mut self, place: u32, step: usize, bitmap: Bitmap) {
        self.entries[place as usize].bitmaps[step] = Some(bitmap);
    }

    /// The coverage of `bitmap`.
    #[inline]
    pub(super) fn coverage(&self, bitmap: &Bitmap) -> &[u8] {
        let bytes = bitmap.width as usize * bitmap.height as usize;
        &self.coverage[bitmap.start..bitmap.start + bytes]
    }

    /// The characters cached.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The bytes of coverage cached.
    #[cfg(test)]
    pub(super) fn coverage_len(&self) -> usize {
        self.coverage.len()
    }

    /// Where its storage is, and how much it holds: the same as long as nothing is allocated.
    #[cfg(test)]
    pub(super) fn storage(&self) -> [usize; 4] {
        [
            self.entries.as_ptr() as usize,
            self.coverage.as_ptr() as usize,
            self.entries.capacity(),
            self.index.capacity(),
        ]
    }
}

/// Fixed (format): the bits of a character in a key (the last code point of Unicode is below
/// 2^21).
const CHARACTER_BITS: u32 = 21;

/// The key of `character` in the style of index `style`.
#[inline]
pub(super) fn key(style: usize, character: char) -> u64 {
    ((style as u64) << CHARACTER_BITS) | u64::from(u32::from(character))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: u64, advance: f32) -> Entry {
        Entry {
            key,
            face: 0,
            glyph: 1,
            advance,
            bitmaps: [None; SUBPIXEL_STEPS],
        }
    }

    #[test]
    fn keys_differ_by_each_part() {
        assert_ne!(key(0, 'a'), key(1, 'a'));
        assert_ne!(key(0, 'a'), key(0, 'b'));
        assert_ne!(key(1, '\0'), key(0, char::MAX));
    }

    #[test]
    fn a_full_cache_empties_and_keeps_its_storage() {
        let mut cache = GlyphCache::new(2, 16);
        let entries = cache.entries.as_ptr();
        cache.insert(entry(1, 1.0));
        cache.insert(entry(2, 2.0));
        assert_eq!(cache.find(2), Some(1));
        let place = cache.insert(entry(3, 3.0));
        assert_eq!(place, 0);
        assert_eq!(cache.find(1), None);
        assert_eq!(cache.find(3), Some(0));
        assert_eq!(cache.entries.as_ptr(), entries);
        assert!(cache.has_room(16));
        assert!(!cache.has_room(17));
    }
}
