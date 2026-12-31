//! Nothing the document takes away is lost (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.6, §4, §9, §12): a subtree
//! removed comes back whole — its values, kept blocks, unknown fields, comments, the keys and
//! tables held by syntax (tracks, `meta`, overrides), its key of source, the parent its file
//! writes and its place among its siblings — and a component replaced gives back the kept
//! blocks and unknown fields it took away. The undo of the editions calls these; the buffers
//! of the document stay known to the document alone. Taking away then giving back yields the
//! same bytes.

use core::fmt;

use t3dd_base::StableId;
use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes, ReferenceJudgments};
use t3dd_reflect::Reflect;

use crate::document::change::Replaced;
use crate::document::compact::{WithTexts, copied_entries, moved, texts_of};
use crate::document::error::DocumentError;
use crate::document::head_edit::{held, tree_bytes};
use crate::document::read::dangling_field;
use crate::document::store::{
    CommentEntry, Document, KeptEntry, Link, NONE, ObjectAux, ObjectSlot, References, TextRange,
    UNKNOWN, UnknownEntry, append, empty_map, flag, range_after, slice, text_in,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::each_held_handle;
use crate::format::syntax::SourceTree;
use crate::format::syntax::value::{stored, to_u32};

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

    /// The bytes it holds beyond its own size, at the capacity of its buffers: its objects,
    /// texts, links, values, kept blocks, unknown fields, comments, keys held by syntax and
    /// references (what an undo step keeping it counts against the bounds of the history).
    pub fn bytes(&self) -> usize {
        let values: usize = self
            .values
            .iter()
            .map(|(_, column)| usize::try_from(column.room_bytes()).unwrap_or(usize::MAX))
            .sum();
        held(&self.objects)
            + self.texts.capacity()
            + held(&self.links)
            + held(&self.values)
            + values
            + held(&self.kept)
            + held(&self.unknown)
            + held(&self.comments)
            + tree_bytes(&self.syntax)
            + held(&self.references.ids)
            + self.references.numbers.capacity() * (size_of::<StableId>() + size_of::<u32>())
            + held(&self.dangling)
    }

    /// Whether nothing was removed.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The identities of the objects removed, parents first.
    pub fn ids(&self) -> impl Iterator<Item = StableId> + '_ {
        self.objects.iter().map(|object| object.id)
    }

    /// Each value of a component it keeps, of every object: what a count of the bytes it
    /// holds walks.
    pub(crate) fn values(&self) -> impl Iterator<Item = &dyn Reflect> + '_ {
        self.values
            .iter()
            .flat_map(|(_, column)| (0..column.len()).filter_map(move |row| column.row(row)))
    }

    /// The parent of the top object, by identity; `None` for a root.
    pub fn parent(&self) -> Option<StableId> {
        self.parent
    }

    /// The sibling the top object came after, by identity; `None` when it was first: where
    /// `restore_subtree` puts it back.
    pub fn after(&self) -> Option<StableId> {
        self.after
    }

    /// Empties it, keeping the capacity of its buffers and its columns: a removal into it
    /// allocates nothing once its types were seen.
    pub fn clear(&mut self) {
        self.parent = None;
        self.after = None;
        self.objects.clear();
        self.texts.clear();
        self.links.clear();
        for (_, column) in &mut self.values {
            column.clear();
        }
        self.kept.clear();
        self.unknown.clear();
        self.comments.clear();
        self.syntax.clear();
        self.references.clear();
        self.dangling.clear();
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
        let (start, end) = stored(&mut self.texts, text);
        TextRange {
            start,
            len: end - start,
        }
    }

    /// The place in `values` of the column of `key`, made at its first value. A column kept
    /// from types of before — modules loaded again, the same key for another type — is made
    /// again for the type `types` names: it is empty, `clear` emptied it.
    fn column_of(
        &mut self,
        types: &FrozenTypes,
        key: ComponentKey,
    ) -> Result<usize, DocumentError> {
        let decl = types.decl(key)?;
        if let Some(index) = self.values.iter().position(|(known, _)| *known == key) {
            if let Some((_, column)) = self.values.get_mut(index) {
                // The key may name another type, or another build of it, since the last removal.
                if !column.desc().same_type(decl.desc) {
                    *column = decl.detached();
                }
            }
            return Ok(index);
        }
        self.values.push((key, decl.detached()));
        Ok(self.values.len() - 1)
    }
}

/// The entries of `given` that `held` lacks, by `same`: each entry held stands for one given.
fn missing<T: Copy>(held: &[T], given: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let mut taken = vec![false; held.len()];
    given
        .iter()
        .filter(|entry| {
            let alike = held
                .iter()
                .zip(&mut taken)
                .find(|(held, taken)| !**taken && same(held, entry));
            match alike {
                Some((_, taken)) => {
                    *taken = true;
                    false
                }
                None => true,
            }
        })
        .copied()
        .collect()
}

/// The entries given back to an object that it lacks.
struct Lacking {
    kept: Vec<KeptEntry>,
    unknown: Vec<UnknownEntry>,
    comments: Vec<CommentEntry>,
}

impl Lacking {
    fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.unknown.is_empty() && self.comments.is_empty()
    }

    /// The bytes of their texts.
    fn texts(&self) -> usize {
        texts_of(&self.kept)
            .saturating_add(texts_of(&self.unknown))
            .saturating_add(texts_of(&self.comments))
    }
}

impl Document {
    /// Removes `slot` and every object under it, and writes into `removed` (emptied first,
    /// its capacity kept) all it took away, with the references of the other objects it
    /// leaves dangling. Refused when one of them, or the parent of `slot`, is read only.
    pub fn remove_subtree(
        &mut self,
        slot: ObjectSlot,
        types: &FrozenTypes,
        removed: &mut Removed,
    ) -> Result<(), DocumentError> {
        removed.clear();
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
            self.take_subtree(&subtree, types, removed)
        };
        let done = taken.and_then(|()| self.remove_collected(top, parent, size, &subtree));
        self.work.subtree = subtree;
        done?;
        self.compact_if_wasteful();
        Ok(())
    }

    /// Gives back a subtree `remove_subtree` took away: every object with its identity, its
    /// values, kept blocks, unknown fields, comments, keys and tables held by syntax, under its
    /// parent, right after `after` (`None`: first; `Removed::after` names the sibling it came
    /// after). All or nothing: refused before anything changes when an identity of it is an
    /// object again, its parent is gone or read only, its key does not sort at that place, or
    /// a value does not go back into its column.
    pub fn restore_subtree(
        &mut self,
        removed: &Removed,
        after: Option<ObjectSlot>,
        types: &FrozenTypes,
    ) -> Result<ObjectSlot, DocumentError> {
        if let Some(taken) = removed
            .objects
            .iter()
            .find(|object| self.index.contains_key(&object.id))
        {
            return Err(DocumentError::IdTaken(taken.id));
        }
        let top = removed.objects.first().ok_or(DocumentError::Stale)?;
        let parent_at = match removed.parent {
            Some(id) => *self.index.get(&id).ok_or(DocumentError::Stale)?,
            None => NONE,
        };
        self.writable_at(parent_at)?;
        let place = self.anchor(parent_at, after)?;
        self.fits(place, text_in(&removed.texts, top.order), top.id)?;
        if !self.has_room(removed.objects.len()) {
            return Err(DocumentError::Ecs(EcsError::Full));
        }
        // Every text of the objects given back holds in the texts, checked once.
        self.texts_fit(removed.texts.len())?;
        // The values first, each into its column: a refusal takes back those put, and nothing
        // else has changed.
        let mut rows = core::mem::take(&mut self.work.subtree);
        let mut made = core::mem::take(&mut self.work.siblings);
        rows.clear();
        made.clear();
        let values = self.restore_values(removed, types, &mut rows, &mut made);
        if let Err(error) = values {
            self.take_back_values(removed, &rows, &made);
            self.work.subtree = rows;
            self.work.siblings = made;
            return Err(error);
        }
        self.work.siblings = made;
        let top = self.restore_objects(removed, parent_at, place.0, &rows);
        self.work.subtree = rows;
        self.compact_if_wasteful();
        // Never `None`: the objects are not empty, checked above.
        top.ok_or(DocumentError::Stale)
    }

    /// Gives back to `slot` what a change of a component took away into `replaced`: kept
    /// blocks, unknown fields, comments. Only the entries `slot` lacks are added: the same given
    /// back twice changes nothing.
    pub fn restore_component(
        &mut self,
        slot: ObjectSlot,
        replaced: &Replaced,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let lacking = self.lacking(slot, replaced);
        if lacking.is_empty() && !replaced.is_empty() {
            return Ok(());
        }
        // Every text given back holds in the texts, checked once: none is refused half way.
        self.texts_fit(lacking.texts())?;
        let from = replaced.texts();
        let stored = |document: &mut Self, range| {
            document
                .store_text(text_in(from, range))
                .unwrap_or_default()
        };
        for entry in lacking.kept {
            let entry = entry.with_texts(|range| stored(self, range));
            self.append_kept(at, entry);
        }
        for entry in lacking.unknown {
            let entry = entry.with_texts(|range| stored(self, range));
            self.append_unknown(at, entry);
        }
        for entry in lacking.comments {
            let entry = entry.with_texts(|range| stored(self, range));
            self.append_comment(at, entry);
        }
        self.touch(at);
        self.compact_if_wasteful();
        Ok(())
    }

    /// The entries of `replaced` that `slot` lacks, each held one standing for one given back:
    /// none is lost for another found alike, none is there twice.
    fn lacking(&self, slot: ObjectSlot, replaced: &Replaced) -> Lacking {
        let from = replaced.texts();
        let kept = slice(&self.kept, self.aux_range(slot, |aux| aux.kept));
        let unknown = slice(&self.unknown, self.aux_range(slot, |aux| aux.unknown));
        let comments = slice(&self.comments, self.aux_range(slot, |aux| aux.comments));
        let text = |range| text_in(&self.texts, range);
        let given = |range| text_in(from, range);
        let same_kept = |held: &KeptEntry, entry: &KeptEntry| {
            held.reason == entry.reason
                && held.version == entry.version
                && text(held.type_name) == given(entry.type_name)
                && text(held.text) == given(entry.text)
        };
        let same_unknown = |held: &UnknownEntry, entry: &UnknownEntry| {
            held.key == entry.key
                && held.path == entry.path
                && text(held.name) == given(entry.name)
                && text(held.text) == given(entry.text)
        };
        let same_comment = |held: &CommentEntry, entry: &CommentEntry| {
            held.key == entry.key
                && held.trailing == entry.trailing
                && held.field.map(text) == entry.field.map(given)
                && text(held.text) == given(entry.text)
        };
        Lacking {
            kept: missing(kept, replaced.kept(), same_kept),
            unknown: missing(unknown, replaced.unknown(), same_unknown),
            comments: missing(comments, replaced.comments(), same_comment),
        }
    }

    /// Refuses (`TextsFull`) what `restore_component` would refuse for want of room: asked
    /// before the change it follows, so that the two stand or fall together. An entry that change
    /// takes off `slot` gives back the room it needs to come back.
    pub(crate) fn replaced_fits(
        &mut self,
        slot: ObjectSlot,
        replaced: &Replaced,
    ) -> Result<(), DocumentError> {
        self.replaced_fits_in((slot, replaced), u32::MAX as usize)
    }

    /// The work of `replaced_fits`, the texts holding `most` bytes.
    pub(crate) fn replaced_fits_in(
        &mut self,
        (slot, replaced): (ObjectSlot, &Replaced),
        most: usize,
    ) -> Result<(), DocumentError> {
        let given = texts_of(replaced.kept())
            .saturating_add(texts_of(replaced.unknown()))
            .saturating_add(texts_of(replaced.comments()));
        // The entries are compared only where they would not all hold.
        if self.texts_fit_in(given, most).is_ok() {
            return Ok(());
        }
        let lacking = self.lacking(slot, replaced).texts();
        self.texts_fit_in(lacking, most)
    }

    /// Takes off `slot` the blocks kept of the stable type name `type_name` (a type retired,
    /// a module the project no longer takes) into `replaced` (emptied first, its capacity
    /// kept), for the undo.
    pub fn remove_kept_blocks(
        &mut self,
        slot: ObjectSlot,
        type_name: &str,
        replaced: &mut Replaced,
    ) -> Result<(), DocumentError> {
        replaced.clear();
        let at = self.writable(slot)?;
        self.drop_kept(at, type_name, replaced);
        if !replaced.is_empty() {
            self.touch(at);
            self.compact_if_wasteful();
        }
        Ok(())
    }

    // ---- inside ----

    /// Copies out what the records of `subtree` (the top first) hold, into `removed`.
    fn take_subtree(
        &mut self,
        subtree: &[u32],
        types: &FrozenTypes,
        removed: &mut Removed,
    ) -> Result<(), DocumentError> {
        removed.objects.reserve(subtree.len());
        let top = subtree.first().copied().unwrap_or(NONE);
        let parent = self.records.get(top as usize).map_or(NONE, |r| r.parent);
        removed.parent = self.records.get(parent as usize).map(|record| record.id);
        let after = self.previous_sibling(top);
        removed.after = self.records.get(after as usize).map(|record| record.id);
        empty_map(&mut self.work.placed);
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
                .then(|| moved(&self.texts, record.name, &mut removed.texts));
            let order = moved(&self.texts, record.order, &mut removed.texts);
            let links_start = to_u32(removed.links.len());
            for index in record.links.0..record.links.1 {
                if let Some(&link) = self.links.get(index as usize) {
                    self.take_value(link, types, removed)?;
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
                self.take_aux(&aux, record.id, &mut object, removed);
            }
            removed.objects.push(object);
        }
        // Copies share their texts in the document, never here: refused before anything is
        // removed when they do not hold.
        range_after(0, removed.texts.len()).ok_or(DocumentError::TextsFull)?;
        self.dangling_to(removed);
        Ok(())
    }

    /// Copies the value of `link` into `removed`, its references numbered for the removal.
    fn take_value(
        &mut self,
        link: Link,
        types: &FrozenTypes,
        removed: &mut Removed,
    ) -> Result<(), DocumentError> {
        let Some(source) = self.column(link.key) else {
            return Err(DocumentError::Ecs(EcsError::NoComponent));
        };
        let holding = source.holds_references;
        let value = source
            .values
            .row(link.row)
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
        if let Some(copy) = column.row_mut(row) {
            self.references.renumber(copy, holding, references);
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
        let from = self.texts.as_str();
        object.kept = copied_entries(
            (slice(&self.kept, aux.kept), from),
            (&mut removed.kept, &mut removed.texts),
        );
        object.unknown = copied_entries(
            (slice(&self.unknown, aux.unknown), from),
            (&mut removed.unknown, &mut removed.texts),
        );
        object.comments = copied_entries(
            (slice(&self.comments, aux.comments), from),
            (&mut removed.comments, &mut removed.texts),
        );
        if let Some(held) = self.syntax.objects().get(aux.syntax as usize).copied() {
            object.syntax = copy_object(&self.syntax, &held, id, &[], &mut removed.syntax);
        }
        object.written_parent = aux.written_parent;
        object.source_key = aux
            .source_key
            .map(|key| moved(from, key, &mut removed.texts));
    }

    /// Writes into `removed` the references the objects left in the document hold to the
    /// objects removed: read in the index of the references, then only the values found there
    /// walked for their fields, never the values of the document.
    fn dangling_to(&mut self, removed: &mut Removed) {
        // No value names anything: nothing to look for. Otherwise one lookup per object
        // removed, and an object nothing names writes nothing.
        if self.referrers.named() == 0 {
            return;
        }
        let mut referring = core::mem::take(&mut self.work.referring);
        referring.clear();
        for object in &removed.objects {
            let placed = &self.work.placed;
            self.referrers.each(object.id, &mut |owner, key| {
                if !placed.contains_key(&owner) {
                    referring.push((owner, key));
                }
            });
        }
        referring.sort_unstable_by_key(|&(owner, key)| (owner, key.raw()));
        referring.dedup();
        let mut path = core::mem::take(&mut self.work.walk_path);
        let mut subject = core::mem::take(&mut self.work.walk_subject);
        let mut judgments = ReferenceJudgments::new();
        for &(owner, key) in &referring {
            let Some(record) = self.records.get(owner as usize) else {
                continue;
            };
            let Some(link) = self.links_of(record).iter().find(|link| link.key == key) else {
                continue;
            };
            let Some(value) = self
                .column(key)
                .and_then(|column| column.values.row(link.row))
            else {
                continue;
            };
            self.step();
            // A target removed: still an object of the document, among those taken.
            let (references, index, placed) = (&self.references, &self.index, &self.work.placed);
            let type_name = value.type_desc().stable_name;
            let owner_id = record.id;
            each_held_handle(value, (&mut judgments, &mut path), &mut |handle, field| {
                let Some(target) = references.id_of_handle(handle) else {
                    return;
                };
                let gone = index.get(&target).is_some_and(|at| placed.contains_key(at));
                if gone {
                    dangling_field(type_name, field, &mut subject);
                    let field = removed.store(&subject);
                    removed.dangling.push((owner_id, field, target));
                }
            });
        }
        self.work.referring = referring;
        self.work.walk_path = path;
        self.work.walk_subject = subject;
    }

    /// Puts the values of `removed` back into their columns, in order, their references
    /// numbered again; the row of each written into `rows`, the column made for one into
    /// `made`. The first refusal stops: what was put is in `rows` and `made`, for
    /// `take_back_values`.
    fn restore_values(
        &mut self,
        removed: &Removed,
        types: &FrozenTypes,
        rows: &mut Vec<u32>,
        made: &mut Vec<u32>,
    ) -> Result<(), DocumentError> {
        for &link in &removed.links {
            let value = removed
                .values
                .iter()
                .find(|(key, _)| *key == link.key)
                .and_then(|(_, column)| column.row(link.row))
                .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
            let index = usize::from(link.key.raw());
            if self.columns.get(index).is_none_or(Option::is_none) {
                made.push(to_u32(index));
            }
            let column = self.column_mut(types, link.key)?;
            let holds = column.holds_references;
            let row = column.values.push_reflected(value)?;
            rows.push(row);
            if let Some(value) = self
                .columns
                .get_mut(index)
                .and_then(Option::as_mut)
                .and_then(|column| column.values.row_mut(row))
            {
                removed
                    .references
                    .renumber(value, holds, &mut self.references);
            }
        }
        Ok(())
    }

    /// Takes out of their columns the values `restore_values` put, the last first: each was
    /// the last row of its column; and the columns it made go.
    fn take_back_values(&mut self, removed: &Removed, rows: &[u32], made: &[u32]) {
        for (&link, &row) in removed.links.iter().zip(rows).rev() {
            if let Some(column) = self
                .columns
                .get_mut(usize::from(link.key.raw()))
                .and_then(Option::as_mut)
            {
                // The row just put, the last one of its column, taken back last first: always
                // in the column, so never refused, and no other row moves.
                let taken = column.values.swap_remove(row);
                debug_assert!(taken.is_ok(), "the last row put is in its column");
            }
        }
        // The columns made go, and what was learned of their types with them.
        for &index in made {
            let index = index as usize;
            if let Some(column) = self.columns.get_mut(index) {
                *column = None;
            }
            if let Some(mark) = self.work.copies.get_mut(index) {
                *mark = UNKNOWN;
            }
        }
    }

    /// Adds back the objects of `removed` under `parent_at`, the top one right after the
    /// record `after`, their values already at `rows`, the room in the table checked: nothing
    /// here is refused. The slot of the top one.
    fn restore_objects(
        &mut self,
        removed: &Removed,
        parent_at: u32,
        after: u32,
        rows: &[u32],
    ) -> Option<ObjectSlot> {
        let mut placed = core::mem::take(&mut self.work.tops);
        placed.clear();
        let mut value = 0_usize;
        let mut top = None;
        for object in &removed.objects {
            let (under, place) = if object.parent == NONE {
                (parent_at, after)
            } else {
                // After the siblings given back before it: last, in their order.
                let under = placed
                    .get(object.parent as usize)
                    .copied()
                    .unwrap_or(parent_at);
                (under, self.last_child_of(under))
            };
            let name = object
                .name
                .map(|name| moved(&removed.texts, name, &mut self.texts));
            let order = moved(&removed.texts, object.order, &mut self.texts);
            let slot = self.place_record(object.id, under, (name, order), place);
            let at = slot.raw().index();
            top = top.or(Some(slot));
            placed.push(at);
            for &link in slice(&removed.links, object.links) {
                let row = rows.get(value).copied().unwrap_or(NONE);
                value += 1;
                if let Some(column) = self
                    .columns
                    .get_mut(usize::from(link.key.raw()))
                    .and_then(Option::as_mut)
                {
                    column.owners.push(at);
                }
                self.push_link(at, Link { key: link.key, row });
                self.refer(at, link.key, row);
            }
            self.restore_aux(at, object, removed);
        }
        self.work.tops = placed;
        top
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
        let from = removed.texts.as_str();
        let kept = copied_entries(
            (slice(&removed.kept, object.kept), from),
            (&mut self.kept, &mut self.texts),
        );
        let unknown = copied_entries(
            (slice(&removed.unknown, object.unknown), from),
            (&mut self.unknown, &mut self.texts),
        );
        let comments = copied_entries(
            (slice(&removed.comments, object.comments), from),
            (&mut self.comments, &mut self.texts),
        );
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
            .map(|key| moved(from, key, &mut self.texts));
        if let Some(aux) = self.aux_mut(at) {
            *aux = ObjectAux {
                owner: at,
                syntax,
                written_parent: object.written_parent,
                kept,
                unknown,
                comments,
                source_key,
            };
        }
        self.hold_source_key(at);
    }

    /// Adds `entry` to a list of the record `at`: the list and its waste `lists` gives, its
    /// range in the record `range` gives.
    fn append_entry<T: Copy>(
        &mut self,
        at: u32,
        entry: T,
        lists: impl FnOnce(&mut Self) -> (&mut Vec<T>, &mut usize),
        range: fn(&mut ObjectAux) -> &mut (u32, u32),
    ) {
        let Some(held) = self.aux_mut(at).map(|aux| *range(aux)) else {
            return;
        };
        let (list, waste) = lists(self);
        let grown = append(list, held, entry, waste);
        if let Some(aux) = self.aux_mut(at) {
            *range(aux) = grown;
        }
    }

    /// Adds `entry` to the kept blocks of the record `at`.
    pub(crate) fn append_kept(&mut self, at: u32, entry: KeptEntry) {
        self.append_entry(
            at,
            entry,
            |doc| (&mut doc.kept, &mut doc.waste.kept),
            |aux| &mut aux.kept,
        );
    }

    /// Adds `entry` to the unknown fields of the record `at`.
    fn append_unknown(&mut self, at: u32, entry: UnknownEntry) {
        self.append_entry(
            at,
            entry,
            |doc| (&mut doc.unknown, &mut doc.waste.unknown),
            |aux| &mut aux.unknown,
        );
    }

    /// Adds `entry` to the comments of the record `at`.
    pub(crate) fn append_comment(&mut self, at: u32, entry: CommentEntry) {
        self.append_entry(
            at,
            entry,
            |doc| (&mut doc.comments, &mut doc.waste.comments),
            |aux| &mut aux.comments,
        );
    }
}
