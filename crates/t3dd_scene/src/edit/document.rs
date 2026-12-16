//! A document open for edition (`EditedDocument`): the document, the types of its world, the
//! buffers of its edits, and the redo stack of its steps. It is the side of the document the
//! generic history reaches (`DocumentAccess`): the history undoes and redoes the steps of the
//! scene on it.

use core::any::Any;
use core::cell::RefCell;
use std::sync::Arc;

use t3dd_base::{FieldPath, IdSource, StableId};
use t3dd_command::{
    ChangeKey, CommandError, DocumentAccess, EditExpectations, GestureId, Revision, UndoEntry,
};
use t3dd_ecs::{ComponentKey, DetachedColumn, FrozenTypes};
use t3dd_reflect::{Reflect, ReflectError, resolve, resolve_mut};

use crate::document::{
    Document, DocumentError, DocumentKey, HeadReplaced, KeysReplaced, LooseReplaced, ObjectSlot,
    OrderKeys, Removed, Replaced, RevertDiff,
};
use crate::edit::changes::{ChangeSet, Edit, IdentityScope, NewObject, WorldValue};
use crate::edit::error::EditError;
use crate::edit::kept::KeptValue;
use crate::edit::plan::{found, plan, revert_changes, writable};
use crate::edit::projection::{Mark, Projection};
use crate::edit::step::{
    Before, GestureGoesOn, KeysRedo, OneOrMore, Place, SceneStep, set_instance,
};
use crate::settings::SceneEditSettings;

/// What the redo of one change needs: the state of the document when its step was undone.
enum After {
    /// A value of a field, or of a whole component.
    Value(KeptValue),
    /// A component, or none.
    Component(Option<KeptValue>),
    /// A name.
    Name(Option<Box<str>>),
    /// An object added, taken away by the undo.
    Subtree(Box<Removed>),
    /// Copies added, taken away by the undo: the last first.
    Subtrees(Vec<Removed>),
    /// The header.
    Head(Box<HeadReplaced>),
    /// The blocks outside any object and the comments that end the file.
    Loose(Box<LooseReplaced>),
}

/// One entry of the redo stack: the step it belongs to, and what it holds.
struct Redo {
    step: u64,
    after: After,
}

/// The gesture whose step the next edit may join.
struct OpenGesture {
    gesture: GestureId,
    step: u64,
}

/// What an edit applied gives to record: nothing, a new step, or the marker of a gesture that
/// goes on.
pub enum Applied {
    /// The edit changed nothing: no step (`unchanged`).
    Unchanged,
    /// A new step, or the old values of new fields a gesture joins to its step.
    Step(Box<SceneStep>),
    /// A gesture wrote again the fields its step holds: nothing to keep.
    GestureGoesOn,
}

impl Applied {
    /// The entry to record in the history (`EditCtx::record_step`); `None` for an edit that
    /// changed nothing. The marker of a gesture has no size: its box allocates nothing.
    pub fn into_entry(self) -> Option<Box<dyn UndoEntry>> {
        match self {
            Self::Unchanged => None,
            Self::Step(step) => Some(step),
            Self::GestureGoesOn => Some(Box::new(GestureGoesOn)),
        }
    }
}

/// The buffers of the edits, kept from one edit to the next.
#[derive(Default)]
struct Work {
    /// One column per type written by a field: the copy of a component being written.
    scratch: Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    /// What a change of a component took away.
    replaced: Replaced,
    /// The text of an order key.
    order: String,
    /// Subtrees removed, their buffers kept for the next.
    removed: Vec<Removed>,
    /// The slots of the sources of a copy.
    slots: Vec<ObjectSlot>,
    /// The keys an override redone takes away: the step keeps those of the edit.
    keys: KeysReplaced,
    /// The header a redo, or identities given again, replace: the step keeps its own.
    head: HeadReplaced,
    /// The blocks outside any object a redo replaces.
    loose: LooseReplaced,
    /// The comparison of the document with its file.
    diff: RevertDiff,
}

/// A scene document open for edition (docs/design/scene.md §3.14, §3.15).
pub struct EditedDocument {
    document: Document,
    types: Arc<FrozenTypes>,
    work: Work,
    redo: Vec<Redo>,
    /// The redo entries the stack reserves room for when it first grows, and grows by.
    redo_block: usize,
    next_step: u64,
    gesture: Option<OpenGesture>,
    /// The keys of the open gesture's step.
    gesture_keys: Vec<ChangeKey>,
    /// What changed since the world of the track last followed: by edits, undos and redos.
    marks: Vec<Mark>,
    /// The buffer of the projection, taken out while the world takes it.
    projection: Projection,
}

impl EditedDocument {
    /// `document`, open for edition with the component types `types` of its world, under the
    /// settings `settings`.
    pub fn new(document: Document, types: Arc<FrozenTypes>, settings: &SceneEditSettings) -> Self {
        let block = usize::try_from(settings.step_arena_block_bytes).unwrap_or(usize::MAX);
        Self {
            document,
            types,
            work: Work::default(),
            redo: Vec::new(),
            redo_block: (block / size_of::<Redo>()).max(1),
            next_step: 1,
            gesture: None,
            gesture_keys: Vec::new(),
            marks: Vec::new(),
            projection: Projection::default(),
        }
    }

    /// The document.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// What `edit` would change, into `changes`: the plan, nothing changed (the dry run).
    ///
    /// # Errors
    ///
    /// What the edit refuses (`plan`).
    pub fn plan(&self, edit: &Edit<'_>, changes: &mut ChangeSet) -> Result<(), EditError> {
        plan(&self.document, &self.types, edit, changes)
    }

    /// Applies `edit`, made by the command `label`, inside the gesture `gesture` when one is
    /// open on this document, the identities of its copies drawn from `ids`; `changes` holds
    /// what it changed. What to record in the history
    /// comes back. All or nothing: a refusal leaves the document as it was.
    ///
    /// # Errors
    ///
    /// What the edit refuses (`plan`), or a value the type of its place does not take.
    pub fn apply(
        &mut self,
        edit: &Edit<'_>,
        label: &'static str,
        gesture: Option<GestureId>,
        ids: &mut IdSource,
        changes: &mut ChangeSet,
    ) -> Result<Applied, EditError> {
        match *edit {
            // The comparison with the file is the plan: made once.
            Edit::RevertTo { file } => {
                let file = file.try_borrow().map_err(|_| EditError::StepLost)?;
                self.document.revert_diff(&file, &mut self.work.diff)?;
                revert_changes(&self.document, &file, &self.work.diff, changes);
            }
            _ => plan(&self.document, &self.types, edit, changes)?,
        }
        if self.unchanged(edit)? {
            return Ok(Applied::Unchanged);
        }
        // The gesture goes on over the fields its step already holds: write, keep nothing.
        let open = self.open_gesture(gesture);
        if let Some(step) = open
            && changes
                .changes()
                .iter()
                .all(|change| self.gesture_keys.contains(&change.key))
            && matches!(edit, Edit::SetField { .. } | Edit::Rename { .. })
        {
            self.document.advance_revision();
            self.redo.clear();
            self.change(edit, false, ids)?;
            self.mark_edit(edit);
            debug_assert!(self.gesture.as_ref().is_some_and(|open| open.step == step));
            return Ok(Applied::GestureGoesOn);
        }
        self.document.advance_revision();
        let parts = match *edit {
            Edit::ImportFromWorld { values } => self.import(values, ids)?,
            Edit::RevertTo { file } => self.revert_to(file, ids)?,
            _ => match self.change(edit, true, ids)? {
                Some(before) => OneOrMore::One([before]),
                None => return Ok(Applied::Unchanged),
            },
        };
        if parts.as_slice().is_empty() {
            return Ok(Applied::Unchanged);
        }
        for before in parts.as_slice() {
            self.mark_before(before, false);
        }
        // A new step drops what could be redone: the history drops those steps too.
        self.redo.clear();
        let joins = match parts.as_slice() {
            [before] => open.filter(|_| before.joins_gesture()),
            _ => None,
        };
        let number = match joins {
            Some(step) => step,
            None => {
                let number = self.next_step;
                self.next_step += 1;
                number
            }
        };
        let keys = match changes.changes() {
            [one] => OneOrMore::One([one.key]),
            more => OneOrMore::More(more.iter().map(|change| change.key).collect()),
        };
        match (gesture, joins) {
            (Some(gesture), None) => {
                self.gesture = Some(OpenGesture {
                    gesture,
                    step: number,
                });
                self.gesture_keys.clear();
                self.gesture_keys.extend_from_slice(keys.as_slice());
            }
            (Some(_), Some(_)) => {
                for key in keys.as_slice() {
                    if !self.gesture_keys.contains(key) {
                        self.gesture_keys.push(*key);
                    }
                }
            }
            (None, _) => self.gesture = None,
        }
        Ok(Applied::Step(Box::new(SceneStep {
            label,
            number,
            joins,
            keys,
            changes: parts,
        })))
    }

    /// The step a gesture `gesture` may join: its own, still applied.
    fn open_gesture(&self, gesture: Option<GestureId>) -> Option<u64> {
        let gesture = gesture?;
        self.gesture
            .as_ref()
            .filter(|open| open.gesture == gesture)
            .map(|open| open.step)
    }

    /// Whether `edit` would leave the document as it is: the same value, the same name, the
    /// same place.
    fn unchanged(&self, edit: &Edit<'_>) -> Result<bool, EditError> {
        let document = &self.document;
        Ok(match *edit {
            Edit::SetField {
                object,
                component,
                field,
                value,
            } => {
                let slot = found(document, object)?;
                let current = document
                    .component(slot, component)
                    .ok_or(EditError::ComponentNotFound(object))?;
                let place = resolve(current, &field)?;
                match (KeptValue::plain(place), KeptValue::plain(value)) {
                    (Some(current), Some(new)) => current == new,
                    _ => false,
                }
            }
            Edit::Rename { object, name } => document.name(found(document, object)?) == name,
            Edit::Move {
                object,
                parent,
                after,
            } => {
                let slot = found(document, object)?;
                let place = self.place_of(slot);
                place.parent == parent && place.after == after
            }
            _ => false,
        })
    }

    /// Where `slot` lies.
    fn place_of(&self, slot: ObjectSlot) -> Place {
        let document = &self.document;
        Place {
            parent: document.parent(slot).and_then(|parent| document.id(parent)),
            after: document
                .sibling_before(slot)
                .and_then(|sibling| document.id(sibling)),
        }
    }

    /// Makes the change of `edit`; with `keep`, gives back what it was before. The plan
    /// passed.
    fn change(
        &mut self,
        edit: &Edit<'_>,
        keep: bool,
        ids: &mut IdSource,
    ) -> Result<Option<Before>, EditError> {
        match *edit {
            Edit::SetField {
                object,
                component,
                field,
                value,
            } => {
                let slot = writable(&self.document, object)?;
                let old = if keep {
                    let current = self
                        .document
                        .component(slot, component)
                        .ok_or(EditError::ComponentNotFound(object))?;
                    Some(KeptValue::of(resolve(current, &field)?)?)
                } else {
                    None
                };
                self.write(slot, object, component, &field, &mut |place| {
                    write_value(place, value)
                })?;
                Ok(old.map(|old| Before::Field {
                    object,
                    component,
                    field,
                    old,
                    replaced: self.take_replaced(),
                }))
            }
            Edit::SetComponent { object, value } => {
                let slot = writable(&self.document, object)?;
                let component = self.types.type_by_name(value.type_desc().stable_name)?;
                let old = self
                    .document
                    .component(slot, component)
                    .map(KeptValue::copied)
                    .transpose()?;
                self.document
                    .set_component(slot, &self.types, value, &mut self.work.replaced)?;
                Ok(Some(Before::Component {
                    object,
                    component,
                    added: old.is_none(),
                    old,
                    replaced: self.take_replaced(),
                }))
            }
            Edit::RemoveComponent { object, component } => {
                let slot = writable(&self.document, object)?;
                let old = self
                    .document
                    .component(slot, component)
                    .map(KeptValue::copied)
                    .transpose()?;
                self.document
                    .remove_component(slot, component, &mut self.work.replaced)?;
                Ok(Some(Before::Component {
                    object,
                    component,
                    old,
                    added: false,
                    replaced: self.take_replaced(),
                }))
            }
            Edit::Rename { object, name } => {
                let slot = writable(&self.document, object)?;
                let old = self.document.name(slot).map(Box::from);
                self.document.set_name(slot, name)?;
                Ok(keep.then_some(Before::Name { object, old }))
            }
            Edit::Move {
                object,
                parent,
                after,
            } => {
                let slot = writable(&self.document, object)?;
                let old = self.place_of(slot);
                let old_order = Box::from(self.document.order(slot).unwrap_or_default());
                let new = Place { parent, after };
                let renewed = self.move_to(slot, new)?;
                Ok(Some(Before::Place {
                    object,
                    old,
                    old_order,
                    new,
                    renewed,
                }))
            }
            Edit::CreateObjects {
                parent,
                after,
                objects: [object],
            } => {
                let place = Place { parent, after };
                let renewed = self.create(object, place)?;
                Ok(Some(Before::Created {
                    object: object.id,
                    place,
                    renewed,
                }))
            }
            Edit::CreateObjects {
                parent,
                after,
                objects,
            } => {
                let place = Place { parent, after };
                let mut renewed = OrderKeys::default();
                let mut tops: Vec<StableId> = Vec::with_capacity(objects.len());
                for object in objects {
                    let at = Place {
                        parent,
                        after: tops.last().copied().or(after),
                    };
                    let made = match self.create(object, at) {
                        Ok(mine) if tops.is_empty() => {
                            renewed = mine;
                            Ok(())
                        }
                        Ok(mine) if mine.is_empty() => Ok(()),
                        // Right after an object just made, whose key lies strictly below the
                        // next: a key always lies between two different keys, so nothing is
                        // renewed. Were it, the step could not give it back: refused.
                        Ok(mine) => {
                            tops.push(object.id);
                            self.document.restore_order_keys(&mine)?;
                            Err(DocumentError::OrderAnchor.into())
                        }
                        Err(error) => Err(error),
                    };
                    if let Err(error) = made {
                        // All or nothing: the ones made go, the keys come back.
                        self.take_away(&tops, &renewed)?;
                        return Err(error);
                    }
                    tops.push(object.id);
                }
                Ok(Some(Before::Added {
                    tops,
                    place,
                    renewed,
                }))
            }
            Edit::CopyObjects {
                sources,
                parent,
                after,
            } => {
                let place = Place { parent, after };
                let tops = self.copy(sources, place, ids)?;
                Ok(Some(Before::Added {
                    tops: tops.0,
                    place,
                    renewed: tops.1,
                }))
            }
            Edit::CreateInstance {
                parent,
                after,
                ref object,
                source,
                variant,
            } => {
                let place = Place { parent, after };
                let renewed = self.create(object, place)?;
                let made = writable(&self.document, object.id).and_then(|slot| {
                    let mut keys = KeysReplaced::default();
                    Ok(self
                        .document
                        .set_instance(slot, Some(source), variant, &mut keys)?)
                });
                if let Err(error) = made {
                    self.take_away(&[object.id], &renewed)?;
                    return Err(error);
                }
                Ok(Some(Before::Created {
                    object: object.id,
                    place,
                    renewed,
                }))
            }
            Edit::SetInstance {
                object,
                source,
                variant,
            } => {
                let slot = writable(&self.document, object)?;
                let mut keys = Box::<KeysReplaced>::default();
                set_instance(&mut self.document, slot, source, variant, &mut keys)?;
                Ok(KeysRedo::of(edit).map(|redo| Before::Keys {
                    object,
                    keys,
                    redo: Box::new(redo),
                }))
            }
            Edit::SetOverride {
                object,
                target,
                component,
                field,
                change,
            } => {
                let slot = writable(&self.document, object)?;
                let mut keys = Box::<KeysReplaced>::default();
                self.document
                    .set_override(slot, target, component, field, change, &mut keys)?;
                Ok(KeysRedo::of(edit).map(|redo| Before::Keys {
                    object,
                    keys,
                    redo: Box::new(redo),
                }))
            }
            Edit::RemoveOverride { object, selector } => {
                let slot = writable(&self.document, object)?;
                let mut keys = Box::<KeysReplaced>::default();
                self.document.remove_override(slot, selector, &mut keys)?;
                if keys.removed() == 0 {
                    // Nothing named: nothing changed, no step.
                    return Ok(None);
                }
                Ok(KeysRedo::of(edit).map(|redo| Before::Keys {
                    object,
                    keys,
                    redo: Box::new(redo),
                }))
            }
            // Several changes: made by `import` and `revert_to`, never one.
            Edit::ImportFromWorld { .. } | Edit::RevertTo { .. } => Ok(None),
            Edit::SetInclude {
                document,
                hint,
                present,
            } => {
                let mut head = Box::<HeadReplaced>::default();
                let changed = self
                    .document
                    .set_include(document, hint, present, &mut head)?;
                Ok(changed.then_some(Before::Head(head)))
            }
            Edit::SetSetting { name, value } => {
                let mut head = Box::<HeadReplaced>::default();
                let changed = self.document.set_scene_setting(name, value, &mut head)?;
                Ok(changed.then_some(Before::Head(head)))
            }
            Edit::SetIdentity {
                scope: IdentityScope::Document,
            } => {
                // Drawn in the order the plan counts them: the document's, then the objects'.
                let document = self.document.key().map(|_| DocumentKey(ids.next()));
                let mut pairs = Vec::new();
                self.document.fresh_identities(ids, &mut pairs);
                let mut head = Box::<HeadReplaced>::default();
                if let Err(error) =
                    self.document
                        .reidentify(&pairs, document, &mut self.work.keys, &mut head)
                {
                    // All or nothing: the identities given come back (the header is named
                    // last, never before a refusal).
                    let back = swapped(&pairs);
                    self.document
                        .reidentify(&back, None, &mut self.work.keys, &mut head)?;
                    return Err(error.into());
                }
                Ok(Some(Before::Identities {
                    pairs: pairs.into_boxed_slice(),
                    document,
                    head: document.map(|_| head),
                }))
            }
            Edit::SetIdentity {
                scope: IdentityScope::Occurrence { object, occurrence },
            } => {
                let new = ids.next();
                self.document
                    .reidentify_occurrence(object, occurrence, new)?;
                Ok(Some(Before::Occurrence {
                    id: object,
                    occurrence,
                    new,
                }))
            }
            Edit::DestroyObject { object } => {
                let slot = writable(&self.document, object)?;
                let mut removed = self.work.removed.pop().unwrap_or_default();
                if let Err(error) = self
                    .document
                    .remove_subtree(slot, &self.types, &mut removed)
                {
                    self.work.removed.push(removed);
                    return Err(error.into());
                }
                Ok(Some(Before::Removed {
                    removed: Box::new(removed),
                }))
            }
        }
    }

    /// Gives each object of `values` its component: the changes of one step, the state of
    /// before of each. All or nothing: a refusal gives back what the others changed.
    fn import(
        &mut self,
        values: &[WorldValue<'_>],
        ids: &mut IdSource,
    ) -> Result<OneOrMore<Before>, EditError> {
        let mut parts = Vec::with_capacity(values.len());
        for value in values {
            let set = Edit::SetComponent {
                object: value.object,
                value: value.value,
            };
            match self.change(&set, true, ids) {
                Ok(Some(before)) => parts.push(before),
                Ok(None) => {}
                Err(error) => {
                    for before in parts.iter().rev() {
                        self.undo_change(before)?;
                    }
                    return Err(error);
                }
            }
        }
        Ok(OneOrMore::More(parts))
    }

    /// Comes back to the content of `file`, compared already (`work.diff`): the objects that go
    /// first, then those the file brings, parents first, then its header and its blocks
    /// outside any object; the changes of one step, the state of before of each. All or
    /// nothing: a refusal gives back what the others changed (the file is spent).
    fn revert_to(
        &mut self,
        file: &RefCell<Document>,
        ids: &mut IdSource,
    ) -> Result<OneOrMore<Before>, EditError> {
        let mut file = file.try_borrow_mut().map_err(|_| EditError::StepLost)?;
        let diff = core::mem::take(&mut self.work.diff);
        let mut parts = Vec::with_capacity(diff.going().len() + diff.changed().len() + 2);
        let done = self.revert_parts(&mut file, &diff, &mut parts, ids);
        self.work.diff = diff;
        if let Err(error) = done {
            for before in parts.iter().rev() {
                self.undo_change(before)?;
            }
            return Err(error);
        }
        Ok(OneOrMore::More(parts))
    }

    /// The changes of `revert_to`, each into `parts` once made.
    fn revert_parts(
        &mut self,
        file: &mut Document,
        diff: &RevertDiff,
        parts: &mut Vec<Before>,
        ids: &mut IdSource,
    ) -> Result<(), EditError> {
        for &object in diff.going() {
            // Gone already with an ancestor that went before it.
            if self.document.find(object).is_none() {
                continue;
            }
            let destroy = Edit::DestroyObject { object };
            if let Some(before) = self.change(&destroy, true, ids)? {
                parts.push(before);
            }
        }
        for &object in diff.changed() {
            let mut removed = self.work.removed.pop().unwrap_or_default();
            let brought = self
                .document
                .take_subtree_of(file, object, &self.types, &mut removed);
            removed.clear();
            self.work.removed.push(removed);
            brought?;
            parts.push(Before::Brought { object });
        }
        if diff.head() {
            let mut head = Box::<HeadReplaced>::default();
            self.document.take_head_of(file, &mut head);
            parts.push(Before::Head(head));
        }
        if diff.loose() {
            let mut loose = Box::<LooseReplaced>::default();
            self.document.take_loose_of(file, &mut loose);
            parts.push(Before::Loose(loose));
        }
        Ok(())
    }

    /// The things a change of a component took away, moved out of the buffer when there are
    /// some (the buffer then grows again at the next such change), an empty one otherwise.
    fn take_replaced(&mut self) -> Replaced {
        if self.work.replaced.is_empty() {
            Replaced::default()
        } else {
            core::mem::take(&mut self.work.replaced)
        }
    }

    /// Writes into the field `field` of the component `component` of `slot` by `put`, through
    /// a copy of the component: the document takes the copy whole, its bounds checked, or
    /// nothing changes. What the write took away is in `work.replaced`.
    fn write(
        &mut self,
        slot: ObjectSlot,
        object: StableId,
        component: ComponentKey,
        field: &FieldPath,
        put: &mut dyn FnMut(&mut dyn Reflect) -> Result<(), ReflectError>,
    ) -> Result<(), EditError> {
        let Self {
            document,
            types,
            work,
            ..
        } = self;
        let rank = match work.scratch.iter().position(|(key, _)| *key == component) {
            Some(rank) => rank,
            None => {
                work.scratch
                    .push((component, types.decl(component)?.detached()));
                work.scratch.len() - 1
            }
        };
        let column = &mut work.scratch[rank].1;
        column.clear();
        let current = document
            .component(slot, component)
            .ok_or(EditError::ComponentNotFound(object))?;
        let row = column.push_reflected(current)?;
        let written = column
            .row_mut(row)
            .ok_or(EditError::ComponentNotFound(object))
            .and_then(|copy| Ok(put(resolve_mut(copy, field)?)?));
        let done = written.and_then(|()| {
            let copy = column
                .row(row)
                .ok_or(EditError::ComponentNotFound(object))?;
            Ok(document.set_component(slot, types, copy, &mut work.replaced)?)
        });
        column.clear();
        done
    }

    /// Moves `slot` to `place`, with an order key made for it: the keys of the siblings it
    /// renewed come back.
    fn move_to(&mut self, slot: ObjectSlot, place: Place) -> Result<OrderKeys, EditError> {
        let (parent, after) = self.slots_of(place)?;
        let renewed = self.order_key(parent, after)?;
        if let Err(error) = self
            .document
            .move_object(slot, parent, after, &self.work.order)
        {
            self.document.restore_order_keys(&renewed)?;
            return Err(error.into());
        }
        Ok(renewed)
    }

    /// Adds `object` at `place`: the order keys of the siblings renewed to make room come
    /// back. All or nothing.
    fn create(&mut self, object: &NewObject<'_>, place: Place) -> Result<OrderKeys, EditError> {
        let (parent, after) = self.slots_of(place)?;
        let mine = self.order_key(parent, after)?;
        let made =
            self.document
                .insert_object(object.id, parent, after, object.name, &self.work.order);
        let slot = match made {
            Ok(slot) => slot,
            Err(error) => {
                self.document.restore_order_keys(&mine)?;
                return Err(error.into());
            }
        };
        for value in object.components {
            if let Err(error) =
                self.document
                    .set_component(slot, &self.types, *value, &mut self.work.replaced)
            {
                let mut removed = self.work.removed.pop().unwrap_or_default();
                let undone = self
                    .document
                    .remove_subtree(slot, &self.types, &mut removed);
                removed.clear();
                self.work.removed.push(removed);
                undone?;
                self.document.restore_order_keys(&mine)?;
                return Err(error.into());
            }
        }
        Ok(mine)
    }

    /// Takes away the objects added `tops`, with what lies under them, after giving the
    /// siblings their order keys of before: the undo of an addition.
    fn take_away(
        &mut self,
        tops: &[StableId],
        renewed: &OrderKeys,
    ) -> Result<Vec<Removed>, EditError> {
        // The keys first: a key renewed may be one of an object added.
        self.document.restore_order_keys(renewed)?;
        let mut subtrees = Vec::with_capacity(tops.len());
        for &top in tops.iter().rev() {
            let slot = writable(&self.document, top)?;
            let mut removed = Removed::default();
            self.document
                .remove_subtree(slot, &self.types, &mut removed)?;
            subtrees.push(removed);
        }
        Ok(subtrees)
    }

    /// Copies `sources` to `place`, identities drawn from `ids`: the top of each copy, in order,
    /// and the order keys of the siblings renewed to make room. All or nothing.
    fn copy(
        &mut self,
        sources: &[StableId],
        place: Place,
        ids: &mut IdSource,
    ) -> Result<(Vec<StableId>, OrderKeys), EditError> {
        let (parent, after) = self.slots_of(place)?;
        let mut slots = core::mem::take(&mut self.work.slots);
        slots.clear();
        let found_all = sources.iter().try_for_each(|&source| {
            slots.push(found(&self.document, source)?);
            Ok::<(), EditError>(())
        });
        let renewed = found_all.and_then(|()| self.order_key(parent, after));
        let mut copies = Vec::with_capacity(sources.len());
        let copied = renewed.and_then(|renewed| {
            match self
                .document
                .copy_subtrees(&slots, parent, after, &self.types, ids, &mut copies)
            {
                Ok(()) => Ok(renewed),
                Err(error) => {
                    self.document.restore_order_keys(&renewed)?;
                    Err(error.into())
                }
            }
        });
        self.work.slots = slots;
        let renewed = copied?;
        let tops = copies
            .iter()
            .filter_map(|slot| self.document.id(*slot))
            .collect();
        Ok((tops, renewed))
    }

    /// The slots of the parent and the sibling of `place`.
    fn slots_of(
        &self,
        place: Place,
    ) -> Result<(Option<ObjectSlot>, Option<ObjectSlot>), EditError> {
        let parent = place
            .parent
            .map(|parent| found(&self.document, parent))
            .transpose()?;
        let after = place
            .after
            .map(|after| found(&self.document, after))
            .transpose()?;
        Ok((parent, after))
    }

    /// Makes in `work.order` an order key for a new child of `parent` right after `after`;
    /// the former keys of the siblings it renewed come back, to give back on undo.
    fn order_key(
        &mut self,
        parent: Option<ObjectSlot>,
        after: Option<ObjectSlot>,
    ) -> Result<OrderKeys, EditError> {
        let mut order = core::mem::take(&mut self.work.order);
        let made = self.document.order_key_for(parent, after, &mut order);
        self.work.order = order;
        made?;
        let mut renewed = OrderKeys::default();
        for (slot, key) in self.document.renewed_order_keys() {
            renewed.push(slot, key);
        }
        Ok(renewed)
    }

    // ---- what the world follows ----

    /// Marks what `edit`, applied inside a gesture that goes on, changed: a field or a name.
    fn mark_edit(&mut self, edit: &Edit<'_>) {
        match *edit {
            Edit::SetField {
                object, component, ..
            } => self.mark(Mark::Component { object, component }),
            Edit::Rename { object, .. } => self.mark(Mark::Name(object)),
            _ => {}
        }
    }

    /// Marks what undoing (`undone`) or redoing `before` changed.
    fn mark_before(&mut self, before: &Before, undone: bool) {
        let mark = match before {
            Before::Field {
                object, component, ..
            }
            | Before::Component {
                object, component, ..
            } => Mark::Component {
                object: *object,
                component: *component,
            },
            Before::Name { object, .. } => Mark::Name(*object),
            Before::Place { object, .. } => Mark::Parent(*object),
            Before::Keys { object, .. } => Mark::Composition(*object),
            Before::Created { object, .. } if undone => Mark::Removed(*object),
            Before::Created { object, .. } => Mark::Created(*object),
            Before::Removed { removed } => {
                let Some(object) = removed.ids().next() else {
                    return;
                };
                if undone {
                    Mark::Created(object)
                } else {
                    Mark::Removed(object)
                }
            }
            Before::Added { tops, .. } => {
                for &top in tops {
                    self.mark(if undone {
                        Mark::Removed(top)
                    } else {
                        Mark::Created(top)
                    });
                }
                return;
            }
            Before::Brought { object } | Before::Occurrence { new: object, .. } => {
                if undone {
                    Mark::Removed(*object)
                } else {
                    Mark::Created(*object)
                }
            }
            Before::Head(_) | Before::Identities { .. } => Mark::Document,
            // Blocks kept outside any object: nothing of the world.
            Before::Loose(_) => return,
        };
        self.mark(mark);
    }

    /// Adds `mark`, unless it repeats the last one: a gesture over one field marks it once.
    fn mark(&mut self, mark: Mark) {
        if self.marks.last() != Some(&mark) {
            self.marks.push(mark);
        }
    }

    /// The buffer of the projection, taken out of the document: what the edit under way
    /// changes goes into its change set.
    pub(crate) fn take_projection(&mut self) -> Projection {
        core::mem::take(&mut self.projection)
    }

    /// Copies into `projection` what changed since the world last followed.
    pub(crate) fn fill_projection(&mut self, projection: &mut Projection) -> Result<(), EditError> {
        projection.fill(&self.document, &self.types, &mut self.marks)
    }

    /// Gives the buffer of the projection back, emptied.
    pub(crate) fn put_projection(&mut self, projection: Projection) {
        self.projection = projection;
    }

    // ---- undo and redo ----

    /// Undoes `step`: each change, the last first, gives back what it was, and what it was
    /// after goes to the redo stack.
    pub(crate) fn revert(&mut self, step: &SceneStep) -> Result<(), EditError> {
        self.document.advance_revision();
        for before in step.changes().iter().rev() {
            let after = self.undo_change(before)?;
            self.mark_before(before, true);
            if let Some(after) = after {
                if self.redo.capacity() == self.redo.len() {
                    self.redo.reserve(self.redo_block);
                }
                self.redo.push(Redo {
                    step: step.number,
                    after,
                });
            }
        }
        if self
            .gesture
            .as_ref()
            .is_some_and(|open| open.step == step.number)
        {
            self.gesture = None;
        }
        Ok(())
    }

    /// Redoes `step`, from the redo stack: each change, the first first.
    pub(crate) fn reapply(&mut self, step: &SceneStep) -> Result<(), EditError> {
        self.document.advance_revision();
        for before in step.changes() {
            self.redo_change(step.number, before)?;
            self.mark_before(before, false);
        }
        Ok(())
    }

    /// Gives back what `before` was; what it was after, when the redo needs it.
    fn undo_change(&mut self, before: &Before) -> Result<Option<After>, EditError> {
        match before {
            Before::Field {
                object,
                component,
                field,
                old,
                replaced,
            } => {
                let slot = writable(&self.document, *object)?;
                let current = self
                    .document
                    .component(slot, *component)
                    .ok_or(EditError::ComponentNotFound(*object))?;
                let after = KeptValue::of(resolve(current, field)?)?;
                self.write(slot, *object, *component, field, &mut |place| {
                    old.put(place)
                })?;
                if !replaced.is_empty() {
                    self.document.restore_component(slot, replaced)?;
                }
                Ok(Some(After::Value(after)))
            }
            Before::Component {
                object,
                component,
                old,
                added,
                replaced,
            } => {
                let slot = writable(&self.document, *object)?;
                let after = self
                    .document
                    .component(slot, *component)
                    .map(KeptValue::copied)
                    .transpose()?;
                self.put_component(slot, *component, old.as_ref())?;
                if !replaced.is_empty() {
                    self.document.restore_component(slot, replaced)?;
                }
                debug_assert_eq!(*added, old.is_none());
                Ok(Some(After::Component(after)))
            }
            Before::Name { object, old } => {
                let slot = writable(&self.document, *object)?;
                let after = self.document.name(slot).map(Box::from);
                self.document.set_name(slot, old.as_deref())?;
                Ok(Some(After::Name(after)))
            }
            Before::Place {
                object,
                old,
                old_order,
                renewed,
                ..
            } => {
                let slot = writable(&self.document, *object)?;
                let (parent, after) = self.slots_of(*old)?;
                self.document.move_object(slot, parent, after, old_order)?;
                self.document.restore_order_keys(renewed)?;
                Ok(None)
            }
            Before::Created {
                object, renewed, ..
            } => {
                let slot = writable(&self.document, *object)?;
                let mut removed = self.work.removed.pop().unwrap_or_default();
                if let Err(error) = self
                    .document
                    .remove_subtree(slot, &self.types, &mut removed)
                {
                    self.work.removed.push(removed);
                    return Err(error.into());
                }
                self.document.restore_order_keys(renewed)?;
                Ok(Some(After::Subtree(Box::new(removed))))
            }
            Before::Added { tops, renewed, .. } => {
                let subtrees = self.take_away(tops, renewed)?;
                Ok(Some(After::Subtrees(subtrees)))
            }
            Before::Removed { removed } => {
                let after = removed
                    .after()
                    .map(|after| found(&self.document, after))
                    .transpose()?;
                self.document.restore_subtree(removed, after, &self.types)?;
                Ok(None)
            }
            Before::Keys { object, keys, .. } => {
                let slot = writable(&self.document, *object)?;
                self.document.restore_keys(slot, keys)?;
                Ok(None)
            }
            Before::Head(head) => {
                let mut after = Box::<HeadReplaced>::default();
                self.document.restore_head(head, &mut after);
                Ok(Some(After::Head(after)))
            }
            Before::Loose(loose) => {
                let mut after = Box::<LooseReplaced>::default();
                self.document.restore_loose(loose, &mut after);
                Ok(Some(After::Loose(after)))
            }
            Before::Identities { pairs, head, .. } => {
                let back = swapped(pairs);
                self.document
                    .reidentify(&back, None, &mut self.work.keys, &mut self.work.head)?;
                if let Some(head) = head {
                    self.document.restore_head(head, &mut self.work.head);
                }
                Ok(None)
            }
            Before::Occurrence { id, new, .. } => {
                self.document.restore_occurrence(*new, *id)?;
                Ok(None)
            }
            Before::Brought { object } => {
                let slot = writable(&self.document, *object)?;
                let mut removed = self.work.removed.pop().unwrap_or_default();
                if let Err(error) = self
                    .document
                    .remove_subtree(slot, &self.types, &mut removed)
                {
                    self.work.removed.push(removed);
                    return Err(error.into());
                }
                Ok(Some(After::Subtree(Box::new(removed))))
            }
        }
    }

    /// Redoes `before`, a change of the step `number`.
    fn redo_change(&mut self, number: u64, before: &Before) -> Result<(), EditError> {
        match before {
            Before::Field {
                object,
                component,
                field,
                ..
            } => {
                let After::Value(after) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                let slot = writable(&self.document, *object)?;
                self.write(slot, *object, *component, field, &mut |place| {
                    after.put(place)
                })?;
            }
            Before::Component {
                object, component, ..
            } => {
                let After::Component(after) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                let slot = writable(&self.document, *object)?;
                self.put_component(slot, *component, after.as_ref())?;
            }
            Before::Name { object, .. } => {
                let After::Name(after) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                let slot = writable(&self.document, *object)?;
                self.document.set_name(slot, after.as_deref())?;
            }
            Before::Place { object, new, .. } => {
                let slot = writable(&self.document, *object)?;
                self.move_to(slot, *new)?;
            }
            Before::Created { place, .. } => {
                let After::Subtree(removed) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                let (parent, after) = self.slots_of(*place)?;
                // The siblings take the keys the edit gave them, the same again.
                let renewed = self.order_key(parent, after)?;
                let restored = self.document.restore_subtree(&removed, after, &self.types);
                self.work.removed.push(*removed);
                if let Err(error) = restored {
                    self.document.restore_order_keys(&renewed)?;
                    return Err(error.into());
                }
            }
            Before::Added { place, .. } => {
                let After::Subtrees(mut subtrees) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                let (parent, after) = self.slots_of(*place)?;
                // The siblings take the keys the edit gave them, the same again; the copies
                // come back the first first, each after the one before it.
                self.order_key(parent, after)?;
                while let Some(removed) = subtrees.pop() {
                    let after = removed
                        .after()
                        .map(|after| found(&self.document, after))
                        .transpose()?;
                    self.document
                        .restore_subtree(&removed, after, &self.types)?;
                }
            }
            Before::Keys { object, redo, .. } => {
                let slot = writable(&self.document, *object)?;
                redo.apply(&mut self.document, slot, &mut self.work.keys)?;
            }
            Before::Head(_) => {
                let After::Head(after) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                self.document.restore_head(&after, &mut self.work.head);
            }
            Before::Loose(_) => {
                let After::Loose(after) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                self.document.restore_loose(&after, &mut self.work.loose);
            }
            Before::Identities {
                pairs, document, ..
            } => {
                self.document.reidentify(
                    pairs,
                    *document,
                    &mut self.work.keys,
                    &mut self.work.head,
                )?;
            }
            Before::Occurrence {
                id,
                occurrence,
                new,
            } => {
                self.document
                    .reidentify_occurrence(*id, *occurrence, *new)?;
            }
            Before::Brought { .. } => {
                let After::Subtree(removed) = self.pop_redo(number)? else {
                    return Err(EditError::StepLost);
                };
                let after = removed
                    .after()
                    .map(|after| found(&self.document, after))
                    .transpose();
                let restored = after.and_then(|after| {
                    Ok(self
                        .document
                        .restore_subtree(&removed, after, &self.types)?)
                });
                self.work.removed.push(*removed);
                restored?;
            }
            Before::Removed { removed } => {
                let id = removed.ids().next().ok_or(EditError::StepLost)?;
                let slot = writable(&self.document, id)?;
                let mut again = self.work.removed.pop().unwrap_or_default();
                let done = self.document.remove_subtree(slot, &self.types, &mut again);
                again.clear();
                self.work.removed.push(again);
                done?;
            }
        }
        Ok(())
    }

    /// The last entry of the redo stack, which must belong to the step `number`: entries of
    /// steps the history dropped since (a clear) lie under the entries of the steps undone
    /// after them, never above.
    fn pop_redo(&mut self, number: u64) -> Result<After, EditError> {
        match self.redo.pop() {
            Some(redo) if redo.step == number => Ok(redo.after),
            _ => Err(EditError::StepLost),
        }
    }

    /// Gives `slot` the component `value` (`None`: no such component).
    fn put_component(
        &mut self,
        slot: ObjectSlot,
        component: ComponentKey,
        value: Option<&KeptValue>,
    ) -> Result<(), EditError> {
        match value {
            Some(value) => {
                let value = value.reflect().ok_or(EditError::StepLost)?;
                self.document
                    .set_component(slot, &self.types, value, &mut self.work.replaced)?;
            }
            None => {
                self.document
                    .remove_component(slot, component, &mut self.work.replaced)?;
            }
        }
        Ok(())
    }
}

/// The pairs of identities `pairs` (from, to) the other way: what gives them back.
fn swapped(pairs: &[(StableId, StableId)]) -> Vec<(StableId, StableId)> {
    pairs.iter().map(|&(from, to)| (to, from)).collect()
}

/// Writes `value` into `place`: by `set_from` for a scalar or a value of the type that carries
/// its kind, by a copy through the reflection for a composite.
fn write_value(place: &mut dyn Reflect, value: &dyn Reflect) -> Result<(), ReflectError> {
    if place.type_desc().same_type(value.type_desc()) {
        t3dd_reflect::copy_value(place, value)
    } else {
        place.set_from(value)
    }
}

impl DocumentAccess for EditedDocument {
    fn revision(&self) -> Revision {
        self.document.revision()
    }

    fn check_expectations(&self, expect: &EditExpectations) -> Result<(), CommandError> {
        let revision = self.document.revision();
        if expect.revision.is_some_and(|expected| expected != revision) {
            return Err(CommandError::new(
                t3dd_command::codes::CONFLICT,
                t3dd_base::message!(
                    "the document is at revision {revision}, not the one expected",
                    revision = revision.0;
                    hint_command = "history.list"
                ),
            ));
        }
        for &(object, expected) in &expect.objects {
            let current = self
                .document
                .find(object)
                .and_then(|slot| self.document.object_revision(slot));
            if current != Some(expected) {
                return Err(CommandError::new(
                    t3dd_command::codes::CONFLICT,
                    t3dd_base::message!(
                        "the object {object} changed since the revision expected",
                        object = object;
                        hint_command = "scene.object.get"
                    ),
                ));
            }
        }
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
