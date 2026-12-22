//! Model of the resume of a system of several passes (`resume`), explored by the model checker
//! (`loom`): it runs the engine's own code over the checker's atomics (`crate::atomics`). What the
//! resume did before — each pass let run again on its own — is a reconstruction, written here and
//! named so, kept to show the checker finds its fault.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, Ordering};
use loom::thread;

use super::resume::Resumes;
use crate::atomics::Explored;

/// The passes of the system, in the order of a step.
const PASSES: usize = 2;

/// The steps played while the resume is asked: one it crosses, and the next.
const STEPS: usize = 2;

/// How a resume reaches the passes of a system.
trait Resumed: Send + Sync + 'static {
    /// Resumes every pass.
    fn resume(&self);
    /// What a step takes as it begins.
    fn begin(&self) -> u64;
    /// Whether pass `pass` runs in a step that took `begun`.
    fn runs(&self, pass: usize, begun: u64) -> bool;
}

impl Resumed for Resumes<Explored> {
    fn resume(&self) {
        assert!(self.ask(0..PASSES));
    }

    fn begin(&self) -> u64 {
        self.published()
    }

    fn runs(&self, pass: usize, begun: u64) -> bool {
        self.reached(pass, begun)
    }
}

/// Reconstruction of before: a flag per pass, cleared one after the other, read as each pass is
/// reached.
struct EachAlone([AtomicBool; PASSES]);

impl Resumed for EachAlone {
    fn resume(&self) {
        for suspended in &self.0 {
            suspended.store(false, Ordering::Release);
        }
    }

    fn begin(&self) -> u64 {
        0
    }

    fn runs(&self, pass: usize, _begun: u64) -> bool {
        !self.0[pass].load(Ordering::Acquire)
    }
}

/// A system of two passes, suspended, is resumed while steps are played: in each step, both passes
/// run or none does; and the step begun after the resume runs them.
fn resumed_during_a_step(system: impl Resumed) {
    let system = Arc::new(system);
    let asker = {
        let system = Arc::clone(&system);
        thread::spawn(move || system.resume())
    };
    let step = || {
        let begun = system.begin();
        let first = system.runs(0, begun);
        let last = system.runs(1, begun);
        assert_eq!(first, last, "one pass of the system ran without the other");
        first
    };
    for _ in 0..STEPS {
        step();
    }
    assert!(asker.join().is_ok());
    assert!(step(), "the step after the resume does not run the system");
}

/// The passes of a system run again from the same step.
#[test]
fn graph_resume_reaches_every_pass_at_once() {
    super::model::checker().check(|| resumed_during_a_step(Resumes::<Explored>::new(PASSES)));
}

/// Let run again one by one, a pass can run in a step without the other, and the checker finds it.
#[test]
#[should_panic(expected = "one pass of the system ran without the other")]
fn graph_resume_of_each_pass_alone_is_found() {
    super::model::checker().check(|| {
        resumed_during_a_step(EachAlone([AtomicBool::new(true), AtomicBool::new(true)]));
    });
}
