//! The entities and the world that holds them (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.3, §3.9): the handle of
//! an entity, the entity recorded for creation, the table of the entities, the stores keyed by
//! entity, the stores of the links, the observers of the structure, the bundles of values,
//! and the world with its storage shared with the nodes of the graphs.

mod bundle;
pub(crate) mod keyed;
pub(crate) mod observer;
mod pages;
pub(crate) mod pairs;
pub(crate) mod table;
pub(crate) mod world;

use core::num::NonZeroU32;

use t3dd_base::RawHandle;

pub use bundle::{BundleVisitor, ComponentBundle, ReflectedValues};

/// Where the entry of the entity index `index` lies in a table cut in parts of `per_part`
/// entries (at least one): its part, and its place in the part. The table of the entities and
/// the tables of pages index their entries so.
fn part_and_place(index: u32, per_part: u32) -> (usize, usize) {
    let part = usize::try_from(index / per_part).unwrap_or(usize::MAX);
    let at = usize::try_from(index % per_part).unwrap_or(usize::MAX);
    (part, at)
}

t3dd_base::define_handle! {
    /// The handle of an entity: an index and a generation, eight bytes, `Option` included.
    /// Every read by a handle compares the generation: a handle whose entity was destroyed
    /// reads `Stale`, never another entity.
    pub struct EntityHandle;
}

impl EntityHandle {
    /// The dangling reference: index `u32::MAX`, which the table never hands out, generation
    /// one. Every read by it is `Stale`, as for a stale handle, without a case of its own.
    pub const DANGLING: EntityHandle =
        EntityHandle::from_raw(RawHandle::new(u32::MAX, NonZeroU32::MIN));

    /// The handle of index `index` and of the first generation, as the tests name entities.
    #[cfg(test)]
    pub(crate) const fn first_of(index: u32) -> EntityHandle {
        EntityHandle::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }
}

/// An entity recorded for creation by a deferred writer, not created yet: a rank in the lane
/// of its writer. It receives its real handle at the point of application, in the order of
/// application. It can be used at once in the other deferred changes of its writer, but is
/// not an `EntityHandle`: nothing reads it.
///
/// ```compile_fail
/// fn read(entity: t3dd_ecs::EntityHandle) -> u32 {
///     entity.raw().index()
/// }
/// fn pending(entity: t3dd_ecs::PendingEntity) -> u32 {
///     read(entity)
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct PendingEntity(pub(crate) u32);

impl PendingEntity {
    /// The rank of the entity in the lane of its writer.
    pub const fn rank(self) -> u32 {
        self.0
    }
}
