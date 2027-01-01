//! The placement and the hierarchy (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12, §3.18): a module of the socle,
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
//! and its keeper (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 6). A world without a parent anywhere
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
#[cfg(feature = "rollback")]
pub(crate) use calibrate::{changed_from, make_tree, tick_of};
#[cfg(feature = "rollback")]
pub(crate) use keeper::SpatialKeys;
pub use links::{ChildPlace, PARENT_LINK_NAME};
pub use placement::{
    GLOBAL_PLACEMENT_BYTES, GlobalPlacement, HIERARCHY_LINKS_BYTES, HierarchyDepth, HierarchyLinks,
    PARENT_LINK_BYTES, PLACEMENT_BYTES, ParentLink, Placement,
};
pub use propagate::{PROPAGATE, Propagation, PropagationForm, PropagationState, propagate};
#[cfg(feature = "rollback")]
pub(crate) use rows::write_row;
pub(crate) use table::DEEPEST;
pub use table::{HIERARCHY_ACCOUNT, HierarchyStatus, HierarchyTable, PropagationCosts};

use t3dd_alloc::declare_account;

use crate::entity::world::{World, WorldCells};
use crate::registry::decl::{Component, ComponentSet};
use crate::registry::error::EcsError;
use crate::resource::{Resource, ResourceSet};
use crate::settings::EcsSpatialSettings;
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

/// What takes the rules of `ecs.spatial.*` when a version of the settings changes that set (the
/// sets of the socle, `007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 8).
pub(crate) fn take_spatial_rules(world: &mut World) -> Result<(), EcsError> {
    world.apply_spatial_rules().map(|_| ())
}

impl World {
    /// Keeps the hierarchy of this world: places its table (`HierarchyTable`) and registers the
    /// observer of the structure that keeps it, after the observers already registered. The
    /// creation of every world calls it, before its first entity, every registry holding the
    /// module (the keepers of the socle, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 6): a second call
    /// does nothing. The keeper asks for the entities that changed place only while its table
    /// holds a node: a world without a tree writes none.
    pub(crate) fn keep_hierarchy(&mut self) -> Result<(), EcsError> {
        if self.resource::<HierarchyTable>().is_ok() {
            return Ok(());
        }
        let account = declare_account(HIERARCHY_ACCOUNT).map_err(|_| EcsError::NoMemoryAccount)?;
        // The pages of the table follow the rule of the chunks of the world.
        let page_bytes = usize::try_from(self.rules().chunk_target()).unwrap_or(usize::MAX);
        self.insert_resource(HierarchyTable::new(page_bytes, account))?;
        self.add_structure_observer(Box::new(HierarchyKeeper));
        self.apply.moved.keeper_rests(true);
        Ok(())
    }

    /// What the table of the hierarchy and the propagation counted.
    pub fn hierarchy_status(&self) -> Result<HierarchyStatus, EcsError> {
        Ok(self.resource::<HierarchyTable>()?.status())
    }

    /// Applies the rules of `ecs.spatial.*` the world reads (`World::spatial_rules`) to its
    /// propagation, at the boundary where a version of the settings changed them; returns
    /// them.
    pub fn apply_spatial_rules(&mut self) -> Result<EcsSpatialSettings, EcsError> {
        let rules = self.spatial_rules()?;
        set_spatial_rules(&self.cells, rules)?;
        Ok(rules)
    }
}

/// Gives the propagation and the keeper of the world of `cells` the rules `rules`, through the
/// cell of the table: written only when they differ. A rule read at the next plan, never an
/// input of a row: the version of the table is not raised.
pub(crate) fn set_spatial_rules(
    cells: &WorldCells,
    rules: EcsSpatialSettings,
) -> Result<(), EcsError> {
    let key = cells.types.resources().key_or_unknown::<HierarchyTable>()?;
    let (mut table, _) = cells.write_resource::<HierarchyTable>(key)?;
    if table.rules != rules {
        table.rules = rules;
    }
    Ok(())
}
