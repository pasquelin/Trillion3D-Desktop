//! What the tests of lot L4 share: the bound of time, the wait for a condition, and machines
//! given rather than read (the settings of the workers are in `workers`).

use core::time::Duration;

use t3dd_topology::CpuTopology;

/// The bound of time of a test: past it, the test fails instead of hanging.
pub const LIMIT: Duration = Duration::from_secs(120);

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    crate::bound::within_limit(LIMIT, body)
}

/// The bound of a wait for a condition: shorter than `LIMIT`, so that a condition never met
/// fails with its own message.
pub const UNTIL_LIMIT: Duration = Duration::from_secs(60);

/// Waits until `done`, at most `UNTIL_LIMIT` (`poll`): whether it came.
pub fn until(done: impl FnMut() -> bool) -> bool {
    crate::poll::until_within(UNTIL_LIMIT, done)
}

/// A machine of `cores` cores of one level, given rather than read.
pub fn one_level(cores: u16) -> CpuTopology {
    CpuTopology::given_one_level(cores).unwrap_or_else(|error| panic!("a test topology: {error}"))
}
