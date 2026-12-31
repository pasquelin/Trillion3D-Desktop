//! The rule of the scope `all` on the descriptors of the systems (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2):
//! a system not `predicted` writes no type `predicted`, neither in value nor in structure; a
//! system `predicted` writes only types and resources `predicted` (its outputs dated and made
//! unique — effects, topics, commands sent — apart). `frame.resim.enable` reads it, and each
//! compilation of a graph of a world in that scope: what a going back gives back is then
//! exactly what the resimulation plays again. The world applies it itself: to every graph it is
//! prepared for while its window is open in that scope, and to the graphs it was prepared for
//! before, when the scope opens.

use crate::entity::world::World;
use crate::registry::ComponentKey;
use crate::registry::error::{EcsError, RollbackScopeRefusal};
use crate::registry::frozen::FrozenTypes;
use crate::resource::ResourceKey;
use crate::rollback::RollbackScope;
use crate::stage::{AccessList, BuiltSystem, GraphSlot, GraphSystems, SystemClasses};

/// Checks the systems `systems`, built on the types `types`, against the rule of the scope
/// `all`; the first system that breaks it, in their order, is said. Nothing allocated but the
/// lists of the types each writes, made once per call.
pub fn check_rollback_all_scope(
    types: &FrozenTypes,
    systems: &[&BuiltSystem],
) -> Result<(), RollbackScopeRefusal> {
    let systems = systems
        .iter()
        .map(|built| (built.name, built.classes, &built.accesses));
    check_systems(types, systems)
}

/// `check_rollback_all_scope`, of each system its name, its classes and what it accesses.
fn check_systems<'a>(
    types: &FrozenTypes,
    systems: impl Iterator<Item = (&'static str, SystemClasses, &'a AccessList)>,
) -> Result<(), RollbackScopeRefusal> {
    let predicted = |key: ComponentKey| types.decl(key).is_ok_and(|decl| decl.predicted);
    let predicted_resource = |key: ResourceKey| {
        types
            .resources()
            .decl(key)
            .is_some_and(|decl| decl.predicted)
    };
    let name = |key: ComponentKey| types.decl(key).map_or("", |decl| decl.desc.stable_name);
    let mut written = Vec::new();
    let mut resources = Vec::new();
    for (system, classes, accesses) in systems {
        written.clear();
        accesses.components_written(&mut written);
        let touches = accesses.touches();
        let structure = accesses.writes_structure();
        if classes.predicted {
            if let Some(&key) = written
                .iter()
                .chain(touches.unwrap_or(&[]))
                .find(|key| !predicted(**key))
            {
                return Err(RollbackScopeRefusal::PredictedWritesOther {
                    system,
                    ty: name(key),
                });
            }
            resources.clear();
            accesses.resources_written(&mut resources);
            if let Some(&key) = resources.iter().find(|key| !predicted_resource(**key)) {
                return Err(RollbackScopeRefusal::PredictedWritesOther {
                    system,
                    ty: types
                        .resources()
                        .decl(key)
                        .map_or("", |decl| decl.desc.stable_name),
                });
            }
            if structure && touches.is_none() {
                return Err(RollbackScopeRefusal::PredictedStructureUnsaid { system });
            }
        } else {
            if let Some(&key) = written
                .iter()
                .chain(touches.unwrap_or(&[]))
                .find(|key| predicted(**key))
            {
                return Err(RollbackScopeRefusal::UnpredictedWriter {
                    system,
                    ty: name(key),
                });
            }
            resources.clear();
            accesses.resources_written(&mut resources);
            if let Some(&key) = resources.iter().find(|key| predicted_resource(**key)) {
                return Err(RollbackScopeRefusal::UnpredictedWriter {
                    system,
                    ty: types
                        .resources()
                        .decl(key)
                        .map_or("", |decl| decl.desc.stable_name),
                });
            }
            if structure && touches.is_none() {
                return Err(RollbackScopeRefusal::UnpredictedStructureUnsaid { system });
            }
        }
    }
    Ok(())
}

impl World {
    /// The first rule of the scope `all` the graph of `systems` breaks, if any. Out of a frame.
    pub(crate) fn scope_all_broken(&self, systems: &GraphSystems) -> Option<RollbackScopeRefusal> {
        let systems = systems
            .systems()
            .map(|system| (system.name(), system.classes(), system.accesses()));
        check_systems(&self.cells.types, systems).err()
    }

    /// Refuses a graph that breaks the rule (`broken`) while the window is open in the scope
    /// `all`: a graph is judged before it replaces another.
    pub(crate) fn refuse_broken_graph(
        &self,
        broken: Option<RollbackScopeRefusal>,
    ) -> Result<(), EcsError> {
        match broken {
            Some(why) if self.rollback.active && self.rollback.scope == RollbackScope::All => {
                Err(EcsError::RollbackScopeRefused(why))
            }
            _ => Ok(()),
        }
    }

    /// Keeps what the graph `graph`, just prepared, breaks of the rule: read when the scope
    /// `all` opens, so that a graph prepared before is judged too.
    pub(crate) fn note_broken_graph(
        &mut self,
        graph: GraphSlot,
        broken: Option<RollbackScopeRefusal>,
    ) {
        let kept = &mut self.rollback.broken_graphs;
        kept.retain(|(slot, _)| *slot != graph);
        kept.extend(broken.map(|why| (graph, why)));
    }

    /// Refuses the scope `all` when a graph the world is prepared for breaks its rule.
    pub(crate) fn refuse_broken_graphs(&self) -> Result<(), EcsError> {
        match self.rollback.broken_graphs.first() {
            Some(&(_, why)) => Err(EcsError::RollbackScopeRefused(why)),
            None => Ok(()),
        }
    }
}
