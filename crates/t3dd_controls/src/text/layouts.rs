//! The lines laid out: each text in each style, shaped and laid out once by Parley and kept; when
//! the cache is full, a line not used since the hand last passed it gives way (a hand turns over
//! the places, sparing once each line used since: a second chance), with no walk over every
//! line. A text already laid out is found by a digest of its style and its bytes, then compared
//! whole, with no allocation.

use std::collections::HashMap;

use parley::Layout;
use t3dd_reflect::shape::Fnv;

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
}

/// The lines laid out: see the head of the module.
pub(super) struct Layouts {
    /// The lines kept at most.
    limit: usize,
    /// The place of each line, by its digest.
    index: HashMap<u64, usize>,
    /// The lines.
    slots: Vec<Shaped>,
    /// Whether each place was used since the hand last passed it, side by side apart from the
    /// lines: the hand reads these, never the lines.
    used: Vec<bool>,
    /// The place the hand looks at next.
    hand: usize,
    /// The places the hand looked at so far.
    #[cfg(test)]
    looked: usize,
}

impl Layouts {
    /// An empty cache of up to `limit` lines. Off the images: it allocates its index.
    pub(super) fn new(limit: usize) -> Self {
        let limit = limit.max(1);
        Self {
            limit,
            index: HashMap::with_capacity(limit),
            slots: Vec::with_capacity(limit),
            used: Vec::with_capacity(limit),
            hand: 0,
            #[cfg(test)]
            looked: 0,
        }
    }

    /// Empties the cache; the storage of its index stays.
    pub(super) fn clear(&mut self) {
        self.index.clear();
        self.slots.clear();
        self.used.clear();
        self.hand = 0;
    }

    /// The place of the line of `text` in the style at `style`, if laid out already.
    pub(super) fn find(&mut self, style: usize, text: &str) -> Option<usize> {
        let digest = digest(style, text);
        let place = *self.index.get(&digest)?;
        let slot = &self.slots[place];
        if slot.style != style || slot.text != text {
            return None;
        }
        self.used[place] = true;
        Some(place)
    }

    /// The line at `place`.
    pub(super) fn get(&self, place: usize) -> &Layout<()> {
        &self.slots[place].layout
    }

    /// A place for the line of `text` in the style at `style`: a new one, or the first the hand
    /// finds not used since it last passed it, given up; its layout is to be built into by the
    /// caller. Off the images: called on a text not laid out yet.
    pub(super) fn make_room(&mut self, style: usize, text: &str) -> (usize, &mut Layout<()>) {
        let digest = digest(style, text);
        let place = if self.slots.len() < self.limit {
            self.slots.push(Shaped {
                digest,
                style,
                text: String::new(),
                layout: Layout::new(),
            });
            self.used.push(false);
            self.slots.len() - 1
        } else {
            // Each line used since the hand last passed is spared once: the hand stops within a
            // turn.
            loop {
                let at = self.hand;
                self.hand = (at + 1) % self.slots.len();
                #[cfg(test)]
                {
                    self.looked += 1;
                }
                if !std::mem::replace(&mut self.used[at], false) {
                    break at;
                }
            }
        };
        let slot = &mut self.slots[place];
        if self.index.get(&slot.digest) == Some(&place) {
            self.index.remove(&slot.digest);
        }
        slot.digest = digest;
        slot.style = style;
        slot.text.clear();
        slot.text.push_str(text);
        self.index.insert(digest, place);
        (place, &mut slot.layout)
    }

    /// The lines kept.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.slots.len()
    }

    /// The places the hand looked at so far.
    #[cfg(test)]
    pub(super) fn looked(&self) -> usize {
        self.looked
    }
}

/// The digest of `text` in the style at `style`: FNV-1a (the one of the engine, [`Fnv`]) over the
/// place, mixed in at once, and the bytes.
fn digest(style: usize, text: &str) -> u64 {
    Fnv::start()
        .whole(style as u64)
        .bytes(text.as_bytes())
        .value()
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

    #[test]
    fn a_full_cache_finds_a_place_without_looking_at_every_line() {
        let mut layouts = Layouts::new(256);
        let mut name = String::new();
        let mut named = |at: usize| {
            name.clear();
            name.push_str("ligne ");
            name.push_str(&at.to_string());
            name.clone()
        };
        for at in 0..256 {
            layouts.make_room(0, &named(at));
        }
        // Every line used again, then a thousand new ones, each found again once.
        for at in 0..256 {
            assert!(layouts.find(0, &named(at)).is_some());
        }
        for at in 256..1256 {
            let line = named(at);
            let (place, _) = layouts.make_room(0, &line);
            assert_eq!(layouts.find(0, &line), Some(place));
        }
        assert!(
            layouts.looked() <= 256 + 3 * 1000,
            "{} places looked at",
            layouts.looked()
        );
        assert_eq!(layouts.len(), 256);
    }
}
