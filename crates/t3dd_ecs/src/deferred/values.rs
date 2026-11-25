//! The queue of the values of one type in one lane (docs/design/ecs.md §3.8): what a deferred
//! writer records with a creation, an insertion or a link, in the order of its records, its
//! capacity kept from one step to the next. A value is taken out once, by the node that
//! places it; a copy is made in the spare slot of the queue, without allocation.

use core::any::Any;

use t3dd_reflect::{Reflect, Reflected, TypeDesc, ValueKind, value_as_mut};

use crate::entity::EntityHandle;
use crate::registry::decl::BundleValue;
use crate::registry::detached::value_from_source;
use crate::registry::error::EcsError;

/// The queue of the values of one type, behind `Any`: what the world calls without knowing
/// the type.
pub(crate) trait ValueQueue: Any + Send + Sync {
    /// Pushes the value of `source`, converted and its bounds checked once; returns its rank.
    fn push_source(&mut self, source: BundleValue<'_>) -> Result<u32, EcsError>;
    /// The slot of rank `index`: an `Option<T>`, to take its value.
    fn slot_mut(&mut self, index: u32) -> Option<&mut dyn Any>;
    /// The value of rank `index` as a `T`, to read (the value of a group key).
    fn get(&self, index: u32) -> Option<&dyn Any>;
    /// The value of rank `index`, to read through the reflection.
    fn value(&self, index: u32) -> Option<&dyn Reflect>;
    /// The value of rank `index`, to write through the reflection (its pending entities
    /// replaced).
    fn value_mut(&mut self, index: u32) -> Option<&mut dyn Reflect>;
    /// A copy of the value of rank `index` in the spare slot, returned as an `Option<T>`;
    /// `NotCopyable` unless the type copies.
    fn copy_to_spare(&mut self, index: u32) -> Result<&mut dyn Any, EcsError>;
    /// Whether the type copies: what a creation of many checks when it is recorded.
    fn copies(&self) -> bool;
    /// Empties the queue, its capacity kept.
    fn clear(&mut self);
    /// The bytes the queue holds.
    fn held(&self) -> u64;
    /// Gives back the capacity of the queue; returns the bytes given back.
    fn trim(&mut self) -> u64;
}

/// The queue of the values of `T`.
pub(crate) struct Values<T> {
    rows: Vec<Option<T>>,
    /// Where a copy is made.
    spare: Option<T>,
    /// The copy of a value, when `T` copies.
    clone: Option<fn(&T) -> T>,
}

impl<T: Reflected> Values<T> {
    /// Pushes `value`; returns its rank.
    pub(crate) fn push(&mut self, value: T) -> Result<u32, EcsError> {
        let rank = u32::try_from(self.rows.len()).map_err(|_| EcsError::Full)?;
        self.rows.push(Some(value));
        Ok(rank)
    }

    /// The copy of a value, given by a writer that knows the type copies
    /// (`insert_matching`, of a `Copy` type).
    pub(crate) fn copies_with(&mut self, clone: fn(&T) -> T) {
        self.clone = Some(clone);
    }
}

/// An empty queue of `T`.
pub(crate) fn value_queue_for<T: Reflected>() -> Box<dyn ValueQueue> {
    Box::new(Values::<T> {
        rows: Vec::new(),
        spare: None,
        clone: None,
    })
}

/// An empty queue of `T`, whose values copy.
pub(crate) fn value_queue_cloned_for<T: Reflected + Clone>() -> Box<dyn ValueQueue> {
    Box::new(Values::<T> {
        rows: Vec::new(),
        spare: None,
        clone: Some(T::clone),
    })
}

/// The rank `index` as an index of a vector.
fn at(index: u32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

impl<T: Reflected> ValueQueue for Values<T> {
    fn push_source(&mut self, source: BundleValue<'_>) -> Result<u32, EcsError> {
        let value = value_from_source::<T>(source)?;
        self.push(value)
    }

    fn slot_mut(&mut self, index: u32) -> Option<&mut dyn Any> {
        self.rows
            .get_mut(at(index))
            .map(|slot| slot as &mut dyn Any)
    }

    fn get(&self, index: u32) -> Option<&dyn Any> {
        self.rows
            .get(at(index))
            .and_then(Option::as_ref)
            .map(|value| value as &dyn Any)
    }

    fn value(&self, index: u32) -> Option<&dyn Reflect> {
        self.rows
            .get(at(index))
            .and_then(Option::as_ref)
            .map(|value| value as &dyn Reflect)
    }

    fn value_mut(&mut self, index: u32) -> Option<&mut dyn Reflect> {
        self.rows
            .get_mut(at(index))
            .and_then(Option::as_mut)
            .map(|value| value as &mut dyn Reflect)
    }

    fn copy_to_spare(&mut self, index: u32) -> Result<&mut dyn Any, EcsError> {
        let clone = self.clone.ok_or(EcsError::NotCopyable)?;
        let model = self
            .rows
            .get(at(index))
            .and_then(Option::as_ref)
            .ok_or(EcsError::NoComponent)?;
        self.spare = Some(clone(model));
        Ok(&mut self.spare)
    }

    fn copies(&self) -> bool {
        self.clone.is_some()
    }

    fn clear(&mut self) {
        self.rows.clear();
        self.spare = None;
    }

    fn held(&self) -> u64 {
        u64::try_from(self.rows.capacity().saturating_mul(size_of::<Option<T>>()))
            .unwrap_or(u64::MAX)
    }

    fn trim(&mut self) -> u64 {
        let held = self.held();
        self.rows = Vec::new();
        held
    }
}

/// The deepest a description is walked for a reference to an entity: deeper, a type is said
/// to hold one, and its values are walked (never a wrong answer, only a walk more).
const REFERENCE_DEPTH: u32 = 16;

/// Whether a value of `desc` may hold a reference to an entity (a field of the kind
/// `entity_ref`, at any depth): only such values are walked to replace pending entities.
pub(crate) fn holds_references(desc: &'static TypeDesc) -> bool {
    holds_at(desc, 0)
}

/// `holds_references` at `depth`.
fn holds_at(desc: &'static TypeDesc, depth: u32) -> bool {
    if matches!(desc.value_kind, ValueKind::EntityHandle) {
        return true;
    }
    if depth >= REFERENCE_DEPTH {
        return true;
    }
    let in_fields = desc
        .fields
        .iter()
        .any(|field| holds_at((field.kind)(), depth + 1));
    let in_variants = desc.variants.iter().any(|variant| {
        variant
            .fields
            .iter()
            .any(|field| holds_at((field.kind)(), depth + 1))
    });
    in_fields || in_variants
}

/// Replaces each reference to an entity of `value`, at any depth, by `map` of it: the pending
/// entities of a value recorded take their handles.
pub(crate) fn replace_references(
    value: &mut dyn Reflect,
    map: &dyn Fn(EntityHandle) -> EntityHandle,
) {
    if let Some(handle) = value_as_mut::<EntityHandle>(value) {
        *handle = map(*handle);
        return;
    }
    let mut index = 0;
    while let Some(field) = value.field_mut(index) {
        replace_references(field, map);
        index += 1;
    }
}
