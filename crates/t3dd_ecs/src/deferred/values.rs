//! The queue of the values of one type in one lane (docs/design/ecs.md §3.8): what a deferred
//! writer records with a creation, an insertion or a link, in the order of its records, its
//! capacity kept from one step to the next. A value is taken out once, by the node that
//! places it; a copy is made in the spare slot of the queue, which the node takes in its turn:
//! the slot costs no allocation, but a copy of a value that owns memory (a `String`, a `Vec`)
//! allocates that memory, once per copy, since each entity made from a model owns its own.

use core::any::Any;

use t3dd_base::{FieldPath, RawHandle};
use t3dd_collections::FastMap;
use t3dd_reflect::{
    FieldDesc, FieldFlags, Reflect, Reflected, TypeDesc, TypeKind, ValueKind, value_as_mut,
};

use crate::entity::EntityHandle;
use crate::registry::decl::BundleValue;
use crate::registry::detached::value_from_source;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::settings::{JUDGED_ROOM_SETTING, REFERENCE_DEPTH};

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
        u64::try_from(self.rows.capacity().saturating_mul(size_of::<Option<T>>()))
            .unwrap_or(u64::MAX)
    }

    fn trim(&mut self) -> u64 {
        let held = self.held();
        self.rows = Vec::new();
        self.spare = None;
        held
    }
}

/// Whether a value of each type of `types` may hold a reference to an entity (a field of the
/// kind `entity_ref`, at any depth), by key: only such values are walked to replace pending
/// entities. One walk for every type of a freeze, at its end, so that a description several
/// types share is walked once (docs/design/ecs.md amendment 25 point 29 (a)); what the freeze
/// keeps and every world of it reads (`FrozenTypes::may_hold_references`, amendment 35 point
/// 3). A type may then be answered « no », exactly, where a walk of its own would have said
/// « may hold one » from the depth alone (a part walked to its end for an earlier type); never
/// the reverse, never a « no » that is wrong (point 27).
pub(crate) fn references_by_key(types: &FrozenTypes) -> Box<[bool]> {
    #[cfg(test)]
    REFERENCE_WALKS.set(REFERENCE_WALKS.get().saturating_add(1));
    ReferenceWalk::down_to(REFERENCE_DEPTH).by_key(types)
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
    matches!(current.value_kind, ValueKind::EntityHandle)
}

/// Whether a field may be written on the way of a path: a field `read_only` is refused, as
/// `resolve_mut` refuses it.
fn writable(field: &FieldDesc) -> bool {
    !field.flags.contains(FieldFlags::READ_ONLY)
}

/// What the walk of `references_by_key` knows of a description.
#[derive(Clone, Copy)]
enum Seen {
    /// Met, not answered yet: its rank among the descriptions still open.
    Open(usize),
    /// Answered.
    Done(bool),
}

/// The walk of `references_by_key`: the shape of a type, down to `deepest` levels, each
/// description answered once (docs/design/ecs.md amendment 25 points 27 and 29 (a)). A
/// description walked to its end gives its answer without being walked again; one still open
/// on the walk adds nothing, and the descriptions that reach each other are answered together,
/// when the first of them is done (the open ones in the order of their meeting). A « may hold
/// one » that comes only from the depth reached is given, never kept: met again higher up, the
/// description is walked again. The cost grows with the count of distinct descriptions;
/// `deepest` bounds the stack only. The table lives as long as the walk: one creation of a
/// world, for all its types, never in a step.
struct ReferenceWalk {
    deepest: u32,
    /// What is known of each description met, by its address.
    seen: FastMap<usize, Seen>,
    /// The addresses of the descriptions met and not answered yet, in the order of meeting.
    open: Vec<usize>,
    /// The descriptions met, each meeting counted, answered or not: the cost a test reads.
    #[cfg(test)]
    met: u64,
    /// The descriptions walked past the table, the walks a test reads.
    #[cfg(test)]
    walked: u64,
}

/// What the walk of one description gives.
#[derive(Clone, Copy)]
struct Answer {
    /// Whether a value of it may hold a reference to an entity.
    holds: bool,
    /// The earliest rank of an open description its walk met (`usize::MAX` for none): the walk
    /// of a description that met an open one before it is not over until that one is.
    earliest: usize,
    /// Whether « may hold one » comes only from the depth reached, not from a reference.
    from_depth: bool,
}

impl Answer {
    /// The answer of a description whose walk is over, `holds` exact.
    const fn exact(holds: bool) -> Self {
        Self {
            holds,
            earliest: usize::MAX,
            from_depth: false,
        }
    }

    /// No reference found yet, the walk waiting for the open description of rank `earliest`.
    const fn waiting(earliest: usize) -> Self {
        Self {
            holds: false,
            earliest,
            from_depth: false,
        }
    }
}

impl ReferenceWalk {
    /// A walk down to `deepest` levels.
    fn down_to(deepest: u32) -> Self {
        Self {
            deepest,
            seen: FastMap::default(),
            open: Vec::new(),
            #[cfg(test)]
            met: 0,
            #[cfg(test)]
            walked: 0,
        }
    }

    /// Whether a value of each type of `types` may hold a reference to an entity, by key, all
    /// answered by this walk and its one table.
    fn by_key(&mut self, types: &FrozenTypes) -> Box<[bool]> {
        types
            .keys()
            .map(|key| {
                types
                    .decl(key)
                    .is_ok_and(|decl| self.holds_at(decl.desc, 0))
            })
            .collect()
    }

    /// Whether a value of `desc`, met at `depth`, may hold a reference to an entity.
    fn holds_at(&mut self, desc: &'static TypeDesc, depth: u32) -> bool {
        self.visit(desc, depth).holds
    }

    /// What the walk of `desc`, met at `depth`, gives.
    fn visit(&mut self, desc: &'static TypeDesc, depth: u32) -> Answer {
        #[cfg(test)]
        {
            self.met = self.met.saturating_add(1);
        }
        if matches!(desc.value_kind, ValueKind::EntityHandle) {
            return Answer::exact(true);
        }
        let address = core::ptr::from_ref(desc).addr();
        match self.seen.get(&address) {
            Some(&Seen::Done(holds)) => return Answer::exact(holds),
            Some(&Seen::Open(rank)) => return Answer::waiting(rank),
            None => {}
        }
        if depth >= self.deepest {
            return Answer {
                holds: true,
                earliest: usize::MAX,
                from_depth: true,
            };
        }
        #[cfg(test)]
        {
            self.walked = self.walked.saturating_add(1);
        }
        let rank = self.open.len();
        self.open.push(address);
        self.seen.insert(address, Seen::Open(rank));
        let mut answer = Answer::waiting(rank);
        for field in fields_of(desc) {
            let found = self.visit((field.kind)(), depth + 1);
            answer.earliest = answer.earliest.min(found.earliest);
            if found.holds {
                answer.holds = true;
                answer.from_depth = found.from_depth;
                break;
            }
        }
        // A reference found is the answer of every description still open from this one on:
        // each reaches this one. Without one, the answer waits for the earliest open
        // description met, and is given with its own. A « may hold one » from the depth alone
        // is given to them, never kept: they leave the table, to be walked again higher up.
        if answer.holds || answer.earliest == rank {
            for done in self.open.drain(rank..) {
                if answer.from_depth {
                    self.seen.remove(&done);
                } else {
                    self.seen.insert(done, Seen::Done(answer.holds));
                }
            }
            answer.earliest = usize::MAX;
        }
        answer
    }
}

/// The fields of `desc`, then those of each of its variants: what the walk for references and
/// a judgment go down to.
#[inline]
fn fields_of(desc: &'static TypeDesc) -> impl Iterator<Item = &'static FieldDesc> {
    desc.fields.iter().chain(
        desc.variants
            .iter()
            .flat_map(|variant| variant.fields.iter()),
    )
}

/// Replaces each reference to an entity of `value`, at any depth, by `map` of it: the pending
/// entities of a value recorded take their handles at the plan, the local references of a
/// creation batch theirs, the references of a value extracted the rows of the batch; a field of
/// the kind « reference to an entity », an `EntityHandle` or a `RawHandle` (the same word,
/// written back as its own type). Judged, never walked blindly: the caller reads first whether
/// a value of its type may hold one (`FrozenTypes::may_hold_references`, judged for each type
/// at the end of the freeze), and a value whose type holds none need not be given. Given all
/// the same, the walk judges the parts of the value before it enters any, and enters none that
/// holds no reference. The answer of the freeze may say « may hold one » from its depth alone
/// where a judgment says « no » exactly (a list of numbers, in a build of depth 1): the items of
/// a list or of an optional value are judged once, at its head, before any is walked. Inside
/// it, a part whose description holds no reference is not walked: a list of numbers, or of
/// composites of numbers, costs one look at its description, not one call per item; and each
/// description is judged once for the value. Bounded, without an allocation: the verdicts kept
/// in a fixed room (`ecs.deferred.judged_room`), the depth by `ecs.deferred.reference_depth`.
pub fn map_entity_references(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
) {
    if swap_entity(value, &mut *map).is_some() {
        return;
    }
    walk_references(value, map, &mut Judged::new(), false);
}

/// Walks the parts of `value`, which is no reference and whose description was judged « may
/// hold one », or is that of an item of a list judged so. `followed` says whether that
/// judgment followed the whole chain of containers of the description: then the items of a
/// list or of an optional value share the description judged with it, and are walked without a
/// judgment of their own, nor a look at their chain; otherwise (the head of the value, judged
/// by a walk that may stop at its depth alone, or a chain longer than a judgment follows) the
/// items are judged once first, and that verdict says the same of theirs. Each field of a
/// composite is judged on its own, once for the whole value (`judged`), on the description its
/// composite names: the one the judgments meet (the compiler gives a constant no single
/// address, so not the one the field's value gives).
fn walk_references(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
    judged: &mut Judged,
    followed: bool,
) {
    let Some(parts) = Parts::of(&*value, followed, judged) else {
        return;
    };
    let mut index = 0;
    while let Some(field) = value.field_mut(index) {
        if swap_entity(field, &mut *map).is_none()
            && let Some(followed) = parts.walk(index, &*field, judged)
        {
            walk_references(field, map, judged, followed);
        }
        index += 1;
    }
}

/// Calls `each` with each reference to an entity `value` holds, at any depth, and the path of
/// its field, the names of the fields down to it joined by dots (`target`, `slots.target`; the
/// items of a list or of an optional value share its path), written into `path`, a buffer kept
/// by the caller (emptied first). The same walk as `map_entity_references`, to read: the same
/// kind « reference to an entity » (an `EntityHandle` or a `RawHandle`, each given as an
/// `EntityHandle`), the same judgments, so that a part that can hold no reference is not
/// entered and a list of numbers, or of composites of numbers, costs one look at its
/// description; bounded the same way, without an allocation but the growth of `path`. The
/// caller reads first whether a value of its type may hold one
/// (`FrozenTypes::may_hold_references`). The verdicts are kept in `judgments`, which the
/// caller keeps for the values it reads in one pass (the rows of a column): each description
/// is judged once for them all.
pub fn each_entity_reference(
    value: &dyn Reflect,
    judgments: &mut ReferenceJudgments,
    path: &mut String,
    each: &mut dyn FnMut(EntityHandle, &str),
) {
    path.clear();
    if let Some(held) = held_entity(value) {
        each(held, path);
        return;
    }
    read_references(value, path, each, &mut judgments.0, false);
}

/// The verdicts of the walk that reads the references (`each_entity_reference`), kept from one
/// value to the next by its caller, on its stack, without an allocation: a verdict rests on a
/// description alone, the same for every value of its type. Kept for one pass over values (the
/// rows of a column, the values one change reads), never across a reload of the modules, where
/// the address of a description may be that of another.
pub struct ReferenceJudgments(Judged);

impl ReferenceJudgments {
    /// No verdict yet.
    pub const fn new() -> Self {
        Self(Judged::new())
    }
}

impl Default for ReferenceJudgments {
    fn default() -> Self {
        Self::new()
    }
}

/// The walk of `each_entity_reference`: `walk_references`, to read, under the path `path`,
/// which it gives back as it found it.
fn read_references(
    value: &dyn Reflect,
    path: &mut String,
    each: &mut dyn FnMut(EntityHandle, &str),
    judged: &mut Judged,
    followed: bool,
) {
    let Some(parts) = Parts::of(value, followed, judged) else {
        return;
    };
    let base = path.len();
    let mut index = 0;
    while let Some(field) = value.field(index) {
        if let Some(held) = held_entity(field) {
            parts.push_name(index, base, path);
            each(held, path);
            path.truncate(base);
        } else if let Some(followed) = parts.walk(index, field, judged) {
            parts.push_name(index, base, path);
            read_references(field, path, each, judged, followed);
            path.truncate(base);
        }
        index += 1;
    }
}

/// What a walk of the references enters of one value: the items of a container, or the
/// fields its description names. Written once for the walk that writes and the one that reads.
struct Parts {
    /// For a container, whether the judgment of its items followed their whole chain
    /// (`followed` of `walk_references`); `None` for a composite.
    items: Option<bool>,
    /// The fields the description names: those of the current variant of an enumeration;
    /// none looked up for the items of a container, which are not judged.
    named: &'static [FieldDesc],
}

impl Parts {
    /// The parts of `value`, judged as `walk_references` says; `None` when its items hold no
    /// reference: nothing entered. The current variant is asked of a composite only.
    fn of(value: &dyn Reflect, followed: bool, judged: &mut Judged) -> Option<Self> {
        let desc = value.type_desc();
        let item = desc.item();
        let items_followed = match item {
            Some(item) if !followed => judged.verdict(item.type_desc()).walk()?,
            _ => followed,
        };
        #[cfg(test)]
        VISITED.set(VISITED.get().saturating_add(1));
        Some(match item {
            Some(_) => Self {
                items: Some(items_followed),
                named: &[],
            },
            None => Self {
                items: None,
                named: match value.variant_rank() {
                    Some(rank) => desc
                        .variants
                        .get(rank)
                        .map_or(&[], |variant| variant.fields),
                    None => desc.fields,
                },
            },
        })
    }

    /// Whether the walk enters the part of rank `index`, `field`, which is no reference, and
    /// how (`followed`): an item shares the verdict of its container; a field is judged on
    /// the description its composite names.
    fn walk(&self, index: usize, field: &dyn Reflect, judged: &mut Judged) -> Option<bool> {
        match self.items {
            Some(followed) => Some(followed),
            None => judged
                .verdict(
                    self.named
                        .get(index)
                        .map_or_else(|| field.type_desc(), FieldDesc::type_desc),
                )
                .walk(),
        }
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

/// The entity `value` names, when it is a reference to an entity (its kind says so: an
/// `EntityHandle`, or a `RawHandle`, the same word), as an `EntityHandle`; `None` for any other
/// value, which costs the read of its kind alone. The one reading of a reference: the walk
/// that reads, and `swap_entity`, which writes.
fn held_entity(value: &dyn Reflect) -> Option<EntityHandle> {
    if !matches!(value.type_desc().value_kind, ValueKind::EntityHandle) {
        return None;
    }
    <EntityHandle as Reflected>::from_reflected(value)
}

/// Writes `map` of the entity `value` holds in its place, when `value` is a reference to an
/// entity (its kind says so: an `EntityHandle`, or a `RawHandle`, the same word written back as
/// its own type), and returns the entity it held, as an `EntityHandle` in both cases; `None`
/// for any other value, which costs the read of its kind alone. The reference is found by
/// `held_entity`, the one reading of a reference of the crate; this is the one place that
/// writes it: the walk of the references, and the write of a reference by its path
/// (`storage::set_entity`).
pub(crate) fn swap_entity(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
) -> Option<EntityHandle> {
    let held = held_entity(&*value)?;
    let mapped = map(held);
    if let Some(slot) = value_as_mut::<EntityHandle>(value) {
        *slot = mapped;
    } else if let Some(slot) = value_as_mut::<RawHandle>(value) {
        *slot = mapped.raw();
    }
    Some(held)
}

#[cfg(test)]
std::thread_local! {
    /// The walks of every type of a freeze (`references_by_key`) made on this thread.
    static REFERENCE_WALKS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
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

/// A verdict kept by `Judged`.
#[derive(Clone, Copy)]
struct Kept {
    /// The address of its description.
    address: usize,
    verdict: Verdict,
    /// Whether the walk asked for it (a field, the items of a list), not only a judgment met
    /// it inside a composite.
    asked: bool,
    /// When it was kept, to give way to a newer one: 32 bits keep `Kept` to two `u64` (a clock
    /// that wraps, past 2³² verdicts kept in one walk, only changes which one gives way: a
    /// judgment more, never a wrong answer).
    at: u32,
}

/// The verdicts a walk of one value already has, by the address of their description, on the
/// stack, without an allocation (`JUDGED_ROOM` × `size_of::<Kept>()` bytes): each description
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
    /// The verdicts kept, the first `len` ones.
    verdicts: [Kept; JUDGED_ROOM],
    /// The count of the verdicts kept.
    len: usize,
    /// The stamp of the next verdict kept.
    clock: u32,
}

impl Judged {
    /// No verdict yet.
    const fn new() -> Self {
        Self {
            verdicts: [Kept {
                address: 0,
                verdict: Verdict::Cut,
                asked: false,
                at: 0,
            }; JUDGED_ROOM],
            len: 0,
            clock: 0,
        }
    }

    /// The verdicts kept.
    fn kept(&self) -> &[Kept] {
        self.verdicts.get(..self.len).unwrap_or_default()
    }

    /// The verdict kept for the description at `address`.
    fn known(&self, address: usize) -> Option<Verdict> {
        self.kept()
            .iter()
            .find(|kept| kept.address == address)
            .map(|kept| kept.verdict)
    }

    /// Keeps `verdict` for the description at `address`, asked for by the walk (`asked`) or met
    /// inside a judgment.
    fn keep(&mut self, address: usize, verdict: Verdict, asked: bool) {
        let len = self.len;
        let kept = self.verdicts.get_mut(..len).unwrap_or_default();
        if let Some(same) = kept.iter_mut().find(|kept| kept.address == address) {
            same.verdict = verdict;
            same.asked |= asked;
            return;
        }
        let rank = if len < JUDGED_ROOM {
            self.len += 1;
            Some(len)
        } else {
            // The oldest met inside, or, for a verdict asked for, the oldest of all.
            let oldest = |inside_only: bool| {
                kept.iter()
                    .enumerate()
                    .filter(|(_, kept)| !inside_only || !kept.asked)
                    .min_by_key(|(_, kept)| kept.at)
                    .map(|(rank, _)| rank)
            };
            oldest(true).or_else(|| if asked { oldest(false) } else { None })
        };
        if let Some(slot) = rank.and_then(|rank| self.verdicts.get_mut(rank)) {
            *slot = Kept {
                address,
                verdict,
                asked,
                at: self.clock,
            };
            self.clock = self.clock.wrapping_add(1);
        }
    }

    /// Whether a value of `desc` may hold a reference to an entity, judged on its description
    /// and on every description under it, through any number of levels of composite and of
    /// containers (a list of points, a list of vertices each holding a point and a colour),
    /// or read from the verdicts kept, which the walk then has asked for. A « no » is exact; a
    /// « may hold one » sends the walk into the value.
    fn verdict(&mut self, desc: &'static TypeDesc) -> Verdict {
        let address = core::ptr::from_ref(desc).addr();
        let len = self.len;
        if let Some(known) = self
            .verdicts
            .get_mut(..len)
            .unwrap_or_default()
            .iter_mut()
            .find(|kept| kept.address == address)
        {
            known.asked = true;
            return known.verdict;
        }
        #[cfg(test)]
        JUDGED.set(JUDGED.get().saturating_add(1));
        let mut composites_left = REFERENCE_DEPTH;
        let verdict = judge(desc, None, &mut composites_left, self);
        self.keep(address, verdict, true);
        verdict
    }
}

/// A composite on the way of a judgment, and the one it was entered from.
struct Way<'a> {
    address: usize,
    from: Option<&'a Way<'a>>,
}

impl Way<'_> {
    /// Whether the composite at `address` is on this way.
    fn passes(&self, address: usize) -> bool {
        let mut on = Some(self);
        while let Some(way) = on {
            if way.address == address {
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
/// verdict kept for its address, then, the room full, up to two more for the oldest one (3 ×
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
    if matches!(end.value_kind, ValueKind::EntityHandle) {
        return Verdict::Yes;
    }
    if fields_of(end).next().is_none() {
        return Verdict::No;
    }
    let address = core::ptr::from_ref(end).addr();
    if let Some(known) = judged.known(address) {
        return known;
    }
    if way.is_some_and(|way| way.passes(address)) {
        return Verdict::No;
    }
    let Some(left) = composites_left.checked_sub(1) else {
        return Verdict::Cut;
    };
    *composites_left = left;
    #[cfg(test)]
    ENTERED.set(ENTERED.get().saturating_add(1));
    let here = Way { address, from: way };
    // A field whose chain is too long cuts the judgment of this composite, whose own chain was
    // followed to its end.
    let verdict = fields_of(end)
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
        judged.keep(address, Verdict::Yes, false);
    }
    verdict
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::types_of;
    use crate::{Component, ComponentDecl, ComponentKey, ComponentSet, World};

    /// Whether a value of `desc` may hold a reference, by a walk of its own.
    fn holds_references(desc: &'static TypeDesc) -> bool {
        ReferenceWalk::down_to(REFERENCE_DEPTH).holds_at(desc, 0)
    }

    /// Whether no value of `desc` holds a reference, by a judgment of its own.
    fn without_references(desc: &'static TypeDesc) -> bool {
        Judged::new().verdict(desc) == Verdict::No
    }

    /// The deepest depth the build setting `ecs.deferred.reference_depth` admits, whatever the
    /// build.
    fn deepest_depth() -> u32 {
        t3dd_base::noise::saturated_u32_of(crate::settings::REFERENCE_DEPTH_MOST)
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

    /// A type that contains itself twice, walked at the deepest depth the build setting
    /// admits, whatever the build: each description is walked once, a meeting of one still
    /// open adds nothing, and the answer is exact: no reference. The compiler gives a
    /// constant no single address, so the type the test names and the one its list names may
    /// be two descriptions: three at most, the tree twice and its list, met six times at most
    /// (each of the two trees meets the list twice, the first tree meets the second once).
    #[test]
    fn a_type_that_contains_itself_twice_is_walked_once() {
        let mut walk = ReferenceWalk::down_to(deepest_depth());
        assert!(!walk.holds_at(<Tree as Reflected>::TYPE_DESC, 0));
        assert!(walk.seen.len() <= 3, "{} descriptions", walk.seen.len());
        assert!(walk.met <= 6, "{} meetings", walk.met);
        assert!(walk.open.is_empty());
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

    /// A type met while the one that holds the reference is still open is answered with it:
    /// never a « no » kept before the reference is found. The walk goes down to the deepest
    /// depth the build setting admits, whatever the build, so that the reference is reached
    /// rather than the depth: one level of a shallow build gives « may hold one » without it.
    #[test]
    fn a_loop_is_answered_with_its_reference() {
        let deepest = deepest_depth();
        let mut walk = ReferenceWalk::down_to(deepest);
        assert!(walk.holds_at(<Holder as Reflected>::TYPE_DESC, 0));
        assert!(walk.holds_at(<Inner as Reflected>::TYPE_DESC, 0));
        // A walk of its own reaches the reference too.
        assert!(ReferenceWalk::down_to(deepest).holds_at(<Inner as Reflected>::TYPE_DESC, 0));
        assert!(walk.open.is_empty());
    }

    /// The walk goes down the fields of the variants of an enumeration, with an answer known by
    /// construction. `Aim` holds its one reference in the field of a variant, which a walk of
    /// any depth the build setting admits reaches (a reference is told before the depth): it
    /// may hold one, in every build. `Choice` holds, in the field of a variant, a part with no
    /// reference: walked to its end, it holds none, so a walk does not take every enumeration
    /// for one that may hold a reference.
    #[test]
    fn the_walk_goes_down_the_fields_of_the_variants() {
        let aim = <Aim as Reflected>::TYPE_DESC;
        assert!(aim.fields.is_empty());
        assert!(holds_references(aim));
        let choice = <Choice as Reflected>::TYPE_DESC;
        assert!(choice.fields.is_empty());
        assert!(!ReferenceWalk::down_to(deepest_depth()).holds_at(choice, 0));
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

    /// A « may hold one » that comes only from the depth reached is not kept: the same
    /// description, met again higher up by the same walk, is walked to its end and answers
    /// « no ».
    #[test]
    fn a_yes_from_the_depth_alone_is_not_kept() -> Result<(), &'static str> {
        let holder = <NumberHolder as Reflected>::TYPE_DESC;
        // The description the holder names, the one the walk met (a constant has no single
        // address, so not `<DeepNumber as Reflected>::TYPE_DESC`).
        let number = (holder.fields.first().ok_or("the field of the holder")?.kind)();
        // The holder at 0, its number at 1, the `u32` at 2: the depth, so « may hold one ».
        let mut walk = ReferenceWalk::down_to(2);
        assert!(walk.holds_at(holder, 0));
        assert!(!walk.holds_at(number, 0));
        assert!(walk.open.is_empty());
        Ok(())
    }

    /// A chain of distinct structures, each but the last holding the next twice, the last
    /// holding a number: no reference anywhere.
    macro_rules! chain {
        ($last:ident $last_name:tt) => {
            #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $last_name)]
            struct $last {
                value: u32,
            }
        };
        ($first:ident $first_name:tt, $next:ident $next_name:tt $(, $rest:ident $rest_name:tt)*) => {
            #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $first_name)]
            struct $first {
                left: $next,
                right: $next,
            }
            chain!($next $next_name $(, $rest $rest_name)*);
        };
    }

    chain!(C00 "test.chain_00", C01 "test.chain_01", C02 "test.chain_02", C03 "test.chain_03", C04 "test.chain_04", C05 "test.chain_05", C06 "test.chain_06", C07 "test.chain_07", C08 "test.chain_08", C09 "test.chain_09", C10 "test.chain_10", C11 "test.chain_11", C12 "test.chain_12", C13 "test.chain_13", C14 "test.chain_14", C15 "test.chain_15", C16 "test.chain_16", C17 "test.chain_17", C18 "test.chain_18", C19 "test.chain_19", C20 "test.chain_20", C21 "test.chain_21", C22 "test.chain_22", C23 "test.chain_23", C24 "test.chain_24", C25 "test.chain_25", C26 "test.chain_26", C27 "test.chain_27", C28 "test.chain_28", C29 "test.chain_29", C30 "test.chain_30");

    /// The worst case of a walk that keeps nothing (amendment 25 point 27): a chain of 32
    /// distinct descriptions, 31 structures (the first 30 holding the next twice, the last a
    /// number) then the number, walked at the deepest depth the build setting admits. Each is
    /// walked once, its second meeting answered from the table: at most 33 descriptions met
    /// (room for one met at two addresses), and at most two meetings per description under the
    /// first, where a walk that kept nothing made about 3 × 2³⁰.
    #[test]
    fn a_chain_of_distinct_types_is_walked_once_per_type() {
        let mut walk = ReferenceWalk::down_to(deepest_depth());
        assert!(!walk.holds_at(<C00 as Reflected>::TYPE_DESC, 0));
        let types = walk.seen.len();
        assert!(types <= 33, "{types} types met");
        assert!(walk.met <= 2 * 31, "{} meetings", walk.met);
    }

    /// A part several components share, without a reference.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "share.common")]
    struct Common {
        first: u32,
        second: u32,
    }

    /// A component holding the common part.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "share.first")]
    struct First {
        common: Common,
    }

    /// Another, holding it too.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "share.second")]
    struct Second {
        common: Common,
    }

    /// A third, holding it and a reference.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "share.third")]
    struct Third {
        common: Common,
        target: EntityHandle,
    }

    /// A choice, one of whose variants holds a part two levels deep, without a reference: what
    /// a walk reaches through the fields of a variant.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "share.choice")]
    enum Choice {
        #[default]
        Nothing,
        Deep(NumberHolder),
    }

    /// A fourth, holding the choice.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "share.fourth")]
    struct Fourth {
        choice: Choice,
    }

    impl Component for First {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<First>();
    }

    impl Component for Fourth {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Fourth>();
    }

    impl Component for Second {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Second>();
    }

    impl Component for Third {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Third>();
    }

    static SHARE_TYPES: ComponentSet = ComponentSet {
        module: "share",
        components: &[First::DECL, Second::DECL, Third::DECL, Fourth::DECL],
    };

    /// The frozen types of the socle and of the module `share`.
    fn share_types() -> Result<FrozenTypes, EcsError> {
        types_of(&[&SHARE_TYPES])
    }

    /// The distinct descriptions the types of `types` reach, down to any depth, a reference
    /// ending the way: what one walk for every type walks, each once, when no type is cut by
    /// the depth.
    fn distinct_descriptions(types: &FrozenTypes) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut ahead: Vec<&'static TypeDesc> = types
            .keys()
            .filter_map(|key| types.decl(key).ok().map(|decl| decl.desc))
            .collect();
        while let Some(desc) = ahead.pop() {
            if matches!(desc.value_kind, ValueKind::EntityHandle)
                || !seen.insert(core::ptr::from_ref(desc).addr())
            {
                continue;
            }
            ahead.extend(fields_of(desc).map(|field| (field.kind)()));
        }
        seen.len()
    }

    /// The levels a walk goes down to answer a value of `desc` without reaching its depth, at
    /// most (a reference found first may end it sooner): a walk of a depth of at least this
    /// many levels is not cut by it. A type that reaches itself never ends, `u32::MAX`. Each
    /// description is counted once, in `known`. The limit of this count: the walk answers a
    /// type that reaches itself, but its count, `u32::MAX`, is past every depth, so a
    /// component that reached itself would fail the checks `<= deepest` of the tests below
    /// wrongly; no component of these tests does.
    fn levels(desc: &'static TypeDesc, known: &mut FastMap<usize, Option<u32>>) -> u32 {
        if matches!(desc.value_kind, ValueKind::EntityHandle) {
            return 0;
        }
        let address = core::ptr::from_ref(desc).addr();
        match known.get(&address) {
            Some(&Some(counted)) => return counted,
            Some(&None) => return u32::MAX,
            None => {}
        }
        known.insert(address, None);
        let below = fields_of(desc)
            .map(|field| levels((field.kind)(), known))
            .max()
            .unwrap_or(0);
        let counted = below.saturating_add(1);
        known.insert(address, Some(counted));
        counted
    }

    /// The most levels a type of `types` goes down to (see `levels`).
    fn deepest_levels(types: &FrozenTypes) -> u32 {
        let mut known = FastMap::default();
        types
            .keys()
            .filter_map(|key| types.decl(key).ok())
            .map(|decl| levels(decl.desc, &mut known))
            .max()
            .unwrap_or(0)
    }

    /// One walk serves every type of a freeze (amendment 25 point 29 (a)), through the method
    /// the end of the freeze calls (amendment 35 point 3): each distinct description is walked once, the part the
    /// three components share among them, where a walk per type walked it three times. What
    /// is shared shows only where no type is cut by the depth: the walk goes down to the
    /// deepest depth the build setting admits, whatever the build, which cuts none of these
    /// types, so each answers as a walk of its own does.
    #[test]
    fn one_walk_serves_every_type() -> Result<(), EcsError> {
        let types = share_types()?;
        let deepest = deepest_depth();
        assert!(deepest_levels(&types) <= deepest);
        let mut shared = ReferenceWalk::down_to(deepest);
        let by_key = shared.by_key(&types);
        let distinct = distinct_descriptions(&types);
        assert_eq!(shared.walked, u64::try_from(distinct).unwrap_or(u64::MAX));
        let mut alone_walked = 0;
        for key in types.keys() {
            let mut alone = ReferenceWalk::down_to(deepest);
            let holds = types
                .decl(key)
                .is_ok_and(|decl| alone.holds_at(decl.desc, 0));
            assert_eq!(by_key.get(key.index()), Some(&holds));
            alone_walked += alone.walked;
        }
        // The common part and its number walked once for three components, not three times.
        assert!(
            alone_walked >= shared.walked + 4,
            "{alone_walked} alone, {}",
            shared.walked
        );
        // Walked again, the types are answered from the table, without an allocation.
        let components = [
            <First as Reflected>::TYPE_DESC,
            <Second as Reflected>::TYPE_DESC,
            <Third as Reflected>::TYPE_DESC,
        ];
        let mut again = [false; 3];
        let allocations = allocation_counter::measure(|| {
            for (answer, desc) in again.iter_mut().zip(components) {
                *answer = shared.holds_at(desc, 0);
            }
        })
        .count_total;
        assert_eq!(allocations, 0);
        assert_eq!(again, [false, false, true]);
        Ok(())
    }

    /// The answers by key that the end of a freeze keeps, at the depth of the build, are
    /// those of a walk per type for each type the depth does not cut. A type it cuts may be
    /// answered « no », exactly, where a walk of its own says « may hold one » (a part walked
    /// to its end for an earlier type), never the reverse, never a « no » that is wrong: the
    /// exact answer is that of a walk down to the deepest depth the build setting admits,
    /// which cuts none of these types.
    #[test]
    fn the_answers_by_key_are_those_of_a_walk_per_type() -> Result<(), EcsError> {
        let types = share_types()?;
        let by_key = references_by_key(&types);
        let deepest = deepest_depth();
        let mut known = FastMap::default();
        let mut uncut = 0;
        for key in types.keys() {
            let desc = types.decl(key)?.desc;
            let shared = by_key.get(key.index()).copied();
            let alone = holds_references(desc);
            let reached = levels(desc, &mut known);
            assert!(reached <= deepest, "{reached} levels");
            let exact = ReferenceWalk::down_to(deepest).holds_at(desc, 0);
            if reached <= REFERENCE_DEPTH {
                uncut += 1;
                assert_eq!(
                    (shared, alone),
                    (Some(exact), exact),
                    "{}",
                    desc.stable_name
                );
            } else {
                // « Yes » orders after « no »: the shared answer lies between the exact one and
                // that of a walk of its own.
                assert!(
                    shared.is_some_and(|shared| exact <= shared && shared <= alone),
                    "{}",
                    desc.stable_name
                );
            }
        }
        // The default of the build, the depth without a variable, cuts none of these types.
        if option_env!("T3DD_ECS_DEFERRED_REFERENCE_DEPTH").is_none() {
            assert_eq!(uncut, types.keys().count());
        }
        // The component with a reference answers « yes » at every depth; the one without
        // answers « no » where the depth does not cut it.
        let third = types.key_of::<Third>().ok_or(EcsError::UnknownType)?;
        assert_eq!(by_key.get(third.index()), Some(&true));
        let first = types.key_of::<First>().ok_or(EcsError::UnknownType)?;
        if levels(<First as Reflected>::TYPE_DESC, &mut known) <= REFERENCE_DEPTH {
            assert_eq!(by_key.get(first.index()), Some(&false));
        }
        Ok(())
    }

    /// A reference three levels down: a holder of a holder of a holder of a handle.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.held_deep")]
    struct DeepHeld {
        middle: MiddleHeld,
    }

    /// The second level of `DeepHeld`.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.held_middle")]
    struct MiddleHeld {
        last: LastHeld,
    }

    /// The third level of `DeepHeld`: the handle.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.held_last")]
    struct LastHeld {
        target: EntityHandle,
    }

    /// A list of numbers, and nothing else.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.held_numbers")]
    struct Numbers {
        values: Vec<f32>,
    }

    impl Component for DeepHeld {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<DeepHeld>();
    }

    impl Component for Numbers {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Numbers>();
    }

    impl Component for Holder {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Holder>();
    }

    static HELD_TYPES: ComponentSet = ComponentSet {
        module: "test",
        components: &[DeepHeld::DECL, Numbers::DECL, Holder::DECL],
    };

    /// Whether a value of a type may hold a reference is read of its freeze (docs/design/ecs.md
    /// amendment 35 point 3): a handle three levels down, yes; a list of numbers, no where the
    /// depth of the build does not cut it; a type that reaches itself and a handle, yes; a key
    /// out of the table, no.
    #[test]
    fn may_hold_references_is_read_from_the_freeze() -> Result<(), EcsError> {
        let types = types_of(&[&HELD_TYPES])?;
        let key = |found: Option<ComponentKey>| found.ok_or(EcsError::UnknownType);
        assert!(types.may_hold_references(key(types.key_of::<DeepHeld>())?));
        if REFERENCE_DEPTH > 1 {
            assert!(!types.may_hold_references(key(types.key_of::<Numbers>())?));
        }
        assert!(types.may_hold_references(key(types.key_of::<Holder>())?));
        assert!(!types.may_hold_references(ComponentKey(u16::MAX)));
        Ok(())
    }

    /// The walk of every type is made once per freeze, never again for a world made of it nor
    /// for a world given new keys (docs/design/ecs.md amendment 35 point 3).
    #[test]
    fn a_world_walks_no_type_at_its_creation_nor_at_a_rekey() -> Result<(), EcsError> {
        REFERENCE_WALKS.take();
        let types = types_of(&[&HELD_TYPES])?;
        assert_eq!(REFERENCE_WALKS.take(), 1, "one walk at the freeze");
        let mut world = World::new(
            &types,
            &crate::EcsRules::with_rules(crate::test_support::test_facts()),
        )?;
        assert_eq!(REFERENCE_WALKS.take(), 0, "none at the creation of a world");
        let other = types_of(&[&HELD_TYPES, &SHARE_TYPES])?;
        assert_eq!(REFERENCE_WALKS.take(), 1, "one walk at the other freeze");
        world.rekey(&other)?;
        assert_eq!(REFERENCE_WALKS.take(), 0, "none at a rekey");
        Ok(())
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

    /// The handle of index `index`.
    fn handle(index: u32) -> EntityHandle {
        EntityHandle::from_raw(t3dd_base::RawHandle::new(index, core::num::NonZeroU32::MIN))
    }

    /// A mixed value whose handles have the indices `first`, `first + 1`…, and whose long
    /// lists hold `long` items.
    fn mixed(first: u32, long: usize) -> Mixed {
        Mixed {
            weights: vec![0.5; long],
            points: vec![Point { x: 1.0, y: 2.0 }; long],
            maybe: Some(handle(first)),
            many: vec![handle(first + 1), handle(first + 2), handle(first + 3)],
            aim: Aim::At(handle(first + 4)),
            aims: vec![Some(Aim::At(handle(first + 5))), None, Some(Aim::Nowhere)],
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
        map_entity_references(&mut value, &mut |held| handle(held.raw().index() + SHIFT));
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
    /// of numbers (docs/design/ecs.md amendment 35 point 4 (a)): the values met stay under the
    /// count of the fields, whatever the length of the list.
    #[test]
    fn map_entity_references_walks_no_item_of_a_list_of_numbers() {
        const FIELDS: u64 = 2;
        let mut value = AimedNumbers {
            target: handle(1),
            numbers: vec![0.5; 1_000],
        };
        let before = VISITED.get();
        crate::map_entity_references(&mut value, &mut |held| handle(held.raw().index() + 1));
        let visited = VISITED.get() - before;
        assert_eq!(value.target, handle(2));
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
        crate::each_entity_reference(
            &value,
            &mut ReferenceJudgments::new(),
            &mut path,
            &mut |held, field| {
                found.push((field.to_owned(), held.raw().index()));
            },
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
    /// handle (docs/design/scene.md amendment 25 point 6): the values met stay under the count
    /// of the fields, whatever the length of the list.
    #[test]
    fn each_entity_reference_walks_no_item_of_a_list_of_composites_of_numbers() {
        const FIELDS: u64 = 2;
        let value = SampledAim {
            target: handle(7).raw(),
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
        crate::each_entity_reference(
            &value,
            &mut ReferenceJudgments::new(),
            &mut path,
            &mut |held, field| {
                found.push((field.to_owned(), held));
            },
        );
        let visited = VISITED.get() - before;
        assert_eq!(found, vec![("target".to_owned(), handle(7))]);
        assert!(visited < FIELDS, "{visited} values met");
    }

    /// Verdicts kept from one value to the next (the rows of a column): the second value of the
    /// same type is read without a judgment, and gives the same references.
    #[test]
    fn kept_judgments_judge_a_second_value_of_a_type_no_more() {
        let first = mixed(1, 8);
        let second = mixed(11, 8);
        let mut judgments = ReferenceJudgments::new();
        let mut path = String::new();
        let mut read = |value: &Mixed, judgments: &mut ReferenceJudgments| {
            let mut found = Vec::new();
            let before = JUDGED.get();
            crate::each_entity_reference(value, judgments, &mut path, &mut |held, _| {
                found.push(held.raw().index());
            });
            found.sort_unstable();
            (found, JUDGED.get() - before)
        };
        let (_, judged_first) = read(&first, &mut judgments);
        let (found, judged_second) = read(&second, &mut judgments);
        assert!(judged_first > 0, "the first value judged");
        assert_eq!(judged_second, 0, "the verdicts kept");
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
    /// that entity at the application, as an `EntityHandle` does (docs/design/ecs.md amendment
    /// 35 point 4 (b)).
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
    /// (docs/design/ecs.md amendment 35 point 4 (b)): the path is judged by the kind of its end.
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
        // A type that contains itself twice is judged through its loop: each description of it
        // entered once on the way, however many the compiler gives it (a constant has no single
        // address). Judged with room for as many composites as the deepest build enters,
        // whatever this build, so that the count of those descriptions does not matter.
        let mut composites = u32::try_from(crate::settings::REFERENCE_DEPTH_MOST).unwrap_or(0);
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
            target: handle(1),
        };
        let before = VISITED.get();
        map_entity_references(&mut mesh, &mut |held| handle(held.raw().index() + 1));
        let visited = VISITED.get() - before;
        assert_eq!(mesh.target, handle(2));
        if REFERENCE_DEPTH >= 2 {
            assert!(visited < 8, "{visited} values entered");
        }
    }

    /// The items of a list share their description: the list is not judged again, and the
    /// fields of its items are judged once each, whatever the count of its items.
    #[test]
    fn a_list_is_judged_once() {
        let outer = |index| Outer {
            colour: Colour::default(),
            wrap: Wrap {
                target: handle(index),
            },
        };
        let judged = |count: u32| {
            let mut items: Vec<Outer> = (0..count).map(outer).collect();
            let before = JUDGED.get();
            map_entity_references(&mut items, &mut |held| handle(held.raw().index() + 1));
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

    /// A verdict kept takes two `u64` at most: the verdicts of a walk stay small on the stack.
    #[test]
    fn a_verdict_kept_stays_small() {
        assert!(
            size_of::<Kept>() <= 2 * size_of::<u64>(),
            "{} bytes",
            size_of::<Kept>()
        );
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

    /// A wide composite whose references all are `handle(index)`.
    fn wide(index: u32) -> Wide {
        let target = handle(index);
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
            map_entity_references(&mut items, &mut |held| handle(held.raw().index() + 1));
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

    /// A headed composite whose references all are `handle(index)`.
    fn headed(index: u32) -> Headed {
        let target = handle(index);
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
            map_entity_references(&mut items, &mut |held| handle(held.raw().index() + 1));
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
                        target: handle(index),
                    }]
                })
                .collect();
            let before = FOLLOWED.get();
            map_entity_references(&mut lists, &mut |held| handle(held.raw().index() + 1));
            assert!(
                lists
                    .iter()
                    .flatten()
                    .zip(1..)
                    .all(|(wrap, index)| wrap.target == handle(index))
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
        let outer = |index| Outer {
            colour: Colour::default(),
            wrap: Wrap {
                target: handle(index),
            },
        };
        let mut items: Vec<Outer> = (0..4).map(outer).collect();
        map_entity_references(&mut items, &mut |held| handle(held.raw().index() + 10));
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
        let mut value = N0::holding(handle(1));
        let before = ENTERED.get();
        map_entity_references(&mut value, &mut |held| handle(held.raw().index() + 1));
        let entered = ENTERED.get() - before;
        assert_eq!(value.target(), handle(2));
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

    /// A list behind more containers than the deepest build follows, its last one long: the
    /// walk judges the items of each list it enters past the depth, once, and stops at the
    /// first that holds no reference; a reference at the end of such a chain is replaced.
    #[test]
    fn the_items_of_a_list_cut_by_depth_are_judged_once() {
        const LONG: usize = 1_000;
        // 33 containers, one more than the deepest build follows: the last list, of numbers,
        // under 32 lists.
        let mut numbers = lists!(vec![0_u32; LONG]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        let before = VISITED.get();
        map_entity_references(&mut numbers, &mut |held| handle(held.raw().index() + 1));
        let visited = VISITED.get() - before;
        // Entered: each list whose items' chain is cut, from 33 containers down to
        // `REFERENCE_DEPTH` + 2; the items of the next, `REFERENCE_DEPTH` containers, are
        // judged « no », and it is not entered.
        let containers = crate::settings::REFERENCE_DEPTH_MOST + 1;
        let most = containers - u64::from(REFERENCE_DEPTH) - 1;
        assert!(visited <= most, "{visited} values entered");
        let mut references = lists!(vec![handle(1)]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        map_entity_references(&mut references, &mut |held| handle(held.raw().index() + 1));
        let expected = lists!(vec![handle(2)]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);
        assert_eq!(references, expected);
    }

    /// `inner` under one list per token after it, as a type.
    macro_rules! lists_of {
        ($inner:ty;) => {
            $inner
        };
        ($inner:ty; $head:tt $($tail:tt)*) => {
            Vec<lists_of!($inner; $($tail)*)>
        };
    }

    /// References in lists of composites, an optional value, an enumeration and a list behind
    /// more containers than the deepest build follows.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.tangled")]
    struct Tangled {
        outers: Vec<Outer>,
        aims: Vec<Option<Aim>>,
        maybe: Option<Wrap>,
        aim: Aim,
        deep: lists_of!(Vec<EntityHandle>; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32),
    }

    /// A tangled value whose references all are `handle(index)`, its lists of composites
    /// holding `long` items.
    fn tangled(index: u32, long: usize) -> Tangled {
        let target = handle(index);
        Tangled {
            outers: vec![
                Outer {
                    colour: Colour::default(),
                    wrap: Wrap { target },
                };
                long
            ],
            aims: vec![Some(Aim::At(target)), None, Some(Aim::Nowhere)],
            maybe: Some(Wrap { target }),
            aim: Aim::At(target),
            deep: lists!(vec![target]; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32),
        }
    }

    /// The walk of the references of a value, run at each step for each value recorded, makes
    /// no allocation: its verdicts are kept on the stack, whatever the shapes it meets.
    #[test]
    fn replacing_references_allocates_nothing() {
        const LONG: usize = 100;
        let mut value = tangled(1, LONG);
        let allocations = allocation_counter::measure(|| {
            map_entity_references(&mut value, &mut |held| handle(held.raw().index() + 1));
        })
        .count_total;
        assert_eq!(value, tangled(2, LONG));
        assert_eq!(allocations, 0);
    }

    /// A list of numbers, said « may hold one » by the walk at the end of a freeze from its
    /// depth alone in a build of depth 1, is not walked: its items are judged once, at its head,
    /// whatever their count.
    #[test]
    fn a_list_said_to_hold_one_by_the_depth_alone_is_not_walked() {
        const LONG: usize = 1_000;
        // The walk at the end of a freeze: the items of the list at depth 1, cut there.
        assert_eq!(
            holds_references(<Vec<u32> as Reflected>::TYPE_DESC),
            REFERENCE_DEPTH < 2
        );
        let mut numbers = vec![7_u32; LONG];
        let before = VISITED.get();
        map_entity_references(&mut numbers, &mut |held| held);
        let visited = VISITED.get() - before;
        assert_eq!(visited, 0, "{visited} values entered");
        assert_eq!(numbers, vec![7_u32; LONG]);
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
        let allocations = allocation_counter::measure(|| {
            copied = queue
                .copy_to_spare(index)
                .and_then(|slot| take::<T>(slot).ok_or(EcsError::WrongType));
        })
        .count_total;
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
        let allocations = allocation_counter::measure(|| {
            for value in next.drain(..) {
                ranks = values.push(value);
            }
        })
        .count_total;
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
        assert_eq!(queue.trim(), rows * slot);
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
