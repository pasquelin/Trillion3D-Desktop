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
use core::sync::atomic::{AtomicUsize, Ordering};

use t3dd_base::{FieldPath, StableId};
use t3dd_command::{ChangeKey, CommandError, DocumentAccess, UndoCtx, UndoEntry, UndoProgress};
use t3dd_ecs::ComponentKey;

use crate::document::{
    Document, DocumentError, DocumentKey, HeadReplaced, InstanceLink, KeysReplaced, LooseReplaced,
    ObjectSlot, OverrideAddress, OverrideEdit, Removed, Replaced,
};
use crate::edit::changes::Edit;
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
    /// A component added (`old` is `None`), replaced or removed, and what the change took away
    /// with it.
    Component {
        object: StableId,
        component: ComponentKey,
        old: Option<KeptValue>,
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
        renewed: Renewed,
    },
    /// An object added at `place`, with the order keys of the siblings its key renewed.
    Created {
        object: StableId,
        place: Place,
        renewed: Renewed,
    },
    /// A subtree removed, all it held, and the sibling it came after.
    Removed { removed: Box<Removed> },
    /// Objects added at `place`, copies or new ones, the top of each, in order, with the order
    /// keys of the siblings their keys renewed.
    Added {
        tops: Vec<StableId>,
        place: Place,
        renewed: Renewed,
    },
    /// The keys of composition of an instance (its source, its variant, its overrides) as they
    /// were, whole, and the change, for the redo.
    Keys {
        object: StableId,
        keys: Box<KeysReplaced>,
        redo: Box<KeysRedo>,
    },
    /// The header of the document as it was, whole.
    Head(Box<HeadReplaced>),
    /// The blocks outside any object and the comments that end the file, as they were.
    Loose(Box<LooseReplaced>),
    /// Identities given again (from, to), and the identity of the document given; its header
    /// as it was when it was named again.
    Identities {
        pairs: Box<[(StableId, StableId)]>,
        document: Option<DocumentKey>,
        head: Option<Box<HeadReplaced>>,
    },
    /// The `occurrence`-th object of the identity `id`, held more than once, named `new`.
    Occurrence {
        id: StableId,
        occurrence: u32,
        new: StableId,
    },
    /// An object brought from the file of the document, with what lies under it.
    Brought { object: StableId },
}

/// A change of the keys of composition of an instance, kept for its redo: the texts of the
/// edit, owned.
pub(crate) enum KeysRedo {
    /// An override set.
    Set {
        target: Box<str>,
        component: Option<Box<str>>,
        field: Option<Box<str>>,
        change: OwnedOverride,
    },
    /// Overrides taken away; a target `None`: every override of the instance.
    Remove {
        target: Option<Box<str>>,
        component: Option<Box<str>>,
        field: Option<Box<str>>,
    },
    /// The source and the variant of an instance; `None`: kept.
    Instance {
        source: Option<(DocumentKey, Option<Box<str>>)>,
        variant: Option<Option<Box<str>>>,
    },
}

/// Makes `slot` of `document` an instance of `source`, choosing `variant`; `None` keeps
/// what it has. Its keys of before go into `keys`.
pub(crate) fn set_instance(
    document: &mut Document,
    slot: ObjectSlot,
    source: Option<InstanceLink<'_>>,
    variant: Option<Option<&str>>,
    keys: &mut KeysReplaced,
) -> Result<(), DocumentError> {
    // What it keeps is read before the writing takes its keys away.
    let mut kept_hint = String::new();
    let mut kept_variant = String::new();
    let current = document.instance_of(slot);
    let link = match source {
        Some(source) => source,
        None => {
            let current = current.ok_or(DocumentError::Unwritable)?;
            if let Some(hint) = current.hint {
                kept_hint.push_str(hint);
            }
            InstanceLink {
                document: current.document,
                hint: current.hint.map(|_| kept_hint.as_str()),
            }
        }
    };
    let variant = match variant {
        Some(variant) => variant,
        None => document.variant(slot).map(|current| {
            kept_variant.push_str(current);
            kept_variant.as_str()
        }),
    };
    document.set_instance(slot, Some(link), variant, keys)
}

/// What an override set changes, owned.
pub(crate) enum OwnedOverride {
    Value(Box<str>),
    Add(Box<str>),
    Remove,
    Parent(Box<str>),
}

impl KeysRedo {
    /// Keeps `edit`, an edit of the keys of an instance, for its redo; `None` for any other.
    pub(crate) fn of(edit: &Edit<'_>) -> Option<Self> {
        let text = |text: Option<&str>| text.map(Box::from);
        match *edit {
            Edit::SetOverride {
                target,
                component,
                field,
                change,
                ..
            } => Some(Self::Set {
                target: Box::from(target),
                component: text(component),
                field: text(field),
                change: match change {
                    OverrideEdit::Value(value) => OwnedOverride::Value(Box::from(value)),
                    OverrideEdit::Add(table) => OwnedOverride::Add(Box::from(table)),
                    OverrideEdit::Remove => OwnedOverride::Remove,
                    OverrideEdit::Parent(chain) => OwnedOverride::Parent(Box::from(chain)),
                },
            }),
            Edit::SetInstance {
                source, variant, ..
            } => Some(Self::Instance {
                source: source.map(|source| (source.document, text(source.hint))),
                variant: variant.map(text),
            }),
            Edit::RemoveOverride { selector, .. } => Some(match selector {
                OverrideAddress::All => Self::Remove {
                    target: None,
                    component: None,
                    field: None,
                },
                OverrideAddress::Matching {
                    target,
                    component,
                    field,
                } => Self::Remove {
                    target: Some(Box::from(target)),
                    component: text(component),
                    field: text(field),
                },
            }),
            _ => None,
        }
    }

    /// Makes the change again on `slot` of `document`, its keys of before into `keys`.
    pub(crate) fn apply(
        &self,
        document: &mut Document,
        slot: ObjectSlot,
        keys: &mut KeysReplaced,
    ) -> Result<(), DocumentError> {
        match self {
            Self::Set {
                target,
                component,
                field,
                change,
            } => {
                let change = match change {
                    OwnedOverride::Value(value) => OverrideEdit::Value(value),
                    OwnedOverride::Add(table) => OverrideEdit::Add(table),
                    OwnedOverride::Remove => OverrideEdit::Remove,
                    OwnedOverride::Parent(chain) => OverrideEdit::Parent(chain),
                };
                document.set_override(
                    slot,
                    target,
                    component.as_deref(),
                    field.as_deref(),
                    change,
                    keys,
                )
            }
            Self::Remove {
                target,
                component,
                field,
            } => {
                let selector = match target {
                    None => OverrideAddress::All,
                    Some(target) => OverrideAddress::Matching {
                        target,
                        component: component.as_deref(),
                        field: field.as_deref(),
                    },
                };
                document.remove_override(slot, selector, keys)
            }
            Self::Instance { source, variant } => {
                let source = source.as_ref().map(|(document, hint)| InstanceLink {
                    document: *document,
                    hint: hint.as_deref(),
                });
                let variant = variant.as_ref().map(|variant| variant.as_deref());
                set_instance(document, slot, source, variant, keys)
            }
        }
    }

    /// The texts it holds.
    fn bytes(&self) -> usize {
        let text = |text: &Option<Box<str>>| text.as_ref().map_or(0, |text| text.len());
        match self {
            Self::Set {
                target,
                component,
                field,
                change,
            } => {
                let change = match change {
                    OwnedOverride::Value(text)
                    | OwnedOverride::Add(text)
                    | OwnedOverride::Parent(text) => text.len(),
                    OwnedOverride::Remove => 0,
                };
                target.len() + text(component) + text(field) + change
            }
            Self::Remove {
                target,
                component,
                field,
            } => text(target) + text(component) + text(field),
            Self::Instance { source, variant } => {
                source.as_ref().map_or(0, |(_, hint)| text(hint)) + variant.as_ref().map_or(0, text)
            }
        }
    }
}

/// The order keys of the siblings an edit renewed, by identity: an object an undo gave back has
/// another slot, never another identity. What the undo of the edit gives back.
#[derive(Default)]
pub(crate) struct Renewed {
    /// Each object, and its key in `text`.
    keys: Vec<(StableId, u32, u32)>,
    text: String,
}

impl Renewed {
    /// Whether no key was renewed.
    pub(crate) fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Adds the key `key` of the object `id`.
    pub(crate) fn push(&mut self, id: StableId, key: &str) {
        let start = t3dd_base::saturated_u32(self.text.len());
        self.text.push_str(key);
        let end = t3dd_base::saturated_u32(self.text.len());
        self.keys.push((id, start, end));
    }

    /// Each object and its key.
    pub(crate) fn each(&self) -> impl Iterator<Item = (StableId, &str)> + '_ {
        self.keys.iter().map(|&(id, start, end)| {
            (
                id,
                self.text
                    .get(start as usize..end as usize)
                    .unwrap_or_default(),
            )
        })
    }

    /// The bytes it holds beyond its own size.
    fn bytes(&self) -> usize {
        self.keys.capacity() * size_of::<(StableId, u32, u32)>() + self.text.capacity()
    }
}

/// The bytes what a change of a component took away holds: its texts and its entries.
fn replaced_bytes(replaced: &Replaced) -> usize {
    replaced.texts().len()
        + size_of_val(replaced.kept())
        + size_of_val(replaced.unknown())
        + size_of_val(replaced.comments())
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

    /// Whether its redo takes an entry of the redo stack of the document: what the document
    /// was after it, taken when the step is undone.
    pub(crate) fn has_after(&self) -> bool {
        matches!(
            self,
            Self::Field { .. }
                | Self::Component { .. }
                | Self::Name { .. }
                | Self::Created { .. }
                | Self::Added { .. }
                | Self::Head(_)
                | Self::Loose(_)
                | Self::Brought { .. }
        )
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
            Self::Field { old, replaced, .. } => old.bytes() + replaced_bytes(replaced),
            Self::Component { old, replaced, .. } => {
                old.as_ref().map_or(0, KeptValue::bytes) + replaced_bytes(replaced)
            }
            Self::Name { old, .. } => old.as_ref().map_or(0, |name| name.len()),
            Self::Place {
                old_order, renewed, ..
            } => old_order.len() + renewed.bytes(),
            Self::Created { renewed, .. } => renewed.bytes(),
            Self::Added { tops, renewed, .. } => {
                tops.capacity() * size_of::<StableId>() + renewed.bytes()
            }
            Self::Removed { removed } => size_of::<Removed>() + removed.bytes(),
            Self::Keys { keys, redo, .. } => {
                size_of::<KeysReplaced>() + keys.bytes() + size_of::<KeysRedo>() + redo.bytes()
            }
            Self::Head(head) => size_of::<HeadReplaced>() + head.bytes(),
            Self::Loose(loose) => size_of::<LooseReplaced>() + loose.bytes(),
            Self::Identities { pairs, head, .. } => {
                size_of_val::<[(StableId, StableId)]>(pairs)
                    + head
                        .as_ref()
                        .map_or(0, |head| size_of::<HeadReplaced>() + head.bytes())
            }
            Self::Occurrence { .. } | Self::Brought { .. } => 0,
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
    /// While the step is undone: the bytes its entries of the redo stack of the document hold,
    /// which the history counts with it.
    pub(crate) redo_bytes: AtomicUsize,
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
        size_of::<Self>() + keys + changes + list + self.redo_bytes.load(Ordering::Relaxed)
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
        // New fields of the same gesture: their old values join the step, all or none. The
        // document made `next` only from changes a gesture joins, so each copies.
        let mut copies = Vec::with_capacity(next.changes().len());
        for change in next.changes() {
            let Some(copy) = change.duplicate() else {
                return false;
            };
            copies.push(copy);
        }
        for copy in copies {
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
