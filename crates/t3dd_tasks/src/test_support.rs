//! What the tests of the crates that run work on a scheduler share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids shared between crates;
//! `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` points 1 and 2, amendment 41 point 4; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md
//! amendment 39 point 1): the configuration and the scheduler of the tests, the scheduler without
//! workers, the port of end that keeps what comes back, the exclusive node of a closure and the
//! one that finishes, the parallel nodes that do nothing, always panic or panic as they bind, a
//! slot of graph reserved, a graph compiled, bound and installed, the names of the nodes of a
//! bound graph once installed, the traits of a task of the background of the frame family, and
//! the threads without the timekeeper, each written once.
//!
//! Exception (1) of the rule, named by `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1: the module is
//! declared under `cfg(any(test, feature = "test-support"))` alone, and
//! [`SchedulerConfig::for_tests`] with the constants it reads has only that condition, because
//! the tests of `t3dd_gpu_metal` build their configuration by it under the profile
//! `bridge-alloc`, which turns the debug assertions off to count the allocations, as they build
//! the graph of the images themselves (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4). Every other
//! aid lives in `aids`, declared under the two barriers of the rule, and is re-exported here.

use crate::{Count, SchedulerConfig, TaskSettings};

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
mod aids;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use aids::*;

// Exception (1) of the rule: under the barrier of the module alone, for the profile
// `bridge-alloc`, as `SchedulerConfig::for_tests`, which reads it.
/// Fixed (structure): the stack of each worker of a scheduler of the tests, small so that many
/// fit.
const TEST_STACK_BYTES: usize = 256 << 10;
// Exception (1) of the rule: under the barrier of the module alone, for the profile
// `bridge-alloc`, as `SchedulerConfig::for_tests`, which reads it.
/// Fixed (structure): the first arena of a task of a scheduler of the tests.
const TEST_ARENA_BYTES: usize = 64 << 10;

// Exception (1) of the rule (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1): under the barrier of the
// module alone, for the profile `bridge-alloc`, without debug assertions, under which the tests
// of `t3dd_gpu_metal` build their scheduler by it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4).
impl SchedulerConfig {
    /// The configuration of a scheduler of the tests: the speed probe off, `frame` workers of
    /// frame and `service` of service and no waited worker (`task.waited_workers`, a test of
    /// the waited workers asks them), as many places as they and one more thread take (never
    /// fewer than the lowest bound of `task.max_participants`), small stacks and arenas. A test
    /// that needs another field changes it on the value given back. The places of participant
    /// never grow once the scheduler started: a test that grows a family in play foresees its
    /// places at the start (`test_support::growing`).
    pub fn for_tests(frame: u32, service: u32) -> SchedulerConfig {
        let mut config = SchedulerConfig {
            frame_workers: Count::Set(frame),
            service_workers: Count::Set(service),
            waited_workers: 0,
            max_participants: Count::Set(
                frame
                    .saturating_add(service)
                    .saturating_add(1)
                    .max(*TaskSettings::MAX_PARTICIPANTS_RANGE.start()),
            ),
            stack_bytes_frame: TEST_STACK_BYTES,
            stack_bytes_service: TEST_STACK_BYTES,
            arena_initial_bytes: Some(TEST_ARENA_BYTES),
            ..SchedulerConfig::default()
        };
        config.throttle.probe = false;
        config.preparation.helper_stack_bytes = TEST_STACK_BYTES;
        config
    }
}
