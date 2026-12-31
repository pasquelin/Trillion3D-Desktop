//! What a document says of its compositions, read through its public readings: when an
//! object is projected, the `[[include]]` and `[[variant]]` tables of the header
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4, §3.9, §3.10, `003-architecture-format-et-migration.md` A14.1). Nothing here changes a
//! document.

use t3dd_base::StableId;

use crate::diff::tree::INCLUDE_DOCUMENT;
use crate::document::{Document, DocumentKey, ObjectSlot, OverrideTable};
use crate::format::syntax::{LoadMode, SourceTree, Table, TableKind};

/// Whether `slot` or one of its ancestors is deferred.
pub(crate) fn deferred_here_or_above(document: &Document, slot: ObjectSlot) -> bool {
    let mut at = Some(slot);
    while let Some(slot) = at {
        if document.load(slot) == LoadMode::Deferred {
            return true;
        }
        at = document.parent(slot);
    }
    false
}

/// Whether `slot` is the object of its identity the document projects: the first of two
/// objects of one identity is, the other is not (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.8).
pub(crate) fn is_projected_occurrence(document: &Document, slot: ObjectSlot) -> bool {
    document
        .id(slot)
        .is_some_and(|id| document.find(id) == Some(slot))
}

/// The key of an inclusion that gives the path of its file, a hint.
pub(crate) const INCLUDE_PATH: &str = "path";

/// The documents the header of `tree` includes, in their order, with their path hints.
pub(crate) fn includes(
    tree: &SourceTree,
) -> impl DoubleEndedIterator<Item = (DocumentKey, Option<&str>)> {
    tree.head_tables()
        .iter()
        .filter_map(|table| included(tree, table))
}

/// The document the table `table` of `tree` includes, with its path hint; `None` for a table
/// that is no inclusion of a document.
pub(crate) fn included<'t>(
    tree: &'t SourceTree,
    table: &Table,
) -> Option<(DocumentKey, Option<&'t str>)> {
    if table.kind() != TableKind::Include {
        return None;
    }
    let key = tree
        .entry(table, INCLUDE_DOCUMENT)
        .and_then(|entry| tree.text(entry))
        .and_then(|text| StableId::parse(text).ok())?;
    let hint = tree
        .entry(table, INCLUDE_PATH)
        .and_then(|entry| tree.text(entry));
    Some((DocumentKey(key), hint))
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
) -> Option<impl Iterator<Item = OverrideTable<'t>>> {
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
            .take_while(|table| table.kind() == TableKind::VariantOverride)
            .map(move |table| OverrideTable { tree, table }),
    )
}
