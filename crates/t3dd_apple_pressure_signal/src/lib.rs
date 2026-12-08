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
//! The system calls the handler on a thread of its own at each event; the queue merges the
//! flags of the events it holds, so the handler reads the kernel's level again through the
//! reader's own reading of the key, and puts it in an atomic; when the key cannot be read, it
//! takes the flag if only one is set, else keeps the level and marks it to read again.
//! [`posted`] reads the atomic: one load, no allocation, no call to the system, no thread of
//! the engine woken. The reader reads the key itself only while the level is not normal, or
//! marked, and gives what it read back by [`settle`], which keeps any event posted meanwhile.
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
pub use signal::{Posted, ReadKey, SystemPressure, arm, posted, settle};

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
