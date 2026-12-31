//! The plan of an edit: a pure function of the document and the edit, which says what the edit
//! would change, or why it is refused, before anything changes (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14).
//! The dry run shows it; the application starts from it.

use t3dd_base::StableId;
use t3dd_collections::{FastHash, FastSet};
use t3dd_ecs::{ComponentKey, FrozenTypes};
use t3dd_reflect::{ReflectError, resolve};

use crate::document::{Document, DocumentError, HELD_TWICE, ObjectSlot, RevertDiff};
use crate::edit::changes::{Change, ChangeKind, ChangeSet, Edit, IdentityScope, change_key};
use crate::edit::error::EditError;
use crate::edit::kept::KeptValue;
use crate::format::KeptReason;

/// Whether a plan is made to be shown: only then does a removal walk its subtree for the
/// blocks kept read only that leave with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shown {
    /// A dry run, or the answer of a command.
    Yes,
    /// The plan an application makes for itself.
    No,
}

/// Fills `changes` (emptied first, its capacity kept) with what `edit` would change in
/// `document`, whose component types are `types`; nothing changes. The validation reads only
/// the objects the edit names, and the ancestors of a new parent: never the whole document
/// (§3.14, the table of the long edits). An edit that would leave the document as it is (the
/// same value bit for bit, the same name, the same place, no object) leaves `changes` empty.
///
/// # Errors
///
/// What the edit refuses: an object or a component absent, an object read only, a block kept
/// read only of the type edited (`004-point-de-service-et-publication.md` A21.12), a field the component does not have,
/// a parent under the object it would hold, an identity already taken.
///
/// A plan made to be shown (a dry run, the answer of a command): a removal names the blocks
/// kept read only that leave with it (`ChangeSet::leaving_blocks`); the plan an application
/// makes for itself does not walk them (`Shown::No`). The one plan of an edit: the dry run
/// (`EditedDocument::plan`) and the application share it.
pub(crate) fn plan_as(
    document: &Document,
    types: &FrozenTypes,
    edit: &Edit<'_>,
    changes: &mut ChangeSet,
    shown: Shown,
) -> Result<(), EditError> {
    changes.clear();
    match *edit {
        Edit::SetField {
            object,
            component,
            field,
            value,
        } => {
            let slot = writable(document, object)?;
            let name = type_name(types, component)?;
            not_kept_read_only(document, slot, object, name)?;
            let current = document
                .component(slot, component)
                .ok_or(EditError::ComponentNotFound(object))?;
            let place = resolve(current, &field)?;
            if !place.type_desc().same_type(value.type_desc())
                && !place.type_desc().value_kind.is_scalar()
            {
                return Err(EditError::ValueRefused(ReflectError::TypeMismatch));
            }
            // Its old value is kept for the undo: refused here when it cannot be.
            if !KeptValue::keepable(place) {
                return Err(EditError::ValueRefused(ReflectError::NoDefault));
            }
            if KeptValue::unchanged_by(place, value) {
                return Ok(());
            }
            changes.push(Change {
                kind: if field.is_empty() {
                    ChangeKind::ComponentReplaced
                } else {
                    ChangeKind::FieldSet
                },
                key: change_key(object, Some(name), Some(&field)),
                component: Some(component),
                objects: 0,
            });
        }
        Edit::SetComponent { object, value } => {
            changes.push(component_set(document, types, object, value)?);
        }
        Edit::ImportFromWorld { values } => {
            for value in values {
                changes.push(component_set(document, types, value.object, value.value)?);
            }
        }
        Edit::RemoveComponent { object, component } => {
            let slot = writable(document, object)?;
            let name = type_name(types, component)?;
            not_kept_read_only(document, slot, object, name)?;
            if document.component(slot, component).is_none() {
                return Err(EditError::ComponentNotFound(object));
            }
            kept_whole(types, component)?;
            changes.push(Change {
                kind: ChangeKind::ComponentRemoved,
                key: change_key(object, Some(name), None),
                component: Some(component),
                objects: 0,
            });
        }
        Edit::Rename { object, name } => {
            let slot = writable(document, object)?;
            if document.name(slot) == name {
                return Ok(());
            }
            changes.push(object_change(ChangeKind::ObjectRenamed, object, 0));
        }
        Edit::Move {
            object,
            parent,
            after,
        } => {
            let slot = writable(document, object)?;
            // The old parent and the new one both change.
            let old = document.parent(slot);
            // Right after itself, under the parent it has: where it is. Under another parent,
            // it is no sibling there: refused below.
            let same_parent = match parent {
                Some(parent) => old.and_then(|old| document.id(old)) == Some(parent),
                None => old.is_none(),
            };
            if after == Some(object) && same_parent {
                return Ok(());
            }
            if let Some(old) = old
                && document.is_read_only(old)
            {
                return Err(DocumentError::ReadOnly.into());
            }
            let parent = parent
                .map(|parent| writable(document, parent))
                .transpose()?;
            if let Some(parent) = parent
                && is_at_or_under(document, parent, slot)
            {
                return Err(DocumentError::Cycle.into());
            }
            sibling_of(document, after, parent)?;
            let before = document
                .sibling_before(slot)
                .and_then(|sibling| document.id(sibling));
            if old == parent && before == after {
                return Ok(());
            }
            changes.push(object_change(ChangeKind::ObjectMoved, object, 0));
        }
        Edit::CreateObjects {
            parent,
            after,
            objects,
        } => {
            let parent = parent
                .map(|parent| writable(document, parent))
                .transpose()?;
            sibling_of(document, after, parent)?;
            let mut seen = FastSet::with_capacity_and_hasher(objects.len(), FastHash::default());
            for object in objects {
                // Taken in the document, or twice in the edit.
                if !seen.insert(object.id) || document.find(object.id).is_some() {
                    return Err(DocumentError::IdTaken(object.id).into());
                }
                for value in object.components {
                    types.type_by_name(value.type_desc().stable_name)?;
                }
                changes.push(object_change(ChangeKind::ObjectCreated, object.id, 1));
            }
        }
        Edit::CopyObjects {
            sources,
            parent,
            after,
        } => {
            let parent = parent
                .map(|parent| writable(document, parent))
                .transpose()?;
            sibling_of(document, after, parent)?;
            let mut slots = FastSet::with_capacity_and_hasher(sources.len(), FastHash::default());
            for &source in sources.iter() {
                slots.insert(found(document, source)?);
            }
            for &source in sources.iter() {
                let slot = found(document, source)?;
                // A source under another source is copied with it, once: one walk up per source.
                let mut at = document.parent(slot);
                let mut inside = false;
                while let Some(current) = at {
                    if slots.contains(&current) {
                        inside = true;
                        break;
                    }
                    at = document.parent(current);
                }
                if !inside {
                    let under = document.descendants(slot).unwrap_or(0);
                    changes.push(object_change(
                        ChangeKind::ObjectCreated,
                        source,
                        under.saturating_add(1),
                    ));
                }
            }
        }
        Edit::CreateInstance {
            parent,
            after,
            object,
            source,
            ..
        } => {
            if document.find(object.id).is_some() {
                return Err(DocumentError::IdTaken(object.id).into());
            }
            // A document holds no instance of itself.
            if document.key() == Some(source.document) {
                return Err(EditError::CompositionCycle(object.id));
            }
            let parent = parent
                .map(|parent| writable(document, parent))
                .transpose()?;
            sibling_of(document, after, parent)?;
            for value in object.components {
                types.type_by_name(value.type_desc().stable_name)?;
            }
            changes.push(object_change(ChangeKind::ObjectCreated, object.id, 1));
        }
        Edit::SetInstance { object, source, .. } => {
            instance(document, object)?;
            if source.is_some_and(|source| document.key() == Some(source.document)) {
                return Err(EditError::CompositionCycle(object));
            }
            changes.push(object_change(ChangeKind::InstanceSet, object, 0));
        }
        Edit::SetOverride { object, .. } => {
            instance(document, object)?;
            changes.push(object_change(ChangeKind::OverrideSet, object, 0));
        }
        Edit::RemoveOverride { object, .. } => {
            instance(document, object)?;
            changes.push(object_change(ChangeKind::OverrideRemoved, object, 0));
        }
        Edit::DestroyObject { object } => {
            let slot = writable(document, object)?;
            let under = document.descendants(slot).unwrap_or(0);
            changes.push(object_change(
                ChangeKind::ObjectRemoved,
                object,
                under.saturating_add(1),
            ));
            if shown == Shown::Yes {
                name_leaving_blocks(document, slot, changes);
            }
        }
        Edit::SetInclude {
            document: included, ..
        } => {
            if document.key() == Some(included) {
                return Err(EditError::IncludesItself(included.0));
            }
            changes.push(head_change(document, INCLUSIONS));
        }
        Edit::SetSetting { name, .. } => changes.push(head_change(document, name)),
        Edit::SetIdentity {
            scope: IdentityScope::Document,
        } => {
            // The document's own, when its header names it, then one per identity.
            let drawn = document.distinct_identities() + usize::from(document.key().is_some());
            changes.push(Change {
                kind: ChangeKind::IdentitySet,
                key: change_key(document_id(document), None, None),
                component: None,
                objects: t3dd_base::saturated_u32(drawn),
            });
        }
        Edit::SetIdentity {
            scope: IdentityScope::Occurrence { object, occurrence },
        } => {
            let held = document.occurrences(object);
            if held < HELD_TWICE || occurrence == 0 || occurrence > held {
                return Err(EditError::NoSuchOccurrence(object, occurrence));
            }
            changes.push(object_change(ChangeKind::IdentitySet, object, 1));
        }
        Edit::RevertTo { file } => {
            // A borrow refused is a fault of the caller, said, never a panic.
            let file = file.try_borrow().map_err(|_| EditError::StepLost)?;
            let mut diff = RevertDiff::default();
            document.revert_diff(&file, &mut diff)?;
            revert_changes(document, &file, &diff, changes, shown);
        }
    }
    Ok(())
}

/// The part of a header the change key of an edit of the inclusions names.
const INCLUSIONS: &str = "include";
/// The part of a header the change key of the blocks outside any object names.
const LOOSE_BLOCKS: &str = "loose";
/// The part of a header the change key of the header taken whole names.
const WHOLE_HEAD: &str = "head";

/// Fills `changes` with what coming back to `file` changes, from their comparison `diff`:
/// the objects that go, those the file brings, its header and its blocks outside any object.
pub(crate) fn revert_changes(
    document: &Document,
    file: &Document,
    diff: &RevertDiff,
    changes: &mut ChangeSet,
    shown: Shown,
) {
    changes.clear();
    // The slots that go, for a plan shown over a document that keeps blocks only: what leaves
    // is named once, by the top of what goes.
    let naming = shown == Shown::Yes && !document.kept.is_empty();
    let going_slots: FastSet<ObjectSlot> = if naming {
        diff.going()
            .iter()
            .filter_map(|&object| document.find(object))
            .collect()
    } else {
        FastSet::default()
    };
    for &object in diff.going() {
        let slot = document.find(object);
        let under = slot
            .and_then(|slot| document.descendants(slot))
            .unwrap_or(0);
        changes.push(object_change(
            ChangeKind::ObjectRemoved,
            object,
            under.saturating_add(1),
        ));
        // What leaves with it, named for a plan shown, as for a removal: once, by the top of
        // what goes (an object under another that goes is named with it).
        if naming
            && let Some(slot) = slot
            && !goes_with_an_ancestor(document, slot, &going_slots)
        {
            name_leaving_blocks(document, slot, changes);
        }
    }
    for &object in diff.changed() {
        let under = file
            .find(object)
            .and_then(|slot| file.descendants(slot))
            .unwrap_or(0);
        changes.push(object_change(
            ChangeKind::ObjectCreated,
            object,
            under.saturating_add(1),
        ));
    }
    if diff.head() {
        changes.push(head_change(document, WHOLE_HEAD));
    }
    if diff.loose() {
        changes.push(head_change(document, LOOSE_BLOCKS));
    }
}

/// A change of the header of `document`, of its part `part`.
fn head_change(document: &Document, part: &str) -> Change {
    Change {
        kind: ChangeKind::HeadSet,
        key: change_key(document_id(document), Some(part), None),
        component: None,
        objects: 0,
    }
}

/// The identity of `document`; the nil one when its header does not name it.
fn document_id(document: &Document) -> StableId {
    document.key().map_or(StableId::from_bits(0), |key| key.0)
}

/// A change of a whole object.
fn object_change(kind: ChangeKind, object: StableId, objects: u32) -> Change {
    Change {
        kind,
        key: change_key(object, None, None),
        component: None,
        objects,
    }
}

/// The slot of `object`.
pub(crate) fn found(document: &Document, object: StableId) -> Result<ObjectSlot, EditError> {
    document
        .find(object)
        .ok_or(EditError::ObjectNotFound(object))
}

/// The slot of `object`, when it can change.
pub(crate) fn writable(document: &Document, object: StableId) -> Result<ObjectSlot, EditError> {
    let slot = found(document, object)?;
    if document.is_read_only(slot) {
        return Err(DocumentError::ReadOnly.into());
    }
    Ok(slot)
}

/// The change of giving `object` the component `value`, added or replaced.
fn component_set(
    document: &Document,
    types: &FrozenTypes,
    object: StableId,
    value: &dyn t3dd_reflect::Reflect,
) -> Result<Change, EditError> {
    let slot = writable(document, object)?;
    let name = value.type_desc().stable_name;
    let component = types.type_by_name(name)?;
    not_kept_read_only(document, slot, object, name)?;
    kept_whole(types, component)?;
    let kind = if document.component(slot, component).is_some() {
        ChangeKind::ComponentReplaced
    } else {
        ChangeKind::ComponentAdded
    };
    Ok(Change {
        kind,
        key: change_key(object, Some(name), None),
        component: Some(component),
        objects: 0,
    })
}

/// The slot of `object`, an instance that can change: the only objects that take overrides.
fn instance(document: &Document, object: StableId) -> Result<ObjectSlot, EditError> {
    let slot = writable(document, object)?;
    if document.instance_of(slot).is_none() {
        return Err(EditError::NotAnInstance(object));
    }
    Ok(slot)
}

/// The slot of the sibling `after`, which must be a child of `parent`.
fn sibling_of(
    document: &Document,
    after: Option<StableId>,
    parent: Option<ObjectSlot>,
) -> Result<(), EditError> {
    if let Some(after) = after
        && document.parent(found(document, after)?) != parent
    {
        return Err(DocumentError::OrderAnchor.into());
    }
    Ok(())
}

/// Refuses a component of the type `component` when it has no starting value: the step keeps
/// it whole, copied into one.
fn kept_whole(types: &FrozenTypes, component: ComponentKey) -> Result<(), EditError> {
    if types.decl(component)?.desc.default_value.is_none() {
        return Err(EditError::ValueRefused(ReflectError::NoDefault));
    }
    Ok(())
}

/// The stable name of the type `component`.
fn type_name(types: &FrozenTypes, component: ComponentKey) -> Result<&'static str, EditError> {
    Ok(types.decl(component)?.desc.stable_name)
}

/// Refuses an edit of the type `name` on `slot` when the object keeps a block of that type read
/// only: more recent than the code, or older without a step of migration (§3.5).
fn not_kept_read_only(
    document: &Document,
    slot: ObjectSlot,
    object: StableId,
    name: &str,
) -> Result<(), EditError> {
    for (reason, kept, _) in document.kept_blocks(slot) {
        if kept == name && blocks_edits(reason) {
            return Err(EditError::ComponentReadOnly(object, reason));
        }
    }
    Ok(())
}

/// Notes in `changes` the blocks kept read only that a removal of `top` takes away, of `top` and
/// of every object under it (`004-point-de-service-et-publication.md` A21.12): a walk of the subtree in its order, without
/// a stack (down to the first child, else to the next sibling of the nearest ancestor that has
/// one), the same length as the removal itself.
fn name_leaving_blocks(document: &Document, top: ObjectSlot, changes: &mut ChangeSet) {
    // A document that keeps no block at all, the common case: no walk.
    if document.kept.is_empty() {
        return;
    }
    let mut at = Some(top);
    while let Some(slot) = at {
        if let Some(id) = document.id(slot) {
            for (reason, type_name, _) in document.kept_blocks(slot) {
                if blocks_edits(reason) {
                    changes.push_leaving(id, reason, type_name);
                }
            }
        }
        at = document.children(Some(slot)).next().or_else(|| {
            let mut climbing = slot;
            loop {
                if climbing == top {
                    return None;
                }
                if let Some(next) = document.sibling_after(climbing) {
                    return Some(next);
                }
                climbing = document.parent(climbing)?;
            }
        });
    }
}

/// Whether an ancestor of `slot` is among `going`: then `slot` goes with it. A walk up, its
/// depth long; for a plan shown only.
fn goes_with_an_ancestor(
    document: &Document,
    slot: ObjectSlot,
    going: &FastSet<ObjectSlot>,
) -> bool {
    let mut at = document.parent(slot);
    while let Some(current) = at {
        if going.contains(&current) {
            return true;
        }
        at = document.parent(current);
    }
    false
}

/// Whether a block kept for `reason` is read only: more recent than the code, or older without
/// a step of migration (§3.5).
fn blocks_edits(reason: KeptReason) -> bool {
    matches!(reason, KeptReason::TooNew | KeptReason::MigrationMissing)
}

/// Whether `slot` is `ancestor` or lies under it: a walk up from `slot`, its depth long.
fn is_at_or_under(document: &Document, slot: ObjectSlot, ancestor: ObjectSlot) -> bool {
    let mut at = Some(slot);
    while let Some(current) = at {
        if current == ancestor {
            return true;
        }
        at = document.parent(current);
    }
    false
}
