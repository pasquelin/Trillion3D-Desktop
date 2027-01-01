//! Which systems simulate
//! (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
//! the world an authority plays beside its mirror runs these alone. The others only watch the
//! world, and play in the world of the main track, where the resources of the session are.

use super::access::AccessKey;
use super::decl::BuiltSystem;
use crate::query::AccessMode;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::resource::ResourceScope;

impl BuiltSystem {
    /// Whether the system simulates: it is `predicted`, exclusive, changes the structure, or
    /// writes a type that is not `cosmetic`, a resource not of the session, or an event not of
    /// presentation. A system `cosmetic` never does.
    ///
    /// # Errors
    ///
    /// `ecs.session_resource_in_simulation`: it simulates and reads or writes a resource of the
    /// session, which the world of an authority does not hold. An exclusive system declares no
    /// access: only the comparison of the two worlds catches it.
    pub fn simulates(&self, types: &FrozenTypes) -> Result<bool, EcsError> {
        if self.classes.cosmetic {
            return Ok(false);
        }
        let resources = types.resources();
        let of_session = |key| {
            resources
                .decl(key)
                .is_some_and(|decl| matches!(decl.scope, ResourceScope::Session))
        };
        let writes = self
            .accesses
            .iter()
            .filter(|access| access.mode == AccessMode::Write)
            .any(|access| match access.key {
                AccessKey::Component(key) => types.decl(key).is_ok_and(|decl| !decl.cosmetic),
                AccessKey::Resource(key) => !of_session(key),
                AccessKey::Event(key) => types
                    .events()
                    .decl(key)
                    .is_some_and(|decl| !decl.presentation),
                AccessKey::Added(_) | AccessKey::Structural => false,
            });
        let simulates = writes
            || self.classes.predicted
            || self.is_exclusive()
            || self.accesses.writes_structure();
        if !simulates {
            return Ok(false);
        }
        let refused = self.accesses.iter().find_map(|access| match access.key {
            AccessKey::Resource(key) if of_session(key) => Some(key),
            _ => None,
        });
        match refused {
            None => Ok(true),
            Some(key) => Err(EcsError::SessionResourceInSimulation {
                system: self.name,
                ty: resources.decl(key).map_or("", |decl| decl.desc.stable_name),
                module: resources.module(key).unwrap_or_default(),
            }),
        }
    }
}
