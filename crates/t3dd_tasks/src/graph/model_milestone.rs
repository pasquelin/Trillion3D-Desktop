//! A model of the signal of a milestone (amendment 18 points 1 and 2), explored by the model
//! checker (`loom`). It runs the engine's own code, over the checker's atomics
//! (`crate::atomics`): the word of a milestone (`MilestoneWord`), the opening of a step that
//! arms it then publishes the mark (`open_step`), and a signal accepted, given back and played
//! with its count in flight (`accept_signal`, `withdraw_signal`, `play_signal`) — the test of
//! the run in flight included. One word holds the mark of the step the milestone waits in,
//! whether a signal was taken in it, and its units left; every move is one exchange that
//! checks the mark.
//!
//! Three races, each also run with the protocol the engine had before — a flag of signal apart
//! from the word, set back by the end of the node or by the start: a reconstruction, written
//! here and named so, which the checker finds at fault:
//! - a signal while the milestone ends its step (`end_node`): a signal dropped never counts
//!   for the next step, and the true signal of the next step is taken;
//! - two signals while a run starts: one counts, never both;
//! - a signal of a run ended early (`EndRun`) while the next one starts: it never takes the
//!   place of the signal of the next run.
//!
//! In each, a signal is counted in flight until it is played or given back, and no longer
//! once it is.
//!
//! Two more races give the body of the slot away while the host signals (amendment 19
//! point 3): a release, which takes the slot by `busy`, and an installation, as a worker
//! closes the run. The engine reads the signals in flight with the cell of the body held
//! (`hold_without_signals`), and a signal holds the cell, shared, until its task is posted: no
//! signal is ever posted to a body given away. Read before the cell is taken (before), the
//! checker finds one. The cell itself is a reconstruction of the engine's (`atomic_refcell`).

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use super::body::{
    MILESTONE_UNITS, MilestoneWord, accept_signal, armed_milestone, hold_without_signals,
    milestone_parts, open_step, play_signal, unit_taken, withdraw_signal,
};
use super::run::{RunWords, close_run};
use crate::atomics::Explored;

/// The mark of the step of a scenario, and the next one.
const MARK: u32 = 7;
const NEXT: u32 = MARK + 1;

/// The run of a slot, as a signal reads it.
struct Run {
    signals: AtomicU32,
    busy: AtomicBool,
    step_mark: AtomicU32,
}

impl Run {
    fn new(busy: bool, mark: u32) -> Self {
        Self {
            signals: AtomicU32::new(0),
            busy: AtomicBool::new(busy),
            step_mark: AtomicU32::new(mark),
        }
    }

    /// The signals counted in flight.
    fn in_flight(&self) -> u32 {
        self.signals.load(Ordering::Acquire)
    }

    /// The slot taken by a start, as `start` does first.
    fn take(&self) {
        assert!(
            self.busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "the slot of the run was not free"
        );
    }
}

/// How a milestone takes its signals: as the engine does, or as before.
trait Protocol: Send + Sync + 'static {
    /// Its run.
    fn run(&self) -> &Run;
    /// The host signals for the step it reads: the mark of the signal taken, or `None`.
    fn signal(&self) -> Option<u32>;
    /// The readiness of the milestone in the step of mark `mark`.
    fn ready(&self, mark: u32);
    /// The signal of mark `mark`, played by a worker: whether it took the last unit.
    fn play(&self, mark: u32) -> bool;
    /// The end of the node in the step of mark `mark`: armed for the next step.
    fn end(&self, mark: u32);
    /// A run starts at mark `mark`.
    fn start(&self, mark: u32);
    /// The mark of its step, its units left, and whether a signal was taken.
    fn parts(&self) -> (u32, u32, bool);
}

/// The engine.
struct Engine {
    run: Run,
    milestone: MilestoneWord<Explored>,
}

impl Engine {
    fn new(busy: bool, published: u32, armed: u32) -> Self {
        Self {
            run: Run::new(busy, published),
            milestone: MilestoneWord::new(armed),
        }
    }
}

impl Protocol for Engine {
    fn run(&self) -> &Run {
        &self.run
    }

    fn signal(&self) -> Option<u32> {
        let run = &self.run;
        accept_signal(&run.signals, &run.busy, &run.step_mark, &self.milestone)
    }

    fn ready(&self, mark: u32) {
        let _ = self.milestone.take_unit(mark);
    }

    fn play(&self, mark: u32) -> bool {
        play_signal(&self.run.signals, Some(&self.milestone), mark)
    }

    fn end(&self, mark: u32) {
        self.milestone.arm(mark + 1);
    }

    fn start(&self, mark: u32) {
        self.run.take();
        open_step(core::iter::once(&self.milestone), &self.run.step_mark, mark);
    }

    fn parts(&self) -> (u32, u32, bool) {
        self.milestone.parts()
    }
}

/// Reconstruction of before: the flag of signal apart from the word.
struct Before {
    run: Run,
    word: AtomicU64,
    flag: AtomicBool,
}

impl Before {
    fn new(busy: bool, published: u32, armed: u32) -> Self {
        Self {
            run: Run::new(busy, published),
            word: AtomicU64::new(armed_milestone(armed)),
            flag: AtomicBool::new(false),
        }
    }

    /// One unit of the step of mark `mark` taken: whether it was the last.
    fn take_unit(&self, mark: u32) -> bool {
        let mut word = self.word.load(Ordering::Acquire);
        loop {
            let Some((next, last)) = unit_taken(word, mark) else {
                return false;
            };
            match self
                .word
                .compare_exchange(word, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return last,
                Err(now) => word = now,
            }
        }
    }
}

impl Protocol for Before {
    fn run(&self) -> &Run {
        &self.run
    }

    /// The mark of the word checked, then the flag swapped, in two moves.
    fn signal(&self) -> Option<u32> {
        let run = &self.run;
        run.signals.fetch_add(1, Ordering::AcqRel);
        let mark = run.step_mark.load(Ordering::Acquire);
        let (at, _, _) = milestone_parts(self.word.load(Ordering::Acquire));
        if run.busy.load(Ordering::Acquire) && at == mark && !self.flag.swap(true, Ordering::AcqRel)
        {
            Some(mark)
        } else {
            run.signals.fetch_sub(1, Ordering::AcqRel);
            None
        }
    }

    fn ready(&self, mark: u32) {
        let _ = self.take_unit(mark);
    }

    fn play(&self, mark: u32) -> bool {
        let last = self.take_unit(mark);
        self.run.signals.fetch_sub(1, Ordering::AcqRel);
        last
    }

    /// The flag set back first, then the word moved on.
    fn end(&self, mark: u32) {
        self.flag.store(false, Ordering::Release);
        let _ = self.word.swap(armed_milestone(mark + 1), Ordering::AcqRel);
    }

    /// The mark published first, then the flag set back, then the milestone armed.
    fn start(&self, mark: u32) {
        self.run.take();
        self.run.step_mark.store(mark, Ordering::Release);
        self.flag.store(false, Ordering::Release);
        self.word.store(armed_milestone(mark), Ordering::Release);
    }

    fn parts(&self) -> (u32, u32, bool) {
        let (at, units, _) = milestone_parts(self.word.load(Ordering::Acquire));
        (at, units, self.flag.load(Ordering::Acquire))
    }
}

/// A second signal, a step too early, while the true one is played and the milestone ends its
/// step: dropped, it never counts for the next step, and the true signal of the next step is
/// taken.
fn during_end(milestone: impl Protocol) {
    // Its readiness taken, its signal taken and posted: one unit left, the signal's.
    milestone.ready(MARK);
    assert_eq!(milestone.signal(), Some(MARK));
    let milestone = Arc::new(milestone);
    let worker = {
        let milestone = Arc::clone(&milestone);
        thread::spawn(move || {
            // The signal of the step played: the last unit, then the end of the node.
            if milestone.play(MARK) {
                milestone.end(MARK);
            }
        })
    };
    if let Some(mark) = milestone.signal() {
        let _ = milestone.play(mark);
    }
    assert!(worker.join().is_ok());
    assert_eq!(
        milestone.run().in_flight(),
        0,
        "a signal played or refused stays counted"
    );
    // The next step: armed, nothing of the step before in it.
    milestone.run().step_mark.store(NEXT, Ordering::Release);
    let (at, units, signalled) = milestone.parts();
    assert_eq!((at, units), (NEXT, MILESTONE_UNITS));
    assert!(
        !signalled,
        "a signal of the step before counts in the next one"
    );
    assert!(
        milestone.signal().is_some(),
        "the true signal of the next step is refused"
    );
}

#[test]
fn graph_milestone_signal_during_end() {
    super::model::checker().check(|| during_end(Engine::new(true, MARK, MARK)));
}

#[test]
#[should_panic(expected = "a signal of the step before counts in the next one")]
fn graph_milestone_signal_during_end_before_is_found() {
    super::model::checker().check(|| during_end(Before::new(true, MARK, MARK)));
}

/// Two signals while a run starts: one counts, never both; each counted until it is played.
fn during_start(milestone: impl Protocol) {
    let milestone = Arc::new(milestone);
    // The host signals twice on a thread of its own; this thread starts the run.
    let host = {
        let milestone = Arc::clone(&milestone);
        thread::spawn(move || [milestone.signal(), milestone.signal()])
    };
    milestone.start(NEXT);
    let Ok(signals) = host.join() else {
        panic!("the host failed");
    };
    let taken = signals.iter().flatten().count();
    assert_eq!(
        milestone.run().in_flight(),
        u32::try_from(taken).unwrap_or(u32::MAX),
        "the signals counted in flight are not the signals taken"
    );
    let counted = signals.iter().filter(|&&mark| mark == Some(NEXT)).count();
    assert!(counted <= 1, "two signals counted in one step");
}

/// The milestone ended its step at the run before, armed for the mark the start publishes; the
/// slot is free.
#[test]
fn graph_milestone_two_signals_during_start() {
    super::model::checker().check(|| during_start(Engine::new(false, MARK, NEXT)));
}

#[test]
#[should_panic(expected = "two signals counted in one step")]
fn graph_milestone_two_signals_during_start_before_is_found() {
    super::model::checker().check(|| during_start(Before::new(false, MARK, NEXT)));
}

/// A run ended early (`EndRun`) with its milestone not signalled; the host signals it while
/// the next run starts: that signal never takes the place of the signal of the next run.
fn across_runs(milestone: impl Protocol) {
    let milestone = Arc::new(milestone);
    let starter = {
        let milestone = Arc::clone(&milestone);
        thread::spawn(move || milestone.start(NEXT))
    };
    let taken = milestone.signal();
    if let Some(mark) = taken {
        let _ = milestone.play(mark);
    }
    assert!(starter.join().is_ok());
    assert_eq!(
        milestone.run().in_flight(),
        0,
        "a signal played or refused stays counted"
    );
    if taken == Some(NEXT) {
        // A signal of the new run: it counts there.
        return;
    }
    // A signal of the run gone: dropped; the new run takes its own.
    assert!(
        milestone.signal().is_some(),
        "a signal of the run before took the place of the next one's"
    );
}

/// The run ended, its slot free, its milestone still armed for its step.
#[test]
fn graph_milestone_signal_across_runs() {
    super::model::checker().check(|| across_runs(Engine::new(false, MARK, MARK)));
}

#[test]
#[should_panic(expected = "a signal of the run before took the place of the next one's")]
fn graph_milestone_signal_across_runs_before_is_found() {
    super::model::checker().check(|| across_runs(Before::new(false, MARK, MARK)));
}

/// A signal given back after a refused post: no longer counted, and taken again by the next
/// signal of the same step; none while no run is in flight.
#[test]
fn graph_milestone_signal_given_back() {
    super::model::checker().check(|| {
        let milestone = Engine::new(true, MARK, MARK);
        let Some(mark) = milestone.signal() else {
            panic!("the signal of the step is refused");
        };
        withdraw_signal(&milestone.run.signals, &milestone.milestone, mark);
        assert_eq!(milestone.run.in_flight(), 0);
        assert_eq!(milestone.signal(), Some(MARK));
        assert_eq!(milestone.run.in_flight(), 1);
        milestone.run.busy.store(false, Ordering::Release);
        milestone.milestone.arm(NEXT);
        milestone.run.step_mark.store(NEXT, Ordering::Release);
        assert_eq!(
            milestone.signal(),
            None,
            "a signal taken with no run in flight"
        );
        assert_eq!(milestone.run.in_flight(), 1);
    });
}

/// Reconstruction of the cell of the body of a slot, as the engine's cell (`atomic_refcell`)
/// keeps it: its readers counted, the high bit for its one writer; a reader refused leaves its
/// count, which the writer clears as it lets go.
struct Cell {
    flag: AtomicU32,
}

/// The bit of the writer of a `Cell`.
const WRITER: u32 = 1 << 31;

/// A `Cell` held, shared.
struct Shared<'a>(&'a AtomicU32);

impl Drop for Shared<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

/// A `Cell` held, exclusively.
struct Held<'a>(&'a AtomicU32);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.store(0, Ordering::Release);
    }
}

impl Cell {
    fn new() -> Self {
        Self {
            flag: AtomicU32::new(0),
        }
    }

    fn share(&self) -> Option<Shared<'_>> {
        let readers = self.flag.fetch_add(1, Ordering::Acquire) + 1;
        (readers & WRITER == 0).then_some(Shared(&self.flag))
    }

    fn hold(&self) -> Option<Held<'_>> {
        self.flag
            .compare_exchange(0, WRITER, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Held(&self.flag))
    }
}

/// A slot whose body a release or an installation gives away while the host signals.
struct Slot {
    run: Run,
    milestone: MilestoneWord<Explored>,
    cell: Cell,
    /// The body installed, by its number: 1 the one the signal is for.
    body: AtomicU32,
    /// The signal was taken for body 1, counted in flight, its task posted.
    posted: AtomicBool,
    /// The words of the run a worker closes.
    generation: AtomicU64,
    after: AtomicU64,
    closed: AtomicU64,
    failure: AtomicU64,
}

impl Slot {
    fn new(busy: bool) -> Self {
        Self {
            run: Run::new(busy, MARK),
            milestone: MilestoneWord::new(MARK),
            cell: Cell::new(),
            body: AtomicU32::new(1),
            posted: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            after: AtomicU64::new(0),
            closed: AtomicU64::new(0),
            failure: AtomicU64::new(0),
        }
    }

    /// The host signals, as `signal_milestone` does: the cell held, shared, from before the
    /// signal is counted until its task is posted.
    fn signal(&self) {
        let Some(_shared) = self.cell.share() else {
            return;
        };
        if self.body.load(Ordering::Acquire) != 1 {
            return;
        }
        let run = &self.run;
        if accept_signal(&run.signals, &run.busy, &run.step_mark, &self.milestone).is_some() {
            self.posted.store(true, Ordering::Release);
        }
    }

    /// The body given away, by the engine's order — the signals read with the cell held — or
    /// by the order of before, the signals read first: whether it was.
    fn give_away(&self, engine: bool) -> bool {
        let signals = &self.run.signals;
        let held = if engine {
            hold_without_signals::<Explored, _>(signals, || self.cell.hold())
        } else {
            // Reconstruction of before.
            if signals.load(Ordering::Acquire) != 0 {
                return false;
            }
            self.cell.hold()
        };
        let Some(_held) = held else {
            return false;
        };
        self.body.store(2, Ordering::Release);
        true
    }

    /// Whether a signal of body 1 was posted while that body went away: its task finds another
    /// body, or none, and stays counted for ever.
    fn lost(&self, given_away: bool) -> bool {
        given_away && self.posted.load(Ordering::Acquire)
    }
}

/// A release, as `release` does — the slot taken by `busy`, then the body given away — while
/// the host signals a graph not running (never run, or ended early by `EndRun`, its milestone
/// still armed).
fn release_during_signal(engine: bool) {
    let slot = Arc::new(Slot::new(false));
    let host = {
        let slot = Arc::clone(&slot);
        thread::spawn(move || slot.signal())
    };
    let run = &slot.run;
    let released = run
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
        && {
            let given = slot.give_away(engine);
            run.busy.store(false, Ordering::Release);
            given
        };
    assert!(host.join().is_ok());
    assert!(
        !slot.lost(released),
        "a signal was posted to a body given away"
    );
}

#[test]
fn graph_milestone_signal_during_release() {
    super::model::checker().check(|| release_during_signal(true));
}

#[test]
#[should_panic(expected = "a signal was posted to a body given away")]
fn graph_milestone_signal_during_release_before_is_found() {
    super::model::checker().check(|| release_during_signal(false));
}

/// An installation, as `install` does — no run in flight read in `busy`, then the body given
/// away — while a worker closes the run (`close_run`) and the host signals it.
fn install_during_signal(engine: bool) {
    let slot = Arc::new(Slot::new(true));
    let worker = {
        let slot = Arc::clone(&slot);
        thread::spawn(move || {
            let _ = close_run(&RunWords::<Explored> {
                generation: &slot.generation,
                after: &slot.after,
                busy: &slot.run.busy,
                closed: &slot.closed,
                failure: &slot.failure,
            });
        })
    };
    let host = {
        let slot = Arc::clone(&slot);
        thread::spawn(move || slot.signal())
    };
    let installed = !slot.run.busy.load(Ordering::Acquire) && slot.give_away(engine);
    assert!(worker.join().is_ok());
    assert!(host.join().is_ok());
    assert!(
        !slot.lost(installed),
        "a signal was posted to a body given away"
    );
}

#[test]
fn graph_milestone_signal_during_install() {
    super::model::checker().check(|| install_during_signal(true));
}

#[test]
#[should_panic(expected = "a signal was posted to a body given away")]
fn graph_milestone_signal_during_install_before_is_found() {
    super::model::checker().check(|| install_during_signal(false));
}
