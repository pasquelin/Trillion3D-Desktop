//! The undo step of a scene (`SceneStep`): what an edit changed, kept as the state before it,
//! and the marker of a gesture that goes on.
//!
//! A step keeps only the **before** of each change; the **after** a redo needs is the state
//! of the document when the step is undone, taken then into the redo stack of the document
//! (`EditedDocument`): undo is linear, so when a step is undone the document is exactly as the
//! step left it. A gesture that writes the same fields again therefore changes nothing of its
//! step: the first old value stays, the last new one is the document's (docs/design/scene.md
//! §3.14, « Regrouper un glisser »).

use core::any::Any;

use t3dd_base::{FieldPath, StableId};
use t3dd_command::{ChangeKey, CommandError, DocumentAccess, UndoCtx, UndoEntry, UndoProgress};
use t3dd_ecs::ComponentKey;

use crate::document::{OrderKeys, Removed, Replaced};
use crate::edit::document::EditedDocument;
use crate::edit::error::EditError;
use crate::edit::kept::KeptValue;

/// What one change was before the edit: what its undo gives back.
pub(crate) enum Before {
    /// A field (an empty path: the whole component), and what writing it took away.
    Field {
        object: StableId,
        component: ComponentKey,
        field: FieldPath,
        old: KeptValue,
        replaced: Replaced,
    },
    /// A component added (`old` is `None`), replaced or removed (`added` is false), and what
    /// the change took away with it.
    Component {
        object: StableId,
        component: ComponentKey,
        old: Option<KeptValue>,
        added: bool,
        replaced: Replaced,
    },
    /// A name.
    Name {
        object: StableId,
        old: Option<Box<str>>,
    },
    /// A place: where the object was, with its order key, and where it went; the order keys
    /// of the siblings the move renewed.
    Place {
        object: StableId,
        old: Place,
        old_order: Box<str>,
        new: Place,
        renewed: OrderKeys,
    },
    /// An object added at `place`, with the order keys of the siblings its key renewed.
    Created {
        object: StableId,
        place: Place,
        renewed: OrderKeys,
    },
    /// A subtree removed, all it held, and the sibling it came after.
    Removed { removed: Box<Removed> },
    /// Copies added at `place`, the top of each, in order, with the order keys of the
    /// siblings their keys renewed.
    Copied {
        tops: Vec<StableId>,
        place: Place,
        renewed: OrderKeys,
    },
}

/// Where an object lies: its parent and the sibling it comes after, by identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    pub(crate) parent: Option<StableId>,
    pub(crate) after: Option<StableId>,
}

impl Before {
    /// A copy, for a gesture that goes on over a new field; `None` for a change that a gesture
    /// does not join (a structural change, or one that took something away).
    fn duplicate(&self) -> Option<Self> {
        match self {
            Self::Field {
                object,
                component,
                field,
                old,
                replaced,
            } if replaced.is_empty() => Some(Self::Field {
                object: *object,
                component: *component,
                field: *field,
                old: old.duplicate().ok()?,
                replaced: Replaced::default(),
            }),
            Self::Name { object, old } => Some(Self::Name {
                object: *object,
                old: old.clone(),
            }),
            _ => None,
        }
    }

    /// Whether a gesture can join this change.
    pub(crate) fn joins_gesture(&self) -> bool {
        match self {
            Self::Field { replaced, .. } => replaced.is_empty(),
            Self::Name { .. } => true,
            _ => false,
        }
    }

    /// The bytes it holds beyond its own size.
    fn bytes(&self) -> usize {
        match self {
            Self::Field { old, .. } => old.bytes(),
            Self::Component { old, .. } => old.as_ref().map_or(0, KeptValue::bytes),
            Self::Name { old, .. } => old.as_ref().map_or(0, |name| name.len()),
            Self::Place { old_order, .. } => old_order.len(),
            Self::Created { .. } => 0,
            Self::Copied { tops, .. } => tops.len() * size_of::<StableId>(),
            Self::Removed { removed } => {
                size_of::<Removed>() + removed.len() * size_of::<StableId>()
            }
        }
    }
}

/// The keys or the changes of a step: one, inline, or several.
pub(crate) enum OneOrMore<T> {
    /// One, inside the step: a step of one field allocates nothing more than its box.
    One([T; 1]),
    /// Several.
    More(Vec<T>),
}

impl<T> OneOrMore<T> {
    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::One(one) => one,
            Self::More(more) => more,
        }
    }

    /// Adds `item`; the first second item moves the list to the heap.
    fn push(&mut self, item: T) {
        match self {
            Self::More(more) => more.push(item),
            Self::One(_) => {
                let Self::One([first]) = core::mem::replace(self, Self::More(Vec::new())) else {
                    return;
                };
                *self = Self::More(vec![first, item]);
            }
        }
    }
}

/// The undo step of one edit of a scene document (docs/design/scene.md §3.14, §4).
pub struct SceneStep {
    /// The name of the outermost command.
    pub(crate) label: &'static str,
    /// The number of the step in its document (not the number of the history: the document's
    /// own count, which its redo stack carries).
    pub(crate) number: u64,
    /// A step of a gesture that goes on over new fields: the step it joins.
    pub(crate) joins: Option<u64>,
    pub(crate) keys: OneOrMore<ChangeKey>,
    pub(crate) changes: OneOrMore<Before>,
}

impl SceneStep {
    /// The changes, in the order they were made.
    pub(crate) fn changes(&self) -> &[Before] {
        self.changes.as_slice()
    }
}

/// The document of `target`, a scene document.
fn scene_document(target: &mut dyn DocumentAccess) -> Result<&mut EditedDocument, CommandError> {
    target
        .as_any_mut()
        .downcast_mut::<EditedDocument>()
        .ok_or_else(|| EditError::StepLost.to_command())
}

impl UndoEntry for SceneStep {
    fn label(&self) -> &'static str {
        self.label
    }

    fn bytes(&self) -> usize {
        let keys = match &self.keys {
            OneOrMore::One(_) => 0,
            OneOrMore::More(keys) => keys.len() * size_of::<ChangeKey>(),
        };
        let changes: usize = self.changes().iter().map(Before::bytes).sum();
        let list = match &self.changes {
            OneOrMore::One(_) => 0,
            OneOrMore::More(changes) => changes.len() * size_of::<Before>(),
        };
        size_of::<Self>() + keys + changes + list
    }

    fn keys(&self) -> &[ChangeKey] {
        self.keys.as_slice()
    }

    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx,
    ) -> Result<UndoProgress, CommandError> {
        scene_document(target)?
            .revert(self)
            .map_err(EditError::to_command)?;
        Ok(UndoProgress::Done)
    }

    fn reapply(
        &self,
        target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx,
    ) -> Result<UndoProgress, CommandError> {
        scene_document(target)?
            .reapply(self)
            .map_err(EditError::to_command)?;
        Ok(UndoProgress::Done)
    }

    fn absorb(&mut self, next: &dyn UndoEntry) -> bool {
        // The same fields again: the step already holds their first old value.
        if next.as_any().is::<GestureGoesOn>() {
            return true;
        }
        let Some(next) = next.as_any().downcast_ref::<Self>() else {
            return false;
        };
        if next.joins != Some(self.number) {
            return false;
        }
        // New fields of the same gesture: their old values join the step. The document made
        // `next` only from changes a gesture joins, so each copies.
        for change in next.changes() {
            let Some(copy) = change.duplicate() else {
                return false;
            };
            self.changes.push(copy);
        }
        for key in next.keys() {
            if !self.keys().contains(key) {
                self.keys.push(*key);
            }
        }
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// What a gesture records when it writes again the fields its step already holds: nothing to
/// keep. A box of it allocates nothing (it has no size), and its step takes it in place
/// (`SceneStep::absorb`).
pub struct GestureGoesOn;

impl UndoEntry for GestureGoesOn {
    fn label(&self) -> &'static str {
        ""
    }

    fn bytes(&self) -> usize {
        0
    }

    fn keys(&self) -> &[ChangeKey] {
        &[]
    }

    // Recorded alone only when its gesture's step has left the history (a trim of the
    // history under its bound while the gesture went on): the document already holds the
    // values, and there is nothing of before to give back.
    fn revert(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx,
    ) -> Result<UndoProgress, CommandError> {
        Ok(UndoProgress::Done)
    }

    fn reapply(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx,
    ) -> Result<UndoProgress, CommandError> {
        Ok(UndoProgress::Done)
    }

    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
