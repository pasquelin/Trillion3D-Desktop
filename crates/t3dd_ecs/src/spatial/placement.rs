//! The components of the placement (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12): the local placement an author
//! edits, the global placement the propagation deduces, the link to the parent, and the links
//! of the hierarchy the world keeps; the composition of a placement under its parent; the
//! shear; the jump.

use t3dd_math::{Mat3, Quat, Vec3, WorldAffine, WorldPosition};
use t3dd_reflect::Reflect;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::query::TrackedMut;
use crate::registry::decl::{Component, ComponentDecl, GroupKey, Role, Tracking};
use crate::registry::error::EcsError;

/// The placement of an entity relative to its parent, or to the world for an entity without
/// one: a position in `f64` (a child may be far from its parent without a loss), a rotation and
/// a scale on each axis. What an author edits. Its size: `PLACEMENT_BYTES`.
///
/// A node of a tree without one has the neutral placement (`Placement::default()`): a group
/// is at the place of its parent, a root without one at the origin of the world
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 4). An entity without a parent nor a child and
/// without one is not computed.
///
/// Its switch is the bit of the jump, reversed: off, the entity jumped since the last
/// publication (a respawn, a load) and is not slid from its former place; on otherwise, as at
/// the birth of an entity: a birth is no jump, its appearance is a flag of the publication
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 7). `World::mark_jump_now` turns it off.
#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
#[reflect(name = "spatial.placement", version = 1, default)]
pub struct Placement {
    /// The position, in metres, relative to the parent.
    pub position: WorldPosition,
    /// The rotation, relative to the parent.
    pub rotation: Quat,
    /// The scale on each axis, applied before the rotation.
    pub scale: Vec3,
}

impl Default for Placement {
    /// At the origin of its parent, not turned, not scaled.
    fn default() -> Self {
        Self {
            position: WorldPosition::ORIGIN,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

/// The placement of an entity in the world, deduced from the placements of its ancestors: a
/// position in `f64` and a linear part in `f32` that carries the rotation, the scale and the
/// shear a child turned under a parent scaled unevenly takes. Written by the propagation and by
/// the keeper of the hierarchy (an entity that leaves every tree, a node given one again), never
/// by a game; an entity without `Placement` and without a tree is written by no one. Its size:
/// `GLOBAL_PLACEMENT_BYTES`.
#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
#[reflect(name = "spatial.global_placement", version = 1, default)]
pub struct GlobalPlacement {
    /// The position in the world, in metres.
    #[reflect(read_only)]
    pub position: WorldPosition,
    /// The linear part in the world: rotation, scale and shear, by columns.
    #[reflect(read_only)]
    pub linear: Mat3,
}

impl Default for GlobalPlacement {
    /// At the origin of the world, not turned, not scaled.
    fn default() -> Self {
        Self {
            position: WorldPosition::ORIGIN,
            linear: Mat3::IDENTITY,
        }
    }
}

impl GlobalPlacement {
    /// The global placement of an entity without a parent: its own placement, in the world.
    #[inline]
    pub fn of_root(local: &Placement) -> Self {
        Self {
            position: local.position,
            linear: Mat3::from_scale_rotation(local.scale, local.rotation),
        }
    }

    /// The global placement of an entity placed `local` under a parent placed `self` in the
    /// world: `linear = parent.linear · (R · S)`, `position = parent.position + parent.linear ·
    /// local.position`. The linear part is composed in `f32`; only the position is made in
    /// `f64`, the parent's matrix widened for it. The one composition of the engine: the two
    /// forms of the propagation and the recursive computation all call it, so that they agree
    /// to the bit.
    #[inline]
    pub fn then_local(&self, local: &Placement) -> Self {
        self.as_parent().place(local)
    }

    /// This placement made ready to place children under it: its matrix widened to `f64` once,
    /// for all of them (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 9).
    #[inline]
    pub(crate) fn as_parent(&self) -> ParentFrame {
        ParentFrame {
            linear: self.linear,
            affine: WorldAffine::from_parts(
                self.linear.to_cols_array().map(f64::from),
                self.position,
            ),
        }
    }

    /// Whether the linear part is sheared: whether the dot product of two of its normed
    /// columns passes `tolerance` (`ecs.spatial.shear_tolerance`) in magnitude. A column of
    /// zero length shears nothing: it is orthogonal to every other.
    pub fn is_sheared(&self, tolerance: f64) -> bool {
        f64::from(self.linear.shear()) > tolerance
    }
}

/// A global placement made ready to place children under it: its linear part, and the same
/// widened to `f64` with its position, once for all its children. `GlobalPlacement::then_local`
/// goes through it: the one composition of the engine, to the bit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParentFrame {
    linear: Mat3,
    affine: WorldAffine,
}

impl ParentFrame {
    /// The global placement of a child placed `local` under this parent.
    #[inline]
    pub(crate) fn place(&self, local: &Placement) -> GlobalPlacement {
        GlobalPlacement {
            position: self.affine.transform_point(local.position),
            linear: self
                .linear
                .mul_mat3(Mat3::from_scale_rotation(local.scale, local.rotation)),
        }
    }
}

/// The link of an entity to its parent: its placement is then relative to the parent's. Read
/// as the link `spatial.parent` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18): the child is its source, the
/// parent its target. A parent destroyed detaches its children; a link that would close a
/// cycle, or name an entity that is not live, is refused and taken off.
///
/// It changes only through an application (`World::set_parent_now`, `World::insert_now`, the
/// deferred writer): a query that writes it is refused when the code compiles
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 11):
///
/// ```compile_fail,E0080
/// fn reparent(types: &t3dd_ecs::FrozenTypes) {
///     let _ = t3dd_ecs::query::QueryState::<&mut t3dd_ecs::spatial::ParentLink>::new(types);
/// }
/// let _ = reparent as fn(&t3dd_ecs::FrozenTypes);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
#[reflect(name = "spatial.parent", version = 1, default)]
pub struct ParentLink {
    /// The parent.
    pub parent: EntityHandle,
}

impl Default for ParentLink {
    /// The link to nothing (`EntityHandle::DANGLING`): what a value read through the
    /// reflection starts from, before its parent is read; left so, it is refused.
    fn default() -> Self {
        Self {
            parent: EntityHandle::DANGLING,
        }
    }
}

/// The links of an entity in its hierarchy, kept by the world at the point of application
/// (never written by a system, nor by a game: its fields are read, never set): its first child,
/// its next and previous siblings in the order of their attachment, and its node number in the
/// table of the hierarchy, stable from its attachment to its leaving every tree
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 1 (b)). Carried by the entities of a tree only: an
/// entity without a parent nor a child carries none. Its size: `HIERARCHY_LINKS_BYTES`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "spatial.hierarchy_links", version = 1, default)]
pub struct HierarchyLinks {
    /// The first child.
    #[reflect(read_only)]
    first_child: Option<EntityHandle>,
    /// The next sibling.
    #[reflect(read_only)]
    next_sibling: Option<EntityHandle>,
    /// The previous sibling.
    #[reflect(read_only)]
    previous_sibling: Option<EntityHandle>,
    /// Its node number in the table of the hierarchy.
    #[reflect(read_only)]
    node: u32,
}

impl HierarchyLinks {
    /// The links the keeper of the hierarchy writes.
    pub(crate) const fn new(
        first_child: Option<EntityHandle>,
        siblings: (Option<EntityHandle>, Option<EntityHandle>),
        node: u32,
    ) -> Self {
        Self {
            first_child,
            next_sibling: siblings.1,
            previous_sibling: siblings.0,
            node,
        }
    }

    /// The first child.
    pub const fn first_child(&self) -> Option<EntityHandle> {
        self.first_child
    }

    /// The next sibling, in the order of attachment.
    pub const fn next_sibling(&self) -> Option<EntityHandle> {
        self.next_sibling
    }

    /// The previous sibling, in the order of attachment.
    pub const fn previous_sibling(&self) -> Option<EntityHandle> {
        self.previous_sibling
    }

    /// Its node number in the table of the hierarchy.
    pub const fn node(&self) -> u32 {
        self.node
    }
}

/// The depth of an entity in its tree, 0 for a root: the key that groups the rows of the
/// archetypes of the nodes of trees, so that a chunk holds the rows of one depth only, which
/// the propagation by depths writes while it reads their parents in the chunks of the depth
/// before (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 1). Kept by the world, with the links.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "spatial.hierarchy_depth", version = 1, default)]
pub struct HierarchyDepth(#[reflect(read_only)] u16);

impl HierarchyDepth {
    /// The depth `depth`.
    pub(crate) const fn new(depth: u16) -> Self {
        Self(depth)
    }

    /// The depth: 0 for a root.
    pub const fn value(&self) -> u16 {
        self.0
    }
}

impl GroupKey for HierarchyDepth {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

/// Fixed (format): the bytes of a `Placement`, three `f64`, a quaternion and a vector of
/// `f32` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12); checked when the crate compiles.
pub const PLACEMENT_BYTES: usize = 56;

/// Fixed (format): the bytes of a `GlobalPlacement`, three `f64` and a 3 × 3 matrix of `f32`.
pub const GLOBAL_PLACEMENT_BYTES: usize = 64;

/// Fixed (format): the bytes of a `ParentLink`, one handle.
pub const PARENT_LINK_BYTES: usize = 8;

/// Fixed (format): the bytes of `HierarchyLinks`, three optional handles and a node number
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 1 (b): no more than the 32 of the tree and the rank).
pub const HIERARCHY_LINKS_BYTES: usize = 28;

const _: () = assert!(size_of::<Placement>() == PLACEMENT_BYTES);
const _: () = assert!(size_of::<GlobalPlacement>() == GLOBAL_PLACEMENT_BYTES);
const _: () = assert!(size_of::<ParentLink>() == PARENT_LINK_BYTES);
const _: () = assert!(size_of::<HierarchyLinks>() == HIERARCHY_LINKS_BYTES);

impl Component for Placement {
    /// Its switch says the jump: off at birth, so that the few rows that jumped are the ones
    /// switched on, and a walk of the rows switched on skips the chunks where none jumped
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 7). Its companion is `GlobalPlacement`: an entity
    /// placed has its place in the world from its birth (point 15).
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Placement>()
        .with_role(Role::Authored)
        .with_tracking(Tracking::Rows)
        .toggled()
        .switched_off_at_birth()
        .predicted::<Placement>()
        .with_companion::<GlobalPlacement>();
}

impl Component for GlobalPlacement {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<GlobalPlacement>()
        .with_role(Role::Derived)
        .with_tracking(Tracking::Rows)
        .predicted::<GlobalPlacement>();
}

impl Component for ParentLink {
    /// It changes only through an application, each replacement that changes its parent
    /// recorded (`StructureKind::Replace`), which the keeper of the hierarchy reads as an
    /// attachment (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 11): a write in place is refused when
    /// the code compiles.
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<ParentLink>()
        .with_role(Role::Authored)
        .with_tracking(Tracking::Rows)
        .predicted::<ParentLink>()
        .replace_recorded::<ParentLink>();
}

impl Component for HierarchyLinks {
    /// Out of the fingerprints (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 21 (b)): every field it
    /// holds — the first child, the next and the previous sibling, the node number — says the
    /// order of the siblings or a place in the table, which is not a simulated state; the
    /// keeper rebuilds it from `ParentLink`, which is fingerprinted.
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<HierarchyLinks>()
        .with_role(Role::Derived)
        .with_tracking(Tracking::Rows)
        .out_of_fingerprints();
}

impl Component for HierarchyDepth {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<HierarchyDepth>()
        .with_role(Role::Derived)
        .with_tracking(Tracking::Rows)
        .with_group_key::<HierarchyDepth>();
}

crate::query::same_bits_by_parts!(fields Placement { position, rotation, scale });
crate::query::same_bits_by_parts!(fields GlobalPlacement { position, linear });
crate::query::same_bits_by_parts!(fields ParentLink { parent });
crate::query::same_bits_by_parts!(fields HierarchyLinks {
    first_child,
    next_sibling,
    previous_sibling,
    node,
});
crate::query::same_bits_by_parts!(wrapping HierarchyDepth);

/// Fixed (format): the value of the switch of `Placement` that says « it jumped », as its
/// declaration says it: the value it does not take at birth (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31
/// point 21). Every reader of the jump reads it here, or in the declaration.
pub(crate) const JUMPED: bool = Placement::DECL.switched_off_at_birth;

impl World {
    /// Marks that `entity` jumped (a respawn, a load): the switch of its `Placement` set to
    /// « jumped », read by the publication with its row, which does not slide it from its
    /// former place, and cleared after it (`clear_jump_now`). Returns whether the bit changed.
    /// `NoComponent` for an entity without a placement.
    pub fn mark_jump_now(&mut self, entity: EntityHandle) -> Result<bool, EcsError> {
        let key = self.spatial_key::<Placement>()?;
        self.set_enabled_now(entity, key, JUMPED)
    }

    /// Clears the bit of the jump of `entity`, once its row is published: its switch back to
    /// its value at birth. Returns whether the bit changed.
    pub fn clear_jump_now(&mut self, entity: EntityHandle) -> Result<bool, EcsError> {
        let key = self.spatial_key::<Placement>()?;
        self.set_enabled_now(entity, key, !JUMPED)
    }

    /// Whether `entity` jumped since its bit was last cleared.
    pub fn jumped(&self, entity: EntityHandle) -> Result<bool, EcsError> {
        let key = self.spatial_key::<Placement>()?;
        Ok(self.is_enabled(entity, key)? == JUMPED)
    }
}

impl TrackedMut<'_, Placement> {
    /// Marks that the entity of the row jumped, from a system (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27
    /// point 7): its switch set to « jumped », the row marked once, only when the bit changes;
    /// whether it did. The publication reads it with the row, and the propagation marks the
    /// global placement of the row even when its value does not change (`015-plan-de-tests-et-de-mesures.md` precision 31 point
    /// 43).
    pub fn mark_jump(&mut self) -> bool {
        self.set_toggle(JUMPED)
    }
}
