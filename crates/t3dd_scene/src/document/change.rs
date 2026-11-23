//! The changes of a document, one object at a time: what the editions apply (the lot of the
//! editions builds its steps and their inverses on them). Each change carries the revision of
//! the document; the hierarchy and the counts of descendants stay right after each one, in
//! O(depth) for a move. An object read only (its identity twice) refuses every change.

use core::num::NonZeroU32;

use t3dd_base::{IdSource, RawHandle, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes};
use t3dd_reflect::Reflect;

use crate::document::Document;
use crate::document::error::DocumentError;
use crate::document::read::{link_child, unlink_child};
use crate::document::store::{
    Column, DocumentKey, Link, NONE, ObjectAux, ObjectRecord, ObjectSlot, flag, slot_of,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::{holds_entities, map_handles};
use crate::format::syntax::{DocumentClass, DocumentFormat, SourceTree};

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
        key.0.write_text(&mut id);
        document
            .head
            .push_text("id", core::str::from_utf8(&id).unwrap_or_default());
        document
    }

    /// Adds the object `id` under `parent` (`None`: a root), named `name`, of order key
    /// `order` among its siblings. Refused when the identity is already an object.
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
            Some(parent) => self.at(parent).ok_or(DocumentError::Stale)?,
            None => NONE,
        };
        let mut flags = flag::LIVE;
        let name = match name {
            Some(name) => {
                flags |= flag::NAMED;
                self.store_text(name)
            }
            None => self.store_text(""),
        };
        let order = self.store_text(order);
        let links = u32::try_from(self.links.len()).unwrap_or(NONE);
        let mut record = ObjectRecord {
            id,
            revision: self.revision,
            name,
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
                let at = u32::try_from(self.records.len()).map_err(|_| EcsError::Full)?;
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

    /// Names `slot` `name` (`None`: no name).
    pub fn set_name(&mut self, slot: ObjectSlot, name: Option<&str>) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let range = self.store_text(name.unwrap_or_default());
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            record.name = range;
            record.flags = match name {
                Some(_) => record.flags | flag::NAMED,
                None => record.flags & !flag::NAMED,
            };
            record.revision = revision;
        }
        Ok(())
    }

    /// Gives `slot` the order key `order` among its siblings.
    pub fn set_order(&mut self, slot: ObjectSlot, order: &str) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let range = self.store_text(order);
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            record.order = range;
            record.revision = revision;
        }
        Ok(())
    }

    /// Moves `slot` under `parent` (`None`: a root). Refused when `parent` is `slot` or under
    /// it. The counts of descendants of the old and the new ancestors follow.
    pub fn set_parent(
        &mut self,
        slot: ObjectSlot,
        parent: Option<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let parent_at = match parent {
            Some(parent) => self.at(parent).ok_or(DocumentError::Stale)?,
            None => NONE,
        };
        let mut up = parent_at;
        while let Some(record) = self.records.get(up as usize) {
            if up == at {
                return Err(DocumentError::Cycle);
            }
            up = record.parent;
        }
        let (old, size) = self
            .records
            .get(at as usize)
            .map_or((NONE, 0), |record| (record.parent, record.descendants + 1));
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
    /// it has. Its bounds are checked; its key is given back.
    pub fn set_component(
        &mut self,
        slot: ObjectSlot,
        types: &FrozenTypes,
        value: &dyn Reflect,
    ) -> Result<ComponentKey, DocumentError> {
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
        self.touch(at);
        Ok(key)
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
        }
        Ok(removed)
    }

    /// Removes `slot` and every object under it; the count removed.
    pub fn remove_subtree(&mut self, slot: ObjectSlot) -> Result<u32, DocumentError> {
        let top = self.writable(slot)?;
        let mut subtree = Vec::new();
        self.collect_subtree(top, &mut subtree);
        if subtree.iter().any(|&at| {
            self.records
                .get(at as usize)
                .is_some_and(|record| record.has(flag::DUPLICATE))
        }) {
            return Err(DocumentError::ReadOnly);
        }
        let (parent, size) = self
            .records
            .get(top as usize)
            .map_or((NONE, 0), |record| (record.parent, record.descendants + 1));
        unlink_child(self, top);
        self.remove_descendants(parent, size);
        for &at in &subtree {
            let keys: Vec<ComponentKey> = self
                .records
                .get(at as usize)
                .map(|record| self.links_of(record).iter().map(|link| link.key).collect())
                .unwrap_or_default();
            for key in keys {
                self.drop_component(at, key)?;
            }
            self.free_record(at);
        }
        Ok(u32::try_from(subtree.len()).unwrap_or(NONE))
    }

    /// Copies each of `sources` and every object under it under `parent` (`None`: as roots),
    /// with identities drawn from `ids`; the slots of the copies of `sources`, in order, into
    /// `out`. A reference of a value to an object copied points to its copy; one to an object
    /// outside the copy stays. Kept blocks, unknown fields, comments and the keys and tables
    /// held by syntax are copied too.
    pub fn copy_subtrees(
        &mut self,
        sources: &[ObjectSlot],
        parent: Option<ObjectSlot>,
        types: &FrozenTypes,
        ids: &mut IdSource,
        out: &mut Vec<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        let parent_at = match parent {
            Some(parent) => self.at(parent).ok_or(DocumentError::Stale)?,
            None => NONE,
        };
        // Every object copied once, parents first; a source under another is copied with it.
        let mut copied = Vec::new();
        let mut tops = Vec::new();
        for &source in sources {
            let top = self.at(source).ok_or(DocumentError::Stale)?;
            if !copied.contains(&top) {
                tops.push(top);
                self.collect_subtree(top, &mut copied);
            }
        }
        let mut buffers = CopyBuffers::default();
        for &at in &copied {
            if let Some(record) = self.records.get(at as usize) {
                buffers.new_ids.insert(record.id, ids.next());
            }
        }
        let mut placed: FastMap<u32, u32> = FastMap::default();
        for &at in &copied {
            let Some(record) = self.records.get(at as usize).copied() else {
                continue;
            };
            let new_id = buffers
                .new_ids
                .get(&record.id)
                .copied()
                .unwrap_or(record.id);
            let is_top = tops.contains(&at);
            let under = if is_top {
                parent_at
            } else {
                placed.get(&record.parent).copied().unwrap_or(parent_at)
            };
            let name = self.name(slot_of(at as usize, &record)).map(str::to_owned);
            let order = self.text(record.order).to_owned();
            let parent_slot = self.slot_at(under);
            let copy = self.insert_object(new_id, parent_slot, name.as_deref(), &order)?;
            let copy_at = copy.raw().index();
            placed.insert(at, copy_at);
            for link in self.links_of(&record).to_vec() {
                self.copy_component(copy_at, link, types, &mut buffers)?;
            }
            self.copy_aux(&record, copy_at, new_id, &mut buffers.syntax);
            if is_top {
                out.push(copy);
            }
        }
        Ok(())
    }

    // ---- inside ----

    /// The record of `slot`, when it can change.
    fn writable(&self, slot: ObjectSlot) -> Result<u32, DocumentError> {
        let record = self.record(slot).ok_or(DocumentError::Stale)?;
        if record.has(flag::DUPLICATE) {
            return Err(DocumentError::ReadOnly);
        }
        Ok(slot.raw().index())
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

    /// The column of `key`, made at its first value.
    fn column_mut(
        &mut self,
        types: &FrozenTypes,
        key: ComponentKey,
    ) -> Result<&mut Column, EcsError> {
        let index = usize::from(key.raw());
        if self.columns.len() <= index {
            self.columns.resize_with(index + 1, || None);
        }
        let slot = self.columns.get_mut(index).ok_or(EcsError::UnknownType)?;
        if slot.is_none() {
            *slot = Some(Column {
                values: types.decl(key)?.detached(),
                owners: Vec::new(),
            });
        }
        slot.as_mut().ok_or(EcsError::UnknownType)
    }

    /// Adds `link` to the components of the record `at`; its range moves to the end of the
    /// links when another lies after it.
    fn push_link(&mut self, at: u32, link: Link) {
        let Some((start, end)) = self.records.get(at as usize).map(|record| record.links) else {
            return;
        };
        let last = u32::try_from(self.links.len()).unwrap_or(NONE);
        let (start, end) = if end == last {
            (start, end)
        } else {
            let moved = self
                .links
                .get(start as usize..end as usize)
                .unwrap_or_default()
                .to_vec();
            self.links.extend_from_slice(&moved);
            (last, last + (end - start))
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
        Ok(true)
    }

    /// Frees the record `at`: its identity forgotten, its slot given again with a new
    /// generation, or retired at the last one.
    fn free_record(&mut self, at: u32) {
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

    /// Copies the component `link` to the record `to`, its references to copied objects
    /// pointing to their copies.
    fn copy_component(
        &mut self,
        to: u32,
        link: Link,
        types: &FrozenTypes,
        buffers: &mut CopyBuffers,
    ) -> Result<(), DocumentError> {
        let CopyBuffers {
            new_ids,
            columns,
            seen,
            ..
        } = buffers;
        let index = usize::from(link.key.raw());
        if columns.len() <= index {
            columns.resize_with(index + 1, || None);
        }
        let Some(holder) = columns.get_mut(index) else {
            return Ok(());
        };
        if holder.is_none() {
            *holder = Some(types.decl(link.key)?.detached());
        }
        let Some(copy) = holder.as_mut() else {
            return Ok(());
        };
        let column = self
            .columns
            .get(index)
            .and_then(Option::as_ref)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        column.values.copy_rows_to(&[link.row], &mut **copy)?;
        let references = &mut self.references;
        if holds_entities(copy.desc(), seen)
            && let Some(value) = copy.row_mut(0)
        {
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
            let value = copy.row(0).ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
            let column = self.column_mut(types, link.key)?;
            let row = column.values.push_reflected(value)?;
            column.owners.push(to);
            row
        };
        copy.swap_remove(0)?;
        self.push_link(to, Link { key: link.key, row });
        Ok(())
    }

    /// Copies what the record `record` has besides its record to the record `to`, of identity
    /// `id`: its kept blocks, unknown fields and comments (their texts shared), its keys and
    /// tables held by syntax.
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
                copy_object(&self.syntax, &object, id, scratch);
                match scratch.objects().first().copied() {
                    Some(copied) => copy_object(scratch, &copied, id, &mut self.syntax),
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
                source_key: aux.source_key,
            };
        }
    }
}

/// Appends a copy of the entries `range` of `list` to it; the range of the copy.
fn copy_within<T: Clone>(list: &mut Vec<T>, (start, end): (u32, u32)) -> (u32, u32) {
    let from = u32::try_from(list.len()).unwrap_or(NONE);
    if start < end && end as usize <= list.len() {
        list.extend_from_within(start as usize..end as usize);
    }
    (from, u32::try_from(list.len()).unwrap_or(NONE))
}

/// The buffers of one copy of objects.
#[derive(Default)]
struct CopyBuffers {
    /// The new identity of each object copied.
    new_ids: FastMap<StableId, StableId>,
    /// One value of each type, copied out of its column then into it again.
    columns: Vec<Option<Box<dyn DetachedColumn>>>,
    /// The walk of the types that hold references.
    seen: Vec<&'static t3dd_reflect::TypeDesc>,
    /// The keys and tables of an object, copied out of the document then into it again.
    syntax: SourceTree,
}
