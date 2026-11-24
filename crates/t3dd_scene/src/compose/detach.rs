//! The detachment of an instance (docs/design/scene.md §3.9): the only way to cut the link
//! to a composition is to replace the instance by a copy of its objects, overrides applied,
//! with identities newly drawn. The plan says what the copies are — their identities, their
//! parents, the objects of the resolution their names, keys and values come from — and gives
//! the references of their values to the copies. It copies everything or refuses: a source
//! missing under the instance, an object of the composition deferred, or anything a copy
//! cannot carry, and nothing is changed (amendment 15 point 5). Applied
//! (`DetachPlan::apply`), it inserts the copies under the instance, with what their origins
//! hold by syntax; moves under them, after their copied children and in their order, the
//! objects the document added under objects of the composition; gives the references of the
//! other objects of the document to the copies; and takes away the keys of composition of the
//! instance. Everything it changed goes into a `Detached` the step of an undo owns, and
//! `Detached::revert` gives the document back its bytes (amendment 14 point 1, amendment 15
//! points 4 and 6).

use t3dd_base::{HasErrorCode, IdSource, RawHandle, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, FrozenTypes};

use crate::compose::ComposeError;
use crate::compose::overrides::{NONE, OverrideState};
use crate::compose::resolution::{CompositionSources, Resolution, ValueScratch};
use crate::document::{Document, KeysReplaced, ObjectSlot, OrderKeys, Removed, Replaced};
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
    /// `resolution` resolved: a copy of every object the resolution shows under it, parents
    /// first, each with an identity drawn from `ids`. Refused, the plan left empty, for an
    /// object that is no instance of that document, for a source missing under it (its
    /// own, a nested instance's, an inclusion's), and for an object of its composition
    /// deferred: the copies would lose them.
    pub fn plan(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        instance: StableId,
        ids: &mut IdSource,
    ) -> Result<(), ComposeError> {
        let planned = self.plan_copies(resolution, sources, instance, ids);
        if planned.is_err() {
            self.instance = None;
            self.entries.clear();
            self.copies.clear();
            self.kept = 0;
        }
        planned
    }

    fn plan_copies(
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
        // The composition comes after its instance, its objects seen through it; objects of
        // the document added under them may come between: walked to the end.
        for rank in at.saturating_add(1)..to_u32(resolution.len()) {
            let Some(copied) = resolution.object(rank) else {
                continue;
            };
            if copied.chain().first() != Some(&origin) {
                continue;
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
        let under = |id: Option<StableId>| {
            id.is_some_and(|id| id == instance || self.copies.contains_key(&id))
        };
        // A source missing under the instance: what it would hold is lost by a copy.
        if let Some(missing) = resolution.missing().find(|missing| under(missing.under)) {
            return Err(ComposeError::DocumentNotFound(missing.document));
        }
        // A deferred object of the composition: not projected, not copied.
        for (&deferred, &parent) in resolution.deferred.iter().zip(&resolution.deferred_parents) {
            let parent = (parent != NONE)
                .then(|| resolution.object(parent))
                .flatten()
                .map(|parent| parent.id());
            if under(parent) {
                return Err(ComposeError::DetachDeferred(deferred));
            }
        }
        // An object added that waits under an object of the composition removed or deferred:
        // cut from it, it would come back as a root (amendment 15 point 9).
        for (&held, &parent) in resolution.held.iter().zip(&resolution.held_parents) {
            let parent = (parent != NONE)
                .then(|| resolution.object(parent))
                .flatten()
                .map(|parent| parent.id());
            if under(parent) {
                return Err(ComposeError::DetachHeld(held));
            }
        }
        // The overrides kept without applying, of the instance or of an instance copied: the
        // copies do not carry them.
        let unread = resolution
            .overrides()
            .filter(|view| {
                matches!(
                    view.state,
                    OverrideState::Unreadable | OverrideState::Unsupported
                ) && under(Some(view.owner))
            })
            .count();
        self.kept = self
            .kept
            .saturating_add(u32::try_from(unread).unwrap_or(u32::MAX));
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

    /// What the copies would lose: the blocks kept as they are and the fields unknown to
    /// their types in their origins, and the overrides of the instance, or of an instance
    /// copied, kept without applying (unreadable, or a change not applied yet). An edit
    /// refuses a detachment that would lose any.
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

/// An object added under an object of a composition, moved under its copy: where it was.
#[derive(Clone, Copy, Debug)]
struct Moved {
    id: StableId,
    /// The parent its file wrote: the object of the composition.
    parent: StableId,
    /// Its sibling before, among the roots.
    after: Option<StableId>,
    /// Its order key, a range of `Detached::moved_text`.
    order: (u32, u32),
}

/// What a detachment changed in its document, to give it back (`revert`): the keys of the
/// instance, the copies made, the objects moved under them, the references given to the
/// copies, the order keys renewed. The step of an undo owns it; its buffers keep their
/// capacity from one detachment to the next: once warm, neither a detachment nor its undo
/// allocates but what the values of the copies hold (a text, a list).
#[derive(Default)]
pub struct Detached {
    instance: Option<StableId>,
    /// The keys of the instance before.
    keys: KeysReplaced,
    keys_taken: bool,
    /// The copies of the roots of the composition, which hold the others.
    tops: Vec<StableId>,
    /// The objects added under objects of the composition, as they were before, in the
    /// order moved.
    moved: Vec<Moved>,
    moved_text: String,
    /// Each object copied whose references were given to its copy: the two identities.
    retargeted: Vec<(StableId, StableId)>,
    /// The order keys of siblings a placement renewed: each object and its former key, a
    /// range of `renewed_text`, in the order renewed.
    renewed: Vec<(StableId, (u32, u32))>,
    renewed_text: String,
    /// The order keys given back, built at the undo.
    order_keys: OrderKeys,
    /// The last object placed under each copy and under the instance, by identity.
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
        self.tops.clear();
        self.moved.clear();
        self.moved_text.clear();
        self.retargeted.clear();
        self.renewed.clear();
        self.renewed_text.clear();
        self.order_keys.clear();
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
    /// the instance, the references of the other objects, the objects added put back where
    /// they were (the last moved first), the copies taken away, the order keys renewed given
    /// back. The document writes the bytes it wrote before.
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
            self.keys_taken = false;
        }
        while let Some(&(from, to)) = self.retargeted.last() {
            document.retarget_references(to, from)?;
            self.retargeted.pop();
        }
        while let Some(&moved) = self.moved.last() {
            let object = document
                .find(moved.id)
                .ok_or(ComposeError::ObjectNotFound(moved.id))?;
            let after = moved.after.and_then(|id| document.find(id));
            let order = self
                .moved_text
                .get(moved.order.0 as usize..moved.order.1 as usize)
                .unwrap_or_default();
            document.move_object(object, None, after, order)?;
            document.set_written_parent(object, moved.parent)?;
            self.moved.pop();
        }
        while let Some(&top) = self.tops.last() {
            if let Some(copy) = document.find(top) {
                document.remove_subtree(copy, types, &mut self.removed)?;
            }
            self.tops.pop();
        }
        if !self.renewed.is_empty() {
            // The siblings still there: the copies renewed are gone with their copies.
            self.order_keys.clear();
            for &(id, (start, end)) in &self.renewed {
                let (Some(slot), Some(key)) = (
                    document.find(id),
                    self.renewed_text.get(start as usize..end as usize),
                ) else {
                    continue;
                };
                self.order_keys.push(slot, key);
            }
            document.restore_order_keys(&self.order_keys)?;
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
    /// the instance, the composition's roots first, each with its name, its values,
    /// overrides applied, references to the copies, and what its origin holds by syntax; the
    /// objects the document added under objects of the composition moved under their copies,
    /// after the children copied, in their order; the references of the other objects of the
    /// document to objects copied given to the copies; the keys of composition of the
    /// instance taken away, in one writing. What it changed goes into `undo`. Refused before
    /// any change without a plan, or when the copies would lose something (`kept`); a change
    /// refused midway is given back, and a giving back that fails is said
    /// (`scene.detach_revert_failed`).
    pub fn apply(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        undo.clear();
        let instance = self.instance.ok_or(ComposeError::NotPlanned)?;
        if self.kept > 0 {
            return Err(ComposeError::DetachWouldLose(self.kept));
        }
        let slot = document
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        undo.instance = Some(instance);
        let applied = self.apply_steps(from, document, scratch, (instance, slot), undo);
        if let Err(error) = applied {
            if let Err(revert) = undo.revert(document, from.types) {
                return Err(ComposeError::DetachRevertFailed {
                    first: error.code(),
                    revert: revert.code(),
                });
            }
            return Err(error);
        }
        Ok(())
    }

    fn apply_steps(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        (instance, slot): (StableId, ObjectSlot),
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        for entry in &self.entries {
            self.copy(from, document, scratch, (instance, slot), entry, undo)?;
        }
        for &rank in from.resolution.added() {
            self.move_added(from.resolution, document, rank, undo)?;
        }
        for entry in &self.entries {
            let Some(object) = from.resolution.object(entry.object) else {
                continue;
            };
            if document.retarget_references(object.id(), entry.id)? > 0 {
                undo.retargeted.push((object.id(), entry.id));
            }
        }
        document.clear_composition(slot, &mut undo.keys)?;
        undo.keys_taken = true;
        Ok(())
    }

    /// Inserts the copy `entry`: its name, its order after the copies placed under the same
    /// parent, what its origin holds by syntax, its values.
    fn copy(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        (instance, slot): (StableId, ObjectSlot),
        entry: &DetachEntry,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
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
        let object = from
            .resolution
            .object(entry.object)
            .ok_or(ComposeError::NoSuchObject(entry.object))?;
        let origin = from
            .sources
            .document(object.document())
            .ok_or(ComposeError::DocumentNotFound(object.document()))?;
        document.copy_keys_from(copy, origin, object.origin())?;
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
        Ok(())
    }

    /// Moves the object added at `rank` of the resolution under the copy of its parent,
    /// after what is placed there already; where it was is noted.
    fn move_added(
        &self,
        resolution: &Resolution,
        document: &mut Document,
        rank: u32,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        let Some(object) = resolution.object(rank) else {
            return Ok(());
        };
        let Some(copy_id) = object.parent().and_then(|parent| self.new_id(parent)) else {
            return Ok(());
        };
        let Some(moved) = document.find(object.id()) else {
            return Ok(());
        };
        let copy = document
            .find(copy_id)
            .ok_or(ComposeError::ObjectNotFound(copy_id))?;
        let parent = document
            .written_parent(moved)
            .ok_or(ComposeError::Stale(object.id()))?;
        let before = document
            .sibling_before(moved)
            .and_then(|sibling| document.id(sibling));
        let start = to_u32(undo.moved_text.len());
        undo.moved_text
            .push_str(document.order(moved).unwrap_or_default());
        let order = (start, to_u32(undo.moved_text.len()));
        let after = undo.last.get(&copy_id).copied();
        let placement = document.order_key_for(Some(copy), after, &mut undo.key)?;
        undo.note_renewed(document, placement);
        document.move_object(moved, Some(copy), after, &undo.key)?;
        undo.moved.push(Moved {
            id: object.id(),
            parent,
            after: before,
            order,
        });
        undo.last.insert(copy_id, moved);
        Ok(())
    }
}
