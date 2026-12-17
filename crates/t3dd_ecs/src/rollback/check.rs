//! The rule of the scope `all` on the descriptors of the systems (docs/design/ecs.md §3.17.2):
//! a system not `predicted` writes no type `predicted`, neither in value nor in structure; a
//! system `predicted` writes only types and resources `predicted` (its outputs dated and made
//! unique — effects, topics, commands sent — apart). `frame.resim.enable` reads it, and each
//! compilation of a graph of a world in that scope: what a going back gives back is then
//! exactly what the resimulation plays again.

use crate::registry::ComponentKey;
use crate::registry::frozen::FrozenTypes;
use crate::resource::ResourceKey;
use crate::stage::BuiltSystem;

/// Why a graph breaks the rule of the scope `all`: the system and the type in cause.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RollbackScopeRefusal {
    /// A system not `predicted` writes, creates, adds or removes a type `predicted`, or writes a
    /// resource `predicted`: what it writes would not be played again after a going back.
    UnpredictedWriter {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type.
        ty: &'static str,
    },
    /// A system not `predicted` changes the structure without saying what it touches
    /// (`touches(…)`): it may create or remove a type `predicted`.
    UnpredictedStructureUnsaid {
        /// The stable name of the system.
        system: &'static str,
    },
    /// A system `predicted` writes, creates, adds or removes a type that is not `predicted`:
    /// what it writes would not be given back by a going back.
    PredictedWritesOther {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type or of the resource.
        ty: &'static str,
    },
    /// A system `predicted` changes the structure without saying what it touches.
    PredictedStructureUnsaid {
        /// The stable name of the system.
        system: &'static str,
    },
    /// A system `predicted` that changes the structure, touches no type and destroys nothing:
    /// all it can do is make entities without a type `predicted`, which the scope `all` does
    /// not follow, so that a going back would leave them and the replay make them again.
    PredictedBirthUnfollowed {
        /// The stable name of the system.
        system: &'static str,
    },
}

impl RollbackScopeRefusal {
    /// The stable name of the system in cause.
    pub const fn system(&self) -> &'static str {
        match self {
            Self::UnpredictedWriter { system, .. }
            | Self::UnpredictedStructureUnsaid { system }
            | Self::PredictedWritesOther { system, .. }
            | Self::PredictedStructureUnsaid { system }
            | Self::PredictedBirthUnfollowed { system } => system,
        }
    }
}

/// Checks the systems `systems`, built on the types `types`, against the rule of the scope
/// `all`; the first system that breaks it, in their order, is said. Nothing allocated but the
/// lists of the types each writes, made once per call.
pub fn check_rollback_all_scope(
    types: &FrozenTypes,
    systems: &[&BuiltSystem],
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
    for system in systems {
        let accesses = &system.accesses;
        written.clear();
        accesses.components_written(&mut written);
        let touches = accesses.touches();
        let structure = accesses.writes_structure();
        if system.classes.predicted {
            if let Some(&key) = written
                .iter()
                .chain(touches.unwrap_or(&[]))
                .find(|key| !predicted(**key))
            {
                return Err(RollbackScopeRefusal::PredictedWritesOther {
                    system: system.name,
                    ty: name(key),
                });
            }
            resources.clear();
            accesses.resources_written(&mut resources);
            if let Some(&key) = resources.iter().find(|key| !predicted_resource(**key)) {
                return Err(RollbackScopeRefusal::PredictedWritesOther {
                    system: system.name,
                    ty: types
                        .resources()
                        .decl(key)
                        .map_or("", |decl| decl.desc.stable_name),
                });
            }
            if structure && touches.is_none() {
                return Err(RollbackScopeRefusal::PredictedStructureUnsaid {
                    system: system.name,
                });
            }
            if structure
                && touches.is_some_and(<[_]>::is_empty)
                && accesses.destroys_with().is_some_and(<[_]>::is_empty)
            {
                return Err(RollbackScopeRefusal::PredictedBirthUnfollowed {
                    system: system.name,
                });
            }
        } else {
            if let Some(&key) = written
                .iter()
                .chain(touches.unwrap_or(&[]))
                .find(|key| predicted(**key))
            {
                return Err(RollbackScopeRefusal::UnpredictedWriter {
                    system: system.name,
                    ty: name(key),
                });
            }
            resources.clear();
            accesses.resources_written(&mut resources);
            if let Some(&key) = resources.iter().find(|key| predicted_resource(**key)) {
                return Err(RollbackScopeRefusal::UnpredictedWriter {
                    system: system.name,
                    ty: types
                        .resources()
                        .decl(key)
                        .map_or("", |decl| decl.desc.stable_name),
                });
            }
            if structure && touches.is_none() {
                return Err(RollbackScopeRefusal::UnpredictedStructureUnsaid {
                    system: system.name,
                });
            }
        }
    }
    Ok(())
}
