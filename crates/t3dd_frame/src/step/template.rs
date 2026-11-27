//! The template of the step and its assembly (`docs/design/frame.md` §3.7, amendment 10 point
//! 36): the phases in their order, the template's own nodes, the systems of each phase built
//! at their rank, the points of application, and the systems the graph holds
//! (`GraphSystems`), kept with the compiled graph and given to `World::prepare_systems` before
//! the graph is bound. Off the frame: it allocates.

use t3dd_base::{EngineError, HasErrorCode, ModuleName, MonotonicClock, TrackId, message};
use t3dd_ecs::change::NodeSet;
use t3dd_ecs::{
    ApplyPoint, GraphSystems, SystemDecl, SystemOrder, SystemSetup, World, apply_nodes,
};
use t3dd_tasks::{
    BoundGraph, CompiledGraph, ExclusiveTask, GraphSpec, ModulePresence, NodeKind, NodeOrigin,
    NodeRank, NodeSpec, OrderConstraint, Scheduler,
};

use super::balance::BalanceNode;
use super::boundary::BoundaryNode;
use super::errors;
use super::on_world::OnWorld;
use super::phase::PhaseName;
use super::variant::{SideNodes, StepVariant};
use crate::clock::SimClock;
use crate::conductor::TrackHook;
use crate::family::{Families, FamilySteps, FrameFamilySettings, unknown_family};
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
/// Fixed (format): the name of node 10, the closing node.
const BALANCE_NODE: &str = "frame.step.balance";

/// Fixed (structure): the phases whose systems the template places, in their order: every
/// phase but the boundary, which holds the template's node 1 alone.
const SYSTEM_PHASES: [PhaseName; 4] = [
    PhaseName::Simulate,
    PhaseName::React,
    PhaseName::Publish,
    PhaseName::Send,
];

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
#[derive(Default)]
pub struct StepTemplate {
    variant: StepVariant,
    families: Families,
    quota_weight: f64,
}

impl StepTemplate {
    /// The template in the variant `variant`, without family.
    pub fn new(variant: StepVariant) -> Self {
        Self {
            variant,
            families: Families::new(),
            quota_weight: FrameFamilySettings::default().quota_weight,
        }
    }

    /// The same template, with the families `families` and their settings `settings`.
    #[must_use]
    pub fn with_families(self, families: Families, settings: &FrameFamilySettings) -> Self {
        Self {
            families,
            quota_weight: settings.quota_weight,
            ..self
        }
    }

    /// The ordinary template.
    pub fn ordinary() -> Self {
        Self::new(StepVariant::ordinary())
    }

    /// Assembles the graph of a step of `world` with `systems`: node 1, the systems of each
    /// phase at their rank, the points of application after `simulate` and after `react`, the
    /// nodes of the variant beside the publication, node 10. Without the world in a step:
    /// the world gives its identity and its types only.
    ///
    /// # Errors
    ///
    /// A system declared in a phase the template does not have (`frame.unknown_phase`), in a
    /// family no module declared (`frame.family_unknown`), a cycle in the constraints of order
    /// of a phase (`frame.order_cycle`), a system that cannot be built for this world (the
    /// code of the world).
    pub fn assemble(self, world: &World, systems: &[StepSystem]) -> Result<StepGraph, FrameError> {
        let id = world.id();
        let types = world.types();
        let StepVariant {
            actions,
            side_nodes: SideNodes(mut side_nodes),
            sleep_decided: _,
            publish: _,
        } = self.variant;
        let families = self.families;
        let mut spec = GraphSpec::new(STEP_GRAPH_NAME, Vec::new());
        let mut gathered = GraphSystems::new(id, types);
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
        }
        for phase in SYSTEM_PHASES {
            let ordered = order_of(phase, systems)?;
            place_phase(
                &mut spec,
                &mut gathered,
                world,
                &ordered,
                systems,
                &families,
            )?;
            match phase {
                PhaseName::Simulate => append_point(&mut spec, world, ApplyPoint::AfterSimulate),
                PhaseName::React => append_point(&mut spec, world, ApplyPoint::AfterReact),
                PhaseName::Publish => spec.nodes.append(&mut side_nodes),
                PhaseName::Boundary | PhaseName::Send => {}
            }
        }
        // Node 10 takes the last rank: the graph's only sink, exclusive, so its final node.
        let count = u32::try_from(spec.nodes.len().saturating_add(1)).unwrap_or(u32::MAX);
        let mut executed = NodeSet::for_graph(STEP_GRAPH, count);
        for rank in 0..count {
            executed.insert(NodeRank(rank));
        }
        spec.nodes.push(template_node(
            BALANCE_NODE,
            Box::new(BalanceNode { executed }),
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
            quota_weight: self.quota_weight,
        })
    }
}

/// A node of the template, exclusive.
fn template_node(name: &'static str, task: Box<dyn ExclusiveTask>) -> NodeSpec {
    let mut node = NodeSpec::new(name, FRAME_MODULE, NodeKind::Exclusive(task));
    node.origin = NodeOrigin::Template;
    node
}

/// Appends the nodes of the point of application `point`: its two exclusive nodes run on the
/// world of the lot.
fn append_point(spec: &mut GraphSpec, world: &World, point: ApplyPoint) {
    let mut nodes = apply_nodes(world.id(), world.types(), point);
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

/// Places the systems of a phase, `ordered`, at their ranks: a family of several passes per
/// step at the place of its first member, pass by pass — every node of a pass before those of
/// the next, each after every node of the pass before (amendment 10 point 36).
fn place_phase(
    spec: &mut GraphSpec,
    gathered: &mut GraphSystems,
    world: &World,
    ordered: &[&StepSystem],
    systems: &[StepSystem],
    families: &Families,
) -> Result<(), FrameError> {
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
            place_system(spec, gathered, world, system, systems, 0, &[])?;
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
                if let Some(at) =
                    place_system(spec, gathered, world, member, systems, pass, &before)?
                {
                    this.push(at);
                }
            }
            before = this;
        }
    }
    Ok(())
}

/// Builds `system` for its pass `pass` at the next rank of `spec` and places its node, after
/// the nodes at `after`; the place of its node, `None` when the graph leaves it out.
fn place_system(
    spec: &mut GraphSpec,
    gathered: &mut GraphSystems,
    world: &World,
    system: &StepSystem,
    systems: &[StepSystem],
    pass: u32,
    after: &[usize],
) -> Result<Option<usize>, FrameError> {
    let rank = NodeRank(u32::try_from(spec.nodes.len()).unwrap_or(u32::MAX));
    // Built for the mode of authority of the world: a world whose authority is elsewhere
    // leaves out the systems of the authority, and refuses a graph built for another mode.
    let setup = SystemSetup::new(world.id(), world.types(), rank)
        .with_pass(pass)
        .with_authority(world.authority_check());
    let built = system
        .decl
        .build_for(&setup)
        .map_err(|error| errors::of_code(error.code(), system.decl.name))?;
    gathered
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
    let placed_at = |name: &str| spec.nodes.iter().position(|placed| placed.name == name);
    for constraint in system.decl.order {
        if let SystemOrder::After(other) = *constraint
            && let Some(at) = placed_at(other)
        {
            node.order.push(OrderConstraint::After(at));
        }
    }
    for other in systems {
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
    let at = spec.nodes.len();
    spec.nodes.push(node);
    Ok(Some(at))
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

/// The graph of a step, assembled: its spec, the systems it holds, and their families.
pub struct StepGraph {
    spec: GraphSpec,
    systems: GraphSystems,
    families: Families,
    quota_weight: f64,
}

impl StepGraph {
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
            quota_weight: self.quota_weight,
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
    quota_weight: f64,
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
            && let Err(error) = world.insert_resource(FamilySteps::new(
                &self.families,
                self.quota_weight,
                self.clock,
            ))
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
            quota_weight,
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
                    quota_weight,
                    clock,
                },
            })),
        }
    }
}
