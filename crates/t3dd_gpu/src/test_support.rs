//! What the tests of the crate share, and nothing the crate ships.

use std::sync::{Mutex, PoisonError};

use crate::reference::{ALL_LINKS, simulated_adapter, simulated_profile};
use crate::{AdapterId, AdapterKind, ApiFamily, CapabilityProfile, FloorVerdict, GpuAdapterInfo};

/// What an adapter under the floor misses in the tests, and why.
pub(crate) const BELOW: FloorVerdict = FloorVerdict::Below {
    missing: "gpu.family.apple7",
    reason: "Mac with an Intel processor (family Mac2)",
};

/// A simulated adapter `id` of `kind` and `floor`, of `profile`: its name interned, or the test
/// fails.
pub(crate) fn adapter_of(
    id: u64,
    kind: AdapterKind,
    floor: FloorVerdict,
    profile: CapabilityProfile,
) -> GpuAdapterInfo {
    simulated_adapter(AdapterId(id), kind, floor, profile)
        .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"))
}

/// A simulated adapter `id` of `kind` and `floor`, of the column `column` carrying every link.
pub(crate) fn adapter(
    id: u64,
    kind: AdapterKind,
    floor: FloorVerdict,
    column: ApiFamily,
) -> GpuAdapterInfo {
    adapter_of(id, kind, floor, simulated_profile(column, ALL_LINKS))
}

/// What a step does to a `T`.
pub(crate) type Step<T> = Box<dyn FnOnce(&T) + Send>;

/// A step a test sets, run once on a `T` in the middle of a call.
pub(crate) struct OnceStep<T: 'static>(Mutex<Option<Step<T>>>);

impl<T> OnceStep<T> {
    /// No step set.
    pub(crate) fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// Sets `step`, for the next `run`.
    pub(crate) fn set(&self, step: Step<T>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(step);
    }

    /// Runs the step set on `on`, once, outside the lock: a step may call what runs it.
    pub(crate) fn run(&self, on: &T) {
        let step = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(step) = step {
            step(on);
        }
    }
}
