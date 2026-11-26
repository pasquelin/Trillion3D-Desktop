//! The declaration of a system (docs/design/ecs.md §3.9): static, written by `#[system]`, and
//! what building it gives — its accesses, its activation, and its node for the scheduler.

use t3dd_base::ModuleName;
use t3dd_tasks::{NodeKind, NodeOrigin, NodeRank, NodeSpec};

use crate::entity::world::WorldId;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::stage::access::AccessList;
use crate::stage::node::{EventReaders, StageNode, WriterCell};

/// A constraint of order, by the stable name of a system or the name of a set of systems: the
/// compiler of the graph resolves it to the place of the other node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SystemOrder {
    /// This system runs after that one.
    After(&'static str),
    /// This system runs before that one.
    Before(&'static str),
}

/// The name of a phase of the step: the names and their meaning are the template's
/// (`frame.md`), never this crate's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PhaseName(pub &'static str);

/// How a system is woken (docs/design/ecs.md §3.6), drawn from what it declares.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Activation {
    /// Its plan gives no block when no type, resource or event it reads moved since its last
    /// run (one read per type). A system that reads nothing runs once.
    OnChange,
    /// It reads a resource that changes at each step (the clock): it runs at each step.
    EveryStep,
    /// It asks to be called back at a step (`WakeAt`): no block before it, unless a type it
    /// reads moved.
    AtDeadline,
    /// Declared: it runs at each pass, and keeps its track awake.
    Always,
}

/// The declaration of a system, written by `#[system]`.
#[derive(Clone, Copy, Debug)]
pub struct SystemDecl {
    /// Its stable name, `module.system`.
    pub name: &'static str,
    /// The module that owns it.
    pub module: &'static str,
    /// Builds it for one world and one place of a graph: its parameters, its accesses, its
    /// node. Out of a frame, without the world.
    pub build: fn(&SystemSetup<'_>) -> Result<BuiltSystem, EcsError>,
    /// Whether it needs the world in exclusive mode: a barrier in the graph.
    pub exclusive: bool,
    /// Whether it is declared to run at each pass (`always`).
    pub always: bool,
    /// Its constraints of order.
    pub order: &'static [SystemOrder],
    /// The phase it runs in; `None`: the one the template gives the systems by default.
    pub phase: Option<PhaseName>,
}

impl SystemDecl {
    /// Builds the system (`build`).
    pub fn build_for(&self, setup: &SystemSetup<'_>) -> Result<BuiltSystem, EcsError> {
        (self.build)(setup)
    }
}

/// What the building of a system is told: the world its graph is compiled for, the types of
/// that world, and the place the node will take in the graph — its rank, which the compiler of
/// the graph knows before it pushes the node (docs/design/ecs.md amendment 24 point 3).
#[derive(Clone, Copy, Debug)]
pub struct SystemSetup<'a> {
    /// The world the graph is compiled for.
    pub world: WorldId,
    /// The types of that world.
    pub types: &'a FrozenTypes,
    /// The rank of the node in its graph: the writer of a system that records deferred changes
    /// is the one of (graph, rank), its records in the order of `SystemId(rank)`.
    pub rank: NodeRank,
}

impl<'a> SystemSetup<'a> {
    /// The setup of a node of rank `rank` of a graph of `world`, of types `types`.
    pub const fn new(world: WorldId, types: &'a FrozenTypes, rank: NodeRank) -> Self {
        Self { world, types, rank }
    }
}

/// A system built for one place of one graph: its accesses, its activation, and its node.
pub struct BuiltSystem {
    /// Its stable name.
    pub name: &'static str,
    /// The module that owns it.
    pub module: &'static str,
    /// Its rank in its graph.
    pub rank: NodeRank,
    /// What it reads and writes.
    pub accesses: AccessList,
    /// How it is woken.
    pub activation: Activation,
    pub(crate) node: StageNode,
    pub(crate) readers: EventReaders,
    /// The world and the stamp of the types it was built for: a graph of another refuses it.
    pub(crate) world: WorldId,
    pub(crate) stamp: u64,
    /// The writer of its deferred changes, for a system that records them.
    pub(crate) writer: Option<WriterCell>,
}

impl BuiltSystem {
    /// Whether it is an exclusive node.
    pub fn is_exclusive(&self) -> bool {
        matches!(self.node, StageNode::Exclusive(_))
    }

    /// The step it asked to be called back at, if it has `WakeAt` and asked: the least of
    /// these over a graph is what the end of the step reads (`GraphSystems::next_deadline`).
    pub fn deadline(&self) -> Option<u64> {
        match &self.node {
            StageNode::Parallel(node) => node.deadline(),
            StageNode::Exclusive(_) => None,
        }
    }

    /// Its node, for the scheduler.
    pub fn into_node_kind(self) -> NodeKind {
        self.node.into_kind()
    }

    /// The spec of its node: its name, its module, what it reads and writes, a system by its
    /// origin. Its constraints of order and its band are the compiler's of the graph.
    pub fn into_node_spec(self) -> NodeSpec {
        let access = self.accesses.to_access_set();
        let name = self.name;
        let module = ModuleName(self.module);
        let mut spec = NodeSpec::new(name, module, self.into_node_kind());
        spec.access = access;
        spec.origin = NodeOrigin::System;
        spec
    }
}

impl core::fmt::Debug for BuiltSystem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BuiltSystem")
            .field("name", &self.name)
            .field("rank", &self.rank)
            .field("activation", &self.activation)
            .field("accesses", &self.accesses)
            .finish()
    }
}
