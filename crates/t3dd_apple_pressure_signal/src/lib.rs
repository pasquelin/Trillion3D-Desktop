//! The boundary between the engine and the memory pressure signal of the Apple systems (macOS,
//! iOS and iPadOS, tvOS, visionOS): the one place where the engine asks the system's queues to
//! tell it each change of the memory pressure level, instead of reading the level at an
//! interval.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/013-core-vider-les-caches-du-moteur-sur-c.md` §6.4 and amendment 47, which holds the
//! dossier of its one `unsafe` (DEC-083, DEC-086).
//!
//! A boundary crate wraps a library that is not Rust and offers a safe interface over it; no
//! logic of the engine lives here, and the crate uses no crate of the engine. Its one user is
//! `t3dd_alloc`, which reads the level it holds and stays in safe Rust.
//!
//! What it does: `arm` creates, once per process, the memory pressure source of the system's
//! queues on the default global queue, with a plain function as its handler, and activates it.
//! The system calls the handler on a thread of its own at each event; it reads nothing of the
//! system and allocates nothing: the level of the event's flag when only one is set, else (the
//! queue merges the flags of the events it holds) the level kept and marked to read again, and
//! in both cases a generation incremented, all in one atomic word. `posted` reads the word:
//! one load, no allocation, no call to the system, no thread of the engine woken. The reader
//! reads the key itself only while the level is not normal, or marked, and gives what it read
//! back by `settle`, a compare-and-set on the whole word, which keeps any event that came
//! meanwhile, even of the same level.
//!
//! **The one `unsafe` of the crate** is the creation of the source, `DispatchSource::new`
//! (`create`); its `// SAFETY:` says what holds each of its preconditions.
//!
//! The code exists only on the Apple systems above; on every other system the crate is empty,
//! and this text, documented there too, links to none of its items.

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
pub use signal::{Posted, SystemPressure, arm, posted, settle};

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
