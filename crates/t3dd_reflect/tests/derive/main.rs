//! The tests of `#[derive(Reflect)]` (docs/design/ecs.md §12, §14, lot L2), in one binary:
//! twins derived from the types the tests of `t3dd_reflect` write by hand, equal to them; a
//! type of each kind; the attributes of the editor; the catalog written out of the process.
//! The derivation comes through the re-export of `t3dd_reflect`. The refusals at compile
//! time are examples of documentation that must not compile (`src/derive_refusals.rs`).

/// The types written by hand in the tests of the reflection, the very file: the derived
/// twins are compared with them, not with a copy.
#[path = "../reflection/types.rs"]
mod handwritten;

/// The trace of a walk, from the tests of the reflection: two twins walk the same way.
#[path = "../reflection/trace.rs"]
mod trace;

mod catalog;
mod compare;
mod derived;
mod kinds;
mod transfer;

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;
