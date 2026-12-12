//! What the tests of lot L4 share: the run under the bound of a test, the wait for a condition, and
//! machines given rather than read (the settings of the workers are `SchedulerConfig::for_tests`).

#[path = "../wait/mod.rs"]
mod wait;

pub use crate::bound::within;
pub use wait::until;

pub use t3dd_topology::test_support::one_level_machine as one_level;
