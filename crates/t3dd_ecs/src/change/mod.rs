//! The detection of change (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6): versions per type, column, chunk and
//! row, rebasing, `written_in`, the structure log. Lot L4.
//!
//! **The versions.** Each node of the graph of a step has a version: the base of the step
//! plus its rank (`TaskContext::version`). It comes neither from a clock nor from a shared
//! counter: the same steps give the same versions, at one worker as at 64. A change is marked
//! at the version of the node that makes it.
//!
//! **Four levels, one mechanism.** The version of a type (on the cache line of the borrow
//! counter of its store), of a column, of a chunk, and of a row for a type marked by row. A
//! reader that finds the version of a type at or below its last version reads nothing more;
//! it goes down to the columns of a type that moved, and to the chunks of a column that moved.
//! A write that changes nothing marks nothing.
//!
//! **The step.** Node 1 of a step opens it (`World::open_step`), at the base of its versions;
//! the end of the step closes it by its write summary (`World::written_in`), which says
//! whether the step wrote; a run that fails leaves it by `World::abandon_step`. A share of the
//! storage is never taken inside a step, and a step never opens while a binding of the storage
//! lives. Between two steps, the boundary has a version of its own, the end of the step
//! before, which the next step does not hold: the changes made at once there (the commands of
//! the boundary, a loader) are marked at it.
//!
//! **What a reader outside the game reads** — an inspector, a subscription, a view of
//! debugging — through `World::changed_rows`, `World::log_since` or a query that only reads:
//! its own version, kept by itself; it writes nothing, neither a mark, nor a version, nor the
//! version of a system, so that it never changes the simulation.

pub(crate) mod log;
pub(crate) mod marks;
mod rows;
pub(crate) mod step;
pub(crate) mod told;

pub use log::{LogRead, LogReaderId};
pub use rows::{ChangedRows, ChangedRowsReport};
pub use step::{NodeSet, RemovalsAfter, UnnamedWrites};

/// A version of the world: the base of a step plus the rank of a node. 64 bits never wrap (at
/// a million a second, more than 500 000 years).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct WorldVersion(pub u64);

impl WorldVersion {
    /// The version after it; the last version stays the last (never reached, see above).
    #[inline]
    #[must_use]
    pub const fn next(self) -> Self {
        WorldVersion(self.0.saturating_add(1))
    }
}

/// The versions of a step, from its base, included, to the base of the next step, excluded:
/// the base plus the count of nodes of its graph.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct VersionRange {
    /// The first version.
    pub start: WorldVersion,
    /// The version past the last.
    pub end: WorldVersion,
}

impl VersionRange {
    /// The `nodes` versions from `start`, included: the one writing of a range of versions (the
    /// last version stays the last). No nodes: an empty range at `start`.
    #[inline]
    #[must_use]
    pub const fn starting(start: WorldVersion, nodes: u64) -> Self {
        Self {
            start,
            end: WorldVersion(start.0.saturating_add(nodes)),
        }
    }

    /// The step of `nodes` versions just after `version`: from the version after it, included.
    /// No nodes: an empty range there.
    #[inline]
    #[must_use]
    pub const fn after(version: WorldVersion, nodes: u64) -> Self {
        Self::starting(version.next(), nodes)
    }

    /// Whether `version` is in the range.
    pub const fn contains(&self, version: WorldVersion) -> bool {
        version.0 >= self.start.0 && version.0 < self.end.0
    }
}
