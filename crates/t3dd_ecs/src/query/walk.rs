//! The walks of a query (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7): by runs of rows (`for_each_chunk`,
//! `for_each_run`), row by row (`for_each`), only the rows changed since a version
//! (`for_each_changed`), one group (`group`), one row by its handle (`get`).
//!
//! The order is the order of the query — archetypes in their order of creation, then their
//! chunks in the order of their rows, groups by key — which depends only on the changes
//! applied. A task walks the range of chunks the scheduler gave it, in that order. A type, a
//! column or a chunk that a filter of changes says unchanged is skipped without reading its
//! rows; a chunk where no switch is on is skipped in one comparison; the tests that read the
//! chunks of the data come first, the stores of the filter are borrowed only for a chunk they
//! keep. The rows a filter keeps are found 64 at a time, by words of bits, and given by runs
//! of consecutive rows: a chunk kept whole is one run.
//!
//! In a node cut into blocks that changes the structure, the query that gives the blocks says
//! the row of its block the task is at, which keys each deferred record (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
//! amendment 35 point 1, amendment 39 point 11): `for_each` before each row, `ChunkView::rows`
//! for each row of a run; at the entry of a run, at the start of the body and at the end of each
//! walk, no row is said. A read by handle (`get`, `get_mut`) says none: whether an entity is in
//! the block of the task depends on the cutting, and a row said by it would not be the same on
//! every machine.

use core::cell::{Cell, OnceCell};
use core::ops::Range;

use atomic_refcell::AtomicRef;
use t3dd_collections::{InlineVec, WordOnes};

use crate::change::WorldVersion;
use crate::change::marks::{WORD_ROWS, bit_rank, word_rows};
use crate::entity::EntityHandle;
use crate::entity::table::EntityTable;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::query::access::{RowAccess, absent_as_none};
use crate::query::fetch::{ChunkAt, MetaView, TypedStore};
use crate::query::filter::{RowFilter, TermKind};
use crate::query::state::{
    DATA_TYPES_MAX, MetaSource, OWN_STORES_MAX, QueryState, Test, TestGroup,
};
use crate::query::window::RowCut;
use crate::registry::ArchetypeId;
use crate::registry::error::EcsError;
use crate::storage::{BlockIndex, LayoutsGuard, MetaColumn, MetaShared};

/// Fixed (format): the row of a block no view says, which no row of a block reaches (a chunk
/// counts its rows on 32 bits, short of it): the state of the cursor of the rows of a task
/// at the entry of a run, at the start of the body and at the end of each walk.
pub(crate) const ROW_UNSAID: u32 = u32::MAX;

/// What a run of a query is given: the version its writes are marked at (its node's), the
/// version its filters of changes compare with (its last run), and the range of chunks of its
/// task, in the order of the query.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QueryRun {
    /// The version of the node that runs the query: in the step open, or the version of the
    /// boundary out of a step.
    pub version: WorldVersion,
    /// The version of the last run, at or before `version`: a row changed after it passes
    /// `RowsChanged`. At 0 (a first run, which never read), the filters of changes keep every
    /// row: everything is new to it, the rows born at version 0 too.
    pub since: WorldVersion,
    /// The chunks of the task, by their rank in the order of the query.
    pub blocks: Range<u32>,
}

/// A query in a run: its stores and the layouts borrowed in shared mode for its life, the
/// table of the entities from its first `get`, its chunks one at a time, without waiting; a
/// borrow refused is a defect of declaration, `Busy`, never a wait. When a walk ends, the
/// version of each type it changed is raised once: a second walk, or another query of the
/// same node, sees the change.
pub struct Query<'w, D: RowAccess, F: RowFilter = ()> {
    state: &'w QueryState<D, F>,
    cells: &'w WorldCells,
    /// The table of the entities, borrowed at the first `get` and kept: a query that never
    /// reads by handle never touches its counter.
    entities: OnceCell<AtomicRef<'w, EntityTable>>,
    layouts: LayoutsGuard<'w>,
    /// The stores of the data, one per type in order: erased guards, so that the query is
    /// covariant in what it reads.
    stores: InlineVec<TypedStore<'w>, DATA_TYPES_MAX>,
    own: [Option<TypedStore<'w>>; OWN_STORES_MAX],
    version: u64,
    /// The version of the last run; 0 for a first run, whose filters of changes keep every row.
    since: u64,
    blocks: Range<u32>,
    /// The types written whose rows changed, one bit each by rank.
    changed: u64,
    /// The cursor of the row of the block the task is at, which its deferred writer reads: given
    /// only to the query that gives the blocks of a node cut into blocks that changes the
    /// structure (`say_rows_in`).
    rows: Option<&'w Cell<u32>>,
    /// The window of rows of the node, given only to the query that gives its blocks
    /// (`cut_rows`): its blocks are then those of the window, the rows of the first and of the
    /// last cut.
    cut: Option<RowCut>,
}

/// A run of rows of one chunk: what each type of the query gives for it, and their entities.
///
/// In a node cut into blocks that changes the structure, a run says no row by itself: a record
/// made in it is refused until its row is said, by `rows` (each row it gives, from the front or
/// from the back) or by `RunRows::say`. The rank comes from the view, never from the author:
///
/// ```
/// # use t3dd_ecs::{DeferredWriter, EcsError, Query, ReplicationGroup};
/// fn mark(
///     mut groups: Query<'_, &ReplicationGroup>,
///     deferred: &mut DeferredWriter<'_>,
/// ) -> Result<(), EcsError> {
///     groups.for_each_chunk(|view| {
///         // Walked backwards: the engine sorts the records back to the order of the rows.
///         for (_, entity) in view.rows().rev() {
///             deferred.destroy(entity);
///         }
///     })
/// }
/// ```
pub struct ChunkView<'r, D: RowAccess> {
    run: D::Run<'r>,
    entities: &'r [EntityHandle],
    /// The row of the first entity of the run in its block.
    first: u32,
    /// The cursor of the row of the task, in a node cut into blocks that changes the structure.
    rows: Option<&'r Cell<u32>>,
    /// The rank of its block among the blocks of the plan of the query.
    block: u32,
}

/// The rows of a run, each with its entity, in order or from the back: each one given says its
/// row, which the deferred records that follow are keyed by. It holds the entities of the run
/// and the cursor of the task alone, not the view: it lives beside `ChunkView::split`.
pub struct RunRows<'r> {
    entities: &'r [EntityHandle],
    first: u32,
    rows: Option<&'r Cell<u32>>,
    /// The rank in the run of the next row from the front.
    front: usize,
    /// The rank in the run past the next row from the back.
    back: usize,
}

impl RunRows<'_> {
    /// Says the row `at` of the run, counted by the view: the records that follow are keyed by
    /// it. `NoSuchRow` past the run, the row said left as it was.
    ///
    /// # Errors
    ///
    /// `NoSuchRow` for `at` at or past the length of the run.
    pub fn say(&self, at: usize) -> Result<(), EcsError> {
        if at >= self.entities.len() {
            return Err(EcsError::NoSuchRow);
        }
        self.said(at);
        Ok(())
    }

    /// Says the row `at` of the run, within it.
    #[inline]
    fn said(&self, at: usize) {
        if let Some(rows) = self.rows {
            rows.set(self.first.saturating_add(t3dd_base::saturated_u32(at)));
        }
    }

    /// The row `at` of the run with its entity, said.
    #[inline]
    fn give(&self, at: usize) -> Option<(usize, EntityHandle)> {
        let entity = *self.entities.get(at)?;
        self.said(at);
        Some((at, entity))
    }
}

impl Iterator for RunRows<'_> {
    type Item = (usize, EntityHandle);

    fn next(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        let at = self.front;
        self.front += 1;
        self.give(at)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.back.saturating_sub(self.front);
        (left, Some(left))
    }
}

impl DoubleEndedIterator for RunRows<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        self.back -= 1;
        self.give(self.back)
    }
}

impl ExactSizeIterator for RunRows<'_> {}

impl<'r, D: RowAccess> ChunkView<'r, D> {
    /// The rows of the run, each with its entity, in order (`rev()` for the other way): each
    /// one given says its row, in a node cut into blocks that changes the structure. A row is
    /// said when it is drawn, not before: the records of a row are made after it is drawn and
    /// before the next one is. An iterator that draws ahead (`peekable`, `collect`) says a
    /// later row than the one the records are for, and keys them wrong.
    pub fn rows(&self) -> RunRows<'r> {
        RunRows {
            entities: self.entities,
            first: self.first,
            rows: self.rows,
            front: 0,
            back: self.entities.len(),
        }
    }

    /// The rows of the run.
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    /// Whether the run has no row.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// The entities of the rows of the run, in order. They say no row: in a node cut into
    /// blocks that changes the structure, a record made for one of them is refused unless its
    /// row is said (`rows`).
    pub fn entities(&self) -> &'r [EntityHandle] {
        self.entities
    }

    /// What each type gives for the run: slices to read, tracked slices to write. They say no
    /// row: in a node cut into blocks that changes the structure, take the rows first
    /// (`rows`, which lives beside what this gives) to record for them.
    pub fn split(self) -> D::Run<'r> {
        self.run
    }

    /// The rank of the block the run comes from, among the blocks of the plan of its query (the
    /// archetypes in their order of creation, then their blocks), whatever the range of the
    /// task: on the query that gives the blocks of a node, the rank `NeedPlan::block_runs`
    /// reserves for, so that a parameter writes one output per block in one call of the body
    /// per task. The view of another query of the system says the rank in the plan of that
    /// query.
    pub fn block(&self) -> u32 {
        self.block
    }
}

/// One group of the rows of the archetypes a query walks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GroupInfo {
    /// The value of its key.
    pub key: u128,
    /// Its rows, in every archetype the query walks.
    pub rows: u32,
}

/// The groups of a query, in the order of their keys.
pub struct GroupIter<'q, 'w, D: RowAccess, F: RowFilter> {
    query: &'q Query<'w, D, F>,
    last: Option<u128>,
}

/// One group of a query: its walks see only its chunks.
pub struct GroupView<'q, 'w, D: RowAccess, F: RowFilter> {
    query: &'q mut Query<'w, D, F>,
    key: u128,
}

/// What a walk keeps: every chunk of the range by default.
#[derive(Clone, Copy, Default, Debug)]
struct Walk {
    /// Only the chunks of this group.
    group: Option<u128>,
    /// Only the rows where a type the query reads changed after this version.
    data_since: Option<u64>,
}

/// What a filter of the rows says of a chunk.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kept {
    /// No row.
    None,
    /// Some rows, found by words.
    Rows,
    /// Every row.
    All,
}

/// Which groups of tests a look at a chunk reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pass {
    /// Those that read the chunks of the data only, and the test of the walk of changes.
    Data,
    /// The others, once the stores of the filter are borrowed.
    Own,
}

impl<'w, D: RowAccess, F: RowFilter> Query<'w, D, F> {
    /// The query `state`, planned on the world of `cells`, for the run `run`.
    /// `VersionOutOfStep` for a version out of the step open (or other than the version of
    /// the boundary out of a step), or a `since` after the version.
    fn open(
        state: &'w QueryState<D, F>,
        cells: &'w WorldCells,
        run: QueryRun,
    ) -> Result<Self, EcsError> {
        state.check_world(cells)?;
        cells.run_versions.check(run.version, run.since)?;
        let layouts = cells.stores.read_layouts()?;
        // One store per type the query reads or writes, in an inline list: only those places
        // are written now and emptied when the query ends, never the room past them.
        let mut stores = InlineVec::default();
        for wanted in &state.data {
            stores
                .push(TypedStore::borrow_data(cells, wanted)?)
                .map_err(|_| EcsError::Full)?;
        }
        let mut own: [Option<TypedStore<'w>>; OWN_STORES_MAX] = Default::default();
        for (slot, &key) in own.iter_mut().zip(&state.own) {
            *slot = Some(TypedStore::borrow(cells, key)?);
        }
        Ok(Self {
            state,
            cells,
            entities: OnceCell::new(),
            layouts,
            stores,
            own,
            version: run.version.0,
            since: run.since.0,
            blocks: run.blocks,
            changed: 0,
            rows: None,
            cut: None,
        })
    }

    /// Gives the query the cursor of the row of its task: the query that gives the blocks of a
    /// node cut into blocks that changes the structure, at its opening.
    pub(crate) fn say_rows_in(&mut self, rows: &'w Cell<u32>) {
        self.rows = Some(rows);
    }

    /// Narrows the query to the window of rows of its node: the query that gives the blocks of
    /// a node narrowed by a parameter (`NeedPlan::narrow_rows`), at its opening. Its range of
    /// blocks is then a range of the blocks of the window, 0 its first.
    pub(crate) fn cut_rows(&mut self, cut: RowCut) {
        self.cut = Some(cut);
    }

    /// The runs of rows the query keeps, by chunk: a chunk kept whole is one run, otherwise
    /// one run per stretch of rows kept (under `Enabled<T>`, the rows switched on). Writes are
    /// tracked: a row is marked only when its value changes.
    pub fn for_each_chunk(&mut self, f: impl FnMut(ChunkView<'_, D>)) -> Result<(), EcsError> {
        self.walk_runs(Walk::default(), f)
    }

    /// The runs of rows the query keeps, one per stretch of consecutive rows kept: under
    /// `Enabled<T>`, a run per stretch of rows switched on, the word of switches read 64 rows
    /// at a time; a chunk switched on whole is one run, a chunk switched off is not read.
    pub fn for_each_run(&mut self, f: impl FnMut(ChunkView<'_, D>)) -> Result<(), EcsError> {
        self.for_each_chunk(f)
    }

    /// Each row the query keeps, one at a time: a row taken to write is marked, only then.
    pub fn for_each(&mut self, f: impl FnMut(D::Item<'_>)) -> Result<(), EcsError> {
        self.walk_rows(Walk::default(), f)
    }

    /// Each row the query keeps where a type it reads changed after `since`: the types,
    /// columns and chunks that did not change are skipped without reading their rows; at a
    /// `since` of 0 (a reader that never read), every row the query keeps. For a
    /// query that reads a keyed type, the call is refused before any walk
    /// (`ecs.query_refused`): the change of a value kept by entity is not seen in the marks of
    /// the chunks, and a change is never lost in silence. A query that reads it as
    /// `Option<&T>` is built all the same, and `for_each` walks it; one that reads it as `&T`
    /// is walked by neither (it is read by handle).
    pub fn for_each_changed(
        &mut self,
        since: WorldVersion,
        f: impl FnMut(D::Item<'_>),
    ) -> Result<(), EcsError> {
        if self.state.keyed_data {
            return Err(self.state.keyed_walk_refused(
                "the changes of a keyed type are not in the marks of the chunks: walk its rows \
                 with `for_each`, or keep the type in the columns to follow them row by row",
            ));
        }
        self.walk_rows(
            Walk {
                // A reader that never read sees every row: no test of changes at all.
                data_since: (since.0 != 0).then_some(since.0),
                ..Walk::default()
            },
            f,
        )
    }

    /// The runs of rows `walk` keeps, given to `f` with their tracked writes. A query that
    /// reads a keyed type is refused: its values are not in runs of the chunks.
    fn walk_runs(
        &mut self,
        walk: Walk,
        mut f: impl FnMut(ChunkView<'_, D>),
    ) -> Result<(), EcsError> {
        if self.state.keyed_data {
            return Err(self.state.keyed_walk_refused(
                "a keyed type is read by handle (`get`), or row by row as `Option<&T>` \
                 (`for_each`): its values are not in runs of the chunks",
            ));
        }
        let version = self.version;
        let cursor = self.rows;
        self.walk(walk, &mut |chunks, rows, whole, entities, block| {
            // A run says no row of its own: its rows are said by its view.
            if let Some(cursor) = cursor {
                cursor.set(ROW_UNSAID);
            }
            let first = t3dd_base::saturated_u32(rows.start);
            f(ChunkView {
                run: D::run(chunks, rows, whole, version),
                entities,
                first,
                rows: cursor,
                block,
            });
        })
    }

    /// The rows `walk` keeps, given to `f` one at a time. A query that reads a keyed type as
    /// `&T` is refused: a row without its value could not be given.
    fn walk_rows(&mut self, walk: Walk, mut f: impl FnMut(D::Item<'_>)) -> Result<(), EcsError> {
        if self.state.keyed_required {
            return Err(self.state.keyed_walk_refused(
                "a keyed type is walked row by row as `Option<&T>`, or read by handle as `&T` \
                 (`get`)",
            ));
        }
        let version = self.version;
        let cursor = self.rows;
        self.walk(walk, &mut |chunks, rows, _, entities, _| {
            // The entities of the run start at its first row; in a cut node, each row is said
            // before it is given.
            match cursor {
                None => {
                    for (row, &entity) in rows.zip(entities) {
                        f(D::item(chunks, row, entity, version));
                    }
                }
                Some(cursor) => {
                    for (row, &entity) in rows.zip(entities) {
                        cursor.set(t3dd_base::saturated_u32(row));
                        f(D::item(chunks, row, entity, version));
                    }
                }
            }
        })
    }

    /// The table of the entities: borrowed at the first call, then kept.
    fn entity_table(&self) -> Result<&EntityTable, EcsError> {
        let entities = match self.entities.get() {
            Some(entities) => entities,
            None => {
                let borrowed = self.cells.entities()?;
                self.entities.get_or_init(|| borrowed)
            }
        };
        Ok(entities)
    }

    /// Where the row of `entity` is, when its archetype matches the query: the table of the
    /// entities (`entity_table`) and the layouts the query holds.
    fn place_of(&self, entity: EntityHandle) -> Result<(ChunkAt, usize), EcsError> {
        let location = self.entity_table()?.locate(entity)?;
        let matched = self
            .state
            .matched
            .binary_search_by_key(&location.archetype, |matched| matched.archetype)
            .is_ok();
        if !matched {
            return Err(EcsError::NoComponent);
        }
        let (block, offset) = self.layouts.block_of(location.archetype, location.row)?;
        Ok((
            ChunkAt {
                archetype: location.archetype,
                block,
            },
            usize::try_from(offset).unwrap_or(usize::MAX),
        ))
    }

    /// The row of `entity`, read by its handle: the table of the entities (borrowed at the
    /// first call, then kept) and the layouts the query holds, then the chunk and the row (or,
    /// for a keyed type, its value by the entity); no other borrow. `NoComponent` when its
    /// archetype does not match the query: it must have every type required, none of the
    /// types excluded (`Without<T>`), and a type of each group of tests of the filter, but the
    /// values of the tests are not read (a row switched off, or not changed, is still given);
    /// `NoComponent` too for a keyed type read as `&T` the entity does not have. `Stale` for a
    /// handle whose entity is gone, `Busy` when its chunk is borrowed to write.
    ///
    /// It says no row: in a node cut into blocks that changes the structure, a record made after
    /// it, out of a walk, is refused on every machine (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 39 point
    /// 11); a record is made inside the walk that gives its row.
    pub fn get(&self, entity: EntityHandle) -> Result<D::ReadItem<'_>, EcsError> {
        let (at, row) = self.place_of(entity)?;
        D::read(&self.stores, at, row, entity)
    }

    /// Calls `f` with the row of `entity`, to write it by its handle: found as by `get`, its
    /// chunks borrowed for the call alone, without waiting (`Busy` when another task holds
    /// them). What `f` writes is marked as by a walk row by row (only a row taken to write),
    /// and the version of each type changed is raised once at the end of the call. A query
    /// that writes declares the write of its type: an access not declared is refused when the
    /// system is built. A query of a system `predicted` that writes, in a resimulation or in a
    /// world whose authority is elsewhere, keeps the rows of the entities predicted only: it
    /// refuses an entity without the switch `Predicted`, or whose switch is off
    /// (`ecs.query_refused`), read in the store the query holds already, without a second
    /// borrow. A predicted system writes no entity that is not, by its handle either. As `get`,
    /// it says no row.
    pub fn get_mut<R>(
        &mut self,
        entity: EntityHandle,
        f: impl FnOnce(D::Item<'_>) -> R,
    ) -> Result<R, EcsError> {
        let placed = self.place_of(entity);
        if let Some((switch, source)) = self.state.predicted_switch {
            // Out of the predicted entities: without `Predicted` (on the way of a refusal
            // only), or with its switch off.
            let refused = match placed {
                Ok((at, row)) => !self.switched_on(source, at, row)?,
                Err(EcsError::NoComponent) => self.set_aside(entity)?,
                Err(_) => false,
            };
            if refused {
                return Err(EcsError::QueryRefused {
                    ty: self.cells.types.name_of(switch),
                    reason: "a query of a system `predicted` that writes keeps the entities predicted here: write the others from a system that is not `predicted`, or switch `Predicted` on for the entity",
                });
            }
        }
        let (at, row) = placed?;
        let version = self.version;
        // Its own path: a keyed type read as `&T` is found by the entity there.
        let mut held = Held {
            chunks: D::row_chunks(&self.stores, at, entity)?,
            version,
            changed: &mut self.changed,
            finish: D::row_finish,
        };
        let result = f(D::row_item(&mut held.chunks, row, entity, version));
        drop(held);
        self.raise_changed();
        Ok(result)
    }

    /// Whether the switch of the row `row` of the chunk `at` is on, in the store of the test of
    /// `source`, held by the query already: one borrow of the chunk, none of the store. An
    /// archetype without the type has no row switched on.
    fn switched_on(&self, source: MetaSource, at: ChunkAt, row: usize) -> Result<bool, EcsError> {
        let store = match source {
            MetaSource::Data(rank) => self.stores.get(rank),
            MetaSource::Own(rank) => self.own.get(rank).and_then(Option::as_ref),
        }
        .ok_or(EcsError::NoComponent)?;
        let offset = u32::try_from(row).map_err(|_| EcsError::NoSuchRow)?;
        Ok(absent_as_none(store.meta(at))?.is_some_and(|meta| meta.switch(offset)))
    }

    /// Whether the archetype of `entity`, living, is set aside by the filter of the engine
    /// alone (`QueryState::set_aside_by_engine`). The table of the entities is the one
    /// `place_of` kept.
    fn set_aside(&self, entity: EntityHandle) -> Result<bool, EcsError> {
        let location = self.entity_table()?.locate(entity)?;
        let archetypes = self.cells.archetypes()?;
        Ok(self
            .state
            .set_aside_by_engine(archetypes.get(location.archetype)?))
    }

    /// The groups of the archetypes the query walks that group their rows by a key, each key
    /// once, with its rows in all of them, in the order of the keys. No allocation.
    pub fn groups(&self) -> GroupIter<'_, 'w, D, F> {
        GroupIter {
            query: self,
            last: None,
        }
    }

    /// The group of key `key` (`GroupKey::group_value`): its walks read only its chunks, a
    /// search in a small sorted table per archetype then contiguous chunks. `None` when no
    /// archetype the query walks has it.
    pub fn group(&mut self, key: u128) -> Option<GroupView<'_, 'w, D, F>> {
        let present = self.state.matched.iter().any(|matched| {
            matched.grouped
                && self
                    .layouts
                    .group_len(matched.archetype, key)
                    .is_ok_and(|rows| rows.is_some())
        });
        present.then_some(GroupView { query: self, key })
    }

    /// Whether a row may pass the walk at all, from the versions of the types alone (one read
    /// each): each group of tests of changes `groups` holds (none of a first run) has a type
    /// that changed after the last run, and so has a type read when the walk keeps changed rows
    /// only.
    fn types_moved(&self, groups: &[TestGroup], walk: Walk) -> bool {
        let stores = &self.cells.stores;
        let after = |key, since| {
            stores
                .type_version(key)
                .is_ok_and(|version| version > since)
        };
        let data = &self.state.data;
        self.state.changes_may_pass(
            groups,
            walk.data_since,
            |test| after(test.key, self.since),
            |at, since| data.get(at).is_some_and(|wanted| after(wanted.key, since)),
        )
    }

    /// Walks the chunks of the range of the task, those `walk` keeps, calling `visit` with
    /// each run of rows kept; then raises the version of each type the walk changed, once,
    /// whether the walk ended or failed.
    fn walk<V>(&mut self, walk: Walk, visit: &mut V) -> Result<(), EcsError>
    where
        V: for<'r, 'c> FnMut(&'r mut D::Chunks<'c>, Range<usize>, bool, &'r [EntityHandle], u32),
    {
        let _zone = t3dd_profiling::cpu_zone!("query walk");
        let walked = self.walk_chunks(walk, visit);
        self.raise_changed();
        // Out of a walk, no row is said: a record is made inside the walk that gives its row.
        if let Some(rows) = self.rows {
            rows.set(ROW_UNSAID);
        }
        walked
    }

    /// Raises the version of each type written whose rows changed since the last raise, read
    /// first: one write per walk and per type, never per row.
    fn raise_changed(&mut self) {
        // Only the ranks changed, their bits taken one by one.
        for rank in WordOnes::new(core::mem::take(&mut self.changed), 0) {
            if let Some(wanted) = self.state.data.get(rank) {
                self.cells
                    .stores
                    .raise_type_version(wanted.key, self.version);
            }
        }
    }

    /// The walk of the chunks, without the raise of the versions of the types.
    fn walk_chunks<V>(&mut self, walk: Walk, visit: &mut V) -> Result<(), EcsError>
    where
        V: for<'r, 'c> FnMut(&'r mut D::Chunks<'c>, Range<usize>, bool, &'r [EntityHandle], u32),
    {
        // The groups the walk reads, chosen once: those of a first run, or every group.
        let (groups, reads_own) = self.state.groups_read(self.since);
        if !self.types_moved(groups, walk) {
            return Ok(());
        }
        let layout_changes = self.cells.stores.layout_changes();
        let Self {
            state,
            layouts,
            stores,
            own,
            version,
            since,
            blocks,
            changed,
            cut,
            ..
        } = self;
        let state: &QueryState<D, F> = state;
        let layouts: &LayoutsGuard<'_> = layouts;
        let cut = *cut;
        // The ranks of the plan the range walks: itself, or the blocks of the window it names,
        // in one stretch or two when the window runs on past the last block to the first.
        let stretches = match cut {
            Some(cut) => cut.plan_ranks(blocks.clone()),
            None => [blocks.clone(), 0..0],
        };
        let walker = Walker {
            state,
            stores: stores.as_slice(),
            own,
            version: *version,
            since: *since,
            groups,
            reads_own,
            walk,
            cut,
            layout_changes,
        };
        for blocks in stretches {
            if !blocks.is_empty() {
                walker.walk_stretch(layouts, blocks, changed, visit)?;
            }
        }
        Ok(())
    }
}

impl<'a, D: RowAccess, F: RowFilter> Walker<'a, '_, D, F> {
    /// Walks the chunks of the ranks `blocks` of the plan of the query, in `layouts`, the rows
    /// the window keeps of its first and its last block (`cut`).
    fn walk_stretch<V>(
        &self,
        layouts: &LayoutsGuard<'_>,
        blocks: Range<u32>,
        changed: &mut u64,
        visit: &mut V,
    ) -> Result<(), EcsError>
    where
        V: for<'r, 'c> FnMut(&'r mut D::Chunks<'c>, Range<usize>, bool, &'r [EntityHandle], u32),
    {
        let walker = self;
        let (state, walk, cut, layout_changes) =
            (self.state, self.walk, self.cut, self.layout_changes);
        // The archetypes wholly before the range are passed over by halves in the ranks of the
        // plan, when the layouts did not change since it.
        let (from, mut first) = state.walk_start(blocks.start, layout_changes);
        for matched in state.matched.get(from..).unwrap_or_default() {
            let archetype = matched.archetype;
            let count = layouts.used_chunks(archetype)?;
            let start = first;
            first = first.saturating_add(count);
            if start >= blocks.end {
                break;
            }
            if first <= blocks.start
                || count == 0
                || (walk.group.is_some() && !matched.grouped)
                || !walker.archetype_kept(archetype)
            {
                continue;
            }
            // The columns of the archetype, found at most once, for all its chunks, and only
            // when a chunk needs them.
            let mut columns = ArchetypeColumns::<D> {
                data: None,
                own: None,
            };
            // The rank of the first chunk of the range in the archetype: the walks of its
            // chunks start there, those before it are not read.
            let skip = blocks.start.saturating_sub(start);
            let mut failed = None;
            let mut each = |rank: u32, block: BlockIndex, rows: u32| -> bool {
                let plan_rank = start.saturating_add(rank);
                if plan_rank >= blocks.end {
                    return false;
                }
                // The rows of the block the window keeps: all of them out of a window.
                let kept = match cut {
                    Some(cut) => cut.rows_of(plan_rank, rows),
                    None => [0..rows, 0..0],
                };
                let done = layouts
                    .chunk_entities(archetype, block)
                    .and_then(|entities| {
                        for keep in kept.into_iter().filter(|keep| !keep.is_empty()) {
                            walker.chunk(
                                &mut columns,
                                (ChunkAt { archetype, block }, plan_rank),
                                (rows, keep),
                                entities,
                                changed,
                                visit,
                            )?;
                        }
                        Ok(())
                    });
                match done {
                    Ok(()) => true,
                    Err(error) => {
                        failed = Some(error);
                        false
                    }
                }
            };
            match walk.group {
                Some(key) => layouts.group_chunks(archetype, key, skip, &mut each)?,
                None => {
                    let mut rank = skip;
                    layouts.chunks_from(archetype, skip, &mut |block, rows| {
                        let kept = each(rank, block, rows);
                        rank = rank.saturating_add(1);
                        kept
                    })?;
                }
            }
            if let Some(error) = failed {
                return Err(error);
            }
        }
        Ok(())
    }
}

impl<D: RowAccess, F: RowFilter> Drop for Query<'_, D, F> {
    /// What a walk left unraised (a closure that panicked in it) is raised with the query.
    fn drop(&mut self) {
        self.raise_changed();
    }
}

/// Chunks borrowed to be written, whose end is noted when they are let go: what a closure wrote
/// before it panicked counts as what it wrote to its end, so that the version of its type rises
/// with the marks of its rows.
struct Held<'c, C, E: Fn(&C, u64, usize, &mut u64)> {
    chunks: C,
    /// The version written.
    version: u64,
    /// The types changed, one bit per rank.
    changed: &'c mut u64,
    /// The end of the access (`RowAccess::finish`, `row_finish`): its own type, so that a walk
    /// calls it directly, once per chunk.
    finish: E,
}

impl<C, E: Fn(&C, u64, usize, &mut u64)> Drop for Held<'_, C, E> {
    fn drop(&mut self) {
        (self.finish)(&self.chunks, self.version, 0, self.changed);
    }
}

/// The columns of one archetype a walk reads, each set found at most once for all its chunks,
/// at the first chunk that needs it (`None` until then).
struct ArchetypeColumns<'s, D: RowAccess> {
    /// Those of the data: at the first chunk walked, so never for an archetype with no chunk
    /// in the group walked.
    data: Option<D::Columns<'s>>,
    /// Those the tests of the filter read (`None` past them, or for a type the archetype does
    /// not hold): at the first chunk the tests of the data keep.
    own: Option<[Option<MetaColumn<'s>>; OWN_STORES_MAX]>,
}

/// What the walk of one task reads, borrowed from its query.
struct Walker<'a, 'w, D: RowAccess, F: RowFilter> {
    state: &'a QueryState<D, F>,
    stores: &'a [TypedStore<'w>],
    own: &'a [Option<TypedStore<'w>>; OWN_STORES_MAX],
    version: u64,
    /// The version of the last run; 0 for a first run, whose groups of tests of changes keep
    /// every row and are not read.
    since: u64,
    /// The groups of tests the walk reads (`QueryState::groups_read`).
    groups: &'a [TestGroup],
    /// Whether a group of `groups` reads a store of the filter: never at a first run whose
    /// groups on those stores test changes only, which then borrows none of their chunks.
    reads_own: bool,
    walk: Walk,
    /// The window of rows of the node, for the query that gives its blocks: the rows of its
    /// first and its last block cut.
    cut: Option<RowCut>,
    /// The count of changes of the layouts at the opening of the walk
    /// (`Stores::layout_changes`): the ranks of the last plan hold for it while it is the same.
    layout_changes: u64,
}

impl<'a, D: RowAccess, F: RowFilter> Walker<'a, '_, D, F> {
    /// The columns the tests of the filter read in `archetype` (`None` past them, or for a
    /// type the archetype does not hold: its tests keep no row).
    fn own_columns(
        &self,
        archetype: ArchetypeId,
    ) -> Result<[Option<MetaColumn<'a>>; OWN_STORES_MAX], EcsError> {
        let mut columns: [Option<MetaColumn<'a>>; OWN_STORES_MAX] = Default::default();
        for (column, store) in columns.iter_mut().zip(self.own.iter()) {
            if let Some(store) = store {
                *column = absent_as_none(store.meta_column(archetype))?;
            }
        }
        Ok(columns)
    }

    /// The store a test reads.
    fn store_of(&self, source: MetaSource) -> Option<&TypedStore<'_>> {
        match source {
            MetaSource::Data(at) => self.stores.get(at),
            MetaSource::Own(at) => self.own.get(at).and_then(Option::as_ref),
        }
    }

    /// Whether a column changed after `since` in `archetype` (`false` without the column).
    fn column_changed(store: Option<&TypedStore<'_>>, archetype: ArchetypeId, since: u64) -> bool {
        store
            .and_then(|store| store.column_version(archetype).ok())
            .is_some_and(|version| version > since)
    }

    /// Whether the archetype can hold a row the walk keeps: each group of tests of changes has
    /// a column that changed (every group, for a first run), and so has a type read when the
    /// walk keeps changed rows only.
    fn archetype_kept(&self, archetype: ArchetypeId) -> bool {
        self.state.changes_may_pass(
            self.groups,
            self.walk.data_since,
            |test| Self::column_changed(self.store_of(test.source), archetype, self.since),
            |at, since| Self::column_changed(self.stores.get(at), archetype, since),
        )
    }

    /// Walks the rows `keep` of the chunk `at`, of the rank `plan_rank` in the plan of the query,
    /// of `rows` rows (`keep` is all of them out of a window of rows): its chunks borrowed in
    /// `columns` (those of its archetype, each set found once, at its first need), the tests that
    /// read them first, then the marks of the filter only for a chunk still kept; `visit` called
    /// with each run kept within `keep` and the rank, then the end of the chunk noted. The tests
    /// read the whole chunk, so that a chunk kept whole by its marks is cut by `keep` alone.
    fn chunk<V>(
        &self,
        columns: &mut ArchetypeColumns<'a, D>,
        (at, plan_rank): (ChunkAt, u32),
        (rows, keep): (u32, Range<u32>),
        entities: &[EntityHandle],
        changed: &mut u64,
        visit: &mut V,
    ) -> Result<(), EcsError>
    where
        V: for<'r, 'c> FnMut(&'r mut D::Chunks<'c>, Range<usize>, bool, &'r [EntityHandle], u32),
    {
        let len = usize::try_from(rows)
            .unwrap_or(usize::MAX)
            .min(entities.len());
        let end = usize::try_from(keep.end).unwrap_or(usize::MAX).min(len);
        let start = usize::try_from(keep.start).unwrap_or(usize::MAX).min(end);
        let mut metas: [Option<MetaShared<'_>>; OWN_STORES_MAX] = Default::default();
        let data = match &mut columns.data {
            Some(data) => data,
            slot @ None => slot.insert(D::columns(self.stores, at.archetype)?),
        };
        let mut held = Held {
            chunks: D::chunks(data, at.block)?,
            version: self.version,
            changed,
            finish: D::finish,
        };
        let chunks = &mut held.chunks;
        let mut kept = self.kept(chunks, &metas, len, Pass::Data);
        if kept != Kept::None && self.reads_own {
            let own = match &mut columns.own {
                Some(own) => own,
                slot @ None => slot.insert(self.own_columns(at.archetype)?),
            };
            for (meta, column) in metas.iter_mut().zip(own.iter()) {
                if let Some(column) = column {
                    *meta = Some(column.meta(at.block)?);
                }
            }
            kept = kept.min(self.kept(chunks, &metas, len, Pass::Own));
        }
        match kept {
            Kept::None => {}
            Kept::All => visit(
                chunks,
                start..end,
                start == 0 && end == len,
                entities.get(start..end).unwrap_or_default(),
                plan_rank,
            ),
            Kept::Rows => {
                let mut runs = Runs::within(start..end, len);
                loop {
                    let run = {
                        let word = |at: usize| self.word(chunks, &metas, at, len);
                        runs.next_run(word)
                    };
                    let Some(run) = run else {
                        break;
                    };
                    let whole = run.start == 0 && run.end == len;
                    let in_run = entities.get(run.clone()).unwrap_or_default();
                    visit(chunks, run, whole, in_run, plan_rank);
                }
            }
        }
        Ok(())
    }

    /// What a test reads of the chunk.
    fn meta<'g>(
        source: MetaSource,
        chunks: &'g D::Chunks<'_>,
        metas: &'g [Option<MetaShared<'_>>; OWN_STORES_MAX],
    ) -> Option<MetaView<'g>> {
        match source {
            MetaSource::Data(at) => D::meta(chunks, at),
            MetaSource::Own(at) => metas
                .get(at)
                .and_then(Option::as_ref)
                .map(|meta| MetaView { meta }),
        }
    }

    /// The groups of tests `pass` reads.
    fn groups_of(&self, pass: Pass) -> impl Iterator<Item = &[Test]> + '_ {
        self.groups
            .iter()
            .filter(move |group: &&TestGroup| group.data_only == (pass == Pass::Data))
            .map(|group| self.state.tests_of(group))
    }

    /// What the groups of tests `pass` reads keep of a chunk of `len` rows, from the marks of
    /// the chunk alone.
    fn kept(
        &self,
        chunks: &D::Chunks<'_>,
        metas: &[Option<MetaShared<'_>>; OWN_STORES_MAX],
        len: usize,
        pass: Pass,
    ) -> Kept {
        if len == 0 {
            return Kept::None;
        }
        let mut overall = Kept::All;
        for tests in self.groups_of(pass) {
            let mut best = Kept::None;
            for test in tests {
                let Some(meta) = Self::meta(test.source, chunks, metas) else {
                    continue;
                };
                let kept = match test.kind {
                    TermKind::Changed => changed_kept(meta, self.since),
                    TermKind::Enabled => match usize::try_from(meta.meta.switched_on()) {
                        Ok(0) => Kept::None,
                        Ok(on) if on >= len => Kept::All,
                        _ => Kept::Rows,
                    },
                };
                best = best.max(kept);
            }
            overall = overall.min(best);
        }
        if pass == Pass::Data
            && let Some(since) = self.walk.data_since
        {
            let best = (0..self.state.data.len())
                .filter_map(|at| D::meta(chunks, at))
                .map(|meta| changed_kept(meta, since))
                .max()
                .unwrap_or(Kept::None);
            overall = overall.min(best);
        }
        overall
    }

    /// The rows of the word `word` the filters keep, one bit each.
    fn word(
        &self,
        chunks: &D::Chunks<'_>,
        metas: &[Option<MetaShared<'_>>; OWN_STORES_MAX],
        word: usize,
        len: usize,
    ) -> u64 {
        let rows = word_rows(word, len);
        let mut bits = rows;
        for group in self.groups {
            let mut any = 0_u64;
            for test in self.state.tests_of(group) {
                let Some(meta) = Self::meta(test.source, chunks, metas) else {
                    continue;
                };
                any |= match test.kind {
                    TermKind::Changed => {
                        meta.meta.marks().word_changed_since(word, self.since, len)
                    }
                    TermKind::Enabled => meta.meta.switch_word(word) & rows,
                };
            }
            bits &= any;
        }
        if let Some(since) = self.walk.data_since {
            let any = (0..self.state.data.len())
                .filter_map(|at| D::meta(chunks, at))
                .fold(0, |any, meta| {
                    any | meta.meta.marks().word_changed_since(word, since, len)
                });
            bits &= any;
        }
        bits
    }
}

/// What a test of changes after `since` keeps of a chunk, from its marks alone.
fn changed_kept(meta: MetaView<'_>, since: u64) -> Kept {
    let marks = meta.meta.marks();
    if !marks.changed_since(since) {
        Kept::None
    } else if marks.whole_since(since) {
        Kept::All
    } else {
        Kept::Rows
    }
}

/// The runs of rows kept among the `len` rows of a chunk, from its row `start`: the words of
/// bits read 64 rows at a time, each once, from the word of `start`, a run starting at the first
/// bit set and ending at the first bit clear (two counts of zeros per run).
struct Runs {
    len: usize,
    words: usize,
    /// The word being read.
    at: usize,
    /// The bits of the word `at` not given yet; `None` while it is not read.
    bits: Option<u64>,
    /// The bits of the word of `start` from `start` on, for a start past the first row: the
    /// rows before it are out of a window of rows. Applied once, to that word.
    from_start: Option<u64>,
    /// Whether the rows end before those of the chunk (the last block of a window of rows): the
    /// bits of each word read are cleared past `len`.
    clip_end: bool,
}

impl Runs {
    /// The runs of a chunk of `len` rows, none found yet.
    #[cfg(test)]
    fn new(len: usize) -> Self {
        Self::within(0..len, len)
    }

    /// The runs of the rows `keep` of a chunk of `len` rows, none found yet: its words from the
    /// one of the start of `keep`, the rows before it in that word cleared, and the rows past its
    /// end cleared in every word read. Out of a window (`keep` all the rows), no word is cleared.
    fn within(keep: Range<usize>, len: usize) -> Self {
        Self {
            len: keep.end,
            words: keep.end.div_ceil(WORD_ROWS),
            at: keep.start / WORD_ROWS,
            bits: None,
            from_start: (keep.start > 0).then(|| u64::MAX << (keep.start % WORD_ROWS)),
            clip_end: keep.end < len,
        }
    }

    /// The bits of the word `at` that `word` gives, cleared before the start and past the end.
    fn read(&mut self, word: &impl Fn(usize) -> u64, at: usize) -> u64 {
        let mut bits = word(at);
        if let Some(mask) = self.from_start.take() {
            bits &= mask;
        }
        if self.clip_end {
            bits &= word_rows(at, self.len);
        }
        bits
    }

    /// The next run, `word` giving the bits of the word of rows of its rank.
    fn next_run(&mut self, word: impl Fn(usize) -> u64) -> Option<Range<usize>> {
        if self.at >= self.words {
            return None;
        }
        let mut bits = match self.bits.take() {
            Some(bits) => bits,
            None => self.read(&word, self.at),
        };
        while bits == 0 {
            self.at += 1;
            if self.at >= self.words {
                return None;
            }
            bits = self.read(&word, self.at);
        }
        let rank = bit_rank(bits);
        let start = self.at * WORD_ROWS + rank;
        let mut current = bits;
        let mut clear = !current & (u64::MAX << rank);
        while clear == 0 {
            self.at += 1;
            if self.at >= self.words {
                return Some(start..self.len);
            }
            current = self.read(&word, self.at);
            clear = !current;
        }
        let end = bit_rank(clear);
        // The rows of the word from the end of the run on: those not given yet.
        self.bits = Some(current & (u64::MAX << end));
        Some(start..(self.at * WORD_ROWS + end).min(self.len))
    }
}

impl<D: RowAccess, F: RowFilter> GroupView<'_, '_, D, F> {
    /// The value of the key of the group.
    pub fn key(&self) -> u128 {
        self.key
    }

    /// The runs of rows of the group the query keeps, as `Query::for_each_chunk`.
    pub fn for_each_chunk(&mut self, f: impl FnMut(ChunkView<'_, D>)) -> Result<(), EcsError> {
        let walk = self.walk();
        self.query.walk_runs(walk, f)
    }

    /// Each row of the group the query keeps, as `Query::for_each`.
    pub fn for_each(&mut self, f: impl FnMut(D::Item<'_>)) -> Result<(), EcsError> {
        let walk = self.walk();
        self.query.walk_rows(walk, f)
    }

    /// The walk of the chunks of the group.
    fn walk(&self) -> Walk {
        Walk {
            group: Some(self.key),
            ..Walk::default()
        }
    }
}

impl<D: RowAccess, F: RowFilter> Iterator for GroupIter<'_, '_, D, F> {
    type Item = GroupInfo;

    fn next(&mut self) -> Option<GroupInfo> {
        let layouts = &self.query.layouts;
        let mut next: Option<GroupInfo> = None;
        for matched in self
            .query
            .state
            .matched
            .iter()
            .filter(|matched| matched.grouped)
        {
            let Ok(Some((key, rows))) = layouts.next_group(matched.archetype, self.last) else {
                continue;
            };
            next = match next {
                Some(found) if found.key < key => Some(found),
                Some(found) if found.key == key => Some(GroupInfo {
                    key,
                    rows: found.rows.saturating_add(rows),
                }),
                _ => Some(GroupInfo { key, rows }),
            };
        }
        self.last = next.map(|group| group.key);
        next
    }
}

impl World {
    /// Runs `state` on this world, at its current version, over every chunk: for an exclusive
    /// node, a tool or a test. Its filters of changes (`RowsChanged`, `AnyRowsChanged`) keep
    /// the rows changed after `since`, at or before the current version: the last version the
    /// caller read at. A `since` of 0 reads as never read: the filters of changes keep every
    /// row, those born at version 0 too, so a caller that read a world still at version 0 gives
    /// the version it read at only once that world stepped. The archetypes made since the last
    /// run are matched first.
    pub fn query<'w, D: RowAccess, F: RowFilter>(
        &'w mut self,
        state: &'w mut QueryState<D, F>,
        since: WorldVersion,
    ) -> Result<Query<'w, D, F>, EcsError> {
        let plan = state.plan_world(self)?;
        let run = QueryRun {
            version: WorldVersion(self.version),
            since,
            blocks: 0..plan.blocks,
        };
        Query::open(state, &self.cells, run)
    }
}

impl StorageShare {
    /// Runs `state`, planned on this share by the node that holds it (`QueryState::plan`), for
    /// the run `run` of one task: its version, its last version, its range of chunks.
    /// `VersionOutOfStep` for a version out of the step open (or other than the version of
    /// the boundary out of a step), or a last version after it.
    pub fn query<'s, D: RowAccess, F: RowFilter>(
        &'s self,
        state: &'s QueryState<D, F>,
        run: QueryRun,
    ) -> Result<Query<'s, D, F>, EcsError> {
        Query::open(state, &self.cells, run)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::ReflectedValues;
    use crate::registry::decl::{Component, ComponentSet};

    /// A value written by the walk.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "walk.mass")]
    struct Mass(u64);

    /// A value read by the walk.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "walk.size")]
    struct Size(u64);

    /// A type with a switch, born on, read by a filter only.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "walk.lit")]
    #[component(toggle)]
    struct Lit(u8);

    /// A type with a switch, born off, read by the walk and filtered on.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "walk.dim")]
    #[component(toggle, switched_off_at_birth)]
    struct Dim(u8);

    /// A type that only makes another archetype.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "walk.heat")]
    struct Heat(u64);

    /// The key that groups the rows.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "walk.band")]
    #[component(group_key)]
    struct Band(u16);

    impl crate::GroupKey for Band {
        fn group_value(&self) -> u128 {
            u128::from(self.0)
        }
    }

    static WALK_TYPES: ComponentSet = crate::component_set!(walk: Mass, Size, Lit, Dim, Heat, Band);

    /// A world of the module `walk`, on a machine of a cache of 128 KiB.
    fn walk_world() -> Result<World, EcsError> {
        crate::test_support::world_of_sets(&[&WALK_TYPES])
    }

    /// A walk finds the column of each type of the query once per archetype, never once per
    /// chunk: the columns are looked up as many times as there are types, whatever the count
    /// of chunks.
    #[test]
    fn a_walk_resolves_its_columns_once_per_archetype() -> Result<(), EcsError> {
        let mut world = walk_world()?;
        for at in 0..20_000_u64 {
            world.create_now(&mut ReflectedValues(&[
                (Mass::DECL, &Mass(at)),
                (Size::DECL, &Size(1)),
            ]))?;
        }
        let mut state = QueryState::<(&mut Mass, &Size)>::new(world.types())?;
        let since = world.version();
        let mut query = world.query(&mut state, since)?;
        let mut chunks = 0_u64;
        crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        query.for_each_chunk(|view| {
            chunks += 1;
            let (mut masses, sizes) = view.split();
            masses.write_tracked_with(sizes, |mass, size| Mass(mass.0 + size.0));
        })?;
        let resolved = crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        assert!(chunks > 1, "the walk must cross several chunks: {chunks}");
        assert_eq!(resolved, 2, "two types, one archetype, {chunks} chunks");
        Ok(())
    }

    /// What a closure wrote before it panicked is seen by the readers of its type: the version
    /// of the type rises with the marks of the rows, in a walk and in a write by the handle.
    #[test]
    fn a_closure_that_panics_leaves_its_writes_seen() -> Result<(), EcsError> {
        let mut world = walk_world()?;
        let entity = world.create_now(&mut ReflectedValues(&[(Mass::DECL, &Mass(1))]))?;
        let mut state = QueryState::<&mut Mass>::new(world.types())?;
        let mut reader = QueryState::<&Mass, crate::query::RowsChanged<Mass>>::new(world.types())?;
        for by_handle in [false, true] {
            let since = world.version();
            let step = crate::change::VersionRange::after(since, 1);
            world.open_step(step, crate::change::step::next_test_time(&world))?;
            world.enter_node(step.start)?;
            let written = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
                let mut query = world.query(&mut state, WorldVersion(0))?;
                let stop = |mass: &mut Mass| {
                    mass.0 += 1;
                    assert!(mass.0 == 0, "a closure of the test panics");
                };
                if by_handle {
                    query.get_mut(entity, |mut mass| stop(&mut mass))
                } else {
                    query.for_each(|mut mass| stop(&mut mass))
                }
            }));
            assert!(
                written.is_err(),
                "the panic reaches the caller: {written:?}"
            );
            crate::test_support::close_step(&mut world, step);
            let mut seen = 0_u32;
            world.query(&mut reader, since)?.for_each(|_| seen += 1)?;
            assert_eq!(seen, 1, "by its handle: {by_handle}");
        }
        Ok(())
    }

    /// A filter on a type the query does not read finds its column once per archetype too,
    /// then reads the marks of each chunk alone.
    #[test]
    fn a_filter_resolves_its_column_once_per_archetype() -> Result<(), EcsError> {
        let mut world = walk_world()?;
        for at in 0..20_000_u64 {
            world.create_now(&mut ReflectedValues(&[
                (Mass::DECL, &Mass(at)),
                (Lit::DECL, &Lit(1)),
            ]))?;
        }
        // Every row is born switched on: each chunk passes the filter.
        let mut state = QueryState::<&Mass, crate::query::Enabled<Lit>>::new(world.types())?;
        let since = world.version();
        let mut query = world.query(&mut state, since)?;
        let mut chunks = 0_u64;
        crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        query.for_each_chunk(|_| chunks += 1)?;
        let resolved = crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        assert!(chunks > 1, "the walk must cross several chunks: {chunks}");
        assert_eq!(
            resolved, 2,
            "a type read and a type filtered, one archetype, {chunks} chunks"
        );
        Ok(())
    }

    /// Creates `rows` rows of `base` plus each type of `extra` whose bit is set in `pick`: one
    /// archetype per `pick`.
    fn create_rows(
        world: &mut World,
        base: &[(&'static crate::ComponentDecl, &dyn Reflect)],
        pick: usize,
        rows: u32,
    ) -> Result<(), EcsError> {
        let extra: [(&'static crate::ComponentDecl, &dyn Reflect); 3] = [
            (Mass::DECL, &Mass(1)),
            (Size::DECL, &Size(1)),
            (Heat::DECL, &Heat(1)),
        ];
        let mut values = base.to_vec();
        values.extend(
            extra
                .iter()
                .enumerate()
                .filter(|(at, _)| pick & (1 << at) != 0)
                .map(|(_, value)| *value),
        );
        for _ in 0..rows {
            world.create_now(&mut ReflectedValues(&values))?;
        }
        Ok(())
    }

    /// A filter whose tests of the data keep no chunk never looks for the columns of its own
    /// tests: in many archetypes, only the columns of the data are found.
    #[test]
    fn a_filter_finds_no_column_where_the_data_keep_nothing() -> Result<(), EcsError> {
        let mut world = walk_world()?;
        // One archetype for each choice among the three types of `create_rows`.
        for pick in 0..8 {
            create_rows(
                &mut world,
                &[(Dim::DECL, &Dim(0)), (Lit::DECL, &Lit(1))],
                pick,
                100,
            )?;
        }
        // Every `Dim` is born switched off: no chunk passes the test of the data.
        let mut state =
            QueryState::<&Dim, (crate::query::Enabled<Dim>, crate::query::Enabled<Lit>)>::new(
                world.types(),
            )?;
        let since = world.version();
        let mut query = world.query(&mut state, since)?;
        let mut chunks = 0_u64;
        crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        query.for_each_chunk(|_| chunks += 1)?;
        let resolved = crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        assert_eq!(chunks, 0);
        assert_eq!(
            resolved, 8,
            "the column of the data in each of 8 archetypes, none of the filter"
        );
        Ok(())
    }

    /// A walk of a group finds no column in an archetype without a chunk in the group.
    #[test]
    fn a_group_walk_finds_no_column_where_the_group_has_no_chunk() -> Result<(), EcsError> {
        let mut world = walk_world()?;
        // The group 1 in one archetype; the group 2 alone in three others.
        create_rows(&mut world, &[(Band::DECL, &Band(1))], 0b001, 100)?;
        for pick in [0b011, 0b101, 0b111] {
            create_rows(&mut world, &[(Band::DECL, &Band(2))], pick, 100)?;
        }
        let mut state = QueryState::<&Mass>::new(world.types())?;
        let since = world.version();
        let mut query = world.query(&mut state, since)?;
        let mut rows = 0_usize;
        crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        query
            .group(1)
            .ok_or(EcsError::NoSuchRow)?
            .for_each(|_| rows += 1)?;
        let resolved = crate::thread_counts::take(&crate::storage::RESOLUTIONS);
        assert_eq!(rows, 100);
        assert_eq!(resolved, 1, "the column of the one archetype of the group");
        Ok(())
    }

    /// Every run of a chunk of `len` rows whose words are `words`: its first row and the row
    /// past its last.
    fn runs(words: &[u64], len: usize) -> Vec<(usize, usize)> {
        let mut runs = Runs::new(len);
        let mut found = Vec::new();
        let word = |at: usize| words.get(at).copied().unwrap_or(0) & word_rows(at, len);
        while let Some(run) = runs.next_run(word) {
            found.push((run.start, run.end));
        }
        // Once past the end, nothing more.
        assert_eq!(runs.next_run(word), None);
        found
    }

    #[test]
    fn runs_are_found_word_by_word() {
        // A run across two words, 63 → 64.
        assert_eq!(runs(&[1 << 63, 1], 128), [(63, 65)]);
        // A run that ends at the bit 63.
        assert_eq!(runs(&[0xF << 60, 0b10], 128), [(60, 64), (65, 66)]);
        // A chunk whose length is not a multiple of 64: the run ends at the last row.
        assert_eq!(runs(&[u64::MAX, u64::MAX], 100), [(0, 100)]);
        // Bits one in two: 32 runs of one row in a word.
        let alternate = runs(&[0x5555_5555_5555_5555], 64);
        assert_eq!(alternate.len(), 32);
        assert!(
            alternate
                .iter()
                .enumerate()
                .all(|(at, run)| *run == (2 * at, 2 * at + 1))
        );
        // An empty word between two full ones.
        assert_eq!(runs(&[u64::MAX, 0, u64::MAX], 192), [(0, 64), (128, 192)]);
        // Nothing set, nothing found.
        assert_eq!(runs(&[0, 0], 128), []);
        assert_eq!(runs(&[], 0), []);
    }
}
