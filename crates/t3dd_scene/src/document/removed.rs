//! Nothing the document takes away is lost (docs/design/scene.md §3.6, §4, §9, §12): a subtree
//! removed comes back whole — its values, kept blocks, unknown fields, comments, the keys and
//! tables held by syntax (tracks, `meta`, overrides), its key of source, the parent its file
//! writes and its place among its siblings — and a component replaced gives back the kept
//! blocks and unknown fields it took away. The undo of the editions calls these; the buffers
//! of the document stay known to the document alone. Taking away then giving back yields the
//! same bytes.

use core::fmt;

use t3dd_base::{RawHandle, StableId};
use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes};

use crate::document::change::Replaced;
use crate::document::error::DocumentError;
use crate::document::store::{
    CommentEntry, Document, KeptEntry, Link, NONE, ObjectAux, ObjectSlot, References, TextRange,
    UnknownEntry, flag, slice, text_in,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::{each_handle_at, map_handles};
use crate::format::syntax::SourceTree;
use crate::format::syntax::value::to_u32;

/// Everything `Document::remove_subtree` took away, to give back by
/// `Document::restore_subtree`: the step of an undo owns it.
#[derive(Default)]
pub struct Removed {
    /// The parent of the top object, by identity; `None` for a root.
    parent: Option<StableId>,
    /// The sibling the top object came after, by identity: where it goes back.
    after: Option<StableId>,
    /// The objects, parents first, each sibling list in its order.
    objects: Vec<RemovedObject>,
    /// Every text, end to end.
    texts: String,
    /// The components of the objects: their type and their row in `values`.
    links: Vec<Link>,
    /// The values, one column per type.
    values: Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    kept: Vec<KeptEntry>,
    unknown: Vec<UnknownEntry>,
    comments: Vec<CommentEntry>,
    /// The keys and tables of the objects held by syntax.
    syntax: SourceTree,
    /// The identities the values refer to, numbered for this removal alone: the numbers of
    /// the document change at a compaction.
    references: References,
    /// The references of the objects left in the document to the objects removed.
    dangling: Vec<(StableId, TextRange, StableId)>,
}

/// One object removed.
#[derive(Clone, Copy, Debug)]
struct RemovedObject {
    id: StableId,
    /// The rank of its parent among the objects removed; `NONE` for the top one.
    parent: u32,
    name: Option<TextRange>,
    order: TextRange,
    links: (u32, u32),
    kept: (u32, u32),
    unknown: (u32, u32),
    comments: (u32, u32),
    /// Its object in `Removed::syntax`; `NONE` when the record says all.
    syntax: u32,
    written_parent: Option<StableId>,
    source_key: Option<TextRange>,
}

/// A reference that a removal left dangling: the object that holds it, the type and field of
/// the value (`test.crate.target`), and the identity it names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DanglingReference<'r> {
    /// The object whose value holds the reference.
    pub owner: StableId,
    /// The stable type name and the field of the value, joined by `.`.
    pub field: &'r str,
    /// The identity it names, removed.
    pub target: StableId,
}

impl fmt::Debug for Removed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Removed")
            .field("objects", &self.objects.len())
            .field("values", &self.links.len())
            .field("kept", &self.kept.len())
            .field("dangling", &self.dangling.len())
            .finish()
    }
}

impl Removed {
    /// The count of objects removed.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether nothing was removed.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The identities of the objects removed, parents first.
    pub fn ids(&self) -> impl Iterator<Item = StableId> + '_ {
        self.objects.iter().map(|object| object.id)
    }

    /// The references of the objects left in the document to the objects removed: what
    /// `scene.reference_dangling` says after the edit.
    pub fn dangling(&self) -> impl Iterator<Item = DanglingReference<'_>> + '_ {
        self.dangling
            .iter()
            .map(|&(owner, field, target)| DanglingReference {
                owner,
                field: text_in(&self.texts, field),
                target,
            })
    }

    fn store(&mut self, text: &str) -> TextRange {
        let start = to_u32(self.texts.len());
        self.texts.push_str(text);
        TextRange {
            start,
            len: to_u32(text.len()),
        }
    }

    fn text(&self, range: TextRange) -> &str {
        text_in(&self.texts, range)
    }

    /// The place in `values` of the column of `key`, made at its first value.
    fn column_of(
        &mut self,
        types: &FrozenTypes,
        key: ComponentKey,
    ) -> Result<usize, DocumentError> {
        if let Some(index) = self.values.iter().position(|(known, _)| *known == key) {
            return Ok(index);
        }
        self.values.push((key, types.decl(key)?.detached()));
        Ok(self.values.len() - 1)
    }
}

impl Document {
    /// Removes `slot` and every object under it, and gives back all it took away, with the
    /// references of the other objects it leaves dangling. Refused when one of them, or the
    /// parent of `slot`, is read only.
    pub fn remove_subtree(
        &mut self,
        slot: ObjectSlot,
        types: &FrozenTypes,
    ) -> Result<Removed, DocumentError> {
        let top = self.writable(slot)?;
        let (parent, size) = self
            .records
            .get(top as usize)
            .map_or((NONE, 0), |record| (record.parent, record.descendants + 1));
        self.writable_at(parent)?;
        let mut subtree = core::mem::take(&mut self.work.subtree);
        subtree.clear();
        self.collect_subtree(top, &mut subtree);
        let read_only = subtree.iter().any(|&at| {
            self.records
                .get(at as usize)
                .is_some_and(|record| record.has(flag::DUPLICATE))
        });
        let taken = if read_only {
            Err(DocumentError::ReadOnly)
        } else {
            self.take_subtree(&subtree, types)
        };
        let removed = taken.and_then(|removed| {
            self.remove_collected(top, parent, size, &subtree)
                .map(|()| removed)
        });
        self.work.subtree = subtree;
        let removed = removed?;
        self.compact_if_wasteful();
        Ok(removed)
    }

    /// Gives back a subtree `remove_subtree` took away: every object with its identity, its
    /// values, kept blocks, unknown fields, comments, keys and tables held by syntax, under its
    /// parent, in its place. Refused, before anything is added, when an identity of it is an
    /// object again, or its parent is gone or read only.
    pub fn restore_subtree(
        &mut self,
        removed: &Removed,
        types: &FrozenTypes,
    ) -> Result<ObjectSlot, DocumentError> {
        if let Some(taken) = removed
            .objects
            .iter()
            .find(|object| self.index.contains_key(&object.id))
        {
            return Err(DocumentError::IdTaken(taken.id));
        }
        let parent_at = match removed.parent {
            Some(id) => *self.index.get(&id).ok_or(DocumentError::Stale)?,
            None => NONE,
        };
        self.writable_at(parent_at)?;
        let mut placed = core::mem::take(&mut self.work.subtree);
        placed.clear();
        let restored = self.restore_objects(removed, parent_at, types, &mut placed);
        let top = placed.first().copied();
        self.work.subtree = placed;
        restored?;
        self.compact_if_wasteful();
        top.and_then(|at| self.slot_at(at))
            .ok_or(DocumentError::Stale)
    }

    /// Gives back to `slot` the kept blocks and unknown fields a new value took away.
    pub fn restore_component(
        &mut self,
        slot: ObjectSlot,
        replaced: &Replaced,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        for block in &replaced.blocks {
            let entry = KeptEntry {
                reason: block.reason,
                type_name: self.store_text(&block.type_name),
                version: block.version,
                text: self.store_text(&block.text),
                spot: block.spot,
            };
            self.append_kept(at, entry);
        }
        for field in &replaced.fields {
            let entry = UnknownEntry {
                key: field.key,
                path: field.path,
                name: self.store_text(&field.name),
                text: self.store_text(&field.text),
            };
            self.append_unknown(at, entry);
        }
        self.touch(at);
        self.compact_if_wasteful();
        Ok(())
    }

    /// Takes off `slot` the blocks kept of the stable type name `type_name` (a type retired,
    /// a module the project no longer takes), and gives them back for the undo.
    pub fn remove_kept_blocks(
        &mut self,
        slot: ObjectSlot,
        type_name: &str,
    ) -> Result<Replaced, DocumentError> {
        let at = self.writable(slot)?;
        let mut replaced = Replaced::default();
        self.drop_kept(at, type_name, &mut replaced);
        if !replaced.blocks.is_empty() {
            self.touch(at);
            self.compact_if_wasteful();
        }
        Ok(replaced)
    }

    // ---- inside ----

    /// Copies out what the records of `subtree` (the top first) hold, into a `Removed`.
    fn take_subtree(
        &mut self,
        subtree: &[u32],
        types: &FrozenTypes,
    ) -> Result<Removed, DocumentError> {
        let mut removed = Removed::default();
        let top = subtree.first().copied().unwrap_or(NONE);
        let parent = self.records.get(top as usize).map_or(NONE, |r| r.parent);
        removed.parent = self.records.get(parent as usize).map(|record| record.id);
        let after = self.previous_sibling(top);
        removed.after = self.records.get(after as usize).map(|record| record.id);
        self.work.placed.clear();
        for (rank, &at) in subtree.iter().enumerate() {
            self.work.placed.insert(at, to_u32(rank));
        }
        for &at in subtree {
            let Some(record) = self.records.get(at as usize).copied() else {
                continue;
            };
            let parent = if at == top {
                NONE
            } else {
                self.work
                    .placed
                    .get(&record.parent)
                    .copied()
                    .unwrap_or(NONE)
            };
            let name = record
                .has(flag::NAMED)
                .then(|| removed.store(self.text(record.name)));
            let order = removed.store(self.text(record.order));
            let links_start = to_u32(removed.links.len());
            for index in record.links.0..record.links.1 {
                if let Some(&link) = self.links.get(index as usize) {
                    self.take_value(link, types, &mut removed)?;
                }
            }
            let mut object = RemovedObject {
                id: record.id,
                parent,
                name,
                order,
                links: (links_start, to_u32(removed.links.len())),
                kept: (0, 0),
                unknown: (0, 0),
                comments: (0, 0),
                syntax: NONE,
                written_parent: None,
                source_key: None,
            };
            if let Some(aux) = self.aux_of(&record).copied() {
                self.take_aux(&aux, record.id, &mut object, &mut removed);
            }
            removed.objects.push(object);
        }
        self.dangling_to(&mut removed);
        Ok(removed)
    }

    /// Copies the value of `link` into `removed`, its references numbered for the removal.
    fn take_value(
        &mut self,
        link: Link,
        types: &FrozenTypes,
        removed: &mut Removed,
    ) -> Result<(), DocumentError> {
        let index = usize::from(link.key.raw());
        let Some(desc) = self.column(link.key).map(|column| column.values.desc()) else {
            return Err(DocumentError::Ecs(EcsError::NoComponent));
        };
        let holding = self.work.holds_entities(index, desc);
        let value = self
            .column(link.key)
            .and_then(|column| column.values.row(link.row))
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        let place = removed.column_of(types, link.key)?;
        let Removed {
            values, references, ..
        } = removed;
        let column = values
            .get_mut(place)
            .map(|(_, column)| column)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        let row = column.push_reflected(value)?;
        if holding && let Some(copy) = column.row_mut(row) {
            let (from, to) = (&self.references, references);
            map_handles(copy, &mut |handle: RawHandle| {
                from.id_of_handle(handle)
                    .map_or(handle, |id| to.handle_of_id(id))
            })
            .map_err(|error| DocumentError::Ecs(EcsError::Reflect(error)))?;
        }
        removed.links.push(Link { key: link.key, row });
        Ok(())
    }

    /// Copies what the auxiliary record `aux` of the object `id` holds into `removed`.
    fn take_aux(
        &self,
        aux: &ObjectAux,
        id: StableId,
        object: &mut RemovedObject,
        removed: &mut Removed,
    ) {
        let start = to_u32(removed.kept.len());
        for entry in slice(&self.kept, aux.kept) {
            let type_name = removed.store(self.text(entry.type_name));
            let text = removed.store(self.text(entry.text));
            removed.kept.push(KeptEntry {
                type_name,
                text,
                ..*entry
            });
        }
        object.kept = (start, to_u32(removed.kept.len()));
        let start = to_u32(removed.unknown.len());
        for entry in slice(&self.unknown, aux.unknown) {
            let name = removed.store(self.text(entry.name));
            let text = removed.store(self.text(entry.text));
            removed.unknown.push(UnknownEntry {
                name,
                text,
                ..*entry
            });
        }
        object.unknown = (start, to_u32(removed.unknown.len()));
        let start = to_u32(removed.comments.len());
        for entry in slice(&self.comments, aux.comments) {
            let field = entry.field.map(|field| removed.store(self.text(field)));
            let text = removed.store(self.text(entry.text));
            removed.comments.push(CommentEntry {
                field,
                text,
                ..*entry
            });
        }
        object.comments = (start, to_u32(removed.comments.len()));
        if let Some(held) = self.syntax.objects().get(aux.syntax as usize).copied() {
            object.syntax = copy_object(&self.syntax, &held, id, &[], &mut removed.syntax);
        }
        object.written_parent = aux.written_parent;
        object.source_key = aux.source_key.map(|key| removed.store(self.text(key)));
    }

    /// Writes into `removed` the references the objects left in the document hold to the
    /// objects removed. Only an identity a value ever named is looked for, and only in the
    /// types that hold references: a removal nothing refers to walks no value.
    fn dangling_to(&mut self, removed: &mut Removed) {
        let referenced = removed
            .objects
            .iter()
            .any(|object| self.references.numbers.contains_key(&object.id));
        if !referenced {
            return;
        }
        self.work.new_ids.clear();
        for object in &removed.objects {
            self.work.new_ids.insert(object.id, object.id);
        }
        let mut path = core::mem::take(&mut self.work.walk_path);
        let mut depths = core::mem::take(&mut self.work.walk_depths);
        let mut subject = core::mem::take(&mut self.work.walk_subject);
        for index in 0..self.columns.len() {
            let Some(desc) = self
                .columns
                .get(index)
                .and_then(Option::as_ref)
                .map(|column| column.values.desc())
            else {
                continue;
            };
            if !self.work.holds_entities(index, desc) {
                continue;
            }
            let Some(column) = self.columns.get(index).and_then(Option::as_ref) else {
                continue;
            };
            for (row, &owner) in column.owners.iter().enumerate() {
                if self.work.placed.contains_key(&owner) {
                    continue;
                }
                let Some(value) = column.values.row(to_u32(row)) else {
                    continue;
                };
                let owner_id = self.records.get(owner as usize).map(|record| record.id);
                let (references, gone) = (&self.references, &self.work.new_ids);
                each_handle_at(value, (&mut path, &mut depths), &mut |handle, field| {
                    let Some(target) = references.id_of_handle(handle) else {
                        return;
                    };
                    if let (true, Some(owner)) = (gone.contains_key(&target), owner_id) {
                        // The type and the field of the value.
                        subject.clear();
                        subject.push_str(desc.stable_name);
                        if !field.is_empty() {
                            subject.push('.');
                            subject.push_str(field);
                        }
                        let field = removed.store(&subject);
                        removed.dangling.push((owner, field, target));
                    }
                });
            }
        }
        self.work.walk_path = path;
        self.work.walk_depths = depths;
        self.work.walk_subject = subject;
    }

    /// Adds back the objects of `removed` under `parent_at`, the record of each written into
    /// `placed` by its rank.
    fn restore_objects(
        &mut self,
        removed: &Removed,
        parent_at: u32,
        types: &FrozenTypes,
        placed: &mut Vec<u32>,
    ) -> Result<(), DocumentError> {
        for (rank, object) in removed.objects.iter().enumerate() {
            let under = if object.parent == NONE {
                parent_at
            } else {
                placed
                    .get(object.parent as usize)
                    .copied()
                    .unwrap_or(parent_at)
            };
            let name = object.name.map(|name| self.store_text(removed.text(name)));
            let order = self.store_text(removed.text(object.order));
            // The top object goes back after the sibling it came after; the others come in
            // their order, each last among the siblings given back before it.
            let near = if rank == 0 {
                removed
                    .after
                    .and_then(|after| self.index.get(&after).copied())
                    .unwrap_or(NONE)
            } else {
                NONE
            };
            let slot = self.insert_record(object.id, under, name, order, near)?;
            let at = slot.raw().index();
            placed.push(at);
            for &link in slice(&removed.links, object.links) {
                self.restore_value(at, link, removed, types)?;
            }
            self.restore_aux(at, object, removed);
        }
        Ok(())
    }

    /// Gives the record `at` the value `link` of `removed`, its references numbered again.
    fn restore_value(
        &mut self,
        at: u32,
        link: Link,
        removed: &Removed,
        types: &FrozenTypes,
    ) -> Result<(), DocumentError> {
        let value = removed
            .values
            .iter()
            .find(|(key, _)| *key == link.key)
            .and_then(|(_, column)| column.row(link.row))
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        let index = usize::from(link.key.raw());
        let column = self.column_mut(types, link.key)?;
        let desc = column.values.desc();
        let row = column.values.push_reflected(value)?;
        column.owners.push(at);
        if self.work.holds_entities(index, desc) {
            let (from, to) = (&removed.references, &mut self.references);
            if let Some(value) = self
                .columns
                .get_mut(index)
                .and_then(Option::as_mut)
                .and_then(|column| column.values.row_mut(row))
            {
                map_handles(value, &mut |handle: RawHandle| {
                    from.id_of_handle(handle)
                        .map_or(handle, |id| to.handle_of_id(id))
                })
                .map_err(|error| DocumentError::Ecs(EcsError::Reflect(error)))?;
            }
        }
        self.push_link(at, Link { key: link.key, row });
        Ok(())
    }

    /// Gives the record `at` what the auxiliary record of `object` held.
    fn restore_aux(&mut self, at: u32, object: &RemovedObject, removed: &Removed) {
        let empty = object.kept.0 == object.kept.1
            && object.unknown.0 == object.unknown.1
            && object.comments.0 == object.comments.1
            && object.syntax == NONE
            && object.written_parent.is_none()
            && object.source_key.is_none();
        if empty {
            return;
        }
        let start = to_u32(self.kept.len());
        for entry in slice(&removed.kept, object.kept) {
            let type_name = self.store_text(removed.text(entry.type_name));
            let text = self.store_text(removed.text(entry.text));
            self.kept.push(KeptEntry {
                type_name,
                text,
                ..*entry
            });
        }
        let kept = (start, to_u32(self.kept.len()));
        let start = to_u32(self.unknown.len());
        for entry in slice(&removed.unknown, object.unknown) {
            let name = self.store_text(removed.text(entry.name));
            let text = self.store_text(removed.text(entry.text));
            self.unknown.push(UnknownEntry {
                name,
                text,
                ..*entry
            });
        }
        let unknown = (start, to_u32(self.unknown.len()));
        let start = to_u32(self.comments.len());
        for entry in slice(&removed.comments, object.comments) {
            let field = entry
                .field
                .map(|field| self.store_text(removed.text(field)));
            let text = self.store_text(removed.text(entry.text));
            self.comments.push(CommentEntry {
                field,
                text,
                ..*entry
            });
        }
        let comments = (start, to_u32(self.comments.len()));
        let syntax = match removed
            .syntax
            .objects()
            .get(object.syntax as usize)
            .copied()
        {
            Some(held) => copy_object(&removed.syntax, &held, object.id, &[], &mut self.syntax),
            None => NONE,
        };
        let source_key = object
            .source_key
            .map(|key| self.store_text(removed.text(key)));
        if let Some(aux) = self.aux_mut(at) {
            *aux = ObjectAux {
                syntax,
                written_parent: object.written_parent,
                kept,
                unknown,
                comments,
                source_key,
            };
        }
    }

    /// Adds `entry` to the kept blocks of the record `at`.
    pub(crate) fn append_kept(&mut self, at: u32, entry: KeptEntry) {
        let Some(range) = self.aux_mut(at).map(|aux| aux.kept) else {
            return;
        };
        let range = append(&mut self.kept, range, entry, &mut self.waste.kept);
        if let Some(aux) = self.aux_mut(at) {
            aux.kept = range;
        }
    }

    /// Adds `entry` to the unknown fields of the record `at`.
    fn append_unknown(&mut self, at: u32, entry: UnknownEntry) {
        let Some(range) = self.aux_mut(at).map(|aux| aux.unknown) else {
            return;
        };
        let range = append(&mut self.unknown, range, entry, &mut self.waste.unknown);
        if let Some(aux) = self.aux_mut(at) {
            aux.unknown = range;
        }
    }
}

/// Adds `item` at the end of the range `range` of `list`: in place when the range ends the
/// list, otherwise after a copy of the range at its end, the old one dead (counted in
/// `waste`). The new range.
fn append<T: Copy>(
    list: &mut Vec<T>,
    (start, end): (u32, u32),
    item: T,
    waste: &mut usize,
) -> (u32, u32) {
    let (start, end) = if end == to_u32(list.len()) {
        (start, end)
    } else {
        *waste += (end - start) as usize;
        let from = to_u32(list.len());
        if start < end && end as usize <= list.len() {
            list.extend_from_within(start as usize..end as usize);
        }
        (from, to_u32(list.len()))
    };
    list.push(item);
    (start, end + 1)
}
