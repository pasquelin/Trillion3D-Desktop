//! The provider of threads `KeptOff`, which `tests/l2_probe.rs` and `tests/l2_core.rs` share:
//! its workers of service begin only once the test lets them go, as a loaded machine keeps a
//! thread of a low class off the cores (docs/design/ordonnanceur.md amendment 17 point 1,
//! amendment 26 point 17). Neither the start nor the stop may wait for them.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_tasks::{NativeThreads, TaskError, ThreadProvider};

use super::l2_common::until;

/// The threads of the system, those of the workers of service kept off until `release` — at
/// most the bound of a step of a test (`LIMIT`), so that none is left hanging.
#[derive(Clone, Default)]
pub struct KeptOff(Arc<Held>);

/// What the test and the provider share.
#[derive(Default)]
struct Held {
    /// The workers of service kept off.
    kept: AtomicU64,
    /// Whether they may begin.
    released: AtomicBool,
    /// Those that began and ended.
    left: AtomicU64,
}

impl KeptOff {
    /// Lets the workers of service begin.
    pub fn release(&self) {
        self.0.released.store(true, Ordering::Release);
    }

    /// The workers of service kept off so far.
    pub fn kept(&self) -> u64 {
        self.0.kept.load(Ordering::Acquire)
    }

    /// The workers of service that began and ended.
    pub fn left(&self) -> u64 {
        self.0.left.load(Ordering::Acquire)
    }
}

impl ThreadProvider for KeptOff {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        let held = name
            .starts_with("t3dd-service")
            .then(|| Arc::clone(&self.0));
        if let Some(held) = &held {
            held.kept.fetch_add(1, Ordering::AcqRel);
        }
        NativeThreads.spawn(
            name,
            stack_bytes,
            Box::new(move || {
                if let Some(held) = &held {
                    let _ = until(|| held.released.load(Ordering::Acquire));
                }
                body();
                if let Some(held) = held {
                    held.left.fetch_add(1, Ordering::AcqRel);
                }
            }),
        )
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}
