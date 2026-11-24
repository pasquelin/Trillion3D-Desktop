//! The changes of a document, one object at a time: what the editions apply (the lot of the
//! editions builds its steps and their inverses on them). Each change carries the revision of
//! the document; the hierarchy and the counts of descendants stay right after each one, in
//! O(depth) for a move. An object read only (its identity twice) refuses every change, and
//! neither gains nor loses a child. A change keeps its buffers in the document, and the
//! buffers are compacted once their dead room passes their live room.

use core::num::NonZeroU32;

use t3dd_base::{BaseError, FieldPath, IdSource, RawHandle, StableId};
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes};
use t3dd_reflect::Reflect;

use crate::document::Document;
use crate::document::error::DocumentError;
use crate::document::read::{link_child, unlink_child};
use crate::document::store::{
    DocumentKey, Link, NO, NONE, ObjectAux, ObjectRecord, ObjectSlot, TextRange, UNKNOWN, Work,
    YES, flag, id_text, slot_of, text_in,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::map_handles;
use crate::format::KeptReason;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{DocumentClass, DocumentFormat, SourceTree};
use crate::identity::{OrderPlacement, is_order_key, order_key_between};

/// The key a copy never keeps: it names the object of origin, not its copy.
const SOURCE_KEY: &str = "source_key";

/// The form `set_order` expects, as its refusal says it.
const ORDER_KEY_FORM: &str = "an order key of the digits 0-9A-Za-z";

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

    /// Gives `slot` the order key `order` among its siblings; whether the key changed. A key
    /// outside the digits `0-9A-Za-z` is refused (one read from a file is kept, and said).
    pub fn set_order(&mut self, slot: ObjectSlot, order: &str) -> Result<bool, DocumentError> {
        let at = self.writable(slot)?;
        if !is_order_key(order) {
            return Err(DocumentError::Text(BaseError::TextInvalid {
                expected: ORDER_KEY_FORM,
            }));
        }
        let same = self
            .records
            .get(at as usize)
            .is_some_and(|record| self.text(record.order) == order);
        if same {
            return Ok(false);
        }
        self.put_order(at, order);
        self.compact_if_wasteful();
        Ok(true)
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
    /// in the order they had, with room for the new one, and so do the groups of siblings above
    /// taken in until the keys fit (`Renewed`); `renewed_order_keys` then gives the former key
    /// of every sibling renewed. Under a parent read only, nothing is renewed: refused.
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
        self.writable_at(parent_at)?;
        if !self.renew_orders(parent_at, after_at, out)? {
            return Ok(OrderPlacement::Tied);
        }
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

    /// Gives new keys to the children of `parent_at` around the place right after `after_at`
    /// (`None`: first), where no key lies, in their order; the key of a new child at that place
    /// written into `out`. The run renewed holds the siblings of the key before and of the key
    /// after, then takes in the siblings above, key by key, until the keys fit (with no bound
    /// above, they always do); its keys are spread by halves between its bounds, so that their
    /// length grows as the logarithm of their count. Every key renewed is recorded for
    /// `renewed_order_keys`. `false`, nothing changed, when no key fits even with every group
    /// above taken in.
    fn renew_orders(
        &mut self,
        parent_at: u32,
        after_at: Option<u32>,
        out: &mut String,
    ) -> Result<bool, DocumentError> {
        let mut sorted = core::mem::take(&mut self.work.siblings);
        let mut text = core::mem::take(&mut self.work.spread_text);
        let mut keys = core::mem::take(&mut self.work.spread);
        let mut spans = core::mem::take(&mut self.work.spans);
        let mut key = core::mem::take(&mut self.work.spread_key);
        sorted.clear();
        let records = &self.records;
        let texts = &self.texts;
        let order_of = |at: u32| {
            records
                .get(at as usize)
                .map_or(("", StableId::from_bits(0)), |record| {
                    (text_in(texts, record.order), record.id)
                })
        };
        let mut child = self.first_child_of(parent_at);
        while let Some(record) = records.get(child as usize) {
            sorted.push(child);
            child = record.next_sibling;
        }
        sorted.sort_unstable_by(|&a, &b| order_of(a).cmp(&order_of(b)));
        let key_at = |rank: usize| sorted.get(rank).map_or("", |&at| order_of(at).0);
        let count = sorted.len();
        let place = after_at
            .and_then(|after| sorted.iter().position(|&at| at == after))
            .map_or(0, |rank| rank + 1);
        // The run: the siblings of the key before, those of the key after.
        let mut first = place;
        if let Some(below) = place.checked_sub(1) {
            let before = key_at(below);
            while first > 0 && key_at(first - 1) == before {
                first -= 1;
            }
        }
        let group_end = |from: usize| {
            let group = key_at(from);
            let mut to = from;
            while to < count && key_at(to) == group {
                to += 1;
            }
            to
        };
        let mut end = group_end(place);
        let fits = loop {
            let lower = first.checked_sub(1).map_or("", key_at);
            let upper = (end < count).then(|| key_at(end));
            let new_keys = end - first + 1;
            if spread(
                lower,
                upper,
                new_keys,
                (&mut text, &mut keys),
                &mut spans,
                &mut key,
            ) {
                break true;
            }
            if end < count {
                // The siblings of the bound above join the run.
                end = group_end(end);
            } else {
                // Without a bound above, keys always fit after a key of the digits, and after
                // any other the key made is cut into the digits: a defence, never reached but
                // for a key before above every digit.
                break false;
            }
        };
        let read_only = sorted
            .get(first..end)
            .unwrap_or_default()
            .iter()
            .any(|&at| {
                records
                    .get(at as usize)
                    .is_some_and(|r| r.has(flag::DUPLICATE))
            });
        let outcome = if read_only {
            Err(DocumentError::ReadOnly)
        } else if fits {
            let new_rank = place - first;
            for rank in 0..=(end - first) {
                let range = keys.get(rank + 1).copied().unwrap_or_default();
                let new = text
                    .get(range.0 as usize..range.1 as usize)
                    .unwrap_or_default();
                if rank == new_rank {
                    out.clear();
                    out.push_str(new);
                    continue;
                }
                let sibling = first + if rank > new_rank { rank - 1 } else { rank };
                let Some(&at) = sorted.get(sibling) else {
                    continue;
                };
                if let Some(record) = self.records.get(at as usize).copied() {
                    let start = to_u32(self.work.renewed_text.len());
                    // The texts and the work buffers are apart: no copy of the key between.
                    self.work
                        .renewed_text
                        .push_str(text_in(&self.texts, record.order));
                    let end = to_u32(self.work.renewed_text.len());
                    self.work.renewed.push((at, record.generation, start, end));
                }
                self.put_order(at, new);
            }
            Ok(true)
        } else {
            Ok(false)
        };
        self.work.siblings = sorted;
        self.work.spread_text = text;
        self.work.spread = keys;
        self.work.spans = spans;
        self.work.spread_key = key;
        outcome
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
        let Some((aux_at, shared)) = self
            .records
            .get(at as usize)
            .map(|record| (record.aux, record.has(flag::SHARED_TEXTS)))
        else {
            return replaced;
        };
        // Texts shared with a copy, or with the source of one, still live.
        let dead = |len: u32| if shared { 0 } else { len as usize };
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
            self.waste.texts += dead(entry.type_name.len + entry.text.len);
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
            self.waste.texts += dead(entry.name.len + entry.text.len);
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
            self.waste.syntax += usize::from(aux.syntax != NONE);
            self.waste.texts += aux.source_key.map_or(0, |key| key.len as usize);
            // Its kept blocks, unknown fields and comments die with it, and their texts.
            let range = |(start, end): (u32, u32)| start as usize..end as usize;
            let kept = self.kept.get(range(aux.kept)).unwrap_or_default();
            let unknown = self.unknown.get(range(aux.unknown)).unwrap_or_default();
            let comments = self.comments.get(range(aux.comments)).unwrap_or_default();
            self.waste.kept += kept.len();
            self.waste.unknown += unknown.len();
            self.waste.comments += comments.len();
            let shared = record.has(flag::SHARED_TEXTS);
            let texts = kept
                .iter()
                .map(|entry| entry.type_name.len + entry.text.len)
                .chain(unknown.iter().map(|entry| entry.name.len + entry.text.len))
                .chain(
                    comments
                        .iter()
                        .map(|entry| entry.field.map_or(0, |field| field.len) + entry.text.len),
                )
                .map(|len| len as usize)
                .sum::<usize>();
            if !shared {
                self.waste.texts += texts;
            }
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
            if self.copy_aux(&record, copy_at, new_id, &mut work.syntax) {
                for shared in [at, copy_at] {
                    if let Some(record) = self.records.get_mut(shared as usize) {
                        record.flags |= flag::SHARED_TEXTS;
                    }
                }
            }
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
        let column = self
            .columns
            .get(index)
            .and_then(Option::as_ref)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        let holding = work.holds_entities(index, column.values.desc());
        let Work {
            new_ids, columns, ..
        } = work;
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
    fn copy_aux(
        &mut self,
        record: &ObjectRecord,
        to: u32,
        id: StableId,
        scratch: &mut SourceTree,
    ) -> bool {
        let Some(aux) = self.aux_of(record).copied() else {
            return false;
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
        // Kept blocks, unknown fields or comments: their texts are now shared.
        [aux.kept, aux.unknown, aux.comments]
            .iter()
            .any(|&(start, end)| end > start)
    }
}

/// Writes `count` keys strictly between `lower` (empty: no bound) and `upper` (`None`: no
/// bound), in increasing order, into `keys` (their ranges in `text`, the bounds first and
/// last): the middle one first, then each half the same way. `false` when a key does not fit.
fn spread(
    lower: &str,
    upper: Option<&str>,
    count: usize,
    (text, keys): (&mut String, &mut Vec<(u32, u32)>),
    spans: &mut Vec<(u32, u32)>,
    key: &mut String,
) -> bool {
    text.clear();
    keys.clear();
    spans.clear();
    text.push_str(lower);
    keys.push((0, to_u32(text.len())));
    keys.resize(count + 2, (0, 0));
    let top = to_u32(count + 1);
    if let Some(upper) = upper {
        let start = to_u32(text.len());
        text.push_str(upper);
        if let Some(last) = keys.last_mut() {
            *last = (start, to_u32(text.len()));
        }
    }
    // The range of the key `at`; `None` for the bound above when there is none.
    let key_of = |keys: &[(u32, u32)], at: u32| -> Option<(u32, u32)> {
        keys.get(at as usize)
            .copied()
            .filter(|_| at != top || upper.is_some())
    };
    // A bound below outside the digits: no key of the digits lies between it and the key
    // made from it (`a_1`: `aa`), which is then the first key, and the bound of the others.
    let mut first = 0;
    if !is_order_key(lower) && count > 0 {
        if order_key_between(lower, upper, key) != OrderPlacement::Between {
            return false;
        }
        let start = to_u32(text.len());
        text.push_str(key);
        if let Some(place) = keys.get_mut(1) {
            *place = (start, to_u32(text.len()));
        }
        first = 1;
    }
    spans.push((first, top));
    while let Some((low, high)) = spans.pop() {
        if high - low < 2 {
            continue;
        }
        let middle = low + (high - low) / 2;
        let below = key_of(keys, low).unwrap_or_default();
        let above = key_of(keys, high);
        let slice = |(start, end): (u32, u32)| text.get(start as usize..end as usize);
        let placement =
            order_key_between(slice(below).unwrap_or_default(), above.and_then(slice), key);
        if placement != OrderPlacement::Between {
            return false;
        }
        let start = to_u32(text.len());
        text.push_str(key);
        if let Some(place) = keys.get_mut(middle as usize) {
            *place = (start, to_u32(text.len()));
        }
        spans.push((low, middle));
        spans.push((middle, high));
    }
    true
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
    use t3dd_base::SessionSeed;
    use t3dd_ecs::{Component, ComponentDecl, ComponentSet, Role, TypeRegistry};

    use super::*;
    use crate::document::DocumentRead;
    use crate::document::read::DocumentLimits;
    use crate::format::{ReadReport, RecordReader};
    use crate::migrate::MigrationRegistry;

    /// A value of one number.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.thing")]
    struct Thing {
        level: u32,
    }

    impl Component for Thing {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Thing>().with_role(Role::Authored);
    }

    static THINGS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Thing::DECL],
    };

    /// A small document of one object, its value invalid and kept, of 4 KiB; its copy.
    fn copied() -> Result<(Document, FrozenTypes, ObjectSlot), Box<dyn std::error::Error>> {
        let large = "x".repeat(4096);
        let text = format!(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[object.\"test.thing@1\"]\nlevel = \"{large}\"\n"
        );
        let mut registry = TypeRegistry::new();
        registry.declare(&THINGS);
        let types = registry.freeze()?;
        let migrations = MigrationRegistry::new();
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits {
                source_key_max_bytes: 256,
            },
        };
        let mut document = Document::new();
        let mut report = ReadReport::new();
        document.read(&text, &context, &mut RecordReader::new(), &mut report)?;
        assert_eq!(document.kept.len(), 1, "the invalid value kept");
        let source = document
            .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1))
            .ok_or("the object")?;
        let mut ids = IdSource::new(SessionSeed(41), 1)?;
        let mut copies = Vec::new();
        document.copy_subtrees(&[source], None, &types, &mut ids, &mut copies)?;
        let copy = *copies.first().ok_or("the copy")?;
        Ok((document, types, copy))
    }

    #[test]
    fn a_copy_removed_leaves_the_texts_it_shared_alive() -> Result<(), Box<dyn std::error::Error>> {
        let (mut document, _, copy) = copied()?;
        document.remove_subtree(copy)?;
        // No compaction: the dead entry of the copy is still counted.
        assert_eq!(document.waste.kept, 1);
        Ok(())
    }

    #[test]
    fn a_copy_given_a_new_value_leaves_the_texts_it_shared_alive()
    -> Result<(), Box<dyn std::error::Error>> {
        let (mut document, types, copy) = copied()?;
        let replaced = document.set_component(copy, &types, &Thing { level: 1 })?;
        assert_eq!(replaced.blocks.len(), 1, "the kept block taken away");
        assert_eq!(document.waste.kept, 1, "no compaction");
        Ok(())
    }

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

    #[test]
    fn a_removed_object_counts_the_texts_of_its_kept_blocks_dead()
    -> Result<(), Box<dyn std::error::Error>> {
        // Four objects, each with a block of a module absent; the first one's is large.
        let large = "x".repeat(4096);
        let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
        for rank in 1..=4_u32 {
            let note = if rank == 1 { large.as_str() } else { "small" };
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n\n[object.\"gone.thing@1\"]\nnote = \"{note}\"\n"
            ));
        }
        let types = TypeRegistry::new().freeze()?;
        let migrations = MigrationRegistry::new();
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits {
                source_key_max_bytes: 256,
            },
        };
        let mut document = Document::new();
        let mut report = ReadReport::new();
        document.read(&text, &context, &mut RecordReader::new(), &mut report)?;
        assert_eq!(document.kept.len(), 4);
        let first = document
            .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1))
            .ok_or("the first object")?;
        document.remove_subtree(first)?;
        // Its block is the most of the texts: dead, they are compacted away.
        assert!(
            document.texts.len() < large.len(),
            "{}",
            document.texts.len()
        );
        Ok(())
    }
}
