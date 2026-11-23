//! The registry of the types of components, its freeze, the graph of the archetypes, the
//! detached columns, the values of the settings of the world and its errors
//! (docs/design/ecs.md §3.4, §3.5, §3.8, §9).

pub(crate) mod archetype;
pub(crate) mod decl;
pub(crate) mod detached;
pub(crate) mod error;
pub(crate) mod frozen;
pub(crate) mod rules;

/// Whether this build has the option `rollback`: read once, when the types are frozen.
pub const ROLLBACK_BUILT: bool = cfg!(feature = "rollback");

/// Whether this build has the option `replication`: the row marks a type `replicated`
/// imposes exist only then.
pub const REPLICATION_BUILT: bool = cfg!(feature = "replication");

/// The marker of the option `replication`, read by its code (the freeze of a type
/// `replicated`): in the bytes of a build if and only if that code is (frame.md §12).
#[cfg(feature = "replication")]
pub(crate) const REPLICATION_MARKER: &str = "t3dd-option:t3dd_ecs:replication";

/// The key of a type of component in this build: its rank in the frozen registry (order of
/// the modules, then stable names). Local to a build: it never leaves the process, neither in
/// a fingerprint, nor in a document, nor on the network. 65 535 types at most: a format.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ComponentKey(pub(crate) u16);

impl ComponentKey {
    /// The number of the key.
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// The key as an index of a table.
    pub(crate) const fn index(self) -> usize {
        // Widening: exact.
        self.0 as usize
    }
}

/// The number of an archetype in its world: its rank of creation, which depends only on the
/// sequence of changes applied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ArchetypeId(pub(crate) u32);

impl ArchetypeId {
    /// The number.
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// The number as an index of a table.
    pub(crate) fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}
