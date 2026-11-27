//! The hierarchy read as the link `spatial.parent` (docs/design/ecs.md §3.18): a tool reads
//! the links of an entity one way, whether they are pairs of a type of link or the hierarchy.
//! The child is the source of the link, its parent the target; the sources of a target are its
//! children, in the order of their attachment. Read only: a parent is changed by its link
//! (`World::set_parent_now`, or the deferred writer).

use t3dd_reflect::Reflect;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::registry::decl::Component;
use crate::registry::error::{EcsError, ParentRefusal};
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{HierarchyLinks, ParentLink};
use crate::spatial::rows::read_row;
use crate::spatial::table::HierarchyTable;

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
            .and_then(|links| links.first_child());
        while let Some(at) = child {
            f(at, &link);
            child = read_row::<HierarchyLinks>(&self.cells, keys.links, at)?
                .and_then(|links| links.next_sibling());
        }
        Ok(())
    }

    /// Gives `child` the parent `parent`, or none, at once, at the place `place` among the
    /// children of its parent: its link taken off, then given again, two changes of structure
    /// the keeper of the hierarchy follows. An exclusive node, a tool or a test.
    ///
    /// The parent is checked first, and nothing changes when it is refused (docs/design/ecs.md
    /// amendment 29 point 7): `ParentRefused` with `NotLive`, `Itself`, `Descendant` (by a walk
    /// up from the parent, in its depth) or `TooDeep` (its depth, plus one, plus the height of
    /// the subtree of `child`, past what a depth can say); `NoSuchRow` for a sibling named by
    /// `place` that is not a live child of `parent`.
    ///
    /// # Errors
    ///
    /// The refusals above, before anything changes. An error of the storage between the two
    /// changes of structure leaves `child` without a parent: a single change, at `ecs-L7c`,
    /// takes that case away.
    pub fn set_parent_now(
        &mut self,
        child: EntityHandle,
        parent: Option<EntityHandle>,
        place: ChildPlace,
    ) -> Result<(), EcsError> {
        let keys = self.spatial_keys()?;
        if let Some(parent) = parent {
            self.check_parent(child, parent, keys)?;
            if let ChildPlace::Before(sibling) | ChildPlace::After(sibling) = place
                && (sibling == child
                    || !self.contains(sibling)
                    || self.parent_of(sibling)? != Some(parent))
            {
                return Err(EcsError::NoSuchRow);
            }
        }
        if self.has(child, keys.parent)? {
            self.remove_now(child, keys.parent)?;
        }
        if let Some(parent) = parent {
            self.resource_mut::<HierarchyTable>()?.placing = Some((child, place));
            let given = self.insert_now(child, ParentLink { parent });
            self.resource_mut::<HierarchyTable>()?.placing = None;
            given?;
        }
        Ok(())
    }

    /// Whether `parent` may be given to `child`: live, not `child`, not one of its descendants,
    /// and not so deep that the subtree of `child` would pass what a depth can say.
    fn check_parent(
        &self,
        child: EntityHandle,
        parent: EntityHandle,
        keys: SpatialKeys,
    ) -> Result<(), EcsError> {
        let refused = |refusal| Err(EcsError::ParentRefused(refusal));
        if !self.contains(parent) {
            return refused(ParentRefusal::NotLive);
        }
        if parent == child {
            return refused(ParentRefusal::Itself);
        }
        let mut depth = 0_u32;
        let mut at = parent;
        while let Some(up) = self.parent_of(at)? {
            if up == child {
                return refused(ParentRefusal::Descendant);
            }
            depth = depth.saturating_add(1);
            at = up;
        }
        let height = self.subtree_height(child, keys)?;
        if depth.saturating_add(1).saturating_add(height) > u32::from(u16::MAX) {
            return refused(ParentRefusal::TooDeep);
        }
        Ok(())
    }

    /// The height of the subtree of `root` in its tree, 0 for a node without a child: a walk of
    /// its links down and back up, without a list.
    fn subtree_height(&self, root: EntityHandle, keys: SpatialKeys) -> Result<u32, EcsError> {
        let links = |entity| read_row::<HierarchyLinks>(&self.cells, keys.links, entity);
        let mut deepest = 0_u32;
        let mut depth = 0_u32;
        let mut at = root;
        loop {
            if let Some(child) = links(at)?.and_then(|links| links.first_child()) {
                at = child;
                depth = depth.saturating_add(1);
                deepest = deepest.max(depth);
                continue;
            }
            loop {
                if at == root {
                    return Ok(deepest);
                }
                if let Some(next) = links(at)?.and_then(|links| links.next_sibling()) {
                    at = next;
                    break;
                }
                at = self.parent_of(at)?.ok_or(EcsError::NoSuchRow)?;
                depth = depth.saturating_sub(1);
            }
        }
    }
}

/// Where a child is attached among the children of its parent (docs/design/ecs.md amendment
/// 27 point 19).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChildPlace {
    /// The first child.
    First,
    /// The last child: the order of attachment.
    Last,
    /// Just before this sibling.
    Before(EntityHandle),
    /// Just after this sibling.
    After(EntityHandle),
}
