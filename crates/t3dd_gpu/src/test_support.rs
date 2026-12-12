//! What the tests share, and nothing the crate ships: the aids of the tests of the crate, under
//! `cfg(test)`, and, for the programs of tests of this crate and of others, the device and the
//! surface of a test of a window (`window`), under the two barriers of the rule of the test aids
//! (`docs/regles/07-conventions-rust.md`) by the declaration of this module.

mod window;

#[cfg(test)]
use std::sync::{Mutex, PoisonError};

#[cfg(test)]
use crate::reference::{ALL_LINKS, simulated_adapter, simulated_profile};
#[cfg(test)]
use crate::{AdapterId, AdapterKind, ApiFamily, CapabilityProfile, FloorVerdict, GpuAdapterInfo};

pub use window::{LendableWindow, WatchRefusal, watched_device, window_surface};

#[cfg(test)]
/// What an adapter under the floor misses in the tests, and why.
pub(crate) const BELOW: FloorVerdict = FloorVerdict::Below {
    missing: "gpu.family.apple7",
    reason: "Mac with an Intel processor (family Mac2)",
};

#[cfg(test)]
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

#[cfg(test)]
/// A simulated adapter `id` of `kind` and `floor`, of the column `column` carrying every link.
pub(crate) fn adapter(
    id: u64,
    kind: AdapterKind,
    floor: FloorVerdict,
    column: ApiFamily,
) -> GpuAdapterInfo {
    adapter_of(id, kind, floor, simulated_profile(column, ALL_LINKS))
}

#[cfg(test)]
/// What a step does to a `T`.
pub(crate) type Step<T> = Box<dyn FnOnce(&T) + Send>;

#[cfg(test)]
/// A step a test sets, run once on a `T` in the middle of a call.
pub(crate) struct OnceStep<T: 'static>(Mutex<Option<Step<T>>>);

#[cfg(test)]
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
