//! A gate the preparation of a module of the tests waits behind: while it is shut, the
//! preparation is in flight, whatever the speed of the machine.

use core::sync::atomic::{AtomicBool, Ordering};

use super::common::until;
use t3dd_base::EngineError;

/// A gate, shut until a test opens it.
pub struct HeldGate {
    open: AtomicBool,
}

impl HeldGate {
    /// A shut gate.
    pub const fn new() -> Self {
        Self {
            open: AtomicBool::new(false),
        }
    }

    /// Opens the gate: the preparations behind it go on.
    pub fn open(&self) {
        self.open.store(true, Ordering::Release);
    }

    /// Waits until the gate opens. Bounded: a test that fails before it opens the gate ends,
    /// the worker freed, the preparation failed.
    ///
    /// # Errors
    ///
    /// `witness.gate_shut`: the gate never opened.
    pub fn pass(&self) -> Result<(), EngineError> {
        if until(|| self.open.load(Ordering::Acquire)) {
            return Ok(());
        }
        t3dd_base::error_code!(SHUT = "witness.gate_shut");
        Err(EngineError::new(
            SHUT,
            t3dd_base::message!("the gate of the test never opened"),
        ))
    }
}
