//! A document open for edition (`EditedDocument`): the document, the types of its world, the
//! buffers of its edits, and the redo stack of its steps. It is the side of the document the
//! generic history reaches (`DocumentAccess`): the history undoes and redoes the steps of the
//! scene on it.

use core::any::Any;
use core::cell::RefCell;
use std::sync::Arc;

use t3dd_base::{FieldPath, IdSource, StableId};
use t3dd_collections::BoundedQueue;
use t3dd_command::{
    BatchMoment, ChangeKey, CommandError, DocumentAccess, EditExpectations, GestureId, Revision,
    UndoEntry,
};
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes};
use t3dd_reflect::{Reflect, ReflectError};

use crate::document::{
    Document, DocumentError, DocumentKey, HeadReplaced, KeysReplaced, LooseReplaced, ObjectSlot,
    OrderKeys, Removed, Replaced, RevertDiff,
};
use crate::edit::changes::{ChangeKind, ChangeSet, Edit, IdentityScope, NewObject, WorldValue};
use crate::edit::error::EditError;
use crate::edit::kept::KeptValue;
use crate::edit::plan::{Shown, found, plan_as, revert_changes, writable};
use crate::edit::projection::{Mark, Projection};
use crate::edit::step::{
    Before, GestureGoesOn, OneOrMore, Place, Renewed, SceneStep, give_back_removed, set_instance,
};
use crate::settings::SceneEditSettings;

/// The refusal `error` of an edit, once its rollback `undone` is done: the refusal when the
/// rollback gave everything back; `HalfDone` when it was refused too, the document as far as it
/// got (never a refusal said as if nothing had changed).
fn rolled_back<T>(error: impl Into<EditError>, undone: Result<T, EditError>) -> EditError {
    match undone {
        Ok(_) => error.into(),
        Err(_) => EditError::HalfDone,
    }
}

/// What the redo of one change needs: the state of the document when its step was undone.
enum After {
    /// A value of a field, or of a whole component.
    Value(KeptValue),
    /// A component, or none.
    Component(Option<KeptValue>),
    /// A name.
    Name(Option<Box<str>>),
    /// Where a moved object was: the last place of a gesture that went on over its move.
    Place(Place),
    /// An object added, taken away by the undo.
    Subtree(Box<Removed>),
    /// Copies added, taken away by the undo: the last first.
    Subtrees(Vec<Removed>),
    /// The keys of composition of an instance.
    Keys(Box<KeysReplaced>),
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

/// What could be redone before the batch all or nothing under way, which its rollback gives back.
#[derive(Default)]
enum BeforeBatch {
    /// No batch all or nothing is under way.
    #[default]
    None,
    /// The batch changed nothing in the document yet: the redo stack is the one of before it.
    Untouched,
    /// The redo stack of before the first edit of the batch.
    Kept(Vec<Redo>),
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
    /// What a change of a component took away.
    replaced: Replaced,
    /// The text of an order key.
    order: String,
    /// The order key of an object a gesture moves again, read before the move.
    old_order: String,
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
    /// The order keys an undo gives back, by slot.
    keys_back: OrderKeys,
}

/// A scene document open for edition (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14, §3.15).
pub struct EditedDocument {
    document: Document,
    types: Arc<FrozenTypes>,
    work: Work,
    redo: Vec<Redo>,
    /// The redo stack a batch all or nothing under way set aside.
    before_batch: BeforeBatch,
    /// The redo entries the stack reserves room for when it first grows, and grows by.
    redo_block: usize,
    next_step: u64,
    gesture: Option<OpenGesture>,
    /// The keys of the open gesture's step.
    gesture_keys: Vec<(ChangeKey, ChangeKind)>,
    /// The key of the last change the open gesture's step took: a move goes on over its key only
    /// when it is that one, so that its place is undone first and redone last, after what
    /// came between.
    gesture_last: Option<(ChangeKey, ChangeKind)>,
    /// The settings of the edits it follows (`scene.edit.*`), taken again at an edit when they
    /// change (`follow_settings`).
    settings: SceneEditSettings,
    /// What changed since the world of the track last followed: by edits, undos and redos.
    marks: Vec<Mark>,
    /// The buffer of the projection, taken out while the world takes it.
    projection: Projection,
    /// The buffers of a subtree removed, kept for the next removal: given back by the edits,
    /// by the redo stack when it is dropped, and by a step the history drops
    /// (`006-editions-annulation-et-reglages-de-scene.md` A29.10).
    /// Lock-free, since a step is dropped where the history lies.
    reserve: Arc<BoundedQueue<Removed>>,
}

/// The entries of the redo stack a growth reserves: `scene.edit.step_arena_block_bytes` of
/// them, one at the least.
fn redo_block_of(settings: &SceneEditSettings) -> usize {
    let block = usize::try_from(settings.step_arena_block_bytes).unwrap_or(usize::MAX);
    (block / size_of::<Redo>()).max(1)
}

/// Fixed (structure): the buffers of a subtree removed the reserve keeps: one is enough, since
/// each one drawn is given back or kept by a step before the next is drawn.
const RESERVED_REMOVALS: core::num::NonZeroUsize = core::num::NonZeroUsize::MIN;

/// Fixed (structure): the parts of a going back to a file past those of its objects: the head
/// of the document and its loose blocks, one each at most.
const WHOLE_PARTS: usize = 2;

impl EditedDocument {
    /// `document`, open for edition with the component types `types` of its world, under the
    /// settings `settings`.
    pub fn new(document: Document, types: Arc<FrozenTypes>, settings: &SceneEditSettings) -> Self {
        Self {
            document,
            types,
            work: Work::default(),
            redo: Vec::new(),
            before_batch: BeforeBatch::None,
            redo_block: redo_block_of(settings),
            next_step: 1,
            gesture: None,
            gesture_keys: Vec::new(),
            gesture_last: None,
            settings: settings.clone(),
            marks: Vec::new(),
            projection: Projection::new(settings.projection_kept_rows),
            reserve: Arc::new(BoundedQueue::new(RESERVED_REMOVALS)),
        }
    }

    /// The document.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The settings of the edits it follows.
    pub fn edit_settings(&self) -> &SceneEditSettings {
        &self.settings
    }

    /// Takes `settings`, the settings of the edits as the registry resolved them, when they
    /// differ from those it follows: the grain of its redo stack and the rows its projection
    /// keeps, for their next growth and their next use; the bytes a copy keeps, for the next
    /// write. Called at the boundary of the edit track, at each edit (`edit_in_track`); a
    /// comparison of three numbers when nothing changed.
    pub fn follow_settings(&mut self, settings: &SceneEditSettings) {
        if self.settings == *settings {
            return;
        }
        self.redo_block = redo_block_of(settings);
        self.projection.set_kept_rows(settings.projection_kept_rows);
        self.settings.clone_from(settings);
    }

    /// What `edit` would change, into `changes`: the plan, nothing changed (the dry run). The
    /// comparison with the file of a coming back to it fills the buffers of the document,
    /// warm from one to the next.
    ///
    /// # Errors
    ///
    /// What the edit refuses (`plan`).
    pub fn plan(&mut self, edit: &Edit<'_>, changes: &mut ChangeSet) -> Result<(), EditError> {
        self.planned(edit, changes, Shown::Yes)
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
        self.planned(edit, changes, Shown::No)?;
        self.apply_planned(edit, label, gesture, ids, changes)
    }

    /// The plan of `edit` into `changes`, made to be shown or not (`Shown`): the comparison
    /// with the file of a coming back to it is kept for the application that follows.
    pub(crate) fn planned(
        &mut self,
        edit: &Edit<'_>,
        changes: &mut ChangeSet,
        shown: Shown,
    ) -> Result<(), EditError> {
        match *edit {
            // The comparison with the file is the plan: made once.
            Edit::RevertTo { file } => {
                let file = file.try_borrow().map_err(|_| EditError::StepLost)?;
                self.document.revert_diff(&file, &mut self.work.diff)?;
                revert_changes(&self.document, &file, &self.work.diff, changes, shown);
            }
            _ => plan_as(&self.document, &self.types, edit, changes, shown)?,
        }
        Ok(())
    }

    /// `apply`, `changes` holding the plan of `edit` (`planned`), the document unchanged since.
    pub(crate) fn apply_planned(
        &mut self,
        edit: &Edit<'_>,
        label: &'static str,
        gesture: Option<GestureId>,
        ids: &mut IdSource,
        changes: &mut ChangeSet,
    ) -> Result<Applied, EditError> {
        // An edit that changes nothing, or is refused, leaves the revision where it was.
        let revision = self.document.revision;
        let applied = self.run(edit, label, gesture, ids, changes);
        if !matches!(
            applied,
            Ok(Applied::Step(_) | Applied::GestureGoesOn) | Err(EditError::HalfDone)
        ) {
            self.document.revision = revision;
        }
        applied
    }

    /// `apply_planned`, the revision left to it.
    fn run(
        &mut self,
        edit: &Edit<'_>,
        label: &'static str,
        gesture: Option<GestureId>,
        ids: &mut IdSource,
        changes: &mut ChangeSet,
    ) -> Result<Applied, EditError> {
        // The plan leaves the set empty for an edit that would change nothing.
        if changes.is_empty() {
            return Ok(Applied::Unchanged);
        }
        // The gesture goes on over the changes its step already holds, of the same kind: a
        // field or a name is written keeping nothing; a component set again, or a move again,
        // keeps nothing either when it took nothing away and renewed no key of a sibling
        // (`goes_on_over_its_key`, read once the change is made), else it joins the step.
        let open = self.open_gesture(gesture);
        let goes_on = open.is_some()
            && matches!(
                edit,
                Edit::SetField { .. }
                    | Edit::Rename { .. }
                    | Edit::SetComponent { .. }
                    | Edit::RemoveComponent { .. }
                    | Edit::Move { .. }
            )
            && changes
                .changes()
                .iter()
                .all(|change| self.gesture_keys.contains(&(change.key, change.kind)))
            && (!matches!(edit, Edit::Move { .. })
                || matches!(changes.changes(), [change]
                    if self.gesture_last == Some((change.key, change.kind))));
        self.document.advance_revision();
        // Going on, nothing of the state of before is copied: the step holds it already. A
        // move that renews keys of its siblings joins the step with them, its old order key
        // read into a kept buffer and boxed only then.
        let mut joining = None;
        if goes_on {
            self.drop_redo();
            match *edit {
                Edit::SetField { .. } | Edit::Rename { .. } | Edit::Move { .. } => {
                    match self.change(edit, false, ids) {
                        Ok(None) => {
                            self.mark_edit(edit);
                            return Ok(Applied::GestureGoesOn);
                        }
                        Ok(Some(before)) => joining = Some(before),
                        Err(EditError::HalfDone) => {
                            // As a change kept: the document as far as it got, marked.
                            self.mark_half_done(edit);
                            self.lose_redo();
                            return Err(EditError::HalfDone);
                        }
                        Err(error) => return Err(error),
                    }
                }
                Edit::SetComponent { object, value } => {
                    let name = value.type_desc().stable_name;
                    let slot = writable(&self.document, object)?;
                    let component = self.types.type_by_name(name)?;
                    if !self.document.write_takes_away(slot, component, name) {
                        self.document.set_component(
                            slot,
                            &self.types,
                            value,
                            &mut self.work.replaced,
                        )?;
                        self.mark(Mark::Component { object, component });
                        return Ok(Applied::GestureGoesOn);
                    }
                }
                _ => {}
            }
        }
        let made = match (joining, *edit) {
            (Some(before), _) => Ok(OneOrMore::One([before])),
            (None, Edit::ImportFromWorld { values }) => self.import(values, ids),
            (None, Edit::RevertTo { file }) => self.revert_to(file, ids),
            (None, _) => match self.change(edit, true, ids) {
                Ok(Some(before)) => Ok(OneOrMore::One([before])),
                Ok(None) => return Ok(Applied::Unchanged),
                Err(error) => Err(error),
            },
        };
        let parts = match made {
            Ok(parts) => parts,
            Err(EditError::HalfDone) => {
                self.mark_half_done(edit);
                // The document is as far as it got: what could be redone no longer applies,
                // and the world follows what was marked.
                self.lose_redo();
                return Err(EditError::HalfDone);
            }
            Err(error) => return Err(error),
        };
        if parts.as_slice().is_empty() {
            return Ok(Applied::Unchanged);
        }
        for before in parts.as_slice() {
            self.mark_before(before, false);
        }
        // A new step drops what could be redone: the history drops those steps too, in a batch
        // all or nothing at its end only.
        self.drop_redo();
        // Only the keys of a change a gesture joins go on without a step, each with the kind
        // of its change: a move then a rename of the same object share a key, and the rename
        // keeps its old name.
        let joinable = matches!(parts.as_slice(), [before] if before.goes_on_over_its_key());
        if goes_on && joinable {
            // The step holds the state of before already: this one is not kept.
            return Ok(Applied::GestureGoesOn);
        }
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
            }
            (Some(_), Some(_)) => {}
            (None, _) => self.gesture = None,
        }
        self.gesture_last = match (gesture, changes.changes()) {
            (Some(_), [one]) => Some((one.key, one.kind)),
            _ => None,
        };
        if gesture.is_some() && joinable {
            for change in changes.changes() {
                let held = (change.key, change.kind);
                if !self.gesture_keys.contains(&held) {
                    self.gesture_keys.push(held);
                }
            }
        }
        let reserve = parts
            .as_slice()
            .iter()
            .any(|before| matches!(before, Before::Removed { .. }))
            .then(|| Arc::clone(&self.reserve));
        Ok(Applied::Step(Box::new(SceneStep {
            label,
            number,
            joins,
            keys,
            changes: parts,
            reserve,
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
                // The old value is taken from the place the write reaches: one resolution.
                let mut old = None;
                self.write(slot, object, (component, &field), value, &mut |place| {
                    if keep {
                        old = Some(KeptValue::of(place)?);
                    }
                    Ok(())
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
                    replaced: self.take_replaced(),
                }))
            }
            Edit::Rename { object, name } => {
                let slot = writable(&self.document, object)?;
                let old = keep.then(|| self.document.name(slot).map(Box::from));
                self.document.set_name(slot, name)?;
                Ok(old.map(|old| Before::Name { object, old }))
            }
            Edit::Move {
                object,
                parent,
                after,
            } => {
                let slot = writable(&self.document, object)?;
                let old = self.place_of(slot);
                // Read into a kept buffer, boxed only for a change kept: without `keep`, a move
                // that renewed no key of a sibling gives nothing back (the step of the gesture
                // holds its place of before already).
                let mut old_order = core::mem::take(&mut self.work.old_order);
                old_order.clear();
                old_order.push_str(self.document.order(slot).unwrap_or_default());
                let new = Place { parent, after };
                let moved = self.move_to(slot, new);
                let before = moved.map(|renewed| {
                    (keep || !renewed.is_empty()).then(|| Before::Place {
                        object,
                        old,
                        old_order: Box::from(old_order.as_str()),
                        new,
                        renewed,
                    })
                });
                self.work.old_order = old_order;
                before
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
                let mut renewed = Renewed::default();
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
                            let undone = self.give_back_keys(None, &mine);
                            Err(rolled_back(DocumentError::OrderAnchor, undone))
                        }
                        Err(error) => Err(error),
                    };
                    if let Err(error) = made {
                        // All or nothing: the ones made go, the keys come back.
                        let undone = self.take_away(&tops, &renewed);
                        return Err(rolled_back(error, undone));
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
                let (tops, renewed) = self.copy(sources, place, ids)?;
                Ok(Some(Before::Added {
                    tops,
                    place,
                    renewed,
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
                    Ok(self.document.set_instance(
                        slot,
                        Some(source),
                        variant,
                        &mut self.work.keys,
                    )?)
                });
                if let Err(error) = made {
                    let undone = self.take_away(&[object.id], &renewed);
                    return Err(rolled_back(error, undone));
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
                Ok(Some(Before::Keys { object, keys }))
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
                Ok(Some(Before::Keys { object, keys }))
            }
            Edit::RemoveOverride { object, selector } => {
                let slot = writable(&self.document, object)?;
                let mut keys = Box::<KeysReplaced>::default();
                self.document.remove_override(slot, selector, &mut keys)?;
                if keys.removed() == 0 {
                    // Nothing named: nothing changed, no step.
                    return Ok(None);
                }
                Ok(Some(Before::Keys { object, keys }))
            }
            // Several changes: made by `import` and `revert_to`, never one.
            Edit::ImportFromWorld { .. } | Edit::RevertTo { .. } => Ok(None),
            Edit::SetInclude {
                document,
                hint,
                present,
            } => {
                let changed =
                    self.document
                        .set_include(document, hint, present, &mut self.work.head)?;
                Ok(changed.then(|| Before::Head(Box::new(core::mem::take(&mut self.work.head)))))
            }
            Edit::SetSetting { name, value } => {
                let changed = self
                    .document
                    .set_scene_setting(name, value, &mut self.work.head)?;
                Ok(changed.then(|| Before::Head(Box::new(core::mem::take(&mut self.work.head)))))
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
                    let undone =
                        self.document
                            .reidentify_back(&pairs, &mut self.work.keys, &mut head);
                    return Err(rolled_back(error, undone.map_err(EditError::from)));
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
                Ok(Some(Before::Removed {
                    removed: Arc::new(self.remove_kept(slot)?),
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
                Err(error) => return Err(self.roll_back(&parts, error)),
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
        let mut parts = Vec::with_capacity(diff.going().len() + diff.changed().len() + WHOLE_PARTS);
        let done = self.revert_parts(&mut file, &diff, &mut parts, ids);
        self.work.diff = diff;
        if let Err(error) = done {
            return Err(self.roll_back(&parts, error));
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
            let mut removed = self.reserve.pop().unwrap_or_default();
            let brought = self
                .document
                .take_subtree_of(file, object, &self.types, &mut removed);
            self.recycle(removed);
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
            self.document.take_loose_of(file, &mut loose)?;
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

    /// Writes `value` into the field `field` of the component `component` of `slot`, in place
    /// (`Document::set_field`), `before` hearing the value the field holds first: the bounds of
    /// the field checked, or nothing changes. What the write took away is in `work.replaced`.
    fn write(
        &mut self,
        slot: ObjectSlot,
        object: StableId,
        (component, field): (ComponentKey, &FieldPath),
        value: &dyn Reflect,
        before: &mut dyn FnMut(&dyn Reflect) -> Result<(), ReflectError>,
    ) -> Result<(), EditError> {
        match self.document.set_field(
            slot,
            (&self.types, self.settings.copy_kept_bytes),
            (component, field),
            value,
            before,
            &mut self.work.replaced,
        ) {
            Ok(true) => Ok(()),
            Ok(false) => Err(EditError::ComponentNotFound(object)),
            // A refusal of the reflection: the value or its place.
            Err(DocumentError::Ecs(EcsError::Reflect(error))) => {
                Err(EditError::ValueRefused(error))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Moves `slot` to `place`, with an order key made for it: the keys of the siblings it
    /// renewed come back.
    fn move_to(&mut self, slot: ObjectSlot, place: Place) -> Result<Renewed, EditError> {
        let (parent, after) = self.slots_of(place)?;
        let renewed = self.order_key(parent, after)?;
        if let Err(error) = self
            .document
            .move_object(slot, parent, after, &self.work.order)
        {
            let undone = self.give_back_keys(None, &renewed);
            return Err(rolled_back(error, undone));
        }
        Ok(renewed)
    }

    /// Gives back, the last first, what `parts` changed: the rollback of an edit refused
    /// midway, done to the end whatever one of them meets. `error`, the refusal, comes back.
    fn roll_back(&mut self, parts: &[Before], error: EditError) -> EditError {
        let mut whole = !matches!(error, EditError::HalfDone);
        // Each part is marked as it ends, for the world to follow what the document holds;
        // the marks go when everything came back (nothing reached the world).
        let marked = self.marks.len();
        for before in parts.iter().rev() {
            match self.undo_change(before) {
                Ok(after) => {
                    self.mark_before(before, true);
                    if let Some(after) = after {
                        self.spend(after);
                    }
                }
                Err(_) => {
                    whole = false;
                    self.mark_half(before);
                }
            }
        }
        if whole {
            self.marks.truncate(marked);
            return error;
        }
        EditError::HalfDone
    }

    /// Refuses, before anything changes, what moving `slot` back under `parent` (`None`: a root),
    /// or taking it away from there, would refuse: a parent read only, the object's or the new
    /// one, or a new parent under the object.
    fn movable_back(&self, slot: ObjectSlot, parent: Option<ObjectSlot>) -> Result<(), EditError> {
        let document = &self.document;
        let read_only = |at: Option<ObjectSlot>| at.is_some_and(|at| document.is_read_only(at));
        if read_only(document.parent(slot)) || read_only(parent) {
            return Err(DocumentError::ReadOnly.into());
        }
        let mut above = parent;
        while let Some(at) = above {
            if at == slot {
                return Err(DocumentError::Cycle.into());
            }
            above = document.parent(at);
        }
        Ok(())
    }

    /// Gives the siblings of `renewed`, and `first` before them, their order keys of before.
    /// All or nothing.
    fn give_back_keys(
        &mut self,
        first: Option<(ObjectSlot, &str)>,
        renewed: &Renewed,
    ) -> Result<(), EditError> {
        let mut keys = core::mem::take(&mut self.work.keys_back);
        keys.clear();
        if let Some((slot, key)) = first {
            keys.push(slot, key);
        }
        let given = renewed
            .each()
            .try_for_each(|(id, key)| {
                keys.push(found(&self.document, id)?, key);
                Ok::<(), EditError>(())
            })
            .and_then(|()| Ok(self.document.restore_order_keys(&keys)?));
        self.work.keys_back = keys;
        given
    }

    /// Adds `object` at `place`: the order keys of the siblings renewed to make room come
    /// back. All or nothing.
    fn create(&mut self, object: &NewObject<'_>, place: Place) -> Result<Renewed, EditError> {
        let (parent, after) = self.slots_of(place)?;
        let mine = self.order_key(parent, after)?;
        let made =
            self.document
                .insert_object(object.id, parent, after, object.name, &self.work.order);
        let slot = match made {
            Ok(slot) => slot,
            Err(error) => {
                let undone = self.give_back_keys(None, &mine);
                return Err(rolled_back(error, undone));
            }
        };
        for value in object.components {
            if let Err(error) =
                self.document
                    .set_component(slot, &self.types, *value, &mut self.work.replaced)
            {
                let undone = self.remove_kept(slot).map(|removed| self.recycle(removed));
                let undone = undone.and_then(|()| self.give_back_keys(None, &mine));
                return Err(rolled_back(error, undone));
            }
        }
        Ok(mine)
    }

    /// Removes `slot` and what lies under it into a buffer drawn from the pool, given back to
    /// the pool on a refusal.
    fn remove_kept(&mut self, slot: ObjectSlot) -> Result<Removed, EditError> {
        let mut removed = self.reserve.pop().unwrap_or_default();
        match self
            .document
            .remove_subtree(slot, &self.types, &mut removed)
        {
            Ok(()) => Ok(removed),
            Err(error) => {
                self.recycle(removed);
                Err(error.into())
            }
        }
    }

    /// Gives `removed` back to the reserve, emptied, its capacity kept; one buffer is enough,
    /// since each one drawn is given back or kept by a step before the next is drawn.
    fn recycle(&mut self, removed: Removed) {
        give_back_removed(&self.reserve, removed);
    }

    /// Puts `removed` back where it was, after its recorded sibling.
    fn restore_removed(&mut self, removed: &Removed) -> Result<(), EditError> {
        let after = removed
            .after()
            .map(|after| found(&self.document, after))
            .transpose()?;
        self.document.restore_subtree(removed, after, &self.types)?;
        Ok(())
    }

    /// Takes away the objects added `tops`, with what lies under them, after giving the
    /// siblings their order keys of before: the undo of an addition.
    fn take_away(
        &mut self,
        tops: &[StableId],
        renewed: &Renewed,
    ) -> Result<Vec<Removed>, EditError> {
        // The keys first: a key renewed may be one of an object added.
        self.give_back_keys(None, renewed)?;
        let mut subtrees = Vec::with_capacity(tops.len());
        for &top in tops.iter().rev() {
            match writable(&self.document, top).and_then(|slot| self.remove_kept(slot)) {
                Ok(removed) => subtrees.push(removed),
                // Keys given back, or a subtree gone already: half done.
                Err(_) if !renewed.is_empty() || !subtrees.is_empty() => {
                    return Err(EditError::HalfDone);
                }
                Err(error) => return Err(error),
            }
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
    ) -> Result<(Vec<StableId>, Renewed), EditError> {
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
                    let undone = self.give_back_keys(None, &renewed);
                    Err(rolled_back(error, undone))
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
    ) -> Result<Renewed, EditError> {
        let mut order = core::mem::take(&mut self.work.order);
        let made = self.document.order_key_for(parent, after, &mut order);
        self.work.order = order;
        made?;
        // By identity: an object an undo gives back takes another slot.
        let mut renewed = Renewed::default();
        for (slot, key) in self.document.renewed_order_keys() {
            if let Some(id) = self.document.id(slot) {
                renewed.push(id, key);
            }
        }
        Ok(renewed)
    }

    // ---- what the world follows ----

    /// Marks what an edit refused midway, then half given back, may have left changed: its
    /// object when the edit names one place of the world, the document otherwise (the scene
    /// node then takes it whole).
    fn mark_half_done(&mut self, edit: &Edit<'_>) {
        match *edit {
            Edit::Move { object, .. } => self.mark(Mark::Parent(object)),
            Edit::CreateObjects { objects, .. } => {
                for object in objects {
                    if self.document.find(object.id).is_some() {
                        self.mark(Mark::Created(object.id));
                    }
                }
            }
            Edit::CreateInstance { ref object, .. } => {
                if self.document.find(object.id).is_some() {
                    self.mark(Mark::Created(object.id));
                }
            }
            Edit::SetField { .. } | Edit::Rename { .. } => self.mark_edit(edit),
            _ => self.mark(Mark::Document),
        }
    }

    /// Marks what `edit`, applied inside a gesture that goes on, changed: a field, a name or a
    /// place.
    fn mark_edit(&mut self, edit: &Edit<'_>) {
        match *edit {
            Edit::SetField {
                object, component, ..
            } => self.mark(Mark::Component { object, component }),
            Edit::Rename { object, .. } => self.mark(Mark::Name(object)),
            Edit::Move { object, .. } => self.mark(Mark::Parent(object)),
            _ => {}
        }
    }

    /// Marks what `before`, half undone or half redone, may have left changed: an object made
    /// or taken away is marked as the document holds it now, never by the way it went.
    fn mark_half(&mut self, before: &Before) {
        let held = |document: &Document, id: StableId| {
            if document.find(id).is_some() {
                Mark::Created(id)
            } else {
                Mark::Removed(id)
            }
        };
        match before {
            Before::Created { object, .. }
            | Before::Brought { object }
            | Before::Occurrence { new: object, .. } => {
                let mark = held(&self.document, *object);
                self.mark(mark);
            }
            Before::Removed { removed } => {
                if let Some(object) = removed.ids().next() {
                    let mark = held(&self.document, object);
                    self.mark(mark);
                }
            }
            Before::Added { tops, .. } => {
                for &top in tops {
                    let mark = held(&self.document, top);
                    self.mark(mark);
                }
            }
            _ => self.mark_before(before, false),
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
        self.projection.take_out()
    }

    /// Whether the world has nothing of the document left to follow: no change marked since
    /// it last did.
    pub(crate) fn followed(&self) -> bool {
        self.marks.is_empty()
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
    /// after goes to the redo stack, counted in the bytes of the step. All or nothing: a change
    /// refused gives the ones undone again.
    pub(crate) fn revert(&mut self, step: &SceneStep) -> Result<(), EditError> {
        let revision = self.document.revision;
        let marked = self.marks.len();
        self.document.advance_revision();
        let changes = step.changes();
        for (rank, before) in changes.iter().enumerate().rev() {
            match self.undo_change(before) {
                Ok(after) => {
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
                Err(error) => {
                    // The ones undone, from the first after it, are done again; one refused,
                    // or the change itself half undone, leaves the document half undone, its
                    // revision moved: said apart, the change marked.
                    let mut whole = !matches!(error, EditError::HalfDone);
                    if !whole {
                        self.mark_half(before);
                    }
                    for again in changes.iter().skip(rank + 1) {
                        match self.redo_change(step.number, again) {
                            Ok(()) => self.mark_before(again, false),
                            Err(_) => {
                                whole = false;
                                self.mark_half(again);
                            }
                        }
                    }
                    if !whole {
                        return Err(EditError::HalfDone);
                    }
                    // All given back: nothing for the world to follow.
                    self.marks.truncate(marked);
                    self.document.revision = revision;
                    return Err(error);
                }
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

    /// Redoes `step`, from the redo stack: each change, the first first. All or nothing: a
    /// change refused undoes the ones done again, their entries back on the stack.
    pub(crate) fn reapply(&mut self, step: &SceneStep) -> Result<(), EditError> {
        let revision = self.document.revision;
        let marked = self.marks.len();
        self.document.advance_revision();
        let changes = step.changes();
        for (rank, before) in changes.iter().enumerate() {
            if let Err(error) = self.redo_change(step.number, before) {
                let mut whole = !matches!(error, EditError::HalfDone);
                if !whole {
                    self.mark_half(before);
                }
                for again in changes.iter().take(rank).rev() {
                    match self.undo_change(again) {
                        Ok(after) => {
                            self.mark_before(again, true);
                            if let Some(after) = after {
                                self.redo.push(Redo {
                                    step: step.number,
                                    after,
                                });
                            }
                        }
                        Err(_) => {
                            whole = false;
                            self.mark_half(again);
                        }
                    }
                }
                if !whole {
                    return Err(EditError::HalfDone);
                }
                // All given back: nothing for the world to follow.
                self.marks.truncate(marked);
                self.document.revision = revision;
                return Err(error);
            }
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
                // Refused before the value is written, never half way.
                self.document.replaced_fits(slot, replaced)?;
                let mut after = None;
                self.write(
                    slot,
                    *object,
                    (*component, field),
                    old.value(),
                    &mut |place| {
                        after = Some(KeptValue::of(place)?);
                        Ok(())
                    },
                )?;
                let after = after.ok_or(EditError::StepLost)?;
                if !replaced.is_empty() {
                    self.document.restore_component(slot, replaced)?;
                }
                Ok(Some(After::Value(after)))
            }
            Before::Component {
                object,
                component,
                old,
                replaced,
            } => {
                let slot = writable(&self.document, *object)?;
                // Refused before the value is written, never half way.
                self.document.replaced_fits(slot, replaced)?;
                let after = self
                    .document
                    .component(slot, *component)
                    .map(KeptValue::copied)
                    .transpose()?;
                self.put_component(slot, *component, old.as_ref())?;
                if !replaced.is_empty() {
                    self.document.restore_component(slot, replaced)?;
                }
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
                // The keys of before first, its own and those of the siblings the move renewed,
                // then the object back at its place: with the keys of before, it sorts there.
                // No new key is made, none checked against the alphabet: they were the file's.
                let slot = writable(&self.document, *object)?;
                // Where it is now, for the redo: the last place a gesture moved it to.
                let now = self.place_of(slot);
                let (parent, after) = self.slots_of(*old)?;
                // What `set_parent` refuses without the keys, checked before they change: the
                // old and the new parent writable, the old parent not under the object.
                self.movable_back(slot, parent)?;
                self.give_back_keys(Some((slot, old_order)), renewed)?;
                if self.document.set_parent(slot, parent, after).is_err() {
                    // The keys are given back, the object not: half undone.
                    return Err(EditError::HalfDone);
                }
                Ok(Some(After::Place(now)))
            }
            Before::Created {
                object, renewed, ..
            } => {
                let slot = writable(&self.document, *object)?;
                // The object first: its removal checks all it refuses (its parent, its subtree
                // read only) in its one walk of the subtree, before anything changes. Then the
                // keys of its siblings; refused, the object comes back, or the change is half
                // undone.
                let removed = self.remove_kept(slot)?;
                if let Err(error) = self.give_back_keys(None, renewed) {
                    let back = self.restore_removed(&removed);
                    self.recycle(removed);
                    return Err(rolled_back(error, back));
                }
                Ok(Some(After::Subtree(Box::new(removed))))
            }
            Before::Added { tops, renewed, .. } => {
                let subtrees = self.take_away(tops, renewed)?;
                Ok(Some(After::Subtrees(subtrees)))
            }
            Before::Removed { removed } => {
                self.restore_removed(removed)?;
                Ok(None)
            }
            Before::Keys { object, keys } => {
                // The keys of after go to the redo stack as they are: the redo puts them back.
                let slot = writable(&self.document, *object)?;
                let mut after = Box::<KeysReplaced>::default();
                self.document.swap_keys(slot, keys, &mut after)?;
                Ok(Some(After::Keys(after)))
            }
            Before::Head(head) => {
                let mut after = Box::<HeadReplaced>::default();
                self.document.restore_head(head, &mut after);
                Ok(Some(After::Head(after)))
            }
            Before::Loose(loose) => {
                let mut after = Box::<LooseReplaced>::default();
                self.document.restore_loose(loose, &mut after)?;
                Ok(Some(After::Loose(after)))
            }
            Before::Identities { pairs, head, .. } => {
                self.document
                    .reidentify_back(pairs, &mut self.work.keys, &mut self.work.head)?;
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
                Ok(Some(After::Subtree(Box::new(self.remove_kept(slot)?))))
            }
        }
    }

    /// Redoes `before`, a change of the step `number`. An entry of the redo stack it takes goes
    /// back on a refusal: never lost.
    fn redo_change(&mut self, number: u64, before: &Before) -> Result<(), EditError> {
        if !before.has_after() {
            return self.redo_in_place(before);
        }
        let after = self.pop_redo(number)?;
        match self.redo_from(before, &after) {
            Ok(()) => {
                self.spend(after);
                Ok(())
            }
            Err(error) => {
                self.redo.push(Redo {
                    step: number,
                    after,
                });
                Err(error)
            }
        }
    }

    /// Redoes `before`, a change whose redo needs no entry of the redo stack.
    fn redo_in_place(&mut self, before: &Before) -> Result<(), EditError> {
        match before {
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
            Before::Removed { removed } => {
                let id = removed.ids().next().ok_or(EditError::StepLost)?;
                let slot = writable(&self.document, id)?;
                let again = self.remove_kept(slot)?;
                self.recycle(again);
            }
            _ => return Err(EditError::StepLost),
        }
        Ok(())
    }

    /// Redoes `before` from `after`, its entry of the redo stack.
    fn redo_from(&mut self, before: &Before, after: &After) -> Result<(), EditError> {
        match (before, after) {
            (Before::Place { object, .. }, After::Place(place)) => {
                let slot = writable(&self.document, *object)?;
                self.move_to(slot, *place)?;
            }
            (
                Before::Field {
                    object,
                    component,
                    field,
                    ..
                },
                After::Value(value),
            ) => {
                let slot = writable(&self.document, *object)?;
                self.write(
                    slot,
                    *object,
                    (*component, field),
                    value.value(),
                    &mut |_| Ok(()),
                )?;
            }
            (
                Before::Component {
                    object, component, ..
                },
                After::Component(value),
            ) => {
                let slot = writable(&self.document, *object)?;
                self.put_component(slot, *component, value.as_ref())?;
            }
            (Before::Name { object, .. }, After::Name(name)) => {
                let slot = writable(&self.document, *object)?;
                self.document.set_name(slot, name.as_deref())?;
            }
            (Before::Created { place, .. }, After::Subtree(removed)) => {
                let (parent, at) = self.slots_of(*place)?;
                // The siblings take the keys the edit gave them, the same again.
                let renewed = self.order_key(parent, at)?;
                if let Err(error) = self.document.restore_subtree(removed, at, &self.types) {
                    let undone = self.give_back_keys(None, &renewed);
                    return Err(rolled_back(error, undone));
                }
            }
            (Before::Added { place, .. }, After::Subtrees(subtrees)) => {
                let (parent, at) = self.slots_of(*place)?;
                // The siblings take the keys the edit gave them, the same again; the copies
                // come back the first first, each after the one before it.
                let renewed = self.order_key(parent, at)?;
                for (rank, removed) in subtrees.iter().rev().enumerate() {
                    if let Err(error) = self.restore_removed(removed) {
                        // The ones back go again, the keys come back.
                        let back = subtrees
                            .iter()
                            .rev()
                            .take(rank)
                            .filter_map(|removed| removed.ids().next());
                        let tops: Vec<StableId> = back.collect();
                        let undone = self.take_away(&tops, &renewed).map(|gone| {
                            for removed in gone {
                                self.recycle(removed);
                            }
                        });
                        return Err(rolled_back(error, undone));
                    }
                }
            }
            (Before::Keys { object, .. }, After::Keys(keys)) => {
                let slot = writable(&self.document, *object)?;
                self.document.restore_keys(slot, keys)?;
            }
            (Before::Head(_), After::Head(head)) => {
                self.document.restore_head(head, &mut self.work.head);
            }
            (Before::Loose(_), After::Loose(loose)) => {
                self.document.restore_loose(loose, &mut self.work.loose)?;
            }
            (Before::Brought { .. }, After::Subtree(removed)) => {
                self.restore_removed(removed)?;
            }
            _ => return Err(EditError::StepLost),
        }
        Ok(())
    }

    /// Empties the redo stack, a new change dropping what could be redone; the first change of a
    /// batch all or nothing sets it aside instead.
    fn drop_redo(&mut self) {
        let redo = core::mem::take(&mut self.redo);
        if let BeforeBatch::Untouched = self.before_batch {
            self.before_batch = BeforeBatch::Kept(redo);
        } else {
            self.redo = self.emptied(redo);
        }
    }

    /// Empties the redo stack, and the one a batch set aside: the document is no longer where
    /// their steps can be redone, whatever is undone.
    fn lose_redo(&mut self) {
        self.drop_redo();
        if let BeforeBatch::Kept(kept) = core::mem::take(&mut self.before_batch) {
            self.before_batch = BeforeBatch::Kept(self.emptied(kept));
        }
    }

    /// `redo` emptied, its room kept: the buffers of a subtree its entries held go back to the
    /// reserve.
    fn emptied(&mut self, mut redo: Vec<Redo>) -> Vec<Redo> {
        for entry in redo.drain(..) {
            self.spend(entry.after);
        }
        redo
    }

    /// Gives the buffers of `after`, spent, back to the pool.
    fn spend(&mut self, after: After) {
        match after {
            After::Subtree(removed) => self.recycle(*removed),
            After::Subtrees(subtrees) => {
                for removed in subtrees {
                    self.recycle(removed);
                }
            }
            _ => {}
        }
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

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn follow_batch(&mut self, moment: BatchMoment) {
        let next = match moment {
            BatchMoment::Opens => BeforeBatch::Untouched,
            BatchMoment::PutBack | BatchMoment::Ends => BeforeBatch::None,
        };
        let BeforeBatch::Kept(kept) = core::mem::replace(&mut self.before_batch, next) else {
            return;
        };
        // The stack that goes: that of the steps the batch undid, or the one set aside.
        let gone = match moment {
            BatchMoment::PutBack => core::mem::replace(&mut self.redo, kept),
            BatchMoment::Opens | BatchMoment::Ends => kept,
        };
        let gone = self.emptied(gone);
        // The room of the stack is kept from a batch that ends well.
        if self.redo.capacity() == 0 {
            self.redo = gone;
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{IdSource, SessionSeed};

    use super::*;

    #[test]
    fn a_rollback_refused_is_said_apart() {
        let refused = rolled_back(DocumentError::Cycle, Err::<(), _>(EditError::StepLost));
        assert!(matches!(refused, EditError::HalfDone));
        let whole = rolled_back(DocumentError::Cycle, Ok(()));
        assert!(matches!(whole, EditError::Document(DocumentError::Cycle)));
    }

    #[test]
    fn an_undo_refused_by_its_move_changes_no_key() -> Outcome {
        let types = Arc::new(t3dd_ecs::TypeRegistry::new().freeze()?);
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(45), 1)?;
        let (moved, child) = (ids.next(), ids.next());
        let mut key = String::new();
        document.order_key_for(None, None, &mut key)?;
        let slot = document.insert_object(moved, None, None, None, &key)?;
        document.order_key_for(Some(slot), None, &mut key)?;
        document.insert_object(child, Some(slot), None, None, &key)?;
        // Another key among the roots, one the object could take.
        let mut old_order = String::new();
        document.order_key_for(None, Some(slot), &mut old_order)?;
        let mut edited = EditedDocument::new(document, types, &SceneEditSettings::default());
        let before = edited.document().order(slot).map(String::from);
        // Back under its own child: refused, and refused before its key changes.
        let back = Before::Place {
            object: moved,
            old: Place {
                parent: Some(child),
                after: None,
            },
            old_order: old_order.into(),
            new: Place {
                parent: None,
                after: None,
            },
            renewed: Renewed::default(),
        };
        assert!(matches!(
            edited.undo_change(&back),
            Err(EditError::Document(DocumentError::Cycle))
        ));
        assert_eq!(edited.document().order(slot).map(String::from), before);
        Ok(())
    }

    /// The buffers of a subtree a step keeps go back to the reserve of the document when the
    /// history drops the step, for the next removal (`006-editions-annulation-et-reglages-de-scene.md` A29.10 (f)).
    #[test]
    fn a_step_dropped_gives_its_subtree_back_to_the_reserve() -> Outcome {
        let types = Arc::new(t3dd_ecs::TypeRegistry::new().freeze()?);
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(46), 1)?;
        let object = ids.next();
        let mut key = String::new();
        document.order_key_for(None, None, &mut key)?;
        document.insert_object(object, None, None, None, &key)?;
        let mut edited = EditedDocument::new(document, types, &SceneEditSettings::default());
        let step = edited.apply(
            &Edit::DestroyObject { object },
            "scene.test",
            None,
            &mut ids,
            &mut ChangeSet::new(),
        )?;
        assert!(matches!(step, Applied::Step(_)));
        assert!(edited.reserve.is_empty(), "the step keeps the subtree");
        drop(step);
        assert_eq!(edited.reserve.len(), 1, "given back with the step");
        Ok(())
    }

    #[test]
    fn a_rollback_half_done_marks_what_it_touched() -> Outcome {
        let types = Arc::new(t3dd_ecs::TypeRegistry::new().freeze()?);
        let document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut edited = EditedDocument::new(document, types, &SceneEditSettings::default());
        // A part whose object is gone: its undo is refused, the rollback is half done.
        let gone = StableId::from_parts(1, 9);
        let part = Before::Place {
            object: gone,
            old: Place {
                parent: None,
                after: None,
            },
            old_order: "a0".into(),
            new: Place {
                parent: None,
                after: None,
            },
            renewed: Renewed::default(),
        };
        let said = edited.roll_back(&[part], EditError::StepLost);
        assert!(matches!(said, EditError::HalfDone));
        assert!(!edited.followed(), "the world has the part to follow");
        Ok(())
    }

    #[test]
    fn a_part_given_back_in_a_rollback_half_done_is_marked_as_it_is() -> Outcome {
        let types = Arc::new(t3dd_ecs::TypeRegistry::new().freeze()?);
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(47), 1)?;
        let object = ids.next();
        let mut key = String::new();
        document.order_key_for(None, None, &mut key)?;
        let slot = document.insert_object(object, None, None, None, &key)?;
        let mut edited = EditedDocument::new(document, types, &SceneEditSettings::default());
        // The object removed by a first part; a second part, refused when given back.
        let removed = Before::Removed {
            removed: Arc::new(edited.remove_kept(slot)?),
        };
        let refused = Before::Place {
            object: StableId::from_parts(1, 9),
            old: Place {
                parent: None,
                after: None,
            },
            old_order: "a0".into(),
            new: Place {
                parent: None,
                after: None,
            },
            renewed: Renewed::default(),
        };
        let said = edited.roll_back(&[removed, refused], EditError::StepLost);
        assert!(matches!(said, EditError::HalfDone));
        // The object came back: marked made again, never taken away.
        assert!(edited.document().find(object).is_some());
        assert!(edited.marks.contains(&Mark::Created(object)));
        assert!(!edited.marks.contains(&Mark::Removed(object)));
        Ok(())
    }
}
