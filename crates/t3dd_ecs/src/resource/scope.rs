//! Whose a resource is, and how each world makes its own
//! (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`).
//!
//! A game may play in two worlds at once (an authority and its mirror). Nothing is copied from
//! one to the other, and no module is installed twice: each world makes the resources of its
//! simulation at its birth, by a pure function of its seed and of its settings. What a module
//! places at its installation belongs to the session, in the world of the main track alone.

use core::any::Any;

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::SettingSetDecl;

use super::{FrozenResources, SettingsCopies};
use crate::entity::world::World;
use crate::identity::WorldSeed;
use crate::registry::error::EcsError;

/// How a world makes a resource at its birth: a pure function of `ResourceFacts`, so that two
/// worlds of the same seed and settings make the same value.
pub type ResourceMake = fn(&ResourceFacts<'_>) -> Box<dyn Any + Send + Sync>;

/// Whose a resource is.
#[derive(Clone, Copy, Debug, Default)]
pub enum ResourceScope {
    /// The session's: placed by the installation of its module in the world of the main track.
    /// No system of simulation of a pair reads it.
    #[default]
    Session,
    /// Each world's own, never compared: made by its function, or placed by the engine.
    World(Option<ResourceMake>),
    /// The simulation's: made by each world, compared between the two worlds of a pair.
    Simulation(ResourceMake),
}

impl ResourceScope {
    /// The function each world makes it by, if it has one.
    fn make(self) -> Option<ResourceMake> {
        match self {
            Self::Session | Self::World(None) => None,
            Self::World(Some(make)) | Self::Simulation(make) => Some(make),
        }
    }

    /// Whether both are of one kind; two functions are not compared.
    pub(super) fn same_kind(self, other: Self) -> bool {
        core::mem::discriminant(&self) == core::mem::discriminant(&other)
            && self.make().is_some() == other.make().is_some()
    }
}

/// What the making of a resource reads: the seed of its world and its settings, nothing else.
pub struct ResourceFacts<'a> {
    seed: WorldSeed,
    copies: &'a SettingsCopies,
}

impl ResourceFacts<'_> {
    /// The seed of the world.
    pub fn seed(&self) -> WorldSeed {
        self.seed
    }

    /// The settings of `set` as the world has them; its declared defaults for a world that holds
    /// no copy of them. Read those of the class `simulation` only: the others may differ between
    /// two worlds.
    pub fn settings<S: Reflect + Clone + Default>(&self, set: &'static SettingSetDecl) -> S {
        self.copies
            .copy_of(set)
            .and_then(|copy| value_as::<S>(copy))
            .cloned()
            .unwrap_or_default()
    }
}

impl World {
    /// Makes the resources each world has of its own, in the order of the modules that declare
    /// them: at the birth of the world, its seed and its settings placed, before its first step.
    ///
    /// # Errors
    ///
    /// `Busy` while the settings or a resource are borrowed.
    pub fn make_resources(&mut self) -> Result<(), EcsError> {
        self.make_resources_where(|_, _| true)
    }

    /// Makes again those the module `module` declares: when it is switched on.
    ///
    /// # Errors
    ///
    /// Those of `make_resources`.
    pub fn make_resources_of(&mut self, module: &str) -> Result<(), EcsError> {
        self.make_resources_where(|resources, key| resources.module(key) == Some(module))
    }

    fn make_resources_where(
        &mut self,
        wanted: impl Fn(&FrozenResources, super::ResourceKey) -> bool,
    ) -> Result<(), EcsError> {
        let resources = self.cells.types.resources();
        let seed = self
            .resource::<WorldSeed>()
            .map_or(WorldSeed([0, 0]), |seed| *seed);
        let copies = self
            .cells
            .settings
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let facts = ResourceFacts {
            seed,
            copies: &copies,
        };
        for key in resources.keys().filter(|&key| wanted(resources, key)) {
            let Some(make) = resources.decl(key).and_then(|decl| decl.scope.make()) else {
                continue;
            };
            let slot = self.cells.resources.slot(key)?;
            *slot.value.try_borrow_mut().map_err(|_| EcsError::Busy)? = Some(make(&facts));
            self.cells.note_write(key, slot, self.version);
        }
        Ok(())
    }
}
