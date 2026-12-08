//! The boundary between the engine and the memory pressure signal of the Apple systems (macOS,
//! iOS and iPadOS, tvOS, visionOS): the one place where the engine asks the system's queues to
//! tell it each change of the memory pressure level, instead of reading the level at an
//! interval.
//!
//! Work package P1. Design: `docs/design/core.md` §6.4 and amendment 47, which holds the
//! dossier of its one `unsafe` (DEC-083, DEC-086).
//!
//! A boundary crate wraps a library that is not Rust and offers a safe interface over it; no
//! logic of the engine lives here, and the crate uses no crate of the engine. Its one user is
//! `t3dd_alloc`, which reads the level it holds and stays in safe Rust.
//!
//! What it does: [`arm`] creates, once per process, the memory pressure source of the system's
//! queues on the default global queue, with a plain function as its handler, and activates it.
//! The system calls the handler on a thread of its own at each change of level; the handler
//! puts the level in an atomic, and [`latest`] reads it: one load, no allocation, no call to
//! the system, no thread of the engine woken. Until the first change, [`latest`] gives `None`,
//! and the caller takes the level it read itself at start.
//!
//! **The one `unsafe` of the crate** is the creation of the source, `DispatchSource::new`
//! (`create`); its `// SAFETY:` says what holds each of its preconditions.
//!
//! The code exists only on the Apple systems above; on every other system the crate is empty.

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod signal;

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use signal::{SystemPressure, arm, latest};

#[cfg(all(
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    ),
    any(test, all(feature = "test-support", debug_assertions))
))]
pub use signal::deliver_for_test;
