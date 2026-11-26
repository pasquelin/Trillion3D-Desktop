//! The systems of a graph, gathered when it is compiled, and the world prepared for them
//! before the graph is bound (docs/design/ecs.md amendment 24 point 3): a writer per node that
//! records deferred changes, the readers of events its inboxes need, and the tables of the
//! types and resources each node writes, kept per graph, which the step's write summary reads.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_tasks::NodeRank;

use crate::deferred::SystemId;
use crate::entity::world::{World, WorldId};
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::resource::ResourceKey;
use crate::stage::decl::{BuiltSystem, SystemDecl};
use crate::stage::need::NO_DEADLINE;
use crate::stage::node::{ReaderRequest, StageNode};

/// Which graph of a world: the step, the service, the resimulation of a track that predicts…
/// chosen by who binds. A world plays several graphs whose ranks overlap; the tables of the
/// step's write summary are kept per graph.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct GraphSlot(pub u8);

impl GraphSlot {
    /// The graph of a system run alone (`World::run_system_alone`): its own tables.
    pub const ALONE: GraphSlot = GraphSlot(u8::MAX);
}

/// What one node of a graph writes.
struct GraphEntry {
    rank: NodeRank,
    structural: bool,
    components: Vec<ComponentKey>,
    resources: Vec<ResourceKey>,
}

/// The systems of one graph, gathered by its compiler without the world (`add` for each
/// system, `add_node_writes` for each other node that writes), kept with the compiled graph,
/// and given to `World::prepare_systems` before the graph is bound.
pub struct GraphSystems {
    world: WorldId,
    stamp: u64,
    entries: Vec<GraphEntry>,
    readers: Vec<ReaderRequest>,
    deadlines: Vec<Arc<AtomicU64>>,
}

impl GraphSystems {
    /// The systems of a graph of `world`, of the types `types`: none yet.
    pub fn new(world: WorldId, types: &FrozenTypes) -> Self {
        Self {
            world,
            stamp: types.stamp(),
            entries: Vec::new(),
            readers: Vec::new(),
            deadlines: Vec::new(),
        }
    }

    /// The entry of `rank`, made empty when it has none: a second addition for a rank
    /// replaces the first.
    fn entry(&mut self, rank: NodeRank) -> &mut GraphEntry {
        let at = match self.entries.iter().position(|entry| entry.rank == rank) {
            Some(at) => at,
            None => {
                self.entries.push(GraphEntry {
                    rank,
                    structural: false,
                    components: Vec::new(),
                    resources: Vec::new(),
                });
                self.entries.len() - 1
            }
        };
        // Found, or pushed just above.
        &mut self.entries[at]
    }

    /// Adds the system of `decl`, built as `built`, at the rank of its node: what it writes,
    /// whether it records deferred changes, the readers of events and the deadline it needs.
    /// `ecs.bind_wrong_value` for a system built for another world.
    pub fn add(
        &mut self,
        rank: NodeRank,
        decl: &'static SystemDecl,
        built: &BuiltSystem,
    ) -> Result<(), EcsError> {
        if built.rank != rank || built.name != decl.name {
            return Err(EcsError::BindWrongValue);
        }
        let mut components = Vec::new();
        built.accesses.components_written(&mut components);
        let mut resources = Vec::new();
        built.accesses.resources_written(&mut resources);
        let structural = built.accesses.is_structural();
        let entry = self.entry(rank);
        entry.components = components;
        entry.resources = resources;
        entry.structural = structural;
        for request in &built.readers.0 {
            self.readers.push(ReaderRequest {
                event: request.event,
                rank: request.rank,
                name: request.name,
                cell: Arc::clone(&request.cell),
            });
        }
        if let StageNode::Parallel(_) = built.node
            && built.accesses.wants_deadline()
        {
            self.deadlines.push(built.deadline_cell()?);
        }
        Ok(())
    }

    /// Adds what a node of the graph that is not a system writes (an exclusive node of the
    /// template): the types and resources the step's write summary reads for it.
    pub fn add_node_writes(
        &mut self,
        rank: NodeRank,
        components: &[ComponentKey],
        resources: &[ResourceKey],
    ) -> Result<(), EcsError> {
        let entry = self.entry(rank);
        entry.components.clear();
        entry.components.extend_from_slice(components);
        entry.resources.clear();
        entry.resources.extend_from_slice(resources);
        Ok(())
    }

    /// The world the graph is compiled for.
    pub fn world(&self) -> WorldId {
        self.world
    }

    /// The least step a system of the graph asked to be called back at (`WakeAt`), if one
    /// asked: what the end of the step reads.
    pub fn next_deadline(&self) -> Option<u64> {
        self.deadlines
            .iter()
            .map(|cell| cell.load(Ordering::Acquire))
            .filter(|&step| step != NO_DEADLINE)
            .min()
    }
}

impl BuiltSystem {
    /// The cell of the deadline of a parallel system that asks to be called back.
    fn deadline_cell(&self) -> Result<Arc<AtomicU64>, EcsError> {
        match &self.node {
            StageNode::Parallel(node) => node.deadline_cell().ok_or(EcsError::NodeNotBound),
            StageNode::Exclusive(_) => Err(EcsError::NodeNotBound),
        }
    }
}

impl World {
    /// Prepares the world for the graph `graph`, whose systems are `systems`: out of a step,
    /// before `storage_binding()`. A writer per node that records deferred changes
    /// (`SystemId(rank)`); the writers no graph prepared names any more retired; the readers of
    /// events of the inboxes kept by graph and rank (an inbox takes the reader its node had,
    /// its cursor kept), those `graph` no longer names retired, so that a graph compiled again
    /// leaves no dead reader (an inbox of a reader retired reads `ecs.stale`); the tables of
    /// the types and resources each node of `graph` writes replaced. Refused: `StepOpen` in a
    /// step, `BindingOpen` while a binding lives (prepare, then bind), `Busy`, `Full`, and
    /// `ecs.bind_wrong_value` for the systems of another world, or a system prepared for
    /// another graph. Out of a frame: it allocates.
    pub fn prepare_systems(
        &mut self,
        graph: GraphSlot,
        systems: &GraphSystems,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.cells.bindings.load(Ordering::Acquire) > 0 {
            return Err(EcsError::BindingOpen);
        }
        if systems.world != self.id() || systems.stamp != self.cells.types.stamp() {
            return Err(EcsError::BindWrongValue);
        }
        // Every check passed: the tables of the graph are replaced whole.
        self.node_writes.replace_graph(
            graph,
            systems
                .entries
                .iter()
                .map(|entry| (entry.rank, entry.components.as_slice(), entry.structural)),
        )?;
        self.clear_graph_resource_writes(graph);
        for entry in &systems.entries {
            self.declare_graph_resource_writes(graph, entry.rank, &entry.resources)?;
        }
        for entry in systems.entries.iter().filter(|entry| entry.structural) {
            self.add_writer(SystemId(entry.rank))?;
        }
        let names = &self.node_writes;
        let keep = |system: SystemId| names.names_writer(system.0);
        // The borrow of the tables ends with the closure: the writers are retired after.
        let keep_ranks: Vec<NodeRank> = self
            .cells
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .writers
            .iter()
            .map(|writer| writer.system)
            .filter(|&system| keep(system))
            .map(|system| system.0)
            .collect();
        self.retire_writers(|system| keep_ranks.contains(&system.0))?;
        // The readers of the inboxes of `graph` that its systems no longer name are retired,
        // then each inbox takes the reader its node had (its cursor kept) or a new one: a graph
        // compiled again leaves no dead reader.
        let requests = &systems.readers;
        self.cells
            .events
            .retire_graph_readers(graph.0, &|event, rank, name| {
                requests.iter().any(|request| {
                    request.event == event && request.rank.0 == rank && request.name == name
                })
            })?;
        for request in requests {
            let reader = self.cells.events.node_reader(
                request.event,
                request.name,
                graph.0,
                request.rank.0,
            )?;
            // Set once, by the first preparation of the system built: a preparation again
            // finds the same reader, kept above.
            let set = request.cell.get_or_init(|| reader);
            if *set != reader {
                return Err(EcsError::BindWrongValue);
            }
        }
        Ok(())
    }
}
