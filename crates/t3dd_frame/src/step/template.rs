//! The template of the step and its assembly (`docs/design/frame.md` §3.7, amendment 10 point
//! 36): the phases in their order, the template's own nodes, the systems of each phase built
//! at their rank, the points of application, and the systems the graph holds
//! (`GraphSystems`), kept with the compiled graph and given to `World::prepare_systems` before
//! the graph is bound. Off the frame: it allocates. The graph is compiled without the world
//! (`StepTarget`): the identity of a world (reserved for a track being born), its frozen types
//! and its mode of authority.

use t3dd_base::{EngineError, HasErrorCode, ModuleName, MonotonicClock, TrackId, message};
use t3dd_ecs::change::NodeSet;
use t3dd_ecs::{
    ApplyPoint, AuthorityCheck, FrozenTypes, GraphSystems, SystemDecl, SystemOrder, SystemSetup,
    World, WorldId, apply_nodes,
};
use t3dd_tasks::{
    BoundGraph, CompiledGraph, ExclusiveTask, GraphSpec, ModulePresence, NodeKind, NodeOrigin,
    NodeRank, NodeSpec, OrderConstraint, Scheduler,
};

use super::balance::ClosingNode;
use super::boundary::BoundaryNode;
use super::errors;
use super::on_world::OnWorld;
use super::phase::PhaseName;
use super::variant::{SideNodes, StepVariant};
use crate::clock::SimClock;
use crate::conductor::TrackHook;
use crate::family::{Families, FamilyNodes, FamilySteps, unknown_family};
use crate::track::FrameError;

/// Fixed (structure): the graph of the steps among the graphs a world prepares
/// (`t3dd_ecs::GraphSlot`): its write summary reads the tables kept for it. The first slot is
/// the low-level declarations' own.
pub const STEP_GRAPH: t3dd_ecs::GraphSlot = t3dd_ecs::GraphSlot(1);

/// Fixed (format): the module of the template's own nodes, of the step and of the service.
pub(crate) const FRAME_MODULE: ModuleName = ModuleName("frame");

/// Fixed (format): the name of the graph of a step, as `task.graph.list` shows it.
const STEP_GRAPH_NAME: &str = "frame.step";

/// Fixed (format): the name of node 1, the boundary and the clock.
const BOUNDARY_NODE: &str = "frame.step.boundary";
/// Fixed (format): the name of node 10, which closes the step.
const CLOSING_NODE: &str = "frame.step.close";

/// Fixed (structure): the phases whose systems the template places, in their order: every
/// phase but the boundary, which holds the template's node 1 alone.
const SYSTEM_PHASES: [PhaseName; 4] = [
    PhaseName::Simulate,
    PhaseName::React,
    PhaseName::Publish,
    PhaseName::Send,
];

/// What the graph of a step is compiled for, without the world: its identity (reserved for a
/// track being born, `ReservedWorldId::id`), its frozen types, and its mode of authority.
#[derive(Clone, Copy)]
pub struct StepTarget<'a> {
    /// The identity of the world.
    pub world: WorldId,
    /// Its frozen types.
    pub types: &'a FrozenTypes,
    /// Its mode of authority: a world whose authority is elsewhere leaves out the systems of
    /// the authority, and refuses a graph built for another mode.
    pub authority: AuthorityCheck,
}

impl<'a> StepTarget<'a> {
    /// The target of a world that runs.
    pub fn of(world: &'a World) -> Self {
        Self {
            world: world.id(),
            types: world.types(),
            authority: world.authority_check(),
        }
    }
}

/// A system of the step, and the flag of presence of its module: a node of a module absent
/// ends on the spot, plans nothing and takes no access.
#[derive(Clone)]
pub struct StepSystem {
    /// The declaration of the system.
    pub decl: &'static SystemDecl,
    /// The flag of presence of its module, given by the host of the modules; `None`: a system
    /// of the core of the engine.
    pub presence: Option<ModulePresence>,
}

/// The template of the step, with the variant it is compiled in and the families its systems
/// may be members of.
pub struct StepTemplate {
    variant: StepVariant,
    families: Families,
}

impl StepTemplate {
    /// The template in the variant `variant`, without family.
    pub fn new(variant: StepVariant) -> Self {
        Self {
            variant,
            families: Families::new(),
        }
    }

    /// The same template, with the families `families`.
    #[must_use]
    pub fn with_families(self, families: Families) -> Self {
        Self { families, ..self }
    }

    /// The ordinary template: the ordinary variant, without family.
    pub fn ordinary() -> Self {
        Self::new(StepVariant::default())
    }

    /// Assembles the graph of a step of `target` with `systems`: node 1, the systems of each
    /// phase at their rank, the points of application after `simulate` and after `react`, the
    /// systems of `publish` and the nodes of the variant beside them, the systems of `send`,
    /// node 10. The publication of the template (node 9, its block outputs) and the exchange of
    /// its cases against the lanes of the slot at node 10 are frame-L4's: their place is after
    /// the systems of `publish` and at node 10. The rules of the classes are checked over the
    /// graph here (`GraphSystems::check`).
    ///
    /// # Errors
    ///
    /// A system declared in a phase the template does not have (`frame.unknown_phase`), in a
    /// family no module declared (`frame.family_unknown`), constraints of order that make a
    /// cycle or that cannot hold across the phases (`frame.order_cycle`), a graph past the
    /// ranks of a graph (`task.graph_too_large`), a system that cannot be built for the target
    /// or a graph that breaks the rules of the classes (the code of the world).
    pub fn assemble(
        self,
        target: &StepTarget<'_>,
        systems: &[StepSystem],
    ) -> Result<StepGraph, FrameError> {
        let id = target.world;
        let StepVariant {
            actions,
            side_nodes: SideNodes(mut side_nodes),
            sleep_decided: _,
            publish: _,
        } = self.variant;
        let families = self.families;
        let mut layout = vec![FamilyNodes::default(); families.len()];
        let mut later_passes: Vec<u32> = Vec::new();
        let mut spec = GraphSpec::new(STEP_GRAPH_NAME, Vec::new());
        let mut gathered = GraphSystems::new(id, target.types);
        // Node 1 takes the first rank; its task is made once the count of nodes is known.
        spec.nodes.push(NodeSpec::new(
            BOUNDARY_NODE,
            FRAME_MODULE,
            NodeKind::Milestone,
        ));
        for system in systems {
            if PhaseName::of_system(system.decl.phase).is_none() {
                let phase = system.decl.phase.map_or("", |phase| phase.0);
                return Err(errors::unknown_phase(system.decl.name, phase));
            }
            if let Some(family) = system.decl.family
                && families.get(family).is_none()
            {
                return Err(unknown_family(system.decl.name, family));
            }
            check_across_phases(system, systems)?;
        }
        for phase in SYSTEM_PHASES {
            let ordered = order_of(phase, systems)?;
            let mut placing = Placing {
                spec: &mut spec,
                gathered: &mut gathered,
                target,
                systems,
                families: &families,
                layout: &mut layout,
                later_passes: &mut later_passes,
            };
            placing.phase(&ordered)?;
            match phase {
                PhaseName::Simulate => append_point(&mut spec, target, ApplyPoint::AfterSimulate),
                PhaseName::React => append_point(&mut spec, target, ApplyPoint::AfterReact),
                // The systems of `publish` are placed; the publication of the template goes
                // after them (frame-L4), then the nodes of the variant.
                PhaseName::Publish => spec.nodes.append(&mut side_nodes),
                PhaseName::Boundary | PhaseName::Send => {}
            }
        }
        // A graph that breaks the rules of the classes is refused here, never at each service.
        gathered
            .check()
            .map_err(|error| errors::of_code(error.code(), "the rules of the classes"))?;
        // Node 10 takes the last rank: the graph's only sink, exclusive, so its final node.
        let count = rank_of(spec.nodes.len().saturating_add(1))?;
        // Every node that may write, made once: a later pass of a family of sub-steps writes
        // the types of its first pass, which are read once (amendment 12 point 61).
        let mut executed = NodeSet::for_graph(STEP_GRAPH, count);
        for rank in 0..count {
            if !later_passes.contains(&rank) {
                executed.insert(NodeRank(rank));
            }
        }
        let written = executed.clone();
        spec.nodes.push(template_node(
            CLOSING_NODE,
            Box::new(ClosingNode { executed }),
        ));
        if let Some(first) = spec.nodes.first_mut() {
            *first = template_node(
                BOUNDARY_NODE,
                Box::new(BoundaryNode {
                    world: id,
                    actions,
                    families: !families.is_empty(),
                    nodes: count,
                }),
            );
        }
        Ok(StepGraph {
            spec,
            systems: gathered,
            families,
            layout,
            written,
        })
    }
}

/// A node of the template, exclusive.
fn template_node(name: &'static str, task: Box<dyn ExclusiveTask>) -> NodeSpec {
    let mut node = NodeSpec::new(name, FRAME_MODULE, NodeKind::Exclusive(task));
    node.origin = NodeOrigin::Template;
    node
}

/// The rank of the node at `place`: refused past the ranks of a graph, never brought back.
fn rank_of(place: usize) -> Result<u32, FrameError> {
    u32::try_from(place).map_err(|_| {
        errors::of_code(
            t3dd_tasks::graph_codes::GRAPH_TOO_LARGE,
            "the count of the nodes",
        )
    })
}

/// Refuses a constraint of order of `system` with a system of another phase that the order of
/// the phases contradicts: after a system of a later phase, or before one of an earlier phase.
/// A constraint on a system the graph does not hold binds nothing.
fn check_across_phases(system: &StepSystem, systems: &[StepSystem]) -> Result<(), FrameError> {
    let phase = PhaseName::of_system(system.decl.phase);
    for constraint in system.decl.order {
        let (other, must_follow) = match *constraint {
            SystemOrder::After(other) => (other, true),
            SystemOrder::Before(other) => (other, false),
        };
        let Some(other) = systems.iter().find(|placed| placed.decl.name == other) else {
            continue;
        };
        let other_phase = PhaseName::of_system(other.decl.phase);
        let holds = if must_follow {
            other_phase <= phase
        } else {
            other_phase >= phase
        };
        if !holds {
            return Err(errors::order_cycle(system.decl.name));
        }
    }
    Ok(())
}

/// Appends the nodes of the point of application `point`: its two exclusive nodes run on the
/// world of the lot.
fn append_point(spec: &mut GraphSpec, target: &StepTarget<'_>, point: ApplyPoint) {
    let mut nodes = apply_nodes(target.world, target.types, point);
    on_world(&mut nodes.plan);
    on_world(&mut nodes.entities);
    nodes.append_to(spec);
}

/// An exclusive node of the world, made to run on the world of the lot.
fn on_world(node: &mut NodeSpec) {
    let kind = core::mem::replace(&mut node.kind, NodeKind::Milestone);
    node.kind = match kind {
        NodeKind::Exclusive(task) => NodeKind::Exclusive(Box::new(OnWorld(task))),
        other => other,
    };
}

/// What the placing of the systems of a step holds: the graph, its systems, the target, the
/// families and where their nodes are.
struct Placing<'p, 't> {
    spec: &'p mut GraphSpec,
    gathered: &'p mut GraphSystems,
    target: &'p StepTarget<'t>,
    systems: &'p [StepSystem],
    families: &'p Families,
    layout: &'p mut [FamilyNodes],
    later_passes: &'p mut Vec<u32>,
}

impl Placing<'_, '_> {
    /// Places the systems of a phase, `ordered`, at their ranks: a family of several passes per
    /// step at the place of its first member, pass by pass — every node of a pass before those
    /// of the next, each after every node of the pass before (amendment 10 point 36).
    fn phase(&mut self, ordered: &[&StepSystem]) -> Result<(), FrameError> {
        let families = self.families;
        let passes_of = |system: &StepSystem| {
            system
                .decl
                .family
                .and_then(|name| families.get(name))
                .map_or(1, |family| family.cadence.passes())
        };
        let mut done: Vec<&'static str> = Vec::new();
        for system in ordered {
            let passes = passes_of(system);
            let Some(family) = system.decl.family.filter(|_| passes > 1) else {
                self.system(system, 0, &[])?;
                continue;
            };
            if done.contains(&family) {
                continue;
            }
            done.push(family);
            let mut before: Vec<usize> = Vec::new();
            for pass in 0..passes {
                let mut this = Vec::new();
                for member in ordered
                    .iter()
                    .filter(|member| member.decl.family == Some(family))
                {
                    if let Some(at) = self.system(member, pass, &before)? {
                        this.push(at);
                    }
                }
                before = this;
            }
        }
        Ok(())
    }

    /// Builds `system` for its pass `pass` at the next rank of the graph and places its node,
    /// after the nodes at `after`; the place of its node, `None` when the graph leaves it out.
    fn system(
        &mut self,
        system: &StepSystem,
        pass: u32,
        after: &[usize],
    ) -> Result<Option<usize>, FrameError> {
        let at = self.spec.nodes.len();
        let rank = NodeRank(rank_of(at)?);
        let setup = SystemSetup::new(self.target.world, self.target.types, rank)
            .with_pass(pass)
            .with_authority(self.target.authority);
        let built = system
            .decl
            .build_for(&setup)
            .map_err(|error| errors::of_code(error.code(), system.decl.name))?;
        self.gathered
            .add(rank, system.decl, &built)
            .map_err(|error| errors::of_code(error.code(), system.decl.name))?;
        if built.left_out() {
            return Ok(None);
        }
        let exclusive = built.is_exclusive();
        let mut node = built.into_node_spec();
        if exclusive {
            on_world(&mut node);
        }
        node.presence.clone_from(&system.presence);
        // Its constraints with the systems placed before it, all edges forward: after those it
        // follows, and after those that must run before it.
        let spec = &*self.spec;
        let placed_at = |name: &str| spec.nodes.iter().position(|placed| placed.name == name);
        for constraint in system.decl.order {
            if let SystemOrder::After(other) = *constraint
                && let Some(at) = placed_at(other)
            {
                node.order.push(OrderConstraint::After(at));
            }
        }
        for other in self.systems {
            let precedes = other
                .decl
                .order
                .contains(&SystemOrder::Before(system.decl.name));
            if precedes && let Some(at) = placed_at(other.decl.name) {
                node.order.push(OrderConstraint::After(at));
            }
        }
        node.order
            .extend(after.iter().map(|&at| OrderConstraint::After(at)));
        if let Some(family) = system.decl.family
            && let Some(place) = self.families.position(family)
            && let Some(nodes) = self.layout.get_mut(place)
        {
            nodes.ranks.push(rank.0);
            if pass == 0 {
                nodes.members = nodes.members.saturating_add(1);
            }
        }
        if pass > 0 {
            self.later_passes.push(rank.0);
        }
        self.spec.nodes.push(node);
        Ok(Some(at))
    }
}

/// The systems of `phase`, in the order their constraints and their declaration give: a
/// system after every system of the phase it must follow, ties broken by the order of the
/// declarations. A constraint on a system the phase does not hold binds nothing.
fn order_of(phase: PhaseName, systems: &[StepSystem]) -> Result<Vec<&StepSystem>, FrameError> {
    let members: Vec<&StepSystem> = systems
        .iter()
        .filter(|system| PhaseName::of_system(system.decl.phase) == Some(phase))
        .collect();
    let count = members.len();
    let at = |name: &str| members.iter().position(|member| member.decl.name == name);
    // `before[b]` holds the members `b` runs after.
    let mut before: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (place, member) in members.iter().enumerate() {
        for constraint in member.decl.order {
            match *constraint {
                SystemOrder::After(other) => {
                    if let Some(other) = at(other) {
                        before[place].push(other);
                    }
                }
                SystemOrder::Before(other) => {
                    if let Some(other) = at(other) {
                        before[other].push(place);
                    }
                }
            }
        }
    }
    let mut placed = vec![false; count];
    let mut order = Vec::with_capacity(count);
    while order.len() < count {
        let next = (0..count).find(|&candidate| {
            !placed[candidate] && before[candidate].iter().all(|&first| placed[first])
        });
        let Some(next) = next else {
            let stuck = (0..count)
                .find(|&candidate| !placed[candidate])
                .unwrap_or(0);
            return Err(errors::order_cycle(members[stuck].decl.name));
        };
        placed[next] = true;
        order.push(members[next]);
    }
    Ok(order)
}

/// The graph of a step, assembled: its spec, the systems it holds, their families and where
/// the nodes of each family are.
pub struct StepGraph {
    spec: GraphSpec,
    systems: GraphSystems,
    families: Families,
    layout: Vec<FamilyNodes>,
    written: NodeSet,
}

impl StepGraph {
    /// The nodes whose writes node 10 reads to say whether the step wrote: every rank but the
    /// later passes of a family of sub-steps, which write the types of their first pass.
    pub fn written_nodes(&self) -> &NodeSet {
        &self.written
    }

    /// The nodes of the graph, in their ranks.
    pub fn spec(&self) -> &GraphSpec {
        &self.spec
    }

    /// The systems of the graph.
    pub fn systems(&self) -> &GraphSystems {
        &self.systems
    }

    /// Compiles the graph, off the frame, once the hook of its track, when one is placed,
    /// accepted it (`TrackHook::validate_graph`): a graph the hook refuses is never compiled,
    /// nor installed.
    ///
    /// # Errors
    ///
    /// The refusal of the hook; the refusal of the scheduler (a cycle, a graph too large).
    pub fn compile(
        self,
        scheduler: &Scheduler,
        hook: Option<(TrackId, &mut dyn TrackHook)>,
    ) -> Result<CompiledStep, FrameError> {
        if let Some((track, hook)) = hook {
            hook.validate_graph(track, &self.spec)?;
        }
        let graph = scheduler
            .compile_graph(self.spec)
            .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
        Ok(CompiledStep {
            graph,
            systems: self.systems,
            families: self.families,
            layout: self.layout,
            clock: scheduler.clock(),
        })
    }
}

/// The graph of a step, compiled, with the systems it holds: bound in the lot of service of
/// its track (node S6, or S2 for a track being born), out of a step.
pub struct CompiledStep {
    graph: CompiledGraph,
    systems: GraphSystems,
    families: Families,
    layout: Vec<FamilyNodes>,
    clock: MonotonicClock,
}

/// A binding of the graph of a step refused: why, and the compiled graph, to try again at the
/// next service.
pub struct StepBindRefused {
    /// Why.
    pub error: FrameError,
    /// The graph, unchanged.
    pub step: CompiledStep,
}

impl CompiledStep {
    /// The nodes of the graph.
    pub fn node_count(&self) -> u32 {
        self.graph.node_count()
    }

    /// Prepares `world` for the graph (`World::prepare_systems`), then binds it on a binding
    /// of its storage (`World::storage_binding`), which is given back once bound; the clock of
    /// the step is placed in a world that declares it. Out of a step.
    ///
    /// # Errors
    ///
    /// The world refused to be prepared or bound, or a node refused its binding: the graph
    /// comes back with the error.
    pub fn bind(self, world: &mut World) -> Result<BoundGraph, Box<StepBindRefused>> {
        if let Err(error) = world.prepare_systems(STEP_GRAPH, &self.systems) {
            return Err(Box::new(StepBindRefused {
                error: errors::of_code(error.code(), "the world"),
                step: self,
            }));
        }
        if world.types().resources().key_of::<SimClock>().is_some()
            && world.resource::<SimClock>().is_err()
            && let Err(error) = world.insert_resource(SimClock::default())
        {
            return Err(Box::new(StepBindRefused {
                error: errors::of_code(error.code(), "the world"),
                step: self,
            }));
        }
        // The state of the families, made again: the graph may hold others than before.
        if !self.families.is_empty()
            && world.types().resources().key_of::<FamilySteps>().is_some()
            && let Err(error) =
                world.insert_resource(FamilySteps::new(&self.families, &self.layout, self.clock))
        {
            return Err(Box::new(StepBindRefused {
                error: errors::of_code(error.code(), "the world"),
                step: self,
            }));
        }
        let mut binding = match world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => {
                return Err(Box::new(StepBindRefused {
                    error: errors::of_code(error.code(), "the world"),
                    step: self,
                }));
            }
        };
        let Self {
            graph,
            systems,
            families,
            layout,
            clock,
        } = self;
        match graph.bind(&mut binding) {
            Ok(bound) => Ok(bound),
            Err(refused) => Err(Box::new(StepBindRefused {
                error: EngineError::new(
                    refused.error.code,
                    message!("the node {node} refused its binding", node = refused.node;
                             hint = "the graph is bound again at the next service"),
                ),
                step: CompiledStep {
                    graph: refused.graph,
                    systems,
                    families,
                    layout,
                    clock,
                },
            })),
        }
    }
}
