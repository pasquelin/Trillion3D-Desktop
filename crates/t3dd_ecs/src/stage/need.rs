//! The parameters of a system (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): real types of the engine, whose
//! accesses go through the trait `SystemNeed`, never through a reading of the signature.
//!
//! A parameter is named, by the expansion of `#[system]`, by its type with every lifetime made
//! `'static` (its canonical form): its state is built once, when the system is built, out of a
//! frame; planned once per run of its node; and what a task receives is the parameter at the
//! lifetime of the task (`SystemNeed::Item`). A query is covariant in what it reads, so the
//! query of `(&'static mut A, &'static B)` a task receives is given where an alias asks
//! `(&'w mut A, &'w B)`.

use core::any::Any;
use core::cell::Cell;
use core::marker::PhantomData;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{RateAnchor, SimInstant, TickIndex, first_tick_from, tick_at, tick_start};
use t3dd_settings::{SettingSetDecl, SettingSetValue};
use t3dd_tasks::{NodeRank, WorkPlan};

use crate::change::step::RunVersions;
use crate::change::{VersionRange, WorldVersion};
use crate::deferred::AuthorityCheck;
use crate::deferred::DeferredWriter;
use crate::entity::EntityHandle;
use crate::entity::observer::StructureKind;
use crate::entity::world::{StorageShare, WorldId};
use crate::event::{Event, EventCells, EventInbox, EventKey, EventOutbox, EventReaderId};
use crate::query::{
    AccessMode, Query, QueryRun, QueryState, RowAccess, RowCut, RowFilter, RowSpan,
};
use crate::registry::ComponentKey;
use crate::registry::decl::Component;
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::resource::{Random, Resource, ResourceKey, ResourceRead, ResourceWrite, SettingsRead};
use crate::stage::access::{AccessKey, AccessList};
use crate::stage::decl::{PhaseName, SystemDecl, SystemSetup};
use crate::stage::graph::GraphSlot;
use crate::stage::node::{EventReaders, ReaderRequest};

/// A parameter of a system: a real type of the engine, implemented for its canonical form
/// (every lifetime `'static`). Its accesses are written when the system is built.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a system parameter",
    note = "a system takes `Query<'_, …>`, `ResourceRead<'_, T>`, `ResourceWrite<'_, T>`, `SettingsRead<'_, S>`, `EventInbox<'_, E>`, `EventOutbox<'_, '_, E>`, `&mut DeferredWriter<'_>`, `Random<'_>`, `WakeAt<'_>`, `RowsAdded<'_, T>`, or a structure that derives `SystemNeeds`"
)]
pub trait SystemNeed {
    /// What the parameter keeps from one run to the next, built once.
    type State: Send + Sync + 'static;
    /// What a task receives.
    type Item<'a, 'b>
    where
        'b: 'a;

    /// Builds the state, and writes the accesses of the parameter.
    ///
    /// # Errors
    ///
    /// The parameter cannot be built for these types (a type the world does not know).
    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError>;

    /// Plans the parameter for a run of its node, once, before its tasks.
    ///
    /// # Errors
    ///
    /// The plan failed: the node gives the fault to its run.
    fn plan(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let _ = (state, plan);
        Ok(())
    }

    /// Whether the system may run at this plan: read once, before the versions are compared,
    /// so that a node whose gate is shut plans no block for the cost of this read (a family
    /// of systems off its cadence, or whose quota of the step is zero: `StepQuota` of
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Open by default.
    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let _ = (state, plan);
        true
    }

    /// When its gate is shut by a cadence alone and the parameter knows when it reopens: the
    /// instant of simulated time from which the end of a step reopens it — the first step that
    /// ends at or after it is the first it opens at. Read once, when the gate of the node is
    /// shut past a deadline its system asked for: the node keeps that step as the deadline the
    /// end of the step reads (the step it falls on at a fixed step, the instant compared at a
    /// variable one), so that its track sleeps until the gate opens. `None` by default: an
    /// open gate, or one shut for another reason (a quota of zero, a module off), which holds
    /// nothing: the deadline waits in the node for the gate to open.
    fn reopens_at(state: &Self::State, plan: &NeedPlan<'_>) -> Option<SimInstant> {
        let _ = (state, plan);
        None
    }

    /// Whether the parameter asks its node to run at this plan although no type, resource nor
    /// event it watches moved since its last run. Read after the gate (a gate shut always wins)
    /// and before the versions are compared. No by default: a system whose parameters keep it
    /// pays a constant the compiler takes out.
    fn asks_run(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let _ = (state, plan);
        false
    }

    /// Plans the rows the node walks, once every parameter is planned, whatever their order:
    /// the count of the rows of the query that gives the blocks is known (`NeedPlan::rows`), and
    /// the parameter narrows that query to a window of them (`NeedPlan::narrow_rows`). Not read
    /// by a node whose gate is shut or that is not due. Nothing by default.
    ///
    /// # Errors
    ///
    /// The plan failed: the node gives the fault to its run.
    fn plan_rows(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let _ = (state, plan);
        Ok(())
    }

    /// What a task receives.
    ///
    /// # Errors
    ///
    /// A borrow refused without waiting: a defect of declaration.
    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError>;
}

/// What the building of a system gives its parameters: the setup, and where they write their
/// accesses and what the node must do for them.
pub struct NeedBuild<'s> {
    setup: SystemSetup<'s>,
    decl: &'static SystemDecl,
    pub(crate) accesses: AccessList,
    /// The types the queries of a system `predicted` require or exclude (`With<T>`,
    /// `Without<T>`): what its classes are checked against beside its accesses, never an
    /// access (`006-systemes-ressources-et-couts.md` precision 24 point 35 (c)). Empty for any other system.
    pub(crate) shape: Vec<ComponentKey>,
    /// Whether the first query, which gives the blocks of the node, is taken.
    pub(crate) driven: bool,
    /// Whether the first query, which gives the blocks of the node, writes.
    pub(crate) driver_writes: bool,
    pub(crate) readers: EventReaders,
    pub(crate) deadline: Option<Arc<DeadlineCell>>,
    /// Whether the node runs as one task over all its blocks.
    pub(crate) single_task: bool,
    /// Whether a parameter asked the rows per block of each archetype the query that gives the
    /// blocks plans (`want_block_runs`): the node then keeps them in a vector of its own.
    pub(crate) block_runs: bool,
    /// Whether a parameter asked the node to be called once when the query that gives the
    /// blocks plans none (`call_without_blocks`).
    pub(crate) without_blocks: bool,
    /// Whether a parameter may narrow the query that gives the blocks to a window of rows at its
    /// plan (`want_row_window`): the node then keeps the ranks of its archetypes in a vector of
    /// its own.
    pub(crate) row_window: bool,
    /// Whether a parameter serves the rows of the query that gives the blocks lap by lap
    /// (`want_row_laps`): decided once every parameter is built.
    pub(crate) row_laps: bool,
}

impl<'s> NeedBuild<'s> {
    /// The building of the system of `decl` for `setup`.
    pub(crate) fn new(setup: SystemSetup<'s>, decl: &'static SystemDecl) -> Self {
        Self {
            setup,
            decl,
            accesses: AccessList::new(),
            shape: Vec::new(),
            driven: false,
            driver_writes: false,
            readers: EventReaders::default(),
            deadline: None,
            single_task: false,
            block_runs: false,
            without_blocks: false,
            row_window: false,
            row_laps: false,
        }
    }

    /// The types of the world the graph is compiled for.
    pub fn types(&self) -> &'s FrozenTypes {
        self.setup.types
    }

    /// The world the graph is compiled for.
    pub fn world(&self) -> WorldId {
        self.setup.world
    }

    /// The rank of the node in its graph.
    pub fn rank(&self) -> NodeRank {
        self.setup.rank
    }

    /// The stable name of the system being built.
    pub fn system(&self) -> &'static str {
        self.decl.name
    }

    /// The family of systems of a cadence and a budget the system is a member of
    /// (`SystemDecl::family`): what the quota of the family reads to find its own.
    pub fn family(&self) -> Option<&'static str> {
        self.decl.family
    }

    /// The rank of the pass of the step the node is built for (`SystemSetup::pass`): what the
    /// gate of a family of several passes per step compares with their count.
    pub fn pass(&self) -> u32 {
        self.setup.pass
    }

    /// The count of the passes of the step the node is compiled in (`SystemSetup::passes`): 1
    /// for a system compiled in one node per step (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 1).
    pub fn passes(&self) -> u32 {
        self.setup.passes
    }

    /// Whether the queries of the system that write keep the rows of the entities predicted
    /// only: a system `predicted`, not `derived`, in a resimulation in the scope `marked` or in
    /// the step of a world whose authority is elsewhere (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.1, `006-systemes-ressources-et-couts.md` precision 24 point 34).
    /// A query that only reads sees every entity.
    pub fn keeps_predicted_rows(&self) -> bool {
        self.decl.classes.predicted
            && !self.decl.classes.derived
            && (self.setup.resim || self.setup.authority == AuthorityCheck::Remote)
    }

    /// Where the parameter writes its accesses.
    pub fn accesses(&mut self) -> &mut AccessList {
        &mut self.accesses
    }

    /// The parameter is taken whole by one task (a resource written, the cursor of an inbox):
    /// the node runs as one task over all the blocks of its first query, never cut, since two
    /// of its tasks at once would refuse each other the borrow.
    pub fn single_task(&mut self) {
        self.single_task = true;
    }

    /// Whether a query built before this parameter gives the blocks of the node: the blocks of
    /// its plan are then those `NeedPlan::blocks` gives, and its views say their rank
    /// (`ChunkView::block`).
    pub fn blocks_claimed(&self) -> bool {
        self.driven
    }

    /// The phase of the step the system declares (`SystemDecl::phase`): what a parameter that
    /// serves some phases only reads to refuse the others.
    pub fn phase(&self) -> Option<PhaseName> {
        self.decl.phase
    }

    /// The module that owns the system (`SystemDecl::module`): the name a parameter declares
    /// under.
    pub fn module(&self) -> &'static str {
        self.decl.module
    }

    /// The parameter reads, at each plan, the blocks of each archetype the query that gives the
    /// blocks plans and the rows of a block of each (`NeedPlan::block_runs`): the node keeps
    /// them in a vector of its own, written only when the query sums its archetypes again. A
    /// system whose parameters do not ask pays nothing.
    pub fn want_block_runs(&mut self) {
        self.block_runs = true;
    }

    /// The node is called once when the query that gives its blocks plans none: one block given
    /// to the scheduler, and its task given the blocks `0..0`, so that the parameter says what
    /// it has to say without a row. Refused, once every parameter is built, to a system that
    /// changes the structure (`ecs.declaration_refused`).
    pub fn call_without_blocks(&mut self) {
        self.without_blocks = true;
    }

    /// The parameter may narrow, at a plan, the query that gives the blocks of the node to a
    /// window of its rows (`NeedPlan::narrow_rows`): the node keeps the ranks of the archetypes
    /// of that query in a vector of its own, written only when the query sums its archetypes
    /// again. Refused, once every parameter is built, to a system whose blocks no query gives,
    /// and to one a parameter of which reads the rows per block of the plan (`want_block_runs`):
    /// its outputs are by block of the plan, its tasks by block of the window
    /// (`ecs.declaration_refused`). A system whose parameters do not ask pays nothing.
    pub fn want_row_window(&mut self) {
        self.row_window = true;
    }

    /// The parameter serves the rows of the query that gives the blocks of the node lap by lap,
    /// a window of them at each run, from a cursor it keeps (`SystemNeed::plan_rows`). Decided
    /// once every parameter is built, whatever their order:
    ///
    /// - a system whose blocks no query gives has no row to serve: nothing is asked;
    /// - a system `predicted` that is not `derived` is never narrowed, since the cursor of the
    ///   parameter does not go back with the world: its node runs as one task over every row, and
    ///   its module keeps the cursor. Refused (`ecs.declaration_refused`) when its first query
    ///   writes: that query keeps the entities predicted only where the authority is elsewhere, so
    ///   a rank there names another row than on the authority;
    /// - any other system may be narrowed, under the rules of `want_row_window`.
    ///
    /// `NeedPlan::rows` says at each plan whether the node may be narrowed.
    pub fn want_row_laps(&mut self) {
        self.row_laps = true;
    }

    /// What the one that assembles the graph lends every building of its systems
    /// (`SystemSetup::with_host`): a parameter that knows it converts it, the others leave it.
    /// `None` without a host.
    pub fn host(&self) -> Option<&'s (dyn Any + Send + Sync)> {
        self.setup.host.get()
    }

    /// Whether the query asking it gives the blocks of the node: the first query of the
    /// system does.
    fn claim_blocks(&mut self) -> bool {
        !core::mem::replace(&mut self.driven, true)
    }
}

/// The blocks of one archetype in the plan of the query that gives the blocks of a node, and
/// the rows a block of it holds at most: an archetype keeps its rows per block all its life.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BlockRun {
    /// Its blocks, by their rank in the order of the query.
    pub blocks: Range<u32>,
    /// The rows a block of it holds at most.
    pub rows_per_block: u32,
}

/// What the plan of a run gives the parameters: the share of the node, the version of the run,
/// where the first query gives the blocks, the rows per block it fills for a parameter that
/// asked them, and the version a parameter asks the run to read the changes after.
pub struct NeedPlan<'s> {
    pub(crate) share: &'s StorageShare,
    pub(crate) version: WorldVersion,
    pub(crate) work: Option<WorkPlan>,
    /// The blocks a query that took the blocks of the node planned in this plan (a query
    /// first among the parameters): what `blocks` and `block_runs` answer for, never the work
    /// another parameter that plans the blocks of the node gives (the propagation).
    pub(crate) query_blocks: Option<u32>,
    /// Whether the query that gives the blocks filters its rows by what changed: set by its plan.
    pub(crate) filters_changes: bool,
    /// The vector of the node the query that gives the blocks fills, for a node a parameter of
    /// which asked it (`NeedBuild::want_block_runs`); `None` otherwise.
    pub(crate) block_runs: Option<&'s mut Vec<BlockRun>>,
    /// The version the run reads the changes after, when a parameter gave one; the oldest of
    /// those given.
    pub(crate) reads_since: Option<WorldVersion>,
    /// The vector of the node the query that gives the blocks fills with the ranks of its
    /// archetypes, for a node a parameter of which may narrow it (`NeedBuild::want_row_window`);
    /// `None` otherwise.
    pub(crate) row_spans: Option<&'s mut Vec<RowSpan>>,
    /// The window of rows a parameter asked at this plan (`narrow_rows`): its first rank and its
    /// count of rows.
    pub(crate) window: Option<(u64, u32)>,
    /// The stable name of the system, for the refusal of a window it did not declare.
    pub(crate) system: &'static str,
}

impl<'s> NeedPlan<'s> {
    /// The plan of a run at `version` on `share`, nothing planned yet; `block_runs`, the
    /// vector of the node a parameter asked.
    pub(crate) fn new(
        share: &'s StorageShare,
        version: WorldVersion,
        block_runs: Option<&'s mut Vec<BlockRun>>,
    ) -> Self {
        Self {
            share,
            version,
            work: None,
            query_blocks: None,
            filters_changes: false,
            block_runs,
            reads_since: None,
            row_spans: None,
            window: None,
            system: "",
        }
    }

    /// The plan of a run of the system `system`, whose first query fills `row_spans`, the vector
    /// of the node a parameter that may narrow it asked (`NeedBuild::want_row_window`).
    pub(crate) fn with_row_spans(
        mut self,
        system: &'static str,
        row_spans: Option<&'s mut Vec<RowSpan>>,
    ) -> Self {
        self.system = system;
        self.row_spans = row_spans;
        self
    }
}

impl NeedPlan<'_> {
    /// The share of the node.
    pub fn share(&self) -> &StorageShare {
        self.share
    }

    /// The version of the run.
    pub fn version(&self) -> WorldVersion {
        self.version
    }

    /// The blocks the query that took the blocks of the node (its first query) planned in this
    /// plan; `None` before it is planned, and for a system whose blocks no query took (no
    /// query, or blocks given by another parameter, such as the propagation of the placement).
    pub fn blocks(&self) -> Option<u32> {
        self.query_blocks
    }

    /// The blocks of each archetype the query that took the blocks of the node planned in this
    /// plan, in its order, with the rows a block of each holds at most; empty when no parameter
    /// asked them (`NeedBuild::want_block_runs`), and whenever `blocks` is `None`.
    pub fn block_runs(&self) -> &[BlockRun] {
        match (self.query_blocks, &self.block_runs) {
            (Some(_), Some(runs)) => runs,
            _ => &[],
        }
    }

    /// The rows of the query that gives the blocks of the node, those of the archetypes it
    /// matches, before its filters of rows: what the ranks of a window count. Known once that
    /// query is planned, so for every parameter in `SystemNeed::plan_rows`; `None` before, and for
    /// a node that may not be narrowed. One read.
    pub fn rows(&self) -> Option<u32> {
        self.query_blocks?;
        let spans = self.row_spans.as_deref()?;
        Some(spans.last().map_or(0, |span| span.rows_end))
    }

    /// Whether the query that gives the blocks of the node keeps its rows by what changed
    /// (`RowsChanged`, `AnyRowsChanged`): a parameter that narrows it then gives the version its
    /// lap reads from (`read_changes_since`). False before that query is planned.
    pub fn filters_changes(&self) -> bool {
        self.filters_changes
    }

    /// The run of this plan reads the changes after `since` rather than after the last run of
    /// the node: `RunCtx::since`, which the filters of changes and `RowsAdded` take, is `since`
    /// for each of its tasks; 0 keeps every row. Given by two parameters, the oldest wins. What
    /// the node compares with to decide it is due does not change.
    pub fn read_changes_since(&mut self, since: WorldVersion) {
        self.reads_since = Some(self.reads_since.map_or(since, |given| given.min(since)));
    }

    /// Narrows the query that gives the blocks of the node (its first query) to `len` of its rows
    /// from the rank `start` in its order — archetypes in their order of creation, then their
    /// groups by key, then their rows, the same for any size of block — for this run; the rows
    /// are counted before the filters of rows of the query, which then apply inside the window.
    /// `start` is taken modulo the rows of the query, and the window runs on past its last row to
    /// its first, one lap at most; its rows are walked in the order of the query all the same,
    /// those at its start first. The node finds the window after the plans of all its parameters:
    /// it plans the blocks the window touches and no other, and each task walks its range of
    /// them, the rows of the first and of the last block cut; no row out of the window is
    /// visited. A window of at least every row walks the query whole, in its order; one of no row
    /// plans no block. Other queries of the system, reads by handle and `NeedPlan::blocks` are
    /// not narrowed.
    ///
    /// The last run of the node moves on for every row: a change made out of the window is not
    /// seen by the filters of changes of a later run, unless a parameter gives the version its lap
    /// reads from (`read_changes_since`). A rank names another row once the count of rows changed,
    /// and where a system `predicted` keeps the rows of the entities predicted only.
    ///
    /// # Errors
    ///
    /// `ecs.declaration_refused` when no parameter of the system asked it at its building
    /// (`NeedBuild::want_row_window`), or when a window was already asked at this plan.
    pub fn narrow_rows(&mut self, start: u64, len: u32) -> Result<(), EcsError> {
        if self.row_spans.is_none() {
            return Err(EcsError::DeclarationRefused {
                ty: self.system,
                reason: WINDOW_UNDECLARED,
            });
        }
        if self.window.is_some() {
            return Err(EcsError::DeclarationRefused {
                ty: self.system,
                reason: WINDOW_TWICE,
            });
        }
        self.window = Some((start, len));
        Ok(())
    }
}

/// Why a window of rows is refused to a system none of whose parameters asked it.
const WINDOW_UNDECLARED: &str = "a window of rows is asked by a parameter that said so at its building: call `NeedBuild::want_row_window` there";

/// Why a second window of rows is refused at one plan.
const WINDOW_TWICE: &str =
    "one window of rows per plan: a second would narrow the query the first narrowed";

/// What a task of a system gives its parameters: the share of its node, the version of its
/// run and of the last run, its range of blocks, and the deferred writer of its block for a
/// system that records changes.
pub struct RunCtx<'c, 'b> {
    pub(crate) share: &'c StorageShare,
    pub(crate) version: WorldVersion,
    pub(crate) since: WorldVersion,
    pub(crate) blocks: Range<u32>,
    pub(crate) writer: Cell<Option<&'c mut DeferredWriter<'b>>>,
    /// The cursor of the row of the block the task is at, in a node cut into blocks that
    /// changes the structure: given to the query that gives the blocks, at its opening.
    pub(crate) rows: Option<&'c Cell<u32>>,
    /// The window of rows of the run (`NeedPlan::narrow_rows`): given to the query that gives
    /// the blocks, at its opening, whose blocks are then those of the window.
    pub(crate) cut: Option<RowCut>,
}

impl<'c, 'b> RunCtx<'c, 'b> {
    /// The share of the node.
    pub fn share(&self) -> &'c StorageShare {
        self.share
    }

    /// The version the task writes at.
    pub fn version(&self) -> WorldVersion {
        self.version
    }

    /// The version after which the task reads the changes: the last run of the node, or the
    /// version a parameter gave at the plan (`NeedPlan::read_changes_since`).
    pub fn since(&self) -> WorldVersion {
        self.since
    }

    /// The blocks of the task, in the order of the first query; for a run narrowed to a window
    /// of rows (`NeedPlan::narrow_rows`), the blocks of the window in the order of the query, 0
    /// the first of them.
    pub fn blocks(&self) -> Range<u32> {
        self.blocks.clone()
    }

    /// The deferred writer of the block, once: `AccessContradiction` is refused when the
    /// system is built, so a second take finds nothing (`NodeNotBound`).
    ///
    /// # Errors
    ///
    /// `NodeNotBound` when the node has no writer, or it was taken already.
    pub fn take_writer(&self) -> Result<&'c mut DeferredWriter<'b>, EcsError> {
        self.writer.take().ok_or(EcsError::NodeNotBound)
    }
}

/// The state of a query parameter: the query between its runs, whether it gives the blocks of
/// the node, and the blocks of its last plan.
pub struct QueryNeed<D: RowAccess, F: RowFilter> {
    state: QueryState<D, F>,
    drives: bool,
    /// Whether its filters keep rows by what changed, found once when it is built.
    filters_changes: bool,
    blocks: u32,
}

impl<'w, D, F> SystemNeed for Query<'w, D, F>
where
    D: RowAccess + 'static,
    F: RowFilter + 'static,
{
    type State = QueryNeed<D, F>;
    type Item<'a, 'b>
        = Query<'a, D, F>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        // The filter of the entities predicted joins the query's own at its construction, for
        // a query that writes.
        let state = if need.keeps_predicted_rows() {
            QueryState::<D, F>::predicted_only(need.types())?
        } else {
            QueryState::<D, F>::new(need.types())?
        };
        if need.decl.classes.predicted {
            let shape = &mut need.shape;
            state.shape(&mut |key| shape.push(key));
        }
        let accesses = need.accesses();
        let mut writes = false;
        state.accesses(&mut |key, mode| {
            writes |= mode == AccessMode::Write;
            accesses.push(AccessKey::Component(key), mode);
        });
        let drives = need.claim_blocks();
        if drives {
            need.driver_writes = writes;
        }
        // A query that does not give the blocks is walked whole by each task: one that writes
        // makes the system one task, or each task would write it again (`011-api-publique.md` precision 24 point
        // 12). One that only reads stays shared: it serves the reads by handle.
        if !drives && writes {
            need.single_task();
        }
        Ok(QueryNeed {
            filters_changes: state.filters_changes(),
            state,
            drives,
            blocks: 0,
        })
    }

    fn plan(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        // Only the query that gives the blocks fills the rows per block a parameter asked.
        let (runs, spans) = if state.drives {
            (
                plan.block_runs.as_deref_mut(),
                plan.row_spans.as_deref_mut(),
            )
        } else {
            (None, None)
        };
        let work = state.state.plan_filling(&plan.share.cells, runs, spans)?;
        state.blocks = work.blocks;
        if state.drives {
            plan.work = Some(work);
            plan.query_blocks = Some(work.blocks);
            plan.filters_changes = state.filters_changes;
        }
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        // The first query walks the blocks of the task; another, all its blocks (it serves
        // reads by handle).
        let blocks = if state.drives {
            ctx.blocks.clone()
        } else {
            0..state.blocks
        };
        let mut query = ctx.share.query(
            &state.state,
            QueryRun {
                version: ctx.version,
                since: ctx.since,
                blocks,
            },
        )?;
        // Only the query that gives the blocks says the rows of its block, and is narrowed to
        // the window of its node.
        if state.drives {
            if let Some(rows) = ctx.rows {
                query.say_rows_in(rows);
            }
            if let Some(cut) = ctx.cut {
                query.cut_rows(cut);
            }
        }
        Ok(query)
    }
}

impl<'w, T: Resource> SystemNeed for ResourceRead<'w, T> {
    type State = ResourceKey;
    type Item<'a, 'b>
        = ResourceRead<'a, T>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = need.types().resources().key_or_unknown::<T>()?;
        need.accesses()
            .push(AccessKey::Resource(key), AccessMode::Read);
        if T::DECL.changes_every_step {
            need.accesses().changes_every_step();
        }
        Ok(key)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        ctx.share.resource_read_at::<T>(*state)
    }
}

/// The state of a `SettingsRead`: the declaration of its set, and its defaults, for a world that
/// holds no copy of it.
pub struct SettingsNeed<S> {
    set: &'static SettingSetDecl,
    defaults: S,
}

impl<'w, S: SettingSetValue + Default> SystemNeed for SettingsRead<'w, S> {
    type State = SettingsNeed<S>;
    type Item<'a, 'b>
        = SettingsRead<'a, S>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let defaults = S::default();
        let set = defaults.decl();
        need.accesses().reads_settings(set);
        Ok(SettingsNeed { set, defaults })
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        ctx.share.cells.read_settings(state.set, &state.defaults)
    }
}

impl<'w, T: Resource> SystemNeed for ResourceWrite<'w, T> {
    type State = ResourceKey;
    type Item<'a, 'b>
        = ResourceWrite<'a, T>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = need.types().resources().key_or_unknown::<T>()?;
        need.accesses()
            .push(AccessKey::Resource(key), AccessMode::Write);
        need.single_task();
        Ok(key)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        ctx.share.resource_write_at::<T>(*state, ctx.version)
    }
}

/// The state of an inbox: its reader, made when the world is prepared for the graph
/// (`World::prepare_systems`), with the graph it was made for, and what a run keeps of it,
/// shared with the node: given back if the run is dropped.
pub struct InboxNeed {
    kept: Arc<KeptReader>,
}

/// What an inbox keeps of its reader when a run takes it: its cursor, with the version of
/// that run, so that a run dropped (alone, or in a step abandoned) gives it back at once
/// (`011-api-publique.md` precision 24 points 15 to 17); its losses are never given back. Written by the one task
/// of the run, read out of a run: at an abandon, or when a run alone failed.
#[derive(Debug)]
pub(crate) struct KeptReader {
    /// The reader of the inbox, set by the first preparation of its graph.
    pub(crate) reader: OnceLock<(GraphSlot, EventReaderId)>,
    /// The version of the run that took the reader; `u64::MAX` when there is nothing to give
    /// back.
    version: AtomicU64,
    /// The cursor of the reader before that run.
    cursor: AtomicU64,
}

impl KeptReader {
    /// What an inbox keeps: no reader, nothing yet.
    fn new() -> Self {
        Self {
            reader: OnceLock::new(),
            version: AtomicU64::new(u64::MAX),
            cursor: AtomicU64::new(0),
        }
    }

    /// The run of version `version` takes the reader, at `cursor`.
    fn keep(&self, version: u64, cursor: u64) {
        self.cursor.store(cursor, Ordering::Relaxed);
        self.version.store(version, Ordering::Release);
    }

    /// Gives the reader back its cursor, if the run that took it is in `step`: once, out of a
    /// run.
    pub(crate) fn give_back(&self, step: VersionRange, events: &EventCells) {
        if !step.contains(WorldVersion(self.version.load(Ordering::Acquire))) {
            return;
        }
        self.version.store(u64::MAX, Ordering::Release);
        if let Some(&(_, reader)) = self.reader.get() {
            let given = events.give_back_reader(reader, self.cursor.load(Ordering::Relaxed));
            // Out of a run, no one holds the ring to write it.
            debug_assert!(given.is_ok(), "a ring of events held at an abandon");
        }
    }
}

/// The key of the event `E`: `UnknownType` when no module declared it.
fn event_key<E: Event>(types: &FrozenTypes) -> Result<EventKey, EcsError> {
    types.events().key_of::<E>().ok_or(EcsError::UnknownType)
}

impl<'w, E: Event> SystemNeed for EventInbox<'w, E> {
    type State = InboxNeed;
    type Item<'a, 'b>
        = EventInbox<'a, E>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = event_key::<E>(need.types())?;
        need.accesses()
            .push(AccessKey::Event(key), AccessMode::Read);
        need.single_task();
        let kept = Arc::new(KeptReader::new());
        need.readers.push(ReaderRequest {
            event: key,
            rank: need.rank(),
            name: need.system(),
            kept: Arc::clone(&kept),
        });
        Ok(InboxNeed { kept })
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let &(_, reader) = state.kept.reader.get().ok_or(EcsError::NodeNotBound)?;
        let inbox = ctx.share.event_inbox::<E>(reader)?;
        // Read with the borrow the inbox already holds: nothing more borrowed per run.
        if let Some(cursor) = inbox.cursor() {
            state.kept.keep(ctx.version.0, cursor);
        }
        Ok(inbox)
    }
}

impl<'x, 'y, E: Event> SystemNeed for EventOutbox<'x, 'y, E> {
    /// The key of `E`, found once at the construction: the node is refused on types of
    /// another freeze, so it holds for every run.
    type State = EventKey;
    type Item<'a, 'b>
        = EventOutbox<'a, 'b, E>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = event_key::<E>(need.types())?;
        need.accesses()
            .push(AccessKey::Event(key), AccessMode::Write);
        need.accesses()
            .push(AccessKey::Structural, AccessMode::Write);
        Ok(key)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(EventOutbox::<E>::declared(ctx.take_writer()?, *state))
    }
}

impl<'x, 'y> SystemNeed for &'x mut DeferredWriter<'y> {
    type State = ();
    type Item<'a, 'b>
        = &'a mut DeferredWriter<'b>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let accesses = need.accesses();
        accesses.push(AccessKey::Structural, AccessMode::Write);
        // Unlike an outbox, it may create and destroy entities and change their types.
        accesses.changes_structure();
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        ctx.take_writer().map(|writer| &mut *writer)
    }
}

impl<'w> SystemNeed for Random<'w> {
    type State = ();
    type Item<'a, 'b>
        = Random<'a>
    where
        'b: 'a;

    fn build(_need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        _state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(ctx.share.random())
    }
}

/// The step at which a system asks to be called back (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6): its plan
/// gives no block before it, unless a type it reads moved. A step is a step of the track the
/// world plays (`StepTime::tick`), given at each step it opens: a track that slept over some
/// steps opens the next with its own number, and a deadline among the steps skipped is due at
/// once. A system run alone reads the step of the last step its track opened. A run that does
/// not ask again has no deadline; a run left by a panic gives back the one it had; the earliest
/// asked in a run holds. A step and a duration asked in one run are both kept, and the system runs
/// at the first of the two that comes.
pub struct WakeAt<'w> {
    cell: &'w DeadlineCell,
    versions: &'w RunVersions,
    now: TickIndex,
}

impl WakeAt<'_> {
    /// The step of the track now.
    pub fn now(&self) -> TickIndex {
        self.now
    }

    /// The instant of simulated time the step of the track starts at, in every step mode; 0 for a
    /// world no track ever stepped. Read here, it keeps nothing awake, unlike the clock of the
    /// steps, whose readers run at each step: a system that moves something for a while asks its
    /// next step (`after(1)`) while it moves, and lets its track sleep after.
    pub fn start(&self) -> SimInstant {
        self.versions.instant_of(self.now).unwrap_or(SimInstant(0))
    }

    /// Calls the system back at the step `tick`, whatever the rate or the step mode after.
    pub fn at(&mut self, tick: TickIndex) {
        self.cell.ask_tick(tick);
    }

    /// Calls the system back `ticks` steps from now. A count of steps changes its meaning with
    /// the rate: a duration (`after_duration`) does not.
    pub fn after(&mut self, ticks: u32) {
        self.at(TickIndex(self.now.0.saturating_add(u64::from(ticks))));
    }

    /// Calls the system back `duration_ns` nanoseconds of simulated time from the start of this
    /// step: at the first step that starts at or after that instant, never before the next
    /// step, in every step mode. The instant is kept until the system is called back. At a
    /// fixed step it is reached by the step it falls on, found in integers by the anchor of the
    /// rate in force (`t3dd_base::first_tick_from`: the same step at every replay; the duration
    /// of n steps is `after(n)`, the same duration is the same instant at every rate), and found
    /// again when the rate or the step mode changes, so that the call back is never late. At a
    /// variable step, whose steps are known only as they come, each step compares its own
    /// instant with it. A world no track ever stepped knows no rate: the next step, so that the
    /// call back is never missed. An instant past 2⁶⁴ − 1 ns (585 years) is never reached, and
    /// nothing is kept for it.
    pub fn after_duration(&mut self, duration_ns: u64) {
        if let Some(start) = self.versions.variable_start(self.now) {
            self.cell
                .ask_instant(wait_end(start, duration_ns), StepMode::Variable);
            return;
        }
        match self.versions.anchor() {
            Some(anchor) => {
                let at = wait_end(tick_start(anchor, self.now), duration_ns);
                self.cell.ask_instant(at, StepMode::Fixed(anchor));
            }
            None => self.at(TickIndex(self.now.0.saturating_add(1))),
        }
    }
}

/// How the world reaches the instants of the deadlines now: by the step each falls on, from the
/// anchor of a fixed step; or by the instant of each step, under a variable step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StepMode {
    /// A fixed step, its instants given by this anchor.
    Fixed(RateAnchor),
    /// A variable step.
    Variable,
}

/// Fixed (structure): no deadline, a word of a cell of deadline that asked nothing: a step and
/// an instant no track reaches.
const NO_DEADLINE: u64 = u64::MAX;

/// Fixed (structure): the due step of a cell whose instant is compared with the instant of each
/// step, under a variable step. Step 0, which every track has reached, so that a plan compares
/// the due step alone with the step now, one read, and looks at the step and the instant asked
/// only once that step is reached. A step asked at 0 reads the same way, and is due.
const COMPARE_INSTANT: u64 = 0;

/// The cell of the deadline of a system, shared by its node, its parameter and the queue of the
/// deadlines of its graph, each in its word: the step asked (`at`, `after`); the instant asked
/// (`after_duration`); and the step due, the one word a plan and `World::next_deadline` read at
/// a fixed step: the earlier of the step asked and of the step the instant falls on, or
/// `COMPARE_INSTANT` while an instant is compared under a variable step. `NO_DEADLINE` for none.
/// And four flags, out of the words: whether its system is switched off (`off`), and whether it is
/// suspended after a panic (`suspended`), so that nothing waits for it while either holds;
/// whether the words are the step a gate shut by a cadence
/// reopens at (`reopen`), found under the anchor and the step mode of the world, so found again
/// when either changes; and whether its node waits for its gate in a world no track stepped
/// yet, which has no anchor to make a step of the reopening (`held`), seen by
/// `World::next_deadline` as the next step. Aligned on `DEADLINE_CELL_ALIGN_BYTES`, its words
/// never straddle two lines of cache.
#[derive(Debug)]
#[repr(align(32))]
pub struct DeadlineCell {
    due: AtomicU64,
    tick: AtomicU64,
    instant: AtomicU64,
    held: AtomicBool,
    reopen: AtomicBool,
    off: AtomicBool,
    suspended: AtomicBool,
}

/// Fixed (structure): the alignment of `DeadlineCell`, in bytes: the least power of two that
/// holds its three words of 8 bytes and its four flags. A block of a power of two of bytes,
/// aligned on its size, lies within one line of cache of any size from it up; every line of
/// cache known is at least this long. The shared block of the cell of a system that asks to be called back takes
/// 64 bytes: its two counts, then the cell on its own alignment.
const DEADLINE_CELL_ALIGN_BYTES: usize = 32;

// The attribute above cannot name the constant: the two must agree, and the words must fit.
const _: () = assert!(
    core::mem::align_of::<DeadlineCell>() == DEADLINE_CELL_ALIGN_BYTES
        && core::mem::size_of::<DeadlineCell>() <= DEADLINE_CELL_ALIGN_BYTES,
    "a cell of deadline is aligned on DEADLINE_CELL_ALIGN_BYTES and holds within it"
);

/// What a cell of deadline holds, read at once: its three words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DeadlineWords {
    due: u64,
    tick: u64,
    instant: u64,
}

impl DeadlineWords {
    /// No deadline.
    pub(crate) const NONE: Self = Self {
        due: NO_DEADLINE,
        tick: NO_DEADLINE,
        instant: NO_DEADLINE,
    };

    /// Due at the next step, whatever the step mode: the step asked and the due step at
    /// `COMPARE_INSTANT`, step 0, which every track has passed, so that the next plan finds it
    /// reached; no instant.
    const DUE_NEXT: Self = Self {
        due: COMPARE_INSTANT,
        tick: COMPARE_INSTANT,
        instant: NO_DEADLINE,
    };

    /// The earliest of each word: the first of the two deadlines that comes.
    #[must_use]
    pub(crate) fn min(self, other: Self) -> Self {
        Self {
            due: self.due.min(other.due),
            tick: self.tick.min(other.tick),
            instant: self.instant.min(other.instant),
        }
    }

    /// Whether they are reached at the step `now`, which the world holds.
    pub(crate) fn reached(self, now: TickIndex, versions: &RunVersions) -> bool {
        reached(self.due, now, versions, || (self.tick, self.instant))
    }
}

/// Whether a deadline whose due step is `due` is reached at the step `now`: the due step is
/// compared alone, and only `COMPARE_INSTANT` reads the step and the instant asked (`asked`),
/// the step compared as a number, the instant with the instant of the step now. A world that
/// knows no instant calls back. The one place the words of a deadline are compared.
fn reached(
    due: u64,
    now: TickIndex,
    versions: &RunVersions,
    asked: impl FnOnce() -> (u64, u64),
) -> bool {
    if due > now.0 {
        return false;
    }
    if due != COMPARE_INSTANT {
        return true;
    }
    let (tick, instant) = asked();
    tick <= now.0
        || (instant != NO_DEADLINE
            && versions
                .instant_of(now)
                .is_none_or(|start| start.0 >= instant))
}

/// The instant a wait of `duration_ns` from `start` ends at: one nanosecond after it at least,
/// so that a deadline is never the step it is asked at; 2⁶⁴ − 1 ns at most.
fn wait_end(start: SimInstant, duration_ns: u64) -> SimInstant {
    SimInstant(start.0.saturating_add(duration_ns.max(1)))
}

impl DeadlineCell {
    /// A cell that holds no deadline.
    pub(crate) fn new() -> Self {
        Self {
            due: AtomicU64::new(NO_DEADLINE),
            tick: AtomicU64::new(NO_DEADLINE),
            instant: AtomicU64::new(NO_DEADLINE),
            held: AtomicBool::new(false),
            reopen: AtomicBool::new(false),
            off: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
        }
    }

    /// Its system is switched off (`off`) or on again: its words are kept, so that a system
    /// switched on finds its deadline where it left it, due at once when its step has passed.
    /// One store, out of a step or at its first node, when no task of it runs.
    pub(crate) fn set_off(&self, off: bool) {
        self.off.store(off, Ordering::Release);
    }

    /// Its system is suspended after a panic (`suspended`) or runs again: its words are kept, as
    /// for a switch. One store, at the last node of a step, when no task of it runs.
    pub(crate) fn set_suspended(&self, suspended: bool) {
        self.suspended.store(suspended, Ordering::Release);
    }

    /// Whether its system does not run, switched off or suspended: nothing waits for its
    /// deadline. Two reads.
    pub(crate) fn is_stopped(&self) -> bool {
        self.off.load(Ordering::Acquire) || self.suspended.load(Ordering::Acquire)
    }

    /// Its node waits for its gate in a world without an anchor (`held`), or no longer does:
    /// one store, made by the plan of the node alone.
    pub(crate) fn set_held(&self, held: bool) {
        self.held.store(held, Ordering::Release);
    }

    /// Its words are the step a gate shut by a cadence reopens at (`reopen`), or no longer
    /// are: one store, made by the plan of the node, or as a step abandoned or a run that
    /// panicked gives its words back.
    pub(crate) fn set_reopen(&self, reopen: bool) {
        self.reopen.store(reopen, Ordering::Release);
    }

    /// Whether its words are the step a gate shut by a cadence reopens at. One read.
    pub(crate) fn reopens(&self) -> bool {
        self.reopen.load(Ordering::Acquire)
    }

    /// It holds no deadline and neither flag of its gate, as the plan of its node leaves it: five
    /// stores. Whether its system is switched off or suspended stays.
    pub(crate) fn clear(&self) {
        self.store(DeadlineWords::NONE);
        self.set_held(false);
        self.set_reopen(false);
    }

    /// What it holds: three reads of one cell.
    pub(crate) fn load(&self) -> DeadlineWords {
        DeadlineWords {
            due: self.due.load(Ordering::Acquire),
            tick: self.tick.load(Ordering::Acquire),
            instant: self.instant.load(Ordering::Acquire),
        }
    }

    /// It holds `words` now.
    pub(crate) fn store(&self, words: DeadlineWords) {
        self.due.store(words.due, Ordering::Release);
        self.tick.store(words.tick, Ordering::Release);
        self.instant.store(words.instant, Ordering::Release);
    }

    /// It holds the earliest of what it holds and of `words`, each in its word.
    pub(crate) fn keep_earliest(&self, words: DeadlineWords) {
        self.tick.fetch_min(words.tick, Ordering::AcqRel);
        self.instant.fetch_min(words.instant, Ordering::AcqRel);
        self.due.fetch_min(words.due, Ordering::AcqRel);
    }

    /// A run asks the step `tick`: kept as a step, whatever the rate or the step mode after.
    pub(crate) fn ask_tick(&self, tick: TickIndex) {
        self.tick.fetch_min(tick.0, Ordering::AcqRel);
        self.due.fetch_min(tick.0, Ordering::AcqRel);
    }

    /// A run asks the instant `at`, reached in the step mode `mode`: kept as an instant, its
    /// due step the one it falls on at a fixed step, or compared under a variable step. An
    /// instant no track reaches keeps nothing.
    pub(crate) fn ask_instant(&self, at: SimInstant, mode: StepMode) {
        if at.0 == NO_DEADLINE {
            return;
        }
        self.instant.fetch_min(at.0, Ordering::AcqRel);
        self.due
            .fetch_min(due_of_instant(at, mode), Ordering::AcqRel);
    }

    /// The gate of its node, shut by a cadence past its deadline, reopens at the first step
    /// that ends at or after `at`: kept as the deadline the end of the step reads, never before
    /// `next`. At a fixed step, that step itself — the one that holds the nanosecond before
    /// `at`, one division —; at a variable one, the instant, compared at each step; both marked
    /// `reopen`, found again when the anchor or the step mode changes (`settle`). In a world no
    /// track stepped yet, the next step (`held`). Made by the plan of the node alone.
    pub(crate) fn ask_reopen(&self, at: SimInstant, next: TickIndex, mode: Option<StepMode>) {
        match mode {
            Some(StepMode::Fixed(anchor)) => {
                let ends_there = tick_at(anchor, SimInstant(at.0.saturating_sub(1)));
                self.ask_tick(TickIndex(ends_there.0.max(next.0)));
            }
            Some(StepMode::Variable) => self.ask_instant(at, StepMode::Variable),
            None => {}
        }
        self.set_held(mode.is_none());
        self.set_reopen(mode.is_some());
    }

    /// Whether its deadline is reached at the step `now`, which the world holds: at a fixed
    /// step, one read (the due step).
    pub(crate) fn reached(&self, now: TickIndex, versions: &RunVersions) -> bool {
        reached(self.due.load(Ordering::Acquire), now, versions, || {
            (
                self.tick.load(Ordering::Acquire),
                self.instant.load(Ordering::Acquire),
            )
        })
    }

    /// The step it asked (`at`, `after`), or the step a gate shut by a cadence reopens at, at a
    /// fixed step; `next` while its node waits for its gate in a world without an anchor
    /// (`held`): a deadline counted in steps, which a track at a variable step reaches only by
    /// playing them. `None` for an instant alone. Two reads.
    pub(crate) fn asked_step(&self, next: TickIndex) -> Option<TickIndex> {
        if self.held.load(Ordering::Acquire) {
            return Some(next);
        }
        match self.tick.load(Ordering::Acquire) {
            NO_DEADLINE => None,
            tick => Some(TickIndex(tick)),
        }
    }

    /// The instant it asked (`after_duration`), if it asked one. One read.
    pub(crate) fn asked_instant(&self) -> Option<SimInstant> {
        match self.instant.load(Ordering::Acquire) {
            NO_DEADLINE => None,
            instant => Some(SimInstant(instant)),
        }
    }

    /// The first step its node may run at to call back: `next` while it waits for its gate in a
    /// world without an anchor (`held`), which has no step for the reopening; otherwise
    /// `earliest_tick`, the step a gate shut by a cadence reopens at included. A deadline a gate
    /// shut without a reopening keeps waits in its node, out of the cell: nothing. What
    /// `World::next_deadline` reads: two reads.
    pub(crate) fn earliest_call(&self, next: TickIndex) -> Option<TickIndex> {
        if self.held.load(Ordering::Acquire) {
            return Some(next);
        }
        self.earliest_tick(next)
    }

    /// The first step it may call back at, if it asked one: its due step; the step `next` while
    /// an instant is compared (the step it falls on is known only when that step comes). One
    /// read.
    pub(crate) fn earliest_tick(&self, next: TickIndex) -> Option<TickIndex> {
        match self.due.load(Ordering::Acquire) {
            NO_DEADLINE => None,
            COMPARE_INSTANT => Some(next),
            due => Some(TickIndex(due)),
        }
    }

    /// The step it asked to be called back at, if it is known: its due step, as `earliest_tick`
    /// reads it; the step asked alone while an instant is compared, whose step is known only
    /// when it comes.
    pub(crate) fn tick(&self) -> Option<TickIndex> {
        match self.earliest_tick(TickIndex(COMPARE_INSTANT))? {
            TickIndex(COMPARE_INSTANT) => Some(self.tick.load(Ordering::Acquire))
                .filter(|&tick| tick != NO_DEADLINE)
                .map(TickIndex),
            due => Some(due),
        }
    }

    /// Its due step found again for the step mode `mode`, after a change of the anchor or of
    /// the step mode: the instant read first, and only a cell that holds one written. A cell
    /// that holds the step a gate shut by a cadence reopens at (`reopen`), found under the
    /// anchor or the mode before, is due at the next step: its node finds it reached, its gate
    /// shut, and asks the reopening again under the new anchor, never a period late. Out of a
    /// step, or as one opens, when no task of it runs.
    pub(crate) fn settle(&self, mode: StepMode) {
        if self.reopens() {
            self.store(DeadlineWords::DUE_NEXT);
            return;
        }
        let instant = self.instant.load(Ordering::Acquire);
        if instant == NO_DEADLINE {
            return;
        }
        let due = due_of_instant(SimInstant(instant), mode).min(self.tick.load(Ordering::Acquire));
        self.due.store(due, Ordering::Release);
    }
}

/// The due step of the instant `at` in the step mode `mode`: the first step that starts at or
/// after it, at a fixed step; `COMPARE_INSTANT` under a variable step.
fn due_of_instant(at: SimInstant, mode: StepMode) -> u64 {
    match mode {
        StepMode::Fixed(anchor) => first_tick_from(anchor, at).0,
        StepMode::Variable => COMPARE_INSTANT,
    }
}

impl<'w> SystemNeed for WakeAt<'w> {
    type State = Arc<DeadlineCell>;
    type Item<'a, 'b>
        = WakeAt<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let cell = need
            .deadline
            .get_or_insert_with(|| Arc::new(DeadlineCell::new()));
        let cell = Arc::clone(cell);
        need.accesses().has_deadline();
        Ok(cell)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let versions = &ctx.share.cells.run_versions;
        Ok(WakeAt {
            cell: state,
            versions,
            now: versions.tick(),
        })
    }
}

/// The rows of `T` added since the last run of the system (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, `011-api-publique.md` precision 20 point 18):
/// read in the log of the structure, never in the marks — a component added to
/// an entity, or an entity created with it. A reaction.
pub struct RowsAdded<'w, T> {
    share: &'w StorageShare,
    key: ComponentKey,
    since: WorldVersion,
    found: &'w AtomicRefCell<Vec<(u32, EntityHandle)>>,
    _type: PhantomData<fn() -> T>,
}

/// The state of `RowsAdded`: the key of its type, and the room where a read gathers the
/// entities found, kept from one run to the next so that a read allocates nothing once it has
/// grown.
pub struct RowsAddedNeed {
    key: ComponentKey,
    found: AtomicRefCell<Vec<(u32, EntityHandle)>>,
}

impl<T> RowsAdded<'_, T> {
    /// Calls `f` once with each entity that gained a row of `T` since the last run and still
    /// has it, in the order of its first record in the log (an entity created, then given `T`,
    /// or given `T` twice, is given once); returns the gap when the log lost records the system
    /// had not read (it then walks its rows again).
    ///
    /// # Errors
    ///
    /// `Busy` while the log or the table of the entities is being written.
    pub fn for_each(
        &self,
        mut f: impl FnMut(EntityHandle),
    ) -> Result<Option<crate::change::VersionRange>, EcsError> {
        let cells = &self.share.cells;
        let entities = cells.entities()?;
        let archetypes = cells.archetypes.shared()?;
        let mut found = self.found.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        found.clear();
        let key = self.key;
        let mut at = 0_u32;
        let read = self.share.log_since(self.since, &mut |_, record| {
            let added = match record.kind() {
                StructureKind::Add => record.key() == Some(key),
                StructureKind::Create => true,
                _ => false,
            };
            if !added {
                return;
            }
            let entity = record.entity();
            let has = entities
                .locate(entity)
                .ok()
                .and_then(|location| archetypes.get(location.archetype).ok())
                .is_some_and(|archetype| {
                    crate::entity::world::has_type(cells, entity, archetype, key).unwrap_or(false)
                });
            if has {
                found.push((at, entity));
                at = at.saturating_add(1);
            }
        })?;
        // Each entity once, at its first record, in the order of the log.
        found.sort_unstable_by_key(|&(at, entity)| (entity, at));
        found.dedup_by_key(|&mut (_, entity)| entity);
        found.sort_unstable_by_key(|&(at, _)| at);
        for &(_, entity) in found.iter() {
            f(entity);
        }
        Ok(read.gap)
    }
}

impl<'w, T: Component> SystemNeed for RowsAdded<'w, T> {
    type State = RowsAddedNeed;
    type Item<'a, 'b>
        = RowsAdded<'a, T>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = need.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
        // Its own access: it wakes the system, reads no value of `T`, and contradicts no
        // query that writes `T` (`011-api-publique.md` precision 24 point 12).
        need.accesses()
            .push(AccessKey::Added(key), AccessMode::Read);
        // The log is read whole by each task that takes it: one task, so that each row added
        // is given once.
        need.single_task();
        Ok(RowsAddedNeed {
            key,
            found: AtomicRefCell::new(Vec::new()),
        })
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(RowsAdded {
            share: ctx.share,
            key: state.key,
            since: ctx.since,
            found: &state.found,
            _type: PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The due step of the cell of the test: past the step of a world no track stepped.
    const DUE: u64 = 5;

    /// At a fixed step, a plan and `World::next_deadline` read the due step of a cell alone: a
    /// cell whose step and instant asked would be reached, but whose due step is not, waits.
    #[test]
    fn a_plan_under_a_fixed_step_reads_the_step_alone() {
        // Step 0, no anchor: an instant compared would be reached.
        let versions = RunVersions::new();
        let now = versions.tick();
        let cell = DeadlineCell::new();
        cell.store(DeadlineWords {
            due: DUE,
            tick: now.0,
            instant: 0,
        });
        assert!(!cell.reached(now, &versions));
        assert_eq!(
            cell.earliest_tick(TickIndex(now.0 + 1)),
            Some(TickIndex(DUE))
        );
        assert_eq!(cell.tick(), Some(TickIndex(DUE)));
    }

    /// The next step of the test, and the step a cell that compares an instant asked.
    const NEXT: u64 = 2;

    /// While an instant is compared, the earliest step of a cell is the next step, and the step
    /// it asked to be called back at is the step asked alone, or none.
    #[test]
    fn a_cell_that_compares_an_instant_gives_the_step_it_asked() {
        let cell = DeadlineCell::new();
        assert_eq!(cell.earliest_tick(TickIndex(NEXT)), None);
        assert_eq!(cell.tick(), None);
        cell.store(DeadlineWords {
            due: COMPARE_INSTANT,
            tick: NO_DEADLINE,
            instant: 1,
        });
        assert_eq!(cell.earliest_tick(TickIndex(NEXT)), Some(TickIndex(NEXT)));
        assert_eq!(cell.tick(), None);
        cell.ask_tick(TickIndex(DUE));
        assert_eq!(cell.earliest_tick(TickIndex(NEXT)), Some(TickIndex(NEXT)));
        assert_eq!(cell.tick(), Some(TickIndex(DUE)));
    }
}
