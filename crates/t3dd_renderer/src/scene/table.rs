//! The table that gives the place of an entity, by its index: a word the card reads too, to put
//! a record of placement where its instance is, and the copy the processor keeps
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.5).

use crate::scene::at;
use crate::scene::delta::NONE;

/// Fixed (format): the bit of a word that names a waiting place, not a slot. A slot is therefore
/// under 2³¹, far past what the memory of a card holds.
pub const WAITING: u32 = 1 << 31;

/// Where an entity is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Nowhere: the render does not hold it.
    None,
    /// In a slot.
    Slot(u32),
    /// In a waiting place: the scene had no slot left.
    Waiting(u32),
}

impl Place {
    /// The place a word of the table says.
    #[inline]
    pub const fn of_word(word: u32) -> Self {
        if word == NONE {
            Self::None
        } else if word & WAITING != 0 {
            Self::Waiting(word & !WAITING)
        } else {
            Self::Slot(word)
        }
    }

    /// The word of the table that says it.
    #[inline]
    pub const fn word(self) -> u32 {
        match self {
            Self::None => NONE,
            Self::Slot(slot) => slot,
            Self::Waiting(case) => case | WAITING,
        }
    }
}

/// The copy of the table the processor keeps, and which of its words the card does not have yet.
#[derive(Debug, Default)]
pub struct EntityTable {
    words: Vec<u32>,
    /// The indices whose word changed since the last send, each once.
    changed: Vec<u32>,
    marked: Vec<u64>,
    /// Those of them changed since an image last wrote them.
    since: Vec<u64>,
}

impl EntityTable {
    /// The entities it has a word for.
    pub fn capacity(&self) -> u32 {
        t3dd_base::saturated_u32(self.words.len())
    }

    /// Grows to `capacity` entities, those added nowhere. Off the image.
    pub fn grow(&mut self, capacity: u32) {
        let capacity = at(capacity).max(self.words.len());
        self.words
            .reserve_exact(capacity.saturating_sub(self.words.len()));
        self.words.resize(capacity, NONE);
        self.changed
            .reserve_exact(capacity.saturating_sub(self.changed.len()));
        let marks = capacity.div_ceil(at(u64::BITS));
        self.marked
            .reserve_exact(marks.saturating_sub(self.marked.len()));
        self.marked.resize(marks, 0);
        self.since
            .reserve_exact(marks.saturating_sub(self.since.len()));
        self.since.resize(marks, 0);
    }

    /// Whether it has a word for the entity `index`.
    #[inline]
    pub fn holds(&self, index: u32) -> bool {
        at(index) < self.words.len()
    }

    /// The place of the entity `index`; nowhere past the table.
    #[inline]
    pub fn place(&self, index: u32) -> Place {
        self.words
            .get(at(index))
            .map_or(Place::None, |word| Place::of_word(*word))
    }

    /// Writes the place of the entity `index`, marked to send when it changed. Whether the table
    /// has a word for it.
    pub fn set(&mut self, index: u32, place: Place) -> bool {
        let rank = at(index);
        let Some(word) = self.words.get_mut(rank) else {
            return false;
        };
        let new = place.word();
        if *word != new {
            *word = new;
            let bit = 1_u64 << (index % u64::BITS);
            if let Some(since) = self.since.get_mut(rank / at(u64::BITS)) {
                *since |= bit;
            }
            if let Some(mark) = self.marked.get_mut(rank / at(u64::BITS))
                && *mark & bit == 0
            {
                *mark |= bit;
                self.changed.push(index);
            }
        }
        true
    }

    /// The words to send, each with its index: the last value of each.
    pub fn changed(&self) -> impl ExactSizeIterator<Item = (u32, u32)> + '_ {
        self.changed.iter().map(|index| {
            let word = self.words.get(at(*index));
            (*index, word.copied().unwrap_or(NONE))
        })
    }

    /// The image under way carries the words marked as they are now.
    pub fn note_written(&mut self) {
        for index in &self.changed {
            if let Some(since) = self.since.get_mut(at(index / u64::BITS)) {
                *since = 0;
            }
        }
    }

    /// The card has the words marked as they were at the last [`Self::note_written`]: those changed
    /// since stay.
    pub fn sent(&mut self) {
        let (marked, since) = (&mut self.marked, &self.since);
        self.changed.retain(|index| {
            let (word, bit) = (at(index / u64::BITS), 1_u64 << (index % u64::BITS));
            let stays = since.get(word).is_some_and(|since| since & bit != 0);
            if !stays && let Some(mark) = marked.get_mut(word) {
                *mark &= !bit;
            }
            stays
        });
    }

    /// The bytes it holds on the processor.
    pub fn bytes(&self) -> usize {
        (self.words.capacity() + self.changed.capacity()) * size_of::<u32>()
            + (self.marked.capacity() + self.since.capacity()) * size_of::<u64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place comes back from its word, and a word changed twice leaves once, with its last
    /// value. Fault to see failing: the mark not read before the index is listed.
    #[test]
    fn a_word_changed_twice_leaves_once() {
        let mut table = EntityTable::default();
        table.grow(100);
        for place in [Place::None, Place::Slot(7), Place::Waiting(3)] {
            assert_eq!(Place::of_word(place.word()), place);
        }
        assert!(table.set(70, Place::Waiting(1)));
        assert!(table.set(70, Place::Slot(9)));
        assert!(!table.set(100, Place::Slot(9)));
        assert_eq!(table.changed().collect::<Vec<_>>(), [(70, 9)]);
        table.note_written();
        // Changed at a point of service, the image under way: it stays, and it alone.
        assert!(table.set(71, Place::Slot(3)));
        table.sent();
        assert_eq!(table.changed().collect::<Vec<_>>(), [(71, 3)]);
        table.note_written();
        table.sent();
        assert_eq!(table.changed().len(), 0);
        // The same value again sends nothing; another one does.
        assert!(table.set(70, Place::Slot(9)));
        assert_eq!(table.changed().len(), 0);
        assert!(table.set(70, Place::None));
        assert_eq!(table.changed().collect::<Vec<_>>(), [(70, NONE)]);
    }
}
