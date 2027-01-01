//! The keys of composition of an object (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.9, §3.20, `003-architecture-format-et-migration.md` A14.1):
//! read — the document it is an instance of, the variant it chooses, when it is
//! projected, its overrides — and written. Each writing builds the keys of the object anew
//! and takes the old ones, whole, into a buffer of the caller (`KeysReplaced`, emptied first,
//! its capacity kept: once warm, a writing allocates nothing); `restore_keys` gives them back,
//! and the document writes the same bytes again. Written by the lot scene-L3 (exception to the
//! ownership of scene-L2).

use t3dd_base::{RawHandle, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_ecs::{ComponentKey, EcsError, ReferenceJudgments};

use crate::document::compact::{WithTexts, texts_of};
use crate::document::error::DocumentError;
use crate::document::head_edit::tree_bytes;
use crate::document::store::{
    Document, DocumentKey, NONE, ObjectSlot, flag, id_text, slice, text_in,
};
use crate::document::syntax_copy::{Replacement, copy_table_replacing, shape_of};
use crate::document::walk::{each_handle_at, renumber, unexpected_refusal};
use crate::format::syntax::copy::{copy_entry, copy_object, copy_object_comments, copy_table};
use crate::format::syntax::scalars::write_text;
use crate::format::syntax::tree::{ADD, COMPONENT, FIELD, PARENT, REMOVE, Span32, TARGET, VALUE};
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{LoadMode, ObjectNode, SourceTree, Table, TableKind, ValueShape};

/// The keys of an object `set_instance` rewrites.
const INSTANCE_KEYS: &[&str] = &["instance_of", "variant"];

/// The document an object is an instance of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstanceLink<'d> {
    /// Its identity.
    pub document: DocumentKey,
    /// The path its file was last at: a hint only.
    pub hint: Option<&'d str>,
}

/// An `[[object.override]]` table of an object, or a `[[variant.override]]` of a header.
#[derive(Clone, Copy)]
pub struct OverrideTable<'d> {
    pub(crate) tree: &'d SourceTree,
    pub(crate) table: &'d Table,
}

impl<'d> OverrideTable<'d> {
    /// The decoded text of its key `key` (`target`, `component`, `field`, `parent`), when it is
    /// a text.
    pub fn text(&self, key: &str) -> Option<&'d str> {
        self.tree
            .entry(self.table, key)
            .and_then(|entry| self.tree.text(entry))
    }

    /// The canonical text of the value of its key `key` (`value`, `add`, `remove`).
    pub fn value(&self, key: &str) -> Option<&'d str> {
        self.tree
            .entry(self.table, key)
            .map(|entry| self.tree.value(entry))
    }
}

/// What an override changes, as `set_override` writes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverrideEdit<'a> {
    /// A field: the canonical TOML text of its new value (`value`).
    Value(&'a str),
    /// A component added: the canonical TOML text of its table (`add`).
    Add(&'a str),
    /// A component removed (with a component), or the object (without): `remove = true`.
    Remove,
    /// A new parent (without a component): the chain of the object it names from the
    /// instance, empty for the instance itself (`parent`, `004-identites-compositions-et-documents.md` A21).
    Parent(&'a str),
}

/// Which overrides `remove_override` takes away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverrideAddress<'a> {
    /// Every override of the object.
    All,
    /// Those of this target, and of this component and field when given.
    Matching {
        /// The target, as written.
        target: &'a str,
        /// The component, as written (`<type>@<version>`).
        component: Option<&'a str>,
        /// The field.
        field: Option<&'a str>,
    },
}

/// The keys of composition of an object a writing took away, whole: given back by
/// `Document::restore_keys`. The step of an undo owns it.
#[derive(Debug, Default)]
pub struct KeysReplaced {
    /// The keys and tables of the object, as they were.
    syntax: SourceTree,
    /// Whether the object had keys held by syntax.
    held: bool,
    /// The count of overrides the writing removed.
    removed: u32,
}

impl KeysReplaced {
    /// The bytes it holds beyond its own size: its texts, its entries, its comments, its
    /// tables, its objects and its index, at their capacity (what an undo step keeping it
    /// counts against the bounds of the history).
    pub fn bytes(&self) -> usize {
        tree_bytes(&self.syntax)
    }

    /// Empties it, keeping the capacity of its buffers.
    pub fn clear(&mut self) {
        self.syntax.clear();
        self.held = false;
        self.removed = 0;
    }

    /// The document the object was an instance of.
    pub fn instance_of(&self) -> Option<InstanceLink<'_>> {
        instance_link(&self.syntax, self.node()?)
    }

    /// The variant the object chose.
    pub fn variant(&self) -> Option<&str> {
        self.syntax.object_variant(self.node()?)
    }

    /// The count of overrides the object had.
    pub fn override_count(&self) -> usize {
        override_tables(&self.syntax, self.node()).count()
    }

    /// The count of overrides the writing removed (`remove_override`).
    pub fn removed(&self) -> u32 {
        self.removed
    }

    fn node(&self) -> Option<&ObjectNode> {
        self.held.then(|| self.syntax.objects().first()).flatten()
    }
}

impl Document {
    // ---- reading ----

    /// The keys and tables `slot` holds by syntax, when it holds any.
    pub(crate) fn held_keys(&self, slot: ObjectSlot) -> Option<&ObjectNode> {
        let record = self.record(slot)?;
        let aux = self.aux_of(record)?;
        self.syntax.objects().get(aux.syntax as usize)
    }

    /// The document `slot` is an instance of.
    pub fn instance_of(&self, slot: ObjectSlot) -> Option<InstanceLink<'_>> {
        instance_link(&self.syntax, self.held_keys(slot)?)
    }

    /// The variant `slot` chooses, as an instance.
    pub fn variant(&self, slot: ObjectSlot) -> Option<&str> {
        self.syntax.object_variant(self.held_keys(slot)?)
    }

    /// When `slot` is projected: with its document, or on demand.
    pub fn load(&self, slot: ObjectSlot) -> LoadMode {
        self.held_keys(slot)
            .map_or(LoadMode::Eager, ObjectNode::load)
    }

    /// The overrides of `slot`, in canonical order.
    pub fn overrides(&self, slot: ObjectSlot) -> impl Iterator<Item = OverrideTable<'_>> + '_ {
        override_tables(&self.syntax, self.held_keys(slot)).map(|table| OverrideTable {
            tree: &self.syntax,
            table,
        })
    }

    /// The sibling right after `slot`, in its order.
    pub fn sibling_after(&self, slot: ObjectSlot) -> Option<ObjectSlot> {
        let record = self.record(slot)?;
        self.slot_at(record.next_sibling)
    }

    /// The objects that hold keys by syntax and are instances: found without walking every
    /// object, each once, in no particular order.
    pub fn instances(&self) -> impl Iterator<Item = ObjectSlot> + '_ {
        self.aux.iter().enumerate().filter_map(move |(at, aux)| {
            // An entry a change left behind is no longer its object's.
            let slot = self.slot_at(aux.owner)?;
            let record = self.record(slot)?;
            let instance = self
                .syntax
                .objects()
                .get(aux.syntax as usize)
                .is_some_and(|node| node.instance_of().is_some());
            (record.aux as usize == at && instance).then_some(slot)
        })
    }

    // ---- writing ----

    /// Makes `slot` an instance of `link` choosing `variant`, or, with `None`, no instance and
    /// no variant; its overrides stay. Its keys of before go, whole, into `replaced`.
    pub fn set_instance(
        &mut self,
        slot: ObjectSlot,
        link: Option<InstanceLink<'_>>,
        variant: Option<&str>,
        replaced: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        let (at, held) = self.begin_keys(slot, INSTANCE_KEYS, replaced)?;
        let old = &replaced.syntax;
        let to = &mut self.syntax;
        if let Some(link) = link {
            // The inline table, written in place in the buffer of the tree: no copy.
            let key = to.store("instance_of");
            let start = to_u32(to.text.len());
            to.text.push_str("{ document = \"");
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            to.text.push_str(id_text(link.document.0, &mut text));
            to.text.push('"');
            let mut quoted = None;
            if let Some(hint) = link.hint {
                to.text.push_str(", path = ");
                let from = to_u32(to.text.len());
                write_text(hint, false, &mut to.text);
                quoted = Some(Span32 {
                    start: from,
                    end: to_u32(to.text.len()),
                });
            }
            to.text.push_str(" }");
            let value = Span32 {
                start,
                end: to_u32(to.text.len()),
            };
            // The hint is kept once: inside its quotes when written without an escape.
            let path = match (quoted, link.hint) {
                (Some(quoted), Some(hint)) => to.decoded_of(quoted, hint),
                _ => Span32::EMPTY,
            };
            to.push_stored(key, value, Span32::EMPTY, ValueShape::Table);
            if let Some(object) = to
                .open_object
                .and_then(|open| to.objects.get_mut(open as usize))
            {
                object.instance_of = Some(link.document.0);
                object.instance_path = path;
            }
        }
        if let Some(variant) = variant {
            to.push_text("variant", variant);
        }
        copy_tables(old, held.as_ref(), None, to);
        self.end_keys(at);
        Ok(())
    }

    /// Gives `slot` the override of `target`, `component` and `field` that `change` says, in a
    /// table of its own written after the others. Each override table of `slot` of the same
    /// three (a missing component or field read as empty) that holds an entry of the kind of
    /// `change` is taken away, with every entry it holds; a table without an entry of that kind
    /// stays as it is (a new parent beside a removal of one target, a value beside an
    /// addition). Its keys of before go, whole, into `replaced`. Texts are written as given:
    /// `change` holds canonical TOML.
    pub fn set_override(
        &mut self,
        slot: ObjectSlot,
        target: &str,
        component: Option<&str>,
        field: Option<&str>,
        change: OverrideEdit<'_>,
        replaced: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        let (at, held) = self.begin_keys(slot, &[], replaced)?;
        let to = &mut self.syntax;
        let selector = OverrideAddress::Matching {
            target,
            component: Some(component.unwrap_or_default()),
            field: Some(field.unwrap_or_default()),
        };
        let kind = match change {
            OverrideEdit::Value(_) => VALUE,
            OverrideEdit::Add(_) => ADD,
            OverrideEdit::Remove => REMOVE,
            OverrideEdit::Parent(_) => PARENT,
        };
        let old = &replaced.syntax;
        for table in held.iter().flat_map(|held| old.tables(held).iter().skip(1)) {
            if !(selects(old, table, selector) && old.entry(table, kind).is_some()) {
                copy_table(old, table, to);
            }
        }
        to.begin_table(TableKind::ObjectOverride, "", 0);
        to.push_text(TARGET, target);
        if let Some(component) = component {
            to.push_text(COMPONENT, component);
        }
        if let Some(field) = field {
            to.push_text(FIELD, field);
        }
        match change {
            OverrideEdit::Value(value) => to.push_entry(VALUE, value, shape_of(value)),
            OverrideEdit::Add(table) => to.push_entry(ADD, table, ValueShape::Table),
            OverrideEdit::Remove => to.push_entry(REMOVE, "true", ValueShape::Boolean),
            OverrideEdit::Parent(chain) => to.push_text(PARENT, chain),
        }
        self.end_keys(at);
        Ok(())
    }

    /// Takes away the overrides of `slot` that `selector` names. Its keys of before go, whole,
    /// into `replaced`, which says how many were removed; none removed changes nothing.
    pub fn remove_override(
        &mut self,
        slot: ObjectSlot,
        selector: OverrideAddress<'_>,
        replaced: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        let removed = self.held_keys(slot).map_or(0, |node| {
            self.syntax
                .tables(node)
                .iter()
                .filter(|table| selects(&self.syntax, table, selector))
                .count()
        });
        if removed == 0 {
            // Taken even when nothing goes: giving them back is then harmless.
            self.writable(slot)?;
            let id = self.id(slot).ok_or(DocumentError::Stale)?;
            self.take_keys(slot, id, replaced);
            return Ok(());
        }
        let (at, held) = self.begin_keys(slot, &[], replaced)?;
        copy_tables(
            &replaced.syntax,
            held.as_ref(),
            Some(selector),
            &mut self.syntax,
        );
        self.end_keys(at);
        replaced.removed = t3dd_base::saturated_u32(removed);
        Ok(())
    }

    /// Gives `slot` back the keys a writing took into `replaced`: the document writes the same
    /// bytes as before it. What it holds now is dead room.
    pub fn restore_keys(
        &mut self,
        slot: ObjectSlot,
        replaced: &KeysReplaced,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let id = self.id(slot).ok_or(DocumentError::Stale)?;
        let held = match replaced.node() {
            Some(node) => copy_object(&replaced.syntax, node, id, &[], &mut self.syntax),
            None => NONE,
        };
        self.put_keys(at, held);
        Ok(())
    }

    /// Gives `slot` back the keys `back` holds, its keys of now going, whole, into
    /// `previous`: the undo of a writing of its keys, whose redo gives `previous` back.
    pub(crate) fn swap_keys(
        &mut self,
        slot: ObjectSlot,
        back: &KeysReplaced,
        previous: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        self.writable(slot)?;
        let id = self.id(slot).ok_or(DocumentError::Stale)?;
        self.take_keys(slot, id, previous);
        self.restore_keys(slot, back)
    }

    /// Takes the keys of `slot` into `replaced` and begins, from them, its new keys: all but
    /// `skip`. The record of `slot`, and the keys taken.
    fn begin_keys(
        &mut self,
        slot: ObjectSlot,
        skip: &[&str],
        replaced: &mut KeysReplaced,
    ) -> Result<(u32, Option<ObjectNode>), DocumentError> {
        let at = self.writable(slot)?;
        let id = self.id(slot).ok_or(DocumentError::Stale)?;
        self.take_keys(slot, id, replaced);
        let held = replaced.node().copied();
        begin_from(&replaced.syntax, held.as_ref(), id, skip, &mut self.syntax);
        Ok((at, held))
    }

    /// Copies the keys `slot`, of identity `id`, holds by syntax into `replaced`, emptied
    /// first.
    fn take_keys(&self, slot: ObjectSlot, id: StableId, replaced: &mut KeysReplaced) {
        replaced.clear();
        if let Some(node) = self.held_keys(slot) {
            copy_object(&self.syntax, node, id, &[], &mut replaced.syntax);
            replaced.held = true;
        }
    }

    /// Ends the keys being built for `at` and gives them to it.
    fn end_keys(&mut self, at: u32) {
        self.syntax.end_object();
        let built = u32::try_from(self.syntax.objects().len().saturating_sub(1)).unwrap_or(NONE);
        self.put_keys(at, built);
    }

    /// Gives `at` the keys at `held` (`NONE`: none); the ones it had are dead room.
    fn put_keys(&mut self, at: u32, held: u32) {
        let had = self
            .records
            .get(at as usize)
            .and_then(|record| self.aux_of(record))
            .is_some_and(|aux| aux.syntax != NONE);
        if held == NONE && !had {
            return;
        }
        if let Some(aux) = self.aux_mut(at) {
            aux.syntax = held;
        }
        self.waste.syntax += usize::from(had);
        self.touch(at);
        self.compact_if_wasteful();
    }
}

/// Begins, in `to`, the keys of the object `id` from those `held` in `old`: its comments, its
/// keys but `skip`, and the document it is an instance of unless `skip` takes it.
fn begin_from(
    old: &SourceTree,
    held: Option<&ObjectNode>,
    id: StableId,
    skip: &[&str],
    to: &mut SourceTree,
) {
    to.begin_object(id);
    let Some(held) = held else {
        return;
    };
    let tables = old.tables(held);
    if let Some(keys) = tables.first()
        && keys.kind() == TableKind::ObjectKeys
    {
        copy_object_comments(old, keys, to);
        for entry in old.entries(keys) {
            let key = old.key(entry);
            if key != "id" && !skip.contains(&key) {
                copy_entry(old, entry, to);
            }
        }
    }
    if !skip.contains(&"instance_of")
        && let Some(document) = held.instance_of()
    {
        to.set_instance(document, old.instance_path(held));
    }
}

/// Copies, to the object being built in `to`, the tables after the keys of those `held` in
/// `old`, but the overrides `skip` names.
fn copy_tables(
    old: &SourceTree,
    held: Option<&ObjectNode>,
    skip: Option<OverrideAddress<'_>>,
    to: &mut SourceTree,
) {
    let Some(held) = held else {
        return;
    };
    for table in old.tables(held).iter().skip(1) {
        if !skip.is_some_and(|selector| selects(old, table, selector)) {
            copy_table(old, table, to);
        }
    }
}

/// The document the object `node` of `tree` is an instance of.
fn instance_link<'t>(tree: &'t SourceTree, node: &ObjectNode) -> Option<InstanceLink<'t>> {
    Some(InstanceLink {
        document: DocumentKey(node.instance_of()?),
        hint: tree.instance_path(node),
    })
}

/// The override tables of the object `node` of `tree`, in canonical order.
fn override_tables<'t>(
    tree: &'t SourceTree,
    node: Option<&ObjectNode>,
) -> impl Iterator<Item = &'t Table> + 't {
    node.map_or(&[][..], |node| tree.tables(node))
        .iter()
        .filter(|table| table.kind() == TableKind::ObjectOverride)
}

/// Whether `selector` names the override `table` of `tree`.
fn selects(tree: &SourceTree, table: &Table, selector: OverrideAddress<'_>) -> bool {
    if table.kind() != TableKind::ObjectOverride {
        return false;
    }
    match selector {
        OverrideAddress::All => true,
        OverrideAddress::Matching {
            target,
            component,
            field,
        } => {
            let table = OverrideTable { tree, table };
            table.text(TARGET) == Some(target)
                && component
                    .is_none_or(|component| table.text(COMPONENT).unwrap_or_default() == component)
                && field.is_none_or(|field| table.text(FIELD).unwrap_or_default() == field)
        }
    }
}

/// The keys of an object a copy made from another document leaves out: those of its
/// composition, already applied to the copy, and its key in its file of origin.
const NOT_COPIED_KEYS: &[&str] = &["instance_of", "variant", "source_key"];

impl Document {
    /// The sibling right before `slot`, in its order.
    pub fn sibling_before(&self, slot: ObjectSlot) -> Option<ObjectSlot> {
        let at = self.at(slot)?;
        self.slot_at(self.previous_sibling(at))
    }

    /// Gives overrides of `slot` new values, each in its place, in one writing: `change`
    /// says, by the rank of an override among those of `slot` (canonical order), its new
    /// value (`Value` or `Add`), or `None` to keep it. Their other keys and their comments
    /// stay; two overrides of the same target, component and field stay two
    /// (`004-identites-compositions-et-documents.md` A16.12).
    /// `Remove` and `Parent` are no new value: refused (`Unwritable`), nothing
    /// changed (`004-identites-compositions-et-documents.md` A16.13). Its keys of before go, whole, into `replaced`.
    pub fn rewrite_overrides<'c>(
        &mut self,
        slot: ObjectSlot,
        change: &mut dyn FnMut(usize) -> Option<OverrideEdit<'c>>,
        replaced: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        // The changes asked for, seen first: a removal refuses the whole writing.
        let count = override_tables(&self.syntax, self.held_keys(slot)).count();
        if (0..count).any(|rank| {
            matches!(
                change(rank),
                Some(OverrideEdit::Remove | OverrideEdit::Parent(_))
            )
        }) {
            return Err(DocumentError::Unwritable);
        }
        let (at, held) = self.begin_keys(slot, &[], replaced)?;
        if let Some(held) = held {
            let old = &replaced.syntax;
            let to = &mut self.syntax;
            let mut rank = 0;
            for table in old.tables(&held).iter().skip(1) {
                if table.kind() != TableKind::ObjectOverride {
                    copy_table(old, table, to);
                    continue;
                }
                match change(rank) {
                    Some(OverrideEdit::Value(value)) => {
                        let value = Replacement::Value(value, shape_of(value));
                        copy_table_replacing(old, table, (VALUE, value), to);
                    }
                    Some(OverrideEdit::Add(value)) => {
                        let value = Replacement::Value(value, ValueShape::Table);
                        copy_table_replacing(old, table, (ADD, value), to);
                    }
                    Some(OverrideEdit::Remove | OverrideEdit::Parent(_)) | None => {
                        copy_table(old, table, to);
                    }
                }
                rank += 1;
            }
        }
        self.end_keys(at);
        Ok(())
    }

    /// The targets of the tracks of `slot`, in order (`None` for a track of the object
    /// itself), into `each`.
    pub fn track_targets(&self, slot: ObjectSlot, each: &mut dyn FnMut(Option<&str>)) {
        let Some(node) = self.held_keys(slot) else {
            return;
        };
        let tree = &self.syntax;
        for table in tree.tables(node).iter().skip(1) {
            if table.kind() == TableKind::Track {
                each(tree.entry(table, TARGET).and_then(|entry| tree.text(entry)));
            }
        }
    }

    /// Makes the tracks of `slot` whose target `retarget` gives another identity target that
    /// identity, each in its place, in one writing; their other keys, their curves and their
    /// comments stay (`004-identites-compositions-et-documents.md` A16.13). Nothing is written when no target changes:
    /// `false`. Its keys of before go, whole, into `replaced`.
    pub fn retarget_tracks(
        &mut self,
        slot: ObjectSlot,
        retarget: &mut dyn FnMut(&str) -> Option<StableId>,
        replaced: &mut KeysReplaced,
    ) -> Result<bool, DocumentError> {
        let mut changes = false;
        self.track_targets(slot, &mut |target| {
            changes |= target.and_then(&mut *retarget).is_some();
        });
        if !changes {
            return Ok(false);
        }
        let (at, held) = self.begin_keys(slot, &[], replaced)?;
        if let Some(held) = held {
            let old = &replaced.syntax;
            let to = &mut self.syntax;
            for table in old.tables(&held).iter().skip(1) {
                let target = (table.kind() == TableKind::Track)
                    .then(|| old.entry(table, TARGET).and_then(|entry| old.text(entry)))
                    .flatten();
                match target.and_then(&mut *retarget) {
                    Some(id) => {
                        // The text of the identity, written in place: no allocation.
                        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                        let target = Replacement::Text(id_text(id, &mut text));
                        copy_table_replacing(old, table, (TARGET, target), to);
                    }
                    None => copy_table(old, table, to),
                }
            }
        }
        self.end_keys(at);
        Ok(true)
    }

    /// Whether a value of the document names the object `id`: found by the index of who
    /// refers to whom, never by a walk, and the first found enough.
    pub fn refers_to(&self, id: StableId) -> bool {
        self.referrers.names(id)
    }

    /// Takes away, in one writing, the keys of composition of `slot`: the document it is an
    /// instance of, its variant, every override. Its keys of before go, whole, into
    /// `replaced`.
    pub fn clear_composition(
        &mut self,
        slot: ObjectSlot,
        replaced: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        let (at, held) = self.begin_keys(slot, INSTANCE_KEYS, replaced)?;
        copy_tables(
            &replaced.syntax,
            held.as_ref(),
            Some(OverrideAddress::All),
            &mut self.syntax,
        );
        self.end_keys(at);
        Ok(())
    }

    /// Gives `slot`, an object without keys held by syntax nor comments, what the object
    /// `origin` of `from` holds by syntax — its tracks, its metadata, `load`, its reserved keys
    /// and their comments — and the comments of its components, as a copy of subtrees does;
    /// but not its keys of composition, nor its overrides, nor its key of source.
    pub fn copy_keys_from(
        &mut self,
        slot: ObjectSlot,
        from: &Document,
        origin: ObjectSlot,
    ) -> Result<(), DocumentError> {
        let at = self.writable(slot)?;
        let id = self.id(slot).ok_or(DocumentError::Stale)?;
        let comments = from.aux_range(origin, |aux| aux.comments);
        // The texts of the comments hold, checked before anything is written.
        self.texts_fit(texts_of(slice(&from.comments, comments)))?;
        if let Some(node) = from.held_keys(origin) {
            let tree = &from.syntax;
            let to = &mut self.syntax;
            to.begin_object(id);
            let tables = tree.tables(node);
            if let Some(keys) = tables.first()
                && keys.kind() == TableKind::ObjectKeys
            {
                copy_object_comments(tree, keys, to);
                for entry in tree.entries(keys) {
                    let key = tree.key(entry);
                    if key != "id" && !NOT_COPIED_KEYS.contains(&key) {
                        copy_entry(tree, entry, to);
                    }
                }
            }
            for table in tables.iter().skip(1) {
                if table.kind() != TableKind::ObjectOverride {
                    copy_table(tree, table, to);
                }
            }
            self.end_keys(at);
        }
        for &entry in slice(&from.comments, comments) {
            // Checked above: the texts hold them.
            let entry = entry.with_texts(|range| {
                self.store_text(text_in(&from.texts, range))
                    .unwrap_or_default()
            });
            self.append_comment(at, entry);
        }
        self.touch(at);
        self.compact_if_wasteful();
        Ok(())
    }

    /// Makes every value of the document that names the object `from` name `to` instead,
    /// in place: found by the index of who refers to whom. The count of values changed. All or
    /// nothing: refused before any change when one of them is read only, or when the walk of
    /// the references refuses one (a reference deeper than a path can name, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
    /// `005-changements-de-structure-differes.md` precision 34 point 13; never a value the document took, `walk::each_held_handle`):
    /// every value is read first, with fresh verdicts, which refuses exactly what the walk that
    /// writes refuses; past that, every value takes `to`, a reference written from a reference
    /// (`003-architecture-crates-identites-et-stockage.md` precision 23 point 3). Giving `to` back to `from` undoes it, as long as nothing else
    /// named `to` — which a detachment never meets: its copies have identities newly drawn.
    pub fn retarget_references(
        &mut self,
        from: StableId,
        to: StableId,
    ) -> Result<u32, DocumentError> {
        let mut referring = core::mem::take(&mut self.work.referring);
        referring.clear();
        self.referrers
            .each(from, &mut |owner, key| referring.push((owner, key)));
        let refused = referring.iter().any(|&(owner, _)| {
            self.records
                .get(owner as usize)
                .is_some_and(|record| record.has(flag::DUPLICATE))
        });
        if refused || referring.is_empty() {
            self.work.referring = referring;
            return if refused {
                Err(DocumentError::ReadOnly)
            } else {
                Ok(0)
            };
        }
        if let Err(error) = self.read_references_of(&referring) {
            self.work.referring = referring;
            return Err(error.into());
        }
        let target = self.references.handle_of_id(to);
        let mut changed = 0_u32;
        for &(owner, key) in &referring {
            let Some(row) = self.reference_row(owner, key) else {
                continue;
            };
            // Read above with fresh verdicts, which refuse exactly what this walk refuses:
            // never refused here, so nothing is left half written.
            unexpected_refusal(self.map_reference(key, row, (from, target)));
            self.forget(owner, key);
            self.refer(owner, key, row);
            self.touch(owner);
            changed += 1;
        }
        self.work.referring = referring;
        Ok(changed)
    }

    /// Reads the references of the value of each of `referring`, each with fresh verdicts, as
    /// `map_reference` would walk it: the refusal of the first one the walk refuses, before
    /// anything is written.
    fn read_references_of(&mut self, referring: &[(u32, ComponentKey)]) -> Result<(), EcsError> {
        let mut path = core::mem::take(&mut self.work.walk_path);
        let read = referring.iter().try_for_each(|&(owner, key)| {
            let value = self.reference_row(owner, key).and_then(|row| {
                self.column(key)
                    .filter(|column| column.holds_references)
                    .and_then(|column| column.values.row(row))
            });
            value.map_or(Ok(()), |value| {
                each_handle_at(
                    value,
                    (&mut ReferenceJudgments::new(), &mut path),
                    &mut |_, _| {},
                )
            })
        });
        self.work.walk_path = path;
        read
    }

    /// The row of the value of type `key` of the object at `owner`.
    fn reference_row(&self, owner: u32, key: ComponentKey) -> Option<u32> {
        let record = self.records.get(owner as usize)?;
        self.links_of(record)
            .iter()
            .find(|link| link.key == key)
            .map(|link| link.row)
    }

    /// Makes the value of type `key` at `row` name `to` (a handle) where it names `from`. A
    /// reference is written from a reference; refused only as the walk of the references
    /// refuses a value, which `retarget_references` reads first.
    fn map_reference(
        &mut self,
        key: ComponentKey,
        row: u32,
        (from, to): (StableId, RawHandle),
    ) -> Result<(), EcsError> {
        let Self {
            columns,
            references,
            ..
        } = self;
        let Some(column) = columns
            .get_mut(usize::from(key.raw()))
            .and_then(Option::as_mut)
        else {
            return Ok(());
        };
        let holds = column.holds_references;
        let Some(value) = column.values.row_mut(row) else {
            return Ok(());
        };
        renumber(value, holds, &mut |handle| {
            if references.id_of_handle(handle) == Some(from) {
                to
            } else {
                handle
            }
        })
    }
}
