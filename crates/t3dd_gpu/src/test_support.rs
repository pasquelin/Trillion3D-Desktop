//! What the tests of the crate share, and nothing the crate ships.

use std::sync::{Mutex, PoisonError};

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
