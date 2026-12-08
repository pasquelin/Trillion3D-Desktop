//! The hierarchy read as the link `spatial.parent` (docs/design/ecs.md §3.18): a tool reads
//! the links of an entity one way, whether they are pairs of a type of link or the hierarchy.
//! The child is the source of the link, its parent the target; the sources of a target are its
//! children, in the order of their attachment. Read only: a parent is changed by its link
//! (`World::set_parent_now`, or the deferred writer).

use t3dd_reflect::Reflect;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::registry::ComponentKey;
use crate::registry::decl::Component;
use crate::registry::error::{EcsError, ParentRefusal};
use crate::spatial::placement::{HierarchyLinks, ParentLink};
use crate::spatial::rows::read_row;
use crate::spatial::table::HierarchyTable;

/// The stable name of the link of the hierarchy, as `entity.relation.list` shows it: the name
/// of `ParentLink`, read from its declaration.
pub const PARENT_LINK_NAME: &str = ParentLink::DECL.stable_name();

impl World {
    /// The key of `T`, a type of the module `spatial`: a single search of the types, for the
    /// one type a read needs; `UnknownType` when it is not declared.
    pub(super) fn spatial_key<T: Component>(&self) -> Result<ComponentKey, EcsError> {
        self.types().key_of::<T>().ok_or(EcsError::UnknownType)
    }

    /// The parent of `entity`, if it has one: the target of its link `spatial.parent`.
    pub fn parent_of(&self, entity: EntityHandle) -> Result<Option<EntityHandle>, EcsError> {
        self.parent_under(self.spatial_key::<ParentLink>()?, entity)
    }

    /// The parent of `entity`, its link read under `key`, the key of `ParentLink`.
    fn parent_under(
        &self,
        key: ComponentKey,
        entity: EntityHandle,
    ) -> Result<Option<EntityHandle>, EcsError> {
        Ok(read_row::<ParentLink>(&self.cells, key, entity)?.map(|link| link.parent))
    }

    /// Calls `f` with each child of `parent`, in the order of their attachment: the sources of
    /// its link `spatial.parent`, as `for_each_source` gives those of a type of link, with the
    /// link of each as its payload. No allocation.
    pub fn for_each_child(
        &self,
        parent: EntityHandle,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        let key = self.spatial_key::<HierarchyLinks>()?;
        let link = ParentLink { parent };
        let mut child = read_row::<HierarchyLinks>(&self.cells, key, parent)?
            .and_then(|links| links.first_child());
        while let Some(at) = child {
            f(at, &link);
            child = read_row::<HierarchyLinks>(&self.cells, key, at)?
                .and_then(|links| links.next_sibling());
        }
        Ok(())
    }

    /// Gives `child` the parent `parent`, or none, at once, at the place `place` among the
    /// children of its parent. A parent given or changed is one change of structure, which the
    /// keeper of the hierarchy follows: the link added, or replaced (`Replace`, `ParentLink`
    /// being `replace_recorded`). A child given the parent it has already, at another place
    /// among its siblings, has its link taken off, then given again: two changes of structure.
    /// An exclusive node, a tool or a test.
    ///
    /// The parent is checked first, and nothing changes when it is refused (docs/design/ecs.md
    /// amendment 29 point 7): `ParentRefused` with `NotLive`, `Itself`, `Descendant` (by a walk
    /// up the parents of the table, in the depth of the parent) or `TooDeep` (the depth of the
    /// parent, plus one, plus the height of the subtree of `child`, read in the slots of its
    /// run, past what a depth can say); `NoSuchRow` for a sibling named by `place` that is not
    /// a live child of `parent`.
    ///
    /// # Errors
    ///
    /// The refusals above, before anything changes. An error of the storage between the two
    /// changes of structure of a child placed again under its own parent leaves it without a
    /// parent.
    pub fn set_parent_now(
        &mut self,
        child: EntityHandle,
        parent: Option<EntityHandle>,
        place: ChildPlace,
    ) -> Result<(), EcsError> {
        let key = self.spatial_key::<ParentLink>()?;
        if let Some(parent) = parent {
            self.check_parent(child, parent)?;
            if let ChildPlace::Before(sibling) | ChildPlace::After(sibling) = place
                && (sibling == child
                    || !self.contains(sibling)
                    || self.parent_under(key, sibling)? != Some(parent))
            {
                return Err(EcsError::NoSuchRow);
            }
        }
        let held = self.parent_under(key, child)?;
        let Some(parent) = parent else {
            if held.is_some() {
                self.remove_now(child, key)?;
            }
            return Ok(());
        };
        // The link of the same parent replaced by its own bits records nothing: taken off first,
        // so that the keeper places the child again.
        if held == Some(parent) {
            self.remove_now(child, key)?;
        }
        self.resource_mut::<HierarchyTable>()?.placing = Some((child, place));
        let given = self.insert_now(child, ParentLink { parent });
        self.resource_mut::<HierarchyTable>()?.placing = None;
        given
    }

    /// Whether `parent` may be given to `child`: live, not `child`, not one of its descendants,
    /// and not so deep that the subtree of `child` would pass what a depth can say. Read in the
    /// table: the parents of `parent` up to its root, and the slots of the run of `child`.
    fn check_parent(&self, child: EntityHandle, parent: EntityHandle) -> Result<(), EcsError> {
        let refused = |refusal| Err(EcsError::ParentRefused(refusal));
        if !self.contains(parent) {
            return refused(ParentRefusal::NotLive);
        }
        if parent == child {
            return refused(ParentRefusal::Itself);
        }
        let table = self.resource::<HierarchyTable>()?;
        let below = table.number_of(child, &[]);
        let above = table.number_of(parent, &[]);
        if let (Some(below), Some(above)) = (below, above)
            && table.walks_up_to(above, below).0
        {
            return refused(ParentRefusal::Descendant);
        }
        let depth = above
            .and_then(|node| table.slot_of(node))
            .map_or(0, |slot| u32::from(slot.depth));
        // No subtree is higher than the deepest depth of the table, read without a walk: the
        // walk of the run of `child` is paid only when that bound could pass.
        let deepest = u32::from(table.deepest());
        let fits =
            |height: u16| depth.saturating_add(1).saturating_add(u32::from(height)) <= deepest;
        if !fits(table.depth()) && !fits(below.map_or(0, |node| table.height_of(node))) {
            return refused(ParentRefusal::TooDeep);
        }
        Ok(())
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
