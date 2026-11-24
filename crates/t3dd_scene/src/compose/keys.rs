//! What a document holds of its compositions, read by syntax: the keys `instance_of`,
//! `variant` and `load` of an object and its `[[object.override]]` tables, the
//! `[[include]]` and `[[variant]]` tables of the header. The document keeps them as it read
//! them (docs/design/scene.md §3.4, §3.9, §3.10); nothing here changes a document.

use t3dd_base::StableId;

use crate::document::{Document, DocumentKey, ObjectSlot};
use crate::format::syntax::{LoadMode, ObjectNode, SourceTree, Table, TableKind};

/// The keys and tables of an object the document holds by syntax.
#[derive(Clone, Copy)]
pub(crate) struct ObjectKeys<'d> {
    pub(crate) tree: &'d SourceTree,
    pub(crate) node: &'d ObjectNode,
}

impl<'d> ObjectKeys<'d> {
    /// The keys of `slot`; `None` when the record says all (no instance, no override, loaded
    /// with its document).
    pub(crate) fn of(document: &'d Document, slot: ObjectSlot) -> Option<Self> {
        let record = document.record(slot)?;
        let aux = document.aux_of(record)?;
        let node = document.syntax.objects().get(aux.syntax as usize)?;
        Some(Self {
            tree: &document.syntax,
            node,
        })
    }

    /// The document it is an instance of.
    pub(crate) fn instance_of(self) -> Option<DocumentKey> {
        self.node.instance_of().map(DocumentKey)
    }

    /// The path hint of that document.
    pub(crate) fn instance_path(self) -> Option<&'d str> {
        self.tree.instance_path(self.node)
    }

    /// The variant it chooses.
    pub(crate) fn variant(self) -> Option<&'d str> {
        self.tree.object_variant(self.node)
    }

    /// When it is projected.
    pub(crate) fn load(self) -> LoadMode {
        self.node.load()
    }

    /// Its `[[object.override]]` tables, in canonical order.
    pub(crate) fn overrides(self) -> impl Iterator<Item = &'d Table> {
        self.tree
            .tables(self.node)
            .iter()
            .filter(|table| table.kind() == TableKind::ObjectOverride)
    }
}

/// When `slot` is projected: `Deferred` when it or one of its ancestors is.
pub(crate) fn deferred_here_or_above(document: &Document, slot: ObjectSlot) -> bool {
    let mut at = Some(slot);
    while let Some(slot) = at {
        if ObjectKeys::of(document, slot).is_some_and(|keys| keys.load() == LoadMode::Deferred) {
            return true;
        }
        at = document.parent(slot);
    }
    false
}

/// Whether `slot` is the object of its identity the document projects: the first of two
/// objects of one identity is, the other is not (docs/design/scene.md §3.8).
pub(crate) fn is_projected_occurrence(document: &Document, slot: ObjectSlot) -> bool {
    document
        .id(slot)
        .is_some_and(|id| document.find(id) == Some(slot))
}

/// The next sibling of `slot`, in its order.
pub(crate) fn next_sibling(document: &Document, slot: ObjectSlot) -> Option<ObjectSlot> {
    let record = document.record(slot)?;
    document.slot_at(record.next_sibling)
}

/// The documents the header of `tree` includes, in their order, with their path hints.
pub(crate) fn includes(
    tree: &SourceTree,
) -> impl DoubleEndedIterator<Item = (DocumentKey, Option<&str>)> {
    tree.head_tables()
        .iter()
        .filter(|table| table.kind() == TableKind::Include)
        .filter_map(|table| {
            let key = tree
                .entry(table, "document")
                .and_then(|entry| tree.text(entry))
                .and_then(|text| StableId::parse(text).ok())?;
            let hint = tree.entry(table, "path").and_then(|entry| tree.text(entry));
            Some((DocumentKey(key), hint))
        })
}

/// Whether the header of `tree` carries settings of the scene.
pub(crate) fn has_settings(tree: &SourceTree) -> bool {
    tree.head_tables()
        .iter()
        .any(|table| table.kind() == TableKind::Settings)
}

/// The `[[variant.override]]` tables of the variant `name` the header of `tree` declares;
/// `None` when it declares no variant of that name.
pub(crate) fn variant_overrides<'t>(
    tree: &'t SourceTree,
    name: &str,
) -> Option<impl Iterator<Item = &'t Table>> {
    let tables = tree.head_tables();
    let start = tables.iter().position(|table| {
        table.kind() == TableKind::Variant
            && tree.entry(table, "name").and_then(|entry| tree.text(entry)) == Some(name)
    })?;
    Some(
        tables
            .get(start + 1..)
            .unwrap_or_default()
            .iter()
            .take_while(|table| table.kind() == TableKind::VariantOverride),
    )
}
