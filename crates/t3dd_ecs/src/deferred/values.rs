//! The queue of the values of one type in one lane (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): what a deferred
//! writer records with a creation, an insertion or a link, in the order of its records, its
//! capacity kept from one step to the next. A value is taken out once, by the node that
//! places it; a copy is made in the spare slot of the queue, which the node takes in its turn:
//! the slot costs no allocation, but a copy of a value that owns memory (a `String`, a `Vec`)
//! allocates that memory, once per copy, since each entity made from a model owns its own.

use core::any::{Any, TypeId};

use t3dd_base::{FIELD_PATH_BYTES, FieldPath, RawHandle};
use t3dd_collections::FastMap;
use t3dd_reflect::{
    FieldDesc, FieldFlags, Reflect, ReflectError, Reflected, TypeDesc, TypeKind, ValueKind,
    value_as_mut,
};

use crate::entity::EntityHandle;
use crate::registry::decl::BundleValue;
use crate::registry::detached::value_from_source;
use crate::registry::error::EcsError;
use crate::room_to_free::RoomToFree;
use crate::settings::{JUDGED_ROOM_SETTING, REFERENCE_DEPTH};

use super::reference_table::reaches_a_reference;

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
    /// A copy of the value of rank `index` in the spare slot, returned as an `Option<T>` for
    /// the caller to take; `NotCopyable` unless the type copies. The slot allocates nothing;
    /// the copy allocates what the value owns.
    fn copy_to_spare(&mut self, index: u32) -> Result<&mut dyn Any, EcsError>;
    /// Whether the type copies: what a creation of many checks when it is recorded.
    fn copies(&self) -> bool;
    /// Empties the queue, its capacity kept.
    fn clear(&mut self);
    /// The bytes the queue holds.
    fn held(&self) -> u64;
    /// Gives back the capacity of the queue; returns the bytes given back.
    fn trim(&mut self, gone: &mut RoomToFree) -> u64;
    /// The values the queue holds without growing.
    fn room(&self) -> usize;
    /// Makes the queue hold `room` values without growing: the room of the largest queue of
    /// its type among the lanes of its writer (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 84). Out of the
    /// tasks of the systems.
    fn reserve_room(&mut self, room: usize);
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
        crate::registry::detached::push_ranked(&mut self.rows, Some(value))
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

    /// The capacity of the rows. The spare slot lives in the queue itself, like its other
    /// fields, and is never counted: neither `trim` nor `clear` gives its bytes back, the slot
    /// stays. The memory a copy left in it owns is freed by `trim` and by `clear`, without
    /// being counted.
    fn held(&self) -> u64 {
        crate::held::held_by(&self.rows)
    }

    fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        self.spare = None;
        gone.empty(&mut self.rows)
    }

    fn room(&self) -> usize {
        self.rows.capacity()
    }

    fn reserve_room(&mut self, room: usize) {
        raise_room(&mut self.rows, room);
    }
}

/// Makes `list` hold `room` values without growing: nothing when it does.
pub(crate) fn raise_room<T>(list: &mut Vec<T>, room: usize) {
    if list.capacity() < room {
        list.reserve_exact(room.saturating_sub(list.len()));
    }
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
    // By the kind, as the judgment and the walk: an `EntityHandle` or a `RawHandle`.
    is_reference(current)
}

/// Whether a field may be written on the way of a path: a field `read_only` is refused, as
/// `resolve_mut` refuses it.
fn writable(field: &FieldDesc) -> bool {
    !field.flags.contains(FieldFlags::READ_ONLY)
}

/// The fields of `desc`, then those of each of its variants: what the table of the references
/// and a judgment go down to.
#[inline]
pub(super) fn fields_of_every_variant(
    desc: &'static TypeDesc,
) -> impl Iterator<Item = &'static FieldDesc> {
    desc.fields.iter().chain(
        desc.variants
            .iter()
            .flat_map(|variant| variant.fields.iter()),
    )
}

/// The most values a walk of the references enters, one inside the other: `FIELD_PATH_BYTES`
/// × (1 + `ecs.deferred.reference_depth`) (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 13). Every
/// step a path takes holds at least one byte, and between two such steps the optional values,
/// which take none, are a chain of containers, which the build setting already bounds; past
/// it, the value is refused, never a stack worn out. A function the compiler folds: the
/// setting is a `u32`, read as a `usize` without a silent cut.
#[inline]
pub(super) fn deepest_frames() -> usize {
    FIELD_PATH_BYTES.saturating_mul(
        usize::try_from(REFERENCE_DEPTH)
            .unwrap_or(usize::MAX)
            .saturating_add(1),
    )
}

/// The refusal of a value whose reference lies deeper than a path can name, or whose walk would
/// go past `deepest_frames`.
fn too_deep() -> EcsError {
    EcsError::Reflect(ReflectError::PathTooLong)
}

/// Where a walk of the references stands in a value: the bytes the path to it would take,
/// counted as `FieldPath` counts them (a field, a step; an item of a list, a step, its rank; a
/// variant then its field, two steps; an optional value, none), and the values entered down
/// to it.
#[derive(Clone, Copy)]
pub(super) struct Reach {
    bytes: usize,
    frames: usize,
}

impl Reach {
    /// The value as a whole.
    pub(super) const ROOT: Self = Self {
        bytes: 0,
        frames: 0,
    };

    /// A part of the value here, `bytes` of a path below it.
    #[inline]
    pub(super) fn at(self, bytes: usize) -> Self {
        Self {
            bytes: self.bytes.saturating_add(bytes),
            frames: self.frames,
        }
    }

    /// The value here, entered: refused past `deepest_frames`. What the walk of the table
    /// calls, which enters only a value that may hold a reference.
    #[inline]
    pub(super) fn entered(self) -> Result<Self, EcsError> {
        let frames = self.frames.saturating_add(1);
        if frames > deepest_frames() {
            return Err(too_deep());
        }
        Ok(Self {
            bytes: self.bytes,
            frames,
        })
    }

    /// The value of the description `desc` here, entered by a judged walk, which may enter a
    /// part that holds no reference (a judgment cut at its bounds): past `deepest_frames`,
    /// refused when a reference is reachable through `desc`, exactly (`Judged::reaches`),
    /// where the walk of the table, which enters the same values down to it, refuses too;
    /// `None` otherwise, the part not entered, as the table does not enter it. So the two walks
    /// refuse exactly the same values. Only past the bound is the description looked at again.
    #[inline]
    fn entered_judged(
        self,
        desc: &'static TypeDesc,
        judged: &mut Judged,
    ) -> Result<Option<Self>, EcsError> {
        match self.entered() {
            Ok(reach) => Ok(Some(reach)),
            Err(error) if judged.reaches(desc) => Err(error),
            Err(_) => Ok(None),
        }
    }

    /// A reference here: refused when no path could name it (`FIELD_PATH_BYTES`), so that no
    /// write by a path (`SetRef`, a save, the replication) meets one it cannot say.
    #[inline]
    pub(super) fn named(self) -> Result<(), EcsError> {
        if self.bytes > FIELD_PATH_BYTES {
            return Err(too_deep());
        }
        Ok(())
    }
}

/// Replaces each reference to an entity of `value`, at any depth, by `map` of it; a field of
/// the kind « reference to an entity », an `EntityHandle` or a `RawHandle` (the same word,
/// written back as its own type). For a value out of a step (a document, a composition): the
/// plan, a creation batch and an extraction read the table of their freeze instead
/// (`ReferenceTable::map_references`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 12). Judged, never
/// walked blindly: the caller reads first whether a value of its type may hold one
/// (`FrozenTypes::may_hold_references`), and a value whose type holds none need not be given.
/// Given all the same, the walk judges the parts of the value before it enters any, and enters
/// none that holds no reference. The items of a list or of an optional value are judged once,
/// at its head, before any is walked. Inside it, a part whose description holds no reference
/// is not walked: a list of numbers, or of composites of numbers, costs one look at its
/// description, not one call per item; and each description is judged once for the value.
/// Bounded, without an allocation for a value the bound admits: the verdicts kept in a fixed
/// room (`ecs.deferred.judged_room`), the depth by `ecs.deferred.reference_depth`.
///
/// Refused (`ecs.reflect_path_too_long`) for a reference deeper than a path can name
/// (`FIELD_PATH_BYTES`), or for a value whose walk would enter more than `FIELD_PATH_BYTES` ×
/// (1 + `ecs.deferred.reference_depth`) values one inside the other (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
/// precision 34 point 13): the references met before are written, the value is to be dropped.
/// `each_entity_reference`, given fresh verdicts, refuses exactly the same values: a caller
/// that must change all or nothing reads them first.
pub fn map_entity_references(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
) -> Result<(), EcsError> {
    let desc = value.type_desc();
    if let Some(held) = held_entity(&*value, desc) {
        write_mapped(value, held, map);
        return Ok(());
    }
    walk_references(value, map, &mut Judged::new(), (desc, false, Reach::ROOT))
}

/// Walks the parts of `value`, which is no reference and whose description `desc` was judged
/// « may hold one », or is that of an item of a list judged so, at `reach`. The head is
/// described by the value; each part under it, by the description its container names for its
/// items or its composite for its field: the items of a container share the one description
/// read once at its head, never a call through each item for its own. `followed` says whether
/// that judgment followed the whole chain of containers of the description: then the items of
/// a list or of an optional value share the description judged with it, and are walked without
/// a judgment of their own, nor a look at their chain; otherwise (the head of the value, judged
/// by a walk that may stop at its depth alone, or a chain longer than a judgment follows) the
/// items are judged once first, and that verdict says the same of theirs. Each field of a
/// composite is judged on its own, once for the whole value (`judged`), on the description its
/// composite names.
fn walk_references(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
    judged: &mut Judged,
    (desc, followed, reach): (&'static TypeDesc, bool, Reach),
) -> Result<(), EcsError> {
    let Some(reach) = reach.entered_judged(desc, judged)? else {
        return Ok(());
    };
    #[cfg(test)]
    super::reference_table::mark_stack();
    let Some(parts) = Parts::of(&*value, desc, followed, judged) else {
        return Ok(());
    };
    let mut index = 0;
    while let Some(field) = value.field_mut(index) {
        let here = reach.at(parts.step_bytes(index));
        match parts.part(index, &*field, judged) {
            Part::Held(held) => {
                here.named()?;
                write_mapped(field, held, &mut *map);
            }
            Part::Entered(desc, followed) => {
                walk_references(field, map, judged, (desc, followed, here))?;
            }
            Part::Passed => {}
        }
        index += 1;
    }
    Ok(())
}

/// Calls `each` with each reference to an entity `value` holds, at any depth, and the path of
/// its field, the names of the fields down to it joined by dots (`target`, `slots.target`; the
/// items of a list or of an optional value share its path), written into `path`, a buffer kept
/// by the caller (emptied first). The same walk as `map_entity_references`, to read: the same
/// kind « reference to an entity » (an `EntityHandle` or a `RawHandle`, each given as an
/// `EntityHandle`), the same judgments, so that a part that can hold no reference is not
/// entered and a list of numbers, or of composites of numbers, costs one look at its
/// description; bounded the same way, without an allocation but the growth of `path` for a
/// value the bound admits. The
/// caller reads first whether a value of its type may hold one
/// (`FrozenTypes::may_hold_references`). The verdicts are kept in `judgments`, which the
/// caller keeps for the values it reads in one pass (the rows of a column): each description
/// is judged once for them all.
///
/// Refused as `map_entity_references` refuses (`ecs.reflect_path_too_long`), the references met
/// before given: with fresh verdicts (`ReferenceJudgments::new`), it refuses exactly the values
/// `map_entity_references` refuses, so that a caller that must write all or nothing reads
/// every value first.
pub fn each_entity_reference(
    value: &dyn Reflect,
    judgments: &mut ReferenceJudgments,
    path: &mut String,
    each: &mut dyn FnMut(EntityHandle, &str),
) -> Result<(), EcsError> {
    each_entity_reference_under((value, &FieldPath::EMPTY), value, (judgments, path), each)
}

/// `each_entity_reference` of `value`, a part to be written at `under` in `root`, the value
/// that holds it (a field written alone, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 80): the way down to it
/// counted first, exactly as the walk of the whole value counts it (`reach_along`: a value
/// entered per value on the way, the optional values and the enumerations included, and the
/// bytes of each step), so that a reference that walk would find too deep to name is refused
/// here, before the part is written, and never after. The paths given to `each` start at the
/// part.
///
/// Refused as `each_entity_reference` refuses, and for a way down already past the bound or
/// that `root` does not have.
pub fn each_entity_reference_under(
    (root, under): (&dyn Reflect, &FieldPath),
    value: &dyn Reflect,
    (judgments, path): (&mut ReferenceJudgments, &mut String),
    each: &mut dyn FnMut(EntityHandle, &str),
) -> Result<(), EcsError> {
    path.clear();
    let reach = reach_along(root, under)?;
    let desc = value.type_desc();
    if let Some(held) = held_entity(value, desc) {
        reach.named()?;
        each(held, path);
        return Ok(());
    }
    read_references(
        value,
        path,
        each,
        &mut judgments.judged,
        (desc, false, reach),
    )
}

/// Where the walk of the references of `root` stands at `under`: from `root`, each value on
/// the way entered (`Reach::entered`), as `read_references` enters it, then the bytes of the
/// step to the next added as `Parts::step_bytes` adds them: none into an optional value, the
/// rank of an item or of a field, the variant then the field of an enumeration.
fn reach_along(root: &dyn Reflect, under: &FieldPath) -> Result<Reach, EcsError> {
    let missing = || EcsError::Reflect(ReflectError::NoSuchField);
    let mut reach = Reach::ROOT;
    let mut current = root;
    let mut steps = under.steps();
    let mut next = steps.next();
    while let Some(step) = next {
        reach = reach.entered()?;
        let desc = current.type_desc();
        let (rank, bytes) = match (desc.kind, desc.value_kind) {
            // No step of its own: the same step applies to the value inside.
            (TypeKind::Opaque, ValueKind::Optional) => (0, 0),
            (TypeKind::Enum, _) => {
                let field = steps.next().ok_or_else(missing)?;
                next = steps.next();
                let bytes =
                    FieldPath::step_bytes(step).saturating_add(FieldPath::step_bytes(field));
                current = current.field(rank_of_step(field)?).ok_or_else(missing)?;
                reach = reach.at(bytes);
                continue;
            }
            _ => (step, FieldPath::step_bytes(step)),
        };
        if !matches!(desc.value_kind, ValueKind::Optional) {
            next = steps.next();
        }
        reach = reach.at(bytes);
        current = current.field(rank_of_step(rank)?).ok_or_else(missing)?;
    }
    Ok(reach)
}

/// A step of a path as the rank of a part.
fn rank_of_step(step: u32) -> Result<usize, EcsError> {
    usize::try_from(step).map_err(|_| EcsError::Reflect(ReflectError::NoSuchField))
}

/// The verdicts of the walk that reads the references (`each_entity_reference`), kept from one
/// value to the next by its caller, on its stack, without an allocation (but for the answers
/// past the bound of a walk, `Judged::reaches`): a verdict rests on a description alone, kept
/// by the identity of its type (`TypeDesc::identity`), the same for every value of its type,
/// whatever the address of the description it gives. Kept for one pass over values (the rows
/// of a column, the values one change reads), never across a reload of the modules, where a
/// type keeps its identity while its shape may change.
pub struct ReferenceJudgments {
    judged: Judged,
}

impl ReferenceJudgments {
    /// No verdict yet.
    pub const fn new() -> Self {
        Self {
            judged: Judged::new(),
        }
    }
}

impl Default for ReferenceJudgments {
    fn default() -> Self {
        Self::new()
    }
}

/// The walk of `each_entity_reference`: `walk_references`, to read, under the path `path`,
/// which it gives back as it found it, whatever the outcome.
fn read_references(
    value: &dyn Reflect,
    path: &mut String,
    each: &mut dyn FnMut(EntityHandle, &str),
    judged: &mut Judged,
    (desc, followed, reach): (&'static TypeDesc, bool, Reach),
) -> Result<(), EcsError> {
    let Some(reach) = reach.entered_judged(desc, judged)? else {
        return Ok(());
    };
    #[cfg(test)]
    super::reference_table::mark_stack();
    let Some(parts) = Parts::of(value, desc, followed, judged) else {
        return Ok(());
    };
    let base = path.len();
    let mut index = 0;
    while let Some(field) = value.field(index) {
        let here = reach.at(parts.step_bytes(index));
        match parts.part(index, field, judged) {
            Part::Held(held) => {
                here.named()?;
                parts.push_name(index, base, path);
                each(held, path);
                path.truncate(base);
            }
            Part::Entered(desc, followed) => {
                parts.push_name(index, base, path);
                let read = read_references(field, path, each, judged, (desc, followed, here));
                path.truncate(base);
                read?;
            }
            Part::Passed => {}
        }
        index += 1;
    }
    Ok(())
}

/// What a walk of the references enters of one value: the items of a container, or the
/// fields its description names. Written once for the walk that writes and the one that reads.
struct Parts {
    /// For a container, its items; `None` for a composite.
    items: Option<Items>,
    /// The fields the description names: those of the current variant of an enumeration;
    /// none looked up for the items of a container, which are not judged.
    named: &'static [FieldDesc],
    /// The bytes a path takes before the rank of a part: those of the current variant of an
    /// enumeration; none for a structure or a list.
    head_bytes: usize,
    /// Whether a part takes a step of its own: not the value inside an optional value.
    stepped: bool,
}

/// The items of a container, as a walk of the references enters them: all alike, so what is
/// known of one is known of all, without a look at any.
#[derive(Clone, Copy)]
struct Items {
    /// Their description, the one the description of the container names.
    desc: &'static TypeDesc,
    /// Whether the judgment of the items followed their whole chain (`followed` of
    /// `walk_references`).
    followed: bool,
    /// Whether they are references to an entity: each is read as one, the others never are.
    references: bool,
}

/// What a walk of the references does with one part of a value.
enum Part {
    /// A reference to an entity, and the entity it holds.
    Held(EntityHandle),
    /// Entered, on this description, with `followed` of `walk_references`.
    Entered(&'static TypeDesc, bool),
    /// Not entered: it holds no reference.
    Passed,
}

impl Parts {
    /// The parts of `value`, of the description `desc` the judgments met, judged as
    /// `walk_references` says; `None` when its items hold no reference: nothing entered. The
    /// current variant is asked of a composite only.
    fn of(
        value: &dyn Reflect,
        desc: &'static TypeDesc,
        followed: bool,
        judged: &mut Judged,
    ) -> Option<Self> {
        let items = match desc.item() {
            Some(item) => {
                let item = item.type_desc();
                let followed = followed || judged.verdict(item).walk()?;
                Some(Items {
                    desc: item,
                    followed,
                    references: is_reference(item),
                })
            }
            None => None,
        };
        #[cfg(test)]
        VISITED.set(VISITED.get().saturating_add(1));
        Some(match items {
            Some(_) => Self {
                items,
                named: &[],
                head_bytes: 0,
                stepped: !matches!(desc.value_kind, ValueKind::Optional),
            },
            None => match value.variant_rank() {
                Some(rank) => Self {
                    items: None,
                    named: desc
                        .variants
                        .get(rank)
                        .map_or(&[], |variant| variant.fields),
                    head_bytes: FieldPath::step_bytes_at(rank),
                    stepped: true,
                },
                None => Self {
                    items: None,
                    named: desc.fields,
                    head_bytes: 0,
                    stepped: true,
                },
            },
        })
    }

    /// The bytes the path to the part of rank `index` adds to that of its value.
    fn step_bytes(&self, index: usize) -> usize {
        if self.stepped {
            self.head_bytes
                .saturating_add(FieldPath::step_bytes_at(index))
        } else {
            0
        }
    }

    /// What the walk does with the part of rank `index`, `field`: read as a reference when
    /// its description is one, else entered or not, and how. An item is known by the
    /// description its container names for its items and shares their verdict, without a call
    /// through it but to read the entity of a reference; a field is known and judged by the
    /// description its composite names.
    #[inline]
    fn part(&self, index: usize, field: &dyn Reflect, judged: &mut Judged) -> Part {
        if let Some(items) = self.items {
            if items.references
                && let Some(held) = entity_in(field)
            {
                return Part::Held(held);
            }
            return Part::Entered(items.desc, items.followed);
        }
        let desc = self
            .named
            .get(index)
            .map_or_else(|| field.type_desc(), FieldDesc::type_desc);
        if let Some(held) = held_entity(field, desc) {
            return Part::Held(held);
        }
        judged
            .verdict(desc)
            .walk()
            .map_or(Part::Passed, |followed| Part::Entered(desc, followed))
    }

    /// Writes the name of the field of rank `index` after the path `path`, of length `base`,
    /// joined by a dot; nothing for an item of a container, which shares the path of its
    /// container.
    fn push_name(&self, index: usize, base: usize, path: &mut String) {
        if let Some(field) = self.named.get(index) {
            if base > 0 {
                path.push('.');
            }
            path.push_str(field.name);
        }
    }
}

/// The entity `value`, of the description `desc`, names, when it is a reference to an entity
/// (its kind says so: an `EntityHandle`, or a `RawHandle`, the same word), as an
/// `EntityHandle`; `None` for any other value, which costs the read of the kind of `desc`
/// alone, a description the caller already holds, never asked of the value again. The one
/// recognition of a reference: the walks, and `swap_entity`, which writes.
#[inline]
fn held_entity(value: &dyn Reflect, desc: &TypeDesc) -> Option<EntityHandle> {
    if !is_reference(desc) {
        return None;
    }
    entity_in(value)
}

/// The entity `value` names, a value [`is_reference`] says is a reference, as an
/// `EntityHandle`; `None` for any other value. The reading of `held_entity`, called alone where
/// the kind is already known: the items of a list of references, the table of the references.
#[inline]
pub(super) fn entity_in(value: &dyn Reflect) -> Option<EntityHandle> {
    <EntityHandle as Reflected>::from_reflected(value)
}

/// Whether `desc` is that of a reference to an entity, by its kind: an `EntityHandle` or a
/// `RawHandle`. The one test of a description for it: the walks, the judgment, the table, the
/// check of a path.
#[inline]
pub(super) fn is_reference(desc: &TypeDesc) -> bool {
    matches!(desc.value_kind, ValueKind::EntityHandle)
}

/// Writes `map` of the entity `value` holds in its place, when `value` is a reference to an
/// entity (its kind says so: an `EntityHandle`, or a `RawHandle`, the same word written back as
/// its own type), and returns the entity it held, as an `EntityHandle` in both cases; `None`
/// for any other value, which costs the read of its kind alone. The reference is found by
/// `held_entity`, and written by `write_mapped`, as the walks write it: the write of a
/// reference by its path (`storage::set_entity`).
pub(crate) fn swap_entity(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
) -> Option<EntityHandle> {
    let held = held_entity(&*value, value.type_desc())?;
    write_mapped(value, held, map);
    Some(held)
}

/// Writes `map` of `held`, the entity the reference `value` holds, in its place.
pub(super) fn write_mapped(
    value: &mut dyn Reflect,
    held: EntityHandle,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
) {
    let mapped = map(held);
    if let Some(slot) = value_as_mut::<EntityHandle>(value) {
        *slot = mapped;
    } else if let Some(slot) = value_as_mut::<RawHandle>(value) {
        *slot = mapped.raw();
    }
}

#[cfg(test)]
std::thread_local! {
    /// The values the walks of the references entered on this thread (`walk_references`,
    /// which writes, and `read_references`, which reads; counted in `Parts::of`): the walk a
    /// test reads.
    static VISITED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The judgments `Judged::verdict` made on this thread, the verdicts read back not counted.
    static JUDGED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The composites the judgments entered on this thread.
    static ENTERED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The chains of containers `past_containers` followed on this thread.
    static FOLLOWED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The exact answers `Judged::reaches` made on this thread, past the bound of a walk.
    pub(super) static REACHED_EXACTLY: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// The description at the end of the containers of `desc` (lists and optional values, each
/// followed to its item), or `None` when the chain holds more than `REFERENCE_DEPTH`
/// containers.
fn past_containers(mut desc: &'static TypeDesc) -> Option<&'static TypeDesc> {
    #[cfg(test)]
    FOLLOWED.set(FOLLOWED.get().saturating_add(1));
    for _ in 0..=REFERENCE_DEPTH {
        match desc.item() {
            Some(item) => desc = item.type_desc(),
            None => return Some(desc),
        }
    }
    None
}

/// What a judgment says of a description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// No value of it holds a reference to an entity: exact, every description under it
    /// looked at.
    No,
    /// A reference to an entity is reached: a value of it may hold one, exactly.
    Yes,
    /// The judgment stopped at its bounds (the composites it may enter, the containers
    /// followed inside a composite), its chain of containers followed to its end: a value of
    /// it may hold one, a walk more, never a wrong « no ».
    Cut,
    /// Its own chain of containers is longer than a judgment follows: a value of it may hold
    /// one, and its items are judged on their own.
    Long,
}

impl Verdict {
    /// What a walk does with a part of this verdict: `None` for « no », not walked; otherwise
    /// whether the judgment followed its whole chain of containers (`followed` of
    /// `walk_references`).
    fn walk(self) -> Option<bool> {
        match self {
            Self::No => None,
            verdict => Some(verdict != Self::Long),
        }
    }
}

/// Setting (`ecs.deferred.judged_room`): the verdicts `Judged` keeps; too small, a judgment
/// more, never a wrong answer.
pub(crate) const JUDGED_ROOM: usize = JUDGED_ROOM_SETTING.value_usize();

/// A verdict kept by `Judged`, beside the identity it is kept for (`Judged::identities`).
#[derive(Clone, Copy)]
struct Kept {
    verdict: Verdict,
    /// Whether the walk asked for it (a field, the items of a list), not only a judgment met
    /// it inside a composite.
    asked: bool,
    /// When it was kept, to give way to a newer one: 32 bits keep `Kept` to one `u64` (a clock
    /// that wraps, past 2³² verdicts kept in one walk, only changes which one gives way: a
    /// judgment more, never a wrong answer).
    at: u32,
}

/// The verdicts a walk of one value already has, by the identity of the type of their
/// description (`TypeDesc::identity`: exact, whatever the address of the description), on the
/// stack, without an allocation (`JUDGED_ROOM` × 24 bytes, an identity and a `Kept`; the
/// answers past the bound of a walk aside, `beyond`): each description
/// is judged once for the value, and a part already looked at by a judgment higher up is not
/// looked at again. Kept: the verdict of each description the walk asks for, and « yes » for
/// each composite a judgment entered on its way to a reference (exact); never the « no » of a
/// composite inside a judgment, which may rest on a loop still open; a « yes » met inside, then
/// asked for, is one asked for. Past its room, a « yes » met inside gives way first, the oldest
/// of them; one met inside never takes the place of a verdict the walk asked for; a verdict
/// asked for takes the place of the oldest one asked for only when none met inside is left. So
/// the verdicts the fields of the items of a list ask for stay from one item to the next, as
/// long as they fit the room, whatever the « yes » their judgments meet inside (a judgment
/// more, never a wrong answer, when they do not fit).
struct Judged {
    /// The identity of the type of the description of each verdict kept, the first `len`
    /// ones: apart from the verdicts, so that a search reads 16 bytes a verdict.
    identities: [TypeId; JUDGED_ROOM],
    /// The verdicts kept, by the rank of their identity.
    verdicts: [Kept; JUDGED_ROOM],
    /// The count of the verdicts kept.
    len: usize,
    /// The stamp of the next verdict kept.
    clock: u32,
    /// Whether a reference is reachable through each description a walk asked past its bound
    /// (`reaches`), exact, by identity: made at the first such question only, never for a
    /// value the bound admits, and kept for the walk whatever the room of the verdicts.
    beyond: Option<FastMap<TypeId, bool>>,
}

impl Judged {
    /// No verdict yet.
    const fn new() -> Self {
        Self {
            identities: [TypeId::of::<()>(); JUDGED_ROOM],
            verdicts: [Kept {
                verdict: Verdict::Cut,
                asked: false,
                at: 0,
            }; JUDGED_ROOM],
            len: 0,
            clock: 0,
            beyond: None,
        }
    }

    /// The rank of the verdict kept for the descriptions of the type `identity`.
    #[inline]
    fn rank_of(&self, identity: TypeId) -> Option<usize> {
        self.identities
            .get(..self.len)
            .unwrap_or_default()
            .iter()
            .position(|&kept| kept == identity)
    }

    /// The verdict kept for the descriptions of the type `identity`.
    fn known(&self, identity: TypeId) -> Option<Verdict> {
        self.rank_of(identity)
            .and_then(|rank| self.verdicts.get(rank))
            .map(|kept| kept.verdict)
    }

    /// Keeps `verdict` for the descriptions of the type `identity`, asked for by the walk
    /// (`asked`) or met inside a judgment.
    fn keep(&mut self, identity: TypeId, verdict: Verdict, asked: bool) {
        if let Some(same) = self
            .rank_of(identity)
            .and_then(|rank| self.verdicts.get_mut(rank))
        {
            same.verdict = verdict;
            same.asked |= asked;
            return;
        }
        let len = self.len;
        let rank = if len < JUDGED_ROOM {
            self.len += 1;
            Some(len)
        } else {
            // The oldest met inside, or, for a verdict asked for, the oldest of all.
            let kept = self.verdicts.get(..len).unwrap_or_default();
            let oldest = |inside_only: bool| {
                kept.iter()
                    .enumerate()
                    .filter(|(_, kept)| !inside_only || !kept.asked)
                    .min_by_key(|(_, kept)| kept.at)
                    .map(|(rank, _)| rank)
            };
            oldest(true).or_else(|| if asked { oldest(false) } else { None })
        };
        if let Some(rank) = rank
            && let (Some(slot), Some(kept)) =
                (self.identities.get_mut(rank), self.verdicts.get_mut(rank))
        {
            *slot = identity;
            *kept = Kept {
                verdict,
                asked,
                at: self.clock,
            };
            self.clock = self.clock.wrapping_add(1);
        }
    }

    /// Whether a reference to an entity is reachable through `desc`, exactly: what a judged
    /// walk asks past its bound (`Reach::entered_judged`). Read from the verdicts kept when one
    /// of them is exact (« yes » or « no »), or from the answers already made past the bound
    /// (`beyond`); otherwise answered by the exact walk of what `desc` reaches
    /// (`reference_table::reaches_a_reference`) and kept in `beyond`: each description answered
    /// once for the walk, never once per item of a list. Allocates past the bound only.
    fn reaches(&mut self, desc: &'static TypeDesc) -> bool {
        match self.known(desc.identity) {
            Some(Verdict::Yes) => return true,
            Some(Verdict::No) => return false,
            _ => {}
        }
        let beyond = self.beyond.get_or_insert_with(FastMap::default);
        if let Some(&reaches) = beyond.get(&desc.identity) {
            return reaches;
        }
        #[cfg(test)]
        REACHED_EXACTLY.set(REACHED_EXACTLY.get().saturating_add(1));
        let reaches = reaches_a_reference(desc);
        beyond.insert(desc.identity, reaches);
        reaches
    }

    /// Whether a value of `desc` may hold a reference to an entity, judged on its description
    /// and on every description under it, through any number of levels of composite and of
    /// containers (a list of points, a list of vertices each holding a point and a colour),
    /// or read from the verdicts kept, which the walk then has asked for. A « no » is exact; a
    /// « may hold one » sends the walk into the value.
    fn verdict(&mut self, desc: &'static TypeDesc) -> Verdict {
        let identity = desc.identity;
        if let Some(known) = self
            .rank_of(identity)
            .and_then(|rank| self.verdicts.get_mut(rank))
        {
            known.asked = true;
            return known.verdict;
        }
        #[cfg(test)]
        JUDGED.set(JUDGED.get().saturating_add(1));
        let mut composites_left = REFERENCE_DEPTH;
        let verdict = judge(desc, None, &mut composites_left, self);
        self.keep(identity, verdict, true);
        verdict
    }
}

/// A composite on the way of a judgment, and the one it was entered from.
struct Way<'a> {
    /// The identity of its type.
    identity: TypeId,
    from: Option<&'a Way<'a>>,
}

impl Way<'_> {
    /// Whether a composite of the type `identity` is on this way.
    fn passes(&self, identity: TypeId) -> bool {
        let mut on = Some(self);
        while let Some(way) = on {
            if way.identity == identity {
                return true;
            }
            on = way.from;
        }
        false
    }
}

/// The verdict on `desc`, met on `way`; each composite entered takes one of `composites_left`,
/// and none left is a cut. A composite whose verdict `judged` keeps is not entered.
///
/// The cost is bounded, without an allocation, the verdicts kept in the fixed room of `judged`:
/// at most `REFERENCE_DEPTH` composites entered (a composite met twice counted twice, one
/// already on the way of the judgment not entered again: it adds nothing), so at most 1 +
/// `REFERENCE_DEPTH` × F descriptions judged, F the fields of the widest composite. Each is
/// followed through at most `REFERENCE_DEPTH` containers, `REFERENCE_DEPTH` + 1 looks at a
/// description (the last says whether the chain goes on); its end is looked at for a first
/// field, past each variant without any, at most V + 1 looks, V the variants of the widest
/// description; then checked against at most `JUDGED_ROOM` verdicts kept and
/// `REFERENCE_DEPTH` composites on the way. Each composite entered reads its fields and
/// variants once more to judge them (F + V), and keeps its « yes » in `judged`: a look at each
/// verdict kept for its identity, then, the room full, up to two more for the oldest one (3 ×
/// `JUDGED_ROOM`). So at most (1 + `REFERENCE_DEPTH` × F) × (2 × `REFERENCE_DEPTH` +
/// `JUDGED_ROOM` + V + 2) + `REFERENCE_DEPTH` × (F + V + 3 × `JUDGED_ROOM`) looks. Past the
/// composites it may enter, or past `REFERENCE_DEPTH` containers in a row, the verdict is a
/// cut (`Long` when the chain is that of `desc` itself): a walk more, never a wrong « no ».
/// The recursion is as deep as the composites entered.
fn judge(
    desc: &'static TypeDesc,
    way: Option<&Way<'_>>,
    composites_left: &mut u32,
    judged: &mut Judged,
) -> Verdict {
    let Some(end) = past_containers(desc) else {
        return Verdict::Long;
    };
    if is_reference(end) {
        return Verdict::Yes;
    }
    if fields_of_every_variant(end).next().is_none() {
        return Verdict::No;
    }
    let identity = end.identity;
    if let Some(known) = judged.known(identity) {
        return known;
    }
    if way.is_some_and(|way| way.passes(identity)) {
        return Verdict::No;
    }
    let Some(left) = composites_left.checked_sub(1) else {
        return Verdict::Cut;
    };
    *composites_left = left;
    #[cfg(test)]
    ENTERED.set(ENTERED.get().saturating_add(1));
    let here = Way {
        identity,
        from: way,
    };
    // A field whose chain is too long cuts the judgment of this composite, whose own chain was
    // followed to its end.
    let verdict = fields_of_every_variant(end)
        .map(
            |field| match judge(field.type_desc(), Some(&here), composites_left, judged) {
                Verdict::Long => Verdict::Cut,
                verdict => verdict,
            },
        )
        .find(|&verdict| verdict != Verdict::No)
        .unwrap_or(Verdict::No);
    // A reference reached under it: exact, whatever the way, kept for the rest of the walk.
    if verdict == Verdict::Yes {
        judged.keep(identity, Verdict::Yes, false);
    }
    verdict
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred::test_chains::nested_chain;
    use crate::{Component, ComponentDecl, ComponentSet, World};

    /// Whether no value of `desc` holds a reference, by a judgment of its own.
    fn without_references(desc: &'static TypeDesc) -> bool {
        Judged::new().verdict(desc) == Verdict::No
    }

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

    /// A chain of values, each holding the next in an optional list, then in a variant: the
    /// last names an entity. A level: the field `next` (a step), the optional value (none), the
    /// item 0 (a step), then the variant `Link::Through` and its field (two steps), with a
    /// value entered for each.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.link")]
    struct Link {
        next: Option<Vec<Hop>>,
        target: Option<EntityHandle>,
    }

    /// The variant a chain goes through.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.hop")]
    enum Hop {
        #[default]
        Stop,
        Through(Link),
    }

    /// A chain `depth` levels down to a reference.
    fn link_chain(depth: u32) -> Link {
        let mut link = Link {
            next: None,
            target: Some(EntityHandle::DANGLING),
        };
        for _ in 0..depth {
            link = Link {
                next: Some(vec![Hop::Through(link)]),
                target: None,
            };
        }
        link
    }

    /// The steps down `levels` levels of a chain; `None` past what a path holds.
    fn link_steps(levels: u32) -> Option<FieldPath> {
        let mut steps = FieldPath::EMPTY;
        for _ in 0..levels {
            for step in [0, 0, 1, 0] {
                steps.push(step).ok()?;
            }
        }
        Some(steps)
    }

    /// A part judged where it will lie is refused exactly when the whole value, the part in
    /// place, is refused: the way down counted as the walk of the whole counts it, optional
    /// values and variants included (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 80), so that a refusal never
    /// comes after the write.
    #[test]
    fn a_part_judged_where_it_lies_is_refused_as_the_whole() {
        for total in 1..16_u32 {
            let whole = each_entity_reference(
                &link_chain(total),
                &mut ReferenceJudgments::new(),
                &mut String::new(),
                &mut |_, _| {},
            )
            .is_err();
            for levels in 0..=total {
                let Some(steps) = link_steps(levels) else {
                    // No path names the place of the part: the whole is past the bound too.
                    assert!(whole, "{total} levels");
                    continue;
                };
                let root = link_chain(total);
                let part = link_chain(total - levels);
                let judged = each_entity_reference_under(
                    (&root, &steps),
                    &part,
                    (&mut ReferenceJudgments::new(), &mut String::new()),
                    &mut |_, _| {},
                )
                .is_err();
                assert_eq!(judged, whole, "{total} levels, the part {levels} down");
            }
        }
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
            assert!(written.is_some(), "{steps:?}");
        }
        // A value without the field now: nothing written.
        value.many.clear();
        value.aim = Aim::Nowhere;
        for steps in [&[2, 7][..], &[3, 1, 0]] {
            let written =
                crate::storage::set_entity(&mut value, &path(steps), EntityHandle::DANGLING);
            assert!(written.is_none(), "{steps:?}");
        }
        // A number, a field absent, an optional value (it takes no step: the path ends on
        // it, as the reflection resolves it), a list named whole, a variant named whole, a
        // variant without that field, the whole value, a reference `read_only`: no reference.
        for steps in [&[4][..], &[9], &[1], &[2], &[3, 1], &[3, 0, 0], &[], &[5]] {
            assert!(!leads_to_entity(desc, &path(steps)), "{steps:?}");
        }
    }

    /// A type that contains itself twice, without any reference.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.tree")]
    struct Tree {
        left: Vec<Tree>,
        right: Vec<Tree>,
    }

    /// A reference behind a loop of two types.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.holder")]
    struct Holder {
        inner: Vec<Inner>,
        target: EntityHandle,
    }

    /// The other half of the loop: it reaches the reference through its holder.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.inner")]
    struct Inner {
        back: Vec<Holder>,
    }

    /// A number deep in a holder.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.deep_number")]
    struct DeepNumber {
        value: u32,
    }

    /// The holder of the number.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.number_holder")]
    struct NumberHolder {
        number: DeepNumber,
    }

    // A chain of distinct structures, each but the last holding the next twice, the last
    // holding a number: no reference anywhere.
    nested_chain!(#[derive(Clone, Debug, Default, PartialEq)] [left, right] { value: u32 } C00 "test.chain_00", C01 "test.chain_01", C02 "test.chain_02", C03 "test.chain_03", C04 "test.chain_04", C05 "test.chain_05", C06 "test.chain_06", C07 "test.chain_07", C08 "test.chain_08", C09 "test.chain_09", C10 "test.chain_10", C11 "test.chain_11", C12 "test.chain_12", C13 "test.chain_13", C14 "test.chain_14", C15 "test.chain_15", C16 "test.chain_16", C17 "test.chain_17", C18 "test.chain_18", C19 "test.chain_19", C20 "test.chain_20", C21 "test.chain_21", C22 "test.chain_22", C23 "test.chain_23", C24 "test.chain_24", C25 "test.chain_25", C26 "test.chain_26", C27 "test.chain_27", C28 "test.chain_28", C29 "test.chain_29", C30 "test.chain_30");

    /// A list of numbers, and nothing else.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.held_numbers")]
    struct Numbers {
        values: Vec<f32>,
    }

    impl Component for Numbers {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Numbers>();
    }

    /// A composite of numbers.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.point")]
    struct Point {
        x: f32,
        y: f32,
    }

    /// References in an optional value, a list, an enumeration and a list of optional
    /// enumerations, next to long lists that hold none.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.mixed")]
    struct Mixed {
        weights: Vec<f32>,
        points: Vec<Point>,
        maybe: Option<EntityHandle>,
        many: Vec<EntityHandle>,
        aim: Aim,
        aims: Vec<Option<Aim>>,
        count: u32,
    }

    /// A mixed value whose handles have the indices `first`, `first + 1`…, and whose long
    /// lists hold `long` items.
    fn mixed(first: u32, long: usize) -> Mixed {
        Mixed {
            weights: vec![0.5; long],
            points: vec![Point { x: 1.0, y: 2.0 }; long],
            maybe: Some(EntityHandle::first_of(first)),
            many: vec![
                EntityHandle::first_of(first + 1),
                EntityHandle::first_of(first + 2),
                EntityHandle::first_of(first + 3),
            ],
            aim: Aim::At(EntityHandle::first_of(first + 4)),
            aims: vec![
                Some(Aim::At(EntityHandle::first_of(first + 5))),
                None,
                Some(Aim::Nowhere),
            ],
            count: 9,
        }
    }

    /// Every reference is replaced, in an optional value, a list and an enumeration, and the
    /// long lists of numbers and of points are not walked: the values met do not grow with
    /// them.
    #[test]
    fn every_reference_is_replaced_and_lists_of_numbers_are_not_walked() {
        const LONG: usize = 10_000;
        const SHIFT: u32 = 1_000;
        let mut value = mixed(1, LONG);
        let before = VISITED.get();
        assert!(
            map_entity_references(&mut value, &mut |held| EntityHandle::first_of(
                held.raw().index() + SHIFT
            ))
            .is_ok()
        );
        let visited = VISITED.get() - before;
        let expected = mixed(1 + SHIFT, LONG);
        assert_eq!(
            (&value.maybe, &value.many, &value.aim, &value.aims),
            (
                &expected.maybe,
                &expected.many,
                &expected.aim,
                &expected.aims
            )
        );
        assert!(
            value == expected,
            "a part other than the references changed"
        );
        assert!(visited < 32, "{visited} values met");
    }

    /// A reference beside a long list of numbers.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.aimed_numbers")]
    struct AimedNumbers {
        target: EntityHandle,
        numbers: Vec<f32>,
    }

    /// The public walk of the references replaces the reference and enters no item of a list
    /// of numbers (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 4 (a)): the values met stay under the
    /// count of the fields, whatever the length of the list.
    #[test]
    fn map_entity_references_walks_no_item_of_a_list_of_numbers() {
        const FIELDS: u64 = 2;
        let mut value = AimedNumbers {
            target: EntityHandle::first_of(1),
            numbers: vec![0.5; 1_000],
        };
        let before = VISITED.get();
        assert!(
            crate::map_entity_references(&mut value, &mut |held| EntityHandle::first_of(
                held.raw().index() + 1
            ))
            .is_ok()
        );
        let visited = VISITED.get() - before;
        assert_eq!(value.target, EntityHandle::first_of(2));
        assert!(value.numbers.iter().all(|&number| number == 0.5));
        assert!(visited < FIELDS, "{visited} values met");
    }

    /// The walk that reads gives every reference with the path of its field, in an optional
    /// value, a list and an enumeration, and enters no item of the long lists of numbers and of
    /// points: the values met do not grow with them, as for the walk that writes.
    #[test]
    fn each_entity_reference_gives_every_reference_and_walks_no_list_of_numbers() {
        const LONG: usize = 10_000;
        let value = mixed(1, LONG);
        let mut path = String::new();
        let mut found = Vec::new();
        let before = VISITED.get();
        assert!(
            crate::each_entity_reference(
                &value,
                &mut ReferenceJudgments::new(),
                &mut path,
                &mut |held, field| {
                    found.push((field.to_owned(), held.raw().index()));
                },
            )
            .is_ok()
        );
        let visited = VISITED.get() - before;
        found.sort();
        let named = |field: &str, index: u32| (field.to_owned(), index);
        assert_eq!(
            found,
            vec![
                named("aim.0", 5),
                named("aims.0", 6),
                named("many", 2),
                named("many", 3),
                named("many", 4),
                named("maybe", 1),
            ]
        );
        assert!(visited < 32, "{visited} values met");
    }

    /// A point of a long list beside a reference: a composite of numbers.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.sample")]
    struct Sample {
        at: f32,
        level: f32,
    }

    /// A reference beside a long list of composites of numbers.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.sampled_aim")]
    struct SampledAim {
        target: RawHandle,
        samples: Vec<Sample>,
    }

    /// The walk that reads enters no item of a list of composites of numbers beside a raw
    /// handle (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md `005-projection-chargement-et-enregistrement.md` A25.6): the values met stay under the count
    /// of the fields, whatever the length of the list.
    #[test]
    fn each_entity_reference_walks_no_item_of_a_list_of_composites_of_numbers() {
        const FIELDS: u64 = 2;
        let value = SampledAim {
            target: EntityHandle::first_of(7).raw(),
            samples: vec![
                Sample {
                    at: 0.5,
                    level: 1.0,
                };
                100_000
            ],
        };
        let mut path = String::new();
        let mut found = Vec::new();
        let before = VISITED.get();
        assert!(
            crate::each_entity_reference(
                &value,
                &mut ReferenceJudgments::new(),
                &mut path,
                &mut |held, field| {
                    found.push((field.to_owned(), held));
                },
            )
            .is_ok()
        );
        let visited = VISITED.get() - before;
        assert_eq!(
            found,
            vec![("target".to_owned(), EntityHandle::first_of(7))]
        );
        assert!(visited < FIELDS, "{visited} values met");
    }

    /// Verdicts kept from one value to the next (the rows of a column): the second value of the
    /// same type is judged no more than the first, and gives the same references. When the room
    /// the build gives the verdicts held every verdict the first value made, none giving way to
    /// another, the second is read without a judgment; with less room, the verdicts that gave
    /// way are judged again, never more.
    #[test]
    fn kept_judgments_judge_a_second_value_of_a_type_no_more() {
        let first = mixed(1, 8);
        let second = mixed(11, 8);
        let mut judgments = ReferenceJudgments::new();
        let mut path = String::new();
        let mut read = |value: &Mixed, judgments: &mut ReferenceJudgments| {
            let mut found = Vec::new();
            let before = JUDGED.get();
            assert!(
                crate::each_entity_reference(value, judgments, &mut path, &mut |held, _| {
                    found.push(held.raw().index());
                })
                .is_ok()
            );
            found.sort_unstable();
            (found, JUDGED.get() - before)
        };
        let (_, judged_first) = read(&first, &mut judgments);
        // Each verdict kept took a stamp of the clock; one that gave way left its place to a
        // later one: more stamps than places filled.
        let kept = &judgments.judged;
        let none_gave_way = usize::try_from(kept.clock).is_ok_and(|stamps| stamps == kept.len);
        let (found, judged_second) = read(&second, &mut judgments);
        assert!(judged_first > 0, "the first value judged");
        assert!(
            judged_second <= judged_first,
            "{judged_second} judgments after {judged_first}"
        );
        if none_gave_way {
            assert_eq!(judged_second, 0, "the verdicts kept");
        }
        assert_eq!(found, vec![11, 12, 13, 14, 15, 16]);
    }

    /// An entity held as a raw handle: the other type of the kind « reference to an entity ».
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.raw_aim")]
    struct RawAim {
        target: RawHandle,
    }

    /// Its starting value: a raw handle has none of its own.
    impl Default for RawAim {
        fn default() -> Self {
            Self {
                target: EntityHandle::DANGLING.raw(),
            }
        }
    }

    impl Component for RawAim {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<RawAim>();
    }

    static RAW_TYPES: ComponentSet = ComponentSet {
        module: "test",
        components: &[RawAim::DECL, Numbers::DECL],
    };

    /// A world of the raw references and of the lists of numbers, with one writer, its round
    /// begun for one block.
    fn raw_world() -> Result<(World, crate::WriterId), EcsError> {
        let mut registry = crate::TypeRegistry::new();
        registry.declare(&RAW_TYPES);
        let mut world = crate::test_support::test_world(registry)?;
        let writer = world.add_writer(crate::SystemId(t3dd_tasks::NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        Ok((world, writer))
    }

    /// The entity of the one row of `Numbers` in `world`.
    fn numbers_entity(world: &mut World) -> Result<EntityHandle, EcsError> {
        let mut state = crate::query::QueryState::<&Numbers>::new(world.types())?;
        let since = world.version();
        let mut found = Vec::new();
        world
            .query(&mut state, since)?
            .for_each_chunk(|view| found.extend_from_slice(view.entities()))?;
        match found.as_slice() {
            [entity] => Ok(*entity),
            _ => Err(EcsError::NoSuchRow),
        }
    }

    /// A raw handle that names a pending entity in a value created with it takes the handle of
    /// that entity at the application, as an `EntityHandle` does (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 4 (b)).
    #[test]
    fn a_raw_handle_field_takes_its_entity() -> Result<(), EcsError> {
        let (mut world, writer) = raw_world()?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            let made = deferred.create(&mut crate::ReflectedValues(&[(
                Numbers::DECL,
                &Numbers::default(),
            )]));
            let aim = RawAim {
                target: crate::deferred::lanes::pending_handle_of(made.rank()).raw(),
            };
            deferred.create(&mut crate::ReflectedValues(&[(RawAim::DECL, &aim)]));
        })?;
        assert_eq!(world.write_queued_now()?.refused, 0);
        let made = numbers_entity(&mut world)?;
        let mut state = crate::query::QueryState::<&RawAim>::new(world.types())?;
        let since = world.version();
        let mut targets = Vec::new();
        world
            .query(&mut state, since)?
            .for_each(|aim| targets.push(aim.target))?;
        assert_eq!(targets, [made.raw()]);
        Ok(())
    }

    /// A reference set by its path on a field held as a raw handle is written, nothing refused
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 4 (b)): the path is judged by the kind of its end.
    #[test]
    fn a_reference_set_by_path_on_a_raw_handle_field_is_written() -> Result<(), EcsError> {
        let (mut world, writer) = raw_world()?;
        let holder = world.create_now(&mut crate::ReflectedValues(&[(
            RawAim::DECL,
            &RawAim {
                target: EntityHandle::DANGLING.raw(),
            },
        )]))?;
        let key = world
            .types()
            .key_of::<RawAim>()
            .ok_or(EcsError::UnknownType)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            let made = deferred.create(&mut crate::ReflectedValues(&[(
                Numbers::DECL,
                &Numbers::default(),
            )]));
            deferred.set_ref(holder, key, path(&[0]), made);
        })?;
        assert_eq!(world.write_queued_now()?.refused, 0);
        let made = numbers_entity(&mut world)?;
        let read = world.read_reflected(holder, key)?;
        let aim = t3dd_reflect::value_as::<RawAim>(&*read).ok_or(EcsError::WrongType)?;
        assert_eq!(aim.target, made.raw());
        Ok(())
    }

    /// The descriptions that hold no reference, judged without a walk of the value; a
    /// reference anywhere under composites, or behind containers, is seen.
    #[test]
    fn a_description_without_references_is_told_apart() {
        assert!(without_references(<Vec<f32> as Reflected>::TYPE_DESC));
        assert!(without_references(<Vec<Point> as Reflected>::TYPE_DESC));
        // Two containers in a row, followed as soon as the build lets a chain hold two.
        assert_eq!(
            without_references(<Option<Vec<u32>> as Reflected>::TYPE_DESC),
            REFERENCE_DEPTH >= 2
        );
        assert!(!without_references(<EntityHandle as Reflected>::TYPE_DESC));
        assert!(!without_references(
            <Vec<Option<EntityHandle>> as Reflected>::TYPE_DESC
        ));
        assert!(!without_references(<Aim as Reflected>::TYPE_DESC));
        assert!(!without_references(<Vec<Aim> as Reflected>::TYPE_DESC));
        assert!(!without_references(<Mixed as Reflected>::TYPE_DESC));
        assert!(!without_references(<Vec<Outer> as Reflected>::TYPE_DESC));
        assert!(!without_references(<Holder as Reflected>::TYPE_DESC));
        assert!(!without_references(<Inner as Reflected>::TYPE_DESC));
        // Two levels of composite, judged as soon as the build lets a judgment enter two.
        assert_eq!(
            without_references(<NumberHolder as Reflected>::TYPE_DESC),
            REFERENCE_DEPTH >= 2
        );
        assert_eq!(
            without_references(<Vec<Vertex> as Reflected>::TYPE_DESC),
            REFERENCE_DEPTH >= 2
        );
        // A type that contains itself twice is judged through its loop: entered once on the
        // way, known again by its identity whatever the address of the description its fields
        // name, so one composite is room enough.
        let mut composites = 1;
        assert_eq!(
            judge(
                <Tree as Reflected>::TYPE_DESC,
                None,
                &mut composites,
                &mut Judged::new()
            ),
            Verdict::No
        );
    }

    /// A chain of distinct types, each holding the next twice, 31 composites deep: the
    /// judgment enters at most `REFERENCE_DEPTH` composites, then answers « may hold one ».
    #[test]
    fn a_judgment_enters_at_most_the_composites_of_the_build() {
        let before = ENTERED.get();
        assert!(!without_references(<C00 as Reflected>::TYPE_DESC));
        let entered = ENTERED.get() - before;
        assert!(entered <= u64::from(REFERENCE_DEPTH), "{entered} entered");
    }

    /// The descriptions of `u32` under 0 to 33 lists: the one of rank `n` is behind `n`
    /// containers.
    fn nested_lists() -> Vec<&'static TypeDesc> {
        macro_rules! nested {
            ($descs:ident, $ty:ty;) => {
                $descs.push(<$ty as Reflected>::TYPE_DESC);
            };
            ($descs:ident, $ty:ty; $head:tt $($tail:tt)*) => {
                $descs.push(<$ty as Reflected>::TYPE_DESC);
                nested!($descs, Vec<$ty>; $($tail)*);
            };
        }
        let mut descs = Vec::new();
        nested!(descs, u32; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33);
        descs
    }

    /// A chain of exactly `REFERENCE_DEPTH` containers is followed to its end; one more is not.
    #[test]
    fn a_chain_of_containers_is_followed_to_the_depth_of_the_build() -> Result<(), &'static str> {
        let descs = nested_lists();
        let depth = usize::try_from(REFERENCE_DEPTH).map_err(|_| "the depth")?;
        let at_depth = descs.get(depth).ok_or("the chain at the depth")?;
        let past_depth = descs.get(depth + 1).ok_or("the chain past the depth")?;
        assert_eq!(
            past_containers(at_depth).map(|end| end.stable_name),
            Some(<u32 as Reflected>::TYPE_DESC.stable_name)
        );
        assert!(without_references(at_depth));
        assert!(past_containers(past_depth).is_none());
        assert!(!without_references(past_depth));
        Ok(())
    }

    /// A colour, a composite of numbers.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.colour")]
    struct Colour {
        r: f32,
        g: f32,
        b: f32,
    }

    /// A vertex: a position (a list of three numbers) and a colour, two levels of composite.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.vertex")]
    struct Vertex {
        position: [f32; 3],
        colour: Colour,
    }

    /// A mesh: a long list of vertices next to a reference.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.mesh")]
    struct Mesh {
        vertices: Vec<Vertex>,
        target: EntityHandle,
    }

    /// A list of vertices, composites in composites, is not walked: the values entered do not
    /// grow with it, and the reference beside it is replaced.
    #[test]
    fn a_list_of_nested_composites_is_not_walked() {
        const LONG: usize = 1_000;
        let mut mesh = Mesh {
            vertices: vec![Vertex::default(); LONG],
            target: EntityHandle::first_of(1),
        };
        let before = VISITED.get();
        assert!(
            map_entity_references(&mut mesh, &mut |held| EntityHandle::first_of(
                held.raw().index() + 1
            ))
            .is_ok()
        );
        let visited = VISITED.get() - before;
        assert_eq!(mesh.target, EntityHandle::first_of(2));
        if REFERENCE_DEPTH >= 2 {
            assert!(visited < 8, "{visited} values entered");
        }
    }

    /// The items of a list share their description: the list is not judged again, and the
    /// fields of its items are judged once each, whatever the count of its items.
    #[test]
    fn a_list_is_judged_once() {
        let judged = |count: u32| {
            let mut items: Vec<Outer> = (0..count).map(outer).collect();
            let before = JUDGED.get();
            assert!(
                map_entity_references(&mut items, &mut |held| EntityHandle::first_of(
                    held.raw().index() + 1
                ))
                .is_ok()
            );
            assert!(
                items
                    .iter()
                    .zip(1..)
                    .all(|(item, index)| *item == outer(index))
            );
            JUDGED.get() - before
        };
        // The items at the head, then the colour: the judgment of the items enters three
        // composites (the item, the colour, the wrap) on its way to the reference, and the wrap
        // is read back from it. A build that lets it enter fewer cuts it before the wrap, and
        // one that keeps fewer than these three verdicts loses the wrap: judged then on its
        // own. Kept from one item to the next as soon as the build lets a judgment enter two
        // composites and gives the verdicts the fields ask for room (two of them).
        let one = judged(1);
        assert_eq!(
            one,
            if REFERENCE_DEPTH >= 3 && JUDGED_ROOM >= 3 {
                2
            } else {
                3
            }
        );
        if REFERENCE_DEPTH >= 2 && JUDGED_ROOM >= 2 {
            assert_eq!(judged(100), one);
        }
    }

    /// A second description of `Outer`, at an address of its own: what the compiler may give a
    /// constant in another place (a build without incremental compilation does). A former name
    /// more, so that no build folds it into the first; the same type, so the same identity.
    static OUTER_COPY: TypeDesc =
        <Outer as Reflected>::TYPE_DESC.with_aliases(&["test.former_outer"]);

    /// An `Outer` whose reference names the entity `index`.
    fn outer(index: u32) -> Outer {
        Outer {
            colour: Colour::default(),
            wrap: Wrap {
                target: EntityHandle::first_of(index),
            },
        }
    }

    /// A type is judged once, whatever the address of its description: the verdict on one
    /// copy is the verdict on the other, kept by the identity of the type; and two lists of
    /// composites, whose descriptions share their name and their shape, keep a verdict each.
    #[test]
    fn a_type_is_judged_once_whatever_the_address_of_its_description() {
        let own = <Outer as Reflected>::TYPE_DESC;
        assert!(!core::ptr::eq(own, &OUTER_COPY));
        assert!(own.same_type(&OUTER_COPY));
        let judged = &mut Judged::new();
        let before = JUDGED.get();
        let verdict = judged.verdict(own);
        assert_ne!(verdict, Verdict::No);
        assert_eq!(judged.verdict(&OUTER_COPY), verdict);
        assert_eq!(JUDGED.get() - before, 1, "the copy judged again");
        // The same name, the same shape, two types: never one verdict for both.
        let numbers = <Vec<Colour> as Reflected>::TYPE_DESC;
        let wraps = <Vec<Wrap> as Reflected>::TYPE_DESC;
        assert_eq!(numbers.shape_hash, wraps.shape_hash);
        assert!(!numbers.same_type(wraps));
        assert_eq!(judged.verdict(numbers), Verdict::No);
        assert_ne!(judged.verdict(wraps), Verdict::No);
    }

    /// `OUTER_COPY`.
    fn outer_copy() -> &'static TypeDesc {
        &OUTER_COPY
    }

    /// The item of a list of `Outer`, named by `OUTER_COPY`.
    static OUTER_ITEM_COPY: [FieldDesc; 1] = [FieldDesc {
        kind: outer_copy,
        ..<Vec<Outer> as Reflected>::TYPE_DESC.fields[0]
    }];

    /// A second description of a list of `Outer`, at an address of its own, whose items are
    /// named by `OUTER_COPY`: the descriptions the walk meets are other copies than those its
    /// values give.
    static OUTER_LIST_COPY: TypeDesc = TypeDesc {
        fields: &OUTER_ITEM_COPY,
        ..*<Vec<Outer> as Reflected>::TYPE_DESC
    };

    /// A list of `Outer` that gives `OUTER_LIST_COPY` as its description when `copied`, its
    /// own otherwise: one type, two addresses for its description.
    struct Retold {
        items: Vec<Outer>,
        copied: bool,
    }

    impl Retold {
        /// `count` items, the reference of the item of rank `n` to the entity `n + 1`.
        fn of(count: u32, copied: bool) -> Self {
            Self {
                items: (1..=count).map(outer).collect(),
                copied,
            }
        }
    }

    impl Reflect for Retold {
        fn type_desc(&self) -> &'static TypeDesc {
            if self.copied {
                &OUTER_LIST_COPY
            } else {
                <Vec<Outer> as Reflected>::TYPE_DESC
            }
        }
        fn field(&self, index: usize) -> Option<&dyn Reflect> {
            self.items.field(index)
        }
        fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
            self.items.field_mut(index)
        }
        fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
            self.items.set_from(other)
        }
        fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
            self.items.visit(visitor);
        }
        fn item_count(&self) -> usize {
            self.items.item_count()
        }
    }

    /// A list of `Outer` described by a copy at another address, walked from end to end by
    /// both walks: every reference found, and the judgments those of the list its own
    /// description names, kept by the identity of each type.
    #[test]
    fn a_list_described_by_a_copy_is_walked_from_end_to_end() {
        assert!(!core::ptr::eq(
            &OUTER_LIST_COPY,
            <Vec<Outer> as Reflected>::TYPE_DESC
        ));
        // The walk that writes: every reference replaced, judged as `a_list_is_judged_once`.
        let written = |count: u32| {
            let mut list = Retold::of(count, true);
            let before = JUDGED.get();
            assert!(
                map_entity_references(&mut list, &mut |held| EntityHandle::first_of(
                    held.raw().index() + 1
                ))
                .is_ok()
            );
            assert!(
                list.items
                    .iter()
                    .zip(2..)
                    .all(|(item, index)| *item == outer(index))
            );
            JUDGED.get() - before
        };
        let one = written(1);
        assert_eq!(
            one,
            if REFERENCE_DEPTH >= 3 && JUDGED_ROOM >= 3 {
                2
            } else {
                3
            }
        );
        if REFERENCE_DEPTH >= 2 && JUDGED_ROOM >= 2 {
            assert_eq!(written(100), one);
        }
        // The walk that reads, its verdicts kept from one value to the next: the list on its
        // own description, then on the copy, whose types were all judged already.
        let judgments = &mut ReferenceJudgments::new();
        let path = &mut String::new();
        let mut read = |list: &Retold| {
            let mut held = Vec::new();
            let before = JUDGED.get();
            assert!(
                each_entity_reference(list, judgments, path, &mut |entity, at| {
                    held.push((entity, at.to_owned()));
                })
                .is_ok()
            );
            (JUDGED.get() - before, held)
        };
        let expected = |count: u32| -> Vec<(EntityHandle, String)> {
            (1..=count)
                .map(|index| (EntityHandle::first_of(index), "wrap.target".to_owned()))
                .collect()
        };
        let (first, held) = read(&Retold::of(3, false));
        assert!(first > 0);
        assert_eq!(held, expected(3));
        let (second, held) = read(&Retold::of(4, true));
        if REFERENCE_DEPTH >= 3 && JUDGED_ROOM >= 3 {
            assert_eq!(second, 0, "the copy judged {second} descriptions");
        }
        assert_eq!(held, expected(4));
    }

    /// A verdict kept takes one `u64`, its identity two more: the verdicts of a walk stay small
    /// on the stack, and a search reads the identities alone.
    #[test]
    fn a_verdict_kept_stays_small() {
        assert!(
            size_of::<Kept>() <= size_of::<u64>(),
            "{} bytes",
            size_of::<Kept>()
        );
        assert!(size_of::<TypeId>() <= 2 * size_of::<u64>());
    }

    /// Distinct structures, each holding a reference.
    macro_rules! wraps {
        ($($name:ident $tag:tt),*) => {
            $(
                #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
                #[reflect(name = $tag)]
                struct $name {
                    target: EntityHandle,
                }
            )*
        };
    }

    wraps!(W1 "test.wrap_1", W2 "test.wrap_2", W3 "test.wrap_3", W4 "test.wrap_4", W5 "test.wrap_5", W6 "test.wrap_6", W7 "test.wrap_7", W8 "test.wrap_8", W9 "test.wrap_9");

    /// A composite of nine lists of distinct structures, each holding a reference: its fields
    /// ask for nine verdicts, whose judgments each meet one more « yes » inside.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.wide")]
    struct Wide {
        w1: Vec<W1>,
        w2: Vec<W2>,
        w3: Vec<W3>,
        w4: Vec<W4>,
        w5: Vec<W5>,
        w6: Vec<W6>,
        w7: Vec<W7>,
        w8: Vec<W8>,
        w9: Vec<W9>,
    }

    /// A wide composite whose references all are `EntityHandle::first_of(index)`.
    fn wide(index: u32) -> Wide {
        let target = EntityHandle::first_of(index);
        Wide {
            w1: vec![W1 { target }],
            w2: vec![W2 { target }],
            w3: vec![W3 { target }],
            w4: vec![W4 { target }],
            w5: vec![W5 { target }],
            w6: vec![W6 { target }],
            w7: vec![W7 { target }],
            w8: vec![W8 { target }],
            w9: vec![W9 { target }],
        }
    }

    /// The verdicts the fields of the items of a list ask for stay from one item to the next,
    /// whatever the « yes » their judgments meet inside: the judgments of a list of wide
    /// composites do not grow with its items, as soon as the room holds the verdicts asked for
    /// (the items and the nine fields).
    #[test]
    fn the_verdicts_of_the_fields_stay_from_one_item_to_the_next() {
        let judged = |count: u32| {
            let mut items: Vec<Wide> = (0..count).map(wide).collect();
            let before = JUDGED.get();
            assert!(
                map_entity_references(&mut items, &mut |held| EntityHandle::first_of(
                    held.raw().index() + 1
                ))
                .is_ok()
            );
            assert!(
                items
                    .iter()
                    .zip(1..)
                    .all(|(item, index)| *item == wide(index))
            );
            JUDGED.get() - before
        };
        let one = judged(1);
        let many = judged(100);
        if JUDGED_ROOM >= 10 {
            assert_eq!(many, one, "{many} judgments for 100 items, {one} for one");
        }
    }

    /// A wrap next to nine lists of distinct structures, each holding a reference: the
    /// judgment of the composite meets the « yes » of the wrap inside, before its field asks
    /// for it.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.headed")]
    struct Headed {
        head: Wrap,
        w1: Vec<W1>,
        w2: Vec<W2>,
        w3: Vec<W3>,
        w4: Vec<W4>,
        w5: Vec<W5>,
        w6: Vec<W6>,
        w7: Vec<W7>,
        w8: Vec<W8>,
        w9: Vec<W9>,
    }

    /// A headed composite whose references all are `EntityHandle::first_of(index)`.
    fn headed(index: u32) -> Headed {
        let target = EntityHandle::first_of(index);
        Headed {
            head: Wrap { target },
            w1: vec![W1 { target }],
            w2: vec![W2 { target }],
            w3: vec![W3 { target }],
            w4: vec![W4 { target }],
            w5: vec![W5 { target }],
            w6: vec![W6 { target }],
            w7: vec![W7 { target }],
            w8: vec![W8 { target }],
            w9: vec![W9 { target }],
        }
    }

    /// A « yes » met inside a judgment, then asked for by a field, stays as one asked for: the
    /// judgments of a list of composites whose fields ask for more verdicts than the room holds
    /// with those met inside (twenty) do not grow with its items, as soon as the room holds the
    /// verdicts asked for (the items, the head and the nine lists).
    #[test]
    fn a_yes_met_inside_then_asked_for_stays() {
        let judged = |count: u32| {
            let mut items: Vec<Headed> = (0..count).map(headed).collect();
            let before = JUDGED.get();
            assert!(
                map_entity_references(&mut items, &mut |held| EntityHandle::first_of(
                    held.raw().index() + 1
                ))
                .is_ok()
            );
            assert!(
                items
                    .iter()
                    .zip(1..)
                    .all(|(item, index)| *item == headed(index))
            );
            JUDGED.get() - before
        };
        let one = judged(1);
        let many = judged(100);
        if JUDGED_ROOM >= 11 {
            assert_eq!(many, one, "{many} judgments for 100 items, {one} for one");
        }
    }

    /// The inner lists of a list of lists share what the walk knows of their chain of
    /// containers: the chains followed do not grow with their count.
    #[test]
    fn the_inner_lists_of_a_list_of_lists_follow_no_chain_of_their_own() {
        let followed = |count: u32| {
            let mut lists: Vec<Vec<Wrap>> = (0..count)
                .map(|index| {
                    vec![Wrap {
                        target: EntityHandle::first_of(index),
                    }]
                })
                .collect();
            let before = FOLLOWED.get();
            assert!(
                map_entity_references(&mut lists, &mut |held| EntityHandle::first_of(
                    held.raw().index() + 1
                ))
                .is_ok()
            );
            assert!(
                lists
                    .iter()
                    .flatten()
                    .zip(1..)
                    .all(|(wrap, index)| wrap.target == EntityHandle::first_of(index))
            );
            FOLLOWED.get() - before
        };
        let one = followed(1);
        let many = followed(100);
        assert_eq!(
            many, one,
            "{many} chains followed for 100 lists, {one} for one"
        );
    }

    /// A reference two levels of composite down.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.wrap")]
    struct Wrap {
        target: EntityHandle,
    }

    /// The composite that holds it, next to a colour without any.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.outer")]
    struct Outer {
        colour: Colour,
        wrap: Wrap,
    }

    /// Never a wrong « no »: a reference two levels of composite down in the items of a list is
    /// replaced in every item.
    #[test]
    fn a_reference_under_two_composites_in_a_list_is_replaced() {
        let mut items: Vec<Outer> = (0..4).map(outer).collect();
        assert!(
            map_entity_references(&mut items, &mut |held| EntityHandle::first_of(
                held.raw().index() + 10
            ))
            .is_ok()
        );
        let expected: Vec<Outer> = (10..14).map(outer).collect();
        assert_eq!(items, expected);
    }

    /// A chain of distinct structures, each but the last holding the next once, the last
    /// holding a reference.
    macro_rules! nest {
        ($last:ident $last_name:tt) => {
            #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $last_name)]
            struct $last {
                target: EntityHandle,
            }

            impl $last {
                /// The chain from here, holding `target` at its end.
                fn holding(target: EntityHandle) -> Self {
                    Self { target }
                }

                /// The reference at the end of the chain.
                fn target(&self) -> EntityHandle {
                    self.target
                }
            }
        };
        ($first:ident $first_name:tt, $next:ident $next_name:tt $(, $rest:ident $rest_name:tt)*) => {
            #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $first_name)]
            struct $first {
                inner: $next,
            }

            impl $first {
                /// The chain from here, holding `target` at its end.
                fn holding(target: EntityHandle) -> Self {
                    Self {
                        inner: $next::holding(target),
                    }
                }

                /// The reference at the end of the chain.
                fn target(&self) -> EntityHandle {
                    self.inner.target()
                }
            }

            nest!($next $next_name $(, $rest $rest_name)*);
        };
    }

    nest!(N0 "test.nest_0", N1 "test.nest_1", N2 "test.nest_2", N3 "test.nest_3", N4 "test.nest_4", N5 "test.nest_5", N6 "test.nest_6", N7 "test.nest_7");

    /// A reference at the end of 8 levels of composite is replaced, and the walk judges each
    /// description once: the composites its judgments enter grow with the levels, not with
    /// their square (one per level under the first when the build lets a judgment enter them all and
    /// keep a verdict for each; the rest of the chain at each level with a smaller room;
    /// `REFERENCE_DEPTH` per level when the depth cuts the chain).
    #[test]
    fn a_walk_judges_each_description_once() {
        const LEVELS: u64 = 8;
        let mut value = N0::holding(EntityHandle::first_of(1));
        let before = ENTERED.get();
        assert!(
            map_entity_references(&mut value, &mut |held| EntityHandle::first_of(
                held.raw().index() + 1
            ))
            .is_ok()
        );
        let entered = ENTERED.get() - before;
        assert_eq!(value.target(), EntityHandle::first_of(2));
        let depth = u64::from(REFERENCE_DEPTH);
        let room = u64::try_from(JUDGED_ROOM).unwrap_or(u64::MAX);
        // A room of `LEVELS - 1` keeps a verdict for each composite under the first; a smaller
        // one judges again what it lost, at most the rest of the chain at each level.
        let most = if depth < LEVELS {
            LEVELS * depth
        } else if room + 1 >= LEVELS {
            LEVELS - 1
        } else {
            LEVELS * (LEVELS - 1) / 2
        };
        assert!(entered <= most, "{entered} composites entered");
    }

    /// `inner` under one list per token after it.
    macro_rules! lists {
        ($inner:expr;) => {
            $inner
        };
        ($inner:expr; $head:tt $($tail:tt)*) => {
            vec![lists!($inner; $($tail)*)]
        };
    }

    /// `inner` under one optional value per token after it.
    macro_rules! options {
        ($inner:expr;) => {
            $inner
        };
        ($inner:expr; $head:tt $($tail:tt)*) => {
            Some(options!($inner; $($tail)*))
        };
    }

    /// A list behind more containers than the deepest build follows, its last one long: the
    /// walk judges the items of each list it enters past the depth, once, and stops at the
    /// first that holds no reference. A reference at the end of such a chain of optional
    /// values, which take no step of a path, is replaced; at the end of such a chain of lists,
    /// 33 steps, more than a path holds, the value is refused (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34
    /// point 13).
    #[test]
    fn the_items_of_a_list_cut_by_depth_are_judged_once() {
        const LONG: usize = 1_000;
        // 33 containers, one more than the deepest build follows: the last list, of numbers,
        // under 32 lists.
        let mut numbers = lists!(vec![0_u32; LONG]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        let before = VISITED.get();
        assert!(
            map_entity_references(&mut numbers, &mut |held| EntityHandle::first_of(
                held.raw().index() + 1
            ))
            .is_ok()
        );
        let visited = VISITED.get() - before;
        // Entered: each list whose items' chain is cut, from 33 containers down to
        // `REFERENCE_DEPTH` + 2; the items of the next, `REFERENCE_DEPTH` containers, are
        // judged « no », and it is not entered.
        let containers = crate::settings::REFERENCE_DEPTH_MOST + 1;
        let most = containers - u64::from(REFERENCE_DEPTH) - 1;
        assert!(visited <= most, "{visited} values entered");
        let mut references = options!(vec![EntityHandle::first_of(1)]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        assert!(
            map_entity_references(&mut references, &mut |held| EntityHandle::first_of(
                held.raw().index() + 1
            ))
            .is_ok()
        );
        let expected = options!(vec![EntityHandle::first_of(2)]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        assert_eq!(references, expected);
        let mut too_deep = lists!(vec![EntityHandle::first_of(1)]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        assert_eq!(
            map_entity_references(&mut too_deep, &mut |held| held),
            Err(EcsError::Reflect(ReflectError::PathTooLong))
        );
    }

    /// `inner` under one optional value per token after it, as a type.
    macro_rules! options_of {
        ($inner:ty;) => {
            $inner
        };
        ($inner:ty; $head:tt $($tail:tt)*) => {
            Option<options_of!($inner; $($tail)*)>
        };
    }

    /// References in lists of composites, an optional value, an enumeration and a list behind
    /// more containers than the deepest build follows (optional values, which take no step of
    /// a path).
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.tangled")]
    struct Tangled {
        outers: Vec<Outer>,
        aims: Vec<Option<Aim>>,
        maybe: Option<Wrap>,
        aim: Aim,
        deep: options_of!(Vec<EntityHandle>; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32),
    }

    /// A tangled value whose references all are `EntityHandle::first_of(index)`, its lists of composites
    /// holding `long` items.
    fn tangled(index: u32, long: usize) -> Tangled {
        let target = EntityHandle::first_of(index);
        Tangled {
            outers: vec![outer(index); long],
            aims: vec![Some(Aim::At(target)), None, Some(Aim::Nowhere)],
            maybe: Some(Wrap { target }),
            aim: Aim::At(target),
            deep: options!(vec![target]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32),
        }
    }

    /// The judged walk of the references of a value, run for each value a document renumbers,
    /// makes no allocation: its verdicts are kept on the stack, whatever the shapes it meets.
    #[test]
    fn replacing_references_allocates_nothing() {
        const LONG: usize = 100;
        let mut value = tangled(1, LONG);
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            assert!(
                map_entity_references(&mut value, &mut |held| EntityHandle::first_of(
                    held.raw().index() + 1
                ))
                .is_ok()
            );
        });
        assert_eq!(value, tangled(2, LONG));
        assert_eq!(allocations, 0);
    }

    /// A value that owns memory.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.trail")]
    struct Trail {
        points: Vec<u32>,
    }

    /// The queue of `T` behind `queue`.
    fn values_of<T: Reflected>(queue: &mut dyn ValueQueue) -> Result<&mut Values<T>, EcsError> {
        (queue as &mut dyn Any)
            .downcast_mut::<Values<T>>()
            .ok_or(EcsError::WrongType)
    }

    /// Copies the value `index` of `queue` and takes the copy out of the spare slot, as the
    /// node that places it does; the allocations it made.
    fn copy_and_take<T: Reflected>(
        queue: &mut dyn ValueQueue,
        index: u32,
        taken: &mut Vec<T>,
    ) -> Result<u64, EcsError> {
        let mut copied = Err(EcsError::NoComponent);
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            copied = queue
                .copy_to_spare(index)
                .and_then(|slot| take::<T>(slot).ok_or(EcsError::WrongType));
        });
        taken.push(copied?);
        Ok(allocations)
    }

    /// The value an `Option<T>` behind `slot` holds, taken.
    fn take<T: 'static>(slot: &mut dyn Any) -> Option<T> {
        slot.downcast_mut::<Option<T>>().and_then(Option::take)
    }

    /// A trail of one point, `at`.
    fn trail(at: u32) -> Trail {
        Trail { points: vec![at] }
    }

    /// Values are ranked in the order they are pushed; a slot gives its value once; a type
    /// that does not copy refuses a copy.
    #[test]
    fn pushed_values_are_ranked_and_taken_once() -> Result<(), EcsError> {
        let mut queue = value_queue_for::<Trail>();
        let values = values_of::<Trail>(&mut *queue)?;
        assert_eq!(values.push(trail(1))?, 0);
        assert_eq!(values.push(trail(2))?, 1);
        assert!(!queue.copies());
        let slot = queue.slot_mut(1).ok_or(EcsError::NoComponent)?;
        assert_eq!(take::<Trail>(slot), Some(trail(2)));
        assert!(queue.get(1).is_none());
        assert!(queue.value(1).is_none());
        assert!(queue.slot_mut(2).is_none());
        assert!(matches!(queue.copy_to_spare(0), Err(EcsError::NotCopyable)));
        let slot = queue.slot_mut(0).ok_or(EcsError::NoComponent)?;
        assert_eq!(take::<Trail>(slot), Some(trail(1)));
        Ok(())
    }

    /// A copy left in the spare slot is replaced by the next one; a rank without a value, out
    /// of the queue or already taken, gives no copy.
    #[test]
    fn a_copy_replaces_the_one_left_in_the_spare_slot() -> Result<(), EcsError> {
        let mut queue = value_queue_cloned_for::<Trail>();
        let values = values_of::<Trail>(&mut *queue)?;
        let first = values.push(trail(1))?;
        let second = values.push(trail(2))?;
        assert!(queue.copies());
        queue.copy_to_spare(first)?;
        let slot = queue.copy_to_spare(second)?;
        assert_eq!(take::<Trail>(slot), Some(trail(2)));
        assert!(matches!(queue.copy_to_spare(2), Err(EcsError::NoComponent)));
        let slot = queue.slot_mut(first).ok_or(EcsError::NoComponent)?;
        assert_eq!(take::<Trail>(slot), Some(trail(1)));
        assert!(matches!(
            queue.copy_to_spare(first),
            Err(EcsError::NoComponent)
        ));
        Ok(())
    }

    /// `clear` empties the queue and its spare slot and keeps the capacity of its rows: the
    /// pushes of the next step allocate nothing.
    #[test]
    fn clear_keeps_the_capacity_of_the_rows() -> Result<(), EcsError> {
        const ROWS: u32 = 8;
        let mut queue = value_queue_cloned_for::<Trail>();
        for at in 0..ROWS {
            values_of::<Trail>(&mut *queue)?.push(trail(at))?;
        }
        queue.copy_to_spare(0)?;
        let held = queue.held();
        queue.clear();
        assert_eq!(queue.held(), held);
        assert!(queue.get(0).is_none());
        assert!(values_of::<Trail>(&mut *queue)?.spare.is_none());
        let mut next: Vec<Trail> = (0..ROWS).map(trail).collect();
        let values = values_of::<Trail>(&mut *queue)?;
        let mut ranks = Ok(0);
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            for value in next.drain(..) {
                ranks = values.push(value);
            }
        });
        assert_eq!(allocations, 0);
        assert_eq!(ranks?, ROWS - 1);
        Ok(())
    }

    /// `held` counts the rows only, the spare slot never, full or empty: `trim` gives back
    /// what `held` said, empties the spare slot, and nothing is held after it.
    #[test]
    fn trim_gives_back_what_held_counts_and_empties_the_spare_slot() -> Result<(), EcsError> {
        let slot = u64::try_from(size_of::<Option<Trail>>()).unwrap_or(u64::MAX);
        let mut queue = value_queue_cloned_for::<Trail>();
        let rank = values_of::<Trail>(&mut *queue)?.push(Trail { points: vec![1, 2] })?;
        let rows =
            u64::try_from(values_of::<Trail>(&mut *queue)?.rows.capacity()).unwrap_or(u64::MAX);
        assert_eq!(queue.held(), rows * slot);
        queue.copy_to_spare(rank)?;
        assert_eq!(queue.held(), rows * slot);
        assert_eq!(queue.trim(&mut RoomToFree::default()), rows * slot);
        assert!(values_of::<Trail>(&mut *queue)?.spare.is_none());
        assert_eq!(queue.held(), 0);
        Ok(())
    }

    /// A copy costs the slot nothing: a value that owns nothing copies without an allocation,
    /// one that owns a list allocates that list once per copy (each entity made from the model
    /// owns its own), and nothing more.
    #[test]
    fn a_copy_allocates_only_what_the_value_owns() -> Result<(), EcsError> {
        const COPIES: usize = 4;
        let model = Trail {
            points: vec![1, 2, 3],
        };
        let mut queue = value_queue_cloned_for::<Trail>();
        let rank = values_of::<Trail>(&mut *queue)?.push(model.clone())?;
        let mut taken: Vec<Trail> = Vec::with_capacity(COPIES);
        for _ in 0..COPIES {
            assert_eq!(copy_and_take(&mut *queue, rank, &mut taken)?, 1);
        }
        assert!(taken.iter().all(|copy| *copy == model));

        let mut numbers = value_queue_cloned_for::<u32>();
        let rank = values_of::<u32>(&mut *numbers)?.push(7)?;
        let mut taken: Vec<u32> = Vec::with_capacity(COPIES);
        for _ in 0..COPIES {
            assert_eq!(copy_and_take(&mut *numbers, rank, &mut taken)?, 0);
        }
        assert_eq!(taken, [7; COPIES]);
        Ok(())
    }
}
