//! The tests of the reflection (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md §12, lot L1), in one binary that shares
//! its types: descriptors written by hand, without derivation, as any crate may write them.

mod allocation;
mod combinations;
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
#[cfg(feature = "serde")]
mod same_refusals;
mod trace;
mod types;
mod values;
mod variants;

use t3dd_base::test_support::Outcome;
