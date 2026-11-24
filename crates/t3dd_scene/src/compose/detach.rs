//! The detachment of an instance (docs/design/scene.md §3.9): the only way to cut the link
//! to a composition is to replace the instance by a copy of its objects, overrides applied,
//! with identities newly drawn. The plan says what the copies are — their identities, their
//! parents, the objects of the resolution their names, keys and values come from — and gives
//! the references of their values to the copies; the edit that applies it, and its undo, are
//! the edits' (§3.14).

use t3dd_base::{IdSource, RawHandle, StableId};
use t3dd_collections::FastMap;

use crate::compose::ComposeError;
use crate::compose::resolution::{CompositionSources, Resolution};
use crate::format::EntityIds;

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
