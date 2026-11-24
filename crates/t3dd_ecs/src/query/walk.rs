//! The walks of a query (docs/design/ecs.md §3.7): by runs of rows (`for_each_chunk`,
//! `for_each_run`), row by row (`for_each`), only the rows changed since a version
//! (`for_each_changed`), one group (`group`), one row by its handle (`get`).
//!
//! The order is the order of the query — archetypes in their order of creation, then their
//! chunks in the order of their rows, groups by key — which depends only on the changes
//! applied. A task walks the range of chunks the scheduler gave it, in that order. A type, a
//! column or a chunk that a filter of changes says unchanged is skipped without reading its
//! rows; a chunk where no switch is on is skipped in one comparison. The rows a filter keeps
//! are found 64 at a time, by words of bits, and given by runs of consecutive rows: a chunk
//! kept whole is one run.

use core::ops::Range;

use crate::change::WorldVersion;
use crate::change::marks::{WORD_ROWS, word_rows};
use crate::entity::EntityHandle;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::query::access::RowAccess;
use crate::query::fetch::{ChunkAt, MetaView, Source, TypedStore};
use crate::query::filter::{RowFilter, TermKind};
use crate::query::state::{FILTER_STORES_MAX, MetaSource, QueryState};
use crate::registry::ArchetypeId;
use crate::registry::error::EcsError;
use crate::storage::{BlockIndex, LayoutsGuard, MetaShared};

/// What a run of a query is given: the version its writes are marked at (its node's), the
/// version its filters of changes compare with (its last run), and the range of chunks of its
/// task, in the order of the query.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QueryRun {
    /// The version of the node that runs the query.
    pub version: WorldVersion,
    /// The version of the last run: a row changed after it passes `RowsChanged`.
    pub since: WorldVersion,
    /// The chunks of the task, by their rank in the order of the query.
    pub blocks: Range<u32>,
}

/// A query in a run: its stores borrowed in shared mode for its life, its chunks one at a
/// time, without waiting; a borrow refused is a defect of declaration, `Busy`, never a wait.
/// When it ends, the version of each type it changed is raised once.
pub struct Query<'w, D: RowAccess, F: RowFilter = ()> {
    state: &'w QueryState<D, F>,
    cells: &'w WorldCells,
    layouts: LayoutsGuard<'w>,
    stores: D::Lent<'w>,
    own: [Option<TypedStore<'w>>; FILTER_STORES_MAX],
    version: u64,
    since: u64,
    blocks: Range<u32>,
    /// The types written whose rows changed, one bit each by rank.
    changed: u64,
}

/// A run of rows of one chunk: what each type of the query gives for it, and their entities.
pub struct ChunkView<'r, D: RowAccess> {
    run: D::Run<'r>,
    entities: &'r [EntityHandle],
}

impl<'r, D: RowAccess> ChunkView<'r, D> {
    /// The rows of the run.
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    /// Whether the run has no row.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// The entities of the rows of the run, in order.
    pub fn entities(&self) -> &'r [EntityHandle] {
        self.entities
    }

    /// What each type gives for the run: slices to read, tracked slices to write.
    pub fn split(self) -> D::Run<'r> {
        self.run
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

/// What a walk keeps.
#[derive(Clone, Copy, Debug)]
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

impl<'w, D: RowAccess, F: RowFilter> Query<'w, D, F> {
    /// The query `state`, planned on the world of `cells`, for the run `run`.
    fn open(
        state: &'w QueryState<D, F>,
        cells: &'w WorldCells,
        run: QueryRun,
    ) -> Result<Self, EcsError> {
        state.check_world(cells)?;
        let source = Source { cells };
        let layouts = cells.stores.read_layouts()?;
        let stores = D::stores(source, &state.data)?;
        let mut own: [Option<TypedStore<'w>>; FILTER_STORES_MAX] = Default::default();
        for (slot, &key) in own.iter_mut().zip(&state.own) {
            *slot = Some(TypedStore::borrow(source, key)?);
        }
        Ok(Self {
            state,
            cells,
            layouts,
            stores,
            own,
            version: run.version.0,
            since: run.since.0,
            blocks: run.blocks,
            changed: 0,
        })
    }

    /// The runs of rows the query keeps, by chunk: a chunk kept whole is one run, otherwise
    /// one run per suite of rows kept (under `Enabled<T>`, the rows switched on). Writes are
    /// tracked: a row is marked only when its value changes.
    pub fn for_each_chunk(&mut self, mut f: impl FnMut(ChunkView<'_, D>)) -> Result<(), EcsError> {
        let version = self.version;
        self.walk(
            Walk {
                group: None,
                data_since: None,
            },
            &mut |chunks, rows, whole, entities| {
                f(ChunkView {
                    run: D::run(chunks, rows, whole, version),
                    entities,
                });
            },
        )
    }

    /// The runs of rows the query keeps, one per suite of consecutive rows kept: under
    /// `Enabled<T>`, a run per suite of rows switched on, the word of switches read 64 rows at
    /// a time; a chunk switched on whole is one run, a chunk switched off is not read.
    pub fn for_each_run(&mut self, f: impl FnMut(ChunkView<'_, D>)) -> Result<(), EcsError> {
        self.for_each_chunk(f)
    }

    /// Each row the query keeps, one at a time: a row taken to write is marked, only then.
    pub fn for_each(&mut self, mut f: impl FnMut(D::Item<'_>)) -> Result<(), EcsError> {
        let version = self.version;
        self.walk(
            Walk {
                group: None,
                data_since: None,
            },
            &mut |chunks, rows, _, _| {
                for row in rows {
                    f(D::item(chunks, row, version));
                }
            },
        )
    }

    /// Each row the query keeps where a type it reads changed after `since`: the types,
    /// columns and chunks that did not change are skipped without reading their rows.
    pub fn for_each_changed(
        &mut self,
        since: WorldVersion,
        mut f: impl FnMut(D::Item<'_>),
    ) -> Result<(), EcsError> {
        let version = self.version;
        self.walk(
            Walk {
                group: None,
                data_since: Some(since.0),
            },
            &mut |chunks, rows, _, _| {
                for row in rows {
                    f(D::item(chunks, row, version));
                }
            },
        )
    }

    /// The row of `entity`, read by its handle: the table of the entities, the chunk, the row.
    /// `NoComponent` when its archetype does not match the query (the filters of the rows do
    /// not apply), `Stale` for a handle whose entity is gone, `Busy` when its chunk is
    /// borrowed to write.
    pub fn get(&self, entity: EntityHandle) -> Result<D::ReadItem<'_>, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        let matched = self
            .state
            .matched
            .binary_search_by_key(&location.archetype, |matched| matched.archetype)
            .is_ok();
        if !matched {
            return Err(EcsError::NoComponent);
        }
        let (block, offset) = self
            .cells
            .stores
            .block_of(location.archetype, location.row)?;
        D::read(
            &self.stores,
            ChunkAt {
                archetype: location.archetype,
                block,
            },
            usize::try_from(offset).unwrap_or(usize::MAX),
        )
    }

    /// The groups of the archetypes the query walks that group their rows by a key, in the
    /// order of their keys, each once with its rows in all of them. No allocation.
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

    /// Walks the chunks of the range of the task, those `walk` keeps, calling `visit` with
    /// each run of rows kept.
    fn walk<V>(&mut self, walk: Walk, visit: &mut V) -> Result<(), EcsError>
    where
        V: for<'r, 'c> FnMut(&'r mut D::Chunks<'c>, Range<usize>, bool, &'r [EntityHandle]),
    {
        let Self {
            state,
            layouts,
            stores,
            own,
            version,
            since,
            blocks,
            changed,
            ..
        } = self;
        let state: &QueryState<D, F> = state;
        let layouts: &LayoutsGuard<'_> = layouts;
        let blocks = blocks.clone();
        let walker = Walker {
            state,
            stores,
            own,
            version: *version,
            since: *since,
            walk,
        };
        let mut first = 0_u32;
        for matched in &state.matched {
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
                || !walker.archetype_kept(archetype)?
            {
                continue;
            }
            let mut failed = None;
            let mut each = |rank: u32, block: BlockIndex, rows: u32| -> bool {
                let at = start.saturating_add(rank);
                if at < blocks.start {
                    return true;
                }
                if at >= blocks.end {
                    return false;
                }
                let done = layouts
                    .chunk_entities(archetype, block)
                    .and_then(|entities| {
                        walker.chunk(ChunkAt { archetype, block }, rows, entities, changed, visit)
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
                Some(key) => layouts.group_chunks(archetype, key, &mut each)?,
                None => {
                    let skip = blocks.start.saturating_sub(start);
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
    /// The version of each type the query changed is raised once, read first.
    fn drop(&mut self) {
        for (rank, wanted) in self.state.data.iter().enumerate() {
            let bit = 1_u64
                .checked_shl(u32::try_from(rank).unwrap_or(u32::MAX))
                .unwrap_or(0);
            if self.changed & bit != 0 {
                self.cells
                    .stores
                    .raise_type_version(wanted.key, self.version);
            }
        }
    }
}

/// What the walk of one task reads, borrowed from its query.
struct Walker<'a, 'w, D: RowAccess, F: RowFilter> {
    state: &'a QueryState<D, F>,
    stores: &'a D::Lent<'w>,
    own: &'a [Option<TypedStore<'w>>; FILTER_STORES_MAX],
    version: u64,
    since: u64,
    walk: Walk,
}

impl<D: RowAccess, F: RowFilter> Walker<'_, '_, D, F> {
    /// The store a test reads.
    fn store_of(&self, source: MetaSource) -> Option<&TypedStore<'_>> {
        match source {
            MetaSource::Data(at) => D::store(self.stores, at),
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
    /// a column that changed, and so has a type read when the walk keeps changed rows only.
    fn archetype_kept(&self, archetype: ArchetypeId) -> Result<bool, EcsError> {
        for group in 0..self.state.groups {
            let mut tested = false;
            let mut changed = false;
            for (term, &source) in self.state.terms.iter().zip(&self.state.sources) {
                if term.group != group || term.kind != TermKind::Changed {
                    continue;
                }
                tested = true;
                changed |= Self::column_changed(self.store_of(source), archetype, self.since);
            }
            let only_changes = self
                .state
                .terms
                .iter()
                .filter(|term| term.group == group)
                .all(|term| term.kind == TermKind::Changed);
            if tested && only_changes && !changed {
                return Ok(false);
            }
        }
        if let Some(since) = self.walk.data_since {
            let changed = (0..self.state.data.len())
                .any(|at| Self::column_changed(D::store(self.stores, at), archetype, since));
            if !changed {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Walks the chunk `at` of `rows` rows: its chunks borrowed, the rows the filters keep
    /// found, `visit` called with each run, then the end of the chunk noted.
    fn chunk<V>(
        &self,
        at: ChunkAt,
        rows: u32,
        entities: &[EntityHandle],
        changed: &mut u64,
        visit: &mut V,
    ) -> Result<(), EcsError>
    where
        V: for<'r, 'c> FnMut(&'r mut D::Chunks<'c>, Range<usize>, bool, &'r [EntityHandle]),
    {
        let len = usize::try_from(rows)
            .unwrap_or(usize::MAX)
            .min(entities.len());
        let mut metas: [Option<MetaShared<'_>>; FILTER_STORES_MAX] = Default::default();
        for (meta, store) in metas.iter_mut().zip(self.own.iter()) {
            if let Some(store) = store {
                *meta = match store.meta(at) {
                    Ok(meta) => Some(meta),
                    // An archetype without the type: its tests keep no row.
                    Err(EcsError::NoComponent) => None,
                    Err(error) => return Err(error),
                };
            }
        }
        let mut chunks = D::chunks(self.stores, at)?;
        let kept = self.kept(&chunks, &metas, len);
        match kept {
            Kept::None => {}
            Kept::All => visit(
                &mut chunks,
                0..len,
                true,
                entities.get(..len).unwrap_or_default(),
            ),
            Kept::Rows => {
                let mut from = 0;
                loop {
                    let run = {
                        let word = |at: usize| self.word(&chunks, &metas, at, len);
                        next_run(&word, from, len)
                    };
                    let Some(run) = run else {
                        break;
                    };
                    from = run.end;
                    let whole = run.start == 0 && run.end == len;
                    let in_run = entities.get(run.clone()).unwrap_or_default();
                    visit(&mut chunks, run, whole, in_run);
                }
            }
        }
        D::finish(&chunks, self.version, 0, changed);
        Ok(())
    }

    /// What a test reads of the chunk.
    fn meta<'g>(
        source: MetaSource,
        chunks: &'g D::Chunks<'_>,
        metas: &'g [Option<MetaShared<'_>>; FILTER_STORES_MAX],
    ) -> Option<MetaView<'g>> {
        match source {
            MetaSource::Data(at) => D::meta(chunks, at),
            MetaSource::Own(at) => metas
                .get(at)
                .and_then(Option::as_ref)
                .map(|meta| MetaView { meta }),
        }
    }

    /// What the filters keep of a chunk of `len` rows, from the marks of the chunk alone.
    fn kept(
        &self,
        chunks: &D::Chunks<'_>,
        metas: &[Option<MetaShared<'_>>; FILTER_STORES_MAX],
        len: usize,
    ) -> Kept {
        if len == 0 {
            return Kept::None;
        }
        let mut overall = Kept::All;
        for group in 0..self.state.groups {
            let mut best = Kept::None;
            for (term, &source) in self.state.terms.iter().zip(&self.state.sources) {
                if term.group != group {
                    continue;
                }
                let Some(meta) = Self::meta(source, chunks, metas) else {
                    continue;
                };
                let kept = match term.kind {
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
        if let Some(since) = self.walk.data_since {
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
        metas: &[Option<MetaShared<'_>>; FILTER_STORES_MAX],
        word: usize,
        len: usize,
    ) -> u64 {
        let rows = word_rows(word, len);
        let mut bits = rows;
        for group in 0..self.state.groups {
            let mut any = 0_u64;
            for (term, &source) in self.state.terms.iter().zip(&self.state.sources) {
                if term.group != group {
                    continue;
                }
                let Some(meta) = Self::meta(source, chunks, metas) else {
                    continue;
                };
                any |= match term.kind {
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

/// The next run of rows kept at or after the row `from`, among `len` rows: the word of bits
/// read 64 rows at a time, a run starting at the first bit set and ending at the first bit
/// clear (two counts of zeros per run).
fn next_run(word: &dyn Fn(usize) -> u64, from: usize, len: usize) -> Option<Range<usize>> {
    let words = len.div_ceil(WORD_ROWS);
    let mut at = from / WORD_ROWS;
    if at >= words {
        return None;
    }
    let mut bits = word(at) & (u64::MAX << (from % WORD_ROWS));
    while bits == 0 {
        at += 1;
        if at >= words {
            return None;
        }
        bits = word(at);
    }
    let start = at * WORD_ROWS + bit_rank(bits);
    let mut clear = !bits & (u64::MAX << (start % WORD_ROWS));
    let mut end_word = at;
    while clear == 0 {
        end_word += 1;
        if end_word >= words {
            return Some(start..len);
        }
        clear = !word(end_word);
    }
    Some(start..(end_word * WORD_ROWS + bit_rank(clear)).min(len))
}

/// The rank of the lowest bit set of `bits`.
fn bit_rank(bits: u64) -> usize {
    usize::try_from(bits.trailing_zeros()).unwrap_or(0)
}

impl<D: RowAccess, F: RowFilter> GroupView<'_, '_, D, F> {
    /// The value of the key of the group.
    pub fn key(&self) -> u128 {
        self.key
    }

    /// The runs of rows of the group the query keeps, as `Query::for_each_chunk`.
    pub fn for_each_chunk(&mut self, mut f: impl FnMut(ChunkView<'_, D>)) -> Result<(), EcsError> {
        let version = self.query.version;
        self.query.walk(
            Walk {
                group: Some(self.key),
                data_since: None,
            },
            &mut |chunks, rows, whole, entities| {
                f(ChunkView {
                    run: D::run(chunks, rows, whole, version),
                    entities,
                });
            },
        )
    }

    /// Each row of the group the query keeps, as `Query::for_each`.
    pub fn for_each(&mut self, mut f: impl FnMut(D::Item<'_>)) -> Result<(), EcsError> {
        let version = self.query.version;
        self.query.walk(
            Walk {
                group: Some(self.key),
                data_since: None,
            },
            &mut |chunks, rows, _, _| {
                for row in rows {
                    f(D::item(chunks, row, version));
                }
            },
        )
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
    /// Runs `state` on this world, at its current version, its filters of changes comparing
    /// with `since`, over every chunk: for an exclusive node, a tool or a test. The archetypes
    /// made since the last run are matched first.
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
    pub fn query<'s, D: RowAccess, F: RowFilter>(
        &'s self,
        state: &'s QueryState<D, F>,
        run: QueryRun,
    ) -> Result<Query<'s, D, F>, EcsError> {
        Query::open(state, &self.cells, run)
    }
}
