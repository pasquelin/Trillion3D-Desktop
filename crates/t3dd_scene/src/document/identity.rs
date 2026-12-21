//! Identities given again (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.8; scene amendment 29 point 26): to the
//! document and all its objects (a file copied by hand), or to one occurrence of an identity
//! the document holds twice. Each has its inverse, for the undo.
//!
//! A value names an object through a handle numbered in one table of the document (its
//! identity at that number): every value follows a change of identity by one rewrite of that
//! table, never a walk of the values. The other places that hold an identity follow it too:
//! the records and their index, the parent a file writes, the keys held by syntax and the
//! targets of tracks, the index of who refers to whom, the header.

use t3dd_base::{IdSource, StableId};
use t3dd_collections::{FastHash, FastMap, FastSet};

use crate::document::composition::KeysReplaced;
use crate::document::error::DocumentError;
use crate::document::head_edit::HeadReplaced;
use crate::document::store::{Document, DocumentKey, NONE, flag};
use crate::format::syntax::value::to_u32;

/// Fixed (structure): the fewest objects of a document that hold one identity for it to be
/// held twice; at exactly this count, giving one of them another identity leaves the other
/// alone, no longer read only.
pub(crate) const HELD_TWICE: u32 = 2;

impl Document {
    /// Gives each object whose identity `pairs` maps (from, to) its new identity, and the
    /// document the identity `document` when given; every reference inside the document
    /// follows, those to objects outside stay. The pairs swapped give everything back.
    /// Refused before any change when an identity given is already an object's that keeps
    /// it, or is given twice, and when an object held twice (read only) has a track whose
    /// target changes: its keys cannot be written. The targets of tracks, the only step that
    /// writes keys, go first. The keys of composition and the header written go through
    /// `keys` and `head`.
    pub fn reidentify(
        &mut self,
        pairs: &[(StableId, StableId)],
        document: Option<DocumentKey>,
        keys: &mut KeysReplaced,
        head: &mut HeadReplaced,
    ) -> Result<(), DocumentError> {
        self.reidentify_oriented(pairs, false, document, keys, head)
    }

    /// `reidentify` with `pairs` read (to, from): what gives back what they gave, without a
    /// copy of the pairs swapped.
    pub(crate) fn reidentify_back(
        &mut self,
        pairs: &[(StableId, StableId)],
        keys: &mut KeysReplaced,
        head: &mut HeadReplaced,
    ) -> Result<(), DocumentError> {
        self.reidentify_oriented(pairs, true, None, keys, head)
    }

    /// `reidentify`, each pair read (to, from) when `back`.
    fn reidentify_oriented(
        &mut self,
        pairs: &[(StableId, StableId)],
        back: bool,
        document: Option<DocumentKey>,
        keys: &mut KeysReplaced,
        head: &mut HeadReplaced,
    ) -> Result<(), DocumentError> {
        let oriented = || {
            pairs
                .iter()
                .map(move |&(from, to)| if back { (to, from) } else { (from, to) })
        };
        let map: FastMap<StableId, StableId> = oriented().collect();
        let mut given = FastSet::with_capacity_and_hasher(pairs.len(), FastHash::default());
        if let Some((_, taken)) = oriented().find(|(_, to)| {
            !given.insert(*to) || (self.index.contains_key(to) && !map.contains_key(to))
        }) {
            return Err(DocumentError::IdTaken(taken));
        }
        let retarget = &mut |target: &str| {
            StableId::parse(target)
                .ok()
                .and_then(|id| map.get(&id).copied())
        };
        // The objects held twice keep their keys: a target of theirs that changes refuses.
        for at in 0..to_u32(self.records.len()) {
            let held_twice = self.records.get(at as usize).is_some_and(|record| {
                record.has(flag::DUPLICATE)
                    && self.aux_of(record).is_some_and(|aux| aux.syntax != NONE)
            });
            if let (true, Some(slot)) = (held_twice, self.slot_at(at)) {
                let mut changes = false;
                self.track_targets(slot, &mut |target| {
                    changes |= target.and_then(&mut *retarget).is_some();
                });
                if changes {
                    return Err(DocumentError::ReadOnly);
                }
            }
        }
        // The targets of the tracks of the objects that can change, first.
        for at in 0..to_u32(self.records.len()) {
            let tracked = self.records.get(at as usize).is_some_and(|record| {
                !record.has(flag::DUPLICATE)
                    && self.aux_of(record).is_some_and(|aux| aux.syntax != NONE)
            });
            if let (true, Some(slot)) = (tracked, self.slot_at(at)) {
                self.retarget_tracks(slot, retarget, keys)?;
            }
        }
        // The blocks kept outside any object follow theirs, before the objects change.
        let taken: FastSet<StableId> = map
            .iter()
            .filter(|&(from, _)| !self.loose.is_empty() && self.index.contains_key(from))
            .map(|(_, &to)| to)
            .collect();
        for block in &mut self.loose {
            if let Some(after) = block.after {
                let moved = map.get(&after).copied();
                let moved = moved.filter(|_| self.index.contains_key(&after));
                block.follow(moved, taken.contains(&after));
            }
        }
        let renamed = |id: StableId| map.get(&id).copied().unwrap_or(id);
        for at in 0..self.records.len() {
            let Some(record) = self.records.get_mut(at) else {
                continue;
            };
            if record.has(flag::LIVE)
                && let Some(&to) = map.get(&record.id)
            {
                record.id = to;
                self.touch(to_u32(at));
            }
        }
        // Only the keys renamed move: a single identity costs as much as itself, not the map.
        let mut staged = Vec::with_capacity(map.len());
        rekey(&mut self.index, &map, &mut staged);
        // Every value, by its table of handles.
        for id in &mut self.references.ids {
            *id = renamed(*id);
        }
        rekey(&mut self.references.numbers, &map, &mut staged);
        self.referrers.rename(&map, &mut staged);
        for aux in &mut self.aux {
            aux.written_parent = aux.written_parent.map(renamed);
        }
        for node in &mut self.syntax.objects {
            node.id = renamed(node.id);
            node.parent = node.parent.map(renamed);
        }
        rekey(&mut self.syntax.index, &map, &mut staged);
        if let Some(document) = document {
            self.set_document_id(document, head);
        }
        Ok(())
    }

    /// The identities of the objects of the document, in its order, each once, paired with an
    /// identity drawn from `ids` (into `pairs`, emptied first): what `reidentify` takes to give
    /// the whole document new identities.
    pub fn fresh_identities(&self, ids: &mut IdSource, pairs: &mut Vec<(StableId, StableId)>) {
        pairs.clear();
        pairs.reserve(self.distinct_identities());
        for (at, record) in self.records.iter().enumerate() {
            if record.has(flag::LIVE) && self.index.get(&record.id) == Some(&to_u32(at)) {
                pairs.push((record.id, ids.next()));
            }
        }
    }

    /// How many identities the objects of the document hold: an identity held twice counts
    /// once.
    pub fn distinct_identities(&self) -> usize {
        self.index.len()
    }

    /// How many objects of the document have the identity `id`: more than one when a file
    /// holds it twice.
    pub fn occurrences(&self, id: StableId) -> u32 {
        let count = self
            .records
            .iter()
            .filter(|record| record.has(flag::LIVE) && record.id == id)
            .count();
        t3dd_base::saturated_u32(count)
    }

    /// Gives the `occurrence`-th object of identity `id` (from 1, in the order of the
    /// document), one of several, the identity `new`: it and the last other one are no longer
    /// read only; the references keep naming the first. Refused when `new` is an object's, or
    /// when there is no such occurrence of an identity held twice.
    pub fn reidentify_occurrence(
        &mut self,
        id: StableId,
        occurrence: u32,
        new: StableId,
    ) -> Result<(), DocumentError> {
        if self.index.contains_key(&new) {
            return Err(DocumentError::IdTaken(new));
        }
        let twin = occurrence.checked_sub(1).ok_or(DocumentError::Stale)?;
        // One walk: how many hold `id`, the one named, and the first of the others.
        let (mut count, mut named, mut first) = (0_u32, None, None);
        for (at, record) in self.records.iter().enumerate() {
            if record.has(flag::LIVE) && record.id == id {
                count += 1;
                if count == occurrence {
                    named = Some(to_u32(at));
                } else if first.is_none() {
                    first = Some(to_u32(at));
                }
            }
        }
        let (true, Some(at), Some(first)) = (count >= HELD_TWICE, named, first) else {
            return Err(DocumentError::Stale);
        };
        self.rename_record(at, new);
        // The blocks kept outside any object follow the object they followed.
        for block in &mut self.loose {
            if block.after == Some(id) && block.past == 0 {
                if block.twin == twin {
                    (block.after, block.twin) = (Some(new), 0);
                } else if block.twin > twin {
                    block.twin -= 1;
                }
            } else if block.after == Some(new) {
                // Its object, of the identity drawn, is gone: it follows none, and not this one.
                block.follow(None, true);
            }
        }
        // The first of the others is the one the indexes name; one left alone is read only
        // no more.
        self.index_as_first(id, first);
        if count == HELD_TWICE
            && let Some(record) = self.records.get_mut(first as usize)
        {
            record.flags &= !flag::DUPLICATE;
            self.touch(first);
        }
        Ok(())
    }

    /// Gives the object of identity `new` back the identity `id` it had, an occurrence of an
    /// identity held twice: the inverse of `reidentify_occurrence`.
    pub fn restore_occurrence(&mut self, new: StableId, id: StableId) -> Result<(), DocumentError> {
        let at = self.index.remove(&new).ok_or(DocumentError::Stale)?;
        self.rename_record(at, id);
        if let Some(node) = self.syntax_node_of(at)
            && self.syntax.index.get(&new) == Some(&node)
        {
            self.syntax.index.remove(&new);
        }
        // Every object of `id` read only again, in one walk; the first is the one the indexes
        // name.
        let (mut first, mut met, mut twin) = (None, 0_u32, 0_u32);
        for rank in 0..self.records.len() {
            let Some(record) = self.records.get_mut(rank) else {
                continue;
            };
            if record.has(flag::LIVE) && record.id == id {
                first = first.or(Some(to_u32(rank)));
                if to_u32(rank) == at {
                    twin = met;
                }
                met += 1;
                if !record.has(flag::DUPLICATE) {
                    record.flags |= flag::DUPLICATE;
                    self.touch(to_u32(rank));
                }
            }
        }
        if let Some(first) = first {
            self.index_as_first(id, first);
        }
        for block in &mut self.loose {
            if block.after == Some(id) && block.past == 0 && block.twin >= twin {
                block.twin += 1;
            } else if block.after == Some(new) {
                if block.past == 0 {
                    block.twin = twin;
                }
                block.follow(Some(id), false);
            }
        }
        Ok(())
    }

    /// Makes the record at `first`, of identity `id`, the one its indexes name: the records,
    /// and the keys held by syntax.
    fn index_as_first(&mut self, id: StableId, first: u32) {
        self.index.insert(id, first);
        match self.syntax_node_of(first) {
            Some(node) => {
                self.syntax.index.insert(id, node);
            }
            None => {
                self.syntax.index.remove(&id);
            }
        }
    }

    /// Names the record at `at` `id`, one object: not read only, in the index, its keys held
    /// by syntax with it.
    fn rename_record(&mut self, at: u32, id: StableId) {
        if let Some(record) = self.records.get_mut(at as usize) {
            record.id = id;
            record.flags &= !flag::DUPLICATE;
        }
        self.index.insert(id, at);
        if let Some(node) = self.syntax_node_of(at) {
            if let Some(object) = self.syntax.objects.get_mut(node as usize) {
                object.id = id;
            }
            self.syntax.index.insert(id, node);
        }
        self.touch(at);
    }

    /// The object of the keys the record at `at` holds by syntax.
    fn syntax_node_of(&self, at: u32) -> Option<u32> {
        let record = self.records.get(at as usize)?;
        let node = self.aux_of(record)?.syntax;
        (node != NONE).then_some(node)
    }
}

/// Moves each key of `map` that `renamed` maps (from, to) to its new key, its value kept; the
/// other keys stay. All are taken out before any goes back, so swapped pairs hold. `staged`,
/// emptied first, ends with the keys moved (new key, value).
pub(crate) fn rekey(
    map: &mut FastMap<StableId, u32>,
    renamed: &FastMap<StableId, StableId>,
    staged: &mut Vec<(StableId, u32)>,
) {
    staged.clear();
    for (from, to) in renamed {
        if let Some(value) = map.remove(from) {
            staged.push((*to, value));
        }
    }
    map.extend(staged.iter().copied());
}
