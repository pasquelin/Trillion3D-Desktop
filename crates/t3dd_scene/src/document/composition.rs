//! The keys of composition of an object (docs/design/scene.md §3.9, §3.20, amendment 14
//! point 1): read — the document it is an instance of, the variant it chooses, when it is
//! projected, its overrides — and written. Each writing builds the keys of the object anew
//! and takes the old ones, whole, into a buffer of the caller (`KeysReplaced`, emptied first,
//! its capacity kept: once warm, a writing allocates nothing); `restore_keys` gives them back,
//! and the document writes the same bytes again. Written by the lot scene-L3 (exception to the
//! ownership of scene-L2, amendment 14).

use t3dd_base::{STABLE_ID_TEXT_BYTES, StableId};

use crate::document::error::DocumentError;
use crate::document::store::{Document, DocumentKey, NONE, ObjectSlot, id_text};
use crate::document::syntax_copy::{
    copy_entry, copy_object, copy_object_comments, copy_table, shape_of,
};
use crate::format::syntax::scalars::write_text;
use crate::format::syntax::tree::Span32;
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
pub enum OverrideChange<'a> {
    /// A field: the canonical TOML text of its new value (`value`).
    Value(&'a str),
    /// A component added: the canonical TOML text of its table (`add`).
    Add(&'a str),
    /// A component removed (with a component), or the object (without): `remove = true`.
    Remove,
}

/// Which overrides `remove_override` takes away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverrideSelector<'a> {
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
            if let Some(hint) = link.hint {
                to.text.push_str(", path = ");
                write_text(hint, false, &mut to.text);
            }
            to.text.push_str(" }");
            let value = Span32 {
                start,
                end: to_u32(to.text.len()),
            };
            to.push_stored(key, value, Span32::EMPTY, ValueShape::Table);
            to.set_instance(link.document.0, link.hint);
        }
        if let Some(variant) = variant {
            to.push_text("variant", variant);
        }
        copy_tables(old, held.as_ref(), None, to);
        self.end_keys(at);
        Ok(())
    }

    /// Gives `slot` the override of `target`, `component` and `field` that `change` says, in
    /// place of the one of the same three it had. Its keys of before go, whole, into
    /// `replaced`. Texts are written as given: `change` holds canonical TOML.
    pub fn set_override(
        &mut self,
        slot: ObjectSlot,
        target: &str,
        component: Option<&str>,
        field: Option<&str>,
        change: OverrideChange<'_>,
        replaced: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        let (at, held) = self.begin_keys(slot, &[], replaced)?;
        let to = &mut self.syntax;
        let selector = OverrideSelector::Matching {
            target,
            component: Some(component.unwrap_or_default()),
            field: Some(field.unwrap_or_default()),
        };
        copy_tables(&replaced.syntax, held.as_ref(), Some(selector), to);
        to.begin_table(TableKind::ObjectOverride, "", 0);
        to.push_text("target", target);
        if let Some(component) = component {
            to.push_text("component", component);
        }
        if let Some(field) = field {
            to.push_text("field", field);
        }
        match change {
            OverrideChange::Value(value) => to.push_entry("value", value, shape_of(value)),
            OverrideChange::Add(table) => to.push_entry("add", table, ValueShape::Table),
            OverrideChange::Remove => to.push_entry("remove", "true", ValueShape::Boolean),
        }
        self.end_keys(at);
        Ok(())
    }

    /// Takes away the overrides of `slot` that `selector` names. Its keys of before go, whole,
    /// into `replaced`, which says how many were removed; none removed changes nothing.
    pub fn remove_override(
        &mut self,
        slot: ObjectSlot,
        selector: OverrideSelector<'_>,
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
        replaced.removed = u32::try_from(removed).unwrap_or(u32::MAX);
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
    skip: Option<OverrideSelector<'_>>,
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
fn selects(tree: &SourceTree, table: &Table, selector: OverrideSelector<'_>) -> bool {
    if table.kind() != TableKind::ObjectOverride {
        return false;
    }
    match selector {
        OverrideSelector::All => true,
        OverrideSelector::Matching {
            target,
            component,
            field,
        } => {
            let table = OverrideTable { tree, table };
            table.text("target") == Some(target)
                && component.is_none_or(|component| {
                    table.text("component").unwrap_or_default() == component
                })
                && field.is_none_or(|field| table.text("field").unwrap_or_default() == field)
        }
    }
}
