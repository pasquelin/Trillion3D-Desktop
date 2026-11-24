//! The children of an object, linked both ways in their order — by order key, then by
//! identity (docs/design/scene.md §3.8, §3.14, amendment 13 points 1 and 13): taking an
//! object out, putting it after a sibling, and reading the sibling after another never walk
//! the siblings. Every change that places an object is given its place (`anchor`, `fits`);
//! only the reading of a file sorts, once. The first child
//! keeps the last one as its previous, so that either end is reached at once.

use t3dd_base::StableId;

use crate::document::error::DocumentError;
use crate::document::store::{Document, NONE, ObjectSlot, text_in};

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

    /// Puts the record `at`, its parent `parent` already set, in its place among the children
    /// of `parent`, found by a walk from the last child: for the reading alone, which breaks a
    /// cycle of parents so. An edition always gives the place (`anchor`).
    pub(crate) fn link_by_walk(&mut self, parent: u32, at: u32) {
        let key = self.sort_key(at);
        let mut after = self.last_child_of(parent);
        while after != NONE && key < self.sort_key(after) {
            self.step();
            after = self.previous_sibling(after);
        }
        self.link_after(parent, after, at);
    }

    /// The child of `parent` a new record of key `order` and identity `id` goes right after,
    /// sought from the last child backwards: the copy of an object under a copied parent,
    /// which comes after the copies of its elder siblings — the last, as identities are drawn
    /// in order; a walk only among siblings of its very key.
    pub(crate) fn last_place(&self, parent: u32, order: &str, id: StableId) -> u32 {
        let key = (order, id);
        let mut after = self.last_child_of(parent);
        while after != NONE && key < self.sort_key(after) {
            self.step();
            after = self.previous_sibling(after);
        }
        after
    }

    /// The place right after `after` (`None`: first) among the children of `parent_at`: the
    /// record of `after` (`NONE` for first) and of the sibling after it. Refused when `after`
    /// is gone (`scene.object_stale`), or is not a child of that parent
    /// (`scene.order_anchor_invalid`).
    pub(crate) fn anchor(
        &self,
        parent_at: u32,
        after: Option<ObjectSlot>,
    ) -> Result<(u32, u32), DocumentError> {
        match after {
            Some(after) => {
                let at = self.at(after).ok_or(DocumentError::Stale)?;
                let under = self.records.get(at as usize).map_or(NONE, |r| r.parent);
                if under != parent_at {
                    return Err(DocumentError::OrderAnchor);
                }
                Ok((at, self.next_sibling(at)))
            }
            None => Ok((NONE, self.first_child_of(parent_at))),
        }
    }

    /// Refused (`scene.order_anchor_invalid`) when the key `order` and the identity `id` do not
    /// sort between the siblings `before` and `next` (`NONE`: no bound): the place given is
    /// not the place of that key.
    pub(crate) fn fits(
        &self,
        (before, next): (u32, u32),
        order: &str,
        id: StableId,
    ) -> Result<(), DocumentError> {
        let key = (order, id);
        let after_before = before == NONE || self.sort_key(before) < key;
        let before_next = next == NONE || key < self.sort_key(next);
        if after_before && before_next {
            Ok(())
        } else {
            Err(DocumentError::OrderAnchor)
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{IdSource, SessionSeed};

    use super::*;
    use crate::document::store::DocumentKey;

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

    /// Adds a root right after `after` (`None`: first), its key made for that place.
    fn add_root(
        document: &mut Document,
        ids: &mut IdSource,
        after: Option<ObjectSlot>,
    ) -> Result<ObjectSlot, DocumentError> {
        let mut key = String::new();
        document.order_key_for(None, after, &mut key)?;
        document.insert_object(ids.next(), None, after, None, &key)
    }

    #[test]
    fn siblings_stay_linked_both_ways_in_their_order() -> Result<(), Box<dyn std::error::Error>> {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(43), 1)?;
        let mut slots: Vec<ObjectSlot> = Vec::new();
        // Each new root after one already there, at places spread over the list.
        for rank in 0..12_usize {
            let after = (rank % 3 != 0)
                .then(|| slots.get(rank * 7 % slots.len().max(1)).copied())
                .flatten();
            slots.push(add_root(&mut document, &mut ids, after)?);
            assert!(well_linked(&document, NONE));
        }
        let holder = add_root(&mut document, &mut ids, None)?;
        let mut key = String::new();
        let mut last_moved = None;
        for slot in slots.iter().step_by(3) {
            document.order_key_for(Some(holder), last_moved, &mut key)?;
            document.move_object(*slot, Some(holder), last_moved, &key)?;
            last_moved = Some(*slot);
            assert!(well_linked(&document, NONE));
            assert!(well_linked(&document, holder.raw().index()));
        }
        Ok(())
    }

    #[test]
    fn edits_among_a_hundred_thousand_siblings_take_no_step()
    -> Result<(), Box<dyn std::error::Error>> {
        let types = t3dd_ecs::TypeRegistry::new().freeze()?;
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(44), 1)?;
        let mut roots = Vec::new();
        let mut last = None;
        for _ in 0..100_000_u32 {
            let root = add_root(&mut document, &mut ids, last)?;
            roots.push(root);
            last = Some(root);
        }
        let holder = *roots.first().ok_or("a root")?;
        let middle = *roots.get(50_000).ok_or("a root")?;
        let other = *roots.get(60_000).ok_or("a root")?;
        document.steps.set(0);
        // An insertion in the middle.
        let inserted = add_root(&mut document, &mut ids, Some(middle))?;
        // A move into the middle: an object under the holder, its key made for that place.
        let mut key = String::new();
        document.order_key_for(None, Some(inserted), &mut key)?;
        let moving = document.insert_object(ids.next(), Some(holder), None, None, &key)?;
        document.set_parent(moving, None, Some(inserted))?;
        // A copy into the middle.
        let mut copies = Vec::new();
        document.copy_subtrees(&[other], None, Some(moving), &types, &mut ids, &mut copies)?;
        // A removal in the middle.
        let mut removed = crate::document::Removed::default();
        document.remove_subtree(inserted, &types, &mut removed)?;
        assert_eq!(document.steps.get(), 0, "no sibling walked");
        assert!(well_linked(&document, NONE));
        Ok(())
    }
}
