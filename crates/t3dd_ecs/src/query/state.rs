//! What a query keeps from one run to the next (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7): its types, resolved
//! once when it is built, the tests of its filter in their groups, and the archetypes that
//! match, brought up to date by the number of the archetype: at each plan, only the
//! archetypes made since the last are tested. No lookup by name.

use core::marker::PhantomData;
use core::ops::Range;

use t3dd_tasks::WorkPlan;

use crate::entity::world::{StorageShare, World, WorldCells, WorldId};
use crate::identity::Predicted;
use crate::query::access::{AccessMode, RowAccess};
use crate::query::fetch::DataKey;
use crate::query::filter::{Enabled, FilterTerms, RowFilter, TermKind};
use crate::query::window::RowSpan;
use crate::registry::archetype::Archetype;
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::stage::BlockRun;

/// Fixed (structure): the most types a query reads or writes: one bit each in the mask of the
/// types changed by a walk, a word of 64 bits (a format, as the tuples of eight of
/// `RowAccess`, §9). Its refusal carries it (`EcsError::QueryTooManyData`).
pub(crate) const DATA_TYPES_MAX: usize = t3dd_collections::WORD_BITS;

/// Fixed (structure): the most types the filter of an author tests that the query does not
/// read: the stores borrowed beside those of the data, held in a fixed array of borrows on the
/// stack, never allocated. Its refusal carries it (`EcsError::QueryTooManyFiltered`).
pub(crate) const FILTER_STORES_MAX: usize = 8;

/// Fixed (structure): the places of that array: those of the author, and one for the filter
/// the engine adds to a query of a system `predicted` that writes (`Enabled<Predicted>`,
/// docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 point 35 (d)), so that a query admitted on the authority
/// is admitted in a resimulation and on a client.
pub(crate) const OWN_STORES_MAX: usize = FILTER_STORES_MAX + 1;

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

/// An archetype that matches, whether its rows are grouped by a key, and the rows a chunk of it
/// holds at most, fixed at its creation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Matched {
    pub(crate) archetype: ArchetypeId,
    pub(crate) grouped: bool,
    pub(crate) rows_per_chunk: u32,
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
    /// The groups a first run reads (`since` 0): those that test more than changes, a group of
    /// tests of changes keeping every row then. Chosen once per walk (`groups_read`), so that an
    /// ordinary walk reads `groups` as it is, with no test per group.
    first_pass_groups: Vec<TestGroup>,
    /// Whether a group of `first_pass_groups` reads a store of the filter: a first run whose
    /// groups on those stores test changes only borrows none of their chunks.
    first_pass_reads_own: bool,
    /// The types of the tests that the query does not read.
    pub(crate) own: Vec<ComponentKey>,
    /// The world the archetypes below are of.
    world: Option<WorldId>,
    pub(crate) matched: Vec<Matched>,
    /// The archetypes tested so far.
    checked: usize,
    /// At the last plan, the rank past the last chunk of each archetype matched, in the order
    /// of the query: where the walk of a range of chunks finds its first archetype, by halves.
    /// Its room grows with `matched` only.
    ends: Vec<u32>,
    /// The last plan: the count of changes of the layouts then (`Stores::layout_changes`), and
    /// its chunks and rows. `ends` holds for a walk while the count is the same; the chunks
    /// and rows are given again, without a walk of the archetypes, while neither the world,
    /// the archetypes matched nor the layouts changed. `None` before a plan, or after one that
    /// failed.
    planned: Option<(u64, WorkPlan)>,
    /// The switch `Predicted` and where the query holds its store, for a query that keeps the
    /// rows of the entities predicted only (`predicted_only`, a query that writes): what a
    /// write by handle reads, without a second borrow.
    pub(crate) predicted_switch: Option<(ComponentKey, MetaSource)>,
    types: PhantomData<fn() -> (D, F)>,
}

impl<D: RowAccess, F: RowFilter> QueryState<D, F> {
    /// The query of the types `types`, resolved and checked once, out of a frame: refused
    /// (`QueryRefused`) when a type it reads is outside the archetypes or has no column, when
    /// it writes a type it also reads or writes elsewhere, when it holds more than
    /// `DATA_TYPES_MAX` reads or writes or filters more than `FILTER_STORES_MAX` types it does
    /// not read.
    pub fn new(types: &FrozenTypes) -> Result<Self, EcsError> {
        Self::made(types, false)
    }

    /// `new`, for a query of a system `predicted` built for a resimulation, or for the step of
    /// a world whose authority is elsewhere (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1, `006-systemes-ressources-et-couts.md` precision 24 point
    /// 34): a query that writes a component keeps the rows of the entities a client predicts
    /// (`Enabled<Predicted>` added to its filter, in a place of its own); one that only reads
    /// sees every entity, the others in the last state received.
    pub(crate) fn predicted_only(types: &FrozenTypes) -> Result<Self, EcsError> {
        Self::made(types, true)
    }

    /// The query of the types `types`; `predicted_only`, the rows of a query that writes those
    /// of the entities predicted.
    fn made(types: &FrozenTypes, predicted_only: bool) -> Result<Self, EcsError> {
        let mut data = Vec::with_capacity(D::TYPES);
        D::declare(types, &mut data)?;
        let mut filter = FilterTerms::default();
        F::declare(types, &mut filter)?;
        // The terms of the author come first: the filter of the engine follows them.
        let author_terms = filter.terms.len();
        let engine_filter = predicted_only && data.iter().any(|wanted| wanted.write);
        if engine_filter {
            Enabled::<Predicted>::declare(types, &mut filter)?;
        }
        let refused = |key: ComponentKey, reason| EcsError::QueryRefused {
            ty: types.name_of(key),
            reason,
        };
        if data.len() > DATA_TYPES_MAX {
            return Err(EcsError::QueryTooManyData {
                most: DATA_TYPES_MAX,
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
        let mut author_own = 0_usize;
        for (at, term) in filter.terms.iter().enumerate() {
            if at == author_terms {
                author_own = own.len();
            }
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
        if author_terms == filter.terms.len() {
            author_own = own.len();
        }
        // The filter of the engine has its own place: it never counts among the author's.
        if author_own > FILTER_STORES_MAX {
            return Err(EcsError::QueryTooManyFiltered {
                most: FILTER_STORES_MAX,
            });
        }
        // The one term `Enabled<Predicted>` adds, after the author's.
        let predicted_switch = if engine_filter {
            tests.get(author_terms).map(|test| (test.key, test.source))
        } else {
            None
        };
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
        let first_pass_groups: Vec<TestGroup> = groups
            .iter()
            .filter(|group| !group.changes_only)
            .cloned()
            .collect();
        let first_pass_reads_own = first_pass_groups.iter().any(|group| !group.data_only);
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
            first_pass_groups,
            first_pass_reads_own,
            own,
            world: None,
            matched: Vec::new(),
            checked: 0,
            ends: Vec::new(),
            planned: None,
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

    /// The groups of tests a walk whose last run is `since` reads, and whether one of them reads
    /// a store of the filter: one comparison per walk. A first run (`since` 0) reads its groups
    /// that test more than changes, a group of tests of changes keeping every row then; any
    /// other run reads every group.
    pub(crate) fn groups_read(&self, since: u64) -> (&[TestGroup], bool) {
        if since == 0 {
            (&self.first_pass_groups, self.first_pass_reads_own)
        } else {
            (&self.groups, !self.own.is_empty())
        }
    }

    /// Whether a row may pass the tests of changes of `groups` (those the walk reads,
    /// `groups_read`): each group of tests of changes has a test `moved` says changed, and,
    /// when the walk keeps changed rows only (`data_since`), a type read (by its rank) that
    /// `data_moved` says changed after it.
    pub(crate) fn changes_may_pass(
        &self,
        groups: &[TestGroup],
        data_since: Option<u64>,
        moved: impl Fn(&Test) -> bool,
        data_moved: impl Fn(usize, u64) -> bool,
    ) -> bool {
        groups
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

    /// Whether a filter of the query keeps rows by what changed since its last run.
    pub(crate) fn filters_changes(&self) -> bool {
        self.groups.iter().any(|group| {
            self.tests_of(group)
                .iter()
                .any(|test| test.kind == TermKind::Changed)
        })
    }

    /// The types that decide which archetypes the query walks, beside those it reads: the types
    /// it requires and those it excludes (`With<T>`, `Without<T>`). Read when a system is built,
    /// to check its classes (`006-systemes-ressources-et-couts.md` precision 24 point 35 (c)); never an access, never on a walk.
    pub(crate) fn shape(&self, out: &mut dyn FnMut(ComponentKey)) {
        for &key in self.required.iter().chain(&self.excluded) {
            out(key);
        }
    }

    /// Whether `archetype` is set aside by the filter the engine added alone
    /// (`predicted_only`): it lacks `Predicted`, and holds the rows of the query of the author,
    /// whose requirements and groups come before the engine's last one. A `With<Predicted>`
    /// the author wrote stays the author's: an entity it does not keep is not set aside by the
    /// engine (`006-systemes-ressources-et-couts.md` precision 24 point 39 (c)). Read on the way of a refusal only (`Query::get_mut`).
    pub(crate) fn set_aside_by_engine(&self, archetype: &Archetype) -> bool {
        let Some((switch, _)) = self.predicted_switch else {
            return false;
        };
        let author_required = self.required.len().saturating_sub(1);
        let author_groups = self.groups.len().saturating_sub(1);
        !archetype.has(switch)
            && self
                .required
                .iter()
                .take(author_required)
                .all(|&required| archetype.has(required))
            && !self
                .excluded
                .iter()
                .any(|&excluded| archetype.has(excluded))
            && self.groups.iter().take(author_groups).all(|group| {
                self.tests_of(group)
                    .iter()
                    .any(|test| archetype.has(test.key))
            })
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
    /// Whether the archetypes matched changed: another world, or an archetype added.
    fn update(&mut self, cells: &WorldCells) -> Result<bool, EcsError> {
        // Built for the types of another freeze, such as those of the world before they were
        // given new keys (`World::rekey`).
        if cells.types.stamp() != self.stamp {
            return Err(EcsError::TypesChanged);
        }
        let other_world = self.world != Some(cells.id);
        if other_world {
            self.world = Some(cells.id);
            self.matched.clear();
            self.checked = 0;
        }
        let before = self.matched.len();
        let archetypes = cells.archetypes.shared()?;
        for (id, archetype) in archetypes.iter_from(self.checked) {
            if self.matches(archetype) {
                self.matched.push(Matched {
                    archetype: id,
                    grouped: archetype.group_key().is_some(),
                    rows_per_chunk: archetype.rows_per_chunk(),
                });
            }
        }
        self.checked = archetypes.len();
        Ok(other_world || self.matched.len() != before)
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
        self.plan_filling(&share.cells, None, None)
    }

    /// The plan of the query on `world`, as `plan`: for an exclusive node, a tool or a test.
    pub fn plan_world(&mut self, world: &World) -> Result<WorkPlan, EcsError> {
        self.plan_filling(&world.cells, None, None)
    }

    /// The plan on the world of `cells`; `runs`, when given, holds after it the blocks of each
    /// archetype matched, in the order of the query, with the rows of a block of each
    /// (`NeedPlan::block_runs`): written only when the sums are made again (`ends` with them),
    /// left as it is when the sums of the last plan are given again, so that a query planned
    /// again over the same archetypes and layouts writes nothing. Its room grows only when the
    /// query matches more archetypes. `spans`, when given, holds after it each archetype matched
    /// with the ranks past its last block and past its last row in the order of the query
    /// (`RowSpan`), written and kept the same way: what the window of rows of a node is found in
    /// (`query::window::narrow_rows`).
    pub(crate) fn plan_filling(
        &mut self,
        cells: &WorldCells,
        mut runs: Option<&mut Vec<BlockRun>>,
        mut spans: Option<&mut Vec<RowSpan>>,
    ) -> Result<WorkPlan, EcsError> {
        // Taken first: a plan that fails leaves nothing kept.
        let kept = self.planned.take();
        let matched_changed = self.update(cells)?;
        let layouts = cells.stores.read_layouts()?;
        // Read while the layouts are borrowed: no change comes between it and the sums.
        let layout_changes = cells.stores.layout_changes();
        if let Some((changes, work)) = kept
            && !matched_changed
            && changes == layout_changes
        {
            // The same archetypes, in the same layouts: the sums of the last plan.
            self.planned = kept;
            return Ok(work);
        }
        let mut blocks = 0_u32;
        let mut rows = 0_u32;
        self.ends.clear();
        if let Some(runs) = runs.as_deref_mut() {
            runs.clear();
        }
        if let Some(spans) = spans.as_deref_mut() {
            spans.clear();
        }
        for matched in &self.matched {
            let start = blocks;
            blocks = blocks.saturating_add(layouts.used_chunks(matched.archetype)?);
            rows = rows.saturating_add(layouts.rows(matched.archetype)?);
            self.ends.push(blocks);
            if let Some(runs) = runs.as_deref_mut() {
                runs.push(BlockRun {
                    blocks: start..blocks,
                    rows_per_block: matched.rows_per_chunk,
                });
            }
            if let Some(spans) = spans.as_deref_mut() {
                spans.push(RowSpan {
                    archetype: matched.archetype,
                    blocks_end: blocks,
                    rows_end: rows,
                });
            }
        }
        let work = WorkPlan {
            blocks,
            rows: Some(rows),
        };
        self.planned = Some((layout_changes, work));
        Ok(work)
    }

    /// Where the walk of the chunks from the rank `first` in the order of the query starts:
    /// the place, among the archetypes matched, of the first that holds a chunk at or after
    /// `first`, and the rank of its first chunk. Found by halves in the ranks of the last plan
    /// when the layouts had `layout_changes` changes then too; from the first archetype
    /// otherwise, the walk counting their chunks again.
    pub(crate) fn walk_start(&self, first: u32, layout_changes: u64) -> (usize, u32) {
        if self.planned.map(|(changes, _)| changes) != Some(layout_changes) {
            return (0, 0);
        }
        let at = self.ends.partition_point(|&end| end <= first);
        let start = at
            .checked_sub(1)
            .and_then(|before| self.ends.get(before))
            .copied()
            .unwrap_or(0);
        (at, start)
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
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::query::{RowsChanged, With};
    use crate::registry::archetype::EMPTY_ARCHETYPE;
    use crate::registry::decl::ComponentSet;
    use crate::test_support::types_of;

    /// Marks of the tests, nine of them, each its own type.
    macro_rules! gauges {
        ($($name:ident $stable:literal),+) => {
            $(
                #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
                #[reflect(name = $stable)]
                struct $name(u8);
            )+
            static GAUGES: ComponentSet = crate::component_set!(bounds: $($name),+);
        };
    }

    gauges!(
        Gauge0 "bounds.gauge0", Gauge1 "bounds.gauge1", Gauge2 "bounds.gauge2",
        Gauge3 "bounds.gauge3", Gauge4 "bounds.gauge4", Gauge5 "bounds.gauge5",
        Gauge6 "bounds.gauge6", Gauge7 "bounds.gauge7", Gauge8 "bounds.gauge8"
    );

    /// Eight reads of one type: a type read twice is no fault.
    type Eight = (
        &'static Gauge0,
        &'static Gauge0,
        &'static Gauge0,
        &'static Gauge0,
        &'static Gauge0,
        &'static Gauge0,
        &'static Gauge0,
        &'static Gauge0,
    );

    /// Eight filters of eight types the query does not read.
    type EightFilters = (
        RowsChanged<Gauge1>,
        RowsChanged<Gauge2>,
        RowsChanged<Gauge3>,
        RowsChanged<Gauge4>,
        RowsChanged<Gauge5>,
        RowsChanged<Gauge6>,
        RowsChanged<Gauge7>,
        RowsChanged<Gauge8>,
    );

    fn types() -> Result<FrozenTypes, EcsError> {
        types_of(&[&GAUGES])
    }

    #[test]
    fn a_query_too_wide_is_refused_with_its_bound() -> Result<(), EcsError> {
        let types = types()?;
        // One read past the bound: refused, the bound carried, and written by the message.
        let data = QueryState::<(
            (Eight, Eight, Eight, Eight, Eight, Eight, Eight, Eight),
            &Gauge0,
        )>::new(&types)
        .err();
        assert_eq!(
            data,
            Some(EcsError::QueryTooManyData {
                most: DATA_TYPES_MAX
            })
        );
        let message = data.map(|error| error.to_string()).unwrap_or_default();
        assert!(
            message.contains(&format!(" {DATA_TYPES_MAX} ")),
            "{message}"
        );
        // Eight types filtered and not read are admitted; one more is refused.
        QueryState::<&Gauge0, EightFilters>::new(&types)?;
        let filtered =
            QueryState::<&Gauge0, (EightFilters, RowsChanged<Gauge0>, With<Gauge8>)>::new(&types);
        assert!(
            filtered.is_ok(),
            "a type read, or a filter by presence, is no store of the filter"
        );
        let nine = QueryState::<&Gauge0, (EightFilters, Enabled<Predicted>)>::new(&types).err();
        assert_eq!(
            nine,
            Some(EcsError::QueryTooManyFiltered {
                most: FILTER_STORES_MAX
            })
        );
        let message = nine.map(|error| error.to_string()).unwrap_or_default();
        assert!(
            message.contains(&format!(" {FILTER_STORES_MAX} ")),
            "{message}"
        );
        Ok(())
    }

    #[test]
    fn the_filter_of_the_engine_takes_no_place_of_the_author() -> Result<(), EcsError> {
        let types = types()?;
        // Eight filters of the author, and the filter of the predicted entities beside them: a
        // query admitted on the authority is admitted in a resimulation and on a client.
        let kept = QueryState::<&mut Gauge0, EightFilters>::predicted_only(&types)?;
        assert!(kept.predicted_switch.is_some());
        assert_eq!(kept.own.len(), OWN_STORES_MAX);
        // A query that only reads is given no filter: it sees every entity.
        let read = QueryState::<&Gauge0, EightFilters>::predicted_only(&types)?;
        assert!(read.predicted_switch.is_none());
        let predicted = types.key_of::<Predicted>().ok_or(EcsError::UnknownType)?;
        assert!(!read.required.contains(&predicted) && !read.own.contains(&predicted));
        Ok(())
    }

    /// Writes `kept` as the sums of the last plan of `state`, its count of changes left as is.
    fn keep<D: RowAccess, F: RowFilter>(state: &mut QueryState<D, F>, kept: WorkPlan) {
        assert!(state.planned.is_some(), "a plan to keep");
        state.planned = state.planned.map(|(changes, _)| (changes, kept));
    }

    #[test]
    fn a_plan_gives_the_sums_of_the_last_while_nothing_changed() -> Result<(), EcsError> {
        let types = types()?;
        let world = World::new(&types, &crate::test_support::test_rules())?;
        let mut state = QueryState::<&Gauge0>::new(&types)?;
        let first = state.plan_world(&world)?;
        // Sums no walk of this world gives, kept as those of the last plan.
        let kept = WorkPlan {
            blocks: 77,
            rows: Some(5),
        };
        // Nothing changed: the sums kept, without a walk.
        keep(&mut state, kept);
        assert_eq!(state.plan_world(&world)?, kept);
        // A plan that failed (built for other types): the next one sums again.
        let world_of_other_types = World::new(&self::types()?, &crate::test_support::test_rules())?;
        assert_eq!(
            state.plan_world(&world_of_other_types).err(),
            Some(EcsError::TypesChanged)
        );
        assert_eq!(state.plan_world(&world)?, first);
        // Another world, whose layouts changed as many times: its own sums.
        let other = World::new(&types, &crate::test_support::test_rules())?;
        assert_eq!(
            other.cells.stores.layout_changes(),
            world.cells.stores.layout_changes()
        );
        keep(&mut state, kept);
        assert_eq!(state.plan_world(&other)?, first);
        // An archetype matched made without a change of the layouts (none holds it yet): the
        // plan sums again, and finds no layout for it.
        keep(&mut state, kept);
        let gauge = types.key_of::<Gauge0>().ok_or(EcsError::UnknownType)?;
        other.cells.archetypes_mut()?.step(
            EMPTY_ARCHETYPE,
            gauge,
            true,
            &types,
            &crate::test_support::test_rules(),
            &mut |_| Ok(()),
        )?;
        assert_eq!(
            state.plan_world(&other).err(),
            Some(EcsError::UnknownArchetype)
        );
        Ok(())
    }

    #[test]
    fn a_plan_is_kept_past_a_point_of_application_that_moves_no_row() -> Result<(), EcsError> {
        let types = types()?;
        let mut world = World::new(&types, &crate::test_support::test_rules())?;
        let gauge = <Gauge0 as crate::Component>::DECL;
        world.create_now(&mut crate::ReflectedValues(&[(gauge, &Gauge0(1))]))?;
        let mut state = QueryState::<&Gauge0>::new(&types)?;
        state.plan_world(&world)?;
        // Sums no walk of this world gives, kept as those of the last plan.
        let kept = WorkPlan {
            blocks: 77,
            rows: Some(5),
        };
        keep(&mut state, kept);
        // A point of application with nothing waiting: the layouts not written, the sums kept.
        world.write_queued_now()?;
        assert_eq!(state.plan_world(&world)?, kept);
        // A writer that wrote nothing in its round: the same.
        let writer = world.add_writer(crate::deferred::SystemId(t3dd_tasks::NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |_| {})?;
        world.write_queued_now()?;
        assert_eq!(state.plan_world(&world)?, kept);
        // A point that makes a row: the sums of the world, counted again.
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.create(&mut crate::ReflectedValues(&[(gauge, &Gauge0(2))]));
        })?;
        assert_eq!(world.write_queued_now()?.created, 1);
        assert_eq!(
            state.plan_world(&world)?,
            WorkPlan {
                blocks: 1,
                rows: Some(2),
            }
        );
        Ok(())
    }

    /// The rows per block of each archetype are written when the plan sums its archetypes
    /// again, and only then: a plan that gives the sums of the last one leaves them as they are.
    #[test]
    fn the_rows_per_block_are_written_only_when_the_sums_are_made_again() -> Result<(), EcsError> {
        let types = types()?;
        let mut world = World::new(&types, &crate::test_support::test_rules())?;
        let (first, second) = (
            <Gauge0 as crate::Component>::DECL,
            <Gauge1 as crate::Component>::DECL,
        );
        world.create_now(&mut crate::ReflectedValues(&[(first, &Gauge0(1))]))?;
        let mut state = QueryState::<&Gauge0>::new(&types)?;
        let mut runs = Vec::new();
        let plan = state.plan_filling(&world.cells, Some(&mut runs), None)?;
        assert_eq!(runs.len(), 1);
        assert_eq!(
            runs.first().map(|run| run.blocks.clone()),
            Some(0..plan.blocks)
        );
        // Runs no plan of this world gives, kept as those of the last plan.
        let planted = vec![BlockRun {
            blocks: 7..9,
            rows_per_block: 3,
        }];
        runs.clone_from(&planted);
        state.plan_filling(&world.cells, Some(&mut runs), None)?;
        assert_eq!(runs, planted);
        // A row in a second archetype: the sums made again, the runs with them.
        world.create_now(&mut crate::ReflectedValues(&[
            (first, &Gauge0(2)),
            (second, &Gauge1(0)),
        ]))?;
        let plan = state.plan_filling(&world.cells, Some(&mut runs), None)?;
        assert_eq!(runs.len(), 2);
        assert_eq!(runs.last().map(|run| run.blocks.end), Some(plan.blocks));
        assert!(runs.iter().all(|run| run.rows_per_block.is_power_of_two()));
        Ok(())
    }

    #[test]
    fn a_walk_starts_at_the_archetype_of_its_first_chunk() -> Result<(), EcsError> {
        let mut state = QueryState::<&Gauge0>::new(&types()?)?;
        // Archetypes of 0, 3, 0, 2, 0, 0, 4 and 0 chunks: empty ones first, between, last.
        state.ends = vec![0, 3, 3, 5, 5, 5, 9, 9];
        state.planned = Some((7, WorkPlan::default()));
        // Each rank (in an archetype, at a border, after empty ones, past the end): the place
        // of the first archetype that holds a chunk at or after it, and its first chunk.
        let expected = [
            (0, (1, 0)),
            (1, (1, 0)),
            (2, (1, 0)),
            (3, (3, 3)),
            (4, (3, 3)),
            (5, (6, 5)),
            (8, (6, 5)),
            (9, (8, 9)),
            (100, (8, 9)),
        ];
        for (first, start) in expected {
            assert_eq!(state.walk_start(first, 7), start, "from {first}");
        }
        // The layouts changed since the plan, or no plan: from the first archetype.
        assert_eq!(state.walk_start(4, 8), (0, 0));
        state.planned = None;
        assert_eq!(state.walk_start(4, 7), (0, 0));
        Ok(())
    }
}
