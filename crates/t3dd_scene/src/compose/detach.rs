//! The detachment of an instance (docs/design/scene.md §3.9): the only way to cut the link
//! to a composition is to replace the instance by a copy of its objects, overrides applied,
//! with identities newly drawn. The plan says what the copies are — their identities, their
//! parents, the objects of the resolution their names, keys and values come from — and gives
//! the references of their values to the copies. Applied (`DetachPlan::apply`), it inserts the
//! copies under the instance, moves under them the objects the document added under objects
//! of the composition, and takes away the keys of the instance; everything it changed goes
//! into a `Detached` the step of an undo owns, and `Detached::revert` gives the document back
//! its bytes (amendment 14 point 1).

use t3dd_base::{IdSource, RawHandle, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, FrozenTypes};

use crate::compose::ComposeError;
use crate::compose::resolution::{CompositionSources, Resolution, ValueScratch};
use crate::document::{Document, KeysReplaced, ObjectSlot, OverrideSelector, Removed, Replaced};
use crate::format::EntityIds;
use crate::format::syntax::value::to_u32;
use crate::identity::OrderPlacement;

/// A copy of a detachment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DetachEntry {
    /// The object of the resolution it copies: its name, its order key, its values.
    pub object: u32,
    /// Its identity, newly drawn.
    pub id: StableId,
    /// The identity of its parent among the copies; `None` for a root of the composition,
    /// which goes under the instance itself.
    pub parent: Option<StableId>,
}

/// The plan of a detachment. Its buffers keep their capacity from one plan to the next.
#[derive(Default)]
pub struct DetachPlan {
    instance: Option<StableId>,
    entries: Vec<DetachEntry>,
    /// The final identity of each object copied, to its new identity.
    copies: FastMap<StableId, StableId>,
    kept: u32,
}

impl DetachPlan {
    /// An empty plan.
    pub fn new() -> Self {
        Self::default()
    }

    /// Plans the detachment of the instance `instance`, an object of the document
    /// `resolution` resolved: a copy of every object of its composition, parents first, each
    /// with an identity drawn from `ids`. Refused for an object that is no instance of that
    /// document.
    pub fn plan(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        instance: StableId,
        ids: &mut IdSource,
    ) -> Result<(), ComposeError> {
        self.instance = None;
        self.entries.clear();
        self.copies.clear();
        self.kept = 0;
        let at = resolution
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        let object = resolution
            .object(at)
            .ok_or(ComposeError::NoSuchObject(at))?;
        let resolved = resolution.documents().first().copied();
        if !object.is_instance()
            || !object.chain().is_empty()
            || Some(object.document()) != resolved
        {
            return Err(ComposeError::NotAnInstance(instance));
        }
        let origin = object.origin_id();
        // The composition follows its instance, its objects seen through it.
        for rank in at.saturating_add(1)..u32::try_from(resolution.len()).unwrap_or(u32::MAX) {
            let Some(copied) = resolution.object(rank) else {
                break;
            };
            if copied.chain().first() != Some(&origin) {
                break;
            }
            let parent = match copied.parent_index() {
                Some(parent) if parent == at => None,
                _ => copied
                    .parent()
                    .and_then(|parent| self.copies.get(&parent).copied()),
            };
            let id = ids.next();
            self.copies.insert(copied.id(), id);
            self.entries.push(DetachEntry {
                object: rank,
                id,
                parent,
            });
            if let Some(document) = sources.document(copied.document()) {
                let slot = copied.origin();
                let blocks = document.kept_blocks(slot).count();
                let fields: usize = document
                    .component_keys(slot)
                    .map(|key| document.unknown_fields(slot, key).count())
                    .sum();
                self.kept = self
                    .kept
                    .saturating_add(u32::try_from(blocks + fields).unwrap_or(u32::MAX));
            }
        }
        self.instance = Some(instance);
        Ok(())
    }

    /// The instance planned.
    pub fn instance(&self) -> Option<StableId> {
        self.instance
    }

    /// The copies, parents first.
    pub fn entries(&self) -> &[DetachEntry] {
        &self.entries
    }

    /// The new identity of the object of final identity `id`, when it is copied.
    pub fn new_id(&self, id: StableId) -> Option<StableId> {
        self.copies.get(&id).copied()
    }

    /// The blocks kept as they are and the fields unknown to their types in the origins of
    /// the copies: a copy does not carry them, and they would be lost. An edit refuses a
    /// detachment that would lose any.
    pub fn kept(&self) -> u32 {
        self.kept
    }

    /// The identities of the copies, for the values they are written with: a reference to an
    /// object copied names its copy; any other, what `inner` gives.
    pub fn ids<'p>(&'p self, inner: &'p mut dyn EntityIds) -> DetachedIds<'p> {
        DetachedIds { plan: self, inner }
    }
}

/// The identities of the copies of a detachment, over those of the caller.
pub struct DetachedIds<'p> {
    plan: &'p DetachPlan,
    inner: &'p mut dyn EntityIds,
}

impl EntityIds for DetachedIds<'_> {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        let id = self.plan.new_id(id).unwrap_or(id);
        self.inner.handle_of(id)
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        self.inner.id_of(handle)
    }
}

/// The references of the values written into a document: numbered by the document.
struct DocumentIds<'d>(&'d mut Document);

impl EntityIds for DocumentIds<'_> {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        Some(self.0.reference_to(id))
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        self.0.referenced(handle)
    }
}

/// What a detachment changed in its document, to give it back (`revert`): the keys of the
/// instance, the copies made, the objects moved under them, the order keys renewed. The step
/// of an undo owns it; its buffers keep their capacity from one detachment to the next.
#[derive(Default)]
pub struct Detached {
    instance: Option<StableId>,
    /// The keys of the instance before, and the scratch of the second writing.
    keys: KeysReplaced,
    keys_taken: bool,
    cleared: KeysReplaced,
    /// The copies of the roots of the composition, which hold the others.
    tops: Vec<StableId>,
    /// The objects added under objects of the composition, as they were before: the first
    /// `moved` of `added`.
    added: Vec<Removed>,
    moved: usize,
    /// The order keys of siblings a placement renewed: each object and its former key, a
    /// range of `renewed_text`, in the order renewed.
    renewed: Vec<(StableId, (u32, u32))>,
    renewed_text: String,
    /// The last copy placed under each parent, by identity.
    last: FastMap<StableId, ObjectSlot>,
    /// Buffers of the changes.
    key: String,
    types: Vec<ComponentKey>,
    replaced: Replaced,
    removed: Removed,
}

impl Detached {
    /// An empty record.
    pub fn new() -> Self {
        Self::default()
    }

    /// The instance detached.
    pub fn instance(&self) -> Option<StableId> {
        self.instance
    }

    /// The identities of the copies of the roots of the composition.
    pub fn tops(&self) -> &[StableId] {
        &self.tops
    }

    fn clear(&mut self) {
        self.instance = None;
        self.keys.clear();
        self.keys_taken = false;
        self.cleared.clear();
        self.tops.clear();
        self.moved = 0;
        self.renewed.clear();
        self.renewed_text.clear();
        self.last.clear();
    }

    /// Keeps the former order keys a placement renewed.
    fn note_renewed(&mut self, document: &Document, placement: OrderPlacement) {
        if placement != OrderPlacement::Renewed {
            return;
        }
        for (slot, key) in document.renewed_order_keys() {
            let Some(id) = document.id(slot) else {
                continue;
            };
            let start = to_u32(self.renewed_text.len());
            self.renewed_text.push_str(key);
            self.renewed
                .push((id, (start, to_u32(self.renewed_text.len()))));
        }
    }

    /// Gives `document` back what the detachment changed, in the reverse order: the keys of
    /// the instance, the copies taken away, the objects added put back where they were, the
    /// order keys renewed given back. The document writes the bytes it wrote before.
    pub fn revert(
        &mut self,
        document: &mut Document,
        types: &FrozenTypes,
    ) -> Result<(), ComposeError> {
        let Some(instance) = self.instance else {
            return Ok(());
        };
        let slot = document
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        if self.keys_taken {
            document.restore_keys(slot, &self.keys)?;
        }
        for &top in &self.tops {
            if let Some(copy) = document.find(top) {
                document.remove_subtree(copy, types, &mut self.removed)?;
            }
        }
        for removed in self.added.iter().take(self.moved) {
            if let Some(moved) = removed.ids().next().and_then(|id| document.find(id)) {
                document.remove_subtree(moved, types, &mut self.removed)?;
            }
            let after = removed.after().and_then(|id| document.find(id));
            document.restore_subtree(removed, after, types)?;
        }
        if !self.renewed.is_empty() {
            // The first key kept of an object renewed twice is its own: given last.
            let keys: Vec<(ObjectSlot, &str)> = self
                .renewed
                .iter()
                .rev()
                .filter_map(|&(id, (start, end))| {
                    let slot = document.find(id)?;
                    let key = self.renewed_text.get(start as usize..end as usize)?;
                    Some((slot, key))
                })
                .collect();
            document.restore_order_keys(&keys)?;
        }
        self.clear();
        Ok(())
    }
}

/// What a detachment reads: the resolution of the document, its sources, the types of the
/// build.
#[derive(Clone, Copy)]
pub struct DetachSources<'a> {
    /// The resolution the plan was made from.
    pub resolution: &'a Resolution,
    /// The open sources of the compositions (not the document detached in).
    pub sources: &'a dyn CompositionSources,
    /// The component types of the build, frozen.
    pub types: &'a FrozenTypes,
}

impl DetachPlan {
    /// Detaches the instance planned in `document`, the document resolved: the copies under
    /// the instance, the composition's roots first, each with its name and its values,
    /// overrides applied, references to the copies; the objects the document added under
    /// objects of the composition moved under their copies; the keys of composition of the
    /// instance taken away. What it changed goes into `undo`. Refused before any change when
    /// the copies would lose a kept block or an unknown field, or when the source is missing;
    /// a change refused midway is given back.
    pub fn apply(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        undo.clear();
        let instance = self.instance.ok_or(ComposeError::NoSuchObject(0))?;
        if self.kept > 0 {
            return Err(ComposeError::DetachWouldLose(self.kept));
        }
        if let Some(missing) = from
            .resolution
            .missing()
            .find(|missing| missing.instance == Some(instance))
        {
            return Err(ComposeError::DocumentNotFound(missing.document));
        }
        let slot = document
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        undo.instance = Some(instance);
        let applied = self.apply_steps(from, document, scratch, slot, undo);
        if let Err(error) = applied {
            // Given back as far as it went: the error said is the first one.
            let _ = undo.revert(document, from.types);
            return Err(error);
        }
        Ok(())
    }

    fn apply_steps(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        slot: ObjectSlot,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        let instance = document.id(slot).ok_or(ComposeError::NoSuchObject(0))?;
        for entry in &self.entries {
            let (parent_id, parent) = match entry.parent {
                None => (instance, slot),
                Some(id) => (
                    id,
                    document.find(id).ok_or(ComposeError::ObjectNotFound(id))?,
                ),
            };
            let after = undo.last.get(&parent_id).copied();
            let placement = document.order_key_for(Some(parent), after, &mut undo.key)?;
            undo.note_renewed(document, placement);
            let name = from.resolution.name(entry.object, from.sources);
            let copy = document.insert_object(entry.id, Some(parent), after, name, &undo.key)?;
            if entry.parent.is_none() {
                undo.tops.push(entry.id);
            }
            undo.last.insert(parent_id, copy);
            undo.types.clear();
            let types = &mut undo.types;
            from.resolution
                .each_component(entry.object, from.sources, scratch, &mut |key| {
                    types.push(key);
                })?;
            for &key in &undo.types {
                let mut value = scratch.take_value(key, from.types)?;
                let written = {
                    let mut numbered = DocumentIds(document);
                    let mut copies = self.ids(&mut numbered);
                    from.resolution.write_component(
                        entry.object,
                        key,
                        from.sources,
                        scratch,
                        &mut *value,
                        &mut copies,
                    )
                };
                let set = written.and_then(|_| {
                    document
                        .set_component(copy, from.types, &*value, &mut undo.replaced)
                        .map_err(ComposeError::from)
                });
                scratch.put_value(key, value);
                set?;
            }
        }
        for &rank in from.resolution.added() {
            let Some(object) = from.resolution.object(rank) else {
                continue;
            };
            let Some(parent) = object.parent().and_then(|parent| self.new_id(parent)) else {
                continue;
            };
            let Some(moved) = document.find(object.id()) else {
                continue;
            };
            if undo.added.len() <= undo.moved {
                undo.added.push(Removed::default());
            }
            let Some(record) = undo.added.get_mut(undo.moved) else {
                continue;
            };
            // Taken whole, as it is, then put back: what the undo gives back.
            document.remove_subtree(moved, from.types, record)?;
            undo.moved += 1;
            let after = record.after().and_then(|id| document.find(id));
            let back = document.restore_subtree(record, after, from.types)?;
            let copy = document
                .find(parent)
                .ok_or(ComposeError::ObjectNotFound(parent))?;
            let placement = document.order_key_for(Some(copy), None, &mut undo.key)?;
            undo.note_renewed(document, placement);
            document.move_object(back, Some(copy), None, &undo.key)?;
        }
        document.set_instance(slot, None, None, &mut undo.keys)?;
        undo.keys_taken = true;
        document.remove_override(slot, OverrideSelector::All, &mut undo.cleared)?;
        Ok(())
    }
}
