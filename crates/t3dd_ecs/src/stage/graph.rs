//! The systems of a graph, gathered when it is compiled, and the world prepared for them
//! before the graph is bound (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): a writer
//! per node that records deferred changes and a reader per inbox, both by (graph, rank), and
//! the tables of the types and resources each node writes, kept per graph, which the step's
//! write summary reads, and the cells of the deadlines of its systems (`World::next_deadline`).

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_tasks::NodeRank;

use crate::change::WorldVersion;
use crate::change::step::{NodeRewind, graph_rank};
use crate::deferred::reach::Reach;
use crate::deferred::{AuthorityCheck, SystemId};
use crate::entity::world::same_authority;
use crate::entity::world::{World, WorldId};
use crate::query::AccessMode;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::resource::ResourceKey;
use crate::stage::access::{AccessKey, AccessList};
use crate::stage::decl::{
    Activation, BuiltSystem, PhaseName, SharedUse, SystemClasses, SystemDecl, SystemOrder,
};
use crate::stage::need::DeadlineCell;
use crate::stage::node::{ReaderRequest, StageNode, WriterCell};

/// Which graph of a world: the step, the service, the resimulation of a track that predicts…
/// chosen by who binds. A world plays several graphs whose ranks overlap; the tables of the
/// step's write summary, the writers and the readers of events are kept per graph. A world
/// pays only for the graphs it prepared. The two last slots are the engine's own: `ALONE`
/// and `TESTS`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct GraphSlot(pub u8);

impl GraphSlot {
    /// Fixed (structure): the graph of the systems run alone (`World::run_system_alone`): each
    /// run adds its own node, and retires nobody's. The last slot, the engine's own.
    pub const ALONE: GraphSlot = GraphSlot(u8::MAX);
    /// Fixed (structure): the graph of the systems a `TestWorld` keeps. The slot before the
    /// last, the engine's own.
    pub const TESTS: GraphSlot = GraphSlot(u8::MAX - 1);

    /// Whether the slot is the engine's own, that no host prepares.
    fn is_own(self) -> bool {
        self == Self::ALONE || self == Self::TESTS
    }
}

/// What one node of a graph brings: the types and resources it writes, its writer of deferred
/// changes, the readers of its inboxes and its deadline, and, for a system, its name, its
/// classes and the events it reads and emits. Replaced whole when its rank is.
struct GraphEntry {
    rank: NodeRank,
    /// What a system is, as the view of the systems reads it; `None` for a node that is not
    /// one.
    system: Option<SystemOfEntry>,
    shared: Vec<SharedUse>,
    writer: Option<WriterCell>,
    components: Vec<ComponentKey>,
    resources: Vec<ResourceKey>,
    readers: Vec<ReaderRequest>,
    deadline: Option<Arc<DeadlineCell>>,
}

impl GraphEntry {
    /// The stable name of the system; empty for a node that is not one.
    fn name(&self) -> &'static str {
        self.system.as_ref().map_or("", |system| system.decl.name)
    }

    /// The classes of the system; none for a node that is not one.
    fn classes(&self) -> SystemClasses {
        self.system
            .as_ref()
            .map_or_else(SystemClasses::default, |system| system.decl.classes)
    }
}

/// What the view of the systems keeps of a system of the graph: its declaration, what its
/// build said, and the rewind of its node, where each plan notes its version
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 5).
struct SystemOfEntry {
    decl: &'static SystemDecl,
    rewind: Arc<NodeRewind>,
    activation: Activation,
    authority_only: bool,
    accesses: AccessList,
}

/// One system of a graph, as `system.*` reads it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 5): of
/// its declaration, its name, module, phase, family, order and classes; of its build, its
/// policy of activation, whether it is of the authority and its accesses; of `add`, its rank;
/// of its node, the version of its last plan.
#[derive(Clone, Copy)]
pub struct SystemView<'a> {
    rank: NodeRank,
    system: &'a SystemOfEntry,
}

impl<'a> SystemView<'a> {
    /// Its stable name (its declaration).
    pub fn name(&self) -> &'static str {
        self.system.decl.name
    }

    /// The module that owns it (its declaration).
    pub fn module(&self) -> &'static str {
        self.system.decl.module
    }

    /// The phase it runs in, `None` for the default of the template (its declaration).
    pub fn phase(&self) -> Option<PhaseName> {
        self.system.decl.phase
    }

    /// The family of systems it is a member of (its declaration).
    pub fn family(&self) -> Option<&'static str> {
        self.system.decl.family
    }

    /// Its constraints of order (its declaration).
    pub fn order(&self) -> &'static [SystemOrder] {
        self.system.decl.order
    }

    /// Its classes (its declaration).
    pub fn classes(&self) -> SystemClasses {
        self.system.decl.classes
    }

    /// How it is woken (its build).
    pub fn activation(&self) -> Activation {
        self.system.activation
    }

    /// Whether it is a system of the authority (its build).
    pub fn authority_only(&self) -> bool {
        self.system.authority_only
    }

    /// What it reads and writes (its build).
    pub fn accesses(&self) -> &'a AccessList {
        &self.system.accesses
    }

    /// Its rank in the graph (`GraphSystems::add`).
    pub fn rank(&self) -> NodeRank {
        self.rank
    }

    /// The version of the world its node last planned at, `None` before the first plan. After
    /// an abandoned step it may name the plan undone until the next plan of the node: the
    /// version of the last plan, not of the last run kept.
    pub fn last_plan_version(&self) -> Option<WorldVersion> {
        self.system.rewind.last_planned().map(WorldVersion)
    }
}

/// The systems of one graph, gathered by its compiler without the world (`add` for each
/// system, `add_node_writes` for each other node that writes), kept with the compiled graph,
/// and given to `World::prepare_systems` before the graph is bound.
pub struct GraphSystems {
    world: WorldId,
    stamp: u64,
    entries: Vec<GraphEntry>,
    /// The systems of the authority left out of the graph (`BuiltSystem::left_out`), by their
    /// declarations: they take no place, so the system the compiler places next may be built at
    /// the rank one of them was built at.
    left_out: Vec<&'static SystemDecl>,
    /// The mode of authority its systems were built for, from the first added: a world of
    /// another mode refuses the graph (`006-systemes-ressources-et-couts.md` precision 24 point 37 (a)).
    authority: Option<AuthorityCheck>,
}

impl GraphSystems {
    /// The systems of a graph of `world`, of the types `types`: none yet.
    pub fn new(world: WorldId, types: &FrozenTypes) -> Self {
        Self {
            world,
            stamp: types.stamp(),
            entries: Vec::new(),
            left_out: Vec::new(),
            authority: None,
        }
    }

    /// Puts `entry` at its rank: a second entry for a rank replaces the first, whole.
    fn put(&mut self, entry: GraphEntry) {
        match self.entries.iter_mut().find(|old| old.rank == entry.rank) {
            Some(old) => *old = entry,
            None => self.entries.push(entry),
        }
    }

    /// Takes back what the rank `rank` holds.
    pub(crate) fn remove(&mut self, rank: NodeRank) {
        self.entries.retain(|entry| entry.rank != rank);
    }

    /// Adds the system of `decl`, built as `built`, at the rank of its node: what it writes,
    /// whether it records deferred changes, the readers of events and the deadline it needs,
    /// its classes and its events; a system placed at a rank replaces what the rank had
    /// before. A system left out of the graph (`BuiltSystem::left_out`) takes no place: it is
    /// listed once by its name (`left_out`), the compiler of the graph places no node for it,
    /// and the next system may be built at its rank. `ecs.bind_wrong_value` for a system built
    /// for another world, other types, another rank or from another declaration; the same code,
    /// naming both modes (`AuthorityMismatch`), for a system built for another mode of
    /// authority than the systems added before it; there, its `world` field is the mode the
    /// system added was built for, not the mode of a world. An exclusive system in a family was refused
    /// when it was built (`build_exclusive`). `ecs.system_name_taken` for a system whose stable
    /// name another declaration has in the graph: what a system says it reaches, its refusals
    /// and `system.list` go by the name.
    pub fn add(
        &mut self,
        rank: NodeRank,
        decl: &'static SystemDecl,
        built: &BuiltSystem,
    ) -> Result<(), EcsError> {
        graph_rank(rank)?;
        if built.rank != rank
            || built.name != decl.name
            || built.classes != decl.classes
            || built.world != self.world
            || built.stamp != self.stamp
        {
            return Err(EcsError::BindWrongValue);
        }
        if let Some(mode) = self.authority {
            same_authority(mode, built.authority)?;
        }
        self.refuse_name_taken(rank, decl)?;
        self.authority = Some(built.authority);
        if built.left_out {
            // Once, at its first pass, however many passes leave it out. A name left out is
            // never placed: being left out depends only on its declaration and on the mode,
            // and every system of one graph has the same mode (checked just above).
            if !self.left_out.iter().any(|left| left.name == decl.name) {
                self.left_out.push(decl);
            }
            return Ok(());
        }
        let mut components = Vec::new();
        built.accesses.components_written(&mut components);
        let mut resources = Vec::new();
        built.accesses.resources_written(&mut resources);
        // An exclusive system declares no access: only a parallel one asks for a deadline.
        let deadline = if built.accesses.wants_deadline() {
            Some(built.deadline_cell()?)
        } else {
            None
        };
        self.put(GraphEntry {
            rank,
            system: Some(SystemOfEntry {
                decl,
                rewind: Arc::clone(&built.rewind),
                activation: built.activation,
                authority_only: built.authority_only,
                accesses: built.accesses.clone(),
            }),
            shared: built.shared.clone(),
            writer: built.writer.clone(),
            components,
            resources,
            readers: built.readers.0.clone(),
            deadline,
        });
        Ok(())
    }

    /// Refuses the system of `decl` at `rank` when another system, of another declaration, has
    /// its stable name in the graph, placed at another rank or left out (`006-systemes-ressources-et-couts.md` precision 24 point
    /// 42 (e)): `SystemNameTaken`. The passes of one system share its declaration.
    fn refuse_name_taken(&self, rank: NodeRank, decl: &'static SystemDecl) -> Result<(), EcsError> {
        let placed = self.entries.iter().filter(|entry| entry.rank != rank);
        let placed = placed.filter_map(|entry| entry.system.as_ref().map(|system| system.decl));
        let mut held = placed.chain(self.left_out.iter().copied());
        if held.any(|held| held.name == decl.name && !core::ptr::eq(held, decl)) {
            return Err(EcsError::SystemNameTaken { system: decl.name });
        }
        Ok(())
    }

    /// Adds what a node of the graph that is not a system writes (an exclusive node of the
    /// template): the types and resources the step's write summary reads for it. What the
    /// rank had before is replaced: it records no deferred change, reads no event, asks no
    /// deadline.
    pub fn add_node_writes(
        &mut self,
        rank: NodeRank,
        components: &[ComponentKey],
        resources: &[ResourceKey],
    ) -> Result<(), EcsError> {
        graph_rank(rank)?;
        self.put(GraphEntry {
            rank,
            system: None,
            shared: Vec::new(),
            writer: None,
            components: components.to_vec(),
            resources: resources.to_vec(),
            readers: Vec::new(),
            deadline: None,
        });
        Ok(())
    }

    /// The world the graph is compiled for.
    pub fn world(&self) -> WorldId {
        self.world
    }

    /// Checks the rules of the classes over the whole graph (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md §3.20,
    /// `011-api-publique.md` precision 24 point 27), once, when it is compiled, and again when the world is prepared
    /// for it (`World::prepare_systems`): no system `predicted` reads a type of event a system
    /// `cosmetic` of the graph emits, nor a resource it writes (`ecs.cosmetic_read_by_predicted`,
    /// naming the system and the event or the resource; a resource written is read too). What a
    /// system reads and writes itself was checked when it was built; nothing of this is read at
    /// a step.
    pub fn check(&self) -> Result<(), EcsError> {
        let written_by_cosmetic = |key| {
            self.entries.iter().any(|entry| {
                entry.classes().cosmetic
                    && entry
                        .shared
                        .iter()
                        .any(|used| used.key == key && used.mode == AccessMode::Write)
            })
        };
        // An event is read by an inbox; a resource by a read or a write.
        let reads = |used: &SharedUse| match used.key {
            AccessKey::Event(_) => used.mode == AccessMode::Read,
            _ => true,
        };
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.classes().predicted)
        {
            if let Some(read) = entry
                .shared
                .iter()
                .find(|used| reads(used) && written_by_cosmetic(used.key))
            {
                return Err(EcsError::CosmeticSourceReadByPredicted {
                    system: entry.name(),
                    ty: read.name,
                });
            }
        }
        Ok(())
    }

    /// The systems of the authority left out of the graph, by their stable names, in the order
    /// they were added: what `system.list` says `authority_only` for a world whose authority is
    /// elsewhere.
    pub fn left_out(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.left_out.iter().map(|decl| decl.name)
    }

    /// The systems placed in the graph, in the order they were added (a system placed again at
    /// its rank keeps the place of the first): what `system.list` reads. The systems left out
    /// are named by `left_out`.
    pub fn systems(&self) -> impl Iterator<Item = SystemView<'_>> {
        self.entries.iter().filter_map(|entry| {
            entry.system.as_ref().map(|system| SystemView {
                rank: entry.rank,
                system,
            })
        })
    }

    /// The system `name` is switched off (`on` false) or on again: off, none of its deadlines is
    /// one the world waits for (`World::next_deadline`, `World::next_deadlines`); on again, the
    /// deadline it asked before counts as it was, due at once when its step has passed. It does
    /// not stop the system: its node does, in the scheduler. Every pass of the system; nothing for
    /// a name the graph does not place, or a system that asks no deadline. Out of a step, or at
    /// its first node. One walk of the systems; nothing allocated.
    pub fn switch_deadline(&self, name: &str, on: bool) {
        for entry in &self.entries {
            if let Some(cell) = &entry.deadline
                && entry.name() == name
            {
                cell.set_off(!on);
            }
        }
    }

    /// The readers of events of every node.
    fn readers(&self) -> impl Iterator<Item = &ReaderRequest> {
        self.entries.iter().flat_map(|entry| entry.readers.iter())
    }
}

impl BuiltSystem {
    /// The cell of the deadline of a parallel system that asks to be called back.
    fn deadline_cell(&self) -> Result<Arc<DeadlineCell>, EcsError> {
        match &self.node {
            StageNode::Parallel(node) => node.deadline_cell().ok_or(EcsError::NodeNotBound),
            StageNode::Exclusive(_) => Err(EcsError::NodeNotBound),
        }
    }
}

/// How a preparation treats what its graph had.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preparation {
    /// The graph is replaced whole: what its systems no longer name is retired.
    Replace,
    /// The nodes are added to the graph: nothing is retired (a system run alone).
    Add,
}

impl World {
    /// Prepares the world for the graph `graph`, whose systems are `systems`: out of a step,
    /// before `storage_binding()`. A writer per node that records deferred changes and a reader
    /// per inbox, both by (graph, rank): an inbox takes the reader its node had (its cursor
    /// kept), and the writers and readers `graph` no longer names are retired, so that a graph
    /// compiled again leaves no dead one (an inbox of a reader retired reads `ecs.stale`); the
    /// tables of the types and resources each node of `graph` writes, and of the deadlines of
    /// its systems (`next_deadline`), replaced, the due step of each deadline found again for
    /// the step mode and the anchor of the world (read once). Every check is
    /// made before anything changes: a refusal leaves the world as it was. Refused: `StepOpen`
    /// in a step, `BindingOpen` while a binding lives (prepare, then bind), `Busy`,
    /// `ecs.types_changed` for systems built for the types of the world before they were given
    /// new keys (`World::rekey`), and `ecs.bind_wrong_value` for the systems of another world,
    /// or a system built prepared for another graph, or whose writer or reader was retired
    /// since, or whose systems were built for another mode of authority than the world's
    /// (`World::authority_check`: the graph is built again when the mode changes); a graph
    /// that breaks the rules of the classes (`GraphSystems::check`,
    /// `ecs.cosmetic_read_by_predicted`) is refused first, and a graph that breaks the rule of
    /// the scope `all` while the window of the going back is open in it
    /// (`ecs.rollback_scope_refused`, `rollback::check_rollback_all_scope`). The two slots of the engine
    /// (`GraphSlot::ALONE`, `GraphSlot::TESTS`) are refused too (`ecs.bind_wrong_value`): their
    /// tables are those of the systems run alone. Out of a frame: it allocates.
    pub fn prepare_systems(
        &mut self,
        graph: GraphSlot,
        systems: &GraphSystems,
    ) -> Result<(), EcsError> {
        if graph.is_own() {
            return Err(EcsError::BindWrongValue);
        }
        self.prepare_graph(graph, systems, Preparation::Replace)
    }

    /// `prepare_systems`, the graph replaced whole or the nodes of `systems` added to it.
    pub(crate) fn prepare_graph(
        &mut self,
        graph: GraphSlot,
        systems: &GraphSystems,
        how: Preparation,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.cells.bindings.load(Ordering::Acquire) > 0 {
            return Err(EcsError::BindingOpen);
        }
        if systems.world != self.id() {
            return Err(EcsError::BindWrongValue);
        }
        // Systems built for the types of the world before they were given new keys.
        if systems.stamp != self.cells.types.stamp() {
            return Err(EcsError::TypesChanged);
        }
        if let Some(graph) = systems.authority {
            same_authority(graph, self.authority_check())?;
        }
        // A graph that breaks the rules of the classes is never prepared.
        systems.check()?;
        self.check_cells(graph, systems)?;
        // The systems run alone are no graph of the world: the rule is not theirs.
        #[cfg(feature = "rollback")]
        if !graph.is_own() {
            let broken = self.scope_all_broken(systems);
            self.refuse_broken_graph(broken)?;
            self.note_broken_graph(graph, broken);
        }
        // Every check passed: the world changes from here.
        let nodes = systems.entries.iter().map(|entry| {
            (
                entry.rank,
                entry.components.as_slice(),
                entry.deadline.as_ref(),
            )
        });
        match how {
            Preparation::Replace => {
                self.node_writes.replace_graph(graph, nodes)?;
                self.clear_graph_resource_writes(graph);
            }
            Preparation::Add => self.node_writes.add_to_graph(graph, nodes)?,
        }
        // A cell may come back into a table after a change of the anchor or of the step mode
        // while it was in none: its due step is found again, for the mode read once.
        if let Some(mode) = self.cells.run_versions.mode() {
            for cell in systems
                .entries
                .iter()
                .filter_map(|entry| entry.deadline.as_ref())
            {
                cell.settle(mode);
            }
        }
        for entry in &systems.entries {
            self.declare_graph_resource_writes(graph, entry.rank, &entry.resources)?;
        }
        if how == Preparation::Replace {
            let named = |rank: NodeRank| {
                systems
                    .entries
                    .iter()
                    .any(|entry| entry.rank == rank && entry.writer.is_some())
            };
            self.retire_writers(graph, |system| named(system.0))?;
            self.cells
                .events
                .retire_graph_readers(graph.0, &|event, rank, name| {
                    systems.readers().any(|request| {
                        request.event == event && request.rank.0 == rank && request.name == name
                    })
                })?;
        }
        for entry in &systems.entries {
            if let Some(cell) = &entry.writer {
                let reach = entry.system.as_ref().map(|system| {
                    let decl = system.decl;
                    Arc::new(Reach::of(decl.name, decl.classes, &system.accesses))
                });
                let writer =
                    self.add_graph_writer(graph, SystemId(entry.rank), entry.name(), reach)?;
                // Checked above: unset, or set to this very writer.
                let _ = cell.get_or_init(|| (graph, writer));
            }
        }
        for request in systems.readers() {
            let reader = self.cells.events.node_reader(
                request.event,
                request.name,
                graph.0,
                request.rank.0,
            )?;
            // Checked above: unset, or set to this very reader, kept.
            let _ = request.kept.reader.get_or_init(|| (graph, reader));
        }
        Ok(())
    }

    /// Checks the writers and the readers the systems built already hold: made for `graph`,
    /// and still living (`ecs.bind_wrong_value` otherwise). Changes nothing.
    fn check_cells(&self, graph: GraphSlot, systems: &GraphSystems) -> Result<(), EcsError> {
        for entry in &systems.entries {
            if let Some(&(made_for, writer)) = entry.writer.as_ref().and_then(|cell| cell.get()) {
                let lives =
                    self.cells.deferred.writer_of(graph, SystemId(entry.rank))? == Some(writer);
                if made_for != graph || !lives {
                    return Err(EcsError::BindWrongValue);
                }
            }
            for request in &entry.readers {
                if let Some(&(made_for, reader)) = request.kept.reader.get()
                    && (made_for != graph || !self.cells.events.reader_lives(reader)?)
                {
                    return Err(EcsError::BindWrongValue);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod view_tests {
    use t3dd_reflect::Reflect;
    use t3dd_tasks::NodeRank;

    use super::{GraphSlot, GraphSystems};
    use crate::World;
    use crate::change::step::next_test_time;
    use crate::change::{VersionRange, WorldVersion};
    use crate::entity::ReflectedValues;
    use crate::query::Query;
    use crate::registry::decl::{Component, ComponentSet};
    use crate::registry::error::EcsError;
    use crate::registry::frozen::TypeRegistry;
    use crate::registry::rules::small_page_rules;
    use crate::stage::node::StageNode;
    use crate::stage::{Activation, SystemSetup};

    /// A height.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "view.height")]
    struct Height {
        y: f32,
    }

    static VIEW: ComponentSet = crate::component_set!(view: Height);

    /// Raises every height, predicted, in a family.
    #[crate::system(module = "view", predicted, family = "view_rise")]
    fn rise(mut heights: Query<'_, &mut Height>) -> Result<(), EcsError> {
        heights.for_each(|mut height| height.y += 1.0)
    }

    /// An exclusive barrier that does nothing.
    #[crate::system(module = "view", exclusive)]
    fn settle(_world: &mut World) -> Result<(), EcsError> {
        Ok(())
    }

    #[test]
    fn system_view_says_where_each_field_comes_from() -> Result<(), EcsError> {
        let mut registry = TypeRegistry::new();
        registry.declare(&VIEW);
        let types = registry.freeze()?;
        let mut world = World::new(&types, &small_page_rules())?;
        world.create_now(&mut ReflectedValues(&[(Height::DECL, &Height { y: 0.0 })]))?;
        let rise = RISE.build_for(&SystemSetup::new(world.id(), &types, NodeRank(3)))?;
        let settle = SETTLE.build_for(&SystemSetup::new(world.id(), &types, NodeRank(5)))?;
        let mut systems = GraphSystems::new(world.id(), &types);
        systems.add(NodeRank(3), &RISE, &rise)?;
        systems.add(NodeRank(5), &SETTLE, &settle)?;
        systems.add_node_writes(NodeRank(7), &[], &[])?;
        // A node that is no system is not in the view.
        assert_eq!(systems.systems().count(), 2);
        let expected = [(&RISE, &rise, 3), (&SETTLE, &settle, 5)];
        for (view, (decl, built, rank)) in systems.systems().zip(expected) {
            // Of the declaration.
            assert_eq!(view.name(), decl.name);
            assert_eq!(view.module(), decl.module);
            assert_eq!(view.phase(), decl.phase);
            assert_eq!(view.family(), decl.family);
            assert_eq!(view.order(), decl.order);
            assert_eq!(view.classes(), decl.classes);
            // Of the build.
            assert_eq!(view.activation(), built.activation);
            assert_eq!(view.authority_only(), built.authority_only);
            assert_eq!(view.accesses(), &built.accesses);
            // Of `add`.
            assert_eq!(view.rank(), NodeRank(rank));
            // Of the node: nothing planned yet.
            assert_eq!(view.last_plan_version(), None);
        }
        assert_eq!(
            systems.systems().next().map(|view| view.family()),
            Some(Some("view_rise"))
        );
        assert_eq!(
            systems.systems().nth(1).map(|view| view.activation()),
            Some(Activation::Always)
        );
        world.prepare_systems(GraphSlot(0), &systems)?;
        let (StageNode::Parallel(mut task), StageNode::Exclusive(barrier)) =
            (rise.node, settle.node)
        else {
            return Err(EcsError::WrongType);
        };
        let mut binding = world.storage_binding()?;
        task.bind_to(&mut binding)?;
        drop(binding);
        let step = VersionRange::after(world.version(), 2);
        let time = next_test_time(&world);
        world.open_step(step, time)?;
        // The version of the plan of each node, read through the view.
        let blocks = task.plan_at(step.start).blocks;
        task.run_blocks(0, 0..blocks)?;
        let second = WorldVersion(step.start.0.saturating_add(1));
        barrier.run_on(&mut world, second)?;
        let planned: Vec<_> = systems
            .systems()
            .map(|view| view.last_plan_version())
            .collect();
        assert_eq!(planned, [Some(step.start), Some(second)]);
        Ok(())
    }

    /// The slots of the engine are its own: a host that names one is refused, the tables of the
    /// systems run alone untouched; the last slot before them is a slot as any other.
    #[test]
    fn a_host_prepares_no_slot_of_the_engine() -> Result<(), EcsError> {
        let mut world = crate::test_support::world_of_sets(&[])?;
        let none = GraphSystems::new(world.id(), world.types());
        for slot in [GraphSlot::ALONE, GraphSlot::TESTS] {
            assert_eq!(
                world.prepare_systems(slot, &none),
                Err(EcsError::BindWrongValue)
            );
        }
        world.prepare_systems(GraphSlot(GraphSlot::TESTS.0 - 1), &none)
    }
}
