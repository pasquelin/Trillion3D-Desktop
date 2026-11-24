//! A model of the signal of a milestone (amendment 18 point 1), explored by the model checker
//! (`loom`). Its moves are the engine's own: the functions of `body` that take a signal, give
//! it back, take a unit and arm the word (`signal_taken`, `signal_given_back`, `unit_taken`,
//! `armed_milestone`) — only the atomics are the checker's. One word holds the mark of the
//! step the milestone waits in, whether a signal was taken in it, and its units left; every
//! move is one exchange that checks the mark.
//!
//! Three races, each with the protocol the engine had before — a flag of signal apart from the
//! word, set back by the end of the node or by the start — which the checker finds:
//! - a signal while the milestone ends its step (`end_node`): a signal dropped never counts
//!   for the next step, and the true signal of the next step is taken;
//! - two signals while a run starts: one counts, never both;
//! - a signal of a run ended early (`EndRun`) while the next one starts: it never takes the
//!   place of the signal of the next run.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use super::body::{
    MILESTONE_UNITS, armed_milestone, milestone_parts, signal_given_back, signal_taken, unit_taken,
};

/// The mark of the step of a scenario, and the next one.
const MARK: u32 = 7;
const NEXT: u32 = MARK + 1;

/// A milestone and the mark of the step its run publishes; with the flag of signal apart,
/// for the protocol of before.
struct Milestone {
    word: AtomicU64,
    published: AtomicU32,
    /// The protocol of before: the flag apart from the word.
    apart: bool,
    flag: AtomicBool,
}

impl Milestone {
    fn new(word: u64, published: u32, apart: bool) -> Self {
        Self {
            word: AtomicU64::new(word),
            published: AtomicU32::new(published),
            apart,
            flag: AtomicBool::new(false),
        }
    }

    /// Moves the word by `step`, in one exchange.
    fn move_word<T>(&self, step: impl Fn(u64) -> Option<(u64, T)>) -> Option<T> {
        let mut word = self.word.load(Ordering::Acquire);
        loop {
            let (next, given) = step(word)?;
            match self
                .word
                .compare_exchange(word, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return Some(given),
                Err(now) => word = now,
            }
        }
    }

    /// The host signals for the step it reads: whether the signal was taken, and its mark.
    fn signal(&self) -> (bool, u32) {
        let mark = self.published.load(Ordering::Acquire);
        if self.apart {
            // Before: the mark of the word checked, then the flag swapped, in two moves.
            let (at, _, _) = milestone_parts(self.word.load(Ordering::Acquire));
            let taken = at == mark && !self.flag.swap(true, Ordering::AcqRel);
            return (taken, mark);
        }
        (
            self.move_word(|word| signal_taken(word, mark).map(|next| (next, ())))
                .is_some(),
            mark,
        )
    }

    /// The signal of the step of mark `mark`, played by a worker: whether it took the last
    /// unit.
    fn play(&self, mark: u32) -> Option<bool> {
        self.move_word(|word| unit_taken(word, mark))
    }

    /// The end of the node in the step of mark `mark`: armed for the next step.
    fn end(&self, mark: u32) {
        if self.apart {
            // Before: the flag set back first, then the word moved on.
            self.flag.store(false, Ordering::Release);
        }
        // An exchange, as the engine arms it: ordered with every exchange of a signal.
        let _ = self.word.swap(armed_milestone(mark + 1), Ordering::AcqRel);
    }

    /// A run starts at mark `mark`: the milestone armed, then the mark published — or, before,
    /// the mark published first, then the milestone armed.
    fn start(&self, mark: u32) {
        if self.apart {
            self.published.store(mark, Ordering::Release);
            self.flag.store(false, Ordering::Release);
            self.word.store(armed_milestone(mark), Ordering::Release);
        } else {
            let _ = self.word.swap(armed_milestone(mark), Ordering::AcqRel);
            self.published.store(mark, Ordering::Release);
        }
    }

    /// Whether the signal of the step it waits in is taken.
    fn signalled(&self) -> bool {
        if self.apart {
            self.flag.load(Ordering::Acquire)
        } else {
            milestone_parts(self.word.load(Ordering::Acquire)).2
        }
    }
}

/// A second signal, a step too early, while the true one is played and the milestone ends its
/// step: dropped, it never counts for the next step, and the true signal of the next step is
/// taken.
fn during_end(apart: bool) {
    // Its readiness taken, its signal taken and posted: one unit left, the signal's.
    let one_left = armed_milestone(MARK) - 1;
    let milestone = if apart {
        let milestone = Milestone::new(one_left, MARK, true);
        milestone.flag.store(true, Ordering::Release);
        milestone
    } else {
        Milestone::new(
            signal_taken(one_left, MARK).unwrap_or(one_left),
            MARK,
            false,
        )
    };
    let milestone = Arc::new(milestone);
    let worker = {
        let milestone = Arc::clone(&milestone);
        thread::spawn(move || {
            // The signal of the step played: the last unit, then the end of the node.
            if milestone.play(MARK) == Some(true) {
                milestone.end(MARK);
            }
        })
    };
    let (taken, mark) = milestone.signal();
    if taken {
        let _ = milestone.play(mark);
    }
    assert!(worker.join().is_ok());
    // The next step: armed, nothing of the step before in it.
    milestone.published.store(NEXT, Ordering::Release);
    let (at, units, _) = milestone_parts(milestone.word.load(Ordering::Acquire));
    assert_eq!((at, units), (NEXT, MILESTONE_UNITS));
    assert!(
        !milestone.signalled(),
        "a signal of the step before counts in the next one"
    );
    assert!(
        milestone.signal().0,
        "the true signal of the next step is refused"
    );
}

#[test]
fn graph_milestone_signal_during_end() {
    super::model::checker().check(|| during_end(false));
}

#[test]
#[should_panic]
fn graph_milestone_signal_during_end_apart_is_found() {
    super::model::checker().check(|| during_end(true));
}

/// Two signals while a run starts: one counts, never both.
fn during_start(apart: bool) {
    // The milestone ended its step at the run before: armed for the mark the start publishes.
    let milestone = Arc::new(Milestone::new(armed_milestone(NEXT), MARK, apart));
    // The host signals twice on a thread of its own; this thread starts the run.
    let host = {
        let milestone = Arc::clone(&milestone);
        thread::spawn(move || [milestone.signal(), milestone.signal()])
    };
    milestone.start(NEXT);
    let Ok(signals) = host.join() else {
        panic!("the host failed");
    };
    let taken = signals
        .iter()
        .filter(|(taken, mark)| *taken && *mark == NEXT)
        .count();
    assert!(taken <= 1, "two signals counted in one step");
}

#[test]
fn graph_milestone_two_signals_during_start() {
    super::model::checker().check(|| during_start(false));
}

#[test]
#[should_panic]
fn graph_milestone_two_signals_during_start_apart_is_found() {
    super::model::checker().check(|| during_start(true));
}

/// A run ended early (`EndRun`) with its milestone not signalled; the host signals it while
/// the next run starts: that signal never takes the place of the signal of the next run.
fn across_runs(apart: bool) {
    let milestone = Arc::new(Milestone::new(armed_milestone(MARK), MARK, apart));
    let starter = {
        let milestone = Arc::clone(&milestone);
        thread::spawn(move || milestone.start(NEXT))
    };
    let (taken, mark) = milestone.signal();
    if taken {
        let _ = milestone.play(mark);
    }
    assert!(starter.join().is_ok());
    if taken && mark == NEXT {
        // A signal of the new run: it counts there.
        return;
    }
    // A signal of the run gone: dropped; the new run takes its own.
    assert!(
        milestone.signal().0,
        "a signal of the run before took the place of the next one's"
    );
}

#[test]
fn graph_milestone_signal_across_runs() {
    super::model::checker().check(|| across_runs(false));
}

#[test]
#[should_panic]
fn graph_milestone_signal_across_runs_apart_is_found() {
    super::model::checker().check(|| across_runs(true));
}

/// A signal given back after a refused post: taken again by the next signal of the same step.
#[test]
fn graph_milestone_signal_given_back() {
    super::model::checker().check(|| {
        let milestone = Milestone::new(armed_milestone(MARK), MARK, false);
        assert!(milestone.signal().0);
        let _ = milestone.move_word(|word| signal_given_back(word, MARK).map(|next| (next, ())));
        assert!(milestone.signal().0);
    });
}
