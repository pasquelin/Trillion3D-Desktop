//! The body of a compiled graph (§3.7): its nodes in the order of their ranks, flat arrays of
//! successors, and the counters of each node on its own line, set back to their starting
//! value by each node as it ends. Made by the compilation, off the frame; shared by the slot
//! it is installed in and by the cache of each participant that runs it.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::backtrace::Backtrace;
use std::sync::Mutex;

use atomic_refcell::AtomicRefCell;

use t3dd_alloc::CacheAligned;
use t3dd_base::ModuleName;
use t3dd_base::sync::MutexThroughPoison;

use super::resume::Resumes;
use super::spec::NodeOrigin;
use super::spec::{
    AccessSet, Determinism, ExclusiveTask, FrameTask, GpuVariantId, ModulePresence, WorkPlan,
};
use crate::atomics::{AtomicWord, Atomics, CountingWord, Hardware};
use crate::participant::AttachedId;
use crate::queue::{Band, HALF_WORD, START_SHIFT};

/// What a node runs.
pub(crate) enum NodeTask {
    /// A parallel node.
    Parallel(Box<dyn FrameTask>),
    /// An exclusive node.
    Exclusive(Box<dyn ExclusiveTask>),
    /// A milestone.
    Milestone,
}

/// A node, as compiled.
pub(crate) struct NodeBody {
    pub(crate) name: &'static str,
    pub(crate) module: ModuleName,
    pub(crate) band: Band,
    /// The attached thread it is bound to: its place and the number of its attachment.
    pub(crate) affinity: Option<AttachedId>,
    pub(crate) access: AccessSet,
    pub(crate) task: NodeTask,
    pub(crate) presence: Option<ModulePresence>,
    pub(crate) origin: NodeOrigin,
    pub(crate) determinism: Determinism,
    pub(crate) gpu_variant: Option<GpuVariantId>,
    /// Its predecessors after the transitive reduction (a root counts the virtual source).
    pub(crate) preds: u32,
}

/// Fixed (structure): the units a milestone waits for: its being made ready and its signal.
pub(crate) const MILESTONE_UNITS: u32 = 2;

/// The bit of a word of a milestone that says a signal was taken in its step.
const SIGNALLED: u64 = 1 << 31;

/// The bits of the units left in a word of a milestone.
const UNITS: u32 = t3dd_base::exact_u32_of_u64(SIGNALLED - 1);

/// The word of a milestone armed for the step of mark `mark`: its units all left, no signal
/// taken. The mark, the signal and the units live in one word, so that a signal is taken,
/// given back and dropped in one exchange that checks the mark (amendment 18 point 1).
#[inline]
pub(crate) const fn armed_milestone(mark: u32) -> u64 {
    t3dd_base::word_of_halves(MILESTONE_UNITS, mark)
}

/// The mark of the step, the units left, and whether a signal was taken, of a word of a
/// milestone.
#[inline]
pub(crate) const fn milestone_parts(word: u64) -> (u32, u32, bool) {
    (
        t3dd_base::high_half(word),
        t3dd_base::low_half(word) & UNITS,
        word & SIGNALLED != 0,
    )
}

/// A signal taken by word `word` for the step of mark `mark`: the word with its bit set, or
/// `None` — another step, the milestone already ended in this one, or a signal already taken.
#[inline]
pub(crate) const fn signal_taken(word: u64, mark: u32) -> Option<u64> {
    let (at, units, signalled) = milestone_parts(word);
    if at == mark && units > 0 && !signalled {
        Some(word | SIGNALLED)
    } else {
        None
    }
}

/// The signal of the step of mark `mark` given back (its post refused): the word with its bit
/// cleared, or `None` when the word moved on since.
#[inline]
pub(crate) const fn signal_given_back(word: u64, mark: u32) -> Option<u64> {
    let (at, units, signalled) = milestone_parts(word);
    if at == mark && units > 0 && signalled {
        Some(word & !SIGNALLED)
    } else {
        None
    }
}

/// One unit of the step of mark `mark` taken from word `word`: the new word, and whether it
/// was the last; `None` for a unit of a step gone.
#[inline]
pub(crate) const fn unit_taken(word: u64, mark: u32) -> Option<(u64, bool)> {
    let (at, units, _) = milestone_parts(word);
    if at == mark && units > 0 {
        Some((word - 1, units == 1))
    } else {
        None
    }
}

/// The low half of a mark of 32 bits, as the end of a range carries it.
const LOW_HALF: u32 = (1 << START_SHIFT) - 1;

/// The mark of a step as the range of a task of a node carries it: its high and low halves.
#[inline]
pub(crate) const fn mark_as_range(mark: u32) -> (u32, u32) {
    (mark >> START_SHIFT, mark & LOW_HALF)
}

/// The mark of a step from the range of a task of a node.
#[inline]
pub(crate) const fn mark_of_range(start: u32, end: u32) -> u32 {
    (start << START_SHIFT) | (end & LOW_HALF)
}

/// The word of a milestone: the mark of the step it waits in (high half), whether a signal
/// was taken in it, and its units left — moved by exchanges that check the mark, so that a
/// signal of a step gone never counts and one step takes one signal (amendment 18 point 1).
/// Over the atomics `A`: the hardware's in the engine, the model checker's in its model.
pub(crate) struct MilestoneWord<A: Atomics = Hardware>(A::U64);

impl<A: Atomics> MilestoneWord<A> {
    /// A word armed for the step of mark `mark`.
    pub(crate) fn new(mark: u32) -> Self {
        Self(A::U64::new(armed_milestone(mark)))
    }

    /// Moves the word by `step`, in one exchange: what `step` gave, or `None` when it refuses
    /// the word as it is.
    #[inline]
    fn advance<T>(&self, step: impl Fn(u64) -> Option<(u64, T)>) -> Option<T> {
        let mut word = self.0.load(Ordering::Acquire);
        loop {
            let (next, given) = step(word)?;
            match self
                .0
                .compare_exchange_weak(word, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return Some(given),
                Err(now) => word = now,
            }
        }
    }

    /// Takes one unit of the step of mark `mark` — the readiness, or the signal: a unit of a
    /// step gone is dropped. Whether it took the last one.
    #[inline]
    pub(crate) fn take_unit(&self, mark: u32) -> bool {
        self.advance(|word| unit_taken(word, mark)).unwrap_or(false)
    }

    /// Takes the signal of the step of mark `mark`: whether it was taken.
    #[inline]
    fn take_signal(&self, mark: u32) -> bool {
        self.advance(|word| signal_taken(word, mark).map(|next| (next, ())))
            .is_some()
    }

    /// Gives back the signal of the step of mark `mark`, whose post was refused.
    #[inline]
    fn give_signal_back(&self, mark: u32) {
        let _ = self.advance(|word| signal_given_back(word, mark).map(|next| (next, ())));
    }

    /// Arms the milestone for the step of mark `mark`: one exchange, ordered with every
    /// exchange of a signal — no window where a signal of another step could count.
    #[inline]
    pub(crate) fn arm(&self, mark: u32) {
        let _ = self.0.swap(armed_milestone(mark), Ordering::AcqRel);
    }

    /// The mark of its step, its units left, and whether a signal was taken.
    #[cfg(test)]
    pub(crate) fn parts(&self) -> (u32, u32, bool) {
        milestone_parts(self.0.load(Ordering::Acquire))
    }
}

/// A step opened at mark `mark`: every milestone of `milestones` armed for it first, then the
/// mark published in `step_mark` — a signal of an earlier step never counts, and none finds a
/// milestone half armed (amendment 18 point 1).
pub(crate) fn open_step<'a, A: Atomics>(
    milestones: impl Iterator<Item = &'a MilestoneWord<A>>,
    step_mark: &A::U32,
    mark: u32,
) {
    for milestone in milestones {
        milestone.arm(mark);
    }
    step_mark.store(mark, Ordering::Release);
}

/// A signal of the host, taken for the step in flight: its mark, or `None` — no run in flight
/// (`busy` clear), or the milestone does not wait for a signal in the step of the mark
/// published. Counted in `signals` until it is played or given back (amendment 18 point 2).
///
/// The caller holds the cell of the body of the slot, shared, from before this call until
/// its task is posted or the signal withdrawn: a release or an installation reads `signals`
/// with the cell held exclusively (`hold_without_signals`), so it sees every signal that took
/// the cell before it, and every later one finds the cell taken (amendment 19 point 3).
#[inline]
pub(crate) fn accept_signal<A: Atomics>(
    signals: &A::U32,
    busy: &A::Bool,
    step_mark: &A::U32,
    milestone: &MilestoneWord<A>,
) -> Option<u32> {
    signals.fetch_add(1, Ordering::AcqRel);
    let mark = step_mark.load(Ordering::Acquire);
    if busy.load(Ordering::Acquire) && milestone.take_signal(mark) {
        Some(mark)
    } else {
        signals.fetch_sub(1, Ordering::AcqRel);
        None
    }
}

/// The cell of the body of a slot, taken by `hold` exclusively for a release or an
/// installation, then the signals in flight read under it: the cell held, when none is in
/// flight. A signal holds the cell, shared, from before it is counted until its task is posted
/// (`accept_signal`): one that took the cell before gave it back counted — taking the cell
/// acquires that — and a later one finds it taken. Read only before the cell is taken, a
/// signal could come between the two, see the slot taken by a release as a run in flight, and
/// post a task to a body given away, counted for ever (amendment 19 point 3).
///
/// The signals are read a first time before the cell is taken: a signal already counted is
/// refused without touching the cell, so that a worker that plays it is not held off the cell
/// for nothing (amendment 19 point 6). A worker that meets the cell taken all the same plays
/// its task a moment later, never drops it.
#[inline]
pub(crate) fn hold_without_signals<A: Atomics, G>(
    signals: &A::U32,
    hold: impl FnOnce() -> Option<G>,
) -> Option<G> {
    if signals.load(Ordering::Acquire) != 0 {
        return None;
    }
    let held = hold()?;
    (signals.load(Ordering::Acquire) == 0).then_some(held)
}

/// Every milestone of `milestones` armed past the step published in `step_mark`, for a run
/// that ended early or a body not run yet: a signal that reads that mark finds none waiting
/// in it, and plays nothing out of a run (amendment 19 point 7).
pub(crate) fn arm_past<'a, A: Atomics>(
    milestones: impl Iterator<Item = &'a MilestoneWord<A>>,
    step_mark: &A::U32,
) {
    let past = step_mark.load(Ordering::Acquire).wrapping_add(1);
    for milestone in milestones {
        milestone.arm(past);
    }
}

/// A node that ended counts itself out of its step, then — unless it was the last — gives
/// `release` the release of its successors: counted out first, so that whoever runs the node
/// it releases finds every node before it counted (§3.7 point 4, amendment 12 point 1).
/// Whether it was the last of its step, which ends the step. Over the atomics `A`: the
/// hardware's in the engine, the model checker's in its model.
#[inline]
pub(crate) fn end_then_release<A: Atomics>(remaining: &A::U32, release: impl FnOnce()) -> bool {
    if remaining.fetch_sub(1, Ordering::AcqRel) == 1 {
        return true;
    }
    release();
    false
}

/// One predecessor of a node released: whether it was the last, which makes the node ready.
#[inline]
pub(crate) fn release_one<A: Atomics>(preds_left: &A::U32) -> bool {
    preds_left.fetch_sub(1, Ordering::AcqRel) == 1
}

/// A step armed again with `nodes` nodes: set by an exchange, which acquires every count out of
/// the step before it.
#[inline]
pub(crate) fn rearm_count<A: Atomics>(remaining: &A::U32, nodes: u32) {
    let _ = remaining.swap(nodes, Ordering::AcqRel);
}

/// A signal of mark `mark` whose post was refused: given back, so that the next signal of the
/// step is taken, and no longer counted.
#[inline]
pub(crate) fn withdraw_signal<A: Atomics>(
    signals: &A::U32,
    milestone: &MilestoneWord<A>,
    mark: u32,
) {
    milestone.give_signal_back(mark);
    signals.fetch_sub(1, Ordering::AcqRel);
}

/// A signal of mark `mark`, played by a worker: its unit taken (dropped for a step gone), then
/// no longer counted — even without the word of its milestone (`None`: no state for its node).
/// Whether it took the last unit of the milestone.
#[inline]
pub(crate) fn play_signal<A: Atomics>(
    signals: &A::U32,
    milestone: Option<&MilestoneWord<A>>,
    mark: u32,
) -> bool {
    let last = milestone.is_some_and(|milestone| milestone.take_unit(mark));
    signals.fetch_sub(1, Ordering::AcqRel);
    last
}

/// What moves while a node runs: on its own line.
pub(crate) struct NodeState {
    /// The predecessors not ended yet in this step.
    pub(crate) preds_left: AtomicU32,
    /// The units of work left: blocks and children of a parallel node, 1 for an exclusive
    /// node; none for a milestone, whose units are in its word.
    pub(crate) units_left: AtomicU32,
    /// The plan of this run — its blocks and rows, as the node gave them — and the blocks
    /// of a batch drawn from it, in one word written and read at once (`plan_word`), so
    /// that a reading never mixes two plans, nor a plan and the batch of another.
    plan: AtomicU64,
    /// The steps of this run in which it ran: added by the one participant that ends it in a
    /// step, when it ran (its task played, not ended on the spot); added to `runs` and set
    /// back to zero at the end of the run (amendment 60 point 6).
    pub(crate) ran_in_run: AtomicU32,
    /// A batch panicked in this step: the batches not begun are not taken.
    pub(crate) panicked: AtomicBool,
    /// What holds it, `HELD_SUSPENDED` and `HELD_SWITCHED_OFF`: its plan is nothing while any
    /// bit is set, read once per plan (amendment 50 point 1).
    held: AtomicU8,
    /// The mark of the step it panicked at, given by the owner of the input.
    pub(crate) suspended_step: AtomicU64,
    /// The cost learnt per row, in nanoseconds, as the bits of an `f64`; 0: not learnt.
    pub(crate) cost_per_row: AtomicU64,
    /// The batches that went past the budget of a batch, and the longest one.
    pub(crate) overruns: AtomicU32,
    pub(crate) longest_ns: AtomicU64,
    /// The batches run in this run.
    pub(crate) batches: AtomicU32,
    /// The batches of the last run ended, for `task.graph.get`.
    pub(crate) last_batches: AtomicU32,
    /// The time of this node in this run, in nanoseconds: its batches, or its exclusive
    /// run, summed when the run is timed (`task.node_timing` as the run read it at its
    /// start); untouched otherwise.
    pub(crate) run_ns: AtomicU64,
    /// The time of this node in the last run ended, in nanoseconds; `NOT_TIMED` when that
    /// run was not timed (`task.node_timing` off at its start).
    pub(crate) last_ns: AtomicU64,
    /// The time of this node summed over the runs ended in which it ran, timed, in
    /// nanoseconds; `NOT_TIMED` until the first of them (amendment 50 point 3).
    pub(crate) total_ns: AtomicU64,
    /// The steps it ran in, over the runs ended since the body was made (amendment 60 point
    /// 6); its skips are the steps of the body less these.
    pub(crate) runs: AtomicU64,
    /// The overruns of this run, for its report; `overruns` keeps the total.
    pub(crate) overruns_run: AtomicU32,
    /// The blocks of this run no batch has begun: a slow helper leaves the last ones to the
    /// fast family (amendment 5 point 8). At most `MOST_BLOCKS`, which fits 16 bits: the
    /// state of a node keeps to one line (`NodeState` fits `CacheAligned`).
    unclaimed: AtomicU16,
    /// What an exclusive node gave, applied at its last unit, once its children ended
    /// (amendment 14 point 6): `OUTCOME_*`.
    pub(crate) outcome: AtomicU8,
    /// A milestone: the mark of the step it waits in (high half), whether a signal was taken
    /// in it, and its units left — one word, moved by exchanges that check the mark, so that
    /// a signal of a step gone never counts and one step takes one signal (amendment 18
    /// point 1).
    pub(crate) milestone: MilestoneWord,
    /// The last batch of this node was given back to the fast family in this step: whoever
    /// takes it again runs it (amendment 18 point 5).
    pub(crate) handed_back: AtomicBool,
    /// The number of its name in the table of names, given at its installation: how an
    /// outcome kept in words names it (`NO_TEXT` before).
    pub(crate) name: AtomicU32,
    /// The node below it on the stack of the nodes ended whose successors wait to be released,
    /// by the one participant that ended it: the stack lives in the nodes, reserved by the
    /// compilation, and never grows (§3.7, point 2). A rank fits 16 bits (`MOST_NODES`);
    /// `NO_BELOW`: none.
    below: AtomicU16,
    /// The stack of its last panic reported, captured without its symbols, until the pump
    /// of the topics writes it to the journal at a service point, off the frame (amendment
    /// 25 point 13); boxed, so that a node without panic keeps a word.
    pub(crate) stack: AtomicRefCell<Option<Box<Backtrace>>>,
}

/// The time of a node in a run not timed: `task.node_timing` off.
pub(crate) const NOT_TIMED: u64 = u64::MAX;

/// Fixed (structure): the bit of the word that holds a node set while it is suspended after a
/// panic (§3.24); only the first step that obeys a `task.system.resume` clears it.
const HELD_SUSPENDED: u8 = 1;

/// Fixed (structure): the bit of the word that holds a node set while it is switched off
/// (`Scheduler::switch_system`); only switching it on clears it.
const HELD_SWITCHED_OFF: u8 = 1 << 1;

/// Fixed (structure): no node below on the stack of the nodes ended, as `below` keeps it:
/// past every rank (`MOST_NODES` fits below it).
const NO_BELOW: u16 = u16::MAX;

/// No node: the bottom of the stack of the nodes ended, as a rank reads it (`NO_BELOW`).
pub(crate) const NO_NODE: u32 = u32::MAX;

// The state of a node keeps to one aligned block of 128 bytes (`CacheAligned`): every node
// read or written by a step touches that block only.
const _: () = assert!(
    core::mem::size_of::<CacheAligned<NodeState>>()
        == core::mem::align_of::<CacheAligned<NodeState>>()
);

// `below` keeps a rank on 16 bits, `NO_BELOW` past every one; `unclaimed` keeps the blocks of a
// plan on 16 bits.
const _: () = assert!(super::MOST_NODES < NO_BELOW as u32);
const _: () = assert!(super::run::MOST_BLOCKS <= u16::MAX as u32);

/// The rows of a plan that did not give them, in the word of a plan: past `MOST_ROWS`,
/// which the planning refuses.
const NO_ROWS: u32 = u32::MAX;

/// No plan of a parallel node in a run: no blocks, no rows (`WorkPlan::default()`).
///
/// The rule it serves, said here once: after a run, `task.graph.get` never shows the plan of
/// a run gone for a node that planned nothing in it. The end of a run poses it on every node
/// that ran no batch in it (one past the barrier of an `EndRun` included). The starts without
/// plan (`ready`: failed, absent, suspended; a plan of nothing, refused or panicked) pose it
/// too, for a reading during the run and for the steps after the first. During a run, a
/// node not reached yet still shows its plan of the run before.
pub(crate) const NO_PLAN: WorkPlan = WorkPlan {
    blocks: 0,
    rows: None,
};

/// Fixed (structure): the bits of the blocks and of the batch in the word of a plan, each:
/// `MOST_BLOCKS` fits, and a batch holds at most the blocks of its plan.
const QUARTER: u32 = 16;

/// Where the blocks sit in the word of a plan, above the batch, itself above the rows.
const BLOCKS_SHIFT: u32 = HALF_WORD + QUARTER;

/// The word of plan `plan` and of its batch of `batch` blocks: its blocks in the high
/// quarter, the batch in the next, its rows in the low half. The planning (`ready`) refuses
/// what does not fit (`MOST_BLOCKS`, `MOST_ROWS`); a batch holds at least one block and never
/// more than the blocks, and a batch of none goes only with no plan.
fn plan_word(plan: WorkPlan, batch: u32) -> u64 {
    // A rule broken shows in the tests; a shipped game pays nothing.
    // Held: `ready` refuses a plan past `MOST_BLOCKS` or `MOST_ROWS` (`task.graph_too_large`).
    debug_assert!(
        plan.blocks <= super::run::MOST_BLOCKS
            && batch <= plan.blocks
            && (batch == 0) == (plan.blocks == 0)
            && plan.rows.is_none_or(|rows| rows <= super::run::MOST_ROWS),
        "a plan past the bounds of its word: {plan:?}, a batch of {batch}"
    );
    (u64::from(plan.blocks) << BLOCKS_SHIFT)
        | (u64::from(batch) << HALF_WORD)
        | u64::from(plan.rows.unwrap_or(NO_ROWS))
}

/// The plan of word `word`, and the blocks of its batch.
fn plan_of_word(word: u64) -> (WorkPlan, u32) {
    let quarter = |shift: u32| u32::try_from((word >> shift) & ((1 << QUARTER) - 1)).unwrap_or(0);
    let rows = t3dd_base::low_half(word);
    (
        WorkPlan {
            blocks: quarter(BLOCKS_SHIFT),
            rows: (rows != NO_ROWS).then_some(rows),
        },
        quarter(HALF_WORD),
    )
}

/// Fixed (structure): what an exclusive node gave (`ExclusiveOutcome`), kept in its state:
/// `Continue`, the first of the four.
pub(crate) const OUTCOME_CONTINUE: u8 = 0;
/// Fixed (structure): `RepeatStep`.
pub(crate) const OUTCOME_REPEAT: u8 = 1;
/// Fixed (structure): `Finish`.
pub(crate) const OUTCOME_FINISH: u8 = 2;
/// Fixed (structure): `EndRun`.
pub(crate) const OUTCOME_END: u8 = 3;

impl NodeState {
    fn new(preds: u32, units: u32) -> Self {
        Self {
            preds_left: AtomicU32::new(preds),
            units_left: AtomicU32::new(units),
            plan: AtomicU64::new(plan_word(NO_PLAN, 0)),
            panicked: AtomicBool::new(false),
            ran_in_run: AtomicU32::new(0),
            held: AtomicU8::new(0),
            suspended_step: AtomicU64::new(0),
            cost_per_row: AtomicU64::new(0),
            overruns: AtomicU32::new(0),
            longest_ns: AtomicU64::new(0),
            batches: AtomicU32::new(0),
            last_batches: AtomicU32::new(0),
            run_ns: AtomicU64::new(0),
            last_ns: AtomicU64::new(NOT_TIMED),
            total_ns: AtomicU64::new(NOT_TIMED),
            runs: AtomicU64::new(0),
            overruns_run: AtomicU32::new(0),
            unclaimed: AtomicU16::new(0),
            outcome: AtomicU8::new(OUTCOME_CONTINUE),
            milestone: MilestoneWord::new(0),
            handed_back: AtomicBool::new(false),
            name: AtomicU32::new(super::table::NO_TEXT),
            below: AtomicU16::new(NO_BELOW),
            stack: AtomicRefCell::new(None),
        }
    }

    /// The plan of this run and the blocks of its batch, read at once.
    #[inline]
    pub(crate) fn plan(&self) -> (WorkPlan, u32) {
        plan_of_word(self.plan.load(Ordering::Relaxed))
    }

    /// Poses the plan of this run and the blocks of its batch, written at once.
    #[inline]
    pub(crate) fn set_plan(&self, plan: WorkPlan, batch: u32) {
        self.plan.store(plan_word(plan, batch), Ordering::Relaxed);
    }

    /// One more step of this run in which it ran. Only the participant that ends the node
    /// writes it, once per step, and the steps of a run follow each other: a read and a write,
    /// no exchange (amendment 60 point 6).
    #[inline]
    pub(crate) fn count_ran(&self) {
        let ran = self.ran_in_run.load(Ordering::Relaxed);
        self.ran_in_run
            .store(ran.saturating_add(1), Ordering::Relaxed);
    }

    /// Whether anything holds it now: suspended, switched off, or both.
    #[inline]
    pub(crate) fn is_held(&self) -> bool {
        self.held.load(Ordering::Relaxed) != 0
    }

    /// Whether the word that holds it says it suspended after a panic: a resume asked and not
    /// reached yet included (`GraphBody::is_suspended` leaves it out).
    fn is_suspended(&self) -> bool {
        self.held.load(Ordering::Acquire) & HELD_SUSPENDED != 0
    }

    /// Whether it is switched off.
    pub(crate) fn is_switched_off(&self) -> bool {
        self.held.load(Ordering::Acquire) & HELD_SWITCHED_OFF != 0
    }

    /// Suspends it after a panic (§3.24), whatever its switch.
    fn suspend(&self) {
        self.held.fetch_or(HELD_SUSPENDED, Ordering::Release);
    }

    /// Clears its suspension, never its switch.
    fn resume(&self) {
        self.held.fetch_and(!HELD_SUSPENDED, Ordering::AcqRel);
    }

    /// Switches it on or off, never touching its suspension: whether its switch changed.
    pub(crate) fn switch(&self, on: bool) -> bool {
        let before = if on {
            self.held.fetch_and(!HELD_SWITCHED_OFF, Ordering::AcqRel)
        } else {
            self.held.fetch_or(HELD_SWITCHED_OFF, Ordering::AcqRel)
        };
        (before & HELD_SWITCHED_OFF == 0) != on
    }

    /// The blocks of this run no batch has begun.
    #[inline]
    pub(crate) fn unclaimed(&self) -> u32 {
        u32::from(self.unclaimed.load(Ordering::Relaxed))
    }

    /// Poses the blocks of a plan, none begun: at most `MOST_BLOCKS`, which the planning holds.
    #[inline]
    pub(crate) fn set_unclaimed(&self, blocks: u32) {
        self.unclaimed
            .store(t3dd_base::saturated_u16_of_u32(blocks), Ordering::Relaxed);
    }

    /// `blocks` blocks of this run begun by a batch.
    #[inline]
    pub(crate) fn claim(&self, blocks: u32) {
        self.unclaimed
            .fetch_sub(t3dd_base::saturated_u16_of_u32(blocks), Ordering::Relaxed);
    }

    /// Poses `below`, the node under it on the stack of the nodes ended (`NO_NODE`: none).
    #[inline]
    pub(crate) fn set_below(&self, below: u32) {
        self.below
            .store(u16::try_from(below).unwrap_or(NO_BELOW), Ordering::Relaxed);
    }

    /// The node under it on the stack of the nodes ended; `NO_NODE`: none.
    #[inline]
    pub(crate) fn below(&self) -> u32 {
        match self.below.load(Ordering::Relaxed) {
            NO_BELOW => NO_NODE,
            below => u32::from(below),
        }
    }
}

/// A compiled graph.
pub(crate) struct GraphBody {
    /// The name of the graph (amendment 25 point 7).
    pub(crate) name: &'static str,
    /// The nodes, by rank.
    pub(crate) nodes: Box<[NodeBody]>,
    /// Their counters, by rank.
    pub(crate) state: Box<[CacheAligned<NodeState>]>,
    /// Where the successors of each node start in `succs`; the last node is the virtual
    /// source, whose successors are the roots: `nodes.len() + 2` offsets.
    pub(crate) succ_start: Box<[u32]>,
    /// The successors, by rank, in the order of their ranks.
    pub(crate) succs: Box<[u32]>,
    /// The final node: the only sink, when it is exclusive.
    pub(crate) final_node: Option<u32>,
    /// The nodes bound to each attached thread, by (place, band): what its inbox keeps.
    pub(crate) bound: Box<[(usize, Band, u32)]>,
    /// The milestones, by rank: armed for its step by each start of a run.
    pub(crate) milestones: Box<[u32]>,
    /// The resumes asked for its systems suspended, which its steps obey.
    pub(super) resumes: Resumes,
    /// One resume at a time: held off the frame only, by whoever asks one.
    resuming: Mutex<()>,
    /// The steps played by the runs of this body ended (amendment 50 point 3): added once per
    /// run, at its end, before the `runs` of its nodes; read after them. Kept by the body, so
    /// that a body given back and installed again keeps its steps with the runs of its nodes.
    /// On a line of its own: the one write of a run to the body never evicts the line of the
    /// fields above, which every participant reads through the run.
    pub(crate) steps_total: CacheAligned<AtomicU64>,
}

impl GraphBody {
    /// The body of the graph `name`: `nodes` in rank order with their successors.
    pub(crate) fn new(
        name: &'static str,
        nodes: Vec<NodeBody>,
        succ_start: Vec<u32>,
        succs: Vec<u32>,
        final_node: Option<u32>,
        bound: Vec<(usize, Band, u32)>,
    ) -> Self {
        let state = nodes
            .iter()
            .map(|node| CacheAligned(NodeState::new(node.preds, starting_units(&node.task))))
            .collect();
        let milestones = (0_u32..)
            .zip(nodes.iter())
            .filter(|(_, node)| matches!(node.task, NodeTask::Milestone))
            .map(|(rank, _)| rank)
            .collect();
        Self {
            name,
            resumes: Resumes::new(nodes.len()),
            resuming: Mutex::new(()),
            nodes: nodes.into_boxed_slice(),
            state,
            succ_start: succ_start.into_boxed_slice(),
            succs: succs.into_boxed_slice(),
            final_node,
            bound: bound.into_boxed_slice(),
            milestones,
            steps_total: CacheAligned(AtomicU64::new(0)),
        }
    }

    /// The runs and the skips of `state`, a node of this body: its `runs` taken first,
    /// acquiring the fence the end of a run puts after its steps, then the steps of the body —
    /// never fewer than the runs it read (amendment 60 point 1); the difference bounded at zero
    /// all the same.
    pub(crate) fn runs_and_skips(&self, state: &NodeState) -> (u64, u64) {
        let (runs, steps) = self.runs_and_steps(state);
        (runs, steps.saturating_sub(runs))
    }

    /// The `runs` of `state`, a node of this body, then the steps of the body, read raw in that
    /// order: what `runs_and_skips` reads.
    #[inline]
    pub(crate) fn runs_and_steps(&self, state: &NodeState) -> (u64, u64) {
        let runs = state.runs.load(Ordering::Acquire);
        (runs, self.steps_total.load(Ordering::Relaxed))
    }

    /// Whether node `node` is suspended after a panic, no resume asked since.
    pub(crate) fn is_suspended(&self, node: u32) -> bool {
        let at = node as usize;
        self.state.get(at).is_some_and(|state| state.is_suspended()) && !self.resumes.is_asked(at)
    }

    /// Whether node `node` is suspended after a panic in a step that obeys the resumes up to
    /// `obeyed` (`RunState::resumes`).
    pub(crate) fn is_suspended_in(&self, node: u32, obeyed: &AtomicU64) -> bool {
        let at = node as usize;
        self.state.get(at).is_some_and(|state| state.is_suspended())
            && !self.resumes.reached(at, obeyed.load(Ordering::Relaxed))
    }

    /// How many resumes were asked past those a step obeys, up to `obeyed`.
    pub(crate) fn resumes_past(&self, obeyed: &AtomicU64) -> u64 {
        self.resumes
            .published()
            .saturating_sub(obeyed.load(Ordering::Relaxed))
    }

    /// Whether anything holds node `node`, of state `state`, in a step that obeys the resumes up
    /// to `obeyed` (`RunState::resumes`): suspended, switched off, or both. The first step that
    /// obeys its resume clears its suspension. One load while nothing holds it: `obeyed` is read
    /// past it only.
    #[inline]
    pub(super) fn holds(&self, node: u32, state: &NodeState, obeyed: &AtomicU64) -> bool {
        if !state.is_held() {
            return false;
        }
        if self
            .resumes
            .reached(node as usize, obeyed.load(Ordering::Relaxed))
        {
            state.resume();
        }
        state.is_held()
    }

    /// Suspends node `node`, of state `state`, which panicked.
    pub(super) fn suspend(&self, node: u32, state: &NodeState) {
        // It ran, so its last resume was obeyed: forgotten before the word says it suspended.
        self.resumes.forget(node as usize);
        state.suspend();
    }

    /// Asks the resume of the system of node `node`, every pass of it suspended at once, from the
    /// next step: whether one was. Off the frame.
    pub(super) fn resume(&self, node: u32) -> bool {
        let Some(system) = self.nodes.get(node as usize) else {
            return false;
        };
        let _alone = self.resuming.locked();
        let passes = (0..self.len())
            .zip(self.nodes.iter())
            .filter(|(rank, pass)| {
                pass.name == system.name && pass.module == system.module && self.is_suspended(*rank)
            })
            .map(|(rank, _)| rank as usize);
        self.resumes.ask(passes)
    }

    /// The nodes.
    #[inline]
    pub(crate) fn len(&self) -> u32 {
        t3dd_base::saturated_u32(self.nodes.len())
    }

    /// The place of the virtual source in the lists of successors.
    #[inline]
    pub(crate) fn source(&self) -> u32 {
        self.len()
    }

    /// The successors of `node` (the virtual source included).
    #[inline]
    pub(crate) fn successors(&self, node: u32) -> &[u32] {
        let at = node as usize;
        let start = self.succ_start.get(at).copied().unwrap_or(0) as usize;
        let end = self.succ_start.get(at + 1).copied().unwrap_or(0) as usize;
        self.succs.get(start..end).unwrap_or(&[])
    }

    /// The words of its milestones, by rank.
    #[inline]
    pub(crate) fn milestone_words(&self) -> impl Iterator<Item = &MilestoneWord> {
        self.milestones
            .iter()
            .filter_map(|&milestone| self.state.get(milestone as usize))
            .map(|node| &node.milestone)
    }

    /// Sets the counters of `node` back to their starting value, for its next step.
    #[inline]
    pub(crate) fn reset(&self, node: u32) {
        if let (Some(body), Some(state)) =
            (self.nodes.get(node as usize), self.state.get(node as usize))
        {
            state.preds_left.store(body.preds, Ordering::Relaxed);
            state
                .units_left
                .store(starting_units(&body.task), Ordering::Relaxed);
            state.panicked.store(false, Ordering::Relaxed);
            state.outcome.store(OUTCOME_CONTINUE, Ordering::Relaxed);
            state.handed_back.store(false, Ordering::Relaxed);
        }
    }
}

/// The units of work a node waits for before it starts: an exclusive node, its one run; a
/// parallel node, set by its plan; a milestone, none — its readiness and its signal are
/// counted in its word.
pub(crate) fn starting_units(task: &NodeTask) -> u32 {
    match task {
        NodeTask::Milestone => 0,
        NodeTask::Exclusive(_) | NodeTask::Parallel(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::{NO_PLAN, WorkPlan, mark_as_range, mark_of_range, plan_of_word, plan_word};
    use crate::graph::run::{MOST_BLOCKS, MOST_ROWS};

    /// A plan and its batch come back whole from their word, at every bound the planning
    /// lets through: blocks and batch up to `MOST_BLOCKS`, rows up to `MOST_ROWS` or not
    /// given.
    #[test]
    fn a_plan_comes_back_from_its_word() {
        // Only the words the code writes, each once: a plan of blocks with a batch of 1 up to
        // all its blocks; `NO_PLAN` with a batch of 0, below.
        for blocks in [1, 2, 4, 0xFFFE, MOST_BLOCKS] {
            let mut batches = vec![1, (blocks / 2).max(1), blocks];
            batches.dedup();
            for batch in batches {
                for rows in [None, Some(0), Some(1), Some(400), Some(MOST_ROWS)] {
                    let plan = WorkPlan { blocks, rows };
                    assert_eq!(
                        plan_of_word(plan_word(plan, batch)),
                        (plan, batch),
                        "{plan:?}, a batch of {batch}"
                    );
                }
            }
        }
        assert_eq!(plan_of_word(plan_word(NO_PLAN, 0)), (NO_PLAN, 0));
        assert_eq!(NO_PLAN, WorkPlan::default());
    }

    /// A plan past the bounds of its word, which the planning refuses, breaks a rule the
    /// tests see.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "past the bounds of its word")]
    fn a_plan_past_its_word_is_seen() {
        let plan = WorkPlan {
            blocks: MOST_BLOCKS + 1,
            rows: None,
        };
        let _ = plan_word(plan, 1);
    }

    /// A batch for no plan, which the code never writes, breaks a rule the tests see.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "past the bounds of its word")]
    fn a_batch_without_a_plan_is_seen() {
        let _ = plan_word(NO_PLAN, 1);
    }

    /// A plan of blocks with a batch of none, which the code never writes, breaks a rule the
    /// tests see.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "past the bounds of its word")]
    fn a_plan_without_a_batch_is_seen() {
        let plan = WorkPlan {
            blocks: 4,
            rows: None,
        };
        let _ = plan_word(plan, 0);
    }

    /// The mark of a step crosses the range of a task of a node and comes back whole, at every
    /// width: past the low half, and at the last mark before it wraps (amendment 16 point 2).
    #[test]
    fn a_mark_comes_back_from_its_range() {
        for mark in [
            0,
            1,
            0xFFFF,
            0x1_0000,
            0x1_0001,
            0x1234_5678,
            0xFFFF_0000,
            u32::MAX - 1,
            u32::MAX,
        ] {
            let (start, end) = mark_as_range(mark);
            assert_eq!(mark_of_range(start, end), mark, "{mark:#x}");
        }
    }
}
