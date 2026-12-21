//! The queries and their walks (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7). Lot L4.
//!
//! A query declares what it reads (`&T`), writes (`&mut T`), asks if present (`Option<&T>`),
//! reads or sets the switch of (`Switch<T>`, `SwitchMut<T>`), and its filters: an entity must
//! have (`With<T>`) or not have (`Without<T>`) a type, a row must have changed since the last
//! run (`RowsChanged<T>`, `AnyRowsChanged<(A, B)>`), or its switch must be on (`Enabled<T>`). It
//! is a real type: its accesses are read through a trait when it is built (`QueryState::new`),
//! out of a frame.
//!
//! - **Matching**: the archetypes that match are kept, brought up to date by their number at
//!   each plan: only those made since are tested. No lookup by name.
//! - **Plan**: the node that holds the query gives the scheduler the count of chunks to walk,
//!   in the order of the query, and the rows they hold (`QueryState::plan`); the scheduler
//!   alone cuts them into ranges, one per task.
//! - **Window**: a parameter of a system may narrow the first query of its node to a window of
//!   rows in that order (`NeedPlan::narrow_rows`): the node plans the blocks it touches only, and
//!   each task walks its range of them, the rows of the first and of the last block cut.
//! - **Walks**: by runs of rows (`for_each_chunk`, `for_each_run`), with tracked writes (a row
//!   is marked only when its value changes); row by row (`for_each`), a row marked only when
//!   taken to write; only the rows changed since a version (`for_each_changed`); one group
//!   (`group`); one row by its handle (`get`).
//! - **Borrows**: the stores of the query are borrowed in shared mode for its life, its chunks
//!   one at a time, to write or to read, without waiting: a borrow refused is `Busy`, a defect
//!   of declaration, never a wait. When a query ends, the version of each type it changed is
//!   raised once (read first): one write per task and per type, never per row.
//! - **Order**: archetypes in their order of creation, chunks in the order of their rows
//!   (groups by key), rows in order: it depends only on the changes applied, never on the
//!   size of the chunks, the workers or the cutting.
//!
//! A query reads and writes the types of a column of the archetypes; it reads a keyed type
//! (lot L6a): `&T` by handle (`get`), `Option<&T>` by handle and row by row, its value found by
//! the entity of the row; it never writes one (its store is one cell the tasks of a node would
//! share). A link or a marker is filtered by `With` and `Without`. A row is written by its
//! handle through `get_mut`. A tracked write compares the bits of the values (`SameBits`), not
//! their equality: a NaN written back with its own bits marks nothing.
//!
//! ```
//! # use t3dd_ecs::query::{QueryState, RowsChanged};
//! # use t3dd_ecs::change::WorldVersion;
//! # fn walk(world: &mut t3dd_ecs::World, state: &mut QueryState<&t3dd_ecs::ReplicationGroup, RowsChanged<t3dd_ecs::ReplicationGroup>>) -> Result<u32, t3dd_ecs::EcsError> {
//! let mut seen = 0;
//! world.query(state, WorldVersion(0))?.for_each(|_group| seen += 1)?;
//! # Ok(seen)
//! # }
//! ```
//!
//! A query writes a type once: reading and writing it at once is refused when it is built.
//!
//! ```
//! # use t3dd_ecs::{EcsError, ReplicationGroup, TypeRegistry};
//! # use t3dd_ecs::query::QueryState;
//! # fn main() -> Result<(), EcsError> {
//! let types = TypeRegistry::new().freeze()?;
//! let refused = QueryState::<(&mut ReplicationGroup, &ReplicationGroup)>::new(&types);
//! assert!(matches!(refused, Err(EcsError::QueryRefused { .. })));
//! # Ok(())
//! # }
//! ```

mod access;
mod fetch;
mod filter;
mod same_bits;
mod state;
mod switch;
mod walk;
mod window;
mod write;

pub(crate) use access::absent_as_none;
pub use access::{AccessMode, RowAccess};
pub use filter::{AnyRowsChanged, Enabled, RowFilter, RowsChanged, With, Without};
pub use same_bits::SameBits;
pub(crate) use same_bits::same_bits_by_parts;
pub use state::QueryState;
pub use switch::{Switch, SwitchMut, SwitchRow, SwitchRowMut, SwitchRun, SwitchRunMut};
pub(crate) use walk::ROW_UNSAID;
pub use walk::{ChunkView, GroupInfo, GroupIter, GroupView, Query, QueryRun, RunRows};
pub(crate) use window::{RowCut, RowSpan, narrow_rows};
pub use write::{ChunkWrite, RowRef, TrackedMut};
