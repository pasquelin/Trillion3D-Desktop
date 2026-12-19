//! The nodes this design gives to the graph of a step (docs/design/ecs.md §3.8, form R1):
//! for each point of application, the node of plan (exclusive: a barrier), one node per store
//! of columns (parallel: each takes its own store), and the node "entities and log"
//! (exclusive). And the nodes of the step `trim` of the service batch (S5), one per store.
//! They are compiled without the world, for its identity. The node of plan and the nodes of
//! store and of trim are bound: each takes its share of the storage at the binding. The node
//! "entities and log" binds to nothing. An exclusive node receives the world as the owned
//! input of its run.
//!
//! Without a scheduler (a test, a tool), `World::write_queued_now` plays the same nodes, one
//! after the other, on the calling thread: the result is the same as in the graph.

use core::any::Any;
use core::ops::Range;
use core::sync::atomic::Ordering;

use t3dd_tasks::{
    AccessKey, AccessSet, BindError, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphSpec,
    NodeKind, NodeOrigin, NodeSpec, PlanInput, RunInput, TaskContext, TaskFault, WorkPlan,
};

use crate::change::WorldVersion;
use crate::deferred::AuthorityCheck;
use crate::deferred::plan::ApplyReport;
use crate::entity::world::{StorageBinding, StorageShare, World, WorldId};
use crate::registry::ComponentKey;
use crate::registry::error::{EcsError, codes};
use crate::registry::frozen::FrozenTypes;

/// A point of application in the graph of a step: after the systems of `simulate`, or after
/// the reactions of `react` (`frame.md` §3.7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ApplyPoint {
    /// After the systems of the phase `simulate`.
    AfterSimulate,
    /// After the reactions of the phase `react`.
    AfterReact,
}

impl ApplyPoint {
    /// The names of the nodes of this point: plan, store, entities and log.
    const fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::AfterSimulate => (
                "ecs.apply.simulate.plan",
                "ecs.apply.simulate.store",
                "ecs.apply.simulate.entities",
            ),
            Self::AfterReact => (
                "ecs.apply.react.plan",
                "ecs.apply.react.store",
                "ecs.apply.react.entities",
            ),
        }
    }
}

/// The nodes of one point of application, in their order: the plan, one node per store of
/// columns, then the entities and the log.
pub struct ApplyNodes {
    /// The node of plan (exclusive).
    pub plan: NodeSpec,
    /// The nodes of the stores (parallel), one per type with a column.
    pub stores: Vec<NodeSpec>,
    /// The node "entities and log" (exclusive).
    pub entities: NodeSpec,
}

impl ApplyNodes {
    /// Appends the nodes to `spec` in their order: the two exclusive nodes are barriers, so
    /// that every node of store runs after the plan and before the entities and the log.
    /// Returns the places of the nodes in `spec`.
    pub fn append_to(self, spec: &mut GraphSpec) -> Range<usize> {
        let start = spec.nodes.len();
        spec.nodes.push(self.plan);
        spec.nodes.extend(self.stores);
        spec.nodes.push(self.entities);
        start..spec.nodes.len()
    }
}

/// The access key of the store of `key` for the scheduler: the number of the key of type.
fn store_access(key: ComponentKey) -> AccessKey {
    AccessKey(u32::from(key.raw()))
}

/// The nodes of the point of application `point` of the world `world`, of the types `types`,
/// in a graph built for the mode of authority `authority`: compiled without the world. The node
/// of plan compares that mode with the one of the world at the binding, so that a graph built
/// for another mode is refused even when it runs no system (`ecs.bind_wrong_value`); each node
/// keeps the number of the freeze of `types`, so that a graph built for other types is refused
/// at its binding, before any share is taken (`ecs.types_changed`).
pub fn apply_nodes(
    world: WorldId,
    types: &FrozenTypes,
    point: ApplyPoint,
    authority: AuthorityCheck,
) -> ApplyNodes {
    let (plan, store, entities) = point.names();
    let stamp = types.stamp();
    let mut plan_node = NodeSpec::new(
        plan,
        crate::MODULE_NAME,
        NodeKind::Exclusive(Box::new(PlanNode {
            world,
            authority,
            stamp,
            share: None,
        })),
    );
    plan_node.origin = NodeOrigin::Template;
    let stores = store_nodes(types, store, |key| {
        NodeKind::Parallel(Box::new(StoreNode {
            world,
            stamp,
            key,
            share: None,
        }))
    });
    let mut entities_node = NodeSpec::new(
        entities,
        crate::MODULE_NAME,
        NodeKind::Exclusive(Box::new(EntitiesNode { world })),
    );
    entities_node.origin = NodeOrigin::Template;
    ApplyNodes {
        plan: plan_node,
        stores,
        entities: entities_node,
    }
}

/// The nodes of the step `trim` (S5) of the service batch of the world `world`: one parallel
/// node per store of columns, which gives back the emptied chunks of its store past the
/// reserve (`ecs.chunk.spare_per_column`), by its share, when a trim is asked
/// (`World::set_trim_requested`). The bytes they give back are summed in the world, read after
/// the run by `World::take_trimmed_by_nodes`; each node counts its store once ended, and the
/// trim of the world after them (`World::trim_after_store_nodes`) walks none of their stores
/// again when every store was ended.
pub struct TrimNodes {
    /// The nodes, one per store.
    pub stores: Vec<NodeSpec>,
}

impl TrimNodes {
    /// Takes the nodes, to append them to a graph.
    pub fn take_nodes(&mut self) -> Vec<NodeSpec> {
        core::mem::take(&mut self.stores)
    }
}

/// The nodes of the step `trim` of the world `world`, of the types `types`: compiled without
/// the world, refused at their binding for other types (`ecs.types_changed`). Each takes a
/// share of upkeep: bound, they leave the mode of authority of the world free to change.
pub fn trim_nodes(world: WorldId, types: &FrozenTypes) -> TrimNodes {
    let stamp = types.stamp();
    let stores = store_nodes(types, "ecs.trim.store", |key| {
        NodeKind::Parallel(Box::new(TrimNode {
            world,
            stamp,
            key,
            share: None,
        }))
    });
    TrimNodes { stores }
}

/// One node named `name` per store of columns of `types`, each writing its own store only:
/// the task `make` gives for its key.
fn store_nodes(
    types: &FrozenTypes,
    name: &'static str,
    make: impl Fn(ComponentKey) -> NodeKind,
) -> Vec<NodeSpec> {
    types
        .keys()
        .filter(|key| types.decl(*key).is_ok_and(|decl| decl.has_column()))
        .map(|key| {
            let mut node = NodeSpec::new(name, crate::MODULE_NAME, make(key));
            node.access = AccessSet::new().write(store_access(key));
            node.origin = NodeOrigin::Template;
            node
        })
        .collect()
}

/// The world of the owned input of a run, checked against the world the node was compiled
/// for, then entered inside a step at the version of the node: its own (the base of the step
/// plus its rank).
fn entered_world<'a>(
    input: &'a mut dyn RunInput,
    world: WorldId,
    ctx: &TaskContext<'_>,
) -> Result<&'a mut World, TaskFault> {
    let found = input
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or(TaskFault {
            code: codes::NODE_INPUT_NOT_WORLD,
        })?;
    if found.id() != world {
        return Err(TaskFault {
            code: codes::RUN_WRONG_WORLD,
        });
    }
    if found.step().is_some() {
        found
            .enter_node(WorldVersion(ctx.version()))
            .map_err(EcsError::fault)?;
    }
    Ok(found)
}

/// The share of a node of store or of trim, taken by `take` from the binding of its world:
/// refused, before any share is taken, for another world (`ecs.bind_wrong_value`), then for
/// the types of another freeze than `stamp` (`ecs.types_changed`), whose store would be
/// another one. A node of store takes a share of its graph (`StorageBinding::share`), a node
/// of trim a share of upkeep (`StorageBinding::upkeep_share`).
fn bind_share(
    binding: &mut dyn Any,
    world: WorldId,
    stamp: u64,
    take: fn(&mut StorageBinding) -> StorageShare,
) -> Result<StorageShare, BindError> {
    Ok(take(StorageBinding::for_node(binding, world, stamp)?))
}

/// The node of plan.
struct PlanNode {
    world: WorldId,
    /// The mode of authority the graph was built for: a binding of a world of another mode is
    /// refused.
    authority: AuthorityCheck,
    /// The number of the freeze of the types the graph was built for: a binding of a world
    /// whose types took new keys since is refused.
    stamp: u64,
    /// The share it takes at the binding, as the nodes of store and of trim (the node "entities
    /// and log" takes none, binding to nothing): the world knows a graph is bound to it, even
    /// one without any node of store nor system (docs/design/ecs.md amendment 25 point 31 (d)).
    share: Option<StorageShare>,
}

impl ExclusiveTask for PlanNode {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let world = entered_world(input, self.world, ctx)?;
        world.plan_application().map_err(EcsError::fault)?;
        Ok(ExclusiveOutcome::Continue)
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        // The comparisons of the graph with its binding, before the share is taken: the world,
        // its mode of authority, then its types.
        let binding =
            StorageBinding::bind_exclusive(binding, self.world, self.authority, self.stamp)?;
        self.share = Some(binding.share());
        Ok(())
    }
}

/// The node "entities and log".
struct EntitiesNode {
    world: WorldId,
}

impl ExclusiveTask for EntitiesNode {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let world = entered_world(input, self.world, ctx)?;
        world.finish_application().map_err(EcsError::fault)?;
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The node of one store: replays the steps the plan left it, in exclusive mode on its
/// store, in parallel with the other stores. A plan of one block whose cost is its count of
/// steps; none when it has none.
struct StoreNode {
    world: WorldId,
    /// The number of the freeze of the types `key` is of.
    stamp: u64,
    key: ComponentKey,
    share: Option<StorageShare>,
}

impl FrameTask for StoreNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        let steps = self
            .share
            .as_ref()
            .map_or(0, |share| share.cells.store_steps(self.key));
        WorkPlan {
            blocks: u32::from(steps > 0),
            rows: Some(steps),
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        let share = self.share.as_ref().ok_or(TaskFault {
            code: codes::NODE_NOT_BOUND,
        })?;
        share.cells.replay_store(self.key).map_err(EcsError::fault)
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        self.share = Some(bind_share(
            binding,
            self.world,
            self.stamp,
            StorageBinding::share,
        )?);
        Ok(())
    }
}

/// The node of the step `trim` of one store.
struct TrimNode {
    world: WorldId,
    /// The number of the freeze of the types `key` is of.
    stamp: u64,
    key: ComponentKey,
    share: Option<StorageShare>,
}

impl TrimNode {
    /// Whether the store has anything to give back. Without a trim asked, nothing, and no
    /// archetype walked: one read. Where memory never returns to the system, nothing: a chunk
    /// given back would be made again by a later step, and the trim of the world after these
    /// nodes (`World::trim_after_store_nodes`) walks the columns itself and gives back what
    /// passes the budget of the memory. Asked, a store with nothing past the reserve is ended
    /// by this plan, and counted so (`Stores::note_node_trim`).
    fn has_work(&self) -> bool {
        self.share.as_ref().is_some_and(|share| {
            // The request, raised by the conductor before it launches the lot, then the two
            // values of the rules a share reads, written by the world at the boundary: the
            // launch of the lot orders these writes before the reads.
            let cells = &share.cells;
            if !cells.store_nodes_trim() {
                return false;
            }
            let spare = cells
                .stores
                .has_spare(self.key, cells.spare_per_column.load(Ordering::Relaxed))
                // A store that cannot be read now is planned: its run says why.
                .unwrap_or(true);
            if !spare {
                cells.stores.note_node_trim();
            }
            spare
        })
    }
}

impl FrameTask for TrimNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: u32::from(self.has_work()),
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        let share = self.share.as_ref().ok_or(TaskFault {
            code: codes::NODE_NOT_BOUND,
        })?;
        let keep = share.cells.spare_per_column.load(Ordering::Relaxed);
        let given = share
            .cells
            .stores
            .trim_store(self.key, keep)
            .map_err(EcsError::fault)?;
        share
            .cells
            .trimmed_by_nodes
            .fetch_add(given, Ordering::Relaxed);
        // The store given back to the end: the trim of node S5 needs not walk it again.
        share.cells.stores.note_node_trim();
        Ok(())
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        self.share = Some(bind_share(
            binding,
            self.world,
            self.stamp,
            StorageBinding::upkeep_share,
        )?);
        Ok(())
    }
}

/// A world is the owned input of the runs of its graphs: an exclusive node receives it.
impl RunInput for World {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn step_mark(&self) -> u64 {
        self.version().0
    }
}

impl World {
    /// What the nodes of the step `trim` gave back since the last call, in bytes: read after
    /// their run, set back to zero.
    pub fn take_trimmed_by_nodes(&mut self) -> u64 {
        self.cells.trimmed_by_nodes.swap(0, Ordering::AcqRel)
    }

    /// Asks the nodes of the step `trim` to give back what their stores hold past the reserve
    /// (`true`), or lets the request down (`false`): the conductor raises it when it launches a
    /// lot of service that trims, with the nodes made present, and lets it down when that lot
    /// comes back or is refused, out of any step (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md,
    /// A37.1 and A37.3). Without it, their plan walks nothing; with it, the trim of node S5 leaves
    /// the stores of columns to them once each node ended its store
    /// (`World::trim_after_store_nodes`).
    ///
    /// Raised or let down, it forgets the stores the nodes ended before: only the nodes run
    /// under this request tell the trim of node S5 that the columns are given back.
    pub fn set_trim_requested(&mut self, requested: bool) {
        self.cells
            .trim_requested
            .store(requested, Ordering::Relaxed);
        self.cells.stores.forget_node_trims();
    }

    /// The three nodes of a point of application, one after the other, on this thread: what a
    /// system run alone and a tool call, with the same result as in the graph.
    ///
    /// An application a failed call left unfinished (a store read elsewhere) is ended first.
    /// Its report and the new one are added; when the call ends in an error, what it applied
    /// all the same is read by `last_apply_report`.
    pub fn write_queued_now(&mut self) -> Result<ApplyReport, EcsError> {
        self.apply.last = ApplyReport::default();
        let left = self.end_application(false)?;
        let planned = self.plan_application();
        let ended = self.end_application(false);
        let done = left.merged(ended.as_ref().copied().unwrap_or_default());
        self.apply.last = done;
        planned?;
        ended.map(|_| done)
    }

    /// What the last call of `write_queued_now` applied, the applications it ended included:
    /// also after a call that ended in an error (a plan stopped on its way), whose report is
    /// otherwise lost.
    pub fn last_apply_report(&self) -> &ApplyReport {
        &self.apply.last
    }
}
