//! CPU topology detection and placement of critical threads.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md` (§3.3, §3.4, §3.21, §3.23,
//! §3.24 point 2, §3.25 point 3, §4; lot L1).
//!
//! What the process may use of the processor, by level of cores, read off the frame or
//! given (`read_topology`, `CpuTopology::from_description`); the rule of the numbers of
//! workers, a pure function replayed when that changes (`plan_workers`), with the domain of
//! each worker, the cores kept for the threads that occupy one, and how the frame workers are
//! placed (`placement_rule`); the energy state (`read_energy_state`); the classes of threads,
//! posed on the thread itself and read back (`apply_class_to_current_thread`,
//! `current_thread_class`); the speed probe against a bridled process, its loop, its length
//! and its factor (`run_probe_loop`), and the reading of the ratio of the levels of cores
//! measured at start (`read_level_ratio`).
//!
//! This crate creates no thread and has no setting: it gives facts and rules, the scheduler
//! (`t3dd_tasks`) runs them. Every system is read through a safe library or a file of the
//! kernel, each in its own module: no `unsafe`.

mod class;
pub mod codes;
mod description;
mod energy;
mod error;
#[cfg(test)]
mod fixture;
mod level_ratio;
mod pin;
mod probe;
mod rule;
mod system;
// The machines the tests of other crates are given. Exception (1) of the rule of the aids of
// tests (docs/regles/07-conventions-rust.md; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1): under the
// option `test-support` alone, without the debug assertions, because the tests of
// `t3dd_gpu_metal` call them under the profile `bridge-alloc`, which turns those off.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod topology;
mod units;

pub use class::{
    ClassMechanism, ClassRefusal, ClassReport, ReadBack, ThreadClass,
    apply_class_to_current_thread, current_thread_class, main_thread_says_throttled,
    ready_class_read_back,
};
pub use description::{
    AbsentFact, CapacitySource, CpuQuota, DomainDescription, LevelDescription, LevelLabel,
    TopologyDescription, TopologyFact, UnitDescription,
};
pub use energy::{EnergyState, ThermalLevel, read_energy_state};
pub use error::TopologyError;
pub use level_ratio::{
    HARDWARE_THREADS_NOT_TOLD, LevelRatioAbsence, LevelRatioParticipants, LevelRatioReading,
    LevelRatioRule, level_ratio_participants, level_ratio_room, read_level_ratio,
};
pub use pin::{
    PinRefusal, WorkerPlacement, pin_current_thread, place_current_thread, worker_placement,
};
pub use probe::{
    LevelRatioOrigin, PROBE_PIECES, PROBE_PIECES_DEFAULT, PROBE_PIECES_LEAST, PROBE_PIECES_MOST,
    ProbeBlocked, ProbeClock, ProbeLength, ProbeLengthRule, ProbeReference, ProbeRun, ProbeVerdict,
    calibrate_probe_length, level_ratio_by_rule, level_ratio_rule, probe_threshold,
    release_factor_rule, run_probe_loop, throttle_factor_rule,
};
pub use rule::{SystemKind, WorkerPlan, WorkerRules, placement_rule, plan_workers};
// The placement of the frame workers is held by the foundation, which the reflection and the
// settings see without the detection of the processor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
pub use t3dd_base::Placement;
pub use topology::{
    CacheDomain, CoreLevel, CpuTopology, Reread, TopologyReader, TopologySource, read_topology,
};
pub use units::UnitSet;
