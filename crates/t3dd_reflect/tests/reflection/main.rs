//! The tests of the reflection (docs/design/ecs.md §12, lot L1), in one binary that shares
//! its types: descriptors written by hand, without derivation, as any crate may write them.

mod allocation;
mod contract;
mod fingerprints;
mod frames;
mod inputs;
#[cfg(feature = "serde")]
mod json;
mod kinds;
mod paths;
mod provided;
mod reader;
mod recorder;
mod refusals;
mod trace;
mod types;
mod values;
mod variants;

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;
