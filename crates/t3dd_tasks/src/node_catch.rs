//! What a node of a graph does with a panic of its own work, so that it costs one run and no more.
//!
//! A panic let out of a node of the application suspends the node for good (§3.24 point 1): the
//! runs that follow go on without it. For a node whose work the others of its run need (the image
//! of a window), that is a stage frozen without a word. Such a node keeps a `NodeCatch`: the panic
//! ends in the fault the node names, the run fails, and the owner of the graph counts the failure.

use core::fmt::Arguments;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicU8, Ordering};
use std::panic::catch_unwind;

use t3dd_base::ErrorCode;

use crate::graph::TaskFault;

/// Fixed (format): no panic in the last run, nor in this one.
const QUIET: u8 = 0;
/// Fixed (format): a panic in this run.
const NOW: u8 = 1;
/// Fixed (format): a panic in the run before, said, and none in this one yet.
const BEFORE: u8 = 2;

/// The panics of one node, caught: one byte, which a run without a panic only reads.
#[derive(Debug, Default)]
pub struct NodeCatch {
    state: AtomicU8,
    /// For the tests: the panics said.
    #[cfg(test)]
    said: core::sync::atomic::AtomicU32,
}

impl NodeCatch {
    /// The catch of a node that has not run.
    pub const fn new() -> Self {
        Self {
            state: AtomicU8::new(QUIET),
            #[cfg(test)]
            said: core::sync::atomic::AtomicU32::new(0),
        }
    }

    /// Begins a run of the node, before any `caught` of it: by the plan of a parallel node, which
    /// no batch crosses. An exclusive node calls `once`, which begins it.
    pub fn begin(&self) {
        // Read first: no write of the byte at each run. Relaxed: the graph orders the plan before
        // the batches, and a run after the one before.
        let next = match self.state.load(Ordering::Relaxed) {
            NOW => BEFORE,
            BEFORE => QUIET,
            _ => return,
        };
        self.state.store(next, Ordering::Relaxed);
    }

    /// For the tests: whether a part of the node panicked in this run.
    #[cfg(test)]
    fn panicked(&self) -> bool {
        self.state.load(Ordering::Relaxed) == NOW
    }

    /// Runs `body`, the whole work of an exclusive node in this run, named `what`.
    ///
    /// # Errors
    ///
    /// The fault `code`, when `body` panicked.
    pub fn once(
        &self,
        code: ErrorCode,
        what: Arguments<'_>,
        body: &mut dyn FnMut(),
    ) -> Result<(), TaskFault> {
        self.begin();
        self.caught(code, what, body)
    }

    /// Runs `body`, a part of the node, from any thread, and turns its panic into the fault
    /// `code`. The journal says `what` panicked and the text of the panic, as the scheduler says
    /// one let out of a node: at the first panic of a series of runs that each have one, never at
    /// each. Nothing `body` wrote for the run may be read after its panic. Without one, it costs no
    /// lock, no allocation and no write.
    ///
    /// # Errors
    ///
    /// The fault `code`, when `body` panicked.
    pub fn caught(
        &self,
        code: ErrorCode,
        what: Arguments<'_>,
        body: &mut dyn FnMut(),
    ) -> Result<(), TaskFault> {
        // Unwind safe: the run is lost, and nothing `body` wrote of it is read after.
        let Err(panic) = catch_unwind(AssertUnwindSafe(body)) else {
            return Ok(());
        };
        // Its stack is not the one of a later panic of this thread; its text says it.
        drop(crate::diagnostics::take_panic_stack());
        if self.state.swap(NOW, Ordering::Relaxed) == QUIET {
            #[cfg(test)]
            self.said.fetch_add(1, Ordering::Relaxed);
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "{} panicked, its run failed: {}",
                // Formatted here alone: a run without a panic formats nothing.
                what.to_string(),
                t3dd_base::panic_text(panic.as_ref())
            );
        }
        crate::diagnostics::let_go_caught(panic);
        Err(TaskFault { code })
    }
}

#[cfg(test)]
mod tests {
    use super::{NodeCatch, Ordering};
    use crate::graph::codes::NODE_PANICKED;

    /// The panics of a node are said once a series: at its first run, not at the next that panics
    /// too, again after a run without one; whatever parts of a run panic, once. Fault seen failing:
    /// the word cleared by the part of a run that did not panic, the journal written at each run.
    #[test]
    fn a_series_of_panics_is_said_once() {
        let catch = NodeCatch::new();
        let said = || catch.said.load(Ordering::Relaxed);
        let run = |panics: [bool; 2]| {
            catch.begin();
            panics.map(|panics| {
                let mut body = || assert!(!panics, "a panic of the test");
                catch
                    .caught(NODE_PANICKED, format_args!("a node"), &mut body)
                    .is_err()
            })
        };
        assert_eq!(run([true, true]), [true, true]);
        assert_eq!(said(), 1, "one run");
        assert!(catch.panicked());
        assert_eq!(run([true, false]), [true, false]);
        assert_eq!(run([false, true]), [false, true]);
        assert_eq!(said(), 1, "one series");
        assert_eq!(run([false, false]), [false, false]);
        assert!(!catch.panicked());
        assert_eq!(run([true, false]), [true, false]);
        assert_eq!(said(), 2, "another series");
    }

    /// Without a panic, nothing is allocated. Fault seen failing: the body boxed.
    #[test]
    fn a_run_without_a_panic_allocates_nothing() {
        let catch = NodeCatch::new();
        let mut runs = 0;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..100 {
                assert!(
                    catch
                        .once(NODE_PANICKED, format_args!("a node"), &mut || runs += 1)
                        .is_ok()
                );
            }
        });
        assert_eq!((counted, runs), (0, 100));
    }
}
