//! What the document answers about its objects (docs/design/scene.md §3.8, §3.20, §3.22.2):
//! the readable path of an object and the objects a path names, a reference resolved, a free
//! name among siblings, the stable path of an element of a screen, the order key of a new
//! sibling, the objects of a key of source.

use t3dd_base::{BaseError, STABLE_ID_TEXT_BYTES};

use crate::document::store::{Document, NONE, ObjectSlot, flag};
use crate::identity::{
    LookupError, ObjectRef, OrderPlacement, order_key_between, path_segments, segment_is,
    write_segment,
};

impl Document {
    /// Writes the readable path of `slot` into `out`: `/<name>/<name>…` from its root; an
    /// object without a name is written by its identity. Nothing for a slot removed.
    pub fn write_path(&self, slot: ObjectSlot, out: &mut String) {
        let mut chain = Vec::new();
        let mut at = self.at(slot).unwrap_or(NONE);
        while let Some(record) = self.records.get(at as usize) {
            chain.push(at);
            at = record.parent;
        }
        for &at in chain.iter().rev() {
            out.push('/');
            self.write_name_segment(at, out);
        }
    }

    /// Writes the stable path of `slot` into `out`: the identity of the document, then the
    /// identities from its root to it, separated by `/`. Neither a rename nor a reorder of
    /// siblings changes it: what the commands of a screen name an element by.
    pub fn write_stable_path(&self, slot: ObjectSlot, out: &mut String) {
        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
        if let Some(key) = self.key() {
            key.0.write_text(&mut text);
            out.push_str(core::str::from_utf8(&text).unwrap_or_default());
        }
        let mut chain = Vec::new();
        let mut at = self.at(slot).unwrap_or(NONE);
        while let Some(record) = self.records.get(at as usize) {
            chain.push(record.id);
            at = record.parent;
        }
        for id in chain.iter().rev() {
            out.push('/');
            id.write_text(&mut text);
            out.push_str(core::str::from_utf8(&text).unwrap_or_default());
        }
    }

    /// The objects the path `path` names, into `out` (emptied first): one, several (siblings
    /// of the same name), or none.
    pub fn find_path(&self, path: &str, out: &mut Vec<ObjectSlot>) -> Result<(), BaseError> {
        out.clear();
        let segments = path_segments(path)?;
        let mut level = Vec::new();
        let mut next = Vec::new();
        level.push(NONE);
        for segment in segments {
            next.clear();
            for &parent in &level {
                let mut child = match self.records.get(parent as usize) {
                    Some(record) => record.first_child,
                    None => self.first_root,
                };
                while let Some(record) = self.records.get(child as usize) {
                    if self.segment_names(child, segment) {
                        next.push(child);
                    }
                    child = record.next_sibling;
                }
            }
            core::mem::swap(&mut level, &mut next);
            if level.is_empty() {
                return Ok(());
            }
        }
        out.extend(level.iter().filter_map(|&at| self.slot_at(at)));
        Ok(())
    }

    /// The one object `reference` names in this document: by its identity, or by its path. A
    /// handle names an entity of a world, which the projection resolves: not found here.
    pub fn resolve(&self, reference: &ObjectRef) -> Result<ObjectSlot, LookupError> {
        match reference {
            ObjectRef::Stable(id) => self.find(*id).ok_or(LookupError::NotFound),
            ObjectRef::Path { path, .. } => {
                let mut found = Vec::new();
                self.find_path(path, &mut found)
                    .map_err(LookupError::Invalid)?;
                match found.as_slice() {
                    [] => Err(LookupError::NotFound),
                    [one] => Ok(*one),
                    many => Err(LookupError::Ambiguous {
                        count: u32::try_from(many.len()).unwrap_or(u32::MAX),
                    }),
                }
            }
            ObjectRef::Handle(_) => Err(LookupError::NotFound),
        }
    }

    /// Writes into `out` (emptied first) a name for a new child of `parent` (`None`: a root)
    /// that none of its siblings has: `base` when free, otherwise `base` and the lowest number
    /// from 2 not taken (`Crate 2`), a number already ending `base` replaced.
    pub fn free_name(&self, parent: Option<ObjectSlot>, base: &str, out: &mut String) {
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
        let mut taken = Vec::new();
        let mut base_taken = false;
        for sibling in self.children(parent) {
            let Some(name) = self.name(sibling) else {
                continue;
            };
            if name == base {
                base_taken = true;
            }
            if let Some(number) = name
                .strip_prefix(stem)
                .and_then(|rest| rest.strip_prefix(' '))
                .and_then(|number| number.parse::<usize>().ok())
                && number >= 2
            {
                if taken.len() <= number {
                    taken.resize(number + 1, false);
                }
                if let Some(mark) = taken.get_mut(number) {
                    *mark = true;
                }
            }
        }
        if !base_taken {
            out.push_str(base);
            return;
        }
        let number = (2..).find(|&number| !taken.get(number).copied().unwrap_or(false));
        out.push_str(stem);
        out.push(' ');
        out.push_str(&number.unwrap_or(2).to_string());
    }

    /// Writes into `out` an order key for a new child of `parent` (`None`: a root), placed
    /// right after the sibling `after` (`None`: before every sibling). Siblings of equal keys
    /// are ordered by identity.
    pub fn order_key_for(
        &self,
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
        out: &mut String,
    ) -> Result<OrderPlacement, BaseError> {
        let after = after.and_then(|slot| {
            self.record(slot)
                .map(|record| (record.id, self.text(record.order)))
        });
        let mut next: Option<(&str, t3dd_base::StableId)> = None;
        for sibling in self.children(parent) {
            let Some(record) = self.record(sibling) else {
                continue;
            };
            let key = (self.text(record.order), record.id);
            let later = match after {
                Some((id, order)) => key > (order, id),
                None => true,
            };
            if later && next.is_none_or(|lowest| key < lowest) {
                next = Some(key);
            }
        }
        let before = after.map_or("", |(_, order)| order);
        match next {
            Some((order, _)) if order == before => {
                out.clear();
                out.push_str(order);
                Ok(OrderPlacement::Tied)
            }
            Some((order, _)) => order_key_between(before, Some(order), out),
            None => order_key_between(before, None, out),
        }
    }

    /// The objects whose key of source is `key`.
    pub fn find_source_key<'d>(&'d self, key: &'d str) -> impl Iterator<Item = ObjectSlot> + 'd {
        self.slots()
            .filter(move |&slot| self.source_key(slot) == Some(key))
    }

    /// Writes the segment of the record `at`: its name escaped, or its identity.
    fn write_name_segment(&self, at: u32, out: &mut String) {
        let Some(record) = self.records.get(at as usize) else {
            return;
        };
        if record.has(flag::NAMED) {
            write_segment(self.text(record.name), out);
        } else {
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            record.id.write_text(&mut text);
            out.push_str(core::str::from_utf8(&text).unwrap_or_default());
        }
    }

    /// Whether the segment `segment` names the record `at`.
    fn segment_names(&self, at: u32, segment: &str) -> bool {
        let Some(record) = self.records.get(at as usize) else {
            return false;
        };
        if record.has(flag::NAMED) {
            segment_is(segment, self.text(record.name))
        } else {
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            record.id.write_text(&mut text);
            segment == core::str::from_utf8(&text).unwrap_or_default()
        }
    }
}
