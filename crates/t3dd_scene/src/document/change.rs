//! The changes of a document, one object at a time: what the editions apply (the lot of the
//! editions builds its steps and their inverses on them). Each change carries the revision of
//! the document; the hierarchy and the counts of descendants stay right after each one, in
//! O(depth) for a move. An object read only (its identity twice) refuses every change, and
//! neither gains nor loses a child. A change keeps its buffers in the document, and the
//! buffers are compacted once their dead room passes their live room.

use core::num::NonZeroU32;

use t3dd_base::{FieldPath, IdSource, RawHandle, StableId};
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes};
use t3dd_reflect::Reflect;

use crate::document::Document;
use crate::document::error::DocumentError;
use crate::document::read::{link_child, unlink_child};
use crate::document::store::{
    DocumentKey, Link, NO, NONE, ObjectAux, ObjectRecord, ObjectSlot, TextRange, UNKNOWN, Work,
    YES, flag, id_text, slot_of,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::{holds_entities, map_handles};
use crate::format::KeptReason;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{DocumentClass, DocumentFormat, SourceTree};
use crate::identity::{OrderPlacement, is_order_key, order_key_between};

/// The key a copy never keeps: it names the object of origin, not its copy.
const SOURCE_KEY: &str = "source_key";

/// What a new value of a component took away with the old one: the blocks of the same type
/// kept as they were (an invalid value it corrects), and the fields unknown to the type that
/// lay inside the old value. The step of the edition gives them back on undo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replaced {
    /// The blocks kept of the same stable type name.
    pub blocks: Vec<DroppedBlock>,
    /// The unknown fields inside the old value.
    pub fields: Vec<DroppedField>,
}

/// A block kept that a new value took away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedBlock {
    /// Why it was kept.
    pub reason: KeptReason,
    /// Its stable type name.
    pub type_name: String,
    /// Its version.
    pub version: u32,
    /// Its text, as the file had it.
    pub text: String,
}

/// An unknown field inside a value that a new value took away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedField {
    /// Its type.
    pub key: ComponentKey,
    /// Where it lay in the value.
    pub path: FieldPath,
    /// Its name.
    pub name: String,
    /// Its value, as written.
    pub text: String,
}

impl Document {
    /// A new document of identity `key`: its header holds its format and its identity.
    pub fn create(key: DocumentKey) -> Self {
        let mut document = Self::new();
        let format = DocumentFormat::current(DocumentClass::Scene);
        let mut text = String::new();
        format.write_text(&mut text);
        document.head.set_format(format);
        document.head.begin_head();
        document.head.push_text("format", &text);
        let mut id = [0_u8; t3dd_base::STABLE_ID_TEXT_BYTES];
        document.head.push_text("id", id_text(key.0, &mut id));
        document
    }

    /// Adds the object `id` under `parent` (`None`: a root), named `name`, of order key
    /// `order` among its siblings. Refused when the identity is already an object, or the
    /// parent is read only.
    pub fn insert_object(
        &mut self,
        id: StableId,
        parent: Option<ObjectSlot>,
        name: Option<&str>,
        order: &str,
    ) -> Result<ObjectSlot, DocumentError> {
        if self.index.contains_key(&id) {
            return Err(DocumentError::IdTaken(id));
        }
        let parent_at = match parent {
            Some(parent) => self.writable(parent)?,
            None => NONE,
        };
        let name = name.map(|name| self.store_text(name));
        let order = self.store_text(order);
        self.insert_record(id, parent_at, name, order)
    }

    /// Names `slot` `name` (`None`: no name).
    pub fn set_name(&mut self, slot: ObjectSlot, name: Option<&str>) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let range = self.store_text(name.unwrap_or_default());
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            if record.has(flag::NAMED) {
                self.waste.texts += record.name.len as usize;
            }
            record.name = range;
            record.flags = match name {
                Some(_) => record.flags | flag::NAMED,
                None => record.flags & !flag::NAMED,
            };
            record.revision = revision;
        }
        self.compact_if_wasteful();
        Ok(())
    }

    /// Gives `slot` the order key `order` among its siblings; whether the key is of the digits
    /// `0-9A-Za-z` (another is kept as it is, and said by `false`).
    pub fn set_order(&mut self, slot: ObjectSlot, order: &str) -> Result<bool, DocumentError> {
        let at = self.writable(slot)?;
        self.put_order(at, order);
        self.compact_if_wasteful();
        Ok(is_order_key(order))
    }

    /// Moves `slot` under `parent` (`None`: a root). Refused when `parent` is `slot` or under
    /// it, or when the old or the new parent is read only. The counts of descendants of the
    /// old and the new ancestors follow.
    pub fn set_parent(
        &mut self,
        slot: ObjectSlot,
        parent: Option<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let parent_at = match parent {
            Some(parent) => self.writable(parent)?,
            None => NONE,
        };
        let (old, size) = self
            .records
            .get(at as usize)
            .map_or((NONE, 0), |record| (record.parent, record.descendants + 1));
        self.writable_at(old)?;
        let mut up = parent_at;
        while let Some(record) = self.records.get(up as usize) {
            if up == at {
                return Err(DocumentError::Cycle);
            }
            up = record.parent;
        }
        unlink_child(self, at);
        self.remove_descendants(old, size);
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            record.parent = parent_at;
            record.revision = revision;
        }
        let aux = self
            .records
            .get(at as usize)
            .map_or(NONE, |record| record.aux);
        if let Some(aux) = self.aux.get_mut(aux as usize) {
            aux.written_parent = None;
        }
        link_child(self, parent_at, at);
        self.add_descendants(parent_at, size);
        Ok(())
    }

    /// Gives `slot` the component `value`, of a type of `types`: added, or in place of the one
    /// it has. Its bounds are checked. The blocks of the same type kept as they were, and the
    /// unknown fields that lay inside the old value, are taken away and given back.
    pub fn set_component(
        &mut self,
        slot: ObjectSlot,
        types: &FrozenTypes,
        value: &dyn Reflect,
    ) -> Result<Replaced, DocumentError> {
        let at = self.writable(slot)?;
        let key = types.type_by_name(value.type_desc().stable_name)?;
        let existing = self
            .records
            .get(at as usize)
            .and_then(|record| self.links_of(record).iter().find(|link| link.key == key))
            .map(|link| link.row);
        let column = self.column_mut(types, key)?;
        let row = column.values.push_reflected(value)?;
        match existing {
            Some(old) => {
                // The new value takes the row of the old one: no row of another object moves.
                column.values.swap_remove(old)?;
            }
            None => {
                column.owners.push(at);
                self.push_link(at, Link { key, row });
            }
        }
        let replaced = self.drop_extras(at, key, value.type_desc().stable_name);
        self.touch(at);
        self.compact_if_wasteful();
        Ok(replaced)
    }

    /// Takes the component `key` off `slot`; whether it had one.
    pub fn remove_component(
        &mut self,
        slot: ObjectSlot,
        key: ComponentKey,
    ) -> Result<bool, DocumentError> {
        let at = self.writable(slot)?;
        let removed = self.drop_component(at, key)?;
        if removed {
            self.touch(at);
            self.compact_if_wasteful();
        }
        Ok(removed)
    }

    /// Removes `slot` and every object under it; the count removed. Refused when one of them,
    /// or the parent of `slot`, is read only.
    pub fn remove_subtree(&mut self, slot: ObjectSlot) -> Result<u32, DocumentError> {
        let top = self.writable(slot)?;
        let (parent, size) = self
            .records
            .get(top as usize)
            .map_or((NONE, 0), |record| (record.parent, record.descendants + 1));
        self.writable_at(parent)?;
        let mut subtree = core::mem::take(&mut self.work.subtree);
        subtree.clear();
        self.collect_subtree(top, &mut subtree);
        let removed = self.remove_collected(top, parent, size, &subtree);
        let count = to_u32(subtree.len());
        self.work.subtree = subtree;
        removed?;
        self.compact_if_wasteful();
        Ok(count)
    }

    /// Copies each of `sources` and every object under it under `parent` (`None`: as roots),
    /// with identities drawn from `ids`; the slots of the copies of the sources, in order,
    /// into `out`. A source under another source is copied with it, once. A reference of a
    /// value to an object copied points to its copy; one to an object outside the copy stays.
    /// Kept blocks, unknown fields, comments and the keys and tables held by syntax are copied
    /// too; the key of source is not. All or nothing: a subtree that holds an object read only,
    /// a value whose type does not copy, or an identity drawn that is already an object refuse
    /// the copy before anything is added.
    pub fn copy_subtrees(
        &mut self,
        sources: &[ObjectSlot],
        parent: Option<ObjectSlot>,
        types: &FrozenTypes,
        ids: &mut IdSource,
        out: &mut Vec<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        let parent_at = match parent {
            Some(parent) => self.writable(parent)?,
            None => NONE,
        };
        let mut work = core::mem::take(&mut self.work);
        let copied = self.copy_with(&mut work, sources, parent_at, types, ids, out);
        self.work = work;
        copied?;
        self.compact_if_wasteful();
        Ok(())
    }

    /// Writes into `out` an order key for a new child of `parent` (`None`: a root), placed
    /// right after the sibling `after` (`None`: before every sibling). When no key lies there
    /// (siblings without keys, or of equal keys), the siblings tied at that place get new keys,
    /// in the order they had, with room for the new one (`Renewed`); `renewed_order_keys`
    /// then gives their former keys.
    pub fn order_key_for(
        &mut self,
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
        out: &mut String,
    ) -> Result<OrderPlacement, DocumentError> {
        self.work.renewed.clear();
        self.work.renewed_text.clear();
        let parent_at = match parent {
            Some(parent) => self.at(parent).ok_or(DocumentError::Stale)?,
            None => NONE,
        };
        let after_at = match after {
            Some(after) => Some(self.at(after).ok_or(DocumentError::Stale)?),
            None => None,
        };
        let after_key = after_at.and_then(|at| {
            self.records
                .get(at as usize)
                .map(|r| (self.text(r.order), r.id))
        });
        let mut next: Option<(&str, StableId)> = None;
        let mut child = self.first_child_of(parent_at);
        while let Some(record) = self.records.get(child as usize) {
            let key = (self.text(record.order), record.id);
            let later = after_key.is_none_or(|after| key > after);
            if later && next.is_none_or(|lowest| key < lowest) {
                next = Some(key);
            }
            child = record.next_sibling;
        }
        let before = after_key.map_or("", |(order, _)| order);
        let placement = order_key_between(before, next.map(|(order, _)| order), out);
        if placement != OrderPlacement::Tied {
            return Ok(placement);
        }
        let tied = next.map_or("", |(order, _)| order).to_owned();
        let before = before.to_owned();
        self.renew_orders(parent_at, after_at, &before, &tied, out)?;
        self.compact_if_wasteful();
        Ok(OrderPlacement::Renewed)
    }

    /// The order keys the last `order_key_for` replaced: each sibling and its former key.
    pub fn renewed_order_keys(&self) -> impl Iterator<Item = (ObjectSlot, &str)> + '_ {
        self.work
            .renewed
            .iter()
            .map(|&(at, generation, start, end)| {
                let slot = ObjectSlot::from_raw(RawHandle::new(at, generation));
                let text = self
                    .work
                    .renewed_text
                    .get(start as usize..end as usize)
                    .unwrap_or_default();
                (slot, text)
            })
    }

    // ---- inside ----

    /// The record of `slot`, when it can change.
    pub(crate) fn writable(&self, slot: ObjectSlot) -> Result<u32, DocumentError> {
        let record = self.record(slot).ok_or(DocumentError::Stale)?;
        if record.has(flag::DUPLICATE) {
            return Err(DocumentError::ReadOnly);
        }
        Ok(slot.raw().index())
    }

    /// Refused when the record `at` (`NONE`: no record) is read only.
    fn writable_at(&self, at: u32) -> Result<(), DocumentError> {
        match self.records.get(at as usize) {
            Some(record) if record.has(flag::DUPLICATE) => Err(DocumentError::ReadOnly),
            _ => Ok(()),
        }
    }

    /// The first child of the record `at`, or the first root for `NONE`.
    fn first_child_of(&self, at: u32) -> u32 {
        match self.records.get(at as usize) {
            Some(record) => record.first_child,
            None => self.first_root,
        }
    }

    /// Gives the record `at` the order key `order`, its old key dead.
    fn put_order(&mut self, at: u32, order: &str) {
        let range = self.store_text(order);
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            self.waste.texts += record.order.len as usize;
            record.order = range;
            record.revision = revision;
        }
    }

    /// Gives new keys to the children of `parent_at` tied at the place after `after_at` (their
    /// keys `before` or `tied`), in their order, the key of a new child right after `after_at`
    /// written into `out`.
    fn renew_orders(
        &mut self,
        parent_at: u32,
        after_at: Option<u32>,
        before: &str,
        tied: &str,
        out: &mut String,
    ) -> Result<(), DocumentError> {
        let mut run = core::mem::take(&mut self.work.siblings);
        run.clear();
        let records = &self.records;
        let texts = &self.texts;
        let order_of = |at: u32| {
            records
                .get(at as usize)
                .map_or(("", StableId::from_bits(0)), |record| {
                    let start = record.order.start as usize;
                    (
                        texts
                            .get(start..start + record.order.len as usize)
                            .unwrap_or_default(),
                        record.id,
                    )
                })
        };
        // The bounds: the highest key under the run, the lowest above it.
        let mut lower: Option<&str> = None;
        let mut upper: Option<&str> = None;
        let mut read_only = false;
        let mut child = match records.get(parent_at as usize) {
            Some(record) => record.first_child,
            None => self.first_root,
        };
        while let Some(record) = records.get(child as usize) {
            let (key, _) = order_of(child);
            if key == before || key == tied {
                read_only |= record.has(flag::DUPLICATE);
                run.push(child);
            } else if key < before && lower.is_none_or(|lowest| key > lowest) {
                lower = Some(key);
            } else if key > tied && upper.is_none_or(|highest| key < highest) {
                upper = Some(key);
            }
            child = record.next_sibling;
        }
        run.sort_unstable_by(|&a, &b| order_of(a).cmp(&order_of(b)));
        let mut previous = lower.unwrap_or_default().to_owned();
        let upper = upper.map(str::to_owned);
        if read_only {
            self.work.siblings = run;
            return Err(DocumentError::ReadOnly);
        }
        let mut key = String::new();
        // The new child right after `after_at`, or first when it is not in the run.
        let new_at = after_at
            .and_then(|after| run.iter().position(|&at| at == after))
            .map_or(0, |rank| rank + 1);
        for rank in 0..=run.len() {
            order_key_between(&previous, upper.as_deref(), &mut key);
            if rank == new_at {
                out.clear();
                out.push_str(&key);
            } else if let Some(&at) = run.get(if rank > new_at { rank - 1 } else { rank }) {
                let old = self.records.get(at as usize).copied();
                if let Some(record) = old {
                    let start = to_u32(self.work.renewed_text.len());
                    let former = self.text(record.order).to_owned();
                    self.work.renewed_text.push_str(&former);
                    let end = to_u32(self.work.renewed_text.len());
                    self.work.renewed.push((at, record.generation, start, end));
                }
                self.put_order(at, &key);
            }
            core::mem::swap(&mut previous, &mut key);
        }
        self.work.siblings = run;
        Ok(())
    }

    /// Adds the object `id`, its identity free, under the record `parent_at` (`NONE`: a
    /// root), its name and its order key already in the texts of the document.
    fn insert_record(
        &mut self,
        id: StableId,
        parent_at: u32,
        name: Option<TextRange>,
        order: TextRange,
    ) -> Result<ObjectSlot, DocumentError> {
        let flags = match name {
            Some(_) => flag::LIVE | flag::NAMED,
            None => flag::LIVE,
        };
        let links = to_u32(self.links.len());
        let mut record = ObjectRecord {
            id,
            revision: self.revision,
            name: name.unwrap_or_default(),
            order,
            parent: parent_at,
            first_child: NONE,
            next_sibling: NONE,
            descendants: 0,
            links: (links, links),
            aux: NONE,
            generation: NonZeroU32::MIN,
            flags,
        };
        let at = match self.free.pop() {
            Some(at) => {
                if let Some(slot) = self.records.get_mut(at as usize) {
                    record.generation = slot.generation;
                    *slot = record;
                }
                at
            }
            None => {
                let at = to_u32(self.records.len());
                if at == NONE {
                    return Err(DocumentError::Ecs(EcsError::Full));
                }
                self.records.push(record);
                at
            }
        };
        self.index.insert(id, at);
        link_child(self, parent_at, at);
        self.add_descendants(parent_at, 1);
        Ok(slot_of(at as usize, &record))
    }

    /// Marks the record `at` changed at the revision of the document.
    fn touch(&mut self, at: u32) {
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            record.revision = revision;
        }
    }

    fn add_descendants(&mut self, mut at: u32, count: u32) {
        while let Some(record) = self.records.get_mut(at as usize) {
            record.descendants = record.descendants.saturating_add(count);
            at = record.parent;
        }
    }

    fn remove_descendants(&mut self, mut at: u32, count: u32) {
        while let Some(record) = self.records.get_mut(at as usize) {
            record.descendants = record.descendants.saturating_sub(count);
            at = record.parent;
        }
    }

    /// `top` and every record under it, parents first, appended to `out`.
    fn collect_subtree(&self, top: u32, out: &mut Vec<u32>) {
        let start = out.len();
        out.push(top);
        let mut next = start;
        while let Some(&at) = out.get(next) {
            next += 1;
            let mut child = self
                .records
                .get(at as usize)
                .map_or(NONE, |r| r.first_child);
            while let Some(record) = self.records.get(child as usize) {
                out.push(child);
                child = record.next_sibling;
            }
        }
    }

    /// Removes the records of `subtree` (`top` first, under `parent`, `size` of them).
    fn remove_collected(
        &mut self,
        top: u32,
        parent: u32,
        size: u32,
        subtree: &[u32],
    ) -> Result<(), DocumentError> {
        if subtree.iter().any(|&at| {
            self.records
                .get(at as usize)
                .is_some_and(|record| record.has(flag::DUPLICATE))
        }) {
            return Err(DocumentError::ReadOnly);
        }
        unlink_child(self, top);
        self.remove_descendants(parent, size);
        for &at in subtree {
            // From the last component: each one taken off leaves the others in place.
            while let Some(key) = self
                .records
                .get(at as usize)
                .and_then(|record| self.links_of(record).last())
                .map(|link| link.key)
            {
                self.drop_component(at, key)?;
            }
            self.free_record(at);
        }
        Ok(())
    }

    /// Adds `link` to the components of the record `at`; its range moves to the end of the
    /// links when another lies after it.
    fn push_link(&mut self, at: u32, link: Link) {
        let Some((start, end)) = self.records.get(at as usize).map(|record| record.links) else {
            return;
        };
        let last = to_u32(self.links.len());
        let (start, end) = if end == last {
            (start, end)
        } else {
            self.waste.links += (end - start) as usize;
            copy_within(&mut self.links, (start, end))
        };
        self.links.push(link);
        if let Some(record) = self.records.get_mut(at as usize) {
            record.links = (start, end + 1);
        }
    }

    /// Takes the component `key` off the record `at`: its row given back, the row that takes
    /// its place given to its owner.
    fn drop_component(&mut self, at: u32, key: ComponentKey) -> Result<bool, DocumentError> {
        let Some((start, end)) = self.records.get(at as usize).map(|record| record.links) else {
            return Ok(false);
        };
        let Some(found) = (start..end).find(|&index| {
            self.links
                .get(index as usize)
                .is_some_and(|link| link.key == key)
        }) else {
            return Ok(false);
        };
        let row = self.links.get(found as usize).map_or(NONE, |link| link.row);
        let column = self
            .columns
            .get_mut(usize::from(key.raw()))
            .and_then(Option::as_mut)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        let last = column.values.len().saturating_sub(1);
        column.values.swap_remove(row)?;
        column.owners.swap_remove(row as usize);
        let moved_owner = (row != last)
            .then(|| column.owners.get(row as usize).copied())
            .flatten();
        if let Some(owner) = moved_owner
            && let Some((owner_start, owner_end)) =
                self.records.get(owner as usize).map(|record| record.links)
        {
            for index in owner_start..owner_end {
                if let Some(link) = self.links.get_mut(index as usize)
                    && link.key == key
                    && link.row == last
                {
                    link.row = row;
                }
            }
        }
        if let Some(links) = self.links.get_mut(found as usize..end as usize) {
            links.rotate_left(1);
        }
        if let Some(record) = self.records.get_mut(at as usize) {
            record.links.1 = end - 1;
        }
        self.waste.links += 1;
        Ok(true)
    }

    /// Takes off the record `at` the blocks kept of the stable type name `name`, and the
    /// unknown fields of `key` that lay inside its value; gives them back.
    fn drop_extras(&mut self, at: u32, key: ComponentKey, name: &str) -> Replaced {
        let mut replaced = Replaced::default();
        let Some(aux_at) = self.records.get(at as usize).map(|record| record.aux) else {
            return replaced;
        };
        let Some(aux) = self.aux.get(aux_at as usize).copied() else {
            return replaced;
        };
        let (start, mut end) = aux.kept;
        let mut index = start;
        while index < end {
            let Some(entry) = self.kept.get(index as usize).copied() else {
                break;
            };
            if self.text(entry.type_name) != name {
                index += 1;
                continue;
            }
            replaced.blocks.push(DroppedBlock {
                reason: entry.reason,
                type_name: self.text(entry.type_name).to_owned(),
                version: entry.version,
                text: self.text(entry.text).to_owned(),
            });
            self.waste.texts += (entry.type_name.len + entry.text.len) as usize;
            self.waste.kept += 1;
            if let Some(rest) = self.kept.get_mut(index as usize..end as usize) {
                rest.rotate_left(1);
            }
            end -= 1;
        }
        let kept_end = end;
        let (start, mut end) = aux.unknown;
        let mut index = start;
        while index < end {
            let Some(entry) = self.unknown.get(index as usize).copied() else {
                break;
            };
            if entry.key != key || entry.path.is_empty() {
                index += 1;
                continue;
            }
            replaced.fields.push(DroppedField {
                key: entry.key,
                path: entry.path,
                name: self.text(entry.name).to_owned(),
                text: self.text(entry.text).to_owned(),
            });
            self.waste.texts += (entry.name.len + entry.text.len) as usize;
            self.waste.unknown += 1;
            if let Some(rest) = self.unknown.get_mut(index as usize..end as usize) {
                rest.rotate_left(1);
            }
            end -= 1;
        }
        if let Some(aux) = self.aux.get_mut(aux_at as usize) {
            aux.kept.1 = kept_end;
            aux.unknown.1 = end;
        }
        replaced
    }

    /// Frees the record `at`: its identity forgotten, its room dead, its slot given again with
    /// a new generation, or retired at the last one.
    fn free_record(&mut self, at: u32) {
        let Some(record) = self.records.get(at as usize).copied() else {
            return;
        };
        self.waste.texts += (record.name.len + record.order.len) as usize;
        if let Some(aux) = self.aux.get(record.aux as usize).copied() {
            self.waste.aux += 1;
            self.waste.kept += (aux.kept.1 - aux.kept.0) as usize;
            self.waste.unknown += (aux.unknown.1 - aux.unknown.0) as usize;
            self.waste.comments += (aux.comments.1 - aux.comments.0) as usize;
            self.waste.syntax += usize::from(aux.syntax != NONE);
            self.waste.texts += aux.source_key.map_or(0, |key| key.len as usize);
        }
        let Some(record) = self.records.get_mut(at as usize) else {
            return;
        };
        let id = record.id;
        record.flags = 0;
        record.first_child = NONE;
        record.next_sibling = NONE;
        record.parent = NONE;
        record.aux = NONE;
        let retired = match record.generation.checked_add(1) {
            Some(next) => {
                record.generation = next;
                false
            }
            None => {
                record.flags = flag::RETIRED;
                true
            }
        };
        if self.index.get(&id) == Some(&at) {
            self.index.remove(&id);
        }
        if !retired {
            self.free.push(at);
        }
    }

    /// The copy of `copy_subtrees`, its buffers in `work`.
    fn copy_with(
        &mut self,
        work: &mut Work,
        sources: &[ObjectSlot],
        parent_at: u32,
        types: &FrozenTypes,
        ids: &mut IdSource,
        out: &mut Vec<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        // The sources marked; a source with a source above it is copied with it.
        const SOURCE: u8 = 1;
        const TOP: u8 = 2;
        work.marks.clear();
        work.marks.resize(self.records.len(), 0);
        for &source in sources {
            let at = self.at(source).ok_or(DocumentError::Stale)?;
            if let Some(mark) = work.marks.get_mut(at as usize) {
                *mark = SOURCE;
            }
        }
        work.tops.clear();
        for &source in sources {
            let at = source.raw().index();
            if work.marks.get(at as usize) == Some(&TOP) {
                continue;
            }
            let mut up = self.records.get(at as usize).map_or(NONE, |r| r.parent);
            let mut held = false;
            while let Some(record) = self.records.get(up as usize) {
                if work.marks.get(up as usize).is_some_and(|&mark| mark != 0) {
                    held = true;
                    break;
                }
                up = record.parent;
            }
            if !held {
                if let Some(mark) = work.marks.get_mut(at as usize) {
                    *mark = TOP;
                }
                work.tops.push(at);
            }
        }
        work.subtree.clear();
        for index in 0..work.tops.len() {
            if let Some(&top) = work.tops.get(index) {
                self.collect_subtree(top, &mut work.subtree);
            }
        }
        // Everything checked before anything is added.
        for index in 0..work.subtree.len() {
            let Some(record) = work
                .subtree
                .get(index)
                .and_then(|&at| self.records.get(at as usize))
            else {
                continue;
            };
            if record.has(flag::DUPLICATE) {
                return Err(DocumentError::ReadOnly);
            }
            for &link in self.links_of(record) {
                self.check_copies(work, types, link)?;
            }
        }
        work.new_ids.clear();
        for &at in &work.subtree {
            let Some(record) = self.records.get(at as usize) else {
                continue;
            };
            let new = ids.next();
            if self.index.contains_key(&new) {
                return Err(DocumentError::IdTaken(new));
            }
            work.new_ids.insert(record.id, new);
        }
        work.placed.clear();
        for index in 0..work.subtree.len() {
            let Some(at) = work.subtree.get(index).copied() else {
                continue;
            };
            let Some(record) = self.records.get(at as usize).copied() else {
                continue;
            };
            let new_id = work.new_ids.get(&record.id).copied().unwrap_or(record.id);
            let is_top = work.marks.get(at as usize) == Some(&TOP);
            let under = if is_top {
                parent_at
            } else {
                work.placed
                    .get(&record.parent)
                    .copied()
                    .unwrap_or(parent_at)
            };
            // The texts never change in place: the copy shares the name and the order key.
            let name = record.has(flag::NAMED).then_some(record.name);
            let copy = self.insert_record(new_id, under, name, record.order)?;
            let copy_at = copy.raw().index();
            work.placed.insert(at, copy_at);
            for index in record.links.0..record.links.1 {
                let Some(&link) = self.links.get(index as usize) else {
                    continue;
                };
                self.copy_component(copy_at, link, types, work)?;
            }
            self.copy_aux(&record, copy_at, new_id, &mut work.syntax);
            if is_top {
                out.push(copy);
            }
        }
        Ok(())
    }

    /// Refused when the values of the type of `link` do not copy: tried once per type.
    fn check_copies(
        &self,
        work: &mut Work,
        types: &FrozenTypes,
        link: Link,
    ) -> Result<(), DocumentError> {
        let index = usize::from(link.key.raw());
        if work.copies.len() <= index {
            work.copies.resize(index + 1, UNKNOWN);
        }
        if work.copies.get(index) == Some(&UNKNOWN) {
            let holder = scratch_column(&mut work.columns, types, link.key)?;
            let column = self
                .column(link.key)
                .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
            let copies = match column.values.copy_rows_to(&[link.row], &mut **holder) {
                Ok(()) => {
                    holder.swap_remove(0)?;
                    YES
                }
                Err(EcsError::NotCopyable) => NO,
                Err(error) => return Err(DocumentError::Ecs(error)),
            };
            if let Some(mark) = work.copies.get_mut(index) {
                *mark = copies;
            }
        }
        if work.copies.get(index) == Some(&NO) {
            return Err(DocumentError::Ecs(EcsError::NotCopyable));
        }
        Ok(())
    }

    /// Copies the component `link` to the record `to`, its references to copied objects
    /// pointing to their copies.
    fn copy_component(
        &mut self,
        to: u32,
        link: Link,
        types: &FrozenTypes,
        work: &mut Work,
    ) -> Result<(), DocumentError> {
        let index = usize::from(link.key.raw());
        if work.holds.len() <= index {
            work.holds.resize(index + 1, UNKNOWN);
        }
        let Work {
            new_ids,
            holds,
            seen,
            columns,
            ..
        } = work;
        let column = self
            .columns
            .get(index)
            .and_then(Option::as_ref)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        let desc = column.values.desc();
        let holding = match holds.get(index).copied() {
            Some(YES) => true,
            Some(NO) => false,
            _ => {
                let found = holds_entities(desc, seen);
                if let Some(mark) = holds.get_mut(index) {
                    *mark = if found { YES } else { NO };
                }
                found
            }
        };
        let new_ids = &*new_ids;
        let holder = scratch_column(columns, types, link.key)?;
        column.values.copy_rows_to(&[link.row], &mut **holder)?;
        let references = &mut self.references;
        if holding && let Some(value) = holder.row_mut(0) {
            map_handles(value, &mut |handle: RawHandle| match references
                .id_of_handle(handle)
                .and_then(|id| new_ids.get(&id))
            {
                Some(&new) => references.handle_of_id(new),
                None => handle,
            })
            .map_err(|error| DocumentError::Ecs(EcsError::Reflect(error)))?;
        }
        let row = {
            let value = holder
                .row(0)
                .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
            let column = self.column_mut(types, link.key)?;
            let row = column.values.push_reflected(value)?;
            column.owners.push(to);
            row
        };
        holder.swap_remove(0)?;
        self.push_link(to, Link { key: link.key, row });
        Ok(())
    }

    /// Copies what the record `record` has besides its record to the record `to`, of identity
    /// `id`: its kept blocks, unknown fields and comments (their texts shared), its keys and
    /// tables held by syntax but its key of source, which names the object of origin.
    fn copy_aux(&mut self, record: &ObjectRecord, to: u32, id: StableId, scratch: &mut SourceTree) {
        let Some(aux) = self.aux_of(record).copied() else {
            return;
        };
        let kept = copy_within(&mut self.kept, aux.kept);
        let unknown = copy_within(&mut self.unknown, aux.unknown);
        let comments = copy_within(&mut self.comments, aux.comments);
        let syntax = match self.syntax.objects().get(aux.syntax as usize).copied() {
            Some(object) => {
                scratch.clear();
                copy_object(&self.syntax, &object, id, &[SOURCE_KEY], scratch);
                match scratch.objects().first().copied() {
                    Some(copied) => copy_object(scratch, &copied, id, &[], &mut self.syntax),
                    None => NONE,
                }
            }
            None => NONE,
        };
        if let Some(target) = self.aux_mut(to) {
            *target = ObjectAux {
                syntax,
                written_parent: None,
                kept,
                unknown,
                comments,
                source_key: None,
            };
        }
    }
}

/// The scratch column of the type `key` among `columns`, made at its first use.
fn scratch_column<'w>(
    columns: &'w mut Vec<Option<Box<dyn t3dd_ecs::DetachedColumn>>>,
    types: &FrozenTypes,
    key: ComponentKey,
) -> Result<&'w mut Box<dyn t3dd_ecs::DetachedColumn>, DocumentError> {
    let index = usize::from(key.raw());
    if columns.len() <= index {
        columns.resize_with(index + 1, || None);
    }
    let slot = columns
        .get_mut(index)
        .ok_or(DocumentError::Ecs(EcsError::UnknownType))?;
    if slot.is_none() {
        *slot = Some(types.decl(key)?.detached());
    }
    slot.as_mut()
        .ok_or(DocumentError::Ecs(EcsError::UnknownType))
}

/// Appends a copy of the entries `range` of `list` to it; the range of the copy.
fn copy_within<T: Clone>(list: &mut Vec<T>, (start, end): (u32, u32)) -> (u32, u32) {
    let from = to_u32(list.len());
    if start < end && end as usize <= list.len() {
        list.extend_from_within(start as usize..end as usize);
    }
    (from, to_u32(list.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thousand_renames_keep_the_texts_bounded() -> Result<(), DocumentError> {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let slot = document.insert_object(StableId::from_parts(1, 2), None, Some("Start"), "a0")?;
        let mut name = String::new();
        for rank in 0..1000_u32 {
            name.clear();
            name.push_str("Name ");
            name.push_str(&rank.to_string());
            document.set_name(slot, Some(&name))?;
        }
        assert_eq!(document.name(slot), Some("Name 999"));
        assert!(document.texts.len() < 64, "{}", document.texts.len());
        Ok(())
    }
}
