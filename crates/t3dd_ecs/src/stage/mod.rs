//! The systems, their accesses and their nodes (docs/design/ecs.md §3.9). Lot L6a.
//!
//! A system is a function annotated by `#[system]`, whose parameters are real types of the
//! engine — `Query<'_, D, F>`, `ResourceRead<'_, T>`, `ResourceWrite<'_, T>`,
//! `EventInbox<'_, E>`, `EventOutbox<'_, '_, E>`, `&mut DeferredWriter<'_>`, `Random<'_>`,
//! `WakeAt<'_>`, `RowsAdded<'_, T>`, or a grouping that derives `SystemNeeds`. The macro reads
//! no meaning in the signature: each parameter writes its accesses through the trait
//! `SystemNeed` when the system is built, out of a frame.
//!
//! - **Built for one place of one graph** (`SystemDecl::build`, `SystemSetup` with the rank of
//!   the node): its accesses (`AccessList`), its activation, its node. Two accesses that
//!   contradict each other are refused there (`ecs.access_contradiction`).
//! - **Prepared, then bound**: the compiler of the graph gathers its systems
//!   (`GraphSystems`); the binder calls `World::prepare_systems` (a writer per node that
//!   records deferred changes and a reader per inbox, both by graph and rank, the types and
//!   resources each node writes, kept per graph) then `World::storage_binding`, where each
//!   node takes its share.
//! - **Planned and run**: the plan of a node compares, in one read per type, resource or event
//!   it reads, the versions with those of its last run, and gives the blocks of its first query,
//!   or none; the scheduler alone cuts them; each task borrows its stores without waiting and
//!   calls the function on its range. A system that records deferred changes is called once
//!   per block, with the writer of that block: the order of application depends neither on the
//!   workers nor on the cutting. A system whose parameter is taken whole (a resource written,
//!   an inbox, the rows added, a second query that writes) is one task over all its blocks:
//!   two of its tasks at once would refuse each other the borrow, or read or write the same
//!   rows twice.
//! - **Alone**: `World::run_system_alone` plays the same plan and run on the calling thread;
//!   `TestWorld` makes a world of the types of a test, and keeps its systems in its own graph.
//!
//! ```
//! use t3dd_ecs::{
//!     Component, EcsError, EcsFacts, EcsRules, Query, ResourceSet, TestWorld, component_set,
//!     system,
//! };
//! use t3dd_reflect::Reflect;
//!
//! #[derive(Clone, Copy, Default, Reflect, Component)]
//! #[reflect(name = "demo.position")]
//! struct Position {
//!     x: f32,
//! }
//!
//! #[derive(Clone, Copy, Default, Reflect, Component)]
//! #[reflect(name = "demo.speed")]
//! struct Speed {
//!     x: f32,
//! }
//!
//! static DEMO: t3dd_ecs::ComponentSet = component_set!(demo: Position, Speed);
//!
//! #[system(module = "demo")]
//! fn advance(mut movers: Query<'_, (&mut Position, &Speed)>) -> Result<(), EcsError> {
//!     movers.for_each_chunk(|view| {
//!         let (mut positions, speeds) = view.split();
//!         positions.write_tracked_with(speeds, |p, s| Position { x: p.x + s.x });
//!     })
//! }
//!
//! # fn main() -> Result<(), EcsError> {
//! # let facts = EcsFacts { l1d_bytes: Some(32 * 1024), page_bytes: 4096, allowed_bytes: 1 << 30,
//! #     returns_to_system: true, memory_budget_bytes: 1 << 29, max_backlog_ticks: 16,
//! #     step_nanos: 8_333_333 };
//! let mut world = TestWorld::new(&[&DEMO], &[], &EcsRules::with_rules(facts))?;
//! let mover = world.create_now(&mut t3dd_ecs::ReflectedValues(&[
//!     (Position::DECL, &Position { x: 1.0 }),
//!     (Speed::DECL, &Speed { x: 2.0 }),
//! ]))?;
//! world.run(&ADVANCE)?;
//! let mut positions = t3dd_ecs::query::QueryState::<&Position>::new(world.types())?;
//! let moved = world.query(&mut positions, t3dd_ecs::change::WorldVersion(0))?.get(mover)?.x;
//! assert_eq!(moved, 3.0);
//! # Ok(())
//! # }
//! ```
//!
//! # Refused at compile time
//!
//! The refusals of the compiler are checked by their error code; those of the macros by their
//! message too, in the tests of `t3dd_ecs_macros`.
//!
//! A parameter that is not one:
//!
//! ```compile_fail,E0277
//! #[t3dd_ecs::system(module = "demo")]
//! fn count(_count: u32) {}
//! ```
//!
//! A query of a type that is not a component:
//!
//! ```compile_fail,E0277
//! #[t3dd_ecs::system(module = "demo")]
//! fn read(_query: t3dd_ecs::Query<'_, &String>) {}
//! ```
//!
//! A function that is more than a plain one (its message is checked by the tests of the
//! macros, the qualifiers of safety with it):
//!
//! ```compile_fail
//! #[t3dd_ecs::system(module = "demo")]
//! async fn think() {}
//! ```
//!
//! A type `authored` or `replicated` marked by chunk only:
//!
//! ```compile_fail
//! #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
//! #[reflect(name = "demo.health")]
//! #[component(role = "authored", tracking = "chunks")]
//! struct Health(u32);
//! ```
//!
//! ```compile_fail
//! #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
//! #[reflect(name = "demo.health")]
//! #[component(replicated, tracking = "chunks")]
//! struct Health(u32);
//! ```
//!
//! A type `authored` that is not `Clone`, named in the words of the world:
//!
//! ```compile_fail,E0277
//! #[derive(Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
//! #[reflect(name = "demo.health")]
//! #[component(role = "authored")]
//! struct Health(u32);
//! ```
//!
//! A field that cannot be compared bit by bit, in a component that compares its rows:
//!
//! ```compile_fail,E0277
//! #[derive(Clone, Copy, Default, PartialEq, t3dd_reflect::Reflect)]
//! #[reflect(name = "demo.inner")]
//! struct Inner(u32);
//!
//! #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
//! #[reflect(name = "demo.outer")]
//! struct Outer(Inner);
//! ```

mod access;
mod alone;
mod decl;
mod graph;
mod need;
mod node;
#[doc(hidden)]
pub mod support;
#[cfg(test)]
mod tests;

pub use access::{Access, AccessKey, AccessList, conflicts};
pub use alone::{AloneReport, TestWorld};
pub use decl::{Activation, BuiltSystem, PhaseName, SystemDecl, SystemOrder, SystemSetup};
pub use graph::{GraphSlot, GraphSystems};
pub(crate) use need::KeptReader;
pub use need::{
    InboxNeed, NeedBuild, NeedPlan, QueryNeed, RowsAdded, RowsAddedNeed, RunCtx, SystemNeed, WakeAt,
};
pub use node::{ExclusiveRun, SystemBody};
