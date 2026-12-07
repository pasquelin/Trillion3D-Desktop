//! The detachment of an instance (docs/design/scene.md §3.9): the only way to cut the link
//! to a composition is to replace the instance by a copy of its objects, overrides applied,
//! with identities newly drawn. The plan says what the copies are — their identities, their
//! parents, the objects of the resolution their names, keys and values come from — and gives
//! the references of their values to the copies. It copies everything or refuses: a source
//! missing under the instance, an object of the composition deferred, anything a copy cannot
//! carry, a child or a reference a document included puts on the instance, and nothing is
//! changed (amendment 15 point 5, amendment 16 points 6 and 12). Applied
//! (`DetachPlan::apply`), it inserts the copies under the instance, with what their origins
//! hold by syntax; moves under them, after their copied children and in their order, the
//! objects the document added under objects of the composition; gives the references of the
//! other objects of the document, and of the overrides of its other instances — written again
//! from their decoded values, each in its place — to the copies; and takes away the keys of
//! composition of the instance. Everything it changed goes into a
//! `Detached` the step of an undo owns, and `Detached::revert` gives the document back its
//! bytes (amendment 14 point 1, amendment 15 points 4 and 6).

use t3dd_base::{HasErrorCode, IdSource, RawHandle, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::{FastMap, FastSet};
use t3dd_ecs::{ComponentKey, FrozenTypes};

use crate::compose::ComposeError;
use crate::compose::overrides::{NONE, OverrideKind, OverrideState, target_id};
use crate::compose::resolution::{AddedEntry, CompositionSources, Resolution, ValueScratch};
use crate::document::{
    Document, DocumentKey, KeysReplaced, ObjectSlot, OrderKeys, OverrideEdit, Removed, Replaced,
};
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
    /// The overrides of the instance the detachment takes away without applying them
    /// (orphaned, or replaced), by rank in the resolution.
    dropped: Vec<u32>,
    /// The objects of the document added under objects of the composition: by identity, and
    /// the projected ones by rank.
    added_ids: FastSet<StableId>,
    added_ranks: FastSet<u32>,
    /// The generation of the resolution the plan was made from: `apply` refuses another.
    generation: u64,
    /// The overrides of other instances of the document whose values name objects copied,
    /// by rank in the resolution: given to the copies.
    retexts: Vec<u32>,
    /// Buffers of the walk of a value, of a chain and its identities, and of a value
    /// written again.
    path: String,
    depths: Vec<usize>,
    chain: Vec<StableId>,
    chain_ids: Vec<StableId>,
    text: String,
}

impl DetachPlan {
    /// An empty plan.
    pub fn new() -> Self {
        Self::default()
    }

    /// Plans the detachment of the instance `instance`, an object of `document`, the
    /// document `from.resolution` resolved: a copy of every object the resolution shows
    /// under it, parents first, each with an identity drawn from `ids`. Refused, the plan
    /// left empty, for an object that is no instance of that document, for a source missing
    /// under it (its own, a nested instance's, an inclusion's), for an object of its
    /// composition deferred, and for whatever `apply` could not write again — a track, an
    /// override, a reference a document included or an unreadable override names: a plan
    /// alone, a dry run, says what `apply` would do (amendment 16 point 15).
    pub fn plan(
        &mut self,
        from: &DetachSources<'_>,
        document: &Document,
        instance: StableId,
        ids: &mut IdSource,
        scratch: &mut ValueScratch,
    ) -> Result<(), ComposeError> {
        let planned = self
            .plan_copies(from.resolution, from.sources, instance, ids)
            .and_then(|()| self.refuse_unwritable(from, document, instance, scratch));
        if planned.is_err() {
            self.clear();
        }
        planned
    }

    /// Refuses what `apply` could not write again: a track of the instance or of an
    /// instance copied that targets no object copied, an override of another instance whose
    /// value cannot be written for the copies, an unreadable override of another instance
    /// whose text names an object copied.
    fn refuse_unwritable(
        &mut self,
        from: &DetachSources<'_>,
        document: &Document,
        instance: StableId,
        scratch: &mut ValueScratch,
    ) -> Result<(), ComposeError> {
        let resolution = from.resolution;
        // The tracks: those of the instance in the document, those of the instances copied
        // in their sources, which their copies take.
        let rank = resolution
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        let slot = document
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        self.refuse_tracks(resolution, (document, slot), rank)?;
        for at in 0..self.entries.len() {
            let Some(rank) = self.entries.get(at).map(|entry| entry.object) else {
                continue;
            };
            let Some(object) = resolution.objects.get(rank as usize) else {
                continue;
            };
            if !object.instance {
                continue;
            }
            let key = resolution
                .documents
                .get(object.document as usize)
                .copied()
                .ok_or(ComposeError::NoSuchObject(rank))?;
            let origin = from
                .sources
                .document(key)
                .ok_or(ComposeError::DocumentNotFound(key))?;
            self.refuse_tracks(resolution, (origin, object.origin), rank)?;
        }
        // The overrides given to the copies: each can be written again.
        let copies = &self.copies;
        let rename = |id: StableId| copies.get(&id).copied().unwrap_or(id);
        for &rank in &self.retexts {
            if !resolution.override_text(rank, from.types, scratch, &rename, &mut self.text)? {
                let owner = resolution
                    .overrides
                    .get(rank as usize)
                    .and_then(|entry| resolution.objects.get(entry.owner as usize))
                    .map_or(instance, |owner| owner.id);
                return Err(ComposeError::OverrideUnwritable(owner));
            }
        }
        // An override of another instance without a decoded value — unreadable, not
        // supported, waiting and not read, of a type the build lacks — whose text names an
        // object copied: its reference would hang, and nothing can write it again
        // (amendment 16 points 15 and 17).
        for entry in &resolution.overrides {
            let Some(owner) = resolution.objects.get(entry.owner as usize) else {
                continue;
            };
            let top = owner.chain.0 == owner.chain.1;
            let outside = owner.id != instance && !copies.contains_key(&owner.id);
            if entry.key.is_some() || entry.variant || !top || !outside {
                continue;
            }
            if let Some(object) = named_identity(resolution.text(entry.value), copies) {
                return Err(ComposeError::DetachUnreadableReference {
                    owner: owner.id,
                    object,
                });
            }
        }
        Ok(())
    }

    /// Refuses the tracks of `slot`, in `holder`, of the object at `rank` of the resolution,
    /// an instance, when one targets no object copied (`TrackUnwritable`).
    fn refuse_tracks(
        &mut self,
        resolution: &Resolution,
        (holder, slot): (&Document, ObjectSlot),
        rank: u32,
    ) -> Result<(), ComposeError> {
        let Some(object) = resolution.objects.get(rank as usize) else {
            return Ok(());
        };
        self.chain.clear();
        self.chain.extend_from_slice(resolution.chain(object.chain));
        self.chain.push(object.origin_id);
        let (chain, ids, copies) = (&self.chain, &mut self.chain_ids, &self.copies);
        let mut unwritable = false;
        holder.track_targets(slot, &mut |target| {
            unwritable |= target.is_some_and(|target| {
                target_id(chain, target, ids).is_none_or(|id| !copies.contains_key(&id))
            });
        });
        if unwritable {
            return Err(ComposeError::TrackUnwritable(object.id));
        }
        Ok(())
    }

    fn clear(&mut self) {
        self.instance = None;
        self.entries.clear();
        self.copies.clear();
        self.kept = 0;
        self.dropped.clear();
        self.retexts.clear();
        self.added_ids.clear();
        self.added_ranks.clear();
        self.generation = 0;
    }

    fn plan_copies(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        instance: StableId,
        ids: &mut IdSource,
    ) -> Result<(), ComposeError> {
        self.clear();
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
                    .saturating_add(t3dd_base::noise::saturated_u32(blocks + fields));
            }
        }
        let under = |id: Option<StableId>| {
            id.is_some_and(|id| id == instance || self.copies.contains_key(&id))
        };
        // A source missing under the instance: what it would hold is lost by a copy.
        if let Some(missing) = resolution.missing().find(|missing| under(missing.under)) {
            return Err(ComposeError::DocumentNotFound(missing.document));
        }
        // The identity of the object at a rank of the resolution; none for `NONE`, a root.
        let id_at = |rank: u32| resolution.object(rank).map(|parent| parent.id());
        // The objects the document added, found in one look each.
        self.added_ids
            .extend(resolution.added.iter().map(|added| added.id));
        self.added_ranks.extend(
            resolution
                .added
                .iter()
                .filter(|added| added.rank != NONE)
                .map(|added| added.rank),
        );
        // A deferred object of the composition: not projected, not copied. One the document
        // added is moved, not copied: it need not be loaded (amendment 16 point 6).
        for (&deferred, &parent) in resolution.deferred.iter().zip(&resolution.deferred_parents) {
            if under(id_at(parent)) && !self.added_ids.contains(&deferred) {
                return Err(ComposeError::DetachDeferred(deferred));
            }
        }
        // An object added, out of the composition, that waits under an object of it removed
        // or deferred: cut from it, it would come back as a root (amendment 15 point 9). One
        // of the composition follows its parent and does not come back; one under an object
        // the document added, deferred, moves with it (amendment 16 point 12).
        for (&held, place) in resolution.held.iter().zip(&resolution.held_places) {
            let follows = place.outer == Some(origin) || self.added_ids.contains(&place.root);
            if !follows && under(id_at(place.parent)) {
                return Err(ComposeError::DetachHeld(held));
            }
        }
        // An object under a copy that is neither copied nor the document's to move: one a
        // document included adds there (amendment 16 point 6).
        let copied = |id: StableId| self.copies.contains_key(&id);
        for (rank, object) in resolution.objects().enumerate() {
            if copied(object.id()) || !object.parent().is_some_and(copied) {
                continue;
            }
            if !self.added_ranks.contains(&to_u32(rank)) {
                return Err(ComposeError::DetachForeignChild(object.id()));
            }
        }
        // The overrides of the instance that do not apply go with its link: said
        // (amendment 16 points 7 and 12).
        for rank in 0..to_u32(resolution.overrides.len()) {
            let Some(view) = resolution.override_at(rank) else {
                continue;
            };
            let dropped = matches!(
                view.state,
                OverrideState::Orphaned(_) | OverrideState::Superseded
            );
            if dropped && !view.from_variant && view.owner == instance {
                self.dropped.push(rank);
            }
        }
        // The overrides of the other instances of the document that name objects copied:
        // given to the copies (amendment 16 point 5).
        let copies = &self.copies;
        let (retexts, path, depths) = (&mut self.retexts, &mut self.path, &mut self.depths);
        for (rank, entry) in resolution.overrides.iter().enumerate() {
            let written_here = entry.document == 0 && !entry.variant;
            let decoded = matches!(entry.kind, OverrideKind::Field | OverrideKind::AddComponent);
            let owner = resolution
                .objects
                .get(entry.owner as usize)
                .map(|owner| owner.id);
            let outside =
                owner.is_some_and(|owner| owner != instance && !copies.contains_key(&owner));
            if !written_here || !decoded || !outside {
                continue;
            }
            let rank = to_u32(rank);
            let mut names = false;
            resolution.override_names(rank, (path, depths), &mut |id| {
                names |= copies.contains_key(&id);
            });
            if names {
                retexts.push(rank);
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
            .saturating_add(t3dd_base::noise::saturated_u32(unread));
        self.refuse_included_references(resolution, sources)?;
        self.instance = Some(instance);
        self.generation = resolution.generation;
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

    /// The overrides of the instance a detachment takes away with its link without applying
    /// them — orphaned, or replaced by a stronger one (`Superseded`) — by rank among the
    /// overrides of the resolution (`Resolution::override_at`): what the command says
    /// (`scene.detach_dropped_overrides`); the undo gives them back.
    pub fn dropped_overrides(&self) -> &[u32] {
        &self.dropped
    }

    /// Refuses a detachment when a document the document resolved includes names an object
    /// copied, by a value of its own or by an override: that file is not the one the
    /// detachment writes, and its reference would hang (amendment 16 point 12). Every
    /// inclusion is looked at, from the headers, even one whose roots were never walked; the
    /// object named is the first of the copies, in their order (amendment 16 point 13).
    fn refuse_included_references(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
    ) -> Result<(), ComposeError> {
        // The overrides written in an inclusion, of its own instances.
        for rank in 0..to_u32(resolution.overrides.len()) {
            let Some(entry) = resolution.overrides.get(rank as usize) else {
                continue;
            };
            let owner = resolution.objects.get(entry.owner as usize);
            let in_inclusion = entry.document != 0
                && !entry.variant
                && owner.is_some_and(|owner| owner.chain.0 == owner.chain.1);
            if !in_inclusion {
                continue;
            }
            let mut named = None;
            let copies = &self.copies;
            resolution.override_names(rank, (&mut self.path, &mut self.depths), &mut |id| {
                if copies.contains_key(&id) {
                    named = Some(id);
                }
            });
            if let Some(object) = named {
                let document = resolution
                    .documents
                    .get(entry.document as usize)
                    .copied()
                    .unwrap_or(DocumentKey(StableId::from_bits(0)));
                return Err(ComposeError::DetachIncludedReference { document, object });
            }
        }
        // The values of each document included, walked or not: by the index each document
        // keeps, the copies in their order.
        for &key in &resolution.included {
            let Some(document) = sources.document(key) else {
                continue;
            };
            let named = self
                .entries
                .iter()
                .filter_map(|entry| resolution.object(entry.object).map(|object| object.id()))
                .find(|&id| document.refers_to(id));
            if let Some(object) = named {
                return Err(ComposeError::DetachIncludedReference {
                    document: key,
                    object,
                });
            }
        }
        Ok(())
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
    /// The other instances whose overrides were given to the copies, each with its keys of
    /// before: the first `retexted` of the list; and the buffers of these writings.
    retexted_keys: Vec<(StableId, KeysReplaced)>,
    retexted: usize,
    /// The keys of the instance before its tracks were given the copies, and whether they
    /// were; the buffers of these writings: the keys of a copy's tracks (the copies go with
    /// the undo), a chain and the identities of a target.
    track_keys: KeysReplaced,
    tracks_taken: bool,
    copy_track_keys: KeysReplaced,
    chain: Vec<StableId>,
    ids: Vec<StableId>,
    /// The values written again for one instance, end to end, and for each its override
    /// and its range there; the value being written.
    text: String,
    spans: Vec<(u32, (u32, u32), bool)>,
    piece: String,
    /// The objects added already put back by an undo under way.
    moved_back: usize,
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
        self.track_keys.clear();
        self.tracks_taken = false;
        self.tops.clear();
        self.moved.clear();
        self.moved_text.clear();
        self.retargeted.clear();
        self.retexted = 0;
        self.moved_back = 0;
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
    /// the instance and of the other instances, the references of the other objects, the
    /// objects added put back where they were (the last moved first, at a place made for
    /// them), the copies taken away, then their order keys and those renewed given back as
    /// they were, unchecked: a key the file wrote badly never makes the undo fail (amendment
    /// 16 point 8). The document writes the bytes it wrote before.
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
        if self.tracks_taken {
            document.restore_keys(slot, &self.track_keys)?;
            self.tracks_taken = false;
        }
        while self.retexted > 0 {
            if let Some((owner, keys)) = self.retexted_keys.get(self.retexted - 1) {
                let owner = document
                    .find(*owner)
                    .ok_or(ComposeError::ObjectNotFound(*owner))?;
                document.restore_keys(owner, keys)?;
            }
            self.retexted -= 1;
        }
        while let Some(&(from, to)) = self.retargeted.last() {
            document.retarget_references(to, from)?;
            self.retargeted.pop();
        }
        while let Some(&moved) = self
            .moved
            .len()
            .checked_sub(self.moved_back + 1)
            .and_then(|at| self.moved.get(at))
        {
            let object = document
                .find(moved.id)
                .ok_or(ComposeError::ObjectNotFound(moved.id))?;
            let after = moved.after.and_then(|id| document.find(id));
            // A key made for the place: the key of before is given back below, unchecked.
            let placement = document.order_key_for(None, after, &mut self.key)?;
            self.note_renewed(document, placement);
            document.move_object(object, None, after, &self.key)?;
            document.set_written_parent(object, moved.parent)?;
            self.moved_back += 1;
        }
        while let Some(&top) = self.tops.last() {
            if let Some(copy) = document.find(top) {
                document.remove_subtree(copy, types, &mut self.removed)?;
            }
            self.tops.pop();
        }
        // The keys of before, the first one of an object winning: those of the objects put
        // back, then those renewed, in the order renewed; the copies renewed are gone.
        self.order_keys.clear();
        let moved = self
            .moved
            .iter()
            .map(|moved| (moved.id, &self.moved_text, moved.order));
        let renewed = self
            .renewed
            .iter()
            .map(|&(id, range)| (id, &self.renewed_text, range));
        for (id, text, (start, end)) in moved.chain(renewed) {
            let (Some(slot), Some(key)) =
                (document.find(id), text.get(start as usize..end as usize))
            else {
                continue;
            };
            self.order_keys.push(slot, key);
        }
        if !self.order_keys.is_empty() {
            document.restore_order_keys(&self.order_keys)?;
        }
        self.clear();
        Ok(())
    }
}

/// The first identity copied that the text `text` contains, as the format writes one: 16
/// hexadecimal digits, a dash, 16 more — even glued to other digits or dashes, every window
/// of that length whose middle byte is a dash tried, nothing allocated (amendment 16
/// point 15).
fn named_identity(text: &str, copies: &FastMap<StableId, StableId>) -> Option<StableId> {
    /// Fixed (format): the rank of the dash in the text of an identity, its middle.
    const DASH_AT: usize = STABLE_ID_TEXT_BYTES / 2;
    let is_part = |byte: u8| byte.is_ascii_hexdigit() || byte == b'-';
    let bytes = text.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let end = bytes
            .get(start..)
            .and_then(|rest| rest.iter().position(|&byte| !is_part(byte)))
            .map_or(bytes.len(), |length| start + length);
        let mut at = start;
        while at + STABLE_ID_TEXT_BYTES <= end {
            let dash = bytes.get(at + DASH_AT) == Some(&b'-');
            if dash
                && let Some(id) = text
                    .get(at..at + STABLE_ID_TEXT_BYTES)
                    .and_then(|window| StableId::parse(window).ok())
                && copies.contains_key(&id)
            {
                return Some(id);
            }
            at += 1;
        }
        start = end + 1;
    }
    None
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
    /// any change without a plan, with a plan made from another resolution (`Stale`: plan
    /// again), or when the copies would lose something (`kept`); a change refused midway is
    /// given back, and a giving back that fails is said (`scene.detach_revert_failed`).
    pub fn apply(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        undo.clear();
        let instance = self.instance.ok_or(ComposeError::NotPlanned)?;
        // Its ranks are those of the resolution it was made from (amendment 16 point 13).
        if from.resolution.generation != self.generation {
            return Err(ComposeError::Stale(instance));
        }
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
        for added in &from.resolution.added {
            self.move_added(from.resolution, document, added, undo)?;
        }
        for entry in &self.entries {
            let Some(object) = from.resolution.object(entry.object) else {
                continue;
            };
            if document.retarget_references(object.id(), entry.id)? > 0 {
                undo.retargeted.push((object.id(), entry.id));
            }
        }
        // The overrides of one instance come together: written in one go.
        let owner_of = |rank: u32| {
            from.resolution
                .overrides
                .get(rank as usize)
                .map(|entry| entry.owner)
        };
        let mut rest = self.retexts.as_slice();
        while let Some(&first) = rest.first() {
            let owner = owner_of(first);
            let run = rest
                .iter()
                .position(|&rank| owner_of(rank) != owner)
                .unwrap_or(rest.len());
            let (ranks, after) = rest.split_at(run);
            self.retext(from, document, scratch, ranks, undo)?;
            rest = after;
        }
        self.retarget_tracks(from.resolution, document, (instance, slot), undo)?;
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
                    (entry.object, key),
                    from.types,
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

    /// Makes the tracks of the instance, and those its copies of nested instances took from
    /// their origins, target the copies of the objects they target: in their places, the
    /// keys of the instance of before kept for the undo. Refused (`TrackUnwritable`) when a
    /// target names no object copied (amendment 16 point 13).
    fn retarget_tracks(
        &self,
        resolution: &Resolution,
        document: &mut Document,
        (instance, slot): (StableId, ObjectSlot),
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        for entry in &self.entries {
            let Some(object) = resolution.objects.get(entry.object as usize) else {
                continue;
            };
            if !object.instance {
                continue;
            }
            let copy = document
                .find(entry.id)
                .ok_or(ComposeError::ObjectNotFound(entry.id))?;
            // The copies go with the undo: their keys of before need no keeping.
            self.retarget_tracks_of(resolution, document, (copy, entry.object), undo, false)?;
        }
        let rank = resolution
            .find(instance)
            .ok_or(ComposeError::ObjectNotFound(instance))?;
        self.retarget_tracks_of(resolution, document, (slot, rank), undo, true)
    }

    /// Makes the tracks of `slot`, of the object at `rank` of the resolution, an instance,
    /// target the copies; its keys of before kept for the undo when `kept`.
    fn retarget_tracks_of(
        &self,
        resolution: &Resolution,
        document: &mut Document,
        (slot, rank): (ObjectSlot, u32),
        undo: &mut Detached,
        kept: bool,
    ) -> Result<(), ComposeError> {
        let Some(object) = resolution.objects.get(rank as usize) else {
            return Ok(());
        };
        // The chain of its composition: its own, then itself.
        undo.chain.clear();
        undo.chain.extend_from_slice(resolution.chain(object.chain));
        undo.chain.push(object.origin_id);
        let Detached {
            chain,
            ids,
            track_keys,
            copy_track_keys,
            tracks_taken,
            ..
        } = undo;
        let mut copy_of = |target: &str| {
            target_id(chain, target, ids).and_then(|id| self.copies.get(&id).copied())
        };
        let mut unwritable = false;
        document.track_targets(slot, &mut |target| {
            unwritable |= target.is_some_and(|target| copy_of(target).is_none());
        });
        if unwritable {
            return Err(ComposeError::TrackUnwritable(object.id));
        }
        let replaced = if kept { track_keys } else { copy_track_keys };
        let changed = document.retarget_tracks(slot, &mut copy_of, replaced)?;
        if kept {
            *tracks_taken = changed;
        }
        Ok(())
    }

    /// Gives the overrides at `ranks` of the resolution, all of one other instance of the
    /// document, the copies of the objects they name: each value written again from its
    /// decoded value, each in its place, in one writing; the keys of the instance of before
    /// kept for the undo. Refused when a value cannot be written so (amendment 16 point 12).
    fn retext(
        &self,
        from: &DetachSources<'_>,
        document: &mut Document,
        scratch: &mut ValueScratch,
        ranks: &[u32],
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        let resolution = from.resolution;
        let Some(owner) = ranks
            .first()
            .and_then(|&rank| resolution.overrides.get(rank as usize))
            .and_then(|entry| resolution.objects.get(entry.owner as usize))
            .map(|owner| owner.id)
        else {
            return Ok(());
        };
        let slot = document
            .find(owner)
            .ok_or(ComposeError::ObjectNotFound(owner))?;
        undo.text.clear();
        undo.spans.clear();
        let rename = |id: StableId| self.new_id(id).unwrap_or(id);
        for &rank in ranks {
            let Some(entry) = resolution.overrides.get(rank as usize) else {
                continue;
            };
            if !resolution.override_text(rank, from.types, scratch, &rename, &mut undo.piece)? {
                return Err(ComposeError::OverrideUnwritable(owner));
            }
            let start = to_u32(undo.text.len());
            undo.text.push_str(&undo.piece);
            let add = entry.kind == OverrideKind::AddComponent;
            undo.spans
                .push((entry.table, (start, to_u32(undo.text.len())), add));
        }
        if undo.retexted_keys.len() <= undo.retexted {
            undo.retexted_keys.push((owner, KeysReplaced::default()));
        }
        let Detached {
            text,
            spans,
            retexted_keys,
            retexted,
            ..
        } = undo;
        let Some(kept) = retexted_keys.get_mut(*retexted) else {
            return Ok(());
        };
        kept.0 = owner;
        // The overrides come in their order: one look at the next span each.
        // The spans come in the order of their tables: found by halves, the same answer
        // each time it is asked.
        let change = &mut |rank: usize| {
            let rank = u32::try_from(rank).ok()?;
            let at = spans.binary_search_by_key(&rank, |span| span.0).ok()?;
            let &(_, (start, end), add) = spans.get(at)?;
            let value = text.get(start as usize..end as usize)?;
            Some(if add {
                OverrideEdit::Add(value)
            } else {
                OverrideEdit::Value(value)
            })
        };
        document.rewrite_overrides(slot, change, &mut kept.1)?;
        *retexted += 1;
        Ok(())
    }

    /// Moves the object `added`, added by the document under an object of the composition,
    /// under the copy of its parent, after what is placed there already, without loading it
    /// when it is deferred; where it was is noted.
    fn move_added(
        &self,
        resolution: &Resolution,
        document: &mut Document,
        added: &AddedEntry,
        undo: &mut Detached,
    ) -> Result<(), ComposeError> {
        let Some(copy_id) = resolution
            .object(added.parent)
            .and_then(|parent| self.new_id(parent.id()))
        else {
            return Ok(());
        };
        let Some(moved) = document.find(added.id) else {
            return Ok(());
        };
        let copy = document
            .find(copy_id)
            .ok_or(ComposeError::ObjectNotFound(copy_id))?;
        let parent = document
            .written_parent(moved)
            .ok_or(ComposeError::Stale(added.id))?;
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
            id: added.id,
            parent,
            after: before,
            order,
        });
        undo.last.insert(copy_id, moved);
        Ok(())
    }
}
