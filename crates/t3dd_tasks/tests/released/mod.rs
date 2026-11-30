//! The one guard of the test programs of the crate that hold a task or a run: it lets what is
//! held go when dropped. Its own module, so that only the programs that hold include it.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Lets the task held go when dropped — at the end of the test, or as it unwinds after a
/// failure, so that the failure is read, not a wait to the bound of time.
pub struct Released(pub Arc<AtomicBool>);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
