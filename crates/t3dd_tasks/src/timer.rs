//! The timers (§3.12, §3.23 point 5; amendment 21 points 12 and 13): a fixed table without a
//! lock, made at start. The keeper of time of the core has one deadline: the table keeps it at
//! the smallest (due + tolerance) of the timers armed; when it passes, the task of the table
//! fires, on the keeper, every timer whose due passed, in the order of their dues — never a
//! timer before its due, never after its window — so that timers whose windows overlap cost
//! one wake. A periodic timer keeps its phase. Without a timer armed the deadline is cleared:
//! no wake at all. The last case is kept for `Scheduler::wake_service_at`.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::CacheAligned;
use t3dd_base::{ModuleName, NanoDuration, Nanos};

use crate::atomics::{AtomicWord, Atomics, CountingWord, Hardware};
use crate::fixed::{TaskKind, TaskPayload};
use crate::participant::{Shared, TaskContext, TaskError, fraction_of, real_of};
use crate::sleep::Sleep;

/// The settings of the timers (§9, amendment 21 point 15).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TimerConfig {
    /// `task.max_timers`: the cases of the table, made at start.
    pub max_timers: u32,
    /// `task.timer.tolerance_fraction`: the tolerance of a timer that gives none, a part of
    /// its period (or of the delay to its one due).
    pub tolerance_fraction: f64,
    /// `task.service.timer_slack_us`: the timer slack each worker of service poses on itself
    /// at its start, under Linux and Android; 0 keeps the system's.
    pub service_timer_slack_us: u32,
}

impl Default for TimerConfig {
    fn default() -> Self {
        Self {
            max_timers: 32,
            tolerance_fraction: 1.0 / 8.0,
            service_timer_slack_us: 0,
        }
    }
}

/// A timer to arm.
#[derive(Clone, Copy)]
pub struct TimerSpec {
    /// Its name, for `task.timer.list`.
    pub name: &'static str,
    /// The module it belongs to: its step `stop` disarms it.
    pub module: ModuleName,
    /// What runs, on the keeper of time, in the band `Service`.
    pub kind: &'static TaskKind,
    /// With what.
    pub payload: TaskPayload,
    /// Its first due.
    pub first_due: Nanos,
    /// Its period; `None`: one due only.
    pub period: Option<NanoDuration>,
    /// Its tolerance, in nanoseconds; `None`: `task.timer.tolerance_fraction` of its period,
    /// or of the delay to its one due.
    pub tolerance_ns: Option<u64>,
}

/// A timer armed: its case and generation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimerHandle {
    case: u32,
    generation: u64,
}

/// A timer, as `task.timer.list` reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimerReading {
    /// Its name.
    pub name: &'static str,
    /// Its module.
    pub module: ModuleName,
    /// The task it runs.
    pub task: &'static str,
    /// Its next due.
    pub next_due: Nanos,
    /// Its period.
    pub period: Option<NanoDuration>,
    /// Its tolerance.
    pub tolerance: NanoDuration,
}

/// What the timers did, for `task.status`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TimerStatus {
    /// The timers armed now.
    pub armed: u32,
    /// The rounds of departures: the wakes the timers cost.
    pub rounds: u64,
    /// The departures.
    pub fired: u64,
    /// The periods a late round skipped.
    pub skipped_periods: u64,
}

/// The bits of the phase in the word of a case.
const PHASE_BITS: u32 = 3;
/// The mask of the phase.
const PHASE_MASK: u64 = (1 << PHASE_BITS) - 1;
/// A case free.
const FREE: u64 = 0;
/// A case being written.
const SETTING: u64 = 1;
/// A timer armed.
const ARMED: u64 = 2;
/// A timer whose task runs.
const FIRING: u64 = 3;
/// A timer disarmed while its task runs: freed at its end.
const CANCELLING: u64 = 4;
/// The case of `wake_service_at` set again while its task runs: armed again at its end.
const REARMED: u64 = 5;

/// The word of generation `generation` in `phase`.
#[inline]
const fn word(generation: u64, phase: u64) -> u64 {
    (generation << PHASE_BITS) | phase
}

/// The generation of `word`.
#[inline]
const fn generation_of(word: u64) -> u64 {
    word >> PHASE_BITS
}

/// The phase of `word`.
#[inline]
const fn phase_of(word: u64) -> u64 {
    word & PHASE_MASK
}

/// The words of a case the protocol moves. Over the atomics `A`: the hardware's in the
/// engine, the model checker's in its models.
pub(crate) struct TimerWords<A: Atomics = Hardware> {
    word: A::U64,
    due: A::U64,
    tolerance: A::U64,
    period: A::U64,
}

impl<A: Atomics> TimerWords<A> {
    pub(crate) fn new() -> Self {
        Self {
            word: A::U64::new(word(1, FREE)),
            due: A::U64::new(0),
            tolerance: A::U64::new(0),
            period: A::U64::new(0),
        }
    }

    /// Takes the case when free: its generation.
    pub(crate) fn claim(&self) -> Option<u64> {
        let now = self.word.load(Ordering::Acquire);
        if phase_of(now) != FREE {
            return None;
        }
        let generation = generation_of(now);
        self.word
            .compare_exchange(
                now,
                word(generation, SETTING),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .ok()
            .map(|_| generation)
    }

    /// Arms the case taken: its due, tolerance and period written, then its word.
    pub(crate) fn publish(&self, generation: u64, due: u64, tolerance: u64, period: u64) {
        self.due.store(due, Ordering::Relaxed);
        self.tolerance.store(tolerance, Ordering::Relaxed);
        self.period.store(period, Ordering::Relaxed);
        self.word.store(word(generation, ARMED), Ordering::Release);
    }

    /// Disarms the timer of `generation`: after the return, no departure begins; one that
    /// runs ends. Whether it was armed.
    pub(crate) fn disarm(&self, generation: u64) -> bool {
        let mut now = self.word.load(Ordering::Acquire);
        loop {
            if generation_of(now) != generation {
                return false;
            }
            let next = match phase_of(now) {
                ARMED => word(generation + 1, FREE),
                FIRING | REARMED => word(generation, CANCELLING),
                _ => return false,
            };
            match self
                .word
                .compare_exchange(now, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return true,
                Err(seen) => now = seen,
            }
        }
    }

    /// Begins the departure of the timer whose word was `seen`, if its due passed at `now`:
    /// its due.
    pub(crate) fn begin_fire(&self, seen: u64, now: u64) -> Option<u64> {
        if phase_of(seen) != ARMED {
            return None;
        }
        let due = self.due.load(Ordering::Acquire);
        if due > now {
            return None;
        }
        self.word
            .compare_exchange(
                seen,
                word(generation_of(seen), FIRING),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .ok()
            .map(|_| due)
    }

    /// Ends the departure of generation `generation`: armed again at `next`, or freed. A
    /// timer disarmed meanwhile is freed; the case of `wake_service_at` set again meanwhile
    /// is armed at its new due.
    pub(crate) fn end_fire(&self, generation: u64, next: Option<u64>) {
        let firing = word(generation, FIRING);
        let ended = match next {
            Some(due) => {
                self.due.store(due, Ordering::Relaxed);
                word(generation, ARMED)
            }
            None => word(generation + 1, FREE),
        };
        if self
            .word
            .compare_exchange(firing, ended, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return;
        }
        let now = self.word.load(Ordering::Acquire);
        let settled = match phase_of(now) {
            REARMED => word(generation + 1, ARMED),
            _ => word(generation + 1, FREE),
        };
        self.word.store(settled, Ordering::Release);
    }

    /// The end of the window of the timer, when armed.
    pub(crate) fn window_end(&self) -> Option<u64> {
        let now = self.word.load(Ordering::Acquire);
        if !matches!(phase_of(now), ARMED | REARMED) {
            return None;
        }
        Some(
            self.due
                .load(Ordering::Acquire)
                .saturating_add(self.tolerance.load(Ordering::Relaxed)),
        )
    }
}

/// The deadline of the keeper set from the table (amendment 21 point 12): a barrier, the
/// version read, the table walked, the smallest end of window set, then — after a barrier —
/// the version read again, and all again when it moved. The first barrier orders the change
/// the caller made (its case, then the version moved) before its walk and its setting, facing
/// another that sets at once: of two settings, the later one comes from a walk that saw both
/// changes, or the earlier one reads the version moved and walks again. Two settings at once
/// lose nothing.
pub(crate) fn settle_deadline<A: Atomics>(
    version: &A::U64,
    earliest: impl Fn() -> Option<u64>,
    set: impl Fn(Option<u64>),
) {
    loop {
        A::fence(Ordering::SeqCst);
        let seen = version.load(Ordering::SeqCst);
        set(earliest());
        A::fence(Ordering::SeqCst);
        if version.load(Ordering::SeqCst) == seen {
            return;
        }
    }
}

/// A change of the table, its case published: the version moves.
pub(crate) fn table_changed<A: Atomics>(version: &A::U64) {
    version.fetch_add(1, Ordering::SeqCst);
}

/// The smallest end of window of `cases`.
pub(crate) fn earliest<'a, A: Atomics>(
    cases: impl Iterator<Item = &'a TimerWords<A>>,
) -> Option<u64> {
    cases.filter_map(TimerWords::window_end).min()
}

/// What a timer runs, and whose it is.
#[derive(Clone, Copy)]
struct TimerEntry {
    name: &'static str,
    module: ModuleName,
    kind: &'static TaskKind,
    payload: TaskPayload,
}

/// One case of the table.
struct TimerCase {
    words: TimerWords,
    entry: AtomicRefCell<Option<TimerEntry>>,
    /// The tolerance was given by the timer, not derived from its period.
    tolerance_given: AtomicBool,
    /// The order of its arming, for dues that tie.
    order: AtomicU64,
}

/// The table of the timers.
pub(crate) struct TimerTable {
    cases: Box<[TimerCase]>,
    version: CacheAligned<AtomicU64>,
    order: AtomicU64,
    /// `task.timer.tolerance_fraction`, as bits.
    fraction: AtomicU64,
    rounds: AtomicU64,
    fired: AtomicU64,
    skipped: AtomicU64,
}

/// What the table runs on the keeper when its deadline passes.
static FIRE: TaskKind = TaskKind {
    name: "task.timer.fire",
    run: fire,
};

impl TimerTable {
    /// The table of `config`, with a case more for `wake_service_at`. At start.
    pub(crate) fn new(config: &TimerConfig) -> Self {
        Self {
            cases: (0..=config.max_timers.max(1))
                .map(|_| TimerCase {
                    words: TimerWords::new(),
                    entry: AtomicRefCell::new(None),
                    tolerance_given: AtomicBool::new(false),
                    order: AtomicU64::new(0),
                })
                .collect(),
            version: CacheAligned(AtomicU64::new(0)),
            order: AtomicU64::new(0),
            fraction: AtomicU64::new(config.tolerance_fraction.to_bits()),
            rounds: AtomicU64::new(0),
            fired: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
        }
    }

    /// The settings that move while it runs: the tolerance of the armings and departures
    /// that follow.
    pub(crate) fn apply(&self, config: &TimerConfig) {
        self.fraction
            .store(config.tolerance_fraction.to_bits(), Ordering::Relaxed);
    }

    /// The case of `wake_service_at`.
    fn reserved(&self) -> Option<&TimerCase> {
        self.cases.last()
    }

    /// The cases of the timers armed by `arm_timer`.
    fn armable(&self) -> &[TimerCase] {
        self.cases.split_last().map_or(&[], |(_, armable)| armable)
    }

    /// The tolerance a timer that gives none takes over `span`.
    fn derived_tolerance(&self, span: u64) -> u64 {
        fraction_of(NanoDuration(span), real_of(&self.fraction))
    }

    /// What the timers did, for `task.status`.
    pub(crate) fn status(&self) -> TimerStatus {
        let armed = self
            .cases
            .iter()
            .filter(|case| case.words.window_end().is_some())
            .count();
        TimerStatus {
            armed: u32::try_from(armed).unwrap_or(u32::MAX),
            rounds: self.rounds.load(Ordering::Relaxed),
            fired: self.fired.load(Ordering::Relaxed),
            skipped_periods: self.skipped.load(Ordering::Relaxed),
        }
    }
}

/// The deadline of the keeper set again from the table: only when it differs from the one
/// set, so that a change that moves nothing wakes nobody. Posed by `poser`, the participant
/// that ran the table at its deadline: when that is the keeper going back to sleep, it wakes
/// nobody either (amendment 22 point 1).
fn settle(shared: &Shared, poser: Option<usize>) {
    let table = &shared.timers;
    settle_deadline::<Hardware>(
        &table.version,
        || earliest(table.cases.iter().map(|case| &case.words)),
        |at| {
            let wanted = at.map(Nanos);
            if shared.sleep.deadline() != wanted {
                let at = wanted.map(|at| (at, &FIRE, TaskPayload::default()));
                match poser {
                    Some(poser) => Sleep::set_deadline_from(shared, at, poser),
                    None => Sleep::set_deadline(shared, at),
                }
            }
        },
    );
}

/// Writes `entry` into the case taken, waiting out a reader of the old one (a copy, a few
/// loads): off the frame.
fn write_entry(case: &TimerCase, entry: TimerEntry) {
    loop {
        if let Ok(mut held) = case.entry.try_borrow_mut() {
            *held = Some(entry);
            return;
        }
        std::thread::yield_now();
    }
}

/// Arms a timer (`Scheduler::arm_timer`). Off the frame.
pub(crate) fn arm_timer(shared: &Shared, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    let table = &shared.timers;
    let now = shared.clock.now();
    let period = spec.period.map_or(0, |period| period.0);
    let span = if period > 0 {
        period
    } else {
        spec.first_due.saturating_since(now).0
    };
    let tolerance = spec
        .tolerance_ns
        .unwrap_or_else(|| table.derived_tolerance(span));
    let entry = TimerEntry {
        name: spec.name,
        module: spec.module,
        kind: spec.kind,
        payload: spec.payload,
    };
    for (index, case) in table.armable().iter().enumerate() {
        let Some(generation) = case.words.claim() else {
            continue;
        };
        write_entry(case, entry);
        case.tolerance_given
            .store(spec.tolerance_ns.is_some(), Ordering::Relaxed);
        case.order.store(
            table.order.fetch_add(1, Ordering::Relaxed),
            Ordering::Relaxed,
        );
        case.words
            .publish(generation, spec.first_due.0, tolerance, period);
        table_changed::<Hardware>(&table.version);
        settle(shared, None);
        return Ok(TimerHandle {
            case: u32::try_from(index).unwrap_or(u32::MAX),
            generation,
        });
    }
    Err(TaskError::TimerTableFull)
}

/// Disarms the timer of `handle` (`Scheduler::disarm_timer`).
pub(crate) fn disarm_timer(shared: &Shared, handle: TimerHandle) -> bool {
    let table = &shared.timers;
    let Some(case) = table
        .armable()
        .get(usize::try_from(handle.case).unwrap_or(usize::MAX))
    else {
        return false;
    };
    let disarmed = case.words.disarm(handle.generation);
    if disarmed {
        table_changed::<Hardware>(&table.version);
        settle(shared, None);
    }
    disarmed
}

/// Changes the period of the timer of `handle`, from its next due on
/// (`Scheduler::retime_timer`).
pub(crate) fn retime_timer(shared: &Shared, handle: TimerHandle, period: NanoDuration) -> bool {
    let table = &shared.timers;
    let Some(case) = table
        .armable()
        .get(usize::try_from(handle.case).unwrap_or(usize::MAX))
    else {
        return false;
    };
    let now = case.words.word.load(Ordering::Acquire);
    if generation_of(now) != handle.generation || !matches!(phase_of(now), ARMED | FIRING) {
        return false;
    }
    case.words.period.store(period.0, Ordering::Relaxed);
    if !case.tolerance_given.load(Ordering::Relaxed) {
        case.words
            .tolerance
            .store(table.derived_tolerance(period.0), Ordering::Relaxed);
    }
    table_changed::<Hardware>(&table.version);
    settle(shared, None);
    true
}

/// Sets the case of `wake_service_at` to `at`, running `kind` then: a newer setting replaces
/// it, even while its task runs.
pub(crate) fn set_service_deadline(
    shared: &Shared,
    at: Nanos,
    kind: &'static TaskKind,
    payload: TaskPayload,
) {
    let table = &shared.timers;
    let Some(case) = table.reserved() else {
        return;
    };
    let entry = TimerEntry {
        name: "task.keeper.deadline",
        module: ModuleName("task"),
        kind,
        payload,
    };
    let words = &case.words;
    loop {
        let now = words.word.load(Ordering::Acquire);
        let generation = generation_of(now);
        match phase_of(now) {
            FREE | ARMED => {
                // Armed, the generation moves: a keeper that read the old one never fires the
                // new one.
                let next = if phase_of(now) == ARMED {
                    generation + 1
                } else {
                    generation
                };
                if words
                    .word
                    .compare_exchange(
                        now,
                        word(next, SETTING),
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    write_entry(case, entry);
                    case.order.store(
                        table.order.fetch_add(1, Ordering::Relaxed),
                        Ordering::Relaxed,
                    );
                    words.publish(next, at.0, 0, 0);
                    break;
                }
            }
            FIRING | CANCELLING | REARMED => {
                // Its task runs: the keeper copied what it runs already; the new due waits for
                // its end.
                let Ok(mut held) = case.entry.try_borrow_mut() else {
                    std::thread::yield_now();
                    continue;
                };
                *held = Some(entry);
                drop(held);
                words.due.store(at.0, Ordering::Relaxed);
                words.tolerance.store(0, Ordering::Relaxed);
                words.period.store(0, Ordering::Relaxed);
                if words
                    .word
                    .compare_exchange(
                        now,
                        word(generation, REARMED),
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    break;
                }
            }
            _ => std::thread::yield_now(),
        }
    }
    table_changed::<Hardware>(&table.version);
    settle(shared, None);
}

/// Clears the case of `wake_service_at`.
pub(crate) fn clear_service_deadline(shared: &Shared) {
    let table = &shared.timers;
    let Some(case) = table.reserved() else {
        return;
    };
    let now = case.words.word.load(Ordering::Acquire);
    if case.words.disarm(generation_of(now)) {
        table_changed::<Hardware>(&table.version);
        settle(shared, None);
    }
}

/// The timers armed (`Scheduler::timer_list`). Off the frame: it allocates.
pub(crate) fn timer_list(shared: &Shared) -> Vec<TimerReading> {
    shared
        .timers
        .cases
        .iter()
        .filter_map(|case| {
            let end = case.words.window_end()?;
            let entry = case.entry.try_borrow().ok().and_then(|entry| *entry)?;
            let due = case.words.due.load(Ordering::Acquire);
            let period = case.words.period.load(Ordering::Relaxed);
            Some(TimerReading {
                name: entry.name,
                module: entry.module,
                task: entry.kind.name,
                next_due: Nanos(due),
                period: (period > 0).then_some(NanoDuration(period)),
                tolerance: NanoDuration(end.saturating_sub(due)),
            })
        })
        .collect()
}

/// The next due of a periodic timer due at `due`, at `now`: its phase kept, the periods
/// already passed skipped; and how many.
fn next_due(due: u64, period: u64, now: u64) -> (u64, u64) {
    let passed = now.saturating_sub(due) / period;
    let next = due.saturating_add(period.saturating_mul(passed + 1));
    (next, passed)
}

/// The task of the table, on the keeper: every timer whose due passed fires, in the order of
/// their dues; then the deadline is set again. The dues are sorted in the arena of the task:
/// no allocation.
fn fire(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let shared = ctx.shared;
    let table = &shared.timers;
    let now = shared.clock.now().0;
    let due = ctx
        .scratch()
        .alloc_slice_fill_copy(table.cases.len(), (0_u64, 0_u64, 0_usize));
    let mut count = 0;
    for (index, case) in table.cases.iter().enumerate() {
        let seen = case.words.word.load(Ordering::Acquire);
        let at = case.words.due.load(Ordering::Acquire);
        if phase_of(seen) == ARMED
            && at <= now
            && let Some(place) = due.get_mut(count)
        {
            *place = (at, case.order.load(Ordering::Relaxed), index);
            count += 1;
        }
    }
    let due = due.get_mut(..count).unwrap_or_default();
    due.sort_unstable();
    table.rounds.fetch_add(1, Ordering::Relaxed);
    for &(_, _, index) in due.iter() {
        if let Some(case) = table.cases.get(index) {
            fire_case(ctx, table, case, now);
        }
    }
    table_changed::<Hardware>(&table.version);
    settle(shared, Some(ctx.participant));
}

/// Fires the timer of `case` when its due passed at `now`: what it runs is copied first, then
/// the departure begins by an exchange that proves nothing was written since.
fn fire_case(ctx: &TaskContext<'_>, table: &TimerTable, case: &TimerCase, now: u64) {
    let seen = case.words.word.load(Ordering::Acquire);
    let Some(entry) = case.entry.try_borrow().ok().and_then(|entry| *entry) else {
        return;
    };
    let Some(due) = case.words.begin_fire(seen, now) else {
        return;
    };
    (entry.kind.run)(ctx, entry.payload);
    table.fired.fetch_add(1, Ordering::Relaxed);
    let period = case.words.period.load(Ordering::Relaxed);
    let next = (period > 0).then(|| {
        let (next, skipped) = next_due(due, period, now);
        table.skipped.fetch_add(skipped, Ordering::Relaxed);
        if !case.tolerance_given.load(Ordering::Relaxed) {
            case.words
                .tolerance
                .store(table.derived_tolerance(period), Ordering::Relaxed);
        }
        next
    });
    case.words.end_fire(generation_of(seen), next);
}

#[cfg(test)]
mod tests {
    use loom::sync::Arc;
    use loom::sync::atomic::{AtomicU64, Ordering};
    use loom::thread;

    use super::{FREE, TimerWords, earliest, next_due, settle_deadline, table_changed, word};
    use crate::atomics::Explored;

    /// The depth of the models.
    fn checker() -> loom::model::Builder {
        let mut model = loom::model::Builder::new();
        model.preemption_bound = Some(model.preemption_bound.map_or(2, |asked| asked.min(3)));
        model
    }

    /// No deadline, in the model.
    const NONE: u64 = u64::MAX;

    /// A table of two cases, its version and the deadline it sets.
    struct ModelTable {
        cases: [TimerWords<Explored>; 2],
        version: AtomicU64,
        deadline: AtomicU64,
    }

    impl ModelTable {
        fn new() -> Self {
            Self {
                cases: [TimerWords::new(), TimerWords::new()],
                version: AtomicU64::new(0),
                deadline: AtomicU64::new(NONE),
            }
        }

        fn settle(&self) {
            settle_deadline::<Explored>(
                &self.version,
                || earliest(self.cases.iter()),
                |at| self.deadline.store(at.unwrap_or(NONE), Ordering::SeqCst),
            );
        }

        /// Arms case `at` due at `due`, tolerance 1: its generation.
        fn arm(&self, at: usize, due: u64) -> u64 {
            let generation = self.cases[at].claim().unwrap_or(0);
            self.cases[at].publish(generation, due, 1, 0);
            table_changed::<Explored>(&self.version);
            self.settle();
            generation
        }
    }

    /// Two timers armed at once: the deadline left is the smaller end of window.
    #[test]
    fn timer_two_arms_keep_the_smaller_deadline() {
        checker().check(|| {
            let table = Arc::new(ModelTable::new());
            let other = {
                let table = Arc::clone(&table);
                thread::spawn(move || table.arm(1, 20))
            };
            table.arm(0, 10);
            assert!(other.join().is_ok());
            assert_eq!(table.deadline.load(Ordering::SeqCst), 11);
        });
    }

    /// A departure that frees its timer while another is armed: the deadline left is the
    /// timer armed.
    #[test]
    fn timer_arm_races_a_departure() {
        checker().check(|| {
            let table = Arc::new(ModelTable::new());
            let first = table.arm(0, 1);
            let keeper = {
                let table = Arc::clone(&table);
                thread::spawn(move || {
                    let seen = table.cases[0].word.load(Ordering::Acquire);
                    if table.cases[0].begin_fire(seen, 5).is_some() {
                        table.cases[0].end_fire(first, None);
                    }
                    table_changed::<Explored>(&table.version);
                    table.settle();
                })
            };
            table.arm(1, 10);
            assert!(keeper.join().is_ok());
            assert_eq!(table.deadline.load(Ordering::SeqCst), 11);
        });
    }

    /// A timer disarmed while its departure may begin: a departure that began first ends, and
    /// the case is free, never armed again; the deadline is cleared.
    #[test]
    fn timer_disarm_races_a_departure() {
        checker().check(|| {
            let table = Arc::new(ModelTable::new());
            let generation = table.arm(0, 1);
            let keeper = {
                let table = Arc::clone(&table);
                thread::spawn(move || {
                    let seen = table.cases[0].word.load(Ordering::Acquire);
                    if table.cases[0].begin_fire(seen, 5).is_some() {
                        table.cases[0].end_fire(generation, Some(10));
                    }
                    table_changed::<Explored>(&table.version);
                    table.settle();
                })
            };
            let disarmed = table.cases[0].disarm(generation);
            table_changed::<Explored>(&table.version);
            table.settle();
            assert!(keeper.join().is_ok());
            assert!(disarmed, "the disarm of an armed timer was lost");
            assert_eq!(
                table.cases[0].word.load(Ordering::SeqCst),
                word(generation + 1, FREE),
                "a timer disarmed was armed again"
            );
            assert_eq!(table.deadline.load(Ordering::SeqCst), NONE);
        });
    }

    #[test]
    fn a_periodic_timer_keeps_its_phase() {
        assert_eq!(next_due(100, 10, 100), (110, 0));
        assert_eq!(next_due(100, 10, 105), (110, 0));
        assert_eq!(next_due(100, 10, 135), (140, 3));
    }
}
