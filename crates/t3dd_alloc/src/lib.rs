//! The memory of the engine: the global allocator, the arenas of tasks, the buffers of a
//! frame, the pools of objects, the large blocks taken from the system, the tags that count
//! them, the readings of the machine and of its memory pressure, the trimming of what the
//! engine keeps, and the counting allocator of the tests.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.
//!
//! A lifetime, a type: the data of a task lives in its worker's arena (`TaskScratch`); the
//! data of a frame in flight in a `FrameBuffer` whose capacity is kept; an object of the
//! game in a `Pool` under a generational handle; what is loaded and lasts in the global
//! heap, never allocated in a frame in steady state. Nothing here frees memory by side
//! effect: each owner gives back what it holds at its `trim` step, on command or under
//! the system's memory pressure. The tags count blocks, not allocations: the hot path
//! moves no counter.
//!
//! Every value of behaviour is a setting the facade declares (`memory.*`), whose default
//! or rule, and the defaults of the rule's factors, are written once here, each in a
//! constant `Setting default (<key>):` or `Setting bound (<key>):` (`settings`, `rules`).
//! No `unsafe` here: the global allocator is installed by a declaration, the libraries
//! write the rest.

pub mod account;
pub mod allocator;
mod arena;
mod budget;
mod cache;
pub mod codes;
#[cfg(feature = "counting")]
pub mod counting;
mod direct;
mod frame_buffer;
mod machine;
// Absent from the web, as `system_reads`: a page has neither a file of the kernel nor a process.
#[cfg(not(target_family = "wasm"))]
pub mod own_groups;
mod pool;
mod pressure;
pub mod rules;
pub mod settings;
mod status;
#[cfg(not(target_family = "wasm"))]
pub mod system_reads;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
mod trim;
mod zeroed;

pub use account::{
    AccountStats, AccountsFull, MemoryAccount, account_events, accounts, declare_account,
    tagged_bytes,
};
pub use allocator::{
    AllocatorChoice, AllocatorInfo, InstalledAllocator, allocator_info, installed_choice,
    say_installed_choice,
};
pub use arena::{ArenaStageReport, ArenaStats, ScratchVec, TaskScratch, WorkerArena};
pub use budget::DeviceClass;
pub use cache::{CACHE_ALIGNMENT_BYTES, CacheAligned};
pub use direct::{DirectBuffer, DirectBufferError, HugePageAdvice};
pub use frame_buffer::{FrameBuffer, RetainedVec};
pub use machine::{
    CacheLineLarger, FALLBACK_PAGE_BYTES, FactOrigin, FactOrigins, MachineMemoryFacts,
    read_machine_memory_facts, read_memory_allowance,
};
pub use pool::{
    Pool, PoolFull, PoolLayout, PoolLimits, PoolLimitsError, PoolOverflow, PoolSizing, PoolStats,
    pools,
};
pub use pressure::{
    MemoryPressure, PressurePoll, PressureReading, PressureSettingRefused, PressureSource,
    PressureThresholds, PressureWatcher, check_pressure_values, pressure, pressure_parts,
    simulate_pressure,
};
pub use settings::{
    ArenaPolicy, ArenaRetention, DirectBufferPolicy, DirectMinBytes, HugePages, MemoryRuleFacts,
    MemorySettingsValues, Prefault, ReleaseOn, TrimOnPressure, apply_memory_settings,
    pressure_trim_in_force,
};
pub use status::{FOOTPRINT_UNAVAILABLE, MemoryStatus, memory_status, resident_bytes};
pub use trim::{
    AllocatorRelease, NudgeReport, ReleaseUnavailable, TrimReport, TrimScope,
    check_allocator_release, memory_returns_to_system, request_trim, trim_requested_epoch,
};
pub use zeroed::{ZeroedRefused, zeroed_atomics_u32, zeroed_atomics_u64, zeroed_u32, zeroed_u64};
