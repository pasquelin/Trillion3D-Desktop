//! The queue of the values of one type in one lane (docs/design/ecs.md §3.8): what a deferred
//! writer records with a creation, an insertion or a link, in the order of its records, its
//! capacity kept from one step to the next. A value is taken out once, by the node that
//! places it; a copy is made in the spare slot of the queue, without allocation.

use core::any::Any;

use t3dd_base::FieldPath;
use t3dd_reflect::{
    FieldDesc, FieldFlags, Reflect, Reflected, TypeDesc, TypeKind, ValueKind, value_as_mut,
};

use crate::entity::EntityHandle;
use crate::registry::decl::BundleValue;
use crate::registry::detached::value_from_source;
use crate::registry::error::EcsError;
use crate::settings::REFERENCE_DEPTH;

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

/// Whether a value of `desc` may hold a reference to an entity (a field of the kind
/// `entity_ref`, at any depth): only such values are walked to replace pending entities.
pub(crate) fn holds_references(desc: &'static TypeDesc) -> bool {
    ReferenceWalk::down_to(REFERENCE_DEPTH).holds_at(desc, 0)
}

/// Whether `path`, in a value of the type `desc`, leads to a reference to an entity: checked on
/// the shape of the type, so that the replay of a store never meets a path that cannot lead to
/// one. A field that depends on the value (the current variant of an enumeration, an item of a
/// list, an optional value) may still be absent from a given value: the replay then leaves it.
pub(crate) fn leads_to_entity(desc: &'static TypeDesc, path: &FieldPath) -> bool {
    if path.is_truncated() {
        return false;
    }
    let mut current = desc;
    let mut steps = path.steps().peekable();
    while let Some(&step) = steps.peek() {
        let rank = usize::try_from(step).unwrap_or(usize::MAX);
        let next = match (current.kind, current.value_kind) {
            // An optional value takes no step: the same step applies to the value inside.
            (TypeKind::Opaque, ValueKind::Optional) => current.item(),
            (TypeKind::Opaque, ValueKind::List { .. }) => {
                steps.next();
                current.item()
            }
            (TypeKind::Struct | TypeKind::Tuple, _) => {
                steps.next();
                current.fields.get(rank).filter(|field| writable(field))
            }
            (TypeKind::Enum, _) => {
                steps.next();
                // A path that names a variant as a whole leads to no reference.
                let Some(field) = steps.next() else {
                    return false;
                };
                current
                    .variants
                    .get(rank)
                    .and_then(|variant| {
                        variant
                            .fields
                            .get(usize::try_from(field).unwrap_or(usize::MAX))
                    })
                    .filter(|field| writable(field))
            }
            (TypeKind::Opaque, _) => None,
        };
        let Some(next) = next else {
            return false;
        };
        current = next.type_desc();
    }
    current.stable_name == EntityHandle::TYPE_DESC.stable_name
}

/// Whether a field may be written on the way of a path: a field `read_only` is refused, as
/// `resolve_mut` refuses it.
fn writable(field: &FieldDesc) -> bool {
    !field.flags.contains(FieldFlags::READ_ONLY)
}

/// The walk of `holds_references`: the shape of a type, down to `deepest` levels, and the
/// count of the descriptions it met, its cost.
struct ReferenceWalk {
    deepest: u32,
    met: u64,
}

impl ReferenceWalk {
    /// A walk down to `deepest` levels.
    fn down_to(deepest: u32) -> Self {
        Self { deepest, met: 0 }
    }

    /// Whether a value of `desc`, met at `depth`, may hold a reference to an entity.
    fn holds_at(&mut self, desc: &'static TypeDesc, depth: u32) -> bool {
        self.met = self.met.saturating_add(1);
        if matches!(desc.value_kind, ValueKind::EntityHandle) {
            return true;
        }
        if depth >= self.deepest {
            return true;
        }
        let in_fields = desc
            .fields
            .iter()
            .any(|field| self.holds_at((field.kind)(), depth + 1));
        let in_variants = desc.variants.iter().any(|variant| {
            variant
                .fields
                .iter()
                .any(|field| self.holds_at((field.kind)(), depth + 1))
        });
        in_fields || in_variants
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a reference may be held.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.aim")]
    enum Aim {
        #[default]
        Nowhere,
        At(EntityHandle),
    }

    /// References in every shape: plain, optional, in a list, in a variant; a number; and a
    /// reference no path may write.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.refs")]
    struct Refs {
        plain: EntityHandle,
        maybe: Option<EntityHandle>,
        many: Vec<EntityHandle>,
        aim: Aim,
        count: u32,
        #[reflect(read_only)]
        locked: EntityHandle,
    }

    /// A path of `steps`.
    fn path(steps: &[u32]) -> FieldPath {
        let mut path = FieldPath::EMPTY;
        for &step in steps {
            assert!(path.push(step).is_ok());
        }
        path
    }

    #[test]
    fn a_path_leads_to_an_entity_by_the_shape_of_its_type() {
        let desc = <Refs as Reflected>::TYPE_DESC;
        // A value that has every field: the reflection writes where the shape says it can.
        let mut value = Refs {
            plain: EntityHandle::DANGLING,
            maybe: None,
            many: vec![EntityHandle::DANGLING; 8],
            aim: Aim::At(EntityHandle::DANGLING),
            count: 0,
            locked: EntityHandle::DANGLING,
        };
        for steps in [&[0][..], &[2, 7], &[3, 1, 0]] {
            assert!(leads_to_entity(desc, &path(steps)), "{steps:?}");
            let written =
                crate::storage::set_entity(&mut value, &path(steps), EntityHandle::DANGLING);
            assert!(written, "{steps:?}");
        }
        // A value without the field now: nothing written.
        value.many.clear();
        value.aim = Aim::Nowhere;
        for steps in [&[2, 7][..], &[3, 1, 0]] {
            let written =
                crate::storage::set_entity(&mut value, &path(steps), EntityHandle::DANGLING);
            assert!(!written, "{steps:?}");
        }
        // A number, a field absent, an optional value (it takes no step: the path ends on
        // it, as the reflection resolves it), a list named whole, a variant named whole, a
        // variant without that field, the whole value, a reference `read_only`: no reference.
        for steps in [&[4][..], &[9], &[1], &[2], &[3, 1], &[3, 0, 0], &[], &[5]] {
            assert!(!leads_to_entity(desc, &path(steps)), "{steps:?}");
        }
    }

    /// The walk stops at the depth the build setting `ecs.deferred.reference_depth` gives:
    /// a type without any reference, met at that depth, is said to hold one (a walk of its
    /// values more, never a wrong answer); one level above, it is walked and holds none.
    #[test]
    fn the_walk_for_references_stops_at_the_depth_of_the_build() {
        let plain = <u32 as Reflected>::TYPE_DESC;
        assert!(!holds_references(plain));
        let walk = || ReferenceWalk::down_to(REFERENCE_DEPTH);
        assert!(walk().holds_at(plain, REFERENCE_DEPTH));
        assert!(!walk().holds_at(plain, REFERENCE_DEPTH - 1));
        assert!(holds_references(<Refs as Reflected>::TYPE_DESC));
    }

    /// A type that contains itself twice, without any reference.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.tree")]
    struct Tree {
        left: Vec<Tree>,
        right: Vec<Tree>,
    }

    /// The worst case the design names (amendment 25 point 23), walked at the deepest depth
    /// the build setting admits, whatever the build: the walk ends. The first branch reaches
    /// the depth and answers « may hold one », which ends the walk of every level above it:
    /// one description met per level, from the root to the depth.
    #[test]
    fn a_type_that_contains_itself_twice_is_walked_once_per_level()
    -> Result<(), std::num::TryFromIntError> {
        let deepest = u32::try_from(crate::settings::REFERENCE_DEPTH_MOST)?;
        let mut walk = ReferenceWalk::down_to(deepest);
        assert!(walk.holds_at(<Tree as Reflected>::TYPE_DESC, 0));
        assert_eq!(walk.met, u64::from(deepest) + 1);
        Ok(())
    }
}
