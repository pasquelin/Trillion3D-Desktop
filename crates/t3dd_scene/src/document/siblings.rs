//! The children of an object, linked both ways in their order — by order key, then by
//! identity (docs/design/scene.md §3.8, §3.14): taking an object out, putting it after a
//! sibling, and reading the sibling after another never walk the siblings. The first child
//! keeps the last one as its previous, so that either end is reached at once.

use t3dd_base::StableId;

use crate::document::store::{Document, NONE, flag, text_in};

impl Document {
    /// The first child of the record `parent`, or the first root for `NONE`.
    pub(crate) fn first_child_of(&self, parent: u32) -> u32 {
        match self.records.get(parent as usize) {
            Some(record) => record.first_child,
            None => self.first_root,
        }
    }

    fn set_first_child(&mut self, parent: u32, at: u32) {
        match self.records.get_mut(parent as usize) {
            Some(record) => record.first_child = at,
            None => self.first_root = at,
        }
    }

    /// The last child of the record `parent`, or the last root for `NONE`.
    pub(crate) fn last_child_of(&self, parent: u32) -> u32 {
        let first = self.first_child_of(parent);
        self.records
            .get(first as usize)
            .map_or(NONE, |record| record.prev_sibling)
    }

    /// The sibling before the record `at` in the order; `NONE` for the first.
    pub(crate) fn previous_sibling(&self, at: u32) -> u32 {
        let Some(record) = self.records.get(at as usize) else {
            return NONE;
        };
        if self.first_child_of(record.parent) == at {
            NONE
        } else {
            record.prev_sibling
        }
    }

    /// The sibling after the record `at` in the order; `NONE` for the last.
    pub(crate) fn next_sibling(&self, at: u32) -> u32 {
        self.records
            .get(at as usize)
            .map_or(NONE, |record| record.next_sibling)
    }

    /// What the order of the siblings sorts the record `at` by: its order key, then its
    /// identity.
    pub(crate) fn sort_key(&self, at: u32) -> (&str, StableId) {
        self.records
            .get(at as usize)
            .map_or(("", StableId::from_bits(0)), |record| {
                (text_in(&self.texts, record.order), record.id)
            })
    }

    /// Puts the record `at` among the children of `parent` (`NONE`: the roots) right after the
    /// record `after` (`NONE`: first). Its own parent is set by the caller.
    pub(crate) fn link_after(&mut self, parent: u32, after: u32, at: u32) {
        let first = self.first_child_of(parent);
        if first == NONE {
            if let Some(record) = self.records.get_mut(at as usize) {
                record.prev_sibling = at;
                record.next_sibling = NONE;
            }
            self.set_first_child(parent, at);
            return;
        }
        if after == NONE {
            let last = self.last_child_of(parent);
            if let Some(record) = self.records.get_mut(at as usize) {
                record.prev_sibling = last;
                record.next_sibling = first;
            }
            if let Some(record) = self.records.get_mut(first as usize) {
                record.prev_sibling = at;
            }
            self.set_first_child(parent, at);
            return;
        }
        let next = self.next_sibling(after);
        if let Some(record) = self.records.get_mut(at as usize) {
            record.prev_sibling = after;
            record.next_sibling = next;
        }
        if let Some(record) = self.records.get_mut(after as usize) {
            record.next_sibling = at;
        }
        // The next one points back, or, for a new last, the first one does.
        let back = if next == NONE { first } else { next };
        if let Some(record) = self.records.get_mut(back as usize) {
            record.prev_sibling = at;
        }
    }

    /// Takes the record `at` out of the children of its parent.
    pub(crate) fn unlink(&mut self, at: u32) {
        let Some(record) = self.records.get(at as usize).copied() else {
            return;
        };
        let first = self.first_child_of(record.parent);
        let (prev, next) = (record.prev_sibling, record.next_sibling);
        if first == at {
            if next != NONE {
                // The new first keeps the last as its previous.
                if let Some(next_record) = self.records.get_mut(next as usize) {
                    next_record.prev_sibling = prev;
                }
            }
            self.set_first_child(record.parent, next);
        } else {
            if let Some(prev_record) = self.records.get_mut(prev as usize) {
                prev_record.next_sibling = next;
            }
            let back = if next == NONE { first } else { next };
            if let Some(back_record) = self.records.get_mut(back as usize) {
                back_record.prev_sibling = prev;
            }
        }
        if let Some(record) = self.records.get_mut(at as usize) {
            record.prev_sibling = NONE;
            record.next_sibling = NONE;
        }
    }

    /// The child of `parent` the record `at` goes right after, by its key and identity
    /// (`NONE`: first). Either end is found at once; otherwise the walk starts from `near`,
    /// a child of `parent` close to the place (the sibling a key was made after, the source
    /// of a copy), or from the last child, and goes towards the place.
    pub(crate) fn place_of(&self, parent: u32, at: u32, near: u32) -> u32 {
        let first = self.first_child_of(parent);
        if first == NONE {
            return NONE;
        }
        let key = self.sort_key(at);
        let last = self.last_child_of(parent);
        if self.sort_key(last) < key {
            return last;
        }
        if key < self.sort_key(first) {
            return NONE;
        }
        let is_child = self
            .records
            .get(near as usize)
            .is_some_and(|record| record.has(flag::LIVE) && record.parent == parent && near != at);
        let mut walk = if is_child { near } else { last };
        if self.sort_key(walk) < key {
            loop {
                let next = self.next_sibling(walk);
                if next == NONE || key < self.sort_key(next) {
                    return walk;
                }
                walk = next;
            }
        }
        loop {
            let previous = self.previous_sibling(walk);
            if previous == NONE || self.sort_key(previous) < key {
                return previous;
            }
            walk = previous;
        }
    }

    /// Puts the record `at`, its parent `parent` already set, in its place among the children
    /// of `parent`; `near` as for `place_of`.
    pub(crate) fn link_in_order(&mut self, parent: u32, at: u32, near: u32) {
        let after = self.place_of(parent, at, near);
        self.link_after(parent, after, at);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{IdSource, SessionSeed};

    use super::*;
    use crate::document::store::{DocumentKey, ObjectSlot};

    /// Whether the children of `parent` are linked both ways, in their order.
    fn well_linked(document: &Document, parent: u32) -> bool {
        let mut forward = Vec::new();
        let mut at = document.first_child_of(parent);
        while at != NONE {
            forward.push(at);
            at = document.next_sibling(at);
        }
        let mut backward = Vec::new();
        let mut at = document.last_child_of(parent);
        while at != NONE {
            backward.push(at);
            at = document.previous_sibling(at);
        }
        backward.reverse();
        forward == backward
            && forward.windows(2).all(|pair| match pair {
                [a, b] => document.sort_key(*a) < document.sort_key(*b),
                _ => true,
            })
    }

    #[test]
    fn siblings_stay_linked_both_ways_in_their_order() -> Result<(), Box<dyn std::error::Error>> {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(43), 1)?;
        let keys = ["m", "c", "x", "c", "a", "z", "m", "b"];
        let mut slots: Vec<ObjectSlot> = Vec::new();
        for key in keys {
            slots.push(document.insert_object(ids.next(), None, None, key)?);
            assert!(well_linked(&document, NONE));
        }
        let holder = document.insert_object(ids.next(), None, None, "n")?;
        for (rank, slot) in slots.iter().enumerate() {
            match rank % 3 {
                0 => document.set_parent(*slot, Some(holder))?,
                1 => {
                    document.set_order(*slot, "d")?;
                }
                _ => {}
            }
            assert!(well_linked(&document, NONE));
            assert!(well_linked(&document, holder.raw().index()));
        }
        Ok(())
    }
}
