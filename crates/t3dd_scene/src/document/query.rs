//! What the document answers about its objects (docs/design/scene.md §3.8, §3.20, §3.22.2):
//! the readable path of an object and the objects a path names, a reference resolved, a free
//! name among siblings, the stable path of an element of a screen, the objects of a key of
//! source. A lookup reads the document without changing it and allocates nothing: it walks
//! the hierarchy by its links, and writes a path by windows of ancestors held on the stack.

use core::fmt::Write as _;

use t3dd_base::{BaseError, DECIMAL_64_BYTES, STABLE_ID_TEXT_BYTES};

use crate::document::store::{
    Document, KeyHolder, NONE, ObjectSlot, flag, id_text, source_key_hash,
};
use crate::identity::{
    LookupError, ObjectRef, PathSegments, path_segments, segment_is, write_segment,
};
use crate::settings::QUERY_ANCESTOR_WINDOW;

/// The ancestors a path is written from at a time, held on the stack: a deeper object takes
/// a walk up per window (`scene.query.ancestor_window`, a build setting).
const PATH_WINDOW: usize = QUERY_ANCESTOR_WINDOW;

/// Fixed (format): the first number a free name takes after its base (`Crate 2`): the base
/// alone is the first of its siblings, the form of the names written in the document (§3.8).
const FIRST_FREE_NUMBER: usize = 2;

impl Document {
    /// Writes the readable path of `slot` into `out`: `/<name>/<name>…` from its root; an
    /// object without a name, or with an empty one, is written by its identity. Nothing for a
    /// slot removed.
    pub fn write_path(&self, slot: ObjectSlot, out: &mut String) {
        self.write_chain(slot, out, |document, at, out| {
            document.write_name_segment(at, out);
        });
    }

    /// Writes the stable path of `slot` into `out`: the identity of the document, then the
    /// identities from its root to it, separated by `/`. Neither a rename nor a reorder of
    /// siblings changes it: what the commands of a screen name an element by.
    pub fn write_stable_path(&self, slot: ObjectSlot, out: &mut String) {
        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
        if let Some(key) = self.key() {
            out.push_str(id_text(key.0, &mut text));
        }
        self.write_chain(slot, out, |document, at, out| {
            if let Some(record) = document.records.get(at as usize) {
                let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                out.push_str(id_text(record.id, &mut text));
            }
        });
    }

    /// The objects the path `path` names, into `out` (emptied first): one, several (siblings
    /// of the same name), or none.
    pub fn find_path(&self, path: &str, out: &mut Vec<ObjectSlot>) -> Result<(), BaseError> {
        out.clear();
        let segments = path_segments(path)?;
        self.each_path_match(&segments, &mut |at| {
            if let Some(slot) = self.slot_at(at) {
                out.push(slot);
            }
        });
        Ok(())
    }

    /// The one object `reference` names in this document: by its identity, or by its path
    /// (`Ambiguous` when several do: `find_path` gives them). A path that names another
    /// document finds nothing here. A handle names an entity of a world, which the projection
    /// resolves: not found here.
    pub fn resolve(&self, reference: &ObjectRef) -> Result<ObjectSlot, LookupError> {
        match reference {
            ObjectRef::Stable(id) => self.find(*id).ok_or(LookupError::NotFound),
            ObjectRef::Path {
                document: Some(document),
                ..
            } if self.key() != Some(*document) => Err(LookupError::NotFound),
            ObjectRef::Path { path, .. } => {
                let segments = path_segments(path).map_err(LookupError::Invalid)?;
                let mut first = None;
                let mut count = 0_u32;
                self.each_path_match(&segments, &mut |at| {
                    first = first.or(Some(at));
                    count = count.saturating_add(1);
                });
                match (count, first.and_then(|at| self.slot_at(at))) {
                    (1, Some(slot)) => Ok(slot),
                    (0, _) | (_, None) => Err(LookupError::NotFound),
                    (count, _) => Err(LookupError::Ambiguous { count }),
                }
            }
            ObjectRef::Handle(_) => Err(LookupError::NotFound),
        }
    }

    /// Writes into `out` (emptied first) a name for a new child of `parent` (`None`: a root)
    /// that none of its siblings has: `base` when free, otherwise `base` and the lowest number
    /// from 2 not taken (`Crate 2`), a number already ending `base` replaced. A number past
    /// the count of siblings and two cannot be the lowest free: it is not even read.
    pub fn free_name(&mut self, parent: Option<ObjectSlot>, base: &str, out: &mut String) {
        out.clear();
        let stem = match base.rsplit_once(' ') {
            Some((stem, number))
                if !stem.is_empty()
                    && !number.is_empty()
                    && number.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                stem
            }
            _ => base,
        };
        let siblings = self.children(parent).count();
        let highest = siblings.saturating_add(FIRST_FREE_NUMBER);
        let mut taken = core::mem::take(&mut self.work.taken);
        taken.clear();
        taken.resize(highest.saturating_add(1), false);
        let mut base_taken = false;
        for sibling in self.children(parent) {
            let Some(name) = self.name(sibling) else {
                continue;
            };
            base_taken |= name == base;
            let number = name
                .strip_prefix(stem)
                .and_then(|rest| rest.strip_prefix(' '))
                .filter(|digits| {
                    !digits.is_empty()
                        && digits.len() <= MAX_NUMBER_DIGITS
                        && digits.bytes().all(|byte| byte.is_ascii_digit())
                })
                .and_then(|digits| digits.parse::<u64>().ok())
                .and_then(|number| usize::try_from(number).ok())
                .filter(|&number| number <= highest);
            if let Some(mark) = number.and_then(|number| taken.get_mut(number)) {
                *mark = true;
            }
        }
        if base_taken {
            let number = (FIRST_FREE_NUMBER..=highest)
                .find(|&number| !taken.get(number).copied().unwrap_or(false))
                .unwrap_or(highest);
            // Writing to a `String` never fails.
            let _ = write!(out, "{stem} {number}");
        } else {
            out.push_str(base);
        }
        self.work.taken = taken;
    }

    /// The objects whose key of source is `key`: one lookup by the hash of the key, and a walk
    /// of the auxiliary records only when several objects hold that hash.
    pub fn find_source_key<'d>(&'d self, key: &'d str) -> impl Iterator<Item = ObjectSlot> + 'd {
        let holder = self.source_keys.get(&source_key_hash(key)).copied();
        let one = match holder {
            Some(KeyHolder::One(at)) => Some(at),
            _ => None,
        }
        .filter(|&at| self.source_key_at(at) == Some(key))
        .and_then(|at| self.slot_at(at));
        let several = (holder == Some(KeyHolder::Several))
            .then(|| {
                self.aux.iter().enumerate().filter_map(move |(index, aux)| {
                    self.step();
                    let at = aux.owner;
                    let own = self
                        .records
                        .get(at as usize)
                        .is_some_and(|record| record.aux as usize == index);
                    (own && self.source_key_at(at) == Some(key))
                        .then(|| self.slot_at(at))
                        .flatten()
                })
            })
            .into_iter()
            .flatten();
        one.into_iter().chain(several)
    }

    /// Calls `each` with each record the path of `segments` names, by a walk of the hierarchy
    /// that only goes down a matching object: no buffer.
    fn each_path_match(&self, segments: &PathSegments<'_>, each: &mut dyn FnMut(u32)) {
        let count = segments.segment_count();
        let mut depth = 0_usize;
        // The segment of this depth, cut once per change of depth, not once per sibling: going
        // down reads the next one from `below`, going up cuts the path again.
        let mut below = segments.clone();
        let mut segment = below.next();
        let mut list_parent = NONE;
        let mut at = self.first_root;
        loop {
            if let Some(record) = self.records.get(at as usize) {
                if segment.is_some_and(|segment| self.segment_names(at, segment)) {
                    if depth + 1 == count {
                        each(at);
                    } else if record.first_child != NONE {
                        list_parent = at;
                        at = record.first_child;
                        depth += 1;
                        segment = below.next();
                        continue;
                    }
                }
                at = record.next_sibling;
                continue;
            }
            // The list is done: back to the parent, then its next sibling.
            if depth == 0 {
                return;
            }
            depth -= 1;
            below = segments.clone();
            segment = below.nth(depth);
            let Some(parent) = self.records.get(list_parent as usize) else {
                return;
            };
            at = parent.next_sibling;
            list_parent = parent.parent;
        }
    }

    /// Writes `/` and the segment `segment` gives of each record from the root down to `slot`.
    fn write_chain(
        &self,
        slot: ObjectSlot,
        out: &mut String,
        segment: impl Fn(&Self, u32, &mut String),
    ) {
        self.write_chain_in::<PATH_WINDOW>(slot, out, segment);
    }

    /// `write_chain` with a window of `WINDOW` ancestors.
    fn write_chain_in<const WINDOW: usize>(
        &self,
        slot: ObjectSlot,
        out: &mut String,
        segment: impl Fn(&Self, u32, &mut String),
    ) {
        const { assert!(WINDOW > 0, "a window holds an ancestor at least") };
        let Some(leaf) = self.at(slot) else {
            return;
        };
        let parent = |at: u32| self.records.get(at as usize).map_or(NONE, |r| r.parent);
        // One walk up per window: what the tests count.
        self.step();
        // The walk that counts the depth keeps the ancestors in the window as it goes, round
        // and round: the last kept are the nearest to the root, those written first. A path
        // that fits the window takes this walk alone.
        let mut window = [NONE; WINDOW];
        let mut depth = 0_usize;
        let mut place = 0_usize;
        let mut up = leaf;
        while up != NONE {
            if let Some(kept) = window.get_mut(place) {
                *kept = up;
            }
            place += 1;
            if place == WINDOW {
                place = 0;
            }
            depth += 1;
            up = parent(up);
        }
        // The root lies just before `place`, the farthest kept from it just after.
        let first = WINDOW.min(depth);
        for back in 0..first {
            if let Some(&at) = window.get((place + WINDOW - 1 - back) % WINDOW) {
                out.push('/');
                segment(self, at, out);
            }
        }
        // Past the window, each slice nearer the leaf walks up from the leaf again.
        let mut written = first;
        while written < depth {
            self.step();
            let take = WINDOW.min(depth - written);
            // The nearest of this window lies `near` steps above the leaf.
            let near = depth - written - take;
            let mut at = leaf;
            for _ in 0..near {
                at = parent(at);
            }
            for place in window.iter_mut().take(take).rev() {
                *place = at;
                at = parent(at);
            }
            for &at in window.iter().take(take) {
                out.push('/');
                segment(self, at, out);
            }
            written += take;
        }
    }

    /// Writes the segment of the record `at`: its name escaped, or its identity when it has
    /// none or an empty one.
    fn write_name_segment(&self, at: u32, out: &mut String) {
        let Some(record) = self.records.get(at as usize) else {
            return;
        };
        if record.has(flag::NAMED) && record.name.len > 0 {
            write_segment(self.text(record.name), out);
        } else {
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            out.push_str(id_text(record.id, &mut text));
        }
    }

    /// Whether the segment `segment` names the record `at`.
    fn segment_names(&self, at: u32, segment: &str) -> bool {
        let Some(record) = self.records.get(at as usize) else {
            return false;
        };
        if record.has(flag::NAMED) && record.name.len > 0 {
            segment_is(segment, self.text(record.name))
        } else {
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            segment == id_text(record.id, &mut text)
        }
    }
}

/// The most digits of a number of a name that is read, those of a decimal number of 64 bits:
/// past them, it cannot be the lowest free number of any list of siblings the document can
/// hold.
const MAX_NUMBER_DIGITS: usize = DECIMAL_64_BYTES;

#[cfg(test)]
mod tests {
    use t3dd_base::StableId;

    #[test]
    fn a_path_of_another_document_finds_nothing_here() -> Result<(), DocumentError> {
        let own = DocumentKey(StableId::from_parts(1, 1));
        let mut document = Document::create(own);
        let slot = document.insert_object(StableId::from_parts(1, 2), None, None, Some("A"), "")?;
        let path = |document| crate::identity::ObjectRef::Path {
            document,
            path: "/A".to_owned(),
        };
        assert_eq!(document.resolve(&path(Some(own))), Ok(slot));
        assert_eq!(document.resolve(&path(None)), Ok(slot));
        let other = DocumentKey(StableId::from_parts(1, 9));
        assert_eq!(
            document.resolve(&path(Some(other))),
            Err(crate::identity::LookupError::NotFound)
        );
        Ok(())
    }

    use super::PATH_WINDOW;
    use crate::document::{Document, DocumentError, DocumentKey, ObjectSlot};

    /// A chain of `depth` objects named `n0` from the root down, its leaf, and its path.
    fn chain(depth: usize) -> Result<(Document, ObjectSlot, String), DocumentError> {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut parent = None;
        let mut expected = String::new();
        for rank in 0..depth {
            let name = format!("n{rank}");
            expected.push('/');
            expected.push_str(&name);
            let id = StableId::from_parts(1, u64::try_from(rank).unwrap_or(u64::MAX) + 2);
            parent = Some(document.insert_object(id, parent, None, Some(&name), "a0")?);
        }
        let leaf = parent.ok_or(DocumentError::Stale)?;
        Ok((document, leaf, expected))
    }

    /// Writes the path of the leaf of a chain of `depth` with a window of `WINDOW`: the same
    /// path whatever the window, in one walk up per window, the walk that counts the depth
    /// included.
    fn walks_per_window<const WINDOW: usize>(depth: usize) -> Result<(), DocumentError> {
        let (document, leaf, expected) = chain(depth)?;
        let mut out = String::new();
        document.steps.set(0);
        document.write_chain_in::<WINDOW>(leaf, &mut out, |document, at, out| {
            document.write_name_segment(at, out);
        });
        assert_eq!(out, expected, "window {WINDOW}, depth {depth}");
        let walks = u64::try_from(depth.div_ceil(WINDOW)).unwrap_or(u64::MAX);
        assert_eq!(
            document.steps.get(),
            walks,
            "window {WINDOW}, depth {depth}"
        );
        Ok(())
    }

    #[test]
    fn a_path_takes_one_walk_up_per_window_its_count_included() -> Result<(), DocumentError> {
        for depth in [
            1,
            2,
            3,
            4,
            7,
            PATH_WINDOW,
            PATH_WINDOW + 1,
            2 * PATH_WINDOW + 1,
        ] {
            walks_per_window::<1>(depth)?;
            walks_per_window::<3>(depth)?;
            walks_per_window::<PATH_WINDOW>(depth)?;
        }
        // The path the real window writes.
        let (document, leaf, expected) = chain(2 * PATH_WINDOW + 1)?;
        let mut out = String::new();
        document.write_path(leaf, &mut out);
        assert_eq!(out, expected);
        Ok(())
    }
}
