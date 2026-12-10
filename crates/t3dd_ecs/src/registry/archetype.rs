//! The graph of the archetypes: each exact set of dense types an entity can have, created on
//! demand and never destroyed during a session, and the edges "add this type" and "remove
//! this type" kept in the source archetype, so that a second identical passage looks nothing
//! up (docs/design/ecs.md §3.5). Above the gate of the storage: whatever stores the rows, the
//! archetypes and their numbers are these.

use t3dd_collections::{BitSet, FastHash, FastMap};

use crate::registry::error::{EcsError, RekeyRefusal};
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::{EcsRules, rows_per_chunk_rule};
use crate::registry::{ArchetypeId, ComponentKey, KeyMap};

/// One archetype: its types, and what follows from them.
#[derive(Debug)]
pub(crate) struct Archetype {
    /// The dense types, sorted by key.
    keys: Box<[ComponentKey]>,
    /// The same, as a set of bits on the keys.
    bits: BitSet,
    /// The dense types, in the order of their stable names: the order of the fingerprints.
    by_name: Box<[ComponentKey]>,
    /// The types that have a column (of a size, or with a switch), sorted by key.
    columns: Box<[ComponentKey]>,
    /// The rows of a chunk: a power of two, chosen at the creation of the archetype.
    rows_per_chunk: u32,
    /// The bytes of a row in the columns: what a row left empty in a chunk costs.
    row_bytes: u64,
    /// The type that groups the rows, if the archetype carries one.
    group_key: Option<ComponentKey>,
    /// The archetype reached by adding or removing a type, by its edge (`edge_of`).
    edges: FastMap<u32, ArchetypeId>,
    /// The archetype reached by removing several types at once, by the set of the types
    /// removed, in any order (`ArchetypeGraph::step_removing`): a few entries, read by a walk
    /// that allocates nothing.
    removals: Vec<(Box<[ComponentKey]>, ArchetypeId)>,
}

/// The edge of the graph that adds (`add`) or removes the type `key`: `key << 1 | 1` to add,
/// `key << 1` to remove.
fn edge_of(key: ComponentKey, add: bool) -> u32 {
    (u32::from(key.raw()) << 1) | u32::from(add)
}

/// The type of `edge` and whether it adds it (`edge_of`): an edge holds a key of 16 bits and
/// one bit, so the key comes back whole.
fn edge_parts(edge: u32) -> (ComponentKey, bool) {
    // The two low bytes after the shift are the 16 bits `edge_of` shifted in, and only them.
    let [low, high, _, _] = (edge >> 1).to_le_bytes();
    (ComponentKey(u16::from_le_bytes([low, high])), edge & 1 == 1)
}

impl Archetype {
    /// The dense types in the order of their stable names.
    pub(crate) fn by_name(&self) -> &[ComponentKey] {
        &self.by_name
    }

    /// The types that have a column.
    pub(crate) fn columns(&self) -> &[ComponentKey] {
        &self.columns
    }

    /// The rows of a chunk.
    pub(crate) fn rows_per_chunk(&self) -> u32 {
        self.rows_per_chunk
    }

    /// The bytes of a row in the columns.
    pub(crate) fn row_bytes(&self) -> u64 {
        self.row_bytes
    }

    /// The type that groups the rows.
    pub(crate) fn group_key(&self) -> Option<ComponentKey> {
        self.group_key
    }

    /// Whether the archetype has the dense type `key`.
    pub(crate) fn has(&self, key: ComponentKey) -> bool {
        self.bits.contains(key.index())
    }
}

/// The archetypes of a world, by number, and their edges.
#[derive(Debug)]
pub(crate) struct ArchetypeGraph {
    archetypes: Vec<Archetype>,
    by_keys: FastMap<Box<[ComponentKey]>, ArchetypeId>,
    /// The size of a chunk the archetypes made from now on aim at, resolved once from the
    /// rules (`EcsRules::chunk_target`): when the world is made and when it takes rules that
    /// move it, never at the creation of an archetype (docs/design/ecs.md amendment 25 point
    /// 34 (e)).
    chunk_target: u32,
}

/// The number of the archetype without any dense type, made with the graph.
pub(crate) const EMPTY_ARCHETYPE: ArchetypeId = ArchetypeId(0);

impl ArchetypeGraph {
    /// A graph that holds the empty archetype.
    pub(crate) fn new(types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError> {
        let mut graph = Self {
            archetypes: Vec::new(),
            by_keys: FastMap::default(),
            chunk_target: rules.chunk_target(),
        };
        graph.create(Box::new([]), types, rules)?;
        Ok(graph)
    }

    /// The size of a chunk the archetypes made from now on aim at.
    pub(crate) fn chunk_target(&self) -> u32 {
        self.chunk_target
    }

    /// Takes the size of a chunk `rules` resolve, for the archetypes made from now on.
    pub(crate) fn take_chunk_target(&mut self, rules: &EcsRules) {
        self.chunk_target = rules.chunk_target();
    }

    /// The archetype `id`.
    pub(crate) fn get(&self, id: ArchetypeId) -> Result<&Archetype, EcsError> {
        self.archetypes
            .get(id.index())
            .ok_or(EcsError::UnknownArchetype)
    }

    /// The count of archetypes.
    pub(crate) fn len(&self) -> usize {
        self.archetypes.len()
    }

    /// The archetypes and their numbers, in the order of creation: `create` refuses an
    /// archetype whose number does not hold in 32 bits, so each rank is its number.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (ArchetypeId, &Archetype)> {
        self.iter_from(0)
    }

    /// The archetypes from the number `start` on, with their numbers, in the order of
    /// creation: the ones before are not walked (nothing when `start` is past the last).
    /// Archetypes are only ever pushed, never removed nor moved: a number seen once stays.
    pub(crate) fn iter_from(
        &self,
        start: usize,
    ) -> impl Iterator<Item = (ArchetypeId, &Archetype)> {
        self.archetypes
            .get(start..)
            .unwrap_or_default()
            .iter()
            .zip(t3dd_base::noise::saturated_u32(start)..)
            .map(|(archetype, raw)| (ArchetypeId(raw), archetype))
    }

    /// The archetype reached from `from` by adding (`add`) or removing the dense type `key`,
    /// through the kept edge, or found or created then kept. Returns it, and whether it was
    /// created (its columns are then to be made by the storage). Before a creation,
    /// `before_create` receives the types of the new archetype: a refusal leaves the graph as
    /// it was.
    pub(crate) fn step(
        &mut self,
        from: ArchetypeId,
        key: ComponentKey,
        add: bool,
        types: &FrozenTypes,
        rules: &EcsRules,
        before_create: &mut dyn FnMut(&[ComponentKey]) -> Result<(), EcsError>,
    ) -> Result<(ArchetypeId, bool), EcsError> {
        let edge = edge_of(key, add);
        let source = self.get(from)?;
        if let Some(&to) = source.edges.get(&edge) {
            return Ok((to, false));
        }
        if source.has(key) == add {
            return Ok((from, false));
        }
        let keys: Box<[ComponentKey]> = if add {
            let mut keys = source.keys.to_vec();
            let at = keys.partition_point(|existing| *existing < key);
            keys.insert(at, key);
            keys.into_boxed_slice()
        } else {
            source
                .keys
                .iter()
                .copied()
                .filter(|existing| *existing != key)
                .collect()
        };
        let (to, created) = self.found_or_created(keys, types, rules, before_create)?;
        if let Some(source) = self.archetypes.get_mut(from.index()) {
            source.edges.insert(edge, to);
        }
        Ok((to, created))
    }

    /// The archetype reached from `from` by removing every dense type of `removed` at once (no
    /// type twice), through the kept edge of that set, or found or created then kept: one
    /// archetype made at most, never the archetypes between (docs/design/ecs.md amendment 53).
    /// Returns it, and whether it was created; `before_create` as for `step`. One type: `step`.
    pub(crate) fn step_removing(
        &mut self,
        from: ArchetypeId,
        removed: &[ComponentKey],
        types: &FrozenTypes,
        rules: &EcsRules,
        before_create: &mut dyn FnMut(&[ComponentKey]) -> Result<(), EcsError>,
    ) -> Result<(ArchetypeId, bool), EcsError> {
        if let [key] = removed {
            return self.step(from, *key, false, types, rules, before_create);
        }
        let source = self.get(from)?;
        let kept_edge = source.removals.iter().find(|(set, _)| {
            set.len() == removed.len() && removed.iter().all(|key| set.contains(key))
        });
        if let Some(&(_, to)) = kept_edge {
            return Ok((to, false));
        }
        // Off the way of a step taken again: the first passage of this set from `from`.
        let keys: Box<[ComponentKey]> = source
            .keys
            .iter()
            .copied()
            .filter(|key| !removed.contains(key))
            .collect();
        let (to, created) = self.found_or_created(keys, types, rules, before_create)?;
        if let Some(source) = self.archetypes.get_mut(from.index()) {
            source.removals.push((removed.into(), to));
        }
        Ok((to, created))
    }

    /// The archetype of the types `keys`, found by them, or created once `before_create`
    /// accepted them (`step`, `step_removing`). Returns it, and whether it was created.
    fn found_or_created(
        &mut self,
        keys: Box<[ComponentKey]>,
        types: &FrozenTypes,
        rules: &EcsRules,
        before_create: &mut dyn FnMut(&[ComponentKey]) -> Result<(), EcsError>,
    ) -> Result<(ArchetypeId, bool), EcsError> {
        if let Some(&to) = self.by_keys.get(&keys) {
            return Ok((to, false));
        }
        before_create(&keys)?;
        Ok((self.create(keys, types, rules)?, true))
    }

    /// The same graph at the new keys of `map`, the types of `types` (`World::rekey`), made
    /// beside the world, which takes it whole: each archetype keeps its number, its rows by
    /// chunk and the bytes of its rows; its keys, its columns, its group key and the order of
    /// its stable names are those of the new types, sorted again; its edges and the table that
    /// finds it by its types follow. Refused (`TypeGone`) when an archetype, even empty,
    /// holds a type `types` forgets. Linear in the types of the archetypes and their edges.
    pub(crate) fn rekeyed(
        &self,
        old: &FrozenTypes,
        types: &FrozenTypes,
        map: &KeyMap,
    ) -> Result<Self, EcsError> {
        let renamed = |key: ComponentKey| {
            map.component(key).ok_or(EcsError::RekeyRefused {
                ty: Some(old.name_of(key)),
                reason: RekeyRefusal::TypeGone,
            })
        };
        let renamed_all = |keys: &[ComponentKey]| -> Result<Box<[ComponentKey]>, EcsError> {
            keys.iter().map(|&key| renamed(key)).collect()
        };
        let mut archetypes = Vec::with_capacity(self.archetypes.len());
        let mut by_keys =
            FastMap::with_capacity_and_hasher(self.archetypes.len(), FastHash::default());
        for (id, archetype) in self.iter() {
            let mut keys = renamed_all(&archetype.keys)?;
            keys.sort_unstable();
            let mut columns = renamed_all(&archetype.columns)?;
            columns.sort_unstable();
            let mut bits = BitSet::with_capacity(types.len());
            for key in keys.iter() {
                bits.insert(key.index());
            }
            let mut edges =
                FastMap::with_capacity_and_hasher(archetype.edges.len(), FastHash::default());
            for (&edge, &to) in &archetype.edges {
                let (key, add) = edge_parts(edge);
                edges.insert(edge_of(renamed(key)?, add), to);
            }
            let removals = archetype
                .removals
                .iter()
                .map(|(set, to)| Ok((renamed_all(set)?, *to)))
                .collect::<Result<Vec<_>, EcsError>>()?;
            // A type found by a former name has another stable name: sorted again.
            let mut by_name = keys.clone();
            by_name.sort_unstable_by_key(|key| types.name_of(*key));
            by_keys.insert(keys.clone(), id);
            archetypes.push(Archetype {
                keys,
                bits,
                by_name,
                columns,
                rows_per_chunk: archetype.rows_per_chunk,
                row_bytes: archetype.row_bytes,
                group_key: archetype.group_key.map(renamed).transpose()?,
                edges,
                removals,
            });
        }
        Ok(Self {
            archetypes,
            by_keys,
            chunk_target: self.chunk_target,
        })
    }

    /// Creates the archetype of `keys`, sorted.
    fn create(
        &mut self,
        keys: Box<[ComponentKey]>,
        types: &FrozenTypes,
        rules: &EcsRules,
    ) -> Result<ArchetypeId, EcsError> {
        let raw = u32::try_from(self.archetypes.len()).map_err(|_| EcsError::Full)?;
        let id = ArchetypeId(raw);
        let mut bits = BitSet::with_capacity(types.len());
        let mut columns = Vec::new();
        let mut row_bytes = 0_usize;
        let mut group_key = None;
        for &key in keys.iter() {
            bits.insert(key.index());
            let decl = types.decl(key)?;
            if decl.has_column() {
                columns.push(key);
                row_bytes = row_bytes.saturating_add(decl.value_bytes());
            }
            if decl.group_key {
                if group_key.is_some() {
                    return Err(EcsError::DeclarationRefused {
                        ty: decl.desc.stable_name,
                        reason: "an archetype carries one group key at most",
                    });
                }
                group_key = Some(key);
            }
        }
        let mut by_name = keys.to_vec();
        by_name.sort_unstable_by_key(|key| types.name_of(*key));
        let rows_per_chunk = rows_per_chunk_rule(
            self.chunk_target,
            row_bytes,
            rules.chunk_min_rows,
            rules.chunk_max_rows,
        );
        self.by_keys.insert(keys.clone(), id);
        self.archetypes.push(Archetype {
            keys,
            bits,
            by_name: by_name.into_boxed_slice(),
            columns: columns.into_boxed_slice(),
            rows_per_chunk,
            row_bytes: u64::try_from(row_bytes).unwrap_or(u64::MAX),
            group_key,
            edges: FastMap::default(),
            removals: Vec::new(),
        });
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::registry::decl::ComponentSet;

    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "graph.mark0")]
    struct Mark0(u8);

    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "graph.mark1")]
    struct Mark1(u8);

    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "graph.mark2")]
    struct Mark2(u8);

    static MARKS: ComponentSet = crate::component_set!(graph: Mark0, Mark1, Mark2);

    #[test]
    fn the_archetypes_from_a_number_are_those_after_it() -> Result<(), EcsError> {
        let types = crate::test_support::types_of(&[&MARKS])?;
        let rules = crate::test_support::test_rules();
        let keys: Vec<ComponentKey> = types.keys().collect();
        let mut graph = ArchetypeGraph::new(&types, &rules)?;
        // Each set of the three types: eight archetypes, the empty one first.
        for set in 1_usize..8 {
            let mut at = EMPTY_ARCHETYPE;
            for (bit, &key) in keys.iter().enumerate() {
                if set & (1 << bit) != 0 {
                    at = graph
                        .step(at, key, true, &types, &rules, &mut |_| Ok(()))?
                        .0;
                }
            }
        }
        assert_eq!(graph.len(), 8);
        // From every number, and past the last: the archetypes after it, with their own
        // numbers; each the archetype its number finds, the same in memory.
        for start in 0..graph.len() + 3 {
            let from: Vec<(ArchetypeId, &Archetype)> = graph.iter_from(start).collect();
            let by_number = (start..graph.len())
                .map(|at| u32::try_from(at).map(ArchetypeId))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| EcsError::Full)?;
            let numbers: Vec<ArchetypeId> = from.iter().map(|&(id, _)| id).collect();
            assert_eq!(numbers, by_number, "from {start}");
            for (id, archetype) in from {
                assert!(core::ptr::eq(archetype, graph.get(id)?), "{id:?}");
            }
        }
        Ok(())
    }

    /// An edge gives back its type and its way whole, up to the last key of 16 bits.
    #[test]
    fn an_edge_gives_back_its_type_and_its_way() {
        for raw in [0, 1, 0x7fff, 0x8000, u16::MAX] {
            for add in [false, true] {
                let key = ComponentKey(raw);
                assert_eq!(edge_parts(edge_of(key, add)), (key, add));
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "lead.first")]
    struct Lead(u8);

    /// A type declared before the marks, so that a second freeze gives the marks other keys.
    static LEAD: ComponentSet = crate::component_set!(lead: Lead);

    /// The archetype without several types is reached by an edge kept for that set: taken up
    /// again by a second removal, whatever the order of its types, without a search nor a
    /// creation; and kept, at the new keys, by the graph a new freeze of the types makes
    /// (`rekeyed`) (docs/design/ecs.md amendment 53 point 5).
    #[test]
    fn the_edge_of_a_set_removed_is_kept() -> Result<(), EcsError> {
        let types = crate::test_support::types_of(&[&MARKS])?;
        let rules = crate::test_support::test_rules();
        let marks = |types: &FrozenTypes| -> Result<[ComponentKey; 3], EcsError> {
            let key = |found: Option<ComponentKey>| found.ok_or(EcsError::UnknownType);
            Ok([
                key(types.key_of::<Mark0>())?,
                key(types.key_of::<Mark1>())?,
                key(types.key_of::<Mark2>())?,
            ])
        };
        let [m0, m1, m2] = marks(&types)?;
        let mut graph = ArchetypeGraph::new(&types, &rules)?;
        let mut whole = EMPTY_ARCHETYPE;
        // Built from the last mark: the archetype of the first alone is not made on the way.
        for key in [m2, m1, m0] {
            whole = graph
                .step(whole, key, true, &types, &rules, &mut |_| Ok(()))?
                .0;
        }
        let made = graph.len();
        let (alone, created) =
            graph.step_removing(whole, &[m2, m1], &types, &rules, &mut |_| Ok(()))?;
        assert!(created);
        assert_eq!(graph.len(), made + 1);
        assert_eq!(&*graph.get(alone)?.keys, &[m0]);
        // The edge kept, in any order: no search, no creation.
        let mut searched = false;
        let again = graph.step_removing(whole, &[m1, m2], &types, &rules, &mut |_| {
            searched = true;
            Ok(())
        })?;
        assert_eq!(again, (alone, false));
        assert!(!searched);
        assert_eq!(graph.get(whole)?.removals.len(), 1);
        // A new freeze, the marks at other keys: the edge follows them.
        let new = crate::test_support::types_of(&[&LEAD, &MARKS])?;
        let map = types.key_map_to(&new)?;
        let [n0, n1, n2] = marks(&new)?;
        assert_ne!([n0, n1, n2], [m0, m1, m2], "the keys moved");
        let mut moved = graph.rekeyed(&types, &new, &map)?;
        let [(set, to)] = &moved.get(whole)?.removals[..] else {
            panic!("one edge of a set removed, kept");
        };
        assert_eq!((set.len(), *to), (2, alone));
        assert!(set.contains(&n1) && set.contains(&n2));
        let kept = moved.step_removing(whole, &[n2, n1], &new, &rules, &mut |_| Ok(()))?;
        assert_eq!(kept, (alone, false));
        assert_eq!(&*moved.get(alone)?.keys, &[n0]);
        assert_eq!(moved.len(), made + 1);
        Ok(())
    }
}
