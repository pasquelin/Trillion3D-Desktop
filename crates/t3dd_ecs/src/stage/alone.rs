//! A system without a scheduler (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): `World::run_system_alone` plays
//! its plan then its run over every block, one after the other, on the calling thread, in a
//! step of one node; `World::write_queued_now` then applies the three nodes of application in
//! series. The result is the same as in the graph (invariance, §3.8). `TestWorld` makes a world
//! of the types a test declares, and nothing else, and keeps the systems it runs from one run to
//! the next, as a graph keeps its nodes.

use core::ops::{Deref, DerefMut};

use t3dd_tasks::NodeRank;

use crate::change::VersionRange;
use crate::change::{NodeSet, WorldVersion};
use crate::deferred::{ApplyReport, AuthorityCheck};
use crate::entity::world::World;
use crate::registry::RekeyReport;
use crate::registry::decl::ComponentSet;
use crate::registry::error::EcsError;
use crate::registry::frozen::{FrozenTypes, TypeRegistry};
use crate::registry::rules::EcsRules;
use crate::resource::ResourceSet;
use crate::stage::decl::{BuiltSystem, SystemDecl, SystemSetup};
use crate::stage::graph::{GraphSlot, GraphSystems, Preparation};
use crate::stage::node::StageNode;

/// What a system run alone did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AloneReport {
    /// The blocks its plan gave: 0 when it had nothing to do.
    pub blocks: u32,
    /// The version it ran at: the one node of its step.
    pub version: WorldVersion,
}

impl AloneReport {
    /// The report of a system left out: no block, no step, the world at `version`.
    const fn left_out(version: u64) -> Self {
        Self {
            blocks: 0,
            version: WorldVersion(version),
        }
    }
}

impl World {
    /// Runs the system of `system` alone, without a scheduler, on this thread: built for this
    /// world at rank 0 of the graph of the systems run alone (`GraphSlot::ALONE`), added to the
    /// world (its writer and its readers, none of the others retired), its node bound, then a
    /// step of one node opened, its plan and its run over every block one after the other, and
    /// the step closed. Its deferred changes wait for `write_queued_now` (or the next point of
    /// application); a run that fails drops its own, never those of another. Out of a step
    /// (`StepOpen`).
    ///
    /// The system is built afresh at each call: each run is its first, compared with version
    /// 0; an inbox takes the reader of its rank in the graph of the systems run alone, and goes
    /// on from it. It is built for the mode of authority of the world: in a world whose
    /// authority is elsewhere, a system of the authority (`BuiltSystem::authority_only`) is
    /// left out and does not run (no block, no step), and the queries of a system `predicted`
    /// keep the entities predicted. Two systems that record changes at one rank share its
    /// writer: the second is refused (`Busy`) until the changes of the first are applied, so
    /// give them two ranks (`run_system_alone_at`). `TestWorld` keeps its systems from one run
    /// to the next, as a graph does.
    pub fn run_system_alone(
        &mut self,
        system: &'static SystemDecl,
    ) -> Result<AloneReport, EcsError> {
        self.run_system_alone_at(system, NodeRank(0))
    }

    /// `run_system_alone`, the system at rank `rank`: its writer is the one of
    /// (`GraphSlot::ALONE`, `rank`), so that two systems run alone at two ranks keep their
    /// changes apart until they are applied.
    pub fn run_system_alone_at(
        &mut self,
        system: &'static SystemDecl,
        rank: NodeRank,
    ) -> Result<AloneReport, EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let built = self.build_alone(system, rank)?;
        if built.left_out() {
            return Ok(AloneReport::left_out(self.version));
        }
        let mut systems = GraphSystems::new(self.id(), &self.cells.types);
        systems.add(rank, system, &built)?;
        self.prepare_graph(GraphSlot::ALONE, &systems, Preparation::Add)?;
        let mut node = built.node;
        self.run_node_alone(&mut node, GraphSlot::ALONE, rank)
    }

    /// The system of `system`, built for this world at `rank`, for its mode of authority now.
    fn build_alone(
        &self,
        system: &'static SystemDecl,
        rank: NodeRank,
    ) -> Result<BuiltSystem, EcsError> {
        let setup = SystemSetup::new(self.id(), &self.cells.types, rank)
            .with_authority(self.authority_check());
        system.build_for(&setup)
    }

    /// Binds `node`, prepared at `rank` of the graph `graph`, then plays it in a step of one
    /// node: its plan, then its run over every block, one after the other. A run that fails
    /// drops what it recorded, and only that; the step is closed all the same.
    fn run_node_alone(
        &mut self,
        node: &mut StageNode,
        graph: GraphSlot,
        rank: NodeRank,
    ) -> Result<AloneReport, EcsError> {
        let step = VersionRange::after(WorldVersion(self.version), 1);
        let version = step.start;
        let mut ran = NodeSet::for_graph(graph, rank.0.saturating_add(1));
        ran.insert(rank);
        let blocks = match node {
            StageNode::Parallel(task) => {
                let mut binding = self.storage_binding()?;
                let bound = task.bind_to(&mut binding);
                drop(binding);
                bound?;
                self.open_step_untimed(step)?;
                let plan = task.plan_at(version);
                if let Err(error) = task.run_blocks(0, 0..plan.blocks) {
                    let dropped = task.abandon_writes();
                    // A run that failed: dropped (`close_dropped_step`), the queues of the
                    // events kept up to `ecs.events.retention_steps` such steps in a row.
                    self.close_dropped_step();
                    dropped?;
                    return Err(error);
                }
                plan.blocks
            }
            StageNode::Exclusive(exclusive) => {
                self.open_step_untimed(step)?;
                if let Err(error) = exclusive.run_on(self, version) {
                    // It records no deferred change of its own: nothing to drop.
                    self.close_dropped_step();
                    return Err(error);
                }
                1
            }
        };
        self.written_in(step, &ran);
        Ok(AloneReport { blocks, version })
    }
}

/// A system a test world keeps from one run to the next: its node, with the version its last
/// run compared with, the cursors of its inboxes and its deadline; none for a system left out
/// (of the authority, in a world whose authority is elsewhere), which keeps its rank.
struct KeptSystem {
    decl: &'static SystemDecl,
    rank: NodeRank,
    node: Option<StageNode>,
}

/// A world of the types a test declares, and those of the socle: what a system is tested on
/// alone. It is a `World` (`Deref`), with `run` to play a system and apply its changes. It
/// keeps each system it ran, so that a run compares with the one before, as in a graph; when
/// the mode of authority of the world or its types change, it builds them again for them.
pub struct TestWorld {
    world: World,
    /// The systems kept, gathered for the preparation of the world.
    systems: GraphSystems,
    kept: Vec<KeptSystem>,
    /// The mode of authority the systems kept were built for.
    mode: AuthorityCheck,
    /// The freeze of the types the systems kept were built for (`FrozenTypes::stamp`).
    stamp: u64,
}

impl TestWorld {
    /// A world of the components of `components` and of the resources and events of
    /// `resources`, made with `rules`.
    pub fn new(
        components: &[&'static ComponentSet],
        resources: &[&'static ResourceSet],
        rules: &EcsRules,
    ) -> Result<Self, EcsError> {
        let mut registry = TypeRegistry::new();
        for set in components {
            registry.declare(set);
        }
        for set in resources {
            registry.declare_resources(set);
        }
        let types = registry.freeze()?;
        let world = World::new(&types, rules)?;
        Ok(Self {
            systems: GraphSystems::new(world.id(), &types),
            mode: world.authority_check(),
            stamp: types.stamp(),
            world,
            kept: Vec::new(),
        })
    }

    /// Plays `system` alone (`run_alone_at`, at the rank it was first given, or else the rank
    /// after those of the systems kept), then applies its deferred changes
    /// (`World::write_queued_now`).
    pub fn run(&mut self, system: &'static SystemDecl) -> Result<ApplyReport, EcsError> {
        let rank = match self
            .kept
            .iter()
            .find(|kept| core::ptr::eq(kept.decl, system))
        {
            Some(kept) => kept.rank,
            None => self.free_rank()?,
        };
        self.run_alone_at(system, rank)?;
        self.world.write_queued_now()
    }

    /// Plays `system` alone at the rank `rank` of the graph of the test world
    /// (`GraphSlot::TESTS`), as `World::run_system_alone_at` does, its node kept: built at its
    /// first run for the mode of authority and the types of the world (every system kept built
    /// again when one of them changed since: each then runs as at its first run), the systems
    /// kept checked as one graph (`GraphSystems::check`), the world prepared again for every
    /// system kept and the node bound at each. Its deferred changes wait for `write_queued_now`.
    /// A system of the authority in a world whose authority is elsewhere is left out: it does
    /// not run, and `left_out` lists it. `ecs.bind_wrong_value` when another system holds the
    /// rank.
    pub fn run_alone_at(
        &mut self,
        system: &'static SystemDecl,
        rank: NodeRank,
    ) -> Result<AloneReport, EcsError> {
        if self.world.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.world.authority_check() != self.mode || self.world.types().stamp() != self.stamp {
            self.rebuild()?;
        }
        let at = match self.kept.iter().position(|kept| kept.rank == rank) {
            Some(at) if core::ptr::eq(self.kept[at].decl, system) => at,
            Some(_) => return Err(EcsError::BindWrongValue),
            None => {
                let built = self.world.build_alone(system, rank)?;
                self.systems.add(rank, system, &built)?;
                // The systems kept are one graph: a refusal leaves it as it was.
                if let Err(refused) = self.systems.check() {
                    self.systems.remove(rank);
                    return Err(refused);
                }
                let node = (!built.left_out()).then_some(built.node);
                self.kept.push(KeptSystem {
                    decl: system,
                    rank,
                    node,
                });
                self.kept.len() - 1
            }
        };
        if self.kept.get(at).is_some_and(|kept| kept.node.is_none()) {
            // Left out: it does not run.
            return Ok(AloneReport::left_out(self.world.version));
        }
        // Every system kept named: none of their writers is retired.
        self.world
            .prepare_graph(GraphSlot::TESTS, &self.systems, Preparation::Replace)?;
        let node = self
            .kept
            .get_mut(at)
            .and_then(|kept| kept.node.as_mut())
            .ok_or(EcsError::NodeNotBound)?;
        self.world.run_node_alone(node, GraphSlot::TESTS, rank)
    }

    /// Builds every system kept again, at its rank, for the mode of authority and the types of
    /// the world now: the graph they make is replaced whole, or nothing changes.
    fn rebuild(&mut self) -> Result<(), EcsError> {
        let mut systems = GraphSystems::new(self.world.id(), self.world.types());
        let mut kept = Vec::with_capacity(self.kept.len());
        for old in &self.kept {
            let built = self.world.build_alone(old.decl, old.rank)?;
            systems.add(old.rank, old.decl, &built)?;
            kept.push(KeptSystem {
                decl: old.decl,
                rank: old.rank,
                node: (!built.left_out()).then_some(built.node),
            });
        }
        systems.check()?;
        self.systems = systems;
        self.kept = kept;
        self.mode = self.world.authority_check();
        self.stamp = self.world.types().stamp();
        Ok(())
    }

    /// Gives the types of the world the keys of `types`, as a host does when the code of the
    /// game is reloaded (`World::rekey`): the nodes of the systems kept, which hold shares of
    /// the storage, are let go first, then every system kept is built again for the types the
    /// world then has, so that it still runs; then the refusal, if any, is said.
    ///
    /// The freeze the world has already gives an empty report and touches nothing, the systems
    /// kept as they are. A step open is refused (`ecs.step_open`) before any node is let go.
    /// A refusal of the new keys (`ecs.rekey_refused`, or `ecs.binding_open` while a binding
    /// lives) leaves the world as it was, but its systems are built again all the same: each
    /// then runs as at its first run, its own state started again, as after
    /// `set_authority_check`; the refusal is what is said, a system that cannot be built then
    /// fails again at its next run. New keys taken, a building of a system that fails gives its
    /// own error (a type the new freeze does not have, `ecs.unknown_type`, or a rule of the
    /// classes), never one of those of a refusal: the world then holds the new types, and each run gives
    /// that error again until new keys for which every system kept can be built.
    pub fn rekey(&mut self, types: &FrozenTypes) -> Result<RekeyReport, EcsError> {
        if types.stamp() == self.world.types().stamp() {
            return Ok(RekeyReport::default());
        }
        if self.world.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        for kept in &mut self.kept {
            kept.node = None;
        }
        let rekeyed = self.world.rekey(types);
        let rebuilt = self.rebuild();
        let report = rekeyed?;
        rebuilt.map(|()| report)
    }

    /// Sets the mode of authority of the world as a host does (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25
    /// point 32 (b)): the nodes of the systems kept, bound to the world, are let go first, the
    /// mode set (`World::set_authority_check`, refused while a graph is bound), then every
    /// system kept built again for it, or, refused, for the mode the world keeps. The mode the
    /// world is in changes nothing, unless a mode received through the rules waits: set, the
    /// mode replaces it, as on the world.
    pub fn set_authority_check(&mut self, mode: AuthorityCheck) -> Result<(), EcsError> {
        if self.world.authority_check() == mode && self.world.authority_check_waiting().is_none() {
            return Ok(());
        }
        for kept in &mut self.kept {
            kept.node = None;
        }
        // Taken or refused (a graph bound elsewhere), the systems kept are built again for the
        // mode the world then holds, so that they still run; then the refusal, if any, is said.
        let set = self.world.set_authority_check(mode);
        let rebuilt = self.rebuild();
        set.and(rebuilt)
    }

    /// Prepares the world for the graph of the test world (`GraphSlot::TESTS`) with no system,
    /// as a host does that compiles its graph again without them: their writers and their
    /// readers are retired, their deadlines forgotten. The systems kept stay kept: the next run
    /// prepares the world with them again.
    pub fn prepare_without_systems(&mut self) -> Result<(), EcsError> {
        let none = GraphSystems::new(self.world.id(), self.world.types());
        self.world
            .prepare_graph(GraphSlot::TESTS, &none, Preparation::Replace)
    }

    /// The rank after those of the systems kept.
    fn free_rank(&self) -> Result<NodeRank, EcsError> {
        let next = self
            .kept
            .iter()
            .map(|kept| kept.rank.0.saturating_add(1))
            .max()
            .unwrap_or(0);
        if next == u32::MAX {
            return Err(EcsError::Full);
        }
        Ok(NodeRank(next))
    }

    /// The systems of the authority left out, by their stable names: those a world whose
    /// authority is elsewhere does not run.
    pub fn left_out(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.systems.left_out()
    }

    /// The world, the systems kept given back.
    pub fn into_world(self) -> World {
        self.world
    }
}

impl core::fmt::Debug for TestWorld {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TestWorld")
            .field("world", &self.world.id())
            .field("systems", &self.kept.len())
            .finish()
    }
}

impl Deref for TestWorld {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

impl DerefMut for TestWorld {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU64, Ordering};

    use super::TestWorld;
    use crate::deferred::AuthorityCheck;
    use crate::registry::rules::small_test_facts;
    use crate::{EcsError, EcsRules};

    /// The runs of `beat`.
    static BEATS: AtomicU64 = AtomicU64::new(0);

    #[crate::system(module = "bench", always)]
    fn beat() {
        BEATS.fetch_add(1, Ordering::Relaxed);
    }

    /// A mode refused while a graph is bound elsewhere leaves the systems kept running in the
    /// mode the world keeps, the refusal said (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 25 point 34 (f)).
    #[test]
    fn a_mode_refused_leaves_the_systems_kept_running() -> Result<(), EcsError> {
        let mut world = TestWorld::new(&[], &[], &EcsRules::with_rules(small_test_facts()))?;
        world.run(&BEAT)?;
        let before = BEATS.load(Ordering::Relaxed);
        let bound = world.storage_binding()?.share();
        assert_eq!(
            world.set_authority_check(AuthorityCheck::Remote),
            Err(EcsError::AuthorityWhileBound)
        );
        assert_eq!(world.authority_check(), AuthorityCheck::Off);
        drop(bound);
        world.run(&BEAT)?;
        assert_eq!(BEATS.load(Ordering::Relaxed), before + 1);
        assert_eq!(world.left_out().count(), 0);
        Ok(())
    }

    /// The runs of `pace`.
    static PACES: AtomicU64 = AtomicU64::new(0);

    #[crate::system(module = "bench", always)]
    fn pace() {
        PACES.fetch_add(1, Ordering::Relaxed);
    }

    /// The mode the bench is in, set while a mode received through the rules waits, replaces
    /// that mode, as on the world: nothing waits any more, and the system the bench keeps,
    /// built again, still runs (`003-architecture-crates-identites-et-stockage.md` precision 25 point 34 (c)).
    #[test]
    fn the_current_mode_set_replaces_the_one_that_waits() -> Result<(), EcsError> {
        let rules = EcsRules::with_rules(small_test_facts());
        let mut world = TestWorld::new(&[], &[], &rules)?;
        // A system kept: its node holds its share of the world, a graph bound.
        world.run(&PACE)?;
        world.apply_rules(&EcsRules {
            authority_check: AuthorityCheck::Remote,
            ..rules
        })?;
        assert_eq!(
            world.authority_check_waiting(),
            Some(AuthorityCheck::Remote)
        );
        let before = PACES.load(Ordering::Relaxed);
        world.set_authority_check(AuthorityCheck::Off)?;
        assert_eq!(world.authority_check_waiting(), None);
        assert_eq!(world.authority_check(), AuthorityCheck::Off);
        world.run(&PACE)?;
        assert_eq!(PACES.load(Ordering::Relaxed), before + 1);
        assert_eq!(world.left_out().count(), 0);
        Ok(())
    }
}
