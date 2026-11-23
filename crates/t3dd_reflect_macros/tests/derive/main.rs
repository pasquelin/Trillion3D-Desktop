//! The tests of `#[derive(Reflect)]` (docs/design/ecs.md §12, §14, lot L2), in one binary:
//! twins derived from the types the tests of `t3dd_reflect` write by hand, equal to them; a
//! type of each kind; the attributes of the editor; the catalog written out of the process.
//! The refusals at compile time are examples of documentation of the crate (`compile_fail`).

/// The types written by hand in the tests of the reflection, the very file: the derived
/// twins are compared with them, not with a copy.
#[path = "../../../t3dd_reflect/tests/reflection/types.rs"]
mod handwritten;

mod catalog;
mod compare;
mod derived;
mod kinds;
mod transfer;

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;
