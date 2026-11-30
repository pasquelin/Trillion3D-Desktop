//! The lines laid out: each text in each style, shaped and laid out once by Parley and kept, the
//! least recently used given up when the cache is full. A text already laid out is found by a
//! digest of its style and its bytes, then compared whole, with no allocation.

use std::collections::HashMap;

use parley::Layout;

/// A line laid out.
pub(super) struct Shaped {
    /// The digest of its style and its text.
    digest: u64,
    /// Its style, by its place.
    style: usize,
    /// Its text.
    text: String,
    /// The line.
    pub(super) layout: Layout<()>,
    /// When it was last used.
    used: u64,
}

/// The lines laid out: see the head of the module.
pub(super) struct Layouts {
    /// The lines kept at most.
    limit: usize,
    /// The place of each line, by its digest.
    index: HashMap<u64, usize>,
    /// The lines.
    slots: Vec<Shaped>,
    /// The clock of uses.
    clock: u64,
}

impl Layouts {
    /// An empty cache of up to `limit` lines. Off the images: it allocates its index.
    pub(super) fn new(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            index: HashMap::with_capacity(limit.max(1)),
            slots: Vec::with_capacity(limit.max(1)),
            clock: 0,
        }
    }

    /// Empties the cache; the storage of its index stays.
    pub(super) fn clear(&mut self) {
        self.index.clear();
        self.slots.clear();
    }

    /// The place of the line of `text` in the style at `style`, if laid out already.
    pub(super) fn find(&mut self, style: usize, text: &str) -> Option<usize> {
        let digest = digest(style, text);
        let place = *self.index.get(&digest)?;
        let slot = &mut self.slots[place];
        if slot.style != style || slot.text != text {
            return None;
        }
        self.clock += 1;
        slot.used = self.clock;
        Some(place)
    }

    /// The line at `place`.
    pub(super) fn get(&self, place: usize) -> &Layout<()> {
        &self.slots[place].layout
    }

    /// A place for the line of `text` in the style at `style`: a new one, or the least recently
    /// used given up; its layout is to be built into by the caller. Off the images: called on a
    /// text not laid out yet.
    pub(super) fn make_room(&mut self, style: usize, text: &str) -> (usize, &mut Layout<()>) {
        let digest = digest(style, text);
        self.clock += 1;
        let place = if self.slots.len() < self.limit {
            self.slots.push(Shaped {
                digest,
                style,
                text: String::new(),
                layout: Layout::new(),
                used: 0,
            });
            self.slots.len() - 1
        } else {
            let oldest = self
                .slots
                .iter()
                .enumerate()
                .min_by_key(|(_, slot)| slot.used)
                .map_or(0, |(place, _)| place);
            let given_up = self.slots[oldest].digest;
            if self.index.get(&given_up) == Some(&oldest) {
                self.index.remove(&given_up);
            }
            oldest
        };
        let slot = &mut self.slots[place];
        slot.digest = digest;
        slot.style = style;
        slot.text.clear();
        slot.text.push_str(text);
        slot.used = self.clock;
        self.index.insert(digest, place);
        (place, &mut slot.layout)
    }

    /// The lines kept.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.slots.len()
    }
}

/// The digest of `text` in the style at `style`: FNV-1a over the place and the bytes.
fn digest(style: usize, text: &str) -> u64 {
    let start = (super::FNV_OFFSET ^ style as u64).wrapping_mul(super::FNV_PRIME);
    text.bytes().fold(start, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(super::FNV_PRIME)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_found_by_its_style_and_text_and_the_oldest_gives_way() {
        let mut layouts = Layouts::new(2);
        assert_eq!(layouts.find(0, "Scène"), None);
        let (first, _) = layouts.make_room(0, "Scène");
        assert_eq!(layouts.find(0, "Scène"), Some(first));
        assert_eq!(layouts.find(1, "Scène"), None, "another style");
        let (second, _) = layouts.make_room(1, "Scène");
        assert_ne!(first, second);
        // The first was used last: the second gives way.
        layouts.find(0, "Scène");
        let (third, _) = layouts.make_room(0, "Créer");
        assert_eq!(third, second);
        assert_eq!(layouts.find(1, "Scène"), None);
        assert_eq!(layouts.find(0, "Scène"), Some(first));
        assert_eq!(layouts.len(), 2);
    }
}
