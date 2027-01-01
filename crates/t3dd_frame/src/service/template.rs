//! The template of the graph of service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8): its nodes in their
//! order, each after the one before, compiled off the frame and bound to the world of its track
//! (node S6, or S2 for a track being born). Compiled for that world (`for_world`), it holds the
//! parallel nodes of the trim of its stores (`trim_nodes`), which take a share of upkeep of the
//! storage: bound, they leave the mode of authority of the world free to change. They carry a
//! flag of presence the conductor sets only for a lot that trims: in any other lot the
//! scheduler ends each on the spot, without a plan nor a task.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, ModuleName, MonotonicClock, TrackId};
use t3dd_command::Registry;
use t3dd_ecs::{World, trim_nodes};
use t3dd_tasks::{
    CompiledGraph, ExclusiveTask, GraphCompiler, GraphSpec, ModulePresence, NodeKind, NodeOrigin,
    NodeSpec, Scheduler,
};

use super::ServiceGraph;
use super::nodes::{
    GroupCheckNode, ServiceAnswers, ServiceEnd, ServiceTrim, SettingsIntake, SettingsPublication,
};
use super::swap::ServiceHookNode;
use crate::conductor::ServiceDemand;
use crate::step::{FRAME_MODULE, StepTarget, errors};
use crate::track::FrameError;

/// Fixed (format): the name of the graph of service, as `task.graph.list` shows it.
const SERVICE_GRAPH_NAME: &str = "frame.service";

/// Fixed (format): the name of the head node, the answers of a lot that follows one that failed.
const ANSWERS_NODE: &str = "frame.service.answers";
/// Fixed (format): the name of node S0, the check of a group.
pub const GROUP_CHECK_NODE: &str = "frame.service.group_check";
/// Fixed (format): the name of node S1, the intake of the settings service.
const INTAKE_NODE: &str = "frame.service.settings_intake";
/// Fixed (format): the name of node S2, the publication of the settings.
const PUBLICATION_NODE: &str = "frame.service.settings_publication";
/// Fixed (format): the name of the node of the hooks of the service lot.
const HOOK_NODE: &str = "frame.service.hooks";
/// Fixed (format): the name of node S5, the trim.
const TRIM_NODE: &str = "frame.service.trim";
/// Fixed (format): the name of node S6, the end of the lot.
const END_NODE: &str = "frame.service.end";

/// What the service lot of the main track reaches besides its input: the registry of the
/// commands the settings service begins and closes its passes with, and its clock
/// (`Registry::clock`), on which node S1 dates the budget of the lot, node S2 gives its end to the
/// global pass, which compares on the same clock, and the hook measures its pauses.
struct MainService {
    commands: Arc<Registry>,
    clock: MonotonicClock,
}

/// Where a node a crate above the frame adds goes in the graph of service.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ServicePlace {
    /// After the hook of the service lot (after the head node, out of the main track) and before
    /// node S5, the trim: the nodes of this place by their rank, the lowest first, then in the order
    /// they were added at an equal rank.
    BeforeTrim(u8),
    /// After node S5 and before node S6, in the order they were added.
    AfterTrim,
}

/// Which graph of service the template compiles, chosen at its compilation as the variant of
/// the graph of steps is
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A17.153).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ServiceVariant {
    /// The graph of any track: no node S0.
    #[default]
    Plain,
    /// The graph of the first track of a group that has a check: node S0 after the head node,
    /// which runs the check in the lot the conductor launches for it.
    CheckedGroup,
}

/// A node added to the template by a crate above the frame.
struct AddedNode {
    place: ServicePlace,
    name: &'static str,
    owner: ModuleName,
    task: Box<dyn ExclusiveTask>,
}

/// A node a crate above the frame lays in the graph of service of every track (`with_nodes`),
/// and the question the conductor asks before it schedules a lot for it. The host holds one,
/// shared by every graph it compiles: the scene projects its documents this way, without the
/// host knowing the scene.
pub trait ServiceNode: Send + Sync {
    /// Its place in the graph.
    fn place(&self) -> ServicePlace;

    /// Its name, as `task.graph.list` shows it.
    fn name(&self) -> &'static str;

    /// The module it belongs to.
    fn owner(&self) -> ModuleName;

    /// Its task in one graph: each graph holds its own.
    fn task(&self) -> Box<dyn ExclusiveTask>;

    /// The reason a lot is asked for when work waits (`pending`).
    fn demand(&self) -> ServiceDemand;

    /// Whether work waits for it on `track`: asked at each cycle the track is home, so an atomic
    /// load, never more.
    fn pending(&self, track: TrackId) -> bool;
}

/// The template of the graph of service of a track.
pub struct ServiceTemplate {
    main: Option<MainService>,
    variant: ServiceVariant,
    added: Vec<AddedNode>,
    /// The parallel nodes of the trim of the stores of the world the graph is compiled for, one
    /// per store (`for_world`); none: the stores are trimmed by node S5 alone.
    stores: Vec<NodeSpec>,
    /// Their flag of presence, absent until the conductor launches a lot that trims.
    trim: Option<ModulePresence>,
}

impl ServiceTemplate {
    /// The graph of service of a track that is not the main one: no node of the settings.
    pub fn track() -> Self {
        Self {
            main: None,
            variant: ServiceVariant::Plain,
            added: Vec::new(),
            stores: Vec::new(),
            trim: None,
        }
    }

    /// The graph of service of the main track, whose lot carries the settings service and the
    /// hook of the service lot: `commands` is the registry of the commands, whose clock the lot
    /// reads (`Registry::clock`): one clock for nodes S1, S2 and the global pass, by
    /// construction.
    pub fn main(commands: Arc<Registry>) -> Self {
        let clock = commands.clock();
        Self {
            main: Some(MainService { commands, clock }),
            variant: ServiceVariant::Plain,
            added: Vec::new(),
            stores: Vec::new(),
            trim: None,
        }
    }

    /// Whether it is the template of the graph of service of the main track.
    pub fn is_main(&self) -> bool {
        self.main.is_some()
    }

    /// The same template, compiled as `variant`: the graph of the first track of a group that
    /// has a check holds node S0, any other none.
    #[must_use]
    pub fn with_variant(mut self, variant: ServiceVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The same template, compiled for the world of `target`: before node S5, one parallel node
    /// per store of columns, which gives back its emptied chunks by its share of upkeep of the
    /// storage (`trim_nodes`). They share a flag of presence (`ServiceGraph::trim`), absent but
    /// in a lot that trims: in any other lot the scheduler ends each on the spot, without a plan
    /// nor a task, and none walks an archetype. The graph is then bound to that world only, on
    /// its types (`ecs.types_changed` for others). A world without a store of columns adds
    /// nothing.
    #[must_use]
    pub fn for_world(mut self, target: &StepTarget<'_>) -> Self {
        let mut stores = trim_nodes(target.world, target.types).take_nodes();
        if stores.is_empty() {
            return self;
        }
        let trim = ModulePresence::new_absent();
        for node in &mut stores {
            node.presence = Some(trim.clone());
        }
        self.stores = stores;
        self.trim = Some(trim);
        self
    }

    /// The same template, with the exclusive node `task`, named `name`, of `owner`, at `place`:
    /// each after the one before it, of origin `Template`, without a flag of presence. A
    /// template without an added node costs nothing more; each node added costs one call per
    /// lot.
    #[must_use]
    pub fn with_node(
        mut self,
        place: ServicePlace,
        name: &'static str,
        owner: ModuleName,
        task: Box<dyn ExclusiveTask>,
    ) -> Self {
        self.added.push(AddedNode {
            place,
            name,
            owner,
            task,
        });
        self
    }

    /// The same template with each node of `nodes` at its place (`with_node`).
    #[must_use]
    pub fn with_nodes(self, nodes: &[Arc<dyn ServiceNode>]) -> Self {
        nodes.iter().fold(self, |template, node| {
            template.with_node(node.place(), node.name(), node.owner(), node.task())
        })
    }

    /// The nodes of the graph, in their order.
    pub fn assemble(self) -> GraphSpec {
        let Self {
            main,
            variant,
            mut added,
            stores,
            trim: _,
        } = self;
        let mut spec = GraphSpec::new(SERVICE_GRAPH_NAME, Vec::new());
        push_after(&mut spec, ANSWERS_NODE, Box::new(ServiceAnswers));
        if variant == ServiceVariant::CheckedGroup {
            push_after(&mut spec, GROUP_CHECK_NODE, Box::new(GroupCheckNode));
        }
        // A stable sort: at an equal rank, the order of the calls.
        added.sort_by_key(|node| match node.place {
            ServicePlace::BeforeTrim(rank) => (0, rank),
            ServicePlace::AfterTrim => (1, 0),
        });
        let after_trim = added
            .iter()
            .position(|node| node.place == ServicePlace::AfterTrim)
            .unwrap_or(added.len());
        let after = added.split_off(after_trim);
        if let Some(main) = main {
            push_after(
                &mut spec,
                INTAKE_NODE,
                Box::new(SettingsIntake {
                    commands: Arc::clone(&main.commands),
                    clock: main.clock,
                }),
            );
            push_after(
                &mut spec,
                PUBLICATION_NODE,
                Box::new(SettingsPublication {
                    commands: main.commands,
                    clock: main.clock,
                }),
            );
            push_after(
                &mut spec,
                HOOK_NODE,
                Box::new(ServiceHookNode { clock: main.clock }),
            );
        }
        for node in added {
            push_node(&mut spec, node.name, node.owner, node.task);
        }
        // In parallel between the last node before them and node S5; the request of the world
        // stays raised past S5, until the conductor lets it down (`TrackEntry::end_trim`), when
        // the lot comes back or the scheduler refuses it.
        spec.nodes.extend(stores);
        push_after(&mut spec, TRIM_NODE, Box::new(ServiceTrim));
        for node in after {
            push_node(&mut spec, node.name, node.owner, node.task);
        }
        push_after(&mut spec, END_NODE, Box::new(ServiceEnd));
        spec
    }

    /// The graph compiled, off the frame, by a work of the background: bound in the lot of
    /// service of its track (node S6, or S2 for a track being born).
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph.
    pub fn compile(self, scheduler: &Scheduler) -> Result<CompiledService, FrameError> {
        self.compile_with(&scheduler.graph_compiler())
    }

    /// The graph compiled as `compile` does, by `compiler`, without the scheduler in hand.
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph.
    pub fn compile_with(mut self, compiler: &GraphCompiler) -> Result<CompiledService, FrameError> {
        let main = self.main.is_some();
        let trim = self.trim.take();
        let graph = compiler
            .compile_graph(self.assemble())
            .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
        Ok(CompiledService { graph, main, trim })
    }

    /// The graph compiled and bound to `world`, off the frame: what a host gives a track it
    /// adds, with that world.
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph, or the world or a node its binding.
    pub fn bound(
        self,
        scheduler: &Scheduler,
        world: &mut World,
    ) -> Result<ServiceGraph, FrameError> {
        self.compile(scheduler)?
            .bind(world)
            .map_err(|refused| refused.error)
    }
}

/// A graph of service compiled and not bound yet, whether it is the main one, and the flag of
/// its nodes of the trim of the stores.
pub struct CompiledService {
    graph: CompiledGraph,
    main: bool,
    trim: Option<ModulePresence>,
}

/// A binding of a graph of service refused: why, and the compiled graph, to try again at the
/// next service.
pub struct ServiceBindRefused {
    /// Why.
    pub error: FrameError,
    /// The graph, unchanged.
    pub service: CompiledService,
}

impl CompiledService {
    /// Whether it is the graph of service of the main track.
    pub(crate) fn is_main(&self) -> bool {
        self.main
    }

    /// Binds the graph to `world`, on a binding of its storage (`World::storage_binding`), given
    /// back once bound: the nodes of the trim of the stores take their share of upkeep from it,
    /// which leaves the mode of authority of the world free; the other nodes take nothing. Out of
    /// a step.
    ///
    /// # Errors
    ///
    /// The world refused the binding (inside a step), or a node refused its binding (another
    /// world, other types): the graph comes back with the error.
    pub fn bind(self, world: &mut World) -> Result<ServiceGraph, Box<ServiceBindRefused>> {
        let Self { graph, main, trim } = self;
        let mut binding = match world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => {
                return Err(Box::new(ServiceBindRefused {
                    error: errors::of_code(error.code(), "the world"),
                    service: Self { graph, main, trim },
                }));
            }
        };
        match graph.bind(&mut binding) {
            Ok(graph) => Ok(ServiceGraph { graph, main, trim }),
            Err(refused) => Err(Box::new(ServiceBindRefused {
                error: errors::of_code(refused.error.code, refused.node),
                service: Self {
                    graph: refused.graph,
                    main,
                    trim,
                },
            })),
        }
    }
}

/// Appends an exclusive node of the template, after the node before it.
fn push_after(spec: &mut GraphSpec, name: &'static str, task: Box<dyn ExclusiveTask>) {
    push_node(spec, name, FRAME_MODULE, task);
}

/// Appends the exclusive node `task` of `owner`, after the node before it.
fn push_node(
    spec: &mut GraphSpec,
    name: &'static str,
    owner: ModuleName,
    task: Box<dyn ExclusiveTask>,
) {
    let mut node = NodeSpec::new(name, owner, NodeKind::Exclusive(task));
    node.origin = NodeOrigin::Template;
    spec.nodes.push(node);
}
