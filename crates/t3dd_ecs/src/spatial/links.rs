//! The hierarchy read as the link `spatial.parent` (docs/design/ecs.md §3.18): a tool reads
//! the links of an entity one way, whether they are pairs of a type of link or the hierarchy.
//! The child is the source of the link, its parent the target; the sources of a target are its
//! children, in the order of their attachment. Read only: a parent is changed by its link
//! (`World::set_parent_now`, or the deferred writer).

use t3dd_reflect::Reflect;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{HierarchyLinks, ParentLink};
use crate::spatial::rows::read_row;

/// The stable name of the link of the hierarchy, as `entity.relation.list` shows it: the name
/// of `ParentLink`, read from its declaration.
pub const PARENT_LINK_NAME: &str = ParentLink::DECL.stable_name();

impl World {
    /// The keys of the module `spatial`; `UnknownType` when it is not declared.
    fn spatial_keys(&self) -> Result<SpatialKeys, EcsError> {
        SpatialKeys::of(self.types()).ok_or(EcsError::UnknownType)
    }

    /// The parent of `entity`, if it has one: the target of its link `spatial.parent`.
    pub fn parent_of(&self, entity: EntityHandle) -> Result<Option<EntityHandle>, EcsError> {
        let keys = self.spatial_keys()?;
        Ok(read_row::<ParentLink>(&self.cells, keys.parent, entity)?.map(|link| link.parent))
    }

    /// Calls `f` with each child of `parent`, in the order of their attachment: the sources of
    /// its link `spatial.parent`, as `for_each_source` gives those of a type of link, with the
    /// link of each as its payload. No allocation.
    pub fn for_each_child(
        &self,
        parent: EntityHandle,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        let keys = self.spatial_keys()?;
        let link = ParentLink { parent };
        let mut child = read_row::<HierarchyLinks>(&self.cells, keys.links, parent)?
            .and_then(|links| links.first_child);
        while let Some(at) = child {
            f(at, &link);
            child = read_row::<HierarchyLinks>(&self.cells, keys.links, at)?
                .and_then(|links| links.next_sibling);
        }
        Ok(())
    }

    /// Gives `child` the parent `parent`, or none, at once: its link taken off, then given
    /// again, two changes of structure the keeper of the hierarchy follows; the child is
    /// attached last among the children of its parent. A link refused (a cycle, a parent that
    /// is not live) is taken off by the keeper and counted. An exclusive node, a tool or a
    /// test.
    pub fn set_parent_now(
        &mut self,
        child: EntityHandle,
        parent: Option<EntityHandle>,
    ) -> Result<(), EcsError> {
        let keys = self.spatial_keys()?;
        if self.has(child, keys.parent)? {
            self.remove_now(child, keys.parent)?;
        }
        if let Some(parent) = parent {
            self.insert_now(child, ParentLink { parent })?;
        }
        Ok(())
    }
}
