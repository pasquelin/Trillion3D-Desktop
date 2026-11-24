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
//! points 3, 6 and 7): a release, which takes the slot by `busy`, and an installation, as a
//! worker closes the run and another plays the task of the signal. The engine reads the
//! signals in flight before the cell of the body is taken and again with it held
//! (`hold_without_signals`); a signal holds the cell, shared, until its task is posted; a
//! worker that meets the cell held plays the task a moment later; and the milestones of a run
//! ended early, or of a body installed, are armed past the mark (`arm_past`). No signal is
//! ever posted out of a run, nor to a body given away, and every count of a signal comes back
//! to zero. Each of the three orders of before is found: milestones left in the step, signals
//! read only before the cell, a task dropped on a held cell. The cell itself is a
//! reconstruction of the engine's (`atomic_refcell`).
//!
//! The order of before that reads the signals only before the cell reads them with acquire,
//! weaker than the `SeqCst` the engine had then, which the checker does not model fully: for
//! an installation, the fault it finds is the one of that weaker order, not one the code of
//! then necessarily had; for a release, the fault was real whatever the order — the signal saw
//! the slot taken by the release itself.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use super::body::{
    MILESTONE_UNITS, MilestoneWord, accept_signal, arm_past, armed_milestone, hold_without_signals,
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

    /// As `end_node` does: armed past the step published.
    fn end(&self, _: u32) {
        arm_past(core::iter::once(&self.milestone), &self.run.step_mark);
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
        // The engine's cell stores 0; an exchange here, which writes the same: the checker
        // does not order a plain store with the exchanges of other threads on the same word,
        // and would let a refused reader's count pass over it.
        let _ = self.0.swap(0, Ordering::Release);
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
        // Refused, its count is left for the writer to clear: never given back.
        if readers & WRITER == 0 {
            Some(Shared(&self.flag))
        } else {
            None
        }
    }

    fn hold(&self) -> Option<Held<'_>> {
        self.flag
            .compare_exchange(0, WRITER, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Held(&self.flag))
    }
}

/// What a variant of the model does as before: a reconstruction, written here and named so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    /// The engine's own code.
    Engine,
    /// Before: the signals read only before the cell is taken (`install`, `release`).
    SignalsFirst,
    /// Before: the milestones of a run ended early, or of a body installed, left armed in the
    /// step of the slot.
    Unarmed,
    /// Before: a worker that meets the cell held drops the task of the signal.
    Drops,
}

/// A slot whose body a release or an installation gives away while the host signals.
struct Slot {
    run: Run,
    milestone: MilestoneWord<Explored>,
    cell: Cell,
    order: Order,
    /// The body installed, by its number: 1 the one the signal is for.
    body: AtomicU32,
    /// The signal was taken for body 1, counted in flight, its task posted; and its mark.
    posted: AtomicBool,
    mark: AtomicU32,
    /// The task of the signal met the cell held, and went back to a queue.
    posted_again: AtomicBool,
    /// The body the task of the signal was played on; 0: not played.
    played_on: AtomicU32,
    /// The words of the run a worker closes.
    generation: AtomicU64,
    after: AtomicU64,
    closed: AtomicU64,
    failure: AtomicU64,
}

impl Slot {
    /// A slot whose run is in flight (`busy`), or not; its milestone armed in the step
    /// published, or past it (`past`) as the engine arms a body not run yet, a run ended early
    /// and a start refused — unless armed as before (`Unarmed`).
    fn new(busy: bool, past: bool, order: Order) -> Self {
        let slot = Self {
            run: Run::new(busy, MARK),
            milestone: MilestoneWord::new(MARK),
            cell: Cell::new(),
            order,
            body: AtomicU32::new(1),
            posted: AtomicBool::new(false),
            mark: AtomicU32::new(0),
            posted_again: AtomicBool::new(false),
            played_on: AtomicU32::new(0),
            generation: AtomicU64::new(0),
            after: AtomicU64::new(0),
            closed: AtomicU64::new(0),
            failure: AtomicU64::new(0),
        };
        if past && order != Order::Unarmed {
            arm_past(core::iter::once(&slot.milestone), &slot.run.step_mark);
        }
        slot
    }

    /// The host signals, as `signal_milestone` does: the cell held, shared, from before the
    /// signal is counted until its task is posted.
    fn signal(&self) {
        if let Some(_shared) = self.cell.share()
            && self.body.load(Ordering::Acquire) == 1
        {
            let run = &self.run;
            if let Some(mark) =
                accept_signal(&run.signals, &run.busy, &run.step_mark, &self.milestone)
            {
                self.mark.store(mark, Ordering::Relaxed);
                self.posted.store(true, Ordering::Release);
            }
        }
    }

    /// A worker plays the task of the signal posted, as `run_task` does: the cell read,
    /// shared; met held, the task goes back to a queue, played a moment later (or is dropped,
    /// before).
    fn play(&self) {
        let mark = self.mark.load(Ordering::Relaxed);
        if let Some(_shared) = self.cell.share() {
            let body = self.body.load(Ordering::Acquire);
            self.played_on.store(body, Ordering::Relaxed);
            let _ = play_signal(
                &self.run.signals,
                (body == 1).then_some(&self.milestone),
                mark,
            );
        } else if self.order != Order::Drops {
            self.posted_again.store(true, Ordering::Release);
        }
    }

    /// The body given away, by the engine's order — the signals read before the cell is
    /// taken and again with it held — or, before, read only first.
    fn give_away(&self) {
        let signals = &self.run.signals;
        let held = if self.order == Order::SignalsFirst {
            if signals.load(Ordering::Acquire) != 0 {
                return;
            }
            self.cell.hold()
        } else {
            hold_without_signals::<Explored, _>(signals, || self.cell.hold())
        };
        if let Some(_held) = held {
            self.body.store(2, Ordering::Release);
        }
    }

    /// Whether the task of a signal of body 1 was played on another body: posted to a body
    /// given away.
    fn lost(&self) -> bool {
        self.played_on.load(Ordering::Relaxed) == 2
    }

    /// The signals counted in flight, once every one was played.
    fn in_flight(&self) -> u32 {
        self.run.signals.load(Ordering::Acquire)
    }
}

/// A release, as `release` does — the slot taken by `busy`, then the body given away — while
/// the host signals a graph not running (never run, or ended early by `EndRun`): no signal is
/// ever posted out of a run, nor to a body given away.
fn release_during_signal(order: Order) {
    let slot = Arc::new(Slot::new(false, true, order));
    let host = signal_and_play(&slot);
    release(&slot);
    assert!(host.join().is_ok());
    // Posted, it would be played on a body not running, or given away.
    assert!(
        !slot.posted.load(Ordering::Acquire),
        "a signal was posted out of a run"
    );
}

/// A release, as `release` does — the slot taken by `busy`, then the body given away.
fn release(slot: &Slot) {
    let run = &slot.run;
    if run
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        slot.give_away();
        run.busy.store(false, Ordering::Release);
    }
}

/// The host signals on a thread of its own; a worker plays the task it posted.
fn signal_and_play(slot: &Arc<Slot>) -> thread::JoinHandle<()> {
    let slot = Arc::clone(slot);
    thread::spawn(move || {
        slot.signal();
        if slot.posted.load(Ordering::Acquire) {
            let player = {
                let slot = Arc::clone(&slot);
                thread::spawn(move || slot.play())
            };
            assert!(player.join().is_ok());
        }
    })
}

/// A task that went back to a queue is played a moment later, by a worker; then no signal was
/// played on a body given away, and every count came back to zero.
fn settled(slot: &Slot) {
    if slot.posted_again.load(Ordering::Acquire) {
        slot.play();
    }
    assert!(!slot.lost(), "a signal was posted to a body given away");
    assert_eq!(slot.in_flight(), 0, "a signal stays counted for ever");
}

/// A release while the host signals a graph whose milestone still waits in the step
/// published — the state the engine had for a start refused after it opened its step, before
/// it armed it past: the signal is taken on the slot the release holds, and the cell alone
/// keeps it from a body given away; its task is played, its count comes back to zero.
fn release_with_milestone_in_step(order: Order) {
    let slot = Arc::new(Slot::new(false, false, order));
    let host = signal_and_play(&slot);
    release(&slot);
    assert!(host.join().is_ok());
    settled(&slot);
}

#[test]
fn graph_milestone_signal_during_release_in_step() {
    super::model::checker().check(|| release_with_milestone_in_step(Order::Engine));
}

#[test]
#[should_panic(expected = "a signal was posted to a body given away")]
fn graph_milestone_signal_during_release_in_step_signals_first_is_found() {
    super::model::checker().check(|| release_with_milestone_in_step(Order::SignalsFirst));
}

#[test]
fn graph_milestone_signal_during_release() {
    super::model::checker().check(|| release_during_signal(Order::Engine));
}

#[test]
#[should_panic(expected = "a signal was posted out of a run")]
fn graph_milestone_signal_during_release_unarmed_is_found() {
    super::model::checker().check(|| release_during_signal(Order::Unarmed));
}

/// An installation, as `install` does — no run in flight read in `busy`, then the body given
/// away — while a worker closes the run (`close_run`), the host signals it and another worker
/// plays the task of the signal: never a signal posted to a body given away, and its count
/// always comes back to zero.
fn install_during_signal(order: Order) {
    let slot = Arc::new(Slot::new(true, false, order));
    let closer = {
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
    let host = signal_and_play(&slot);
    if !slot.run.busy.load(Ordering::Acquire) {
        slot.give_away();
    }
    assert!(closer.join().is_ok());
    assert!(host.join().is_ok());
    settled(&slot);
}

#[test]
fn graph_milestone_signal_during_install() {
    super::model::checker().check(|| install_during_signal(Order::Engine));
}

#[test]
#[should_panic(expected = "a signal was posted to a body given away")]
fn graph_milestone_signal_during_install_signals_first_is_found() {
    super::model::checker().check(|| install_during_signal(Order::SignalsFirst));
}

#[test]
#[should_panic(expected = "a signal stays counted for ever")]
fn graph_milestone_signal_during_install_dropped_is_found() {
    super::model::checker().check(|| install_during_signal(Order::Drops));
}
