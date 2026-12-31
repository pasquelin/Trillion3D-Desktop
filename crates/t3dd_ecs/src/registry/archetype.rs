//! The graph of the archetypes: each exact set of dense types an entity can have, created on
//! demand and never destroyed during a session, and the edges "add this type" and "remove
//! this type" kept in the source archetype, so that a second identical passage looks nothing
//! up (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.5). Above the gate of the storage: whatever stores the rows, the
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
    /// The archetype reached by adding several types at once, by the set of the types added,
    /// sorted (`ArchetypeGraph::step_set`): found by the slice of a caller, without an
    /// allocation. None from the empty archetype, whose arrival is the set itself (`by_keys`).
    added_sets: FastMap<Box<[ComponentKey]>, ArchetypeId>,
    /// The archetype reached by removing several types at once, by the set of the types
    /// removed, sorted (`ArchetypeGraph::step_set`).
    removed_sets: FastMap<Box<[ComponentKey]>, ArchetypeId>,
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
    /// move it, never at the creation of an archetype (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 25 point
    /// 34 (e)).
    chunk_target: u32,
}

/// Whether the sorted keys `keys` name a type twice: two neighbours equal.
fn names_a_type_twice(keys: &[ComponentKey]) -> bool {
    keys.iter()
        .zip(keys.iter().skip(1))
        .any(|(before, after)| before == after)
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
            .zip(t3dd_base::saturated_u32(start)..)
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
        let keys: Vec<ComponentKey> = if add {
            let mut keys = source.keys.to_vec();
            let at = keys.partition_point(|existing| *existing < key);
            keys.insert(at, key);
            keys
        } else {
            source
                .keys
                .iter()
                .copied()
                .filter(|existing| *existing != key)
                .collect()
        };
        let (to, created) = self.found_or_created(&keys, types, rules, before_create)?;
        if let Some(source) = self.archetypes.get_mut(from.index()) {
            source.edges.insert(edge, to);
        }
        Ok((to, created))
    }

    /// The archetype reached from `from` by adding (`add`) or removing every dense type of
    /// `keys` at once, sorted by its caller, none twice (`DuplicateComponent` otherwise):
    /// through the kept edge of that set, else found by its types (`by_keys`), else created;
    /// then the edge kept. One archetype made at most, never the archetypes between (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md).
    /// Returns it, and whether it was created; `before_create` as for
    /// `step`. One type: `step`; none: `from`. Added to the empty archetype, the set is the
    /// arrival: found by it, no edge kept. A passage taken again reads one table and
    /// allocates nothing.
    pub(crate) fn step_set(
        &mut self,
        from: ArchetypeId,
        keys: &[ComponentKey],
        add: bool,
        types: &FrozenTypes,
        rules: &EcsRules,
        before_create: &mut dyn FnMut(&[ComponentKey]) -> Result<(), EcsError>,
    ) -> Result<(ArchetypeId, bool), EcsError> {
        // Every caller sorts its set: an order broken is a fault of the caller, not of the set.
        debug_assert!(
            keys.is_sorted(),
            "the types of a set are sorted by its caller"
        );
        if names_a_type_twice(keys) {
            return Err(EcsError::DuplicateComponent);
        }
        match keys {
            [] => return Ok((from, false)),
            [key] => return self.step(from, *key, add, types, rules, before_create),
            _ => {}
        }
        let source = self.get(from)?;
        if add && source.keys.is_empty() {
            return self.found_or_created(keys, types, rules, before_create);
        }
        let kept = if add {
            &source.added_sets
        } else {
            &source.removed_sets
        };
        if let Some(&to) = kept.get(keys) {
            return Ok((to, false));
        }
        // Off the way of a passage taken again: the first passage of this set from `from`.
        let arrival: Vec<ComponentKey> = if add {
            let mut merged = Vec::with_capacity(source.keys.len() + keys.len());
            merged.extend_from_slice(&source.keys);
            merged.extend_from_slice(keys);
            merged.sort_unstable();
            merged.dedup();
            merged
        } else {
            source
                .keys
                .iter()
                .copied()
                .filter(|key| keys.binary_search(key).is_err())
                .collect()
        };
        let (to, created) = self.found_or_created(&arrival, types, rules, before_create)?;
        if let Some(source) = self.archetypes.get_mut(from.index()) {
            let kept = if add {
                &mut source.added_sets
            } else {
                &mut source.removed_sets
            };
            kept.insert(keys.into(), to);
        }
        Ok((to, created))
    }

    /// The archetype of the types `keys`, sorted, found by them, or created once
    /// `before_create` accepted them (`step`, `step_set`). Returns it, and whether it was
    /// created.
    fn found_or_created(
        &mut self,
        keys: &[ComponentKey],
        types: &FrozenTypes,
        rules: &EcsRules,
        before_create: &mut dyn FnMut(&[ComponentKey]) -> Result<(), EcsError>,
    ) -> Result<(ArchetypeId, bool), EcsError> {
        if let Some(&to) = self.by_keys.get(keys) {
            return Ok((to, false));
        }
        before_create(keys)?;
        Ok((self.create(keys.into(), types, rules)?, true))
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
        // A set of types kept as an edge, at the new keys, sorted again.
        let renamed_sets = |sets: &FastMap<Box<[ComponentKey]>, ArchetypeId>| {
            let mut renamed = FastMap::with_capacity_and_hasher(sets.len(), FastHash::default());
            for (set, &to) in sets {
                let mut set = renamed_all(set)?;
                set.sort_unstable();
                renamed.insert(set, to);
            }
            Ok::<_, EcsError>(renamed)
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
            let added_sets = renamed_sets(&archetype.added_sets)?;
            let removed_sets = renamed_sets(&archetype.removed_sets)?;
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
                added_sets,
                removed_sets,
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
            added_sets: FastMap::default(),
            removed_sets: FastMap::default(),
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

    /// The keys of `keys`, sorted: a set as `step_set` takes it.
    fn set<const N: usize>(mut keys: [ComponentKey; N]) -> [ComponentKey; N] {
        keys.sort_unstable();
        keys
    }

    /// The archetype with or without several types is reached at once, none made between: the
    /// three marks added to the empty archetype make one archetype, found by its types; two of
    /// them removed then added again each keep an edge for their set, taken up by a second
    /// passage without a search nor a creation, and kept, at the new keys, by the graph a new
    /// freeze of the types makes (`rekeyed`) (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 53 point 5, `003-architecture-crates-identites-et-stockage.md` precision 54).
    #[test]
    fn the_edge_of_a_set_is_kept() -> Result<(), EcsError> {
        let types = crate::test_support::types_of(&[&MARKS])?;
        let rules = crate::test_support::test_rules();
        // Each mark keeps its own key; only the sets given to `step_set` are sorted.
        let marks = |types: &FrozenTypes| -> Result<[ComponentKey; 3], EcsError> {
            let key = |found: Option<ComponentKey>| found.ok_or(EcsError::UnknownType);
            Ok([
                key(types.key_of::<Mark0>())?,
                key(types.key_of::<Mark1>())?,
                key(types.key_of::<Mark2>())?,
            ])
        };
        let [m0, m1, m2] = marks(&types)?;
        let (all, two) = (set([m0, m1, m2]), set([m1, m2]));
        let mut graph = ArchetypeGraph::new(&types, &rules)?;
        let mut nothing_made = |_: &[ComponentKey]| Ok(());
        let (whole, created) = graph.step_set(
            EMPTY_ARCHETYPE,
            &all,
            true,
            &types,
            &rules,
            &mut nothing_made,
        )?;
        assert!(created);
        assert_eq!(graph.len(), 2, "the empty archetype and the whole one");
        let (alone, created) =
            graph.step_set(whole, &two, false, &types, &rules, &mut nothing_made)?;
        assert!(created);
        assert_eq!(graph.len(), 3);
        assert_eq!(&*graph.get(alone)?.keys, &[m0]);
        assert_eq!(
            graph.step_set(alone, &two, true, &types, &rules, &mut nothing_made)?,
            (whole, false)
        );
        // Taken again: the edges kept, nothing asked to be made.
        let mut asked = false;
        let mut asks = |_: &[ComponentKey]| {
            asked = true;
            Ok(())
        };
        for (from, keys, add, to) in [
            (EMPTY_ARCHETYPE, &all[..], true, whole),
            (whole, &two[..], false, alone),
            (alone, &two[..], true, whole),
        ] {
            assert_eq!(
                graph.step_set(from, keys, add, &types, &rules, &mut asks)?,
                (to, false)
            );
        }
        assert!(!asked);
        assert_eq!(graph.len(), 3);
        assert!(graph.get(EMPTY_ARCHETYPE)?.added_sets.is_empty());
        assert_eq!(graph.get(whole)?.removed_sets.len(), 1);
        assert_eq!(graph.get(alone)?.added_sets.len(), 1);
        // A new freeze, the marks at other keys: the edges follow them.
        let new = crate::test_support::types_of(&[&LEAD, &MARKS])?;
        let map = types.key_map_to(&new)?;
        let [n0, n1, n2] = marks(&new)?;
        assert_ne!([n0, n1, n2], [m0, m1, m2], "the keys moved");
        let moved_two = set([n1, n2]);
        let mut moved = graph.rekeyed(&types, &new, &map)?;
        for (from, kept) in [
            (whole, &moved.get(whole)?.removed_sets),
            (alone, &moved.get(alone)?.added_sets),
        ] {
            let found: Vec<&[ComponentKey]> = kept.keys().map(|set| &**set).collect();
            assert_eq!(found, [&moved_two[..]], "{from:?}");
        }
        assert_eq!(
            moved.step_set(whole, &moved_two, false, &new, &rules, &mut nothing_made)?,
            (alone, false)
        );
        assert_eq!(
            moved.step_set(alone, &moved_two, true, &new, &rules, &mut nothing_made)?,
            (whole, false)
        );
        assert_eq!(&*moved.get(alone)?.keys, &[n0]);
        assert_eq!(moved.len(), 3);
        Ok(())
    }

    /// A set that names a type twice is refused (`DuplicateComponent`), nothing made nor kept.
    #[test]
    fn a_set_with_a_type_twice_is_refused() -> Result<(), EcsError> {
        let types = crate::test_support::types_of(&[&MARKS])?;
        let rules = crate::test_support::test_rules();
        let mark = types.key_of::<Mark1>().ok_or(EcsError::UnknownType)?;
        let other = types.key_of::<Mark2>().ok_or(EcsError::UnknownType)?;
        let mut graph = ArchetypeGraph::new(&types, &rules)?;
        for add in [true, false] {
            let refused = graph.step_set(
                EMPTY_ARCHETYPE,
                &set([mark, mark, other]),
                add,
                &types,
                &rules,
                &mut |_| Ok(()),
            );
            assert_eq!(refused, Err(EcsError::DuplicateComponent));
        }
        assert_eq!(graph.len(), 1);
        assert!(graph.get(EMPTY_ARCHETYPE)?.added_sets.is_empty());
        assert!(graph.get(EMPTY_ARCHETYPE)?.removed_sets.is_empty());
        Ok(())
    }
}
