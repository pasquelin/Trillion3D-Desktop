//! The table of the references of a freeze (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 34 point 12): for each
//! description its types reach that may hold a reference to an entity, the parts of it that
//! may (a field, the fields of each variant, the items of a list or of an optional value), each
//! with what it is: a reference, or a description of the table. Made once, at the end of the
//! freeze, by the one walk of its types that tells which of them may hold a reference
//! (`FrozenTypes::may_hold_references`); every world of the freeze reads it, none makes it
//! again (amendment 35 point 3). The pending entities a plan replaces, the local references of a
//! creation batch and the references of an extraction are replaced through it: one read per
//! value entered, no judgment during a step, no part looked at that holds no reference.
//!
//! The key of a description is its dense rank in the table, given by the walk: the parts of a
//! node name the ranks of theirs, so a walk follows ranks from the type of the value down, one
//! read of an array a part, and never looks a description up. While the table is made, a
//! description is known by the identity of its type (`TypeDesc::identity`), exact whatever its
//! address (the compiler gives a constant no single address).

use core::any::TypeId;

use t3dd_base::{FIELD_PATH_BYTES, FieldPath, RawHandle};
use t3dd_collections::FastMap;
use t3dd_reflect::{FieldDesc, Reflect, ReflectError, TypeDesc, ValueKind};

use crate::entity::EntityHandle;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;

use super::values::{Reach, entity_in, fields_of_every_variant, is_reference, write_mapped};

/// Fixed (structure): the mark of a type, in `roots`, that holds no reference.
const HOLDS_NONE: u32 = u32::MAX;

/// Fixed (structure): the mark of a part, or of a type, that is a reference itself.
const IS_REFERENCE: u32 = u32::MAX - 1;

/// How a value of a node is entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// A list: each item a part, a step of its rank.
    List,
    /// An optional value: the value inside a part, without a step.
    Optional,
    /// A structure or a tuple: its fields.
    Fields,
    /// An enumeration: the fields of its current variant, a step of the variant before.
    Variants,
}

/// A description of the table.
#[derive(Clone, Copy, Debug)]
struct Node {
    shape: Shape,
    /// Its first group in `groups`: the one of its fields, of its items, or of its first
    /// variant.
    groups: u32,
    /// Its groups: one, or one per variant.
    count: u32,
}

/// A part of a node that may hold a reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    /// Its rank in its value: of the field, in the structure or the variant; none for an item,
    /// every item being a part.
    index: u32,
    /// A node of the table, or `IS_REFERENCE`.
    to: u32,
}

/// The verdicts of the references of a freeze, by type and by part (the module doc). Its size:
/// 4 bytes a type, 12 a node, 8 a group and 8 a part, for the descriptions that may hold a
/// reference only. Made with the freeze; each world holds its copy, made at its creation with
/// the rest of its freeze, never in a step.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReferenceTable {
    /// The node of each type, by key; `HOLDS_NONE` for a type that holds no reference.
    roots: Box<[u32]>,
    nodes: Box<[Node]>,
    /// The parts of each group: a range of `parts`.
    groups: Box<[(u32, u32)]>,
    parts: Box<[Part]>,
}

/// A count of a table as a `u32`: a freeze holds far fewer descriptions.
fn rank_of(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(HOLDS_NONE)
}

/// A rank of a table as an index.
fn at(rank: u32) -> usize {
    usize::try_from(rank).unwrap_or(usize::MAX)
}

/// The descriptions some types reach, each once, and whether each may hold a reference: the
/// one walk the table of a freeze and the exact verdict of a judged walk past its bound
/// (`reaches_a_reference`) share.
struct Reached {
    /// The rank of each description met, by the identity of its type.
    ranks: FastMap<TypeId, u32>,
    /// The descriptions met, by rank; never a reference.
    met: Vec<&'static TypeDesc>,
    /// Whether each may hold a reference, by rank, exact.
    holds: Vec<bool>,
    /// The first description met that a reflection written by hand made wrong, with why.
    fault: Option<(&'static TypeDesc, &'static str)>,
}

/// Whether `left` and `right`, of one identity, describe one type: the same name and the same
/// shape, each part of the same type. Two copies of one description do, whatever their address.
fn describe_one_type(left: &'static TypeDesc, right: &'static TypeDesc) -> bool {
    let parts = |desc: &'static TypeDesc| {
        fields_of_every_variant(desc).map(|field| field.type_desc().identity)
    };
    core::ptr::eq(left, right)
        || left.same_type(right)
            && left.stable_name == right.stable_name
            && parts(left).eq(parts(right))
}

impl Reached {
    /// The descriptions `tops` reach: one walk, each met once whatever the number of types
    /// that share it, without recursion (a stack of its own, so that no depth of a type wears
    /// the stack of the thread out); then whether each may hold a reference, exact (a loop of
    /// descriptions answered when nothing more changes).
    fn of(tops: impl Iterator<Item = &'static TypeDesc>) -> Self {
        let mut ranks: FastMap<TypeId, u32> = FastMap::default();
        let mut met: Vec<&'static TypeDesc> = Vec::new();
        let mut ahead: Vec<&'static TypeDesc> = tops.collect();
        let mut fault = None;
        while let Some(desc) = ahead.pop() {
            if is_reference(desc) {
                // The walks write these two types, and read no other as a reference.
                let written = [TypeId::of::<EntityHandle>(), TypeId::of::<RawHandle>()];
                if !written.contains(&desc.identity) {
                    fault = fault.or(Some((
                        desc,
                        "its kind is that of a reference to an entity, and it is neither an `EntityHandle` nor a `RawHandle`: nothing could write the entity it holds; hold an `EntityHandle` in a field",
                    )));
                }
                continue;
            }
            if let Some(&known) = ranks.get(&desc.identity) {
                let known: Option<&&'static TypeDesc> = met.get(at(known));
                if known.is_some_and(|known| !describe_one_type(known, desc)) {
                    fault = fault.or(Some((
                        desc,
                        "its description carries the identity of another type: the two would share what is known of their references; give it the identity of its own type",
                    )));
                }
                continue;
            }
            #[cfg(test)]
            DESCRIPTIONS_WALKED.set(DESCRIPTIONS_WALKED.get().saturating_add(1));
            ranks.insert(desc.identity, rank_of(met.len()));
            met.push(desc);
            ahead.extend(fields_of_every_variant(desc).map(FieldDesc::type_desc));
        }
        // Whether each may hold one: a reference among its parts, or a part that may. The
        // last met first, their parts mostly answered before them.
        let mut reached = Self {
            ranks,
            holds: vec![false; met.len()],
            met,
            fault,
        };
        let mut changed = true;
        while changed {
            changed = false;
            for rank in (0..reached.met.len()).rev() {
                let Some(&desc) = reached.met.get(rank) else {
                    continue;
                };
                if reached.holds.get(rank).copied().unwrap_or(true)
                    || !fields_of_every_variant(desc).any(|field| reached.holds(field.type_desc()))
                {
                    continue;
                }
                if let Some(answer) = reached.holds.get_mut(rank) {
                    *answer = true;
                }
                changed = true;
            }
        }
        reached
    }

    /// The rank of `desc`, if met.
    fn rank(&self, desc: &'static TypeDesc) -> Option<u32> {
        self.ranks.get(&desc.identity).copied()
    }

    /// Whether a value of `desc`, a description met or a reference, may hold a reference.
    fn holds(&self, desc: &'static TypeDesc) -> bool {
        is_reference(desc)
            || self
                .rank(desc)
                .is_some_and(|rank| self.holds.get(at(rank)).copied().unwrap_or(false))
    }

    /// Whether some reference a value of `top` may hold lies more than `bound` bytes of a path
    /// away by the shape of its types alone (a field, its rank; an item, the rank 0; a variant
    /// then its field, both; an optional value, nothing), each reference at the fewest bytes
    /// of a path to it: with `FIELD_PATH_BYTES`, a reference no path can ever name
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 42 point (g)). The shortest ways from `top`, by the order
    /// of their bytes (a heap), each description settled once, the answer given at the first
    /// reference past `bound`; `ways`, the room of the walk, kept from one type to the next,
    /// only the ranks a walk touched set back for the next.
    fn names_past(&self, top: &'static TypeDesc, bound: usize, ways: &mut Ways) -> bool {
        let Some(root) = self.rank(top) else {
            return false;
        };
        let (best, ahead, touched) = ways;
        for &rank in touched.iter() {
            if let Some(slot) = best.get_mut(at(rank)) {
                *slot = usize::MAX;
            }
        }
        touched.clear();
        best.resize(self.met.len(), usize::MAX);
        ahead.clear();
        if let Some(slot) = best.get_mut(at(root)) {
            *slot = 0;
            touched.push(root);
        }
        ahead.push(core::cmp::Reverse((0_usize, root)));
        while let Some(core::cmp::Reverse((bytes, rank))) = ahead.pop() {
            let Some(&desc) = self.met.get(at(rank)) else {
                continue;
            };
            if best.get(at(rank)).is_some_and(|&known| known < bytes) {
                continue;
            }
            for (step, field) in steps_of(desc) {
                let far = bytes.saturating_add(step);
                let next = field.type_desc();
                if is_reference(next) {
                    if far > bound {
                        return true;
                    }
                } else if self.holds(next)
                    && let Some(next) = self.rank(next)
                    && let Some(known) = best.get_mut(at(next))
                    && far < *known
                {
                    if *known == usize::MAX {
                        touched.push(next);
                    }
                    *known = far;
                    ahead.push(core::cmp::Reverse((far, next)));
                }
            }
        }
        false
    }
}

/// The room of a walk of the shortest ways (`Reached::names_past`): the fewest bytes known to
/// each description met, by rank; the ways ahead, fewest bytes first; the ranks given bytes.
type Ways = (
    Vec<usize>,
    std::collections::BinaryHeap<core::cmp::Reverse<(usize, u32)>>,
    Vec<u32>,
);

/// The parts of `desc`, each with the fewest bytes a path to it takes from a value of `desc`:
/// the item of a list at the rank 0, that of an optional value without a step, a field at
/// its rank, a field of a variant after the rank of its variant.
fn steps_of(desc: &'static TypeDesc) -> impl Iterator<Item = (usize, &'static FieldDesc)> {
    let item = desc.item().map(|item| {
        let step = if matches!(desc.value_kind, ValueKind::Optional) {
            0
        } else {
            FieldPath::step_bytes_at(0)
        };
        (step, item)
    });
    let named = item
        .is_none()
        .then(|| {
            desc.fields
                .iter()
                .enumerate()
                .map(|(index, field)| (FieldPath::step_bytes_at(index), field))
                .chain(desc.variants.iter().enumerate().flat_map(|(variant, of)| {
                    of.fields.iter().enumerate().map(move |(index, field)| {
                        (
                            FieldPath::step_bytes_at(variant)
                                .saturating_add(FieldPath::step_bytes_at(index)),
                            field,
                        )
                    })
                }))
        })
        .into_iter()
        .flatten();
    item.into_iter().chain(named)
}

/// Whether a reference to an entity is reachable through `desc`, exactly: what a judged walk
/// asks past its bound (`Reach::entered_judged`), so that it refuses what the table refuses.
/// One walk of what `desc` reaches, with an allocation: only past the bound.
pub(super) fn reaches_a_reference(desc: &'static TypeDesc) -> bool {
    Reached::of(core::iter::once(desc)).holds(desc)
}

/// What a walk of the table enters of a value of a node.
enum Opened<'t> {
    /// Each item, the part `item`, a step of its rank when `stepped`.
    Items { item: u32, stepped: bool },
    /// The parts named, a step of `head` bytes before the rank of each.
    Fields { parts: &'t [Part], head: usize },
    /// Nothing: a variant the table does not know.
    Nothing,
}

impl ReferenceTable {
    /// The table of every type of `types`: the descriptions they reach and whether each may
    /// hold a reference (`Reached`), then the parts of those that may. Refused
    /// (`ecs.reflect_path_too_long`) when a type holds a reference that no path can name by the
    /// shape of its types alone, more than `FIELD_PATH_BYTES` bytes away (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
    /// amendment 42 point (g)), said in the journal with its name. Refused too
    /// (`ecs.declaration_refused`) when a part of a component, of a resource or of an event is
    /// described wrong by a reflection written by hand (`Reached::fault`). Never during a step.
    pub(crate) fn of(types: &FrozenTypes) -> Result<Self, EcsError> {
        #[cfg(test)]
        TABLES_MADE.set(TABLES_MADE.get().saturating_add(1));
        let tops: Vec<Option<&'static TypeDesc>> = types
            .keys()
            .map(|key| types.decl(key).ok().map(|decl| decl.desc))
            .collect();
        // The resources and the events in the same walk: a part described wrong is refused in
        // them too, and two types of one identity are met whatever the kinds that hold them.
        let others = types.resources().descs().chain(types.events().descs());
        let reached = Reached::of(tops.iter().flatten().copied().chain(others));
        if let Some((desc, reason)) = reached.fault {
            return Err(EcsError::DeclarationRefused {
                ty: desc.stable_name,
                reason,
            });
        }
        let mut ways = Ways::default();
        for &top in tops.iter().flatten() {
            if reached.holds(top) && reached.names_past(top, FIELD_PATH_BYTES, &mut ways) {
                t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    code = t3dd_reflect::codes::PATH_TOO_LONG,
                    "the type {} holds a reference to an entity farther than a path to a field can name (31 bytes of ranks, a field one byte, two past rank 127); the types are not frozen: bring the reference within 31 bytes of a path from the component, fewer structures nested above it",
                    top.stable_name
                );
                return Err(EcsError::Reflect(ReflectError::PathTooLong));
            }
        }
        // The nodes: those that may hold one, in a rank of their own.
        let mut dense = vec![HOLDS_NONE; reached.met.len()];
        let mut kept = 0_usize;
        for (slot, _) in dense
            .iter_mut()
            .zip(&reached.holds)
            .filter(|(_, holds)| **holds)
        {
            *slot = rank_of(kept);
            kept += 1;
        }
        let to = |desc: &'static TypeDesc| -> u32 {
            if is_reference(desc) {
                return IS_REFERENCE;
            }
            reached
                .rank(desc)
                .and_then(|rank| dense.get(at(rank)).copied())
                .unwrap_or(HOLDS_NONE)
        };
        let mut nodes = Vec::with_capacity(kept);
        let mut groups = Vec::new();
        let mut parts = Vec::new();
        let group = |fields: &'static [FieldDesc],
                     items: bool,
                     (groups, parts): (&mut Vec<(u32, u32)>, &mut Vec<Part>)| {
            let first = rank_of(parts.len());
            for (index, field) in fields.iter().enumerate() {
                let part = to(field.type_desc());
                if part != HOLDS_NONE {
                    parts.push(Part {
                        index: if items { 0 } else { rank_of(index) },
                        to: part,
                    });
                }
            }
            groups.push((first, rank_of(parts.len())));
        };
        for (desc, _) in reached
            .met
            .iter()
            .zip(&dense)
            .filter(|(_, node)| **node != HOLDS_NONE)
        {
            let first = rank_of(groups.len());
            let shape = match (desc.value_kind, desc.item()) {
                (ValueKind::List { .. }, Some(item)) => {
                    group(core::slice::from_ref(item), true, (&mut groups, &mut parts));
                    Shape::List
                }
                (ValueKind::Optional, Some(item)) => {
                    group(core::slice::from_ref(item), true, (&mut groups, &mut parts));
                    Shape::Optional
                }
                _ if !desc.variants.is_empty() => {
                    for variant in desc.variants {
                        group(variant.fields, false, (&mut groups, &mut parts));
                    }
                    Shape::Variants
                }
                _ => {
                    group(desc.fields, false, (&mut groups, &mut parts));
                    Shape::Fields
                }
            };
            nodes.push(Node {
                shape,
                groups: first,
                count: rank_of(groups.len()).saturating_sub(first),
            });
        }
        let roots = tops.iter().map(|top| top.map_or(HOLDS_NONE, to)).collect();
        Ok(Self {
            roots,
            nodes: nodes.into_boxed_slice(),
            groups: groups.into_boxed_slice(),
            parts: parts.into_boxed_slice(),
        })
    }

    /// Whether a value of the type of `key` may hold a reference to an entity, exact: a « no »
    /// is never wrong, a « yes » means a reference is reachable through its description. A key
    /// out of the table holds none.
    pub(crate) fn may_hold(&self, key: ComponentKey) -> bool {
        self.roots
            .get(key.index())
            .is_some_and(|&root| root != HOLDS_NONE)
    }

    /// Replaces each reference to an entity of `value`, a value of the type of `key`, by `map`
    /// of it: the parts the table says may hold one, each entered by one read of its node, the
    /// others never looked at; nothing for a type that holds none. Without an allocation.
    /// Refused as `map_entity_references` refuses (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 34 point 13): a
    /// reference deeper than a path can name, or a walk past `FIELD_PATH_BYTES` × (1 +
    /// `ecs.deferred.reference_depth`) values one inside the other; the references met before
    /// are written, the value is to be dropped.
    pub(crate) fn map_references(
        &self,
        key: ComponentKey,
        value: &mut dyn Reflect,
        map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
    ) -> Result<(), EcsError> {
        match self.roots.get(key.index()).copied() {
            None | Some(HOLDS_NONE) => Ok(()),
            Some(to) => self.enter(to, value, map, Reach::ROOT),
        }
    }

    /// Whether `map_references` would refuse `value`, a value of the type of `key`, read
    /// without a write: the same walk, the same bound, the same refusal. What an extraction in
    /// `Move` asks of each value before the first entity leaves.
    pub(crate) fn check_references(
        &self,
        key: ComponentKey,
        value: &dyn Reflect,
    ) -> Result<(), EcsError> {
        match self.roots.get(key.index()).copied() {
            None | Some(HOLDS_NONE) => Ok(()),
            Some(to) => self.read(to, value, Reach::ROOT),
        }
    }

    /// Enters `value`, of the part `to`, at `reach`.
    fn enter(
        &self,
        to: u32,
        value: &mut dyn Reflect,
        map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
        reach: Reach,
    ) -> Result<(), EcsError> {
        if to == IS_REFERENCE {
            if let Some(held) = entity_in(&*value) {
                reach.named()?;
                write_mapped(value, held, map);
            }
            return Ok(());
        }
        self.walk(to, value, map, reach)
    }

    /// Reads `value`, of the part `to`, at `reach`: `enter` without a write.
    fn read(&self, to: u32, value: &dyn Reflect, reach: Reach) -> Result<(), EcsError> {
        if to == IS_REFERENCE {
            if entity_in(value).is_some() {
                reach.named()?;
            }
            return Ok(());
        }
        let reach = reach.entered()?;
        match self.open(to, || value.variant_rank()) {
            Opened::Items { item, stepped } => {
                let mut index = 0;
                while let Some(part) = value.field(index) {
                    let bytes = if stepped {
                        FieldPath::step_bytes_at(index)
                    } else {
                        0
                    };
                    self.read(item, part, reach.at(bytes))?;
                    index += 1;
                }
            }
            Opened::Fields { parts, head } => {
                for part in parts {
                    let index = at(part.index);
                    if let Some(field) = value.field(index) {
                        let bytes = head.saturating_add(FieldPath::step_bytes_at(index));
                        self.read(part.to, field, reach.at(bytes))?;
                    }
                }
            }
            Opened::Nothing => {}
        }
        Ok(())
    }

    /// The parts of group `rank`.
    fn group(&self, rank: u32) -> &[Part] {
        self.groups
            .get(at(rank))
            .and_then(|&(first, end)| self.parts.get(at(first)..at(end)))
            .unwrap_or_default()
    }

    /// What a walk enters of a value of the node `node`, one read of it; `variant`, the rank
    /// of the current variant of the value, asked of an enumeration only.
    fn open(&self, node: u32, variant: impl FnOnce() -> Option<usize>) -> Opened<'_> {
        let Some(node) = self.nodes.get(at(node)).copied() else {
            return Opened::Nothing;
        };
        match node.shape {
            Shape::List | Shape::Optional => match self.group(node.groups).first() {
                Some(item) => Opened::Items {
                    item: item.to,
                    stepped: node.shape == Shape::List,
                },
                None => Opened::Nothing,
            },
            Shape::Fields => Opened::Fields {
                parts: self.group(node.groups),
                head: 0,
            },
            Shape::Variants => match variant()
                .and_then(|variant| u32::try_from(variant).ok())
                .filter(|&variant| variant < node.count)
            {
                Some(variant) => Opened::Fields {
                    parts: self.group(node.groups.saturating_add(variant)),
                    head: FieldPath::step_bytes_at(at(variant)),
                },
                None => Opened::Nothing,
            },
        }
    }

    /// Walks the parts of `value`, a value of the node `node`, at `reach`.
    fn walk(
        &self,
        node: u32,
        value: &mut dyn Reflect,
        map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
        reach: Reach,
    ) -> Result<(), EcsError> {
        let reach = reach.entered()?;
        #[cfg(test)]
        walked_here();
        match self.open(node, || value.variant_rank()) {
            Opened::Items { item, stepped } => {
                let mut index = 0;
                while let Some(part) = value.field_mut(index) {
                    let bytes = if stepped {
                        FieldPath::step_bytes_at(index)
                    } else {
                        0
                    };
                    self.enter(item, part, map, reach.at(bytes))?;
                    index += 1;
                }
            }
            Opened::Fields { parts, head } => {
                for part in parts {
                    let index = at(part.index);
                    if let Some(field) = value.field_mut(index) {
                        let bytes = head.saturating_add(FieldPath::step_bytes_at(index));
                        self.enter(part.to, field, map, reach.at(bytes))?;
                    }
                }
            }
            Opened::Nothing => {}
        }
        Ok(())
    }
}

#[cfg(test)]
std::thread_local! {
    /// The descriptions `Reached::of` walked on this thread, each once.
    pub(super) static DESCRIPTIONS_WALKED: core::cell::Cell<u64> =
        const { core::cell::Cell::new(0) };
    /// The tables made on this thread (`ReferenceTable::of`).
    pub(super) static TABLES_MADE: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The values the walks of the table entered on this thread.
    pub(super) static TABLE_WALKED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The lowest address of the stack a walk of the references reached on this thread: what a
    /// test reads to tell the stack a walk takes.
    pub(super) static STACK_LOWEST: core::cell::Cell<usize> =
        const { core::cell::Cell::new(usize::MAX) };
}

/// Counts a value entered by a walk of the table, and the stack it reached.
#[cfg(test)]
fn walked_here() {
    TABLE_WALKED.set(TABLE_WALKED.get().saturating_add(1));
    mark_stack();
}

/// Keeps the lowest address of the stack a walk of the references reached on this thread
/// (`STACK_LOWEST`): the walk of the table and the judged walks call it.
#[cfg(test)]
pub(super) fn mark_stack() {
    let mark = 0_u8;
    STACK_LOWEST.set(STACK_LOWEST.get().min(core::ptr::from_ref(&mark).addr()));
}
