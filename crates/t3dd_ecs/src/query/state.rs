//! What a query keeps from one run to the next (docs/design/ecs.md §3.7): its types, resolved
//! once when it is built, the tests of its filter in their groups, and the archetypes that
//! match, brought up to date by the number of the archetype: at each plan, only the
//! archetypes made since the last are tested. No lookup by name.

use core::marker::PhantomData;
use core::ops::Range;

use t3dd_tasks::WorkPlan;

use crate::entity::world::{StorageShare, World, WorldCells, WorldId};
use crate::query::access::{AccessMode, RowAccess};
use crate::query::fetch::DataKey;
use crate::query::filter::{FilterTerms, RowFilter, TermKind};
use crate::registry::archetype::Archetype;
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};

/// Fixed (structure): the most types a query reads or writes: one bit each in the mask of the
/// types changed by a walk, a word of 64 bits (a format, as the tuples of eight of
/// `RowAccess`, §9). The message of its refusal says the same number, which a test compares.
pub(crate) const DATA_TYPES_MAX: usize = u64::BITS as usize;

/// Fixed (structure): the most types a filter tests that the query does not read: the stores
/// borrowed beside those of the data, held in a fixed array, one per filter of a tuple of
/// eight (`RowFilter`, §9). The message of its refusal says the same number, which a test
/// compares.
pub(crate) const FILTER_STORES_MAX: usize = 8;

/// The refusal of a query of more than `DATA_TYPES_MAX` reads or writes.
const TOO_MANY_DATA: &str = "a query holds 64 reads or writes at most, a type counted at each place: split it into two queries";

/// The refusal of a filter of more than `FILTER_STORES_MAX` types the query does not read.
const TOO_MANY_FILTERED: &str = "a filter tests 8 types at most that the query does not read: read some of them, or split the filter over two queries";

/// Where a test of a filter reads the marks and switches of a chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MetaSource {
    /// In the chunk of the data of this rank, borrowed already.
    Data(usize),
    /// In a store of its own, of this rank among the stores of the filter.
    Own(usize),
}

/// One test of the rows, resolved: its type, what it asks, and where it reads the chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Test {
    pub(crate) key: ComponentKey,
    pub(crate) kind: TermKind,
    pub(crate) source: MetaSource,
}

/// A group of tests, one after the other in the list of tests: a row is kept by the group
/// when one of them keeps it, by the filter when every group does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct TestGroup {
    /// Its tests, in the list of tests.
    pub(crate) tests: Range<usize>,
    /// Whether every test reads a chunk of the data, borrowed already: the group is tested
    /// before the stores of the filter are borrowed.
    pub(crate) data_only: bool,
    /// Whether every test asks for a change: the group keeps nothing of a type, a column or a
    /// chunk that did not change.
    pub(crate) changes_only: bool,
}

/// An archetype that matches, whether its rows are grouped by a key, and whether the query
/// keeps only the rows of the entities predicted there (a write by handle reads the switch).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Matched {
    pub(crate) archetype: ArchetypeId,
    pub(crate) grouped: bool,
    pub(crate) predicted_rows: bool,
}

/// A query between its runs: its types, and the archetypes that match in its world.
pub struct QueryState<D: RowAccess, F: RowFilter = ()> {
    /// The freeze the keys come from.
    stamp: u64,
    pub(crate) data: Vec<DataKey>,
    /// Whether the query reads a keyed type: it is not walked by runs.
    pub(crate) keyed_data: bool,
    /// Whether the query reads a keyed type as `&T`: it is not walked at all, only read by
    /// handle.
    pub(crate) keyed_required: bool,
    /// The stable name of the first keyed type it reads, for the refusal of a walk.
    keyed_name: &'static str,
    required: Vec<ComponentKey>,
    excluded: Vec<ComponentKey>,
    /// The tests of the filter, group after group.
    pub(crate) tests: Vec<Test>,
    pub(crate) groups: Vec<TestGroup>,
    /// The types of the tests that the query does not read.
    pub(crate) own: Vec<ComponentKey>,
    /// The world the archetypes below are of.
    world: Option<WorldId>,
    pub(crate) matched: Vec<Matched>,
    /// The archetypes tested so far.
    checked: usize,
    /// The switch `Predicted` and its stable name, for a query that keeps the rows of the
    /// entities predicted only (`predicted_only`): what a write by handle reads.
    pub(crate) predicted_switch: Option<(ComponentKey, &'static str)>,
    types: PhantomData<fn() -> (D, F)>,
}

impl<D: RowAccess, F: RowFilter> QueryState<D, F> {
    /// The query of the types `types`, resolved and checked once, out of a frame: refused
    /// (`QueryRefused`) when a type it reads is outside the archetypes or has no column, when
    /// it writes a type it also reads or writes elsewhere, when it holds more than 64 reads or
    /// writes or filters more than eight types it does not read.
    pub fn new(types: &FrozenTypes) -> Result<Self, EcsError> {
        Self::made(types, false)
    }

    /// `new`, its rows kept to those of the entities a client predicts (`Enabled<Predicted>`
    /// added to its filter): a query of a system `predicted` built for a resimulation, or for
    /// the step of a world whose authority is elsewhere (docs/design/ecs.md §3.17.1).
    pub(crate) fn predicted_only(types: &FrozenTypes) -> Result<Self, EcsError> {
        Self::made(types, true)
    }

    /// The query of the types `types`; `predicted_only`, its rows those of the entities
    /// predicted.
    fn made(types: &FrozenTypes, predicted_only: bool) -> Result<Self, EcsError> {
        let mut data = Vec::with_capacity(D::TYPES);
        D::declare(types, &mut data)?;
        let mut filter = FilterTerms::default();
        F::declare(types, &mut filter)?;
        let predicted_switch = if predicted_only {
            crate::query::filter::predicted_rows(types, &mut filter)?;
            let key = types
                .key_of::<crate::identity::Predicted>()
                .ok_or(EcsError::UnknownType)?;
            Some((key, types.name_of(key)))
        } else {
            None
        };
        let refused = |key: ComponentKey, reason| EcsError::QueryRefused {
            ty: types.name_of(key),
            reason,
        };
        if data.len() > DATA_TYPES_MAX {
            return Err(EcsError::QueryRefused {
                ty: "",
                reason: TOO_MANY_DATA,
            });
        }
        for (at, wanted) in data.iter().enumerate() {
            let decl = types.decl(wanted.key)?;
            if decl.relation.is_some() {
                return Err(refused(
                    wanted.key,
                    "a link between entities is not read by a query: it lives in the store of its relation; filter by `With`, or read the relation",
                ));
            }
            if wanted.keyed && wanted.write {
                return Err(refused(
                    wanted.key,
                    "a keyed type is read by a query, never written: its store is one cell the tasks of a node would share; write it by deferred changes, or in an exclusive node",
                ));
            }
            if !wanted.keyed && !decl.has_column() {
                return Err(refused(
                    wanted.key,
                    "a query reads the types of a column of the archetypes; filter a marker by `With`",
                ));
            }
            let twice = data
                .iter()
                .skip(at + 1)
                .any(|other| other.key == wanted.key && (other.write || wanted.write));
            if twice {
                return Err(refused(
                    wanted.key,
                    "a type written is touched once by a query",
                ));
            }
        }
        // A keyed type is outside the archetypes: it never decides which match.
        let mut required: Vec<ComponentKey> = data
            .iter()
            .filter(|wanted| !wanted.optional && !wanted.keyed)
            .map(|wanted| wanted.key)
            .collect();
        required.extend_from_slice(&filter.required);
        for &key in required.iter().chain(&filter.excluded) {
            if !types.decl(key)?.in_archetype() {
                return Err(refused(
                    key,
                    "a filter by presence tests the types of the archetypes",
                ));
            }
        }
        // Each filter opens its group, then adds its tests: the tests of a group follow.
        debug_assert!(filter.terms.is_sorted_by_key(|term| term.group));
        let mut tests = Vec::with_capacity(filter.terms.len());
        let mut own: Vec<ComponentKey> = Vec::new();
        for term in &filter.terms {
            if !types.decl(term.key)?.has_column() {
                return Err(refused(
                    term.key,
                    "a test of the rows reads a column of the archetypes",
                ));
            }
            let source = match data.iter().position(|wanted| wanted.key == term.key) {
                Some(at) => MetaSource::Data(at),
                None => match own.iter().position(|key| *key == term.key) {
                    Some(at) => MetaSource::Own(at),
                    None => {
                        own.push(term.key);
                        MetaSource::Own(own.len() - 1)
                    }
                },
            };
            tests.push(Test {
                key: term.key,
                kind: term.kind,
                source,
            });
        }
        if own.len() > FILTER_STORES_MAX {
            return Err(EcsError::QueryRefused {
                ty: "",
                reason: TOO_MANY_FILTERED,
            });
        }
        let mut groups = Vec::new();
        let mut start = 0_usize;
        for group in filter
            .terms
            .chunk_by(|before, after| before.group == after.group)
        {
            let end = start + group.len();
            let members = tests.get(start..end).unwrap_or_default();
            groups.push(TestGroup {
                tests: start..end,
                data_only: members
                    .iter()
                    .all(|test| matches!(test.source, MetaSource::Data(_))),
                changes_only: members.iter().all(|test| test.kind == TermKind::Changed),
            });
            start = end;
        }
        let keyed_name = data
            .iter()
            .find(|wanted| wanted.keyed)
            .map_or("", |wanted| types.name_of(wanted.key));
        let keyed_data = data.iter().any(|wanted| wanted.keyed);
        let keyed_required = data.iter().any(|wanted| wanted.keyed && !wanted.optional);
        Ok(Self {
            stamp: types.stamp(),
            keyed_data,
            keyed_required,
            keyed_name,
            data,
            required,
            excluded: filter.excluded,
            tests,
            groups,
            own,
            world: None,
            matched: Vec::new(),
            checked: 0,
            predicted_switch,
            types: PhantomData,
        })
    }

    /// The refusal of a walk of a query that reads a keyed type, naming the first.
    pub(crate) fn keyed_walk_refused(&self, reason: &'static str) -> EcsError {
        EcsError::QueryRefused {
            ty: self.keyed_name,
            reason,
        }
    }

    /// The tests of the group `group`.
    pub(crate) fn tests_of(&self, group: &TestGroup) -> &[Test] {
        self.tests.get(group.tests.clone()).unwrap_or_default()
    }

    /// Whether a row may pass the tests of changes: each group of tests of changes has a test
    /// `moved` says changed, and, when the walk keeps changed rows only (`data_since`), a type
    /// read (by its rank) that `data_moved` says changed after it.
    pub(crate) fn changes_may_pass(
        &self,
        data_since: Option<u64>,
        moved: impl Fn(&Test) -> bool,
        data_moved: impl Fn(usize, u64) -> bool,
    ) -> bool {
        self.groups
            .iter()
            .filter(|group| group.changes_only)
            .all(|group| self.tests_of(group).iter().any(&moved))
            && data_since.is_none_or(|since| (0..self.data.len()).any(|at| data_moved(at, since)))
    }

    /// The stores the query borrows, with how, each type once: what the system that holds it
    /// declares. A filter by presence (`With<T>`, `Without<T>`) borrows nothing and declares
    /// nothing; a type a filter tests without the query reading it is read.
    pub fn accesses(&self, out: &mut dyn FnMut(ComponentKey, AccessMode)) {
        for (at, wanted) in self.data.iter().enumerate() {
            let before = self.data.get(..at).unwrap_or_default();
            if before.iter().any(|other| other.key == wanted.key) {
                continue;
            }
            let mode = if wanted.write {
                AccessMode::Write
            } else {
                AccessMode::Read
            };
            out(wanted.key, mode);
        }
        for &key in &self.own {
            out(key, AccessMode::Read);
        }
    }

    /// Whether `archetype` holds the rows of the query: every type required, none excluded,
    /// and a type of each group of tests.
    fn matches(&self, archetype: &Archetype) -> bool {
        self.required.iter().all(|key| archetype.has(*key))
            && !self.excluded.iter().any(|key| archetype.has(*key))
            && self.groups.iter().all(|group| {
                self.tests_of(group)
                    .iter()
                    .any(|test| archetype.has(test.key))
            })
    }

    /// Brings the archetypes that match up to date with the world of `cells`: only those made
    /// since the last time are tested. Allocates only when an archetype made since matches.
    pub(crate) fn update(&mut self, cells: &WorldCells) -> Result<(), EcsError> {
        if cells.types.stamp() != self.stamp {
            return Err(EcsError::QueryRefused {
                ty: "",
                reason: "the query was built for the types of another freeze: build it again from the types of this world",
            });
        }
        if self.world != Some(cells.id) {
            self.world = Some(cells.id);
            self.matched.clear();
            self.checked = 0;
        }
        let archetypes = cells.archetypes.shared()?;
        for (id, archetype) in archetypes.iter().skip(self.checked) {
            if self.matches(archetype) {
                self.matched.push(Matched {
                    archetype: id,
                    grouped: archetype.group_key().is_some(),
                    predicted_rows: self.predicted_switch.is_some(),
                });
            }
        }
        self.checked = archetypes.len();
        Ok(())
    }

    /// Checks that the archetypes are those of the world of `cells`.
    pub(crate) fn check_world(&self, cells: &WorldCells) -> Result<(), EcsError> {
        if self.world == Some(cells.id) && cells.types.stamp() == self.stamp {
            Ok(())
        } else {
            Err(EcsError::QueryRefused {
                ty: "",
                reason: "the query was not planned on this world: plan it on this world (`plan` or `plan_world`) before its runs",
            })
        }
    }

    /// The plan of a run of the node that holds the query, on its share: the archetypes made
    /// since the last plan tested, then the chunks to walk, in the order of the query
    /// (archetypes in their order of creation, then their chunks), and the rows they hold. The
    /// scheduler cuts this range of chunks, and gives each task its own (`QueryRun::blocks`).
    pub fn plan(&mut self, share: &StorageShare) -> Result<WorkPlan, EcsError> {
        self.plan_cells(&share.cells)
    }

    /// The plan of the query on `world`, as `plan`: for an exclusive node, a tool or a test.
    pub fn plan_world(&mut self, world: &World) -> Result<WorkPlan, EcsError> {
        self.plan_cells(&world.cells)
    }

    /// The plan on the world of `cells`.
    fn plan_cells(&mut self, cells: &WorldCells) -> Result<WorkPlan, EcsError> {
        self.update(cells)?;
        let layouts = cells.stores.read_layouts()?;
        let mut blocks = 0_u32;
        let mut rows = 0_u32;
        for matched in &self.matched {
            blocks = blocks.saturating_add(layouts.used_chunks(matched.archetype)?);
            rows = rows.saturating_add(layouts.rows(matched.archetype)?);
        }
        Ok(WorkPlan {
            blocks,
            rows: Some(rows),
        })
    }

    /// The archetypes that match, in their order of creation.
    pub fn matched_archetypes(&self) -> impl Iterator<Item = ArchetypeId> + '_ {
        self.matched.iter().map(|matched| matched.archetype)
    }
}

impl<D: RowAccess, F: RowFilter> core::fmt::Debug for QueryState<D, F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("QueryState")
            .field("types", &self.data.len())
            .field("tests", &self.tests.len())
            .field("matched", &self.matched.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusals_say_the_bounds() {
        // The numbers the messages write are those of the constants.
        assert!(TOO_MANY_DATA.contains(&format!(" {DATA_TYPES_MAX} ")));
        assert!(TOO_MANY_FILTERED.contains(&format!(" {FILTER_STORES_MAX} ")));
    }
}
