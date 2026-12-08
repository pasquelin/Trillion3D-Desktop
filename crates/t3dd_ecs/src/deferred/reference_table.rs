//! The table of the references of a freeze (docs/design/ecs.md amendment 34 point 12): for each
//! description its types reach that may hold a reference to an entity, the parts of it that
//! may (a field, the fields of each variant, the items of a list or of an optional value), each
//! with what it is: a reference, or a description of the table. Made once, at the end of the
//! freeze, by the one walk of its types that tells which of them may hold a reference
//! (`FrozenTypes::may_hold_references`); every world of the freeze reads it, none makes it
//! again (amendment 35 point 3). The pending entities a plan replaces, the local references of a
//! creation batch and the references of an extraction are replaced through it: one read per
//! value entered, no judgment during a step, no part looked at that holds no reference.
//!
//! The key of a description is its dense rank in the table, given by the walk, never its
//! address: the parts of a node name the ranks of theirs, so a walk follows ranks from the
//! type of the value down and never looks an address up (the compiler gives a constant no
//! single address: the description a value gives may not be the one its type declares).

use t3dd_collections::FastMap;
use t3dd_reflect::{FieldDesc, Reflect, TypeDesc, ValueKind};

use crate::entity::EntityHandle;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;

use super::values::{Reach, fields_of, held_entity, step_bytes, write_mapped};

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

/// The address of `desc`: what tells two descriptions apart while the table is made.
fn address(desc: &'static TypeDesc) -> usize {
    core::ptr::from_ref(desc).addr()
}

/// Whether `desc` is that of a reference to an entity (an `EntityHandle` or a `RawHandle`).
fn is_reference(desc: &'static TypeDesc) -> bool {
    matches!(desc.value_kind, ValueKind::EntityHandle)
}

/// A count of a table as a `u32`: a freeze holds far fewer descriptions.
fn rank_of(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(HOLDS_NONE)
}

/// A rank of a table as an index.
fn at(rank: u32) -> usize {
    usize::try_from(rank).unwrap_or(usize::MAX)
}

impl ReferenceTable {
    /// The table of every type of `types`: one walk of the descriptions they reach, each met
    /// once whatever the number of types that share it, without recursion (a stack of its own,
    /// so that no depth of a type wears the stack of the thread out); then whether each may
    /// hold a reference, exact (a loop of descriptions answered when nothing more changes);
    /// then the parts of those that may. Never during a step.
    pub(crate) fn of(types: &FrozenTypes) -> Self {
        #[cfg(test)]
        TABLES_MADE.set(TABLES_MADE.get().saturating_add(1));
        let tops: Vec<Option<&'static TypeDesc>> = types
            .keys()
            .map(|key| types.decl(key).ok().map(|decl| decl.desc))
            .collect();
        // The descriptions reached, each with its rank; the references are not kept.
        let mut ranks: FastMap<usize, u32> = FastMap::default();
        let mut met: Vec<&'static TypeDesc> = Vec::new();
        let mut ahead: Vec<&'static TypeDesc> = tops.iter().flatten().copied().collect();
        while let Some(desc) = ahead.pop() {
            if is_reference(desc) || ranks.contains_key(&address(desc)) {
                continue;
            }
            ranks.insert(address(desc), rank_of(met.len()));
            met.push(desc);
            ahead.extend(fields_of(desc).map(FieldDesc::type_desc));
        }
        // Whether each may hold one: a reference among its parts, or a part that may. The
        // last met first, their parts mostly answered before them.
        let mut holds = vec![false; met.len()];
        let reaches = |desc: &'static TypeDesc, holds: &[bool]| {
            is_reference(desc)
                || ranks
                    .get(&address(desc))
                    .is_some_and(|&rank| holds.get(at(rank)).copied().unwrap_or(false))
        };
        let mut changed = true;
        while changed {
            changed = false;
            for (rank, desc) in met.iter().enumerate().rev() {
                if holds.get(rank).copied().unwrap_or(true) {
                    continue;
                }
                if fields_of(desc).any(|field| reaches(field.type_desc(), &holds)) {
                    if let Some(answer) = holds.get_mut(rank) {
                        *answer = true;
                    }
                    changed = true;
                }
            }
        }
        // The nodes: those that may hold one, in a rank of their own.
        let mut dense = vec![HOLDS_NONE; met.len()];
        let mut kept = 0_usize;
        for (rank, slot) in dense.iter_mut().enumerate() {
            if holds.get(rank).copied().unwrap_or(false) {
                *slot = rank_of(kept);
                kept += 1;
            }
        }
        let to = |desc: &'static TypeDesc| -> u32 {
            if is_reference(desc) {
                return IS_REFERENCE;
            }
            ranks
                .get(&address(desc))
                .and_then(|&rank| dense.get(at(rank)).copied())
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
        for (rank, desc) in met.iter().enumerate() {
            if dense.get(rank).is_none_or(|&node| node == HOLDS_NONE) {
                continue;
            }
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
        Self {
            roots,
            nodes: nodes.into_boxed_slice(),
            groups: groups.into_boxed_slice(),
            parts: parts.into_boxed_slice(),
        }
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
    /// Refused as `map_entity_references` refuses (docs/design/ecs.md amendment 34 point 13): a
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

    /// Enters `value`, of the part `to`, at `reach`.
    fn enter(
        &self,
        to: u32,
        value: &mut dyn Reflect,
        map: &mut dyn FnMut(EntityHandle) -> EntityHandle,
        reach: Reach,
    ) -> Result<(), EcsError> {
        if to == IS_REFERENCE {
            if let Some(held) = held_entity(&*value) {
                reach.named()?;
                write_mapped(value, held, map);
            }
            return Ok(());
        }
        self.walk(to, value, map, reach)
    }

    /// The parts of group `rank`.
    fn group(&self, rank: u32) -> &[Part] {
        self.groups
            .get(at(rank))
            .and_then(|&(first, end)| self.parts.get(at(first)..at(end)))
            .unwrap_or_default()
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
        let Some(node) = self.nodes.get(at(node)).copied() else {
            return Ok(());
        };
        let (group, head) = match node.shape {
            Shape::List | Shape::Optional => {
                let Some(&item) = self.group(node.groups).first() else {
                    return Ok(());
                };
                let stepped = node.shape == Shape::List;
                let mut index = 0;
                while let Some(part) = value.field_mut(index) {
                    let bytes = if stepped { step_bytes(index) } else { 0 };
                    self.enter(item.to, part, map, reach.at(bytes))?;
                    index += 1;
                }
                return Ok(());
            }
            Shape::Fields => (node.groups, 0),
            Shape::Variants => {
                let Some(variant) = value
                    .variant_rank()
                    .and_then(|variant| u32::try_from(variant).ok())
                    .filter(|&variant| variant < node.count)
                else {
                    return Ok(());
                };
                (node.groups.saturating_add(variant), step_bytes(at(variant)))
            }
        };
        for part in self.group(group) {
            let index = at(part.index);
            if let Some(field) = value.field_mut(index) {
                let bytes = head.saturating_add(step_bytes(index));
                self.enter(part.to, field, map, reach.at(bytes))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
std::thread_local! {
    /// The tables made on this thread (`ReferenceTable::of`).
    pub(super) static TABLES_MADE: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The values the walks of the table entered on this thread.
    pub(super) static TABLE_WALKED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The lowest address of the stack a walk of the table reached on this thread: what a test
    /// reads to tell the stack a walk takes.
    pub(super) static STACK_LOWEST: core::cell::Cell<usize> =
        const { core::cell::Cell::new(usize::MAX) };
}

/// Counts a value entered by a walk of the table, and the stack it reached.
#[cfg(test)]
fn walked_here() {
    let mark = 0_u8;
    let here = core::ptr::from_ref(&mark).addr();
    TABLE_WALKED.set(TABLE_WALKED.get().saturating_add(1));
    STACK_LOWEST.set(STACK_LOWEST.get().min(here));
}
