//! The template of the step and its assembly (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7): the phases in their
//! order, the template's own nodes, the systems of each phase built
//! at their rank, the points of application, and the systems the graph holds
//! (`GraphSystems`), kept with the compiled graph and given to `World::prepare_systems` before
//! the graph is bound. Off the frame: it allocates. The graph is compiled without the world
//! (`StepTarget`): the identity of a world (reserved for a track being born), its frozen types,
//! its mode of authority, and the settings the count of passes of a system declared in passes
//! is read in. A template that plays the commands of its tracks places node 2, the reads of the
//! boundary, after node 1, and the systems of `simulate` after it.

use core::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::{
    EngineError, ErrorCode, HasErrorCode, ModuleName, MonotonicClock, TrackId, message,
};
use t3dd_collections::{reversed, stable_order};
use t3dd_command::Registry;
use t3dd_ecs::change::NodeSet;
use t3dd_ecs::{
    ApplyPoint, AuthorityCheck, EcsError, FrozenTypes, GraphSystems, SystemDecl, SystemOrder,
    SystemSetup, World, WorldId, apply_nodes, foundation_systems,
};
use t3dd_settings::{DeclIndex, SettingKey};
use t3dd_tasks::{
    BoundGraph, CompiledGraph, ExclusiveTask, FrameTask, GraphCompiler, GraphSpec, ModulePresence,
    NodeKind, NodeOrigin, NodeRank, NodeSpec, OrderConstraint, Scheduler,
};

use super::boundary::BoundaryNode;
use super::close::ClosingNode;
use super::errors;
use super::on_world::OnWorld;
use super::phase::PhaseName;
use super::reads::{BoundaryReadsNode, ReadsKeys};
use super::state::{BoundaryCommands, BoundarySettingsReader};
use super::variant::{SideNodes, StepVariant};
use crate::clock::SimClock;
use crate::commands::StepSystems;
use crate::conductor::OutputBoard;
use crate::conductor::TrackHook;
use crate::family::{Families, FamilyNode, FamilyNodes, FamilyReads, FamilySteps, unknown_family};
use crate::idle::{AwakeSystems, SleepRule};
use crate::publish::{ChannelHost, Publication};
use crate::track::{FrameError, ReplayedValues};

/// Fixed (structure): the graph of the steps among the graphs a world prepares
/// (`t3dd_ecs::GraphSlot`): its write summary reads the tables kept for it. The first slot is
/// the low-level declarations' own.
pub const STEP_GRAPH: t3dd_ecs::GraphSlot = t3dd_ecs::GraphSlot(1);

/// Fixed (format): the module `frame`: the module of the template's own nodes, of the step and
/// of the service, and the one its sets of settings are declared for. Written once.
pub const FRAME_MODULE: ModuleName = ModuleName("frame");

/// Fixed (format): the name of the graph of a step, as `task.graph.list` shows it.
const STEP_GRAPH_NAME: &str = "frame.step";

/// Fixed (format): the name of node 1, the boundary and the clock.
const BOUNDARY_NODE: &str = "frame.step.boundary";
/// Fixed (format): the name of node 2, the reads of the boundary.
const READS_NODE: &str = "frame.step.boundary_reads";
/// Fixed (format): the name of node 10, which closes the step.
const CLOSING_NODE: &str = "frame.step.close";

/// Fixed (format): why a system declared in passes is refused when the graph is compiled
/// without the settings of the build.
const PASSES_WITHOUT_SETTINGS: &str = "the graph of the step is compiled without the settings of the build, where the count of passes is read: give them to its target (`StepTarget::with_settings`)";

/// Fixed (structure): the passes of a system every world brings itself, declared in passes,
/// in a graph compiled without its setting among the settings of the build (a test, a tool):
/// one node, which does its whole work, instead of a refusal (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46
/// point 2).
const FOUNDATION_PASSES_WITHOUT_SETTINGS: u32 = 1;

/// Fixed (format): why a system declared in passes is refused when its count cannot be read.
const PASSES_UNREAD: &str =
    "the count of passes could not be read in the settings the graph is compiled with";

/// What the graph of a step is compiled for, without the world: its identity (reserved for a
/// track being born, `ReservedWorldId::id`), its frozen types, its mode of authority, and the
/// settings of the build.
#[derive(Clone, Copy)]
pub struct StepTarget<'a> {
    /// The identity of the world.
    pub world: WorldId,
    /// Its frozen types.
    pub types: &'a FrozenTypes,
    /// Its mode of authority: a world whose authority is elsewhere leaves out the systems of
    /// the authority, and refuses a graph built for another mode.
    pub authority: AuthorityCheck,
    /// The settings the count of passes of a system declared in passes is read in; none: such
    /// a system is refused.
    pub settings: Option<StepSettings<'a>>,
}

impl<'a> StepTarget<'a> {
    /// The target of a world that runs, without the settings of the build.
    pub fn of(world: &'a World) -> Self {
        Self {
            world: world.id(),
            types: world.types(),
            authority: world.authority_check(),
            settings: None,
        }
    }

    /// The same target, with the settings of the build `settings`.
    #[must_use]
    pub fn with_settings(self, settings: StepSettings<'a>) -> Self {
        Self {
            settings: Some(settings),
            ..self
        }
    }
}

/// The settings a graph of a step is compiled with: the index of the
/// settings of the build, which judges the setting a system declared in passes names
/// (`SystemDecl::passes_setting`), and the reading of its value, the count of passes the graph
/// is compiled for. A change of that value compiles the graph again.
#[derive(Clone, Copy)]
pub struct StepSettings<'a> {
    /// The index of the settings of the build.
    pub index: &'a DeclIndex,
    /// The value of the integer setting of `key`, as the graph is compiled.
    pub count: &'a dyn Fn(SettingKey) -> Option<u32>,
}

/// The owned form of `StepTarget`, which a work of the background keeps while it compiles:
/// the identity of the world, its frozen types and the index of the settings of the build
/// shared — copied once after the freeze, never by a compilation —, its mode of authority and
/// the counts of passes read in the registry.
#[derive(Clone)]
pub struct OwnedStepTarget {
    /// The identity of the world.
    pub world: WorldId,
    /// Its frozen types.
    pub types: Arc<FrozenTypes>,
    /// Its mode of authority.
    pub authority: AuthorityCheck,
    /// The settings the counts of passes are read in.
    pub settings: OwnedStepSettings,
}

/// The owned form of `StepSettings`: the index of the settings of the build, and the count of
/// passes read for each setting of passes a system of the graph names.
#[derive(Clone)]
pub struct OwnedStepSettings {
    /// The index of the settings of the build.
    pub index: Arc<DeclIndex>,
    /// The count of passes of each setting of passes named, as read in the registry.
    pub counts: Vec<(SettingKey, u32)>,
}

impl OwnedStepSettings {
    /// The count read for `key`; `None` for a setting not read.
    pub fn count(&self, key: SettingKey) -> Option<u32> {
        self.counts
            .iter()
            .find(|(read, _)| *read == key)
            .map(|&(_, count)| count)
    }

    /// The room `counts` needs to hold a count for every system declared in passes among the
    /// systems every world brings itself (`t3dd_ecs::foundation_systems`) and `systems`: what
    /// `read_counts` fills without allocating.
    pub fn passes_room(systems: &mut dyn Iterator<Item = &'static SystemDecl>) -> usize {
        foundation_systems()
            .iter()
            .copied()
            .chain(systems)
            .filter(|decl| decl.passes.is_some())
            .count()
    }

    /// Reads again the counts of passes: for each setting of passes that a system every world
    /// brings itself or one of `systems` names, found in the index by its name or a former one,
    /// its count as `count` reads it, once per setting (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point
    /// 2). The setting is judged by the compilation of the graph, which says why it refuses one;
    /// a setting the index does not hold, or whose count is not read, gives none. Without
    /// allocating within the room of `passes_room`, and without making a value of a set.
    pub fn read_counts(
        &mut self,
        systems: &mut dyn Iterator<Item = &'static SystemDecl>,
        count: &dyn Fn(SettingKey) -> Option<u32>,
    ) {
        self.counts.clear();
        for decl in foundation_systems().iter().copied().chain(systems) {
            let Some(key) = decl.passes_key(&self.index) else {
                continue;
            };
            if self.counts.iter().any(|(held, _)| *held == key) {
                continue;
            }
            if let Some(read) = count(key) {
                self.counts.push((key, read));
            }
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

impl StepSystem {
    /// A system of the core of the engine: no flag of presence
    /// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md A64).
    pub const fn core(decl: &'static SystemDecl) -> Self {
        Self {
            decl,
            presence: None,
        }
    }
}

/// The template of the step, with the variant it is compiled in, the families its systems
/// may be members of, when it plays the commands of its tracks, the registry of the
/// commands and the reader of the settings of the boundary, the cases of its publication, and the
/// board of the outputs whose registry the channels its systems write are declared in.
pub struct StepTemplate {
    variant: StepVariant,
    families: Families,
    commands: Option<BoundaryCommands>,
    publish_cases: NonZeroU32,
    channels: Option<OutputBoard>,
    simulation_alone: bool,
    /// The scope of the steps the graph plays again; none for the graph of the step.
    #[cfg(feature = "rollback")]
    replay: Option<t3dd_ecs::rollback::RollbackScope>,
}

impl StepTemplate {
    /// The template in the variant `variant`, without family.
    pub fn new(variant: StepVariant) -> Self {
        Self {
            variant,
            families: Families::new(),
            commands: None,
            publish_cases: NonZeroU32::MIN,
            channels: None,
            simulation_alone: false,
            #[cfg(feature = "rollback")]
            replay: None,
        }
    }

    /// The templates of the graphs that play again the steps of this one in a world of `types`, one
    /// for each scope a track may go back in (`crate::resim`): none for a template that plays no
    /// command, whose steps no journal keeps.
    #[cfg(feature = "rollback")]
    fn replays(&self, types: &FrozenTypes) -> Vec<(t3dd_ecs::rollback::RollbackScope, Self)> {
        let Some(commands) = &self.commands else {
            return Vec::new();
        };
        crate::resim::replayed_scopes(types)
            .into_iter()
            .map(|scope| {
                let template = Self {
                    variant: StepVariant {
                        sleep_decided: false,
                        publish: super::PublishPolicy::LastOfLot,
                        ..StepVariant::default()
                    },
                    families: self.families.clone(),
                    commands: Some(commands.share()),
                    publish_cases: self.publish_cases,
                    channels: self.channels.clone(),
                    simulation_alone: self.simulation_alone,
                    replay: Some(scope),
                };
                (scope, template)
            })
            .collect()
    }

    /// The same template, whose systems write the channels of their modules (`ChannelOut`,
    /// `PublishSince`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
    /// A57.3), declared in the registry of `board`, and handed over by node 10 to
    /// the slots the consumers of `board` take. A template not given it builds those parameters at
    /// rest: their systems never run (`frame.channel_out_idle`).
    #[must_use]
    pub fn with_channels(self, board: OutputBoard) -> Self {
        Self {
            channels: Some(board),
            ..self
        }
    }

    /// The same template, that leaves out the systems that do not simulate
    /// (`BuiltSystem::simulates`): the graph of an authority played beside its mirror. A system of
    /// simulation that uses a resource of the session refuses it
    /// (`ecs.session_resource_in_simulation`).
    #[must_use]
    pub fn simulation_alone(self) -> Self {
        Self {
            simulation_alone: true,
            ..self
        }
    }

    /// The same template, with the families `families`.
    #[must_use]
    pub fn with_families(self, families: Families) -> Self {
        Self { families, ..self }
    }

    /// The same template, which plays the commands of its tracks: node 1 plays the calls of
    /// `registry` at each boundary, with the budget and the bounds `reader` reads, and node 2
    /// their reads.
    #[must_use]
    pub fn with_commands(self, registry: Arc<Registry>, reader: BoundarySettingsReader) -> Self {
        Self {
            commands: Some(BoundaryCommands { registry, reader }),
            ..self
        }
    }

    /// The same template, whose publication holds `cases` cases: the places of the
    /// participants of the scheduler that plays the graph (`Scheduler::participant_slots`),
    /// given by whoever compiles it. A template not given them holds one case; the publication
    /// of a step runs in at most as many parts.
    #[must_use]
    pub fn publish_cases(self, cases: NonZeroU32) -> Self {
        Self {
            publish_cases: cases,
            ..self
        }
    }

    /// The ordinary template: the ordinary variant, without family.
    pub fn ordinary() -> Self {
        Self::new(StepVariant::default())
    }

    /// Assembles the graph of a step of `target` with `systems`, after the systems every world
    /// brings itself (`t3dd_ecs::foundation_systems`): node 1, node 2 for a template
    /// that plays the commands of its tracks, the systems of each phase at their rank (a system
    /// declared in passes once per pass, its count read in the settings of the target), the
    /// points of application after `simulate` and after `react`, the
    /// systems of `publish` and the nodes of the variant beside them, the systems of `send`,
    /// node 10. A world that holds the placement and the display sets publishes: node 9 after
    /// the systems of `publish`, before the nodes of the variant, and node 10 exchanges its
    /// cases against the lanes of the slot. The rules of the classes are checked over the graph
    /// here (`GraphSystems::check`).
    ///
    /// # Errors
    ///
    /// A system declared in a phase the template does not have (`frame.unknown_phase`), in a
    /// family no module declared (`frame.family_unknown`), in passes whose setting is not an
    /// integer with bounds or cannot be read, or without the settings of the build
    /// (`ecs.passes_refused`), a family of several passes over two
    /// phases (`frame.family_across_phases`), constraints of order that make a cycle, that
    /// cannot hold across the phases or that split a family of several passes
    /// (`frame.order_cycle`), a graph past the
    /// ranks of a graph (`task.graph_too_large`), a system that cannot be built for the target
    /// or a graph that breaks the rules of the classes (the code of the world).
    pub fn assemble(
        self,
        target: &StepTarget<'_>,
        systems: &[StepSystem],
    ) -> Result<StepGraph, FrameError> {
        #[cfg(feature = "rollback")]
        let replays = if crate::resim::predicts(target.types, systems) {
            self.replays(target.types)
        } else {
            Vec::new()
        };
        let graph = self.assemble_one(target, systems)?;
        #[cfg(feature = "rollback")]
        let graph = StepGraph {
            replays: replays
                .into_iter()
                .map(|(scope, template)| Ok((scope, template.assemble_one(target, systems)?)))
                .collect::<Result<_, FrameError>>()?,
            ..graph
        };
        Ok(graph)
    }

    /// The graph of the template alone, without those that play its steps again.
    fn assemble_one(
        self,
        target: &StepTarget<'_>,
        systems: &[StepSystem],
    ) -> Result<StepGraph, FrameError> {
        #[cfg(feature = "rollback")]
        let replay = self.replay;
        #[cfg(feature = "rollback")]
        let graph_slot = replay.map_or(STEP_GRAPH, crate::resim::replay_slot);
        #[cfg(not(feature = "rollback"))]
        let graph_slot = STEP_GRAPH;
        #[cfg(feature = "rollback")]
        let photographed = crate::resim::predicts(target.types, systems);
        // The systems every world brings itself come first, with no flag of presence, then
        // those of the modules.
        let systems: Vec<StepSystem> = foundation_systems()
            .iter()
            .map(|&decl| StepSystem::core(decl))
            .chain(systems.iter().cloned())
            .collect();
        let systems = systems.as_slice();
        let id = target.world;
        let StepVariant {
            actions,
            side_nodes: SideNodes(mut side_nodes),
            sleep_decided,
            publish,
        } = self.variant;
        let families = self.families;
        let commands = self.commands;
        let publish_cases = self.publish_cases;
        let channels = self.channels;
        let simulation_alone = self.simulation_alone;
        let source = commands.as_ref().map(BoundaryCommands::share);
        // The phases of every system first, then the families, then the constraints: a phase
        // unknown is said as such, never as a cycle.
        for system in systems {
            if PhaseName::of_system(system.decl.phase).is_none() {
                let phase = system.decl.phase.map_or("", |phase| phase.0);
                return Err(errors::unknown_phase(system.decl.name, phase));
            }
        }
        for system in systems {
            if let Some(family) = system.decl.family
                && families.get(family).is_none()
            {
                return Err(unknown_family(system.decl.name, family));
            }
        }
        // The passes of each system, judged and read once; those every world brings itself
        // come first.
        let foundation = foundation_systems().len();
        let passes = systems
            .iter()
            .enumerate()
            .map(|(place, system)| passes_of(system, place < foundation, &families, target))
            .collect::<Result<Vec<u32>, FrameError>>()?;
        check_passes_in_one_phase(systems, &families, &passes)?;
        let index = OrderIndex::new(systems);
        for system in systems {
            check_across_phases(system, &index)?;
        }
        let mut layout = vec![FamilyNodes::default(); families.len()];
        let mut placed_by_pass: Vec<Vec<u32>> = vec![Vec::new(); families.len()];
        let mut pass_lists = PassLists::default();
        // The last node placed of each system, by its place in `systems` (for a system left out,
        // the nodes it was to follow), and the places of the nodes that are not systems: what a
        // constraint reads, never a walk of every node.
        let mut last_nodes: Vec<Vec<usize>> = vec![Vec::new(); systems.len()];
        let mut foreign: Vec<usize> = Vec::new();
        let mut written_ranks: Vec<u32> = Vec::new();
        let mut publication = Publication::of(target.types, id, publish, publish_cases)
            .map_err(|error| errors::of_code(error.code(), "the publication"))?;
        // Lent to the building of each system: the writers of the channels join the feed of the
        // publication, sealed into it after the last system.
        let host = ChannelHost::new(publication.as_ref().map(Publication::feed), channels);
        let mut spec = GraphSpec::new(STEP_GRAPH_NAME, Vec::new());
        let mut gathered = GraphSystems::new(id, target.types);
        let mut awake = AwakeSystems::default();
        // Node 1 takes the first rank; its task is made once the count of nodes is known.
        spec.nodes.push(NodeSpec::new(
            BOUNDARY_NODE,
            FRAME_MODULE,
            NodeKind::Milestone,
        ));
        foreign.push(0);
        // Node 2, after node 1: the reads of the boundary, which the systems of `simulate`
        // follow.
        let reads_keys = commands.as_ref().and_then(|_| ReadsKeys::of(target.types));
        let reads_node = commands.as_ref().zip(reads_keys).map(|(on, keys)| {
            let at = spec.nodes.len();
            let reads = Box::new(BoundaryReadsNode {
                registry: Arc::clone(&on.registry),
                world: id,
                stamp: target.types.stamp(),
                keys,
                share: None,
            });
            // Steps played again serve no read: the node keeps its place alone.
            #[cfg(feature = "rollback")]
            let reads: Box<dyn FrameTask> = if replay.is_some() {
                Box::new(crate::resim::AbsentNode)
            } else {
                reads
            };
            spec.nodes.push(template_parallel(READS_NODE, reads));
            foreign.push(at);
            at
        });
        // Every phase but the boundary, which holds the template's nodes 1 and 2 alone.
        for phase in PhaseName::ALL
            .into_iter()
            .filter(|phase| *phase != PhaseName::Boundary)
        {
            let units = order_of(phase, &index, &passes)?;
            let mut placing = Placing {
                spec: &mut spec,
                gathered: &mut gathered,
                awake: &mut awake,
                target,
                simulation_alone,
                #[cfg(feature = "rollback")]
                replay,
                index: &index,
                families: &families,
                layout: &mut layout,
                placed_by_pass: &mut placed_by_pass,
                pass_lists: &mut pass_lists,
                written_ranks: &mut written_ranks,
                last_nodes: &mut last_nodes,
                foreign: &foreign,
                after_reads: reads_node.filter(|_| phase == PhaseName::Simulate),
                host: &host,
            };
            for unit in &units {
                placing.unit(unit)?;
            }
            let first_foreign = spec.nodes.len();
            match phase {
                PhaseName::Simulate => append_point(&mut spec, target, ApplyPoint::AfterSimulate),
                PhaseName::React => append_point(&mut spec, target, ApplyPoint::AfterReact),
                // The systems of `publish` are placed, then the nodes of the variant; the place
                // of the publication of the template is between them.
                PhaseName::Publish => {
                    spec.nodes.extend(
                        publication
                            .as_mut()
                            .and_then(|it| it.node(template_parallel)),
                    );
                    spec.nodes.append(&mut side_nodes);
                }
                PhaseName::Boundary | PhaseName::Send => {}
            }
            foreign.extend(first_foreign..spec.nodes.len());
        }
        // Last of all, the world the step leaves is photographed, for a track that predicts: the
        // nodes of the scope `marked` serve both. While no track asked for a window, a node of a
        // store plans nothing and the last one tests a flag.
        #[cfg(feature = "rollback")]
        if photographed {
            let mut photos = t3dd_ecs::rollback::capture_nodes(
                id,
                target.types,
                t3dd_ecs::rollback::RollbackScope::Marked,
            );
            on_world(&mut photos.close);
            photos.append_to(&mut spec);
        }
        // A graph that breaks the rules of the classes is refused at its assembly; the world
        // checks it again when it is prepared for it, at each binding.
        gathered
            .check()
            .map_err(|error| errors::of_code(error.code(), "the rules of the classes"))?;
        // Every system built: the writers of the channels are sealed into the feed, in the order
        // of the ranks of their nodes, then of the places of their parameters.
        host.seal();
        // Node 10 takes the last rank: the graph's only sink, exclusive, so its final node.
        let count = rank_of(spec.nodes.len().saturating_add(1))?;
        // The nodes whose writes say whether the step wrote, made once: the systems placed,
        // but the later passes of a family of sub-steps, which write the types of their first
        // pass. Node 1, node 10 and the points of application are seen
        // by the log of the structure, or write what does not count.
        let mut executed = NodeSet::for_graph(graph_slot, count);
        for &rank in &written_ranks {
            executed.insert(NodeRank(rank));
        }
        #[cfg(test)]
        let written = executed.clone();
        let awake = Arc::new(awake);
        // The name of each node by its rank, node 10 last: what `frame.idle.verify` says of a
        // system that wrote.
        let names = spec
            .nodes
            .iter()
            .map(|node| node.name)
            .chain(core::iter::once(CLOSING_NODE))
            .collect();
        spec.nodes.push(template_node(
            CLOSING_NODE,
            Box::new(ClosingNode {
                executed,
                sleep: SleepRule::new(sleep_decided, Arc::clone(&awake), names),
                publication: publication.as_ref().map(Publication::feed),
            }),
        ));
        #[cfg(feature = "rollback")]
        let replaying = replay.map(|_| crate::resim::ReplayBoundary {
            world: id,
            registry: commands.as_ref().map(|on| Arc::clone(&on.registry)),
            clock: target.types.resources().key_of::<SimClock>(),
            families: family_reads(&layout, &families, target.types),
            publication: publication.as_ref().map(Publication::feed),
            nodes: count,
        });
        let boundary: Box<dyn ExclusiveTask> = Box::new(BoundaryNode {
            world: id,
            commands,
            actions,
            reads: reads_keys,
            clock: target.types.resources().key_of::<SimClock>(),
            replayed: target.types.resources().key_of::<ReplayedValues>(),
            families: family_reads(&layout, &families, target.types),
            publication: publication.as_ref().map(Publication::feed),
            nodes: count,
        });
        #[cfg(feature = "rollback")]
        let boundary = match replaying {
            Some(replaying) => Box::new(replaying),
            None => boundary,
        };
        if let Some(first) = spec.nodes.first_mut() {
            *first = template_node(BOUNDARY_NODE, boundary);
        }
        Ok(StepGraph {
            #[cfg(feature = "rollback")]
            replays: Vec::new(),
            spec,
            commands: source,
            systems: gathered,
            families,
            layout,
            awake,
            publish_cases: publication.as_ref().map(|_| publish_cases),
            #[cfg(test)]
            written,
            #[cfg(test)]
            publication: publication.as_ref().map(Publication::feed),
        })
    }
}

/// A node of the template, exclusive.
fn template_node(name: &'static str, task: Box<dyn ExclusiveTask>) -> NodeSpec {
    let mut node = NodeSpec::new(name, FRAME_MODULE, NodeKind::Exclusive(task));
    node.origin = NodeOrigin::Template;
    node
}

/// A node of the template, parallel.
fn template_parallel(name: &'static str, task: Box<dyn FrameTask>) -> NodeSpec {
    let mut node = NodeSpec::new(name, FRAME_MODULE, NodeKind::Parallel(task));
    node.origin = NodeOrigin::Template;
    node
}

/// The node that keeps the place of the system `decl` in a graph that does not play it.
#[cfg(feature = "rollback")]
fn absent_node(decl: &'static SystemDecl) -> NodeSpec {
    let task: Box<dyn FrameTask> = Box::new(crate::resim::AbsentNode);
    NodeSpec::new(
        decl.name,
        t3dd_base::ModuleName(decl.module),
        NodeKind::Parallel(task),
    )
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

/// What node 1 reads of the settings of the families, in a graph that holds a system of one.
fn family_reads(
    layout: &[FamilyNodes],
    families: &Families,
    types: &FrozenTypes,
) -> Option<FamilyReads> {
    let key = has_members(layout).then(|| types.resources().key_of::<FamilySteps>())??;
    Some(FamilyReads::of(families, key))
}

/// Whether the graph holds a system of a family, by where the nodes of the families are.
fn has_members(layout: &[FamilyNodes]) -> bool {
    layout.iter().any(|nodes| nodes.members > 0)
}

/// The passes `system` is placed for: the bound of its family of sub-steps; for a system
/// declared in passes, the value of its setting, judged in the index of the settings of
/// `target` and read there, without a part of the step, a budget nor a
/// quota; one otherwise. A system every world brings itself (`foundation`) whose setting the
/// settings of `target` do not hold — none given, or an index without it — is placed in one
/// pass, said in the journal once each time the graph is compiled; any other system so is
/// refused (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 2).
fn passes_of(
    system: &StepSystem,
    foundation: bool,
    families: &Families,
    target: &StepTarget<'_>,
) -> Result<u32, FrameError> {
    let decl = system.decl;
    let Some(setting) = decl.passes else {
        return Ok(decl
            .family
            .and_then(|name| families.get(name))
            .map_or(1, |family| family.cadence.passes()));
    };
    let refused = |reason| {
        errors::of_system(
            EcsError::PassesRefused {
                system: decl.name,
                setting,
                reason,
            },
            decl.name,
        )
    };
    // The settings of the target, unless they do not hold the setting of a system every world
    // brings itself: an index without it is a build without its set, never a wrong key.
    let settings = match target.settings {
        Some(settings) if !foundation || decl.passes_key(settings.index).is_some() => settings,
        _ if foundation => {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "frame.passes_without_settings: the system `{}`, which every world brings, is compiled in one pass: the graph of the step is compiled without `{}` among the settings of the build",
                decl.name,
                setting
            );
            return Ok(FOUNDATION_PASSES_WITHOUT_SETTINGS);
        }
        _ => return Err(refused(PASSES_WITHOUT_SETTINGS)),
    };
    let key = decl
        .passes_setting(settings.index)
        .map_err(|error| errors::of_system(error, decl.name))?
        .ok_or_else(|| refused(PASSES_UNREAD))?;
    (settings.count)(key).ok_or_else(|| refused(PASSES_UNREAD))
}

/// Refuses a family of several passes whose members declare several phases: its passes follow
/// each other with no point of application between them, and two phases would put one there.
/// A family of one pass may span phases.
/// One walk of the systems: for each family of several passes, its first member and the first
/// member after it of another phase. The family said is the one whose first member comes
/// first, with that other member, as a walk from each member over those after it would say.
fn check_passes_in_one_phase(
    systems: &[StepSystem],
    families: &Families,
    passes: &[u32],
) -> Result<(), FrameError> {
    let phase_of = |place: usize| PhaseName::of_system(systems[place].decl.phase);
    let mut seen: Vec<Option<(usize, Option<usize>)>> = vec![None; families.len()];
    for (place, system) in systems.iter().enumerate() {
        let Some(at) = system
            .decl
            .family
            .filter(|_| passes.get(place).is_some_and(|&passes| passes > 1))
            .and_then(|family| families.position(family))
        else {
            continue;
        };
        match seen.get_mut(at) {
            Some(Some((first, other))) => {
                if other.is_none() && phase_of(place) != phase_of(*first) {
                    *other = Some(place);
                }
            }
            Some(entry) => *entry = Some((place, None)),
            None => {}
        }
    }
    let earliest = seen
        .iter()
        .flatten()
        .filter_map(|&(first, other)| Some((first, other?)))
        .min();
    if let Some((first, other)) = earliest {
        let (system, other) = (systems[first].decl, systems[other].decl);
        return Err(errors::family_across_phases(
            system.family.unwrap_or(""),
            system.name,
            other.name,
        ));
    }
    Ok(())
}

/// Refuses a constraint of order of `system` with a system of another phase that the order of
/// the phases contradicts: after a system of a later phase, or before one of an earlier phase;
/// and a constraint on a module with no system in the phase of `system`, all of whose systems
/// run in phases the constraint contradicts. A module is judged by
/// the systems it declares, never by those a world keeps: the same project is accepted or
/// refused the same in every world. A constraint on a system or a module the graph does not
/// hold binds nothing; one on a module with systems in the phase binds those
/// (`OrderIndex::aimed`); one on a module with none there, one of whose systems agrees with
/// the order of the phases, binds nothing and is not refused.
fn check_across_phases(system: &StepSystem, index: &OrderIndex<'_>) -> Result<(), FrameError> {
    let phase = PhaseName::of_system(system.decl.phase);
    let phase_of = |place: usize| PhaseName::of_system(index.systems[place].decl.phase);
    for constraint in system.decl.order {
        let (other, must_follow) = match *constraint {
            SystemOrder::After(other) => (other, true),
            SystemOrder::Before(other) => (other, false),
        };
        let holds = |other_phase: Option<PhaseName>| {
            if must_follow {
                other_phase <= phase
            } else {
                other_phase >= phase
            }
        };
        for &place in index.named(other) {
            if !holds(phase_of(place)) {
                return Err(errors::order_against_phases(
                    system.decl.name,
                    &errors::Against::System(other),
                    must_follow,
                    (phase, phase_of(place)),
                ));
            }
        }
        let of_module = index.of_module(other);
        if index.of_module_in(other, phase).is_empty()
            && !of_module.is_empty()
            && of_module.iter().all(|&place| !holds(phase_of(place)))
        {
            // The phase of the module nearest to that of the system.
            let nearest = if must_follow {
                of_module.first()
            } else {
                of_module.last()
            };
            let module_phase = nearest.and_then(|&place| phase_of(place));
            return Err(errors::order_against_phases(
                system.decl.name,
                &errors::Against::Module(other),
                must_follow,
                (phase, module_phase),
            ));
        }
    }
    Ok(())
}

/// Where the constraints of order find the systems they name, made once per assembly: the
/// places of the systems in `systems` sorted by name, and sorted by module, then phase, then
/// place; and, for each system, the places of the systems whose « before » aims at it. A
/// constraint costs a search in each and the systems it aims at, never a walk of the systems
/// nor of the nodes placed; what a constraint aims at is said here alone (`aimed`).
struct OrderIndex<'s> {
    systems: &'s [StepSystem],
    by_name: Vec<usize>,
    by_module: Vec<usize>,
    /// Where the run of each system in `preceding` starts, and, past the last, its end.
    preceding_start: Vec<usize>,
    /// The places of the systems whose « before » aims at a system, system by system, each run
    /// in the order of the places.
    preceding: Vec<usize>,
}

impl<'s> OrderIndex<'s> {
    /// The index of `systems`; ties by place, so the same on every machine.
    fn new(systems: &'s [StepSystem]) -> Self {
        let mut by_name: Vec<usize> = (0..systems.len()).collect();
        by_name.sort_unstable_by_key(|&place| (systems[place].decl.name, place));
        let mut by_module: Vec<usize> = (0..systems.len()).collect();
        by_module.sort_unstable_by_key(|&place| {
            let decl = systems[place].decl;
            (decl.module, PhaseName::of_system(decl.phase), place)
        });
        let mut index = Self {
            systems,
            by_name,
            by_module,
            preceding_start: Vec::new(),
            preceding: Vec::new(),
        };
        // The pairs (system aimed, system whose « before » aims at it), once each, in their
        // order: the reverse of the « before » of every system, read once per edge.
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (declaring, system) in systems.iter().enumerate() {
            let phase = PhaseName::of_system(system.decl.phase);
            for constraint in system.decl.order {
                if let SystemOrder::Before(name) = *constraint {
                    pairs.extend(index.aimed(name, phase).map(|aimed| (aimed, declaring)));
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        let mut start = vec![0; systems.len() + 1];
        for &(aimed, _) in &pairs {
            start[aimed + 1] += 1;
        }
        for place in 0..systems.len() {
            start[place + 1] += start[place];
        }
        index.preceding_start = start;
        index.preceding = pairs.into_iter().map(|(_, declaring)| declaring).collect();
        index
    }

    /// The places of the systems whose « before » aims at the system at `place`.
    fn preceding(&self, place: usize) -> &[usize] {
        match (
            self.preceding_start.get(place),
            self.preceding_start.get(place + 1),
        ) {
            (Some(&start), Some(&end)) => self.preceding.get(start..end).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// The places of the systems named `name`.
    fn named(&self, name: &str) -> &[usize] {
        run_of(&self.by_name, name, |place| self.systems[place].decl.name)
    }

    /// The places of the systems of `module`, phase by phase, in their order.
    fn of_module(&self, module: &str) -> &[usize] {
        run_of(&self.by_module, module, |place| {
            self.systems[place].decl.module
        })
    }

    /// The places of the systems of `module` in `phase`, in their order.
    fn of_module_in(&self, module: &str, phase: Option<PhaseName>) -> &[usize] {
        run_of(self.of_module(module), phase, |place| {
            PhaseName::of_system(self.systems[place].decl.phase)
        })
    }

    /// The places a constraint that names `name` aims at in `phase`: the system of that name
    /// (whatever its phase), and the systems of that module in the phase.
    fn aimed(&self, name: &str, phase: Option<PhaseName>) -> impl Iterator<Item = usize> + '_ {
        self.named(name)
            .iter()
            .chain(self.of_module_in(name, phase))
            .copied()
    }
}

/// The run of `sorted`, which is in the order of `key`, whose key is `at`: two searches by
/// halves.
fn run_of<K: Ord>(sorted: &[usize], at: K, key: impl Fn(usize) -> K) -> &[usize] {
    let start = sorted.partition_point(|&place| key(place) < at);
    let end = sorted.partition_point(|&place| key(place) <= at);
    &sorted[start..end]
}

/// Appends the nodes of the point of application `point`: its two exclusive nodes run on the
/// world of the lot. They are built for the mode of authority the systems of the graph are
/// built for (`StepTarget::authority`), which the node of plan compares with the world's at
/// the binding.
fn append_point(spec: &mut GraphSpec, target: &StepTarget<'_>, point: ApplyPoint) {
    let mut nodes = apply_nodes(target.world, target.types, point, target.authority);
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

/// A unit of the order of a phase: a system, or a family of several passes, placed as one
/// block, pass by pass, its members in the order their own constraints give.
struct OrderUnit {
    /// The places of its members in the systems of the step.
    members: Vec<usize>,
    passes: u32,
}

/// The nodes placed at the pass before and at this pass of a unit: two lists made once per
/// assembly, emptied for each unit.
#[derive(Default)]
struct PassLists {
    before: Vec<usize>,
    this: Vec<usize>,
}

/// What the placing of the systems of a step holds: the graph, its systems, the target, the
/// families, where their nodes are, and the ranks whose writes node 10 reads.
struct Placing<'p, 't> {
    spec: &'p mut GraphSpec,
    gathered: &'p mut GraphSystems,
    /// The systems placed that keep the track awake.
    awake: &'p mut AwakeSystems,
    target: &'p StepTarget<'t>,
    /// Whether the graph leaves out the systems that do not simulate.
    simulation_alone: bool,
    /// The scope of the steps the graph plays again: every system not `predicted` then leaves the
    /// node of an absent system in its place.
    #[cfg(feature = "rollback")]
    replay: Option<t3dd_ecs::rollback::RollbackScope>,
    index: &'p OrderIndex<'p>,
    families: &'p Families,
    layout: &'p mut [FamilyNodes],
    /// The count of the nodes of each family placed at each pass, by the place of the family:
    /// the rank of the next member of that pass.
    placed_by_pass: &'p mut [Vec<u32>],
    /// The lists of the passes of a unit, lent to each unit in turn.
    pass_lists: &'p mut PassLists,
    written_ranks: &'p mut Vec<u32>,
    /// The nodes a system ordered after each system follows, by its place: its last node placed;
    /// for a system the graph leaves out, the nodes it was to follow itself, so that the systems
    /// on its two sides keep their order. Empty before it is placed.
    last_nodes: &'p mut [Vec<usize>],
    /// The places of the nodes that are not systems, placed before.
    foreign: &'p [usize],
    /// The place of node 2, which every system of the phase follows: the systems of `simulate`
    /// see the state its reads saw, and nothing writes while they run.
    after_reads: Option<usize>,
    /// What the building of each system is lent: where the writers of the channels join.
    host: &'p ChannelHost,
}

impl Placing<'_, '_> {
    /// Places a unit: a system at its rank, or a family of several passes pass by pass — every
    /// node of a pass before those of the next, each after every node of the pass before.
    fn unit(&mut self, unit: &OrderUnit) -> Result<(), FrameError> {
        // The nodes of the pass before and of this pass, in the two lists of the assembly,
        // exchanged at each pass; an assembly refused drops them with it.
        let PassLists {
            mut before,
            mut this,
        } = core::mem::take(self.pass_lists);
        before.clear();
        for pass in 0..unit.passes {
            this.clear();
            for &place in &unit.members {
                if let Some(at) = self.system(place, pass, unit.passes, &before)? {
                    this.push(at);
                }
            }
            core::mem::swap(&mut before, &mut this);
        }
        *self.pass_lists = PassLists { before, this };
        Ok(())
    }

    /// The nodes the system at `place` follows, in their order, once each: those at `after`, and
    /// those its constraints with the systems placed before it name, all edges forward, each to
    /// the last node placed of the name: « after S » follows the last pass of S, and in a family
    /// the member B of a pass follows the member A of the same pass. « After M », M a module,
    /// follows every system of M placed in its phase; « before M » puts every system of M of its
    /// phase after it. A system the graph leaves out passes on the nodes it was to follow. Made
    /// once, at the assembly, each edge by one read of the last nodes of a system.
    fn followed_by(&self, place: usize, after: &[usize]) -> Vec<usize> {
        let index = self.index;
        let system = &index.systems[place];
        let phase = PhaseName::of_system(system.decl.phase);
        let mut followed = after.to_vec();
        for constraint in system.decl.order {
            let SystemOrder::After(other) = *constraint else {
                continue;
            };
            let named = index.named(other);
            if named.is_empty() {
                // A node of the template by its name: the few nodes that are not systems.
                let nodes = &self.spec.nodes;
                followed.extend(
                    self.foreign
                        .iter()
                        .rev()
                        .find(|&&at| nodes.get(at).is_some_and(|placed| placed.name == other)),
                );
            }
            for &aimed in named.iter().chain(index.of_module_in(other, phase)) {
                followed.extend_from_slice(&self.last_nodes[aimed]);
            }
        }
        for &other in index.preceding(place) {
            followed.extend_from_slice(&self.last_nodes[other]);
        }
        followed.sort_unstable();
        followed.dedup();
        followed
    }

    /// Builds the system at `place` for its pass `pass` of `passes` at the next rank of the graph and
    /// places its node, after the nodes at `after`; the place of its node, `None` when the graph
    /// leaves it out.
    fn system(
        &mut self,
        place: usize,
        pass: u32,
        passes: u32,
        after: &[usize],
    ) -> Result<Option<usize>, FrameError> {
        let index = self.index;
        let system = &index.systems[place];
        let at = self.spec.nodes.len();
        let rank = NodeRank(rank_of(at)?);
        let host: &(dyn core::any::Any + Send + Sync) = self.host;
        let setup = SystemSetup::new(self.target.world, self.target.types, rank)
            .with_pass(pass)
            .with_passes(passes)
            .with_authority(self.target.authority)
            .with_simulation_alone(self.simulation_alone)
            .with_host(host);
        #[cfg(feature = "rollback")]
        let setup =
            setup.with_resim(self.replay == Some(t3dd_ecs::rollback::RollbackScope::Marked));
        #[cfg(feature = "rollback")]
        let absent = self.replay.is_some() && !system.decl.classes.predicted;
        #[cfg(not(feature = "rollback"))]
        let absent = false;
        let mark = self.host.mark();
        let built = system
            .decl
            .build_for(&setup)
            .map_err(|error| errors::of_system(error, system.decl.name))?;
        let exclusive = built.is_exclusive();
        // The systems of publication read the world as the step left it: none of the phase
        // `publish` changes its structure during it. An exclusive system writes it at once; a
        // change deferred by a system of the phase waits for a point of application, none of
        // which comes in or after `publish` within the step
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A58.22).
        if exclusive && PhaseName::of_system(system.decl.phase) == Some(PhaseName::Publish) {
            return Err(errors::structure_in_publish(system.decl.name));
        }
        if !absent {
            self.gathered
                .add(rank, system.decl, &built)
                .map_err(|error| errors::of_system(error, system.decl.name))?;
            self.awake.note(&built, rank, system.presence.as_ref());
        }
        let followed = self.followed_by(place, after);
        if built.left_out() {
            // No node, so no rank: the writers of its parameters never run. What follows it
            // follows what it was to follow.
            self.host.take_back(mark);
            if let Some(last) = self.last_nodes.get_mut(place) {
                *last = followed;
            }
            return Ok(None);
        }
        #[cfg(feature = "rollback")]
        let mut node = if absent {
            // The writers of its parameters never run.
            self.host.take_back(mark);
            absent_node(system.decl)
        } else {
            built.into_node_spec()
        };
        #[cfg(not(feature = "rollback"))]
        let mut node = built.into_node_spec();
        if exclusive && !absent {
            on_world(&mut node);
        }
        node.presence.clone_from(&system.presence);
        node.order
            .extend(followed.iter().map(|&at| OrderConstraint::After(at)));
        if let Some(reads) = self.after_reads {
            node.order.push(OrderConstraint::After(reads));
        }
        if let Some(family) = system.decl.family
            && let Some(place) = self.families.position(family)
            && let Some(nodes) = self.layout.get_mut(place)
            && let Some(counts) = self.placed_by_pass.get_mut(place)
        {
            // Its rank among the members of the family placed in this world at this pass: a
            // member left out takes no place, and the members of a family of one pass, placed
            // as units of their own, follow each other. One read of the count of the pass.
            let slot = usize::try_from(pass).map_err(|_| {
                errors::of_code(t3dd_tasks::graph_codes::GRAPH_TOO_LARGE, system.decl.name)
            })?;
            if counts.len() <= slot {
                counts.resize(slot.saturating_add(1), 0);
            }
            let member = counts[slot];
            counts[slot] = member.checked_add(1).ok_or_else(|| {
                errors::of_code(t3dd_tasks::graph_codes::GRAPH_TOO_LARGE, system.decl.name)
            })?;
            nodes.nodes.push(FamilyNode {
                rank: rank.0,
                pass,
                member,
                #[cfg(feature = "rollback")]
                predicted: system.decl.classes.predicted,
            });
            if pass == 0 {
                nodes.members = nodes.members.saturating_add(1);
            }
        }
        if pass == 0 && !absent {
            self.written_ranks.push(rank.0);
        }
        self.spec.nodes.push(node);
        if let Some(last) = self.last_nodes.get_mut(place) {
            last.clear();
            last.push(at);
        }
        Ok(Some(at))
    }
}

/// The units of `phase`, in the order their constraints and their declaration give: a unit
/// after every unit of the phase it must follow, ties broken by the order of the declarations,
/// a family of several passes taking the place of its first member and the union of the
/// constraints of its members with the systems outside it. A constraint on a module aims at its
/// systems of the phase. A constraint on a system or a module the phase does not hold binds
/// nothing; a cycle between units, or inside a family, is refused, and so is a system ordered
/// against itself or its own module.
fn order_of(
    phase: PhaseName,
    index: &OrderIndex<'_>,
    passes: &[u32],
) -> Result<Vec<OrderUnit>, FrameError> {
    let systems = index.systems;
    let phase = Some(phase);
    // The places of the systems of the phase, in the order of the declarations, and the
    // position of each among them.
    let members: Vec<usize> = (0..systems.len())
        .filter(|&place| PhaseName::of_system(systems[place].decl.phase) == phase)
        .collect();
    let mut at: Vec<Option<usize>> = vec![None; systems.len()];
    for (position, &place) in members.iter().enumerate() {
        at[place] = Some(position);
    }
    // The unit of each member: a family of several passes is one unit, in the order of its
    // first member.
    let mut units: Vec<OrderUnit> = Vec::new();
    let mut unit_of: Vec<usize> = Vec::with_capacity(members.len());
    let mut family_of_unit: Vec<Option<&'static str>> = Vec::new();
    for &place in &members {
        let system = &systems[place];
        let passes = passes.get(place).copied().unwrap_or(1);
        let family = system.decl.family.filter(|_| passes > 1);
        let found =
            family.and_then(|family| family_of_unit.iter().position(|of| *of == Some(family)));
        match found {
            Some(unit) => {
                unit_of.push(unit);
                if let Some(unit) = units.get_mut(unit) {
                    unit.members.push(place);
                }
            }
            None => {
                unit_of.push(units.len());
                units.push(OrderUnit {
                    members: vec![place],
                    passes,
                });
                family_of_unit.push(family);
            }
        }
    }
    // `before[u]` holds the units `u` runs after; `inner[m]` the members of the same unit the
    // member `m` runs after.
    let mut before: Vec<Vec<usize>> = vec![Vec::new(); units.len()];
    let mut inner: Vec<Vec<usize>> = vec![Vec::new(); members.len()];
    for (position, &place) in members.iter().enumerate() {
        let member = &systems[place];
        for constraint in member.decl.order {
            let (other, member_first) = match *constraint {
                SystemOrder::After(other) => (other, false),
                SystemOrder::Before(other) => (other, true),
            };
            // The system of that name, or every system of that module in the phase.
            for aimed in index.aimed(other, phase).filter_map(|aimed| at[aimed]) {
                let (first, then) = if member_first {
                    (position, aimed)
                } else {
                    (aimed, position)
                };
                // A system after or before itself, or its own module: a cycle of one.
                if first == then {
                    return Err(if other == member.decl.name {
                        errors::order_cycle(member.decl.name)
                    } else {
                        errors::order_own_module(member.decl.name, member.decl.module)
                    });
                }
                let (first_unit, then_unit) = (unit_of[first], unit_of[then]);
                if first_unit == then_unit {
                    inner[then].push(first);
                } else {
                    before[then_unit].push(first_unit);
                }
            }
        }
    }
    let first_of = |unit: usize| {
        units
            .get(unit)
            .and_then(|unit| unit.members.first())
            .map_or("", |&place| systems[place].decl.name)
    };
    let order = stable_order(&reversed(&before)).map_err(|stuck| {
        // A system that should sit between two members of a family of several passes: a unit
        // the family follows and that follows the family (a cycle of two, never placed).
        let crossing = (0..units.len()).find_map(|unit| {
            let family = family_of_unit.get(unit).copied().flatten()?;
            let other = before
                .get(unit)?
                .iter()
                .copied()
                .find(|&other| before.get(other).is_some_and(|of| of.contains(&unit)))?;
            Some((family, first_of(other)))
        });
        match crossing {
            Some((family, system)) => errors::order_cycle_in_family(family, system),
            None => errors::order_cycle(first_of(stuck.node)),
        }
    })?;
    // The members of each unit in the order of their own constraints, ties by declaration.
    let mut ordered: Vec<Option<OrderUnit>> = units.into_iter().map(Some).collect();
    let mut result = Vec::with_capacity(ordered.len());
    for unit in order {
        let Some(mut unit) = ordered.get_mut(unit).and_then(Option::take) else {
            continue;
        };
        if unit.members.len() > 1 {
            let after: Vec<Vec<usize>> = unit
                .members
                .iter()
                .map(|&place| {
                    let position = at[place].unwrap_or(0);
                    inner[position]
                        .iter()
                        .filter_map(|&first| {
                            unit.members.iter().position(|&of| of == members[first])
                        })
                        .collect()
                })
                .collect();
            let inside = stable_order(&reversed(&after)).map_err(|stuck| {
                let family = unit
                    .members
                    .first()
                    .and_then(|&first| systems[first].decl.family);
                let system = unit
                    .members
                    .get(stuck.node)
                    .map_or("", |&place| systems[place].decl.name);
                match family {
                    Some(family) => errors::order_cycle_in_family(family, system),
                    None => errors::order_cycle(system),
                }
            })?;
            unit.members = inside
                .into_iter()
                .filter_map(|position| unit.members.get(position).copied())
                .collect();
        }
        result.push(unit);
    }
    Ok(result)
}

/// The graph of a step, assembled: its spec, the systems it holds, their families and where
/// the nodes of each family are.
pub struct StepGraph {
    spec: GraphSpec,
    /// The graphs that play its steps again, by their scope.
    #[cfg(feature = "rollback")]
    replays: Vec<(t3dd_ecs::rollback::RollbackScope, StepGraph)>,
    /// The commands it plays, which its binding places in the world.
    commands: Option<BoundaryCommands>,
    systems: GraphSystems,
    families: Families,
    layout: Vec<FamilyNodes>,
    /// The systems that keep its track awake, as node 10 reads them and `system.*` switches them.
    awake: Arc<AwakeSystems>,
    /// The cases of its publication, for a world that publishes.
    publish_cases: Option<NonZeroU32>,
    #[cfg(test)]
    written: NodeSet,
    #[cfg(test)]
    publication: Option<Arc<crate::publish::PublishFeed>>,
}

impl StepGraph {
    /// The systems of the graph that keep its track awake, by their names, in the order they
    /// were placed: what `frame.status` says keeps a track awake. A list made at each call.
    pub fn systems_keeping_awake(&self) -> Vec<&'static str> {
        self.awake.names()
    }

    /// The nodes whose writes node 10 reads: kept in the tests only, the shipped graph holds
    /// them in node 10 alone.
    #[cfg(test)]
    pub(crate) fn closing_set(&self) -> &NodeSet {
        &self.written
    }

    /// What nodes 1, 9 and 10 share, for a world that publishes: kept in the tests only.
    #[cfg(test)]
    pub(crate) fn publication(&self) -> Option<&Arc<crate::publish::PublishFeed>> {
        self.publication.as_ref()
    }

    /// Where the nodes of each family are: read by the tests of the shares.
    #[cfg(test)]
    pub(crate) fn layout(&self) -> &[FamilyNodes] {
        &self.layout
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
    /// nor installed. A publication of fewer cases than the places of the participants of
    /// `scheduler` is said once in the journal (`frame.publish_cases_short`): it runs in fewer
    /// parts.
    ///
    /// # Errors
    ///
    /// The refusal of the hook; the refusal of the scheduler (a cycle, a graph too large).
    pub fn compile(
        self,
        scheduler: &Scheduler,
        hook: Option<(TrackId, &mut dyn TrackHook)>,
    ) -> Result<CompiledStep, FrameError> {
        self.compile_with(&scheduler.graph_compiler(), hook)
    }

    /// Compiles the graph as `compile` does, by `compiler`, without the scheduler in hand: a
    /// work of the background compiles it while the facade keeps the scheduler.
    ///
    /// # Errors
    ///
    /// Those of `compile`.
    pub fn compile_with(
        self,
        compiler: &GraphCompiler,
        hook: Option<(TrackId, &mut dyn TrackHook)>,
    ) -> Result<CompiledStep, FrameError> {
        if let Some((track, hook)) = hook {
            hook.validate_graph(track, &self.spec)?;
        }
        let lanes = u32::try_from(compiler.participant_slots())
            .map_err(|_| errors::of_code(t3dd_ecs::codes::FULL, "the lanes of the participants"))?;
        if let Some(cases) = self.publish_cases {
            let _ = crate::publish::say_cases_short(cases, lanes);
        }
        let graph = compiler
            .compile_graph(self.spec)
            .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
        #[cfg(feature = "rollback")]
        let replays = self
            .replays
            .into_iter()
            .map(|(scope, replay)| {
                let graph = compiler
                    .compile_graph(replay.spec)
                    .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
                Ok(crate::resim::ReplayGraph {
                    scope,
                    graph,
                    systems: replay.systems,
                    awake: replay.awake,
                })
            })
            .collect::<Result<_, FrameError>>()?;
        Ok(CompiledStep {
            graph,
            #[cfg(feature = "rollback")]
            replays,
            commands: self.commands,
            systems: self.systems,
            awake: self.awake,
            families: self.families,
            layout: self.layout,
            clock: compiler.clock(),
            lanes,
        })
    }
}

/// The graph of a step, compiled, with the systems it holds: bound in the lot of service of
/// its track (node S6, or S2 for a track being born), out of a step.
pub struct CompiledStep {
    graph: CompiledGraph,
    /// The graphs that play its steps again: placed in the world once it is bound.
    #[cfg(feature = "rollback")]
    replays: Vec<crate::resim::ReplayGraph>,
    commands: Option<BoundaryCommands>,
    systems: GraphSystems,
    /// Those that keep the track awake, shared with node 10.
    awake: Arc<AwakeSystems>,
    families: Families,
    layout: Vec<FamilyNodes>,
    clock: MonotonicClock,
    /// The places of the participants of the scheduler: the lanes each writer of deferred
    /// changes of the world holds, one per participant that may run a task of a system.
    lanes: u32,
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
    /// Prepares `world` for the graph — a lane of deferred changes for each participant of the
    /// scheduler (`World::set_lanes`), then its systems (`World::prepare_systems`) — then binds
    /// it on a binding of its storage (`World::storage_binding`), which is given back once
    /// bound; the clock of the step is placed in a world that declares it, and, once bound, the
    /// commands the graph plays (`BoundaryCommands`), where the boundary of the track opens its
    /// table, and its systems (`StepSystems`), which `system.*` reads. Out of a step.
    ///
    /// # Errors
    ///
    /// The world refused to be prepared or bound, or a node refused its binding: the graph
    /// comes back with the error.
    pub fn bind(self, world: &mut World) -> Result<BoundGraph, Box<StepBindRefused>> {
        if let Err(error) = world.set_lanes(self.lanes) {
            return Err(self.refused_by_world(error.code()));
        }
        if let Err(error) = world.prepare_systems(STEP_GRAPH, &self.systems) {
            // The rule of the scope of a track that predicts, said with the systems that break it.
            #[cfg(feature = "rollback")]
            if matches!(error, t3dd_ecs::EcsError::RollbackScopeRefused(_)) {
                return Err(Box::new(StepBindRefused {
                    error: crate::resim::refused_by_world(&error).0,
                    step: self,
                }));
            }
            return Err(self.refused_by_world(error.code()));
        }
        if world.types().resources().key_of::<SimClock>().is_some()
            && world.resource::<SimClock>().is_err()
            && let Err(error) = world.insert_resource(SimClock::default())
        {
            return Err(self.refused_by_world(error.code()));
        }
        // The state of the families, made again when the graph holds a system of a family: the
        // graph may hold others than before. Its settings are read once here.
        if has_members(&self.layout) && world.types().resources().key_of::<FamilySteps>().is_some()
        {
            let steps = FamilySteps::new(&self.families, &self.layout, self.clock, world);
            // A track that predicts goes on keeping their laps, of the members of this graph.
            #[cfg(feature = "rollback")]
            let steps = {
                let kept = world
                    .resource::<FamilySteps>()
                    .map_or(0, |before| before.laps_kept());
                let mut steps = steps;
                steps.keep_laps(kept);
                steps
            };
            if let Err(error) = world.insert_resource(steps) {
                return Err(self.refused_by_world(error.code()));
            }
        }
        let mut binding = match world.storage_binding() {
            Ok(binding) => binding,
            Err(error) => return Err(self.refused_by_world(error.code())),
        };
        let Self {
            graph,
            #[cfg(feature = "rollback")]
            replays,
            commands,
            systems,
            awake,
            families,
            layout,
            clock,
            lanes,
        } = self;
        match graph.bind(&mut binding) {
            Ok(bound) => {
                place_commands(world, commands);
                StepSystems::place(world, STEP_GRAPH, systems, awake);
                #[cfg(feature = "rollback")]
                crate::resim::ReplayGraphs::place(world, replays);
                Ok(bound)
            }
            Err(refused) => Err(Box::new(StepBindRefused {
                error: EngineError::new(
                    refused.error.code,
                    message!("the node {node} refused its binding", node = refused.node;
                             hint = "the graph is bound again at the next service"),
                ),
                step: CompiledStep {
                    graph: refused.graph,
                    #[cfg(feature = "rollback")]
                    replays,
                    commands,
                    systems,
                    awake,
                    families,
                    layout,
                    clock,
                    lanes,
                },
            })),
        }
    }

    /// The graph given back unchanged, the world having refused it with `code`.
    fn refused_by_world(self, code: ErrorCode) -> Box<StepBindRefused> {
        Box::new(StepBindRefused {
            error: errors::of_code(code, "the world"),
            step: self,
        })
    }
}

/// The commands the graph just bound plays, placed in a world that declares them, where the
/// opening of the boundary of its track takes them; none taken out. Off the frame.
fn place_commands(world: &mut World, commands: Option<BoundaryCommands>) {
    if world
        .types()
        .resources()
        .key_of::<BoundaryCommands>()
        .is_none()
    {
        return;
    }
    // The resource is declared, the world out of a step: neither can fail.
    let _ = match commands {
        Some(commands) => world.insert_resource(commands),
        None => world.remove_resource::<BoundaryCommands>().map(|_| ()),
    };
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;
    use t3dd_base::test_support::Outcome;

    use t3dd_base::ModuleName;
    use t3dd_base::test_support::name_key;
    use t3dd_ecs::{AuthorityCheck, DeferredWriter, system};
    use t3dd_tasks::OrderConstraint;

    use super::{StepSystem, StepTarget, StepTemplate};
    use crate::family::{Families, FamilyCadence, StepQuota};
    use crate::step::tests::{scheduler, world};
    use crate::test_support::declare_test_family;

    /// A member of the family of several passes of the test.
    #[system(module = "frame_test", family = "frame_test_passes")]
    fn passes_a(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    /// A member of the family of several passes of the test, of the authority: left out by a
    /// world whose authority is elsewhere.
    #[system(module = "frame_test", family = "frame_test_passes")]
    fn passes_kept_out(quota: StepQuota<'_>, _deferred: &mut DeferredWriter<'_>) {
        quota.served(quota.units());
    }

    /// A member of the family of several passes of the test.
    #[system(module = "frame_test", family = "frame_test_passes")]
    fn passes_b(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    /// A member of the family of one pass of the test.
    #[system(module = "frame_test", family = "frame_test_once")]
    fn once_a(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    /// A system of no family, placed between the members of the family of one pass.
    #[system(module = "frame_test")]
    fn between() {}

    /// A member of the family of one pass of the test.
    #[system(module = "frame_test", family = "frame_test_once")]
    fn once_b(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    /// Each node of a family takes the rank of the members of its pass placed before it: from
    /// 0 at each pass of a family of several passes, a member left out taking none, and the
    /// members of a family of one pass placed as units of their own, a system apart between
    /// them, follow each other. Each node of a pass follows every node of the pass before.
    #[test]
    fn members_take_their_rank_in_their_pass() -> Outcome {
        let mut families = Families::new();
        // Four passes: the lists of a pass, exchanged, serve again from the third pass on.
        let passes = NonZeroU32::new(4).ok_or("four passes")?;
        declare_test_family(
            &mut families,
            ModuleName("frame_test"),
            name_key("frame_test_passes"),
            FamilyCadence::SubSteps(passes),
            None,
        )?;
        declare_test_family(
            &mut families,
            ModuleName("frame_test"),
            name_key("frame_test_once"),
            FamilyCadence::EveryStep,
            None,
        )?;
        let systems = [
            &PASSES_A,
            &PASSES_KEPT_OUT,
            &PASSES_B,
            &ONCE_A,
            &BETWEEN,
            &ONCE_B,
        ]
        .map(StepSystem::core);
        let probe = world(0)?;
        let target = StepTarget {
            authority: AuthorityCheck::Remote,
            ..StepTarget::of(&probe)
        };
        let graph = StepTemplate::ordinary()
            .with_families(families)
            .assemble(&target, &systems)?;
        let layout = graph.layout();
        let of_passes = layout.first().ok_or("the family of several passes")?;
        let placed: Vec<(u32, u32)> = of_passes
            .nodes
            .iter()
            .map(|node| (node.pass, node.member))
            .collect();
        let expected: Vec<(u32, u32)> = (0..4).flat_map(|pass| [(pass, 0), (pass, 1)]).collect();
        assert_eq!(placed, expected);
        assert_eq!(of_passes.members, 2);
        // Each node of a pass after every node of the pass before, and after no other.
        let place_of = |rank: u32| usize::try_from(rank).unwrap_or(usize::MAX);
        for node in &of_passes.nodes {
            let spec = graph
                .spec()
                .nodes
                .get(place_of(node.rank))
                .ok_or("the node of the member")?;
            let mut after: Vec<usize> = spec
                .order
                .iter()
                .filter_map(|edge| match *edge {
                    OrderConstraint::After(at) => Some(at),
                    OrderConstraint::Before(_) => None,
                })
                .collect();
            assert_eq!(after.len(), spec.order.len(), "only edges after");
            after.sort_unstable();
            let mut expected: Vec<usize> = of_passes
                .nodes
                .iter()
                .filter(|before| node.pass.checked_sub(1) == Some(before.pass))
                .map(|before| place_of(before.rank))
                .collect();
            expected.sort_unstable();
            assert_eq!(after, expected, "pass {} member {}", node.pass, node.member);
        }
        let of_once = layout.get(1).ok_or("the family of one pass")?;
        let placed: Vec<(u32, u32)> = of_once
            .nodes
            .iter()
            .map(|node| (node.pass, node.member))
            .collect();
        assert_eq!(placed, vec![(0, 0), (0, 1)]);
        assert_eq!(of_once.members, 2);
        Ok(())
    }

    /// The graph of steps compiled by the handle of compilation holds what the handle reads of
    /// its scheduler: a lane for each place of a participant, and the clock of the scheduler.
    #[test]
    fn compiled_steps_hold_the_lanes_and_the_clock_of_their_compiler() -> Outcome {
        let (scheduler, _me, _port, _keep) = scheduler()?;
        let existing = world(0)?;
        let compiled = StepTemplate::ordinary()
            .assemble(&StepTarget::of(&existing), &[])?
            .compile_with(&scheduler.graph_compiler(), None)?;
        assert_eq!(
            usize::try_from(compiled.lanes)?,
            scheduler.participant_slots()
        );
        let before = scheduler.clock().now();
        let read = compiled.clock.now();
        let after = scheduler.clock().now();
        assert!(
            before <= read && read <= after,
            "the graph holds another clock"
        );
        Ok(())
    }

    /// The places of the nodes of the propagation of the placement in `graph`.
    fn propagation_nodes(graph: &super::StepGraph) -> Vec<usize> {
        graph
            .spec()
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.name == t3dd_ecs::spatial::PROPAGATE.name)
            .map(|(at, _)| at)
            .collect()
    }

    /// The propagation, which every world brings, is compiled in the passes of
    /// `ecs.spatial.depth_passes` read in the settings of the build: one node per pass, each
    /// after the one before. Compiled without its setting — no settings, or settings without the
    /// set of the placement —, it is compiled in one pass instead of refused (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 46 point 2).
    #[test]
    fn the_propagation_is_compiled_in_the_passes_of_its_setting() -> Outcome {
        let existing = world(0)?;
        let alone = StepTemplate::ordinary().assemble(&StepTarget::of(&existing), &[])?;
        assert_eq!(propagation_nodes(&alone).len(), 1);
        // Settings without the set of the placement: one pass too.
        let without = t3dd_settings::test_support::registry_of_sets(
            t3dd_base::HostKind::Game,
            &[(
                t3dd_ecs::MODULE_NAME.0,
                t3dd_ecs::settings::EcsChunkSettings::DECL,
            )],
            t3dd_settings::FactSet::new(),
            None,
        )?;
        let count = |key| without.common_count(key);
        let settings = super::StepSettings {
            index: without.decl_index(),
            count: &count,
        };
        let target = StepTarget::of(&existing).with_settings(settings);
        let bare = StepTemplate::ordinary().assemble(&target, &[])?;
        assert_eq!(propagation_nodes(&bare).len(), 1);
        // With the set of the placement and a count of its own: as many nodes, in order.
        let passes = 5_u32;
        let with = t3dd_settings::test_support::registry_of_sets(
            t3dd_base::HostKind::Game,
            &[(
                t3dd_ecs::MODULE_NAME.0,
                t3dd_ecs::settings::EcsSpatialSettings::DECL,
            )],
            t3dd_settings::FactSet::new(),
            Some(&[(
                t3dd_ecs::settings::EcsSpatialSettings::DEPTH_PASSES_NAME,
                t3dd_settings::SettingValue::Unsigned(u64::from(passes)),
            )]),
        )?;
        let count = |key| with.common_count(key);
        let settings = super::StepSettings {
            index: with.decl_index(),
            count: &count,
        };
        let target = StepTarget::of(&existing).with_settings(settings);
        let graph = StepTemplate::ordinary().assemble(&target, &[])?;
        let places = propagation_nodes(&graph);
        assert_eq!(places.len(), usize::try_from(passes)?);
        for pair in places.windows(2) {
            assert_eq!(pair[1], pair[0] + 1);
            assert!(
                graph.spec().nodes[pair[1]]
                    .order
                    .contains(&OrderConstraint::After(pair[0]))
            );
        }
        Ok(())
    }

    /// The counts of passes a recipe reads hold the one of the propagation, which every world
    /// brings, beside those of the systems of the modules, within the room `passes_room` gives.
    #[test]
    fn the_counts_read_hold_the_propagation() -> Outcome {
        let registry = t3dd_settings::test_support::registry_of_sets(
            t3dd_base::HostKind::Game,
            &[(
                t3dd_ecs::MODULE_NAME.0,
                t3dd_ecs::settings::EcsSpatialSettings::DECL,
            )],
            t3dd_settings::FactSet::new(),
            None,
        )?;
        let mut settings = super::OwnedStepSettings {
            index: std::sync::Arc::new(registry.decl_index().clone()),
            counts: Vec::new(),
        };
        let room = super::OwnedStepSettings::passes_room(&mut core::iter::empty());
        assert_eq!(room, 1);
        settings.counts.reserve(room);
        settings.read_counts(&mut core::iter::empty(), &|key| registry.common_count(key));
        let declared = t3dd_ecs::settings::EcsSpatialSettings::default().depth_passes;
        assert_eq!(settings.counts.len(), 1);
        assert_eq!(
            settings.counts.first().map(|&(_, count)| count),
            Some(declared)
        );
        Ok(())
    }
}
