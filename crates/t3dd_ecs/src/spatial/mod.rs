//! The placement and the hierarchy (docs/design/ecs.md §3.12, §3.18): a module of the socle,
//! which the scene, the rendering, the physics, the sound and the network all read.
//!
//! - **The components**: `Placement` (local, what an author edits), `GlobalPlacement` (in the
//!   world, an affine placement that carries the shear), `ParentLink` (the link to the parent),
//!   `HierarchyLinks` (the links of a tree, kept by the world), `HierarchyDepth` (the depth, the
//!   key that groups the rows of a depth in their own chunks). `Placement`, `ParentLink` and
//!   `GlobalPlacement` are `predicted`; `GlobalPlacement`, `HierarchyLinks` and `HierarchyDepth`
//!   are `derived`.
//! - **The table of the hierarchy** (`HierarchyTable`, a resource), kept by an observer of the
//!   structure at the points of application: the order of the walk of the whole forest, in
//!   pages, and the forest by node number; a change of structure pays for what moves only.
//! - **The propagation** (`PROPAGATE`, the system `spatial.propagate`, phase `react`,
//!   `predicted` and `derived`): the entities alone by chunks, the trees in series by dirty
//!   subtrees or by depths, the form chosen at each step by the costs calibrated on the machine
//!   (`calibrate_propagation`); the same result to the bit in both forms.
//! - **The jump**: the switch of `Placement` (`World::mark_jump_now`).
//! - **The link `spatial.parent`**: the hierarchy read as a link (`World::parent_of`,
//!   `World::for_each_child`), and a parent given at a place among the siblings
//!   (`World::set_parent_now`).
//!
//! The module is of the socle: every registry declares its types and its table first
//! (`SPATIAL_TYPES`, `SPATIAL_RESOURCES`), and the creation of every world places the table
//! and its keeper (docs/design/ecs.md amendment 27 point 6). A world without a parent anywhere
//! pays nothing for the hierarchy: only its entities alone that move are computed.

mod calibrate;
mod keeper;
mod links;
mod placement;
mod propagate;
mod rows;
mod table;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod tests;

pub use crate::registry::error::ParentRefusal;
pub use calibrate::calibrate_propagation;
pub use links::{ChildPlace, PARENT_LINK_NAME};
pub use placement::{
    GLOBAL_PLACEMENT_BYTES, GlobalPlacement, HIERARCHY_LINKS_BYTES, HierarchyDepth, HierarchyLinks,
    PARENT_LINK_BYTES, PLACEMENT_BYTES, ParentLink, Placement,
};
pub use propagate::{PROPAGATE, Propagation, PropagationForm, PropagationState, propagate};
pub use table::{HIERARCHY_ACCOUNT, HierarchyStatus, HierarchyTable, PropagationCosts};

use t3dd_alloc::declare_account;

use crate::entity::world::World;
use crate::registry::decl::{Component, ComponentSet};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::resource::{Resource, ResourceSet};
use crate::settings::SpatialRules;
use keeper::HierarchyKeeper;

/// The name of the module of the placement and the hierarchy.
pub const SPATIAL_MODULE: &str = "spatial";

/// The types of components of the module `spatial`.
pub static SPATIAL_TYPES: ComponentSet = ComponentSet {
    module: SPATIAL_MODULE,
    components: &[
        Placement::DECL,
        GlobalPlacement::DECL,
        ParentLink::DECL,
        HierarchyLinks::DECL,
        HierarchyDepth::DECL,
    ],
};

/// The resources of the module `spatial`: the table of the hierarchy.
pub static SPATIAL_RESOURCES: ResourceSet = ResourceSet {
    module: SPATIAL_MODULE,
    resources: &[HierarchyTable::DECL],
    events: &[],
};

/// What the module places in every world being made, before its first entity (the keepers of
/// the socle, docs/design/ecs.md amendment 27 point 6): its table and its keeper, when the
/// types of the world hold the module and its table; nothing for types built by hand without
/// them, whose propagation then refuses to be built (`UnknownType`).
pub(crate) fn keep_in_every_world(world: &mut World) -> Result<(), EcsError> {
    if !holds_module(world.types()) {
        return Ok(());
    }
    world.keep_hierarchy()
}

/// Whether the frozen types `types` hold every type of the module and its table: what the
/// keeper of every world and the foundation of the step both ask.
pub(crate) fn holds_module(types: &FrozenTypes) -> bool {
    keeper::SpatialKeys::of(types).is_some()
        && types.resources().key_of::<HierarchyTable>().is_some()
}

/// What takes the rules of `ecs.spatial.*` when a version of the settings changes that set, or
/// when the copies of the settings are installed (the sets of the socle, amendment 27 point 8):
/// nothing for a world without the table of the hierarchy.
pub(crate) fn take_spatial_rules(world: &mut World) -> Result<(), EcsError> {
    match world.apply_spatial_rules() {
        Ok(_) | Err(EcsError::UnknownType | EcsError::NoComponent) => Ok(()),
        Err(error) => Err(error),
    }
}

impl World {
    /// Keeps the hierarchy of this world: places its table (`HierarchyTable`) and registers the
    /// observer of the structure that keeps it, after the observers already registered. The
    /// creation of every world whose types hold the module calls it, before its first entity:
    /// a second call does nothing. `UnknownType` when the types of the world do not hold the
    /// module `spatial`.
    pub fn keep_hierarchy(&mut self) -> Result<(), EcsError> {
        if keeper::SpatialKeys::of(self.types()).is_none() {
            return Err(EcsError::UnknownType);
        }
        if self.resource::<HierarchyTable>().is_ok() {
            return Ok(());
        }
        let account = declare_account(HIERARCHY_ACCOUNT).map_err(|_| EcsError::NoMemoryAccount)?;
        // The pages of the table follow the rule of the chunks of the world.
        let page_bytes = usize::try_from(self.rules().chunk_target()).unwrap_or(usize::MAX);
        self.insert_resource(HierarchyTable::new(page_bytes, account))?;
        self.add_structure_observer(Box::new(HierarchyKeeper));
        Ok(())
    }

    /// What the table of the hierarchy and the propagation counted.
    pub fn hierarchy_status(&self) -> Result<HierarchyStatus, EcsError> {
        Ok(self.resource::<HierarchyTable>()?.status())
    }

    /// Applies the rules of `ecs.spatial.*` the world reads (`World::spatial_rules`) to its
    /// propagation, at the boundary where a version of the settings changed them; returns
    /// them.
    pub fn apply_spatial_rules(&mut self) -> Result<SpatialRules, EcsError> {
        let rules = self.spatial_rules()?;
        let mut table = self.resource_mut::<HierarchyTable>()?;
        if table.rules != rules {
            table.rules = rules;
        }
        Ok(rules)
    }
}
