//! The changes of a document, one object at a time: what the editions apply (the lot of the
//! editions builds its steps and their inverses on them). Each change carries the revision of
//! the document; the hierarchy and the counts of descendants stay right after each one: a
//! move, a removal or an insertion after a sibling costs the depth of the object, never the
//! count of its siblings. An object read only (its identity twice) refuses every change, and
//! neither gains nor loses a child. A change keeps its buffers in the document, and the
//! buffers are compacted once their dead room passes their live room.

use core::num::NonZeroU32;

use t3dd_base::{BaseError, FieldPath, IdSource, RawHandle, StableId};
use t3dd_ecs::{
    ComponentKey, DetachedColumn, EcsError, FrozenTypes, ReferenceJudgments,
    each_entity_reference_under,
};
use t3dd_reflect::{
    Reflect, ReflectError, check_reached_bounds_keeping_infinities, resolve_field, resolve_mut,
};

use crate::document::Document;
use crate::document::compact::{WithTexts, each_text, moved, texts_of};
use crate::document::error::DocumentError;
use crate::document::referrers::refer_in;
use crate::document::scratch::copy_over;
use crate::document::snapshot::RemovedRows;
use crate::document::store::{
    AS_READ, CommentEntry, DocumentKey, KeptEntry, Link, NO, NONE, ObjectAux, ObjectRecord,
    ObjectSlot, References, TextRange, UNKNOWN, UnknownEntry, Waste, Work, YES, append, empty_map,
    flag, id_text, slice, slot_of, text_in,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::{each_handle_at, renumber_held};
use crate::edit::kept::held_bytes;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{DocumentClass, DocumentFormat, SourceTree};
use crate::format::{KeptReason, SourceSpot};
use crate::identity::{OrderPlacement, is_order_key, order_key_between};

/// The key a copy never keeps: it names the object of origin, not its copy.
const SOURCE_KEY: &str = "source_key";

/// The form `set_order` expects, as its refusal says it.
const ORDER_KEY_FORM: &str = "an order key of the digits 0-9A-Za-z";

/// Refuses an order key outside the digits `0-9A-Za-z`.
fn order_key_checked(order: &str) -> Result<(), DocumentError> {
    if is_order_key(order) {
        Ok(())
    } else {
        Err(DocumentError::Text(BaseError::TextInvalid {
            expected: ORDER_KEY_FORM,
        }))
    }
}

/// What a change of a component took away with it, to give back by
/// `Document::restore_component`: the blocks of its type kept as they were (an invalid value a
/// new one corrects, or blocks removed by their name), the fields unknown to the type that lay
/// inside the old value and, when the component itself goes (`remove_component`), every
/// unknown field and comment of its block. Filled into a buffer the caller gives, emptied
/// first, its capacity kept: once warm, a change writes into it without allocating. The step
/// of an undo owns it; the step of a gesture that a change joins copies it.
#[derive(Clone, Debug, Default)]
pub struct Replaced {
    /// Every text, end to end.
    texts: String,
    kept: Vec<KeptEntry>,
    unknown: Vec<UnknownEntry>,
    comments: Vec<CommentEntry>,
}

/// Order keys to give back to their objects (`Document::restore_order_keys`): each object and
/// its key, the texts end to end. A buffer of the caller, its capacity kept.
#[derive(Debug, Default)]
pub struct OrderKeys {
    keys: Vec<(ObjectSlot, TextRange)>,
    text: String,
}

impl OrderKeys {
    /// Empties it, keeping its capacity.
    pub fn clear(&mut self) {
        self.keys.clear();
        self.text.clear();
    }

    /// Whether it holds no key.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Adds the key `key` of `slot`.
    pub fn push(&mut self, slot: ObjectSlot, key: &str) {
        let start = to_u32(self.text.len());
        self.text.push_str(key);
        self.keys.push((
            slot,
            TextRange {
                start,
                len: to_u32(key.len()),
            },
        ));
    }
}

/// A block kept that a change took away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DroppedBlock<'r> {
    /// Why it was kept.
    pub reason: KeptReason,
    /// Its stable type name.
    pub type_name: &'r str,
    /// Its version.
    pub version: u32,
    /// Its text, as the file had it.
    pub text: &'r str,
    /// Where it started in its file.
    pub spot: SourceSpot,
}

/// A field unknown to its type that a change took away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DroppedField<'r> {
    /// Its type.
    pub key: ComponentKey,
    /// Where it lay in the value; empty for a field of the block itself.
    pub path: FieldPath,
    /// Its name.
    pub name: &'r str,
    /// Its value, as written.
    pub text: &'r str,
}

impl Replaced {
    /// Empties it, keeping the capacity of its buffers.
    pub fn clear(&mut self) {
        self.texts.clear();
        self.kept.clear();
        self.unknown.clear();
        self.comments.clear();
    }

    /// Whether nothing was taken away.
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.unknown.is_empty() && self.comments.is_empty()
    }

    /// The blocks kept taken away, in their order.
    pub fn blocks(&self) -> impl Iterator<Item = DroppedBlock<'_>> + '_ {
        self.kept.iter().map(|entry| DroppedBlock {
            reason: entry.reason,
            type_name: text_in(&self.texts, entry.type_name),
            version: entry.version,
            text: text_in(&self.texts, entry.text),
            spot: entry.spot,
        })
    }

    /// The unknown fields taken away, in their order.
    pub fn fields(&self) -> impl Iterator<Item = DroppedField<'_>> + '_ {
        self.unknown.iter().map(|entry| DroppedField {
            key: entry.key,
            path: entry.path,
            name: text_in(&self.texts, entry.name),
            text: text_in(&self.texts, entry.text),
        })
    }

    /// The count of comments taken away with a component.
    pub fn comment_count(&self) -> usize {
        self.comments.len()
    }

    pub(crate) fn texts(&self) -> &str {
        &self.texts
    }

    pub(crate) fn kept(&self) -> &[KeptEntry] {
        &self.kept
    }

    pub(crate) fn unknown(&self) -> &[UnknownEntry] {
        &self.unknown
    }

    pub(crate) fn comments(&self) -> &[CommentEntry] {
        &self.comments
    }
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

    /// Adds the object `id` under `parent` (`None`: a root), right after its sibling `after`
    /// (`None`: first), named `name`, of order key `order` — a key `order_key_for` made for
    /// that place. Refused when the identity is already an object, the parent is read only,
    /// or the key does not sort at that place (`scene.order_anchor_invalid`).
    pub fn insert_object(
        &mut self,
        id: StableId,
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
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
        let place = self.anchor(parent_at, after)?;
        self.fits(place, order, id)?;
        self.texts_fit(name.map_or(0, str::len).saturating_add(order.len()))?;
        let name = name.map(|name| self.store_text(name)).transpose()?;
        let order = self.store_text(order)?;
        self.insert_record(id, parent_at, name, order, place.0)
    }

    /// Names `slot` `name` (`None`: no name).
    pub fn set_name(&mut self, slot: ObjectSlot, name: Option<&str>) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let name_text = name.unwrap_or_default();
        self.texts_fit(name_text.len())?;
        let range = self.store_text(name_text)?;
        if let Some(record) = self.records.get_mut(at as usize) {
            if record.has(flag::NAMED) {
                self.waste
                    .let_go(record.has(flag::SHARED_NAME), record.name);
            }
            record.name = range;
            // A name of its own from now on.
            record.flags = match name {
                Some(_) => record.flags | flag::NAMED,
                None => record.flags & !flag::NAMED,
            } & !flag::SHARED_NAME;
        }
        self.touch(at);
        self.compact_if_wasteful();
        Ok(())
    }

    /// Gives `slot` the order key `order`, in its place; whether the key changed. A key
    /// outside the digits `0-9A-Za-z` is refused (one read from a file is kept, and said), and
    /// so is a key that does not sort between its siblings (`scene.order_anchor_invalid`):
    /// `move_object` moves an object to another place.
    pub fn set_order(&mut self, slot: ObjectSlot, order: &str) -> Result<bool, DocumentError> {
        let at = self.writable(slot)?;
        order_key_checked(order)?;
        let (current, id) = self.sort_key(at);
        if current == order {
            return Ok(false);
        }
        self.fits(
            (self.previous_sibling(at), self.next_sibling(at)),
            order,
            id,
        )?;
        self.texts_fit(order.len())?;
        self.put_order(at, order)?;
        self.compact_if_wasteful();
        Ok(true)
    }

    /// Moves `slot` under `parent` (`None`: a root), right after its sibling `after` (`None`:
    /// first), with the order key `order` that `order_key_for` made for that place. Refused as
    /// `set_parent` and `set_order` refuse.
    pub fn move_object(
        &mut self,
        slot: ObjectSlot,
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
        order: &str,
    ) -> Result<(), DocumentError> {
        let (at, parent_at) = self.movable(slot, parent)?;
        order_key_checked(order)?;
        let place = self.anchor_for_move(at, parent_at, after)?;
        let id = self.sort_key(at).1;
        self.fits(place, order, id)?;
        self.texts_fit(order.len())?;
        self.put_order(at, order)?;
        self.relink(at, parent_at, place.0);
        self.compact_if_wasteful();
        Ok(())
    }

    /// Moves `slot` under `parent` (`None`: a root), right after its sibling `after` (`None`:
    /// first), keeping its order key. Refused when `parent` is `slot` or under it, when the
    /// old or the new parent is read only, or when its key does not sort at that place
    /// (`move_object` gives it a key that does). The counts of descendants of the old and the
    /// new ancestors follow.
    pub fn set_parent(
        &mut self,
        slot: ObjectSlot,
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        let (at, parent_at) = self.movable(slot, parent)?;
        let place = self.anchor_for_move(at, parent_at, after)?;
        let (order, id) = self.sort_key(at);
        self.fits(place, order, id)?;
        self.relink(at, parent_at, place.0);
        Ok(())
    }

    /// Gives `slot` the component `value`, of a type of `types`: added, or in place of the one
    /// it has. Its bounds are checked, and, for a type that can hold a reference, its
    /// references read once, before anything changes: a reference deeper than a path can name
    /// refuses the value (`ecs.reflect_path_too_long`), the document as it was, so that every walk
    /// of a value a document holds takes it (`walk::each_held_handle`); the identities the
    /// reading met are those the index of who refers to whom counts, without a second walk.
    /// The blocks of the same type kept as they were, and the unknown fields that lay inside
    /// the old value, are taken away into `replaced` (emptied first, its capacity kept).
    pub fn set_component(
        &mut self,
        slot: ObjectSlot,
        types: &FrozenTypes,
        value: &dyn Reflect,
        replaced: &mut Replaced,
    ) -> Result<(), DocumentError> {
        replaced.clear();
        let at = self.writable(slot)?;
        let key = types.type_by_name(value.type_desc().stable_name)?;
        let mut named = core::mem::take(&mut self.work.named);
        named.clear();
        let set = self
            .read_named(types.may_hold_references(key), value, &mut named)
            .and_then(|()| self.put_component((at, key), types, value, &named));
        self.work.named = named;
        set?;
        self.after_component_write(at, key, value.type_desc().stable_name, replaced);
        Ok(())
    }

    /// Writes `value` into the field `field` of the component `key` of `slot`, in place:
    /// `before` hears the value the field holds first, then the bounds of that field alone are
    /// checked, then the field is written once, through the reflection, in the row the object
    /// holds — no copy of the component, no copy back. For a type that can hold a reference,
    /// the references of the value are read before anything changes (as `set_component` reads
    /// them), and those of the component counted again after. A field whose type is not
    /// assigned whole (`TypeDesc::assigns_whole`: an item that could not be made, a field the
    /// reflection skips), or the whole component (an empty path), goes through a copy of the
    /// component given to `set_component`, all or nothing as before. What the write takes away
    /// goes into `replaced`, as for `set_component`. `Ok(false)`, nothing changed, when the
    /// object has no component `key`.
    ///
    /// # Errors
    ///
    /// The object read only; a path the component does not have, a value its field refuses or
    /// one out of its bounds (`Ecs(Reflect(..))`), nothing changed.
    pub fn set_field(
        &mut self,
        slot: ObjectSlot,
        (types, copy_kept_bytes): (&FrozenTypes, u64),
        (key, field): (ComponentKey, &FieldPath),
        value: &dyn Reflect,
        before: &mut dyn FnMut(&dyn Reflect) -> Result<(), ReflectError>,
        replaced: &mut Replaced,
    ) -> Result<bool, DocumentError> {
        replaced.clear();
        let at = self.writable(slot)?;
        let refused = |error: ReflectError| DocumentError::Ecs(EcsError::Reflect(error));
        let Some(row) = self.row_of(at, key) else {
            return Ok(false);
        };
        // Read before anything is written.
        let name = types.decl(key)?.desc.stable_name;
        let column = self
            .column(key)
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        // A component assigned whole has every part assigned whole: the answer its column
        // keeps, the type of the part walked only for one that is not.
        let component_whole = column.values.assigns_whole();
        let current = column
            .values
            .row(row)
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        // The value and its field by the steps of a path: an optional value takes none, an
        // enumeration two.
        let (held, reached) = resolve_field(current, field).map_err(refused)?;
        before(held).map_err(refused)?;
        // The value written in place is the one the path reaches: its type says.
        let whole = reached.filter(|_| component_whole || held.type_desc().assigns_whole());
        let Some(reached) = whole else {
            // Through the copy of the component this document keeps for its type, given whole:
            // all or nothing.
            let mut scratch = core::mem::take(&mut self.work.scratch);
            let done = self.set_through_copy(
                &mut scratch,
                (slot, row),
                (types, copy_kept_bytes),
                (key, field, value),
                replaced,
            );
            self.work.scratch = scratch;
            return done.map(|()| true);
        };
        check_reached_bounds_keeping_infinities(reached, value).map_err(refused)?;
        let mut named = core::mem::take(&mut self.work.named);
        let written = self.write_in_place(
            (at, key, row),
            (field, value),
            types.may_hold_references(key),
            &mut named,
        );
        self.work.named = named;
        written?;
        self.after_component_write(at, key, name, replaced);
        Ok(true)
    }

    /// `set_field` through a copy of the component of `row`, kept in `scratch` for its type: the
    /// copy assigned over the last one, its field written, then given whole to
    /// `set_component`, which checks it all before anything changes.
    fn set_through_copy(
        &mut self,
        scratch: &mut Vec<Option<Box<dyn DetachedColumn>>>,
        (slot, row): (ObjectSlot, u32),
        (types, copy_kept_bytes): (&FrozenTypes, u64),
        (key, field, value): (ComponentKey, &FieldPath, &dyn Reflect),
        replaced: &mut Replaced,
    ) -> Result<(), DocumentError> {
        let refused = |error: ReflectError| DocumentError::Ecs(EcsError::Reflect(error));
        let current = self
            .column(key)
            .and_then(|column| column.values.row(row))
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        let copy = scratch_column(scratch, types, key)?;
        let made = copy_over(&mut **copy, 0, current)?;
        let place = copy
            .row_mut(made)
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        write_field(resolve_mut(place, field).map_err(refused)?, value).map_err(refused)?;
        let written = copy
            .row(made)
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        // The texts and lists a copy holds keep their room for the next write, up to
        // `copy_kept_bytes`: past it, the copy goes with them.
        let large = u64::try_from(held_bytes(written)).unwrap_or(u64::MAX) > copy_kept_bytes;
        let set = self.set_component(slot, types, written, replaced);
        if large {
            copy.truncate(0);
        }
        set
    }

    /// Writes `value` into the field `field` of the row `row` of the component `key` of the
    /// record `at`, in place (`set_field`): for a type that can hold a reference (`holds`), the
    /// references of the value judged first, at the depth of the field, before anything
    /// changes, then those of the whole component counted again into `named`.
    fn write_in_place(
        &mut self,
        (at, key, row): (u32, ComponentKey, u32),
        (field, value): (&FieldPath, &dyn Reflect),
        holds: bool,
        named: &mut Vec<StableId>,
    ) -> Result<(), DocumentError> {
        let refused = |error: ReflectError| DocumentError::Ecs(EcsError::Reflect(error));
        if holds {
            // The references of the value judged where it will lie, the way down to the field
            // counted as the walk of the whole component counts it: one the component could
            // not name is refused before anything changes.
            let Self { columns, work, .. } = &mut *self;
            let root = columns
                .get(usize::from(key.raw()))
                .and_then(Option::as_ref)
                .and_then(|column| column.values.row(row))
                .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
            each_entity_reference_under(
                (root, field),
                value,
                (&mut ReferenceJudgments::new(), &mut work.walk_path),
                &mut |_, _| {},
            )?;
        }
        let place = self
            .columns
            .get_mut(usize::from(key.raw()))
            .and_then(Option::as_mut)
            .and_then(|column| column.values.row_mut(row))
            .ok_or(DocumentError::Ecs(EcsError::NoSuchRow))?;
        write_field(resolve_mut(place, field).map_err(refused)?, value).map_err(refused)?;
        if !holds {
            return Ok(());
        }
        // The references of the whole component, counted again.
        named.clear();
        self.forget(at, key);
        let counted = match self
            .columns
            .get(usize::from(key.raw()))
            .and_then(Option::as_ref)
            .and_then(|column| column.values.row(row))
        {
            Some(component) => {
                named_of(&self.references, &mut self.work.walk_path, component, named)
            }
            None => Ok(()),
        };
        for &target in named.iter() {
            self.referrers.add(target, at, key);
        }
        counted
    }

    /// What follows a write of the component `key`, of the type named `name`, of the record
    /// `at`: the blocks of the type kept as they were and the unknown fields that lay inside
    /// the old value taken away into `replaced`; the record touched.
    fn after_component_write(
        &mut self,
        at: u32,
        key: ComponentKey,
        name: &str,
        replaced: &mut Replaced,
    ) {
        self.drop_kept(at, name, replaced);
        self.drop_unknown(at, key, Within::Value, replaced);
        self.touch(at);
        self.compact_if_wasteful();
    }

    /// Whether a write of the component `key`, of the type named `name`, on `slot` would take
    /// something away into its `Replaced` (`after_component_write`): a block of the type kept
    /// as it was, or a field its type does not know inside the old value. The tests of
    /// `drop_kept` and `drop_unknown` (`Within::Value`), read before the write.
    pub(crate) fn write_takes_away(&self, slot: ObjectSlot, key: ComponentKey, name: &str) -> bool {
        slice(&self.kept, self.aux_range(slot, |aux| aux.kept))
            .iter()
            .any(|entry| text_in(&self.texts, entry.type_name) == name)
            || slice(&self.unknown, self.aux_range(slot, |aux| aux.unknown))
                .iter()
                .any(|entry| entry.key == key && !entry.path.is_empty())
    }

    /// The row the record `at` holds of the component `key`, if it has one.
    fn row_of(&self, at: u32, key: ComponentKey) -> Option<u32> {
        self.records
            .get(at as usize)
            .and_then(|record| self.links_of(record).iter().find(|link| link.key == key))
            .map(|link| link.row)
    }

    /// Reads the references of `value`, given whole, when its type can hold one (`holds`):
    /// the identities they name pushed in `named`, once each time they are met. Fresh verdicts:
    /// this walk refuses exactly what the walks of a document would refuse.
    fn read_named(
        &mut self,
        holds: bool,
        value: &dyn Reflect,
        named: &mut Vec<StableId>,
    ) -> Result<(), DocumentError> {
        if !holds {
            return Ok(());
        }
        named_of(&self.references, &mut self.work.walk_path, value, named)
    }

    /// Puts `value` as the component `key` of the record `at`, in place of the one it has; the
    /// identities it names, `named`, counted in the index of who refers to whom.
    fn put_component(
        &mut self,
        (at, key): (u32, ComponentKey),
        types: &FrozenTypes,
        value: &dyn Reflect,
        named: &[StableId],
    ) -> Result<(), DocumentError> {
        match self.row_of(at, key) {
            // Over a value of the type, written in place: no value made, a text or a list
            // keeping its room (`004-monde-entites-et-composants` 80.1); the references it names are
            // read again.
            Some(old)
                if self
                    .column_mut(types, key)?
                    .values
                    .assign_reflected(old, value)? =>
            {
                self.forget(at, key);
            }
            Some(old) => {
                self.column_mut(types, key)?.values.push_reflected(value)?;
                // The new value takes the row of the old one: no row of another object moves.
                self.forget(at, key);
                self.column_mut(types, key)?.values.swap_remove(old)?;
            }
            None => {
                let row = self.column_mut(types, key)?.values.push_reflected(value)?;
                self.column_mut(types, key)?.owners.push(at);
                self.push_link(at, Link { key, row });
            }
        }
        for &target in named {
            self.referrers.add(target, at, key);
        }
        Ok(())
    }

    /// Takes the component `key` off `slot`, with the unknown fields and the comments of its
    /// block, into `replaced` (emptied first, its capacity kept); whether it had one.
    pub fn remove_component(
        &mut self,
        slot: ObjectSlot,
        key: ComponentKey,
        replaced: &mut Replaced,
    ) -> Result<bool, DocumentError> {
        replaced.clear();
        let at = self.writable(slot)?;
        let removed = self.drop_component(at, key)?;
        if removed {
            self.drop_unknown(at, key, Within::Block, replaced);
            self.drop_comments(at, key, replaced);
            self.touch(at);
            self.compact_if_wasteful();
        }
        Ok(removed)
    }

    /// Copies each of `sources` and every object under it under `parent` (`None`: as roots),
    /// with identities drawn from `ids`; the slots of the copies of the sources, in order,
    /// into `out`. A source under another source is copied with it, once. A reference of a
    /// value to an object copied points to its copy; one to an object outside the copy stays.
    /// Kept blocks, unknown fields, comments and the keys and tables held by syntax are copied
    /// too; the key of source is not. The copies of the sources go right after `after`
    /// (`None`: first), in order, with order keys made for that place; the objects under them
    /// keep theirs. All or nothing: a subtree that holds an object read only, a value whose
    /// type does not copy, an identity drawn that is already an object, or a place without
    /// room for the keys (`scene.order_anchor_invalid`: `order_key_for` makes room), or a table
    /// without room for every copy, refuse the copy before anything is added.
    pub fn copy_subtrees(
        &mut self,
        sources: &[ObjectSlot],
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
        types: &FrozenTypes,
        ids: &mut IdSource,
        out: &mut Vec<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        let parent_at = match parent {
            Some(parent) => self.writable(parent)?,
            None => NONE,
        };
        let place = self.anchor(parent_at, after)?;
        let mut work = core::mem::take(&mut self.work);
        let copied = self.copy_with(&mut work, sources, (parent_at, place), types, ids, out);
        self.work = work;
        copied?;
        self.compact_if_wasteful();
        Ok(())
    }

    /// Writes into `out` an order key for a new child of `parent` (`None`: a root), placed
    /// right after the sibling `after` (`None`: before every sibling); `after` must be a child
    /// of `parent` (`scene.order_anchor_invalid`). When no key lies there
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
        // The sibling after `after` is the next in the order: no walk. A sibling of another
        // parent anchors nothing.
        let (after_at, next) = self.anchor(parent_at, after)?;
        let after_at = (after_at != NONE).then_some(after_at);
        let before = after_at.map_or("", |after| self.sort_key(after).0);
        let next_key = (next != NONE).then(|| self.sort_key(next).0);
        let placement = order_key_between(before, next_key, out);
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

    /// Gives each sibling of `keys` back the order key it had, in one call: the undo of a
    /// renewal (the keys `renewed_order_keys` gave), or of the keys an edit wrote. No key is
    /// checked, neither its digits nor its neighbours: these are the keys of before, which a
    /// file may hold outside the digits, tied, or in groups a renewal took in, and which,
    /// given back one by one, would cross one another. The siblings stay linked as they are:
    /// a renewal keeps their order, the keys of before had it. Their old keys are dead room.
    /// All or nothing: refused before any change when an object is gone or read only. An
    /// object listed twice takes the first of its keys, the one of before. `keys` is a buffer
    /// of the caller: once warm, giving the keys back allocates nothing (`004-identites-compositions-et-documents.md` A15.6).
    pub fn restore_order_keys(&mut self, keys: &OrderKeys) -> Result<(), DocumentError> {
        for &(slot, _) in &keys.keys {
            self.writable(slot)?;
        }
        // Every key given back holds in the texts, checked once: none is refused half way.
        self.texts_fit(keys.text.len())?;
        for &(slot, range) in keys.keys.iter().rev() {
            // Checked above: nothing between gives an object back nor takes one.
            if let Ok(at) = self.writable(slot) {
                self.put_order(at, text_in(&keys.text, range))?;
            }
        }
        self.compact_if_wasteful();
        Ok(())
    }

    /// Gives `slot`, a root whose parent is not in the document, the parent `parent` its file
    /// writes: what a move to the roots took away from an object written under an object the
    /// document does not hold (an object of a composition, `004-identites-compositions-et-documents.md` A15.6). Refused for
    /// an object that is no longer a root (`scene.object_stale`), and for a parent the
    /// document holds (`scene.parent_held_by_document`, `008-api-publique.md` A16.10).
    pub fn set_written_parent(
        &mut self,
        slot: ObjectSlot,
        parent: StableId,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let root = self
            .records
            .get(at as usize)
            .is_some_and(|record| record.parent == NONE);
        if !root {
            // No longer the root it was: what was noted of it is stale.
            return Err(DocumentError::Stale);
        }
        if self.index.contains_key(&parent) {
            return Err(DocumentError::ParentHeldByDocument(parent));
        }
        if let Some(aux) = self.aux_mut(at) {
            aux.written_parent = Some(parent);
        }
        self.touch(at);
        Ok(())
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
    pub(crate) fn writable_at(&self, at: u32) -> Result<(), DocumentError> {
        match self.records.get(at as usize) {
            Some(record) if record.has(flag::DUPLICATE) => Err(DocumentError::ReadOnly),
            _ => Ok(()),
        }
    }

    /// The place right after `after` among the children of `parent_at` where the record `at`
    /// moves: as `anchor`, the record itself left out of its siblings; right after itself is
    /// the place it holds.
    fn anchor_for_move(
        &self,
        at: u32,
        parent_at: u32,
        after: Option<ObjectSlot>,
    ) -> Result<(u32, u32), DocumentError> {
        let (before, next) = self.anchor(parent_at, after)?;
        if before == at {
            // Right after itself: the place it holds, between its neighbours.
            return Ok((self.previous_sibling(at), self.next_sibling(at)));
        }
        let next = if next == at {
            self.next_sibling(at)
        } else {
            next
        };
        Ok((before, next))
    }

    /// The record of `slot` and of its new parent `parent`, when the move is allowed: neither
    /// the object, nor its old or new parent, read only; the new parent not under it.
    fn movable(
        &self,
        slot: ObjectSlot,
        parent: Option<ObjectSlot>,
    ) -> Result<(u32, u32), DocumentError> {
        let at = self.writable(slot)?;
        let parent_at = match parent {
            Some(parent) => self.writable(parent)?,
            None => NONE,
        };
        let old = self.records.get(at as usize).map_or(NONE, |r| r.parent);
        self.writable_at(old)?;
        let mut up = parent_at;
        while let Some(record) = self.records.get(up as usize) {
            if up == at {
                return Err(DocumentError::Cycle);
            }
            up = record.parent;
        }
        Ok((at, parent_at))
    }

    /// Takes the record `at` out of its siblings and puts it under `parent_at` right after the
    /// record `after` (`NONE`: first); the counts of descendants of the old and the new
    /// ancestors follow.
    fn relink(&mut self, at: u32, parent_at: u32, after: u32) {
        self.unlink(at);
        let (old, size) = self
            .records
            .get(at as usize)
            .map_or((NONE, 0), |record| (record.parent, record.descendants + 1));
        self.remove_descendants(old, size);
        let aux = match self.records.get_mut(at as usize) {
            Some(record) => {
                record.parent = parent_at;
                record.aux
            }
            None => NONE,
        };
        self.touch(at);
        if let Some(aux) = self.aux.get_mut(aux as usize) {
            aux.written_parent = None;
        }
        self.link_after(parent_at, after, at);
        self.add_descendants(parent_at, size);
    }

    /// Gives the record `at` the order key `order`, its old key dead. Refused (`TextsFull`)
    /// when the texts have no room for it: nothing changed.
    fn put_order(&mut self, at: u32, order: &str) -> Result<(), DocumentError> {
        let range = self.store_text(order)?;
        if let Some(record) = self.records.get_mut(at as usize) {
            self.waste
                .let_go(record.has(flag::SHARED_ORDER), record.order);
            record.order = range;
            // A key of its own from now on.
            record.flags &= !flag::SHARED_ORDER;
        }
        self.touch(at);
        Ok(())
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
        // The run, read along the list in its order: the siblings of the key before, up to
        // `after`, then those of the key after.
        let begin = match after_at {
            Some(after) => {
                let before = self.sort_key(after).0;
                let mut begin = after;
                loop {
                    self.step();
                    let previous = self.previous_sibling(begin);
                    if previous == NONE || self.sort_key(previous).0 != before {
                        break begin;
                    }
                    begin = previous;
                }
            }
            None => NONE,
        };
        let mut walk = begin;
        while walk != NONE {
            self.step();
            sorted.push(walk);
            if Some(walk) == after_at {
                break;
            }
            walk = self.next_sibling(walk);
        }
        let place = sorted.len();
        let mut next = match after_at {
            Some(after) => self.next_sibling(after),
            None => self.first_child_of(parent_at),
        };
        let group_end = |document: &Self, sorted: &mut Vec<u32>, from: u32| -> u32 {
            let group = document.sort_key(from).0;
            let mut at = from;
            while at != NONE && document.sort_key(at).0 == group {
                document.step();
                sorted.push(at);
                at = document.next_sibling(at);
            }
            at
        };
        if next != NONE {
            next = group_end(self, &mut sorted, next);
        }
        let lower_at = if begin == NONE {
            NONE
        } else {
            self.previous_sibling(begin)
        };
        let fits = loop {
            let lower = if lower_at == NONE {
                ""
            } else {
                self.sort_key(lower_at).0
            };
            let upper = (next != NONE).then(|| self.sort_key(next).0);
            let new_keys = sorted.len() + 1;
            // No key between the bounds, and the spread would fail at its first key: the next
            // group joins at the cost of its keys, never of a spread of the whole run.
            let room = order_key_between(lower, upper, &mut key) == OrderPlacement::Between;
            if room
                && spread(
                    lower,
                    upper,
                    new_keys,
                    (&mut text, &mut keys),
                    &mut spans,
                    &mut key,
                )
            {
                break true;
            }
            if next != NONE {
                // The siblings of the bound above join the run.
                next = group_end(self, &mut sorted, next);
            } else {
                // Without a bound above, keys always fit after a key of the digits, and after
                // any other the key made is cut into the digits: a defence, never reached but
                // for a key before above every digit.
                break false;
            }
        };
        let read_only = sorted.iter().any(|&at| {
            self.records
                .get(at as usize)
                .is_some_and(|r| r.has(flag::DUPLICATE))
        });
        let outcome = if read_only {
            Err(DocumentError::ReadOnly)
        } else if fits {
            self.put_spread(&sorted, place, (&text, &keys), out)
                .map(|()| true)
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

    /// Gives each record of the run `sorted` its new key among those `keys` cuts in `text`, the
    /// old one recorded for `renewed_order_keys`; the key of the rank `place`, a new child's,
    /// written into `out`. Refused (`TextsFull`) before any change when the texts have no room
    /// for the new keys.
    fn put_spread(
        &mut self,
        sorted: &[u32],
        place: usize,
        (text, keys): (&str, &[(u32, u32)]),
        out: &mut String,
    ) -> Result<(), DocumentError> {
        // Every new key holds in the texts, checked once: none is refused half way.
        self.texts_fit(text.len())?;
        // The new key takes the rank `place`; each sibling of the run keeps its rank.
        for rank in 0..=sorted.len() {
            let range = keys.get(rank + 1).copied().unwrap_or_default();
            let new = text
                .get(range.0 as usize..range.1 as usize)
                .unwrap_or_default();
            if rank == place {
                out.clear();
                out.push_str(new);
                continue;
            }
            let sibling = if rank > place { rank - 1 } else { rank };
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
            self.put_order(at, new)?;
        }
        Ok(())
    }

    /// Whether `count` more objects fit in the table: the free slots, and the indices never
    /// used (`NONE` is no index). What an insertion checks before it writes.
    pub(crate) fn has_room(&self, count: usize) -> bool {
        let unused = (NONE as usize).saturating_sub(self.records.len());
        self.free.len().saturating_add(unused) >= count
    }

    /// Adds the object `id`, its identity free, under the record `parent_at` (`NONE`: a
    /// root) right after the record `after` (`NONE`: first), its name and its order key
    /// already in the texts of the document and checked for that place. Refused when the
    /// table is full.
    pub(crate) fn insert_record(
        &mut self,
        id: StableId,
        parent_at: u32,
        name: Option<TextRange>,
        order: TextRange,
        after: u32,
    ) -> Result<ObjectSlot, DocumentError> {
        if !self.has_room(1) {
            return Err(DocumentError::Ecs(EcsError::Full));
        }
        Ok(self.place_record(id, parent_at, (name, order), after))
    }

    /// `insert_record`, the room already checked (`has_room`): nothing here is refused.
    pub(crate) fn place_record(
        &mut self,
        id: StableId,
        parent_at: u32,
        (name, order): (Option<TextRange>, TextRange),
        after: u32,
    ) -> ObjectSlot {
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
            prev_sibling: NONE,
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
                    let before = slot.revision;
                    *slot = record;
                    self.watch.note(at, before);
                }
                at
            }
            None => {
                let at = to_u32(self.records.len());
                self.records.push(record);
                self.watch.note(at, AS_READ);
                self.reserve_for_a_record_made();
                at
            }
        };
        self.index.insert(id, at);
        self.link_after(parent_at, after, at);
        self.add_descendants(parent_at, 1);
        slot_of(at as usize, &record)
    }

    /// Marks the record `at` changed at the revision of the document.
    pub(crate) fn touch(&mut self, at: u32) {
        let revision = self.revision;
        if let Some(record) = self.records.get_mut(at as usize) {
            let before = core::mem::replace(&mut record.revision, revision);
            self.watch.note(at, before);
            if before == AS_READ {
                self.origins.note_left(at);
            }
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
    pub(crate) fn collect_subtree(&self, top: u32, out: &mut Vec<u32>) {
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
    pub(crate) fn remove_collected(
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
        self.unlink(top);
        self.remove_descendants(parent, size);
        for &at in subtree {
            self.drop_components(at, None)?;
            self.free_record(at);
        }
        Ok(())
    }

    /// Takes every component off the record `at`, from the last: each one taken off leaves the
    /// others in place. With `removed`, each value is moved there, never dropped
    /// (`RemovedRows`).
    pub(crate) fn drop_components(
        &mut self,
        at: u32,
        mut removed: Option<&mut RemovedRows>,
    ) -> Result<(), DocumentError> {
        while let Some(key) = self
            .records
            .get(at as usize)
            .and_then(|record| self.links_of(record).last())
            .map(|link| link.key)
        {
            let into = removed
                .as_deref_mut()
                .and_then(|removed| removed.column(key));
            self.drop_component_into(at, key, into)?;
        }
        Ok(())
    }

    /// Adds `link` to the components of the record `at`; its range moves to the end of the
    /// links when another lies after it.
    pub(crate) fn push_link(&mut self, at: u32, link: Link) {
        let Some(range) = self.records.get(at as usize).map(|record| record.links) else {
            return;
        };
        let range = append(&mut self.links, range, link, &mut self.waste.links);
        if let Some(record) = self.records.get_mut(at as usize) {
            record.links = range;
        }
    }

    /// Takes the component `key` off the record `at`: its row given back, the row that takes
    /// its place given to its owner.
    fn drop_component(&mut self, at: u32, key: ComponentKey) -> Result<bool, DocumentError> {
        self.drop_component_into(at, key, None)
    }

    /// As `drop_component`, the value moved to `into` (a column of its type) when it is given,
    /// instead of dropped.
    fn drop_component_into(
        &mut self,
        at: u32,
        key: ComponentKey,
        into: Option<&mut dyn DetachedColumn>,
    ) -> Result<bool, DocumentError> {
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
        self.forget(at, key);
        let column = self
            .columns
            .get_mut(usize::from(key.raw()))
            .and_then(Option::as_mut)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        let last = column.values.len().saturating_sub(1);
        match into {
            Some(into) => column.values.swap_remove_into(row, into)?,
            None => column.values.swap_remove(row)?,
        }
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

    /// Whether the texts of the kept blocks, unknown fields and comments of the record `at` are
    /// shared with a copy, or with the source of one: they still live when it lets them go.
    fn shares_texts(&self, at: u32) -> bool {
        self.records
            .get(at as usize)
            .is_some_and(|record| record.has(flag::SHARED_TEXTS))
    }

    /// Takes off the record `at` the blocks kept of the stable type name `name`, into
    /// `replaced`.
    pub(crate) fn drop_kept(&mut self, at: u32, name: &str, replaced: &mut Replaced) {
        let dropped = self.drop_entries(
            at,
            |texts, entry: &KeptEntry| text_in(texts, entry.type_name) == name,
            |doc| (&mut doc.kept, doc.texts.as_str(), &mut doc.waste),
            (&mut replaced.kept, &mut replaced.texts),
            |aux| &mut aux.kept,
        );
        self.waste.kept += dropped;
    }

    /// Takes off the record `at` the unknown fields of `key` — those inside its value, or
    /// every one of its block — into `replaced`.
    fn drop_unknown(
        &mut self,
        at: u32,
        key: ComponentKey,
        within: Within,
        replaced: &mut Replaced,
    ) {
        let dropped = self.drop_entries(
            at,
            |_, entry: &UnknownEntry| {
                entry.key == key && (within == Within::Block || !entry.path.is_empty())
            },
            |doc| (&mut doc.unknown, doc.texts.as_str(), &mut doc.waste),
            (&mut replaced.unknown, &mut replaced.texts),
            |aux| &mut aux.unknown,
        );
        self.waste.unknown += dropped;
    }

    /// Takes off the record `at` the comments of the block of `key`, into `replaced`.
    fn drop_comments(&mut self, at: u32, key: ComponentKey, replaced: &mut Replaced) {
        let dropped = self.drop_entries(
            at,
            |_, entry: &CommentEntry| entry.key == key,
            |doc| (&mut doc.comments, doc.texts.as_str(), &mut doc.waste),
            (&mut replaced.comments, &mut replaced.texts),
            |aux| &mut aux.comments,
        );
        self.waste.comments += dropped;
    }

    /// Takes off a list of the record `at` the entries `take` chooses (given the texts of the
    /// document), into `out`: the list, the texts and the waste `list` gives, its range in the
    /// record `range` gives. The count of entries taken off, dead room of that list.
    fn drop_entries<T: WithTexts>(
        &mut self,
        at: u32,
        take: impl Fn(&str, &T) -> bool,
        list: impl FnOnce(&mut Self) -> (&mut Vec<T>, &str, &mut Waste),
        out: (&mut Vec<T>, &mut String),
        range: fn(&mut ObjectAux) -> &mut (u32, u32),
    ) -> usize {
        let shared = self.shares_texts(at);
        let aux_at = self.records.get(at as usize).map_or(NONE, |r| r.aux);
        let Some(held) = self.aux.get_mut(aux_at as usize).map(|aux| *range(aux)) else {
            return 0;
        };
        let (entries, texts, waste) = list(self);
        let end = take_entries(
            (entries, held),
            texts,
            |entry| take(texts, entry),
            out,
            |range| waste.let_go(shared, range),
        );
        if let Some(aux) = self.aux.get_mut(aux_at as usize) {
            range(aux).1 = end;
        }
        (held.1 - end) as usize
    }

    /// Frees the record `at`: its identity forgotten, its room dead, its slot given again with
    /// a new generation, or retired at the last one; marked changed at the revision of the
    /// document, as any change.
    fn free_record(&mut self, at: u32) {
        self.drop_record_room(at);
        self.touch(at);
        let Some(record) = self.records.get_mut(at as usize) else {
            return;
        };
        record.flags = 0;
        record.first_child = NONE;
        record.next_sibling = NONE;
        record.prev_sibling = NONE;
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
        if !retired {
            self.free.push(at);
        }
    }

    /// Counts dead the room of the record `at` — its name, its order key, its auxiliary record
    /// and what it holds, its object by syntax — empties its auxiliary record and forgets its
    /// identity in the index; its components are taken off before (`drop_components`), its
    /// place in the hierarchy is the caller's.
    pub(crate) fn drop_record_room(&mut self, at: u32) {
        let Some(record) = self.records.get(at as usize).copied() else {
            return;
        };
        // A name or an order key shared with a copy, or with its source, dies with the last of
        // its holders.
        self.waste
            .let_go(record.has(flag::SHARED_NAME), record.name);
        self.waste
            .let_go(record.has(flag::SHARED_ORDER), record.order);
        if let Some(aux) = self.aux.get(record.aux as usize).copied() {
            self.waste.aux += 1;
            self.waste.syntax += usize::from(aux.syntax != NONE);
            self.waste.texts += aux.source_key.map_or(0, |key| key.len as usize);
            // Its kept blocks, unknown fields and comments die with it, and their texts.
            let shared = record.has(flag::SHARED_TEXTS);
            let kept = slice(&self.kept, aux.kept);
            let unknown = slice(&self.unknown, aux.unknown);
            let comments = slice(&self.comments, aux.comments);
            self.waste.kept += kept.len();
            self.waste.unknown += unknown.len();
            self.waste.comments += comments.len();
            each_text(kept, |range| self.waste.let_go(shared, range));
            each_text(unknown, |range| self.waste.let_go(shared, range));
            each_text(comments, |range| self.waste.let_go(shared, range));
            // The entry is emptied: a compaction walks the entries, and skips a dead one.
            if let Some(entry) = self.aux.get_mut(record.aux as usize) {
                *entry = ObjectAux::EMPTY;
            }
        }
        if self.index.get(&record.id) == Some(&at) {
            self.index.remove(&record.id);
        }
    }

    /// The copy of `copy_subtrees`, its buffers in `work`.
    fn copy_with(
        &mut self,
        work: &mut Work,
        sources: &[ObjectSlot],
        (parent_at, place): (u32, (u32, u32)),
        types: &FrozenTypes,
        ids: &mut IdSource,
        out: &mut Vec<ObjectSlot>,
    ) -> Result<(), DocumentError> {
        // The sources marked; a source with a source above it is copied with it.
        /// Fixed (structure): the mark of a source, the first of the two marks.
        const SOURCE: u8 = 1;
        /// Fixed (structure): the mark of a source without a source above it, the second of
        /// the two marks.
        const TOP: u8 = 2;
        // Only the sources have a mark: the other records of the document are not touched.
        empty_map(&mut work.marks);
        for &source in sources {
            let at = self.at(source).ok_or(DocumentError::Stale)?;
            work.marks.insert(at, SOURCE);
        }
        work.tops.clear();
        for &source in sources {
            let at = source.raw().index();
            if work.marks.get(&at) == Some(&TOP) {
                continue;
            }
            let mut up = self.records.get(at as usize).map_or(NONE, |r| r.parent);
            let mut held = false;
            while let Some(record) = self.records.get(up as usize) {
                if work.marks.contains_key(&up) {
                    held = true;
                    break;
                }
                up = record.parent;
            }
            if !held {
                work.marks.insert(at, TOP);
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
        // The keys of the copies of the sources, made for their place before any identity is
        // drawn: a copy refused for want of room leaves the source of identities as it was.
        let lower = if place.0 == NONE {
            ""
        } else {
            self.sort_key(place.0).0
        };
        let upper = (place.1 != NONE).then(|| self.sort_key(place.1).0);
        let fits = spread(
            lower,
            upper,
            work.tops.len(),
            (&mut work.spread_text, &mut work.spread),
            &mut work.spans,
            &mut work.spread_key,
        );
        if !fits {
            return Err(DocumentError::OrderAnchor);
        }
        // The room for every copy, checked once: nothing is added when the table is full.
        if !self.has_room(work.subtree.len()) {
            return Err(DocumentError::Ecs(EcsError::Full));
        }
        // The keys of the copies of the sources hold in the texts, checked once, and so do the
        // texts each copy shares, once it has its own: else no save could write them.
        let shared: usize = work
            .subtree
            .iter()
            .filter_map(|&at| self.records.get(at as usize))
            .map(|record| self.texts_to_copy(record))
            .sum();
        self.texts_fit(work.spread_text.len().saturating_add(shared))?;
        empty_map(&mut work.new_ids);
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
        empty_map(&mut work.placed);
        let mut top_rank = 0_usize;
        let mut after_top = place.0;
        for index in 0..work.subtree.len() {
            let Some(at) = work.subtree.get(index).copied() else {
                continue;
            };
            let Some(record) = self.records.get(at as usize).copied() else {
                continue;
            };
            let new_id = work.new_ids.get(&record.id).copied().unwrap_or(record.id);
            let is_top = work.marks.get(&at) == Some(&TOP);
            let under = if is_top {
                parent_at
            } else {
                work.placed
                    .get(&record.parent)
                    .copied()
                    .unwrap_or(parent_at)
            };
            // The texts never change in place: the copy shares the name, and an object under a
            // source its order key; the copy of a source takes the key made for its place.
            let name = record.has(flag::NAMED).then_some(record.name);
            let (order, after) = if is_top {
                top_rank += 1;
                let (start, end) = work.spread.get(top_rank).copied().unwrap_or_default();
                let key = work
                    .spread_text
                    .get(start as usize..end as usize)
                    .unwrap_or_default();
                (self.store_text(key)?, after_top)
            } else {
                // After the copies of its elder siblings: last, as `restore_objects` puts them.
                // The subtree lists siblings in their order, and their copies keep their keys
                // with identities drawn in increasing order: each one sorts after the last.
                (record.order, self.last_child_of(under))
            };
            let copy = self.place_record(new_id, under, (name, order), after);
            let copy_at = copy.raw().index();
            if is_top {
                after_top = copy_at;
            }
            work.placed.insert(at, copy_at);
            for index in record.links.0..record.links.1 {
                let Some(&link) = self.links.get(index as usize) else {
                    continue;
                };
                self.copy_component(copy_at, link, types, work)?;
            }
            // Texts shared, each marked apart: those of its kept pieces, its name, an order key
            // kept (the copy of a source has a key of its own).
            let aux_shared = self.copy_aux(&record, copy_at, new_id, &mut work.syntax);
            let mut marks = 0;
            if aux_shared {
                marks |= flag::SHARED_TEXTS;
            }
            if record.has(flag::NAMED) {
                marks |= flag::SHARED_NAME;
            }
            if !is_top {
                marks |= flag::SHARED_ORDER;
            }
            if marks != 0 {
                for shared in [at, copy_at] {
                    if let Some(record) = self.records.get_mut(shared as usize) {
                        record.flags |= marks;
                    }
                }
                self.hold_shared(copy_at, marks);
            }
            if is_top {
                out.push(copy);
            }
        }
        Ok(())
    }

    /// The bytes of the texts a copy of `record` shares with it: its name, its order key, the
    /// texts of its kept blocks, unknown fields and comments.
    fn texts_to_copy(&self, record: &ObjectRecord) -> usize {
        let named = if record.has(flag::NAMED) {
            record.name.len as usize
        } else {
            0
        };
        let aux = self.aux_of(record).map_or(0, |aux| {
            texts_of(slice(&self.kept, aux.kept))
                + texts_of(slice(&self.unknown, aux.unknown))
                + texts_of(slice(&self.comments, aux.comments))
        });
        named + record.order.len as usize + aux
    }

    /// Notes one more holder of each text the copy at `copy_at` shares, by its `marks`: its
    /// name, its order key, the texts of its kept blocks, unknown fields and comments.
    fn hold_shared(&mut self, copy_at: u32, marks: u32) {
        let Some(record) = self.records.get(copy_at as usize).copied() else {
            return;
        };
        if marks & flag::SHARED_NAME != 0 {
            self.waste.hold(record.name);
        }
        if marks & flag::SHARED_ORDER != 0 {
            self.waste.hold(record.order);
        }
        if marks & flag::SHARED_TEXTS == 0 {
            return;
        }
        let Some(aux) = self.aux.get(record.aux as usize).copied() else {
            return;
        };
        each_text(slice(&self.kept, aux.kept), |range| self.waste.hold(range));
        each_text(slice(&self.unknown, aux.unknown), |range| {
            self.waste.hold(range);
        });
        each_text(slice(&self.comments, aux.comments), |range| {
            self.waste.hold(range);
        });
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
        let column = self
            .columns
            .get(usize::from(link.key.raw()))
            .and_then(Option::as_ref)
            .ok_or(DocumentError::Ecs(EcsError::NoComponent))?;
        let holding = column.holds_references;
        let Work {
            new_ids, columns, ..
        } = work;
        let new_ids = &*new_ids;
        let holder = scratch_column(columns, types, link.key)?;
        column.values.copy_rows_to(&[link.row], &mut **holder)?;
        let references = &mut self.references;
        if let Some(value) = holder.row_mut(0) {
            renumber_held(value, holding, &mut |handle: RawHandle| match references
                .id_of_handle(handle)
                .and_then(|id| new_ids.get(&id))
            {
                Some(&new) => references.handle_of_id(new),
                None => handle,
            });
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
        // With the buffers of the copy, set apart: nothing made for the call and thrown away.
        refer_in(
            (&self.columns, &self.references, &mut self.referrers),
            (work, &mut ReferenceJudgments::new()),
            (to, link.key, row),
        );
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
                owner: to,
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

/// Fixed (structure): the bounds a list of keys spread between them holds besides its keys,
/// the one below and the one above.
const SPREAD_BOUNDS: usize = 2;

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
    keys.resize(count + SPREAD_BOUNDS, (0, 0));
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
        // No key lies strictly between two neighbours.
        if high - low <= 1 {
            continue;
        }
        let middle = low.midpoint(high);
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

/// Which unknown fields of a component a change takes away.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Within {
    /// Those inside its value: a new value of the type keeps the fields of the block itself.
    Value,
    /// Every one of its block: the component goes.
    Block,
}

/// Moves out of `range` of `entries` those `take` picks, in their order, to the end of `out`,
/// their texts copied from `texts` to the end of `out_texts`; the others close up at the start
/// of the range, in their order. One pass: the new end of the range, and the length of the
/// texts taken.
fn take_entries<T: WithTexts>(
    (entries, (start, end)): (&mut [T], (u32, u32)),
    texts: &str,
    take: impl Fn(&T) -> bool,
    (out, out_texts): (&mut Vec<T>, &mut String),
    mut taken: impl FnMut(TextRange),
) -> u32 {
    let mut left = start;
    for index in start..end {
        let Some(entry) = entries.get(index as usize).copied() else {
            continue;
        };
        if take(&entry) {
            out.push(entry.with_texts(|range| {
                taken(range);
                moved(texts, range, out_texts)
            }));
        } else {
            if let Some(place) = entries.get_mut(left as usize) {
                *place = entry;
            }
            left += 1;
        }
    }
    left
}

/// Appends a copy of the entries `range` of `list` to it; the range of the copy.
fn copy_within<T: Clone>(list: &mut Vec<T>, (start, end): (u32, u32)) -> (u32, u32) {
    let from = to_u32(list.len());
    if start < end && end as usize <= list.len() {
        list.extend_from_within(start as usize..end as usize);
    }
    (from, to_u32(list.len()))
}

/// Pushes in `named` the identities the references of `value` name, once each time they are
/// met. Fresh verdicts: this walk refuses exactly what the walks of a document would refuse.
fn named_of(
    references: &References,
    walk_path: &mut String,
    value: &dyn Reflect,
    named: &mut Vec<StableId>,
) -> Result<(), DocumentError> {
    each_handle_at(
        value,
        (&mut ReferenceJudgments::new(), walk_path),
        &mut |handle, _| {
            if let Some(target) = references.id_of_handle(handle) {
                named.push(target);
            }
        },
    )?;
    Ok(())
}

/// Writes `value` into `place`: copied field by field when of its type, else made from it
/// (a value of the carrier of its kind).
fn write_field(place: &mut dyn Reflect, value: &dyn Reflect) -> Result<(), ReflectError> {
    if place.type_desc().same_type(value.type_desc()) {
        t3dd_reflect::copy_value(place, value)
    } else {
        place.set_from(value)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use t3dd_base::SessionSeed;
    use t3dd_base::test_support::Outcome;
    use t3dd_ecs::test_support::types_of;
    use t3dd_ecs::{Component, ComponentDecl, ComponentSet, Role, TypeRegistry};

    use super::*;
    use crate::document::DocumentRead;
    use crate::document::read::DocumentLimits;
    use crate::document::read::tests::Thing;
    use crate::format::SourceSpot;
    use crate::format::{ReadReport, RecordReader};
    use crate::migrate::MigrationRegistry;

    /// A value that names another object.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.pointer")]
    struct Pointer {
        target: Option<RawHandle>,
    }

    impl Component for Pointer {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Pointer>().with_role(Role::Authored);
    }

    static THINGS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Thing::DECL, Pointer::DECL],
    };

    /// The types of the tests: a number, a pointer.
    pub(crate) fn things() -> Result<FrozenTypes, EcsError> {
        types_of(&[&THINGS])
    }

    /// A document of `count` roots, each after the one before, keyed alike.
    fn rooted(count: u32, seed: u64) -> Outcome<(Document, IdSource, Vec<ObjectSlot>)> {
        named_roots(count, seed, None)
    }

    /// The same, each root named `name` when one is given.
    fn named_roots(
        count: u32,
        seed: u64,
        name: Option<&str>,
    ) -> Outcome<(Document, IdSource, Vec<ObjectSlot>)> {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(seed), 1)?;
        let mut roots = Vec::new();
        let mut last = None;
        for _ in 0..count {
            let root = document.insert_object(ids.next(), None, last, name, "")?;
            roots.push(root);
            last = Some(root);
        }
        Ok((document, ids, roots))
    }

    /// A small document of one object, its value invalid and kept, of 4 KiB; its copy.
    fn copied() -> Outcome<(Document, FrozenTypes, ObjectSlot)> {
        let large = "x".repeat(4096);
        let text = format!(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[object.\"test.thing@1\"]\nlevel = \"{large}\"\n"
        );
        let types = things()?;
        let migrations = MigrationRegistry::new();
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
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
        document.copy_subtrees(&[source], None, Some(source), &types, &mut ids, &mut copies)?;
        let copy = *copies.first().ok_or("the copy")?;
        Ok((document, types, copy))
    }

    #[test]
    fn a_copy_removed_leaves_the_texts_it_shared_alive() -> Outcome {
        let (mut document, types, copy) = copied()?;
        document.remove_subtree(copy, &types, &mut crate::document::Removed::default())?;
        // No compaction: the dead entry of the copy is still counted.
        assert_eq!(document.waste.kept, 1);
        Ok(())
    }

    #[test]
    fn a_copy_given_a_new_value_leaves_the_texts_it_shared_alive() -> Outcome {
        let (mut document, types, copy) = copied()?;
        let mut replaced = Replaced::default();
        document.set_component(copy, &types, &Thing { level: 1 }, &mut replaced)?;
        assert_eq!(replaced.blocks().count(), 1, "the kept block taken away");
        assert_eq!(document.waste.kept, 1, "no compaction");
        Ok(())
    }

    #[test]
    fn a_source_and_its_copy_removed_let_their_shared_name_die() -> Outcome {
        let types = things()?;
        let (mut document, mut ids, roots) = named_roots(1, 57, Some("Kept"))?;
        let kept = roots.first().copied();
        let long = "n".repeat(1024);
        let mut copies = Vec::new();
        for _ in 0..64 {
            let source = document.insert_object(ids.next(), None, kept, Some(&long), "")?;
            copies.clear();
            document.copy_subtrees(&[source], None, Some(source), &types, &mut ids, &mut copies)?;
            let copy = *copies.first().ok_or("a copy")?;
            let mut removed = crate::document::Removed::default();
            document.remove_subtree(copy, &types, &mut removed)?;
            document.remove_subtree(source, &types, &mut removed)?;
            // Their name, shared, dies with the last of them: never one name per cycle.
            assert!(
                document.texts.len() < 4 * long.len(),
                "{}",
                document.texts.len()
            );
        }
        Ok(())
    }

    /// One type each: the first key names another type in each.
    static THING_ALONE: ComponentSet = ComponentSet {
        module: "test",
        components: &[Thing::DECL],
    };
    static POINTER_ALONE: ComponentSet = ComponentSet {
        module: "test",
        components: &[Pointer::DECL],
    };

    #[test]
    fn a_removal_kept_from_types_of_before_takes_the_types_of_now() -> Outcome {
        let mut removed = crate::document::Removed::default();
        for (types, pointer) in [
            (types_of(&[&THING_ALONE])?, false),
            (types_of(&[&POINTER_ALONE])?, true),
        ] {
            let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
            let slot = document.insert_object(StableId::from_parts(1, 2), None, None, None, "")?;
            let mut replaced = Replaced::default();
            if pointer {
                document.set_component(slot, &types, &Pointer { target: None }, &mut replaced)?;
            } else {
                document.set_component(slot, &types, &Thing { level: 1 }, &mut replaced)?;
            }
            document.remove_subtree(slot, &types, &mut removed)?;
            let names: Vec<&str> = removed
                .values()
                .map(|value| value.type_desc().stable_name)
                .collect();
            let expected = if pointer {
                "test.pointer"
            } else {
                "test.thing"
            };
            assert_eq!(names, [expected]);
        }
        Ok(())
    }

    #[test]
    fn a_compaction_moves_a_shared_text_once() -> Outcome {
        let (mut document, types, copy) = copied()?;
        let apart = document.texts_apart();
        // A long name taken then let go: the dead room that has the texts built again.
        document.set_compact_dead_factor(4)?;
        for name in ["a name let go", "n"] {
            document.set_name(copy, Some(name))?;
        }
        let dead = document.waste.texts;
        let (held, live) = (document.waste.holders.len(), document.texts.len() - dead);
        assert!(dead > 0 && held > 0, "{dead} {held}");
        let mut before = String::new();
        crate::document::DocumentWriter::new().write_text(&document, &mut before)?;
        // Twice: the second one finds the texts where the first put them.
        for name in ["o", "n"] {
            document.compact();
            assert_eq!(document.texts.len(), live, "no text written twice");
            assert_eq!(document.waste.holders.len(), held);
            assert_eq!(
                document.texts.len() + document.waste.repeated,
                document.texts_apart()
            );
            assert!(document.texts_apart() > live && apart > live);
            let mut after = String::new();
            crate::document::DocumentWriter::new().write_text(&document, &mut after)?;
            assert_eq!(after, before);
            document.set_name(copy, Some(name))?;
            document.set_name(copy, Some("n"))?;
        }
        // The shared texts still die with their last holder.
        let source = document
            .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1))
            .ok_or("the object")?;
        let mut removed = crate::document::Removed::default();
        document.remove_subtree(source, &types, &mut removed)?;
        assert_eq!(document.waste.repeated, 0, "the copy holds them alone");
        document.remove_subtree(copy, &types, &mut removed)?;
        document.compact();
        assert_eq!(document.texts, "");
        Ok(())
    }

    #[test]
    fn the_texts_hold_once_told_apart_or_the_change_is_refused() -> Outcome {
        let (mut document, types, copy) = copied()?;
        let (shared, apart) = (document.texts.len(), document.texts_apart());
        assert_eq!(
            shared - document.waste.texts + document.waste.repeated,
            apart,
            "counted as the copy shares"
        );
        assert!(
            matches!(
                document.texts_fit_in(1, shared + 1),
                Err(DocumentError::TextsFull)
            ),
            "a save gives each object its own texts"
        );
        assert_eq!(document.texts.len(), shared, "nothing changed");
        assert!(document.texts_fit_in(1, apart + 1).is_ok());
        document.remove_subtree(copy, &types, &mut crate::document::Removed::default())?;
        assert_eq!(document.waste.repeated, 0, "no text shared any more");
        Ok(())
    }

    #[test]
    fn the_dead_room_of_the_texts_goes_before_a_refusal() -> Outcome {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let slot = document.insert_object(
            StableId::from_parts(1, 2),
            None,
            None,
            Some("the first name"),
            "",
        )?;
        // Kept up to four times the content: the former name stays as dead room.
        document.set_compact_dead_factor(4)?;
        document.set_name(slot, Some("other"))?;
        assert!(document.waste.texts > 0, "dead room kept");
        assert!(document.texts_fit_in(3, "other".len() + 3).is_ok());
        assert_eq!(document.texts, "other");
        assert_eq!(document.name(slot), Some("other"));
        Ok(())
    }

    #[test]
    fn a_text_that_would_end_past_4_gib_is_refused() {
        use crate::document::store::range_after;
        let last = u32::MAX as usize;
        let held = range_after(last - 1, 1);
        assert_eq!(
            held.map(|range| (range.start, range.len)),
            Some((u32::MAX - 1, 1))
        );
        assert!(range_after(last, 1).is_none(), "one byte past");
        assert!(range_after(1, last).is_none(), "a long text past");
        assert!(range_after(usize::MAX, 1).is_none(), "no overflow");
        assert_eq!(
            t3dd_base::HasErrorCode::code(&DocumentError::TextsFull),
            crate::format::codes::FILE_TOO_LARGE
        );
    }

    #[test]
    fn what_a_change_took_given_back_twice_is_held_once() -> Outcome {
        let (mut document, types, copy) = copied()?;
        let mut replaced = Replaced::default();
        document.set_component(copy, &types, &Thing { level: 1 }, &mut replaced)?;
        assert_eq!(replaced.blocks().count(), 1, "the kept block taken away");
        document.restore_component(copy, &replaced)?;
        document.restore_component(copy, &replaced)?;
        let at = document.at(copy).ok_or("the copy")?;
        let aux = document
            .records
            .get(at as usize)
            .and_then(|record| document.aux_of(record))
            .copied()
            .ok_or("its room")?;
        assert_eq!(aux.kept.1 - aux.kept.0, 1, "the block once");
        Ok(())
    }

    /// How many kept blocks `slot` holds.
    fn kept_of(document: &Document, slot: ObjectSlot) -> Outcome<u32> {
        let at = document.at(slot).ok_or("the object")?;
        let aux = document
            .records
            .get(at as usize)
            .and_then(|record| document.aux_of(record))
            .ok_or("its room")?;
        Ok(aux.kept.1 - aux.kept.0)
    }

    #[test]
    fn an_entry_found_alike_never_loses_the_others_given_back() -> Outcome {
        let (mut document, types, copy) = copied()?;
        let mut replaced = Replaced::default();
        document.set_component(copy, &types, &Thing { level: 1 }, &mut replaced)?;
        // Another block taken away with it, its text its own.
        let mut other = *replaced.kept.first().ok_or("the block taken")?;
        other.text = TextRange {
            start: to_u32(replaced.texts.len()),
            len: 5,
        };
        replaced.texts.push_str("other");
        document.restore_component(copy, &replaced)?;
        replaced.kept.push(other);
        document.restore_component(copy, &replaced)?;
        let mut written = String::new();
        crate::document::DocumentWriter::new().write_text(&document, &mut written)?;
        assert!(written.contains("other"), "the other block is there");
        assert_eq!(
            kept_of(&document, copy)?,
            2,
            "the one held is not there twice"
        );
        // Two alike given back, one held: the second is added.
        replaced.kept.push(other);
        document.restore_component(copy, &replaced)?;
        assert_eq!(kept_of(&document, copy)?, 3);
        Ok(())
    }

    #[test]
    fn what_an_object_holds_already_needs_no_room_to_be_given_back() -> Outcome {
        let (mut document, types, copy) = copied()?;
        let mut replaced = Replaced::default();
        document.set_component(copy, &types, &Thing { level: 1 }, &mut replaced)?;
        assert!(
            document
                .replaced_fits_in((copy, &replaced), document.texts_apart())
                .is_err(),
            "no room for the block taken away"
        );
        document.restore_component(copy, &replaced)?;
        let held = document.texts_apart();
        assert!(
            document.replaced_fits_in((copy, &replaced), held).is_ok(),
            "held already: nothing is added"
        );
        assert_eq!(kept_of(&document, copy)?, 1);
        Ok(())
    }

    #[test]
    fn a_thousand_renames_keep_the_texts_bounded() -> Result<(), DocumentError> {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let slot =
            document.insert_object(StableId::from_parts(1, 2), None, None, Some("Start"), "a0")?;
        renamed_a_thousand_times(&mut document, slot)
    }

    #[test]
    fn at_one_any_dead_room_compacts() -> Outcome {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let slot =
            document.insert_object(StableId::from_parts(1, 2), None, None, Some("Start"), "a0")?;
        // At the default, a first rename leaves its former name dead: less than the live room.
        document.set_name(slot, Some("Name 0"))?;
        assert!(document.waste.texts > 0);
        // At 1, the total room may not pass the live room: any dead room is compacted.
        document.set_compact_dead_factor(1)?;
        document.set_name(slot, Some("Name 1"))?;
        assert_eq!(document.waste.texts, 0);
        assert_eq!(document.name(slot), Some("Name 1"));
        Ok(())
    }

    #[test]
    fn at_four_a_document_keeps_up_to_four_times_its_content() -> Outcome {
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let slot =
            document.insert_object(StableId::from_parts(1, 2), None, None, Some("Start"), "a0")?;
        document.set_compact_dead_factor(4)?;
        let mut name = String::new();
        let mut kept_past_twice = false;
        for rank in 0..1000_u32 {
            name.clear();
            name.push_str("Name ");
            name.push_str(&rank.to_string());
            document.set_name(slot, Some(&name))?;
            let total = document.texts.len();
            let live = total - document.waste.texts;
            // Never more than four times the content after a change; past twice, kept.
            assert!(total <= 4 * live, "{total} for {live} live");
            kept_past_twice |= total > 2 * live;
        }
        assert!(kept_past_twice, "the dead room is kept up to the factor");
        Ok(())
    }

    #[test]
    fn a_thousand_renames_of_a_copy_keep_the_texts_bounded() -> Outcome {
        let types = things()?;
        let (mut document, mut ids, roots) = named_roots(1, 56, Some("Start"))?;
        let source = *roots.first().ok_or("a root")?;
        let mut copies = Vec::new();
        document.copy_subtrees(&[source], None, Some(source), &types, &mut ids, &mut copies)?;
        let copy = *copies.first().ok_or("a copy")?;
        // Its first name is shared with its source; the names it takes next are its own.
        renamed_a_thousand_times(&mut document, copy)?;
        assert_eq!(document.name(source), Some("Start"));
        Ok(())
    }

    /// Names `slot` a thousand times; its texts stay bounded, never one name per edit.
    fn renamed_a_thousand_times(
        document: &mut Document,
        slot: ObjectSlot,
    ) -> Result<(), DocumentError> {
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
    fn a_removed_object_counts_the_texts_of_its_kept_blocks_dead() -> Outcome {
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
            limits: DocumentLimits::default(),
        };
        let mut document = Document::new();
        let mut report = ReadReport::new();
        document.read(&text, &context, &mut RecordReader::new(), &mut report)?;
        assert_eq!(document.kept.len(), 4);
        let first = document
            .find(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1))
            .ok_or("the first object")?;
        document.remove_subtree(first, &types, &mut crate::document::Removed::default())?;
        // Its block is the most of the texts: dead, they are compacted away.
        assert!(
            document.texts.len() < large.len(),
            "{}",
            document.texts.len()
        );
        Ok(())
    }

    #[test]
    fn a_small_copy_after_a_large_one_empties_small_maps() -> Outcome {
        let types = things()?;
        let (mut document, mut ids, roots) = rooted(4_096, 43)?;
        let last = roots.last().copied();
        let mut copies = Vec::new();
        document.copy_subtrees(&roots, None, last, &types, &mut ids, &mut copies)?;
        let large = document.work.placed.capacity();
        let one = *roots.first().ok_or("a root")?;
        for _ in 0..2 {
            let end = document.children(None).last();
            copies.clear();
            document.copy_subtrees(&[one], None, end, &types, &mut ids, &mut copies)?;
        }
        assert!(document.work.placed.capacity() * 64 < large, "{large}");
        assert!(document.work.new_ids.capacity() * 64 < large);
        Ok(())
    }

    #[test]
    fn a_copy_marks_only_its_own_records() -> Outcome {
        let types = things()?;
        let (mut document, mut ids, roots) = rooted(10_000, 42)?;
        let source = *roots.last().ok_or("an object")?;
        let mut copies = Vec::new();
        document.copy_subtrees(&[source], None, Some(source), &types, &mut ids, &mut copies)?;
        assert_eq!(copies.len(), 1);
        assert_eq!(document.work.marks.len(), 1, "the other objects untouched");
        Ok(())
    }

    #[test]
    fn one_wasteful_buffer_is_compacted_alone() -> Outcome {
        let types = things()?;
        let key = types.type_by_name("test.thing")?;
        let (mut document, _, roots) = named_roots(1, 49, Some("Named"))?;
        let slot = *roots.first().ok_or("a root")?;
        // Values set and taken away: the components die, the texts do not.
        for level in 0..100_u32 {
            document.set_component(slot, &types, &Thing { level }, &mut Replaced::default())?;
            document.remove_component(slot, key, &mut Replaced::default())?;
        }
        assert!(document.links.len() < 8, "{}", document.links.len());
        // A compaction of the texts would have left their old buffer as its spare.
        assert_eq!(
            document.work.spare_texts.capacity(),
            0,
            "the texts never built again"
        );
        Ok(())
    }

    #[test]
    fn compacting_a_rare_buffer_walks_its_entries_only() -> Outcome {
        let types = things()?;
        // Named: their texts outweigh the block, which a compaction of the texts would walk.
        let (mut document, _, roots) = named_roots(50_000, 45, Some("Crate"))?;
        let slot = *roots.get(25_000).ok_or("a root")?;
        // One object with a block kept for an invalid value of its type.
        let mut block = Replaced::default();
        block
            .texts
            .push_str("test.thing[object.\"test.thing@1\"]\nlevel = \"none\"\n");
        block.kept.push(KeptEntry {
            reason: KeptReason::ValueInvalid,
            type_name: TextRange { start: 0, len: 10 },
            version: 1,
            text: TextRange {
                start: 10,
                len: to_u32(block.texts.len()) - 10,
            },
            spot: SourceSpot::default(),
        });
        document.restore_component(slot, &block)?;
        document.steps.set(0);
        // The value corrected: the block dies, the buffer of the kept blocks is compacted.
        let mut replaced = Replaced::default();
        document.set_component(slot, &types, &Thing { level: 1 }, &mut replaced)?;
        assert_eq!(replaced.blocks().count(), 1);
        assert_eq!(document.kept.len(), 0, "compacted");
        assert!(document.steps.get() < 8, "{} steps", document.steps.get());
        Ok(())
    }

    #[test]
    fn a_save_compacts_only_the_buffers_with_dead_room() -> Outcome {
        let types = things()?;
        let (mut document, _, roots) = rooted(8, 46)?;
        for (level, &root) in (0..).zip(&roots) {
            document.set_component(root, &types, &Thing { level }, &mut Replaced::default())?;
        }
        let slot = *roots.first().ok_or("a root")?;
        document.set_name(slot, Some("Renamed"))?;
        document.set_name(slot, Some("Renamed again"))?;
        document.compact();
        assert!(
            document.work.spare_texts.capacity() > 0,
            "the texts compacted"
        );
        assert_eq!(
            document.work.spare_links.capacity(),
            0,
            "the links untouched"
        );
        assert_eq!(
            document.work.spare_aux.capacity(),
            0,
            "the auxiliary records untouched"
        );
        Ok(())
    }

    #[test]
    fn the_references_are_compacted_on_their_own_count() -> Outcome {
        let types = things()?;
        let (mut document, _, roots) = rooted(1, 47)?;
        let slot = *roots.first().ok_or("a root")?;
        // The value names one object after another: each one left is named by nothing.
        for rank in 0..100_u64 {
            let target = document.reference_to(StableId::from_parts(9, rank + 1));
            document.set_component(
                slot,
                &types,
                &Pointer {
                    target: Some(target),
                },
                &mut Replaced::default(),
            )?;
        }
        assert!(
            document.references.ids.len() < 8,
            "{} identities kept",
            document.references.ids.len()
        );
        Ok(())
    }

    #[test]
    fn a_removal_walks_only_the_values_naming_it() -> Outcome {
        let types = things()?;
        let (mut document, _, roots) = rooted(1_000, 48)?;
        let named = *roots.first().ok_or("a root")?;
        let named_id = document.id(named).ok_or("an identity")?;
        let elsewhere = StableId::from_parts(9, 9);
        // A thousand values that name an object outside the document, one that names `named`.
        for (rank, &root) in roots.iter().enumerate().skip(1) {
            let target = if rank == 500 { named_id } else { elsewhere };
            let handle = document.reference_to(target);
            document.set_component(
                root,
                &types,
                &Pointer {
                    target: Some(handle),
                },
                &mut Replaced::default(),
            )?;
        }
        document.steps.set(0);
        let mut removed = crate::document::Removed::default();
        document.remove_subtree(named, &types, &mut removed)?;
        assert_eq!(removed.dangling().count(), 1);
        assert_eq!(document.steps.get(), 1, "the one value naming it walked");
        Ok(())
    }

    #[test]
    fn forgetting_the_values_naming_one_object_takes_steps_in_their_count() -> Outcome {
        let types = things()?;
        let (mut document, mut ids, roots) = rooted(2, 50)?;
        let target = *roots.first().ok_or("a root")?;
        let folder = *roots.get(1).ok_or("a root")?;
        let target_id = document.id(target).ok_or("an identity")?;
        // Twenty thousand values in one folder, all naming the same object.
        let mut last = None;
        for _ in 0..20_000_u32 {
            let child = document.insert_object(ids.next(), Some(folder), last, None, "")?;
            let handle = document.reference_to(target_id);
            document.set_component(
                child,
                &types,
                &Pointer {
                    target: Some(handle),
                },
                &mut Replaced::default(),
            )?;
            last = Some(child);
        }
        document.steps.set(0);
        let mut removed = crate::document::Removed::default();
        document.remove_subtree(folder, &types, &mut removed)?;
        assert_eq!(removed.len(), 20_001);
        // Each value forgotten in its own links, then one compaction of each buffer: a few
        // steps per value, never one per pair of values.
        assert!(
            document.steps.get() < 100_000,
            "{} steps",
            document.steps.get()
        );
        Ok(())
    }

    #[test]
    fn a_removal_nothing_names_allocates_nothing() -> Outcome {
        let types = things()?;
        let (mut document, mut ids, roots) = rooted(1, 51)?;
        let outside = *roots.first().ok_or("a root")?;
        let outside_id = document.id(outside).ok_or("an identity")?;
        let mut removed = crate::document::Removed::default();
        // A folder of a thousand objects nothing names, made and removed twice: the second
        // time, the slots, the free list and the buffers of the removal are warm. One of them
        // names an object outside the folder: the index is not empty, each object removed is
        // looked for in it.
        let mut result = Ok(());
        let mut counted = 0;
        for round in 0..2 {
            let folder = document.insert_object(ids.next(), None, Some(outside), None, "a1")?;
            let mut last = None;
            for _ in 0..1_000_u32 {
                last = Some(document.insert_object(ids.next(), Some(folder), last, None, "")?);
            }
            let pointing = last.ok_or("an object")?;
            let handle = document.reference_to(outside_id);
            document.set_component(
                pointing,
                &types,
                &Pointer {
                    target: Some(handle),
                },
                &mut Replaced::default(),
            )?;
            if round == 0 {
                document.remove_subtree(folder, &types, &mut removed)?;
                continue;
            }
            counted = t3dd_base::test_support::allocations_of!(|| {
                result = document.remove_subtree(folder, &types, &mut removed);
            });
        }
        result?;
        assert_eq!(removed.len(), 1_001);
        assert_eq!(
            document.referrers.named(),
            0,
            "the reference of the folder forgotten"
        );
        assert_eq!(counted, 0);
        Ok(())
    }

    #[test]
    fn a_renewal_takes_steps_in_the_size_of_its_run() -> Outcome {
        // Ten siblings of one key, then a thousand keyed apart: a renewal after the first
        // renews the ten, never walks the thousand.
        let (mut document, mut ids, roots) = rooted(10, 52)?;
        let mut last = roots.last().copied();
        let mut key = String::new();
        for _ in 0..1_000_u32 {
            document.order_key_for(None, last, &mut key)?;
            last = Some(document.insert_object(ids.next(), None, last, None, &key)?);
        }
        let first = *roots.first().ok_or("a root")?;
        document.steps.set(0);
        assert_eq!(
            document.order_key_for(None, Some(first), &mut key)?,
            OrderPlacement::Renewed
        );
        let steps = document.steps.get();
        assert!((10..=40).contains(&steps), "{steps} steps");
        Ok(())
    }

    #[test]
    fn a_copy_without_room_draws_no_identity() -> Outcome {
        let types = things()?;
        // Two roots of one key: no key fits between them.
        let (mut document, mut ids, roots) = rooted(2, 53)?;
        let first = *roots.first().ok_or("a root")?;
        let mut twin = IdSource::new(SessionSeed(53), 1)?;
        for _ in 0..2 {
            twin.next();
        }
        let mut copies = Vec::new();
        assert_eq!(
            document
                .copy_subtrees(&[first], None, Some(first), &types, &mut ids, &mut copies)
                .map_err(|error| t3dd_base::HasErrorCode::code(&error)),
            Err(crate::document::codes::ORDER_ANCHOR_INVALID)
        );
        assert_eq!(
            ids.next(),
            twin.next(),
            "the source of identities as it was"
        );
        Ok(())
    }

    #[test]
    fn a_move_right_after_itself_keeps_its_place() -> Outcome {
        let (mut document, _, roots) = rooted(3, 54)?;
        let middle = *roots.get(1).ok_or("a root")?;
        document.set_parent(middle, None, Some(middle))?;
        let order: Vec<ObjectSlot> = document.children(None).collect();
        assert_eq!(order, roots);
        Ok(())
    }

    #[test]
    fn a_duplicated_scene_taken_back_compacts_no_text() -> Outcome {
        let types = things()?;
        // A scene made of names: copied whole, then the copies removed (an undo).
        let (mut document, mut ids, roots) = named_roots(1_000, 55, Some("A rather long name"))?;
        let last = roots.last().copied();
        let mut copies = Vec::new();
        document.copy_subtrees(&roots, None, last, &types, &mut ids, &mut copies)?;
        let mut removed = crate::document::Removed::default();
        for &copy in &copies {
            document.remove_subtree(copy, &types, &mut removed)?;
        }
        assert_eq!(
            document.work.spare_texts.capacity(),
            0,
            "the texts never built again"
        );
        Ok(())
    }

    #[test]
    fn a_duplication_taken_back_counts_the_keys_of_its_copies_dead() -> Outcome {
        let types = things()?;
        // Named roots duplicated, then the copies removed (an undo), three times: their names
        // are their sources', their keys were made for them and die with them.
        let (mut document, mut ids, roots) = named_roots(100, 57, Some("A rather long name"))?;
        let last = roots.last().copied();
        let mut copies = Vec::new();
        let mut removed = crate::document::Removed::default();
        let mut keys = 0;
        for _ in 0..3 {
            copies.clear();
            document.copy_subtrees(&roots, None, last, &types, &mut ids, &mut copies)?;
            for &copy in &copies {
                keys += document.order(copy).map_or(0, str::len);
            }
            for &copy in &copies {
                document.remove_subtree(copy, &types, &mut removed)?;
            }
        }
        assert!(keys > 0);
        assert_eq!(
            document.waste.texts, keys,
            "the keys of the copies dead, not their names"
        );
        Ok(())
    }

    /// A root and its child, copied after it: the copy of the root, and whether its value of
    /// type `T`, read back, names the copy of the child.
    fn copy_of_a_root_naming_its_child<T: Reflect + Component>(
        types: &FrozenTypes,
        value: impl FnOnce(RawHandle) -> T,
        target: impl FnOnce(&T) -> Option<RawHandle>,
    ) -> Outcome<(Document, ObjectSlot, bool)> {
        let (mut document, mut ids, roots) = rooted(1, 61)?;
        let root = *roots.first().ok_or("a root")?;
        let child = document.insert_object(ids.next(), Some(root), None, None, "")?;
        let child_id = document.id(child).ok_or("the child")?;
        let handle = document.reference_to(child_id);
        document.set_component(root, types, &value(handle), &mut Replaced::default())?;
        let mut copies = Vec::new();
        document.copy_subtrees(&[root], None, Some(root), types, &mut ids, &mut copies)?;
        let copy = *copies.first().ok_or("the copy")?;
        let copied_child = document.children(Some(copy)).next().ok_or("its child")?;
        let key = types.key_of::<T>().ok_or("the type")?;
        let read = document
            .component(copy, key)
            .and_then(t3dd_reflect::value_as::<T>)
            .ok_or("the value copied")?;
        let names_its_copy = target(read).and_then(|handle| document.referenced(handle))
            == document.id(copied_child);
        Ok((document, copy, names_its_copy))
    }

    /// A column keeps, from the freeze, whether a value of its type can hold a reference: yes
    /// for a type that holds a handle, no for a type of numbers; and a copy of a subtree, which
    /// reads it in the column, points the reference to the copy (`004-monde-entites-et-composants` 23.2).
    #[test]
    fn a_column_knows_from_the_freeze_whether_it_holds_references() -> Outcome {
        let types = things()?;
        let (mut document, copy, names_its_copy) = copy_of_a_root_naming_its_child(
            &types,
            |handle| Pointer {
                target: Some(handle),
            },
            |pointer| pointer.target,
        )?;
        assert!(names_its_copy, "the reference points to the copy");
        document.set_component(copy, &types, &Thing { level: 3 }, &mut Replaced::default())?;
        let pointer = types.key_of::<Pointer>().ok_or("the pointer")?;
        let thing = types.key_of::<Thing>().ok_or("the thing")?;
        assert!(
            document
                .column(pointer)
                .is_some_and(|column| column.holds_references)
        );
        assert!(
            document
                .column(thing)
                .is_some_and(|column| !column.holds_references)
        );
        Ok(())
    }

    /// A value that names an object by the handle of an entity.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.holder")]
    struct Holder {
        held: Option<t3dd_ecs::EntityHandle>,
    }

    impl Component for Holder {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Holder>().with_role(Role::Authored);
    }

    static HOLDERS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Holder::DECL],
    };

    /// A field that holds the handle of an entity is a reference as a `RawHandle` is: its
    /// value enters the index of who refers to whom, and a retargeting finds and changes it
    /// (`004-monde-entites-et-composants` 25.6).
    #[test]
    fn an_entity_handle_field_is_seen_by_the_referrers() -> Outcome {
        let types = types_of(&[&HOLDERS])?;
        let (mut document, _, roots) = rooted(2, 63)?;
        let (holder, target) = (
            *roots.first().ok_or("a root")?,
            *roots.get(1).ok_or("a second root")?,
        );
        let target_id = document.id(target).ok_or("the target")?;
        let handle = document.reference_to(target_id);
        document.set_component(
            holder,
            &types,
            &Holder {
                held: Some(t3dd_ecs::EntityHandle::from_raw(handle)),
            },
            &mut Replaced::default(),
        )?;
        let elsewhere = StableId::from_parts(9, 9);
        assert_eq!(document.retarget_references(target_id, elsewhere)?, 1);
        let key = types.key_of::<Holder>().ok_or("the holder")?;
        let held = document
            .component(holder, key)
            .and_then(t3dd_reflect::value_as::<Holder>)
            .and_then(|value| value.held)
            .ok_or("the handle held")?;
        assert_eq!(document.referenced(held.raw()), Some(elsewhere));
        Ok(())
    }

    /// A value that names an object beside many numbers.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.strand")]
    struct Strand {
        target: Option<RawHandle>,
        samples: Vec<f32>,
    }

    impl Component for Strand {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Strand>().with_role(Role::Authored);
    }

    static STRANDS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Strand::DECL],
    };

    /// The count of numbers beside the reference of a strand.
    const STRAND_SAMPLES: u16 = 1_000;

    /// A copy of a subtree renumbers the handle of a value that holds a thousand numbers
    /// beside it, through the judged walk, and leaves the numbers as they were (`004-monde-entites-et-composants` 23.1
    /// point 3).
    #[test]
    fn a_subtree_copy_renumbers_a_handle_beside_a_list_of_numbers() -> Outcome {
        let types = types_of(&[&STRANDS])?;
        let samples: Vec<f32> = (0..STRAND_SAMPLES).map(f32::from).collect();
        let expected = samples.clone();
        let (document, copy, names_its_copy) = copy_of_a_root_naming_its_child(
            &types,
            |handle| Strand {
                target: Some(handle),
                samples,
            },
            |strand| strand.target,
        )?;
        assert!(names_its_copy, "the handle renumbered");
        let key = types.key_of::<Strand>().ok_or("the strand")?;
        let read = document
            .component(copy, key)
            .and_then(t3dd_reflect::value_as::<Strand>)
            .ok_or("the strand copied")?;
        assert_eq!(read.samples, expected, "the numbers intact");
        Ok(())
    }

    /// A chain of values, each holding the next in a list, the last naming an object: a
    /// reference at the end of a path of chosen length.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.chained")]
    struct Chained {
        next: Vec<Chained>,
        target: Option<RawHandle>,
    }

    impl Component for Chained {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Chained>().with_role(Role::Authored);
    }

    static CHAINED: ComponentSet = ComponentSet {
        module: "test",
        components: &[Holder::DECL, Chained::DECL],
    };

    /// A chain whose reference to `target` sits `depth` values down: each a field and the
    /// rank 0 of a list, two bytes of a path, then the field `target`, one more.
    fn chained(depth: u32, target: RawHandle) -> Chained {
        let mut value = Chained {
            next: Vec::new(),
            target: Some(target),
        };
        for _ in 0..depth {
            value = Chained {
                next: vec![value],
                target: None,
            };
        }
        value
    }

    /// The refusal of a value whose reference lies deeper than a path can name.
    fn too_deep() -> DocumentError {
        DocumentError::Ecs(EcsError::Reflect(t3dd_reflect::ReflectError::PathTooLong))
    }

    /// A value whose reference lies deeper than a path can name is refused whole by
    /// `set_component`, before anything changes (`004-monde-entites-et-composants` 34.13): 16 values
    /// down, 33 bytes, refused, the object without the component; 15 values down, 31 bytes,
    /// taken, and its reference counted in the index.
    #[test]
    fn set_component_refuses_a_value_deeper_than_a_path() -> Outcome {
        let types = types_of(&[&CHAINED])?;
        let (mut document, _, roots) = rooted(2, 65)?;
        let (holder, target) = (
            *roots.first().ok_or("a root")?,
            *roots.get(1).ok_or("a second root")?,
        );
        let target_id = document.id(target).ok_or("the target")?;
        let handle = document.reference_to(target_id);
        let key = types.key_of::<Chained>().ok_or("the chain")?;
        let refused = document.set_component(
            holder,
            &types,
            &chained(16, handle),
            &mut Replaced::default(),
        );
        assert_eq!(refused.err(), Some(too_deep()));
        assert!(document.component(holder, key).is_none());
        assert_eq!(document.referrers.named(), 0);
        document.set_component(
            holder,
            &types,
            &chained(15, handle),
            &mut Replaced::default(),
        )?;
        assert!(document.component(holder, key).is_some());
        assert_eq!(document.referrers.named(), 1);
        Ok(())
    }

    /// A retargeting reads every value it would change before it writes one (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
    /// `004-monde-entites-et-composants` 34.13, the promise of `retarget_references`): a value whose reference
    /// lies deeper than a path can name, put in the document past `set_component` between two
    /// values that name the same target (so that one of them comes first, in whatever order
    /// the index gives them), refuses the whole retargeting, and both still name the target.
    #[test]
    fn a_retargeting_reads_every_value_before_it_writes_one() -> Outcome {
        let types = types_of(&[&CHAINED])?;
        let (mut document, _, roots) = rooted(4, 66)?;
        let (first, deep, last, target) = (
            *roots.first().ok_or("a root")?,
            *roots.get(1).ok_or("a second root")?,
            *roots.get(2).ok_or("a third root")?,
            *roots.get(3).ok_or("a fourth root")?,
        );
        let target_id = document.id(target).ok_or("the target")?;
        let handle = document.reference_to(target_id);
        let holder = Holder {
            held: Some(t3dd_ecs::EntityHandle::from_raw(handle)),
        };
        document.set_component(first, &types, &holder, &mut Replaced::default())?;
        // The deep value, put as no change of the document would.
        let key = types.key_of::<Chained>().ok_or("the chain")?;
        let owner = deep.raw().index();
        let column = document.column_mut(&types, key)?;
        let row = column.values.push_reflected(&chained(16, handle))?;
        column.owners.push(owner);
        document.push_link(owner, Link { key, row });
        document.referrers.add(target_id, owner, key);
        document.set_component(last, &types, &holder, &mut Replaced::default())?;
        let elsewhere = StableId::from_parts(9, 9);
        let refused = document.retarget_references(target_id, elsewhere);
        assert_eq!(refused.err(), Some(too_deep()));
        let holder = types.key_of::<Holder>().ok_or("the holder")?;
        for slot in [first, last] {
            let held = document
                .component(slot, holder)
                .and_then(t3dd_reflect::value_as::<Holder>)
                .and_then(|value| value.held)
                .ok_or("the handle held")?;
            assert_eq!(document.referenced(held.raw()), Some(target_id));
        }
        Ok(())
    }

    /// A mode, set or not, its count bounded.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.mode")]
    enum Mode {
        #[default]
        Off,
        Set {
            #[reflect(range(0..=10))]
            count: u32,
        },
    }

    /// A level that may be absent, bounded, and a mode.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.gauges")]
    struct Gauges {
        #[reflect(range(0.0..=1.0))]
        level: Option<f32>,
        mode: Mode,
        #[reflect(range(0..=10))]
        counts: Vec<u32>,
    }

    impl Component for Gauges {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Gauges>().with_role(Role::Authored);
    }

    /// An item without a starting value: a list of them is not assigned whole.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.bare")]
    struct Bare {
        value: u32,
    }

    /// A count, a list written only through a copy, and a cache the reflection skips.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.counted")]
    struct Counted {
        count: u32,
        items: Vec<Bare>,
        #[reflect(skip)]
        cache: u32,
    }

    impl Component for Counted {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Counted>().with_role(Role::Authored);
    }

    static FIELDS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Gauges::DECL, Counted::DECL, Chained::DECL],
    };

    /// A path of `ranks`.
    fn path_of(ranks: &[u32]) -> Outcome<FieldPath> {
        let mut path = FieldPath::EMPTY;
        for &rank in ranks {
            path.push(rank)?;
        }
        Ok(path)
    }

    /// Writes `value` at `ranks` of the component `key` of `slot`, keeping nothing.
    fn set_at(
        document: &mut Document,
        types: &FrozenTypes,
        (slot, key): (ObjectSlot, ComponentKey),
        ranks: &[u32],
        value: &dyn Reflect,
    ) -> Outcome<bool> {
        Ok(document.set_field(
            slot,
            (types, u64::MAX),
            (key, &path_of(ranks)?),
            value,
            &mut |_| Ok(()),
            &mut Replaced::default(),
        )?)
    }

    /// The bounds of a field are those of the field the path reaches by the steps of a path:
    /// through an optional value (no step), through an enumeration (two steps) and for an item
    /// of a list (the range of the list's field), a value out of them is refused, nothing
    /// written; one within them is written.
    #[test]
    fn a_field_through_an_option_or_an_enum_keeps_its_bounds() -> Outcome {
        let types = types_of(&[&FIELDS])?;
        let key = types.key_of::<Gauges>().ok_or("the gauges")?;
        let (mut document, _, roots) = rooted(1, 67)?;
        let slot = *roots.first().ok_or("a root")?;
        let start = Gauges {
            level: Some(0.5),
            mode: Mode::Set { count: 1 },
            counts: vec![1, 2],
        };
        document.set_component(slot, &types, &start, &mut Replaced::default())?;
        let held = |document: &Document| {
            document
                .component(slot, key)
                .and_then(t3dd_reflect::value_as::<Gauges>)
                .cloned()
        };
        assert!(set_at(&mut document, &types, (slot, key), &[0], &2.0_f32).is_err());
        assert!(set_at(&mut document, &types, (slot, key), &[1, 1, 0], &11_u32).is_err());
        // An item of a list: the range of the field of the list, not its length.
        assert!(set_at(&mut document, &types, (slot, key), &[2, 1], &11_u32).is_err());
        assert_eq!(held(&document), Some(start), "nothing written");
        assert!(set_at(&mut document, &types, (slot, key), &[2, 1], &7_u32)?);
        assert!(set_at(&mut document, &types, (slot, key), &[0], &0.25_f32)?);
        assert!(set_at(
            &mut document,
            &types,
            (slot, key),
            &[1, 1, 0],
            &5_u32
        )?);
        assert_eq!(
            held(&document),
            Some(Gauges {
                level: Some(0.25),
                mode: Mode::Set { count: 5 },
                counts: vec![1, 7],
            })
        );
        Ok(())
    }

    /// A field whose value would put a reference deeper than a path can name, counted from the
    /// component down to the field, is refused, and nothing changes: neither the value nor the
    /// references counted.
    #[test]
    fn a_field_too_deep_for_its_references_is_refused_whole() -> Outcome {
        let types = types_of(&[&FIELDS])?;
        let key = types.key_of::<Chained>().ok_or("the chain")?;
        let (mut document, _, roots) = rooted(2, 68)?;
        let (holder, target) = (
            *roots.first().ok_or("a root")?,
            *roots.get(1).ok_or("a second root")?,
        );
        let target_id = document.id(target).ok_or("the target")?;
        let handle = document.reference_to(target_id);
        document.set_component(
            holder,
            &types,
            &chained(8, handle),
            &mut Replaced::default(),
        )?;
        let before = document
            .component(holder, key)
            .and_then(t3dd_reflect::value_as::<Chained>)
            .cloned();
        // Down eight values, the list `next` there: a chain of eight more under it.
        let mut ranks = Vec::new();
        for _ in 0..8 {
            ranks.extend([0, 0]);
        }
        ranks.push(0);
        let deeper = vec![chained(8, handle)];
        let refused = document.set_field(
            holder,
            (&types, u64::MAX),
            (key, &path_of(&ranks)?),
            &deeper,
            &mut |_| Ok(()),
            &mut Replaced::default(),
        );
        assert_eq!(refused.err(), Some(too_deep()));
        let after = document
            .component(holder, key)
            .and_then(t3dd_reflect::value_as::<Chained>)
            .cloned();
        assert_eq!(after, before, "nothing written");
        assert_eq!(document.referrers.named(), 1);
        Ok(())
    }

    /// A field that is not written in place (a list of items without a starting value) goes
    /// through the copy the document keeps for its type: once warm, a write allocates nothing.
    #[test]
    fn a_field_written_through_a_copy_allocates_nothing_once_warm() -> Outcome {
        let types = types_of(&[&FIELDS])?;
        let key = types.key_of::<Counted>().ok_or("the count")?;
        let (mut document, _, roots) = rooted(1, 69)?;
        let slot = *roots.first().ok_or("a root")?;
        document.set_component(slot, &types, &Counted::default(), &mut Replaced::default())?;
        let path = path_of(&[1])?;
        let items: Vec<Bare> = Vec::new();
        let mut replaced = Replaced::default();
        for _ in 0..4 {
            document.set_field(
                slot,
                (&types, u64::MAX),
                (key, &path),
                &items,
                &mut |_| Ok(()),
                &mut replaced,
            )?;
        }
        assert!(
            document
                .work
                .scratch
                .get(usize::from(key.raw()))
                .and_then(Option::as_ref)
                .is_some_and(|copy| copy.len() == 1),
            "written through the copy"
        );
        let mut written = Ok(false);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            written = document.set_field(
                slot,
                (&types, u64::MAX),
                (key, &path),
                &items,
                &mut |_| Ok(()),
                &mut replaced,
            );
        });
        assert!(written?);
        assert_eq!(counted, 0);
        assert!(set_at(&mut document, &types, (slot, key), &[0], &9_u32)?);
        assert_eq!(
            document
                .component(slot, key)
                .and_then(t3dd_reflect::value_as::<Counted>)
                .map(|counted| counted.count),
            Some(9)
        );
        Ok(())
    }

    /// A text, and a list written only through a copy.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.noted")]
    struct Noted {
        text: String,
        items: Vec<Bare>,
    }

    impl Component for Noted {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Noted>().with_role(Role::Authored);
    }

    static NOTED: ComponentSet = ComponentSet {
        module: "test",
        components: &[Noted::DECL],
    };

    static COUNTED_FIRST: ComponentSet = ComponentSet {
        module: "test",
        components: &[Counted::DECL],
    };

    /// The copy kept for a write through a copy goes when its texts pass the bytes it may keep
    /// (`scene.edit.copy_kept_bytes`); a small one stays.
    #[test]
    fn a_large_copy_does_not_keep_its_room() -> Outcome {
        let types = types_of(&[&NOTED])?;
        let key = types.key_of::<Noted>().ok_or("the note")?;
        let (mut document, _, roots) = rooted(1, 70)?;
        let slot = *roots.first().ok_or("a root")?;
        document.set_component(slot, &types, &Noted::default(), &mut Replaced::default())?;
        let path = path_of(&[1])?;
        let kept = |document: &Document| {
            document
                .work
                .scratch
                .get(usize::from(key.raw()))
                .and_then(Option::as_ref)
                .map_or(0, |column| column.len())
        };
        let items: Vec<Bare> = Vec::new();
        let write = |document: &mut Document| -> Outcome<bool> {
            Ok(document.set_field(
                slot,
                (&types, 64),
                (key, &path),
                &items,
                &mut |_| Ok(()),
                &mut Replaced::default(),
            )?)
        };
        assert!(write(&mut document)?);
        assert_eq!(kept(&document), 1, "a small copy stays");
        let large = Noted {
            text: "x".repeat(1_000),
            items: Vec::new(),
        };
        document.set_component(slot, &types, &large, &mut Replaced::default())?;
        assert!(write(&mut document)?);
        assert_eq!(kept(&document), 0, "a large one goes after its write");
        Ok(())
    }

    /// The copies kept for writes go with the types (`Document::clear`): read again with other
    /// types under the same keys, a write through a copy takes a copy of the new type.
    #[test]
    fn a_clear_drops_the_copies_with_the_types() -> Outcome {
        let first = types_of(&[&NOTED])?;
        let (mut document, _, roots) = rooted(1, 71)?;
        let slot = *roots.first().ok_or("a root")?;
        let noted = first.key_of::<Noted>().ok_or("the note")?;
        document.set_component(slot, &first, &Noted::default(), &mut Replaced::default())?;
        document.set_field(
            slot,
            (&first, u64::MAX),
            (noted, &path_of(&[1])?),
            &Vec::<Bare>::new(),
            &mut |_| Ok(()),
            &mut Replaced::default(),
        )?;
        document.clear();
        let second = types_of(&[&COUNTED_FIRST])?;
        let counted = second.key_of::<Counted>().ok_or("the count")?;
        assert_eq!(counted.raw(), noted.raw(), "the same key, another type");
        let slot = document.insert_object(StableId::from_parts(7, 7), None, None, None, "")?;
        document.set_component(slot, &second, &Counted::default(), &mut Replaced::default())?;
        assert!(document.set_field(
            slot,
            (&second, u64::MAX),
            (counted, &path_of(&[1])?),
            &Vec::<Bare>::new(),
            &mut |_| Ok(()),
            &mut Replaced::default(),
        )?);
        Ok(())
    }
}
