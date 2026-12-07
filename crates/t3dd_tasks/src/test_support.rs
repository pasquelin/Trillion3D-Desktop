//! What the tests of the crates that run work on a scheduler share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids shared between crates;
//! docs/design/core.md amendment 39 point 1): the scheduler of the tests, written once.

use t3dd_topology::CpuTopology;

use crate::{Count, NativeThreads, Scheduler, SchedulerConfig};

/// Fixed (structure): the stack of each worker of the scheduler of the tests, small so that many
/// fit.
const STACK_BYTES: usize = 256 << 10;
/// Fixed (structure): the first arena of a task of the scheduler of the tests.
const ARENA_BYTES: usize = 64 << 10;

/// The scheduler of a host of the tests, on the machine `topology` the test gives (`CpuTopology::given_one_level`,
/// for one): two workers of frame and one of service, small stacks.
pub fn test_scheduler(topology: &CpuTopology) -> Result<Scheduler, String> {
    Scheduler::start_with(&test_config(), topology, Box::new(NativeThreads))
        .map_err(|error| format!("the scheduler of the tests: {error}"))
}

/// The configuration of the scheduler of the tests: two workers of frame and one of service, at
/// most four participants, small stacks and arenas; a test that needs another changes its fields
/// (`SchedulerConfig { service_workers: Count::Set(2), ..test_config() }`).
pub fn test_config() -> SchedulerConfig {
    SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        max_participants: Count::Set(4),
        stack_bytes_frame: STACK_BYTES,
        stack_bytes_service: STACK_BYTES,
        arena_initial_bytes: Some(ARENA_BYTES),
        ..SchedulerConfig::default()
    }
}
