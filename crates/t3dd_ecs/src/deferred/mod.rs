//! The deferred changes of structure, their order and their application (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
//! §3.8). Lot L5.
//!
//! During the systems, none changes the structure of the world: it records its changes in a
//! `DeferredWriter`, obtained for one block (`StorageShare::write_deferred`), in the lane of
//! its participant, without any shared operation. The key of a record is (rank of the system
//! in the graph, rank of the block in its plan, row in the block, rank of the record for that
//! row): it contains neither the worker nor the batch, so the cutting in batches, the workers
//! and the size of the chunks change nothing of the world.
//!
//! The changes are applied by three nodes per point of application (`apply_nodes`): the node
//! of plan (exclusive), one node per store of columns (parallel), and the node "entities and
//! log" (exclusive); a change recorded at the step k is visible to every node after that. The
//! commands a system sends (`DeferredWriter::send`) wait in its lanes for node 1 of the next
//! step (`World::drain_sent_commands`). A creation batch (`CreationBatch`) loads in bulk under a
//! budget, cut by counts or by the clock according to its origin (`BatchOrigin`).
//! `World::extract` takes entities out under the form a loading takes in. `ReduceInOrder` sums
//! floats the same way for any machine.
//!
//! Three generic points of hold, empty by default and without any code of an option: the
//! mode of authority of the world (`World::set_authority_check`), the sink of the rows a
//! store drops and the index it may hold (`RemovedRowSink`, `World::release_index`), and the
//! check of the records at the node of plan (`RecordCheck`). Beside that hook, the engine checks
//! the records of each system against what its declaration says it touches and destroys, in a
//! world whose authority is elsewhere and in the scope `all` of the going back (`reach`).
//!
//! ```
//! # use t3dd_ecs::{EcsError, TypeRegistry, World, EcsRules, EcsFacts};
//! # use t3dd_ecs::deferred::SystemId;
//! # use t3dd_tasks::NodeRank;
//! # fn main() -> Result<(), EcsError> {
//! # let facts = EcsFacts { l1d_bytes: Some(32 * 1024), page_bytes: 4096, allowed_bytes: 1 << 30,
//! #     returns_to_system: true, memory_budget_bytes: 1 << 29, max_backlog_ticks: 16,
//! #     step_nanos: 8_333_333 };
//! # let types = TypeRegistry::new().freeze()?;
//! let mut world = World::new(&types, &EcsRules::with_rules(facts))?;
//! let writer = world.add_writer(SystemId(NodeRank(3)))?;
//! world.begin_writes(writer, 1)?;
//! world.write_deferred(writer, 0, 0, &mut |deferred| {
//!     deferred.create(&mut t3dd_ecs::ReflectedValues(&[]));
//! })?;
//! let report = world.write_queued_now()?;
//! assert_eq!(report.created, 1);
//! # Ok(())
//! # }
//! ```

pub(crate) mod batch;
mod extract;
pub(crate) mod hooks;
pub(crate) mod lanes;
#[cfg(test)]
mod lanes_tests;
mod nodes;
pub(crate) mod plan;
pub(crate) mod reach;
mod reduce;
pub(crate) mod reference_table;
#[cfg(test)]
mod reference_table_tests;
pub(crate) mod sent;
#[cfg(test)]
mod test_chains;
pub(crate) mod values;
mod writer;
#[cfg(test)]
mod writer_tests;

pub use batch::{BatchGivenBack, BatchProgress, CreationBatch, SectionId};
pub use extract::{ExtractMode, ExtractReport, ExtractSelection};
pub use hooks::{
    AuthorityCheck, DeferredRecord, IndexFate, RecordCheck, RecordKind, RecordVerdict,
    RemovedRowSink, SystemId,
};
pub use lanes::WriterId;
pub use nodes::{ApplyNodes, ApplyPoint, TrimNodes, apply_nodes, trim_nodes};
pub use plan::ApplyReport;
pub use reduce::{PairwiseSum, ReduceInOrder, pairwise, pairwise_present};
pub(crate) use writer::HeldEvents;
pub use writer::{DeferredWriter, EntityTarget, PendingRange, QueryFilter};

// The names the journal lines of a refused change start with, each said from more than one place.

/// Fixed (format): the name of the line of a value whose reference to an entity lies deeper than
/// a path to a field can name.
pub(crate) const VALUE_REFUSED_LINE: &str = "world.value_refused";
/// Fixed (format): the name of the line of a stable identity already held.
pub(crate) const IDENTITY_REFUSED_LINE: &str = "world.identity_refused";
/// Fixed (format): the name of the line of a write of an entity of another machine.
pub(crate) const AUTHORITY_REFUSED_LINE: &str = "world.authority_refused";

/// The size of the cache of the deferred writer, for the test of its build setting.
#[cfg(test)]
pub(crate) use writer::CACHED_TYPES;
