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

use crate::atomics::{
    AtomicWord, Atomics, Backoff, CountingWord, Hardware, generation_of, phase_of, word,
};
use crate::fixed::{TaskKind, TaskPayload};
use crate::participant::{
    Shared, TaskContext, TaskError, copy_cell, fraction_of, put_cell, real_of,
};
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
    /// The timers armed now by `arm_timer`, their task running or not.
    pub armed: u32,
    /// The rounds of departures: the wakes the timers cost.
    pub rounds: u64,
    /// The departures.
    pub fired: u64,
    /// The periods a late round skipped.
    pub skipped_periods: u64,
}

/// Fixed (structure): a case free, the state a case starts in.
const FREE: u64 = 0;
/// Fixed (structure): a timer armed whose period is being changed (`retime`), or the case of
/// `wake_service_at` being set: counted as armed.
const SETTING: u64 = 1;
/// Fixed (structure): a timer armed.
const ARMED: u64 = 2;
/// Fixed (structure): a timer whose task runs.
const FIRING: u64 = 3;
/// Fixed (structure): a timer disarmed while its task runs: freed at its end.
const CANCELLING: u64 = 4;
/// Fixed (structure): the case of `wake_service_at` set again while its task runs: armed again
/// at its end.
const REARMED: u64 = 5;
/// Fixed (structure): a timer whose task runs, its period being changed: back to `FIRING`
/// after two writes.
const RETIMING: u64 = 6;
/// Fixed (structure): a free case taken by `arm_timer` and not yet published (amendment 24
/// point 12): not a timer armed yet, neither counted nor listed.
const CLAIMING: u64 = 7;

/// The words of a case the protocol moves. Over the atomics `A`: the hardware's in the
/// engine, the model checker's in its models. Every change of phase is a compare-and-swap
/// (amendment 24 point 6): a writer that read a phase never writes over another's.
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
                word(generation, CLAIMING),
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
    /// runs ends. Whether it was armed. A change of its period under way is waited out: two
    /// writes.
    pub(crate) fn disarm(&self, generation: u64) -> bool {
        let mut wait = Backoff::default();
        let mut now = self.word.load(Ordering::Acquire);
        loop {
            if generation_of(now) != generation {
                return false;
            }
            let next = match phase_of(now) {
                ARMED => word(generation + 1, FREE),
                FIRING | REARMED => word(generation, CANCELLING),
                SETTING | RETIMING => {
                    A::relax(&mut wait);
                    now = self.word.load(Ordering::Acquire);
                    continue;
                }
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

    /// Disarms whatever timer is armed here (the case of `wake_service_at`): a generation that
    /// moved meanwhile — a task that ended and armed it again — is disarmed in turn. Whether
    /// one was.
    pub(crate) fn clear(&self) -> bool {
        loop {
            let now = self.word.load(Ordering::Acquire);
            if matches!(phase_of(now), FREE | CANCELLING) {
                return false;
            }
            if self.disarm(generation_of(now)) {
                return true;
            }
        }
    }

    /// Changes the period of the timer of `generation` (amendment 24 point 6): the case held
    /// by a compare-and-swap — `SETTING` when armed, `RETIMING` while its task runs — so that a
    /// case freed and armed again meanwhile is never written; then the period, and the
    /// tolerance `tolerance` derives from it when it gives one; then the phase back. Whether it
    /// was there.
    pub(crate) fn retime(
        &self,
        generation: u64,
        period: u64,
        tolerance: impl Fn(u64) -> Option<u64>,
    ) -> bool {
        let mut wait = Backoff::default();
        let mut now = self.word.load(Ordering::Acquire);
        loop {
            if generation_of(now) != generation {
                return false;
            }
            let (held, back) = match phase_of(now) {
                ARMED => (SETTING, ARMED),
                FIRING => (RETIMING, FIRING),
                SETTING | RETIMING => {
                    A::relax(&mut wait);
                    now = self.word.load(Ordering::Acquire);
                    continue;
                }
                _ => return false,
            };
            match self.word.compare_exchange(
                now,
                word(generation, held),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.period.store(period, Ordering::Relaxed);
                    if let Some(tolerance) = tolerance(period) {
                        self.tolerance.store(tolerance, Ordering::Relaxed);
                    }
                    self.word.store(word(generation, back), Ordering::Release);
                    return true;
                }
                Err(seen) => now = seen,
            }
        }
    }

    /// Sets the case to its due `due`, armed again (the case of `wake_service_at`): `write`
    /// writes what runs then. Free or armed, the case is taken (`SETTING`) — armed, under a new
    /// generation, so that a keeper that read the old one never fires the new one — written,
    /// published. While its task runs, the new due waits for its end (`REARMED`): the keeper
    /// copied what it runs already.
    pub(crate) fn set_once(&self, due: u64, write: impl Fn()) {
        let mut wait = Backoff::default();
        loop {
            let now = self.word.load(Ordering::Acquire);
            let generation = generation_of(now);
            match phase_of(now) {
                phase @ (FREE | ARMED) => {
                    let next = generation + u64::from(phase == ARMED);
                    if self
                        .word
                        .compare_exchange(
                            now,
                            word(next, SETTING),
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        write();
                        self.publish(next, due, 0, 0);
                        return;
                    }
                }
                FIRING | CANCELLING | REARMED => {
                    write();
                    self.due.store(due, Ordering::Relaxed);
                    self.tolerance.store(0, Ordering::Relaxed);
                    self.period.store(0, Ordering::Relaxed);
                    if self
                        .word
                        .compare_exchange(
                            now,
                            word(generation, REARMED),
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        return;
                    }
                }
                _ => A::relax(&mut wait),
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

    /// The period of the timer whose task runs, once its change under way ended.
    pub(crate) fn period_after_fire(&self) -> u64 {
        let mut wait = Backoff::default();
        while phase_of(self.word.load(Ordering::Acquire)) == RETIMING {
            A::relax(&mut wait);
        }
        self.period.load(Ordering::Acquire)
    }

    /// Ends the departure of generation `generation`: armed again at `next`, or freed. A
    /// timer disarmed meanwhile is freed; the case of `wake_service_at` set again meanwhile
    /// is armed at its new due. In a loop of compare-and-swap (amendment 24 point 6): a
    /// disarm or a setting that comes between the read and the write is never overwritten.
    /// Armed again, its tolerance — `tolerance` of its period, when it gives none — is written
    /// under the same exchange: a change of period meanwhile (`RETIMING`) makes it fail, and
    /// the period is read again (amendment 24 point 11). A change of period that comes after
    /// the exchange may leave the tolerance of the old period until the next departure, which
    /// derives it again (amendment 24 point 12).
    /// In line where it is called, so that the return of a fire runs what it ran before its
    /// guard (§3.12).
    #[inline(always)]
    pub(crate) fn end_fire(
        &self,
        generation: u64,
        next: Option<u64>,
        tolerance: impl Fn(u64) -> Option<u64>,
    ) {
        let mut wait = Backoff::default();
        let mut now = self.word.load(Ordering::Acquire);
        loop {
            if generation_of(now) != generation {
                return;
            }
            let ended = match (phase_of(now), next) {
                (FIRING, Some(due)) => {
                    self.due.store(due, Ordering::Relaxed);
                    if let Some(tolerance) = tolerance(self.period.load(Ordering::Acquire)) {
                        self.tolerance.store(tolerance, Ordering::Relaxed);
                    }
                    word(generation, ARMED)
                }
                (FIRING | CANCELLING, _) => word(generation + 1, FREE),
                (REARMED, _) => word(generation + 1, ARMED),
                (RETIMING, _) => {
                    A::relax(&mut wait);
                    now = self.word.load(Ordering::Acquire);
                    continue;
                }
                _ => return,
            };
            match self
                .word
                .compare_exchange(now, ended, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return,
                Err(seen) => now = seen,
            }
        }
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

    /// Whether a timer is armed here, its task running or not, its period being changed
    /// (`SETTING`) or not (amendment 24 points 7 and 11).
    pub(crate) fn is_armed(&self) -> bool {
        armed_word(self.word.load(Ordering::Acquire))
    }
}

/// Whether the word `now` of a case holds an armed timer (`TimerWords::is_armed`).
fn armed_word(now: u64) -> bool {
    matches!(phase_of(now), SETTING | ARMED | FIRING | REARMED | RETIMING)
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
    /// The table of `config`, with a case more for `wake_service_at`. At start. The settings
    /// are within the bounds of their declarations, which `Scheduler::start` checked first.
    pub(crate) fn new(config: &TimerConfig) -> Self {
        let max_timers = config.max_timers;
        Self {
            cases: (0..=max_timers)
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

    /// What the timers did, for `task.status`: the timers armed by `arm_timer`, their task
    /// running or not; the case of `wake_service_at` is not one (amendment 24 point 7).
    pub(crate) fn status(&self) -> TimerStatus {
        let armed = self
            .armable()
            .iter()
            .filter(|case| case.words.is_armed())
            .count();
        TimerStatus {
            armed: t3dd_base::saturated_u32(armed),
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

/// Arms a timer (`Scheduler::arm_timer`, `TaskContext::arm_timer`: `poser`). Off the frame.
pub(crate) fn arm_timer(
    shared: &Shared,
    spec: TimerSpec,
    poser: Option<usize>,
) -> Result<TimerHandle, TaskError> {
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    if spec.period.is_some_and(|period| period.0 == 0) {
        return Err(TaskError::TimerPeriodInvalid);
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
        put_cell(&case.entry, Some(entry));
        case.tolerance_given
            .store(spec.tolerance_ns.is_some(), Ordering::Relaxed);
        case.order.store(
            table.order.fetch_add(1, Ordering::Relaxed),
            Ordering::Relaxed,
        );
        case.words
            .publish(generation, spec.first_due.0, tolerance, period);
        table_changed::<Hardware>(&table.version);
        settle(shared, poser);
        return Ok(TimerHandle {
            case: t3dd_base::saturated_u32(index),
            generation,
        });
    }
    Err(TaskError::TimerTableFull)
}

/// Disarms the timer of `handle` (`Scheduler::disarm_timer`, `TaskContext::disarm_timer`).
pub(crate) fn disarm_timer(shared: &Shared, handle: TimerHandle, poser: Option<usize>) -> bool {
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
        settle(shared, poser);
    }
    disarmed
}

/// Disarms every timer armed of the module `module` (`TaskOpener::close_owned`): how many it
/// disarmed. Off the frame: one walk of the cases, atomic reads; the case of
/// `wake_service_at` belongs to no module.
pub(crate) fn close_owned_timers(shared: &Shared, module: ModuleName) -> u32 {
    let table = &shared.timers;
    let mut disarmed = 0_u32;
    for case in table.armable() {
        let now = case.words.word.load(Ordering::Acquire);
        if !armed_word(now) {
            continue;
        }
        // The entry read after the word: a case freed and taken again meanwhile has another
        // generation, which the disarm refuses.
        let Some(entry) = copy_cell(&case.entry) else {
            continue;
        };
        if entry.module == module && case.words.disarm(generation_of(now)) {
            disarmed = disarmed.saturating_add(1);
        }
    }
    if disarmed > 0 {
        table_changed::<Hardware>(&table.version);
        settle(shared, None);
    }
    disarmed
}

/// Changes the period of the timer of `handle`, from its next due on
/// (`Scheduler::retime_timer`, `TaskContext::retime_timer`). A period of zero is refused
/// (amendment 24 point 6). Refused too once the stop of the scheduler is written
/// (`Scheduler::retime_timer`, `TaskContext::retime_timer`, `TaskOpener::retime_timer`): no due
/// is kept after it. A call that races the write of the stop may still pass.
pub(crate) fn retime_timer(
    shared: &Shared,
    handle: TimerHandle,
    period: NanoDuration,
    poser: Option<usize>,
) -> bool {
    if shared.stopping.load(Ordering::Acquire) {
        return false;
    }
    let table = &shared.timers;
    let Some(case) = table
        .armable()
        .get(usize::try_from(handle.case).unwrap_or(usize::MAX))
    else {
        return false;
    };
    if period.0 == 0 {
        return false;
    }
    let given = case.tolerance_given.load(Ordering::Relaxed);
    let retimed = case.words.retime(handle.generation, period.0, |period| {
        (!given).then(|| table.derived_tolerance(period))
    });
    if retimed {
        table_changed::<Hardware>(&table.version);
        settle(shared, poser);
    }
    retimed
}

/// Sets the case of `wake_service_at` to `at`, running `kind` then: a newer setting replaces
/// it, even while its task runs.
pub(crate) fn set_service_deadline(
    shared: &Shared,
    at: Nanos,
    kind: &'static TaskKind,
    payload: TaskPayload,
    poser: Option<usize>,
) {
    let table = &shared.timers;
    let Some(case) = table.reserved() else {
        return;
    };
    let entry = TimerEntry {
        name: "task.keeper.deadline",
        module: crate::TASK_MODULE,
        kind,
        payload,
    };
    case.order.store(
        table.order.fetch_add(1, Ordering::Relaxed),
        Ordering::Relaxed,
    );
    case.words.set_once(at.0, || {
        put_cell(&case.entry, Some(entry));
    });
    table_changed::<Hardware>(&table.version);
    settle(shared, poser);
}

/// Clears the case of `wake_service_at`.
pub(crate) fn clear_service_deadline(shared: &Shared, poser: Option<usize>) {
    let table = &shared.timers;
    let Some(case) = table.reserved() else {
        return;
    };
    if case.words.clear() {
        table_changed::<Hardware>(&table.version);
        settle(shared, poser);
    }
}

/// The timers armed (`Scheduler::timer_list`): their task running or not; the case of
/// `wake_service_at` is not one (amendment 24 point 7). Off the frame: it allocates.
pub(crate) fn timer_list(shared: &Shared) -> Vec<TimerReading> {
    shared
        .timers
        .armable()
        .iter()
        .filter(|case| case.words.is_armed())
        .filter_map(|case| {
            let entry = copy_cell(&case.entry)?;
            let due = case.words.due.load(Ordering::Acquire);
            let period = case.words.period.load(Ordering::Relaxed);
            Some(TimerReading {
                name: entry.name,
                module: entry.module,
                task: entry.kind.name,
                next_due: Nanos(due),
                period: (period > 0).then_some(NanoDuration(period)),
                tolerance: NanoDuration(case.words.tolerance.load(Ordering::Relaxed)),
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
/// their dues; then the deadline is set again, as the guard of the round falls — on the return
/// as on the unwinding of a panic of a timer: the timers due the round did not fire stay armed,
/// their due past, and the next round fires them at once. The dues are sorted in the arena of
/// the task: no allocation.
fn fire(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    fire_round(ctx, ctx.shared.clock.now().0);
}

/// The round of `fire` at `now`: the instant is given, so that a test plays the table on a time of
/// its own, whatever the machine.
#[inline(always)]
fn fire_round(ctx: &TaskContext<'_>, now: u64) {
    let shared = ctx.shared;
    let table = &shared.timers;
    let _round = RoundEnd {
        shared,
        poser: ctx.participant,
    };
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
}

/// The end of a round of the table: the version moved, then the deadline set again from the
/// table, as it falls.
struct RoundEnd<'a> {
    shared: &'a Shared,
    /// The participant that ran the round.
    poser: usize,
}

impl Drop for RoundEnd<'_> {
    #[inline]
    fn drop(&mut self) {
        table_changed::<Hardware>(&self.shared.timers.version);
        settle(self.shared, Some(self.poser));
    }
}

/// Fires the timer of `case` when its due passed at `now`: what it runs is copied first, then
/// the departure begins by an exchange that proves nothing was written since; its end — the
/// next due of a periodic timer, the case armed again or its place given back — is played as
/// the guard of the departure falls, a panic of the timer included. A timer that panics is not
/// counted fired.
fn fire_case(ctx: &TaskContext<'_>, table: &TimerTable, case: &TimerCase, now: u64) {
    let seen = case.words.word.load(Ordering::Acquire);
    let Some(entry) = copy_cell(&case.entry) else {
        return;
    };
    let Some(due) = case.words.begin_fire(seen, now) else {
        return;
    };
    let mut departure = Departure {
        table,
        case,
        seen,
        due,
        now,
        returned: false,
    };
    (entry.kind.run)(ctx, entry.payload);
    departure.returned = true;
    table.fired.fetch_add(1, Ordering::Relaxed);
    end_departure(table, case, seen, due, now);
}

/// The end of the departure of the timer of `case`, its word `seen` when it began, fired for
/// `due` in the round of `now`: the next due of a periodic timer, its periods passed skipped and
/// counted, then the case armed again, or its place given back. Bounded on the unwinding as on
/// the return: only `retime` holds the phase `period_after_fire` waits out, between its exchange
/// and a few writes of the crate, with no code of the application. In line on the return, as it
/// was before the guard.
#[inline(always)]
fn end_departure(table: &TimerTable, case: &TimerCase, seen: u64, due: u64, now: u64) {
    let period = case.words.period_after_fire();
    let next = (period > 0).then(|| {
        let (next, skipped) = next_due(due, period, now);
        table.skipped.fetch_add(skipped, Ordering::Relaxed);
        next
    });
    let given = case.tolerance_given.load(Ordering::Relaxed);
    case.words.end_fire(generation_of(seen), next, |period| {
        (!given).then(|| table.derived_tolerance(period))
    });
}

/// A timer was unwound by a panic: the thread is marked with the number of that panic, a panic
/// of the application (§3.24 « 1 bis »), then its departure ends. Given values, not the guard,
/// so that the guard is never stored for it.
#[cold]
#[inline(never)]
fn departure_unwound(table: &TimerTable, case: &TimerCase, seen: u64, due: u64, now: u64) {
    crate::diagnostics::mark_application_panic();
    end_departure(table, case, seen, due, now);
}

/// The departure of a timer, ended whatever way the timer leaves: on the return by the code
/// after it, which marks the guard `returned`, so that a timer that returns runs what it ran
/// before; unwound by a panic, by the guard as it falls, out of line. Atomic operations and a
/// bounded wait only: nothing in it can panic.
struct Departure<'a> {
    table: &'a TimerTable,
    case: &'a TimerCase,
    /// The word of the case when the departure began.
    seen: u64,
    /// The due it fired for.
    due: u64,
    /// The time of the round.
    now: u64,
    /// Whether the timer returned.
    returned: bool,
}

impl Drop for Departure<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            departure_unwound(self.table, self.case, self.seen, self.due, self.now);
        }
    }
}

#[cfg(test)]
mod tests {
    use loom::sync::Arc;
    use loom::sync::atomic::{AtomicU64, Ordering};
    use loom::thread::{self, JoinHandle};

    use super::{
        ARMED, FIRING, FREE, REARMED, TimerWords, earliest, next_due, settle_deadline,
        table_changed,
    };
    use crate::atomics::{Explored, checker, word};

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

        /// Tells the table changed, then sets its deadline again.
        fn changed(&self) {
            table_changed::<Explored>(&self.version);
            self.settle();
        }

        /// Arms case `at` due at `due`, tolerance 1: its generation.
        fn arm(&self, at: usize, due: u64) -> u64 {
            let generation = self.cases[at].claim().unwrap_or(0);
            self.cases[at].publish(generation, due, 1, 0);
            self.changed();
            generation
        }
    }

    /// A keeper thread that departs case 0 of `generation` at time 5, if it is still armed,
    /// ends that departure armed again at `rearm`, then tells the table changed.
    fn departing_keeper(
        table: &Arc<ModelTable>,
        generation: u64,
        rearm: Option<u64>,
    ) -> JoinHandle<()> {
        let table = Arc::clone(table);
        thread::spawn(move || {
            let seen = table.cases[0].word.load(Ordering::Acquire);
            if table.cases[0].begin_fire(seen, 5).is_some() {
                table.cases[0].end_fire(generation, rearm, |_| None);
            }
            table.changed();
        })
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
            let keeper = departing_keeper(&table, first, None);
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
            let keeper = departing_keeper(&table, generation, Some(10));
            let disarmed = table.cases[0].disarm(generation);
            table.changed();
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

    /// A case whose task runs, in the word `phase` of generation 1.
    fn firing_case(phase: u64) -> TimerWords<Explored> {
        let case = TimerWords::<Explored>::new();
        case.word.store(word(1, phase), Ordering::SeqCst);
        case
    }

    /// A thread that ends the task of `case`, generation 1, never armed again.
    fn ending_task(case: &Arc<TimerWords<Explored>>) -> JoinHandle<()> {
        let case = Arc::clone(case);
        thread::spawn(move || case.end_fire(1, None, |_| None))
    }

    /// The case of `wake_service_at` cleared then set again while its task ends (amendment 24
    /// point 6): the later setting stands, never lost under a write of the end.
    #[test]
    fn timer_a_setting_after_a_clear_survives_the_end_of_the_task() {
        checker().check(|| {
            let case = Arc::new(firing_case(FIRING));
            let ender = ending_task(&case);
            case.clear();
            case.set_once(50, || {});
            assert!(ender.join().is_ok());
            let now = case.word.load(Ordering::SeqCst);
            assert_eq!(now & 7, ARMED, "the setting after the clear was lost");
            assert_eq!(case.due.load(Ordering::SeqCst), 50);
        });
    }

    /// The case of `wake_service_at` set again while its task runs, then cleared as the task
    /// ends: the clear stands, the deadline never leaves.
    #[test]
    fn timer_a_clear_of_a_setting_survives_the_end_of_the_task() {
        checker().check(|| {
            let case = Arc::new(firing_case(REARMED));
            let ender = ending_task(&case);
            assert!(case.clear(), "the clear of a setting was refused");
            assert!(ender.join().is_ok());
            assert_eq!(
                case.word.load(Ordering::SeqCst) & 7,
                FREE,
                "a deadline cleared was armed again"
            );
        });
    }

    /// A free case taken by `claim` and not yet published is not a timer armed (amendment 24
    /// point 12): a reading between the two sees nothing.
    #[test]
    fn timer_a_case_claimed_is_not_armed_before_it_is_published() {
        checker().check(|| {
            let case = TimerWords::<Explored>::new();
            let generation = case.claim().unwrap_or(0);
            assert!(!case.is_armed(), "a case claimed counted as armed");
            case.publish(generation, 10, 1, 0);
            assert!(case.is_armed());
        });
    }

    /// A change of period races a disarm and a new timer armed in the same case: the new
    /// timer keeps its own period, never the old one's.
    #[test]
    fn timer_a_retime_never_writes_a_case_armed_again() {
        checker().check(|| {
            let case = Arc::new(TimerWords::<Explored>::new());
            let generation = case.claim().unwrap_or(0);
            case.publish(generation, 10, 1, 10);
            let retimer = {
                let case = Arc::clone(&case);
                thread::spawn(move || case.retime(generation, 99, |_| Some(5)))
            };
            assert!(case.disarm(generation));
            let again = case.claim();
            if let Some(again) = again {
                case.publish(again, 20, 2, 20);
            }
            assert!(retimer.join().is_ok());
            if again.is_some() {
                assert_eq!(
                    case.period.load(Ordering::SeqCst),
                    20,
                    "the new timer took the old one's period"
                );
                assert_eq!(case.tolerance.load(Ordering::SeqCst), 2);
            }
        });
    }

    #[test]
    fn a_periodic_timer_keeps_its_phase() {
        assert_eq!(next_due(100, 10, 100), (110, 0));
        assert_eq!(next_due(100, 10, 105), (110, 0));
        assert_eq!(next_due(100, 10, 135), (140, 3));
    }
}

/// The table played on a given time: each round at the very deadline the table asked, so what is
/// read is the table's alone, never the lateness of the machine.
#[cfg(test)]
mod given_time_tests {
    use core::sync::atomic::{AtomicU64, Ordering};
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::{NanoDuration, Nanos};
    use t3dd_topology::CpuTopology;

    use super::{TimerSpec, fire_round};
    use crate::fixed::{TaskKind, TaskPayload, TaskTraits};
    use crate::participant::{
        Scheduler, SchedulerConfig, TaskContext, TaskError, fraction_of, until,
    };
    use crate::queue::Band;

    /// Milliseconds in nanoseconds.
    const MS: u64 = 1_000_000;
    /// How far ahead of the clock of the scheduler the given time starts: an hour, so that the
    /// keeper of time never fires the table itself.
    const AHEAD: u64 = 3_600_000 * MS;
    /// Six timers of near periods.
    const PERIODS_MS: [u64; 6] = [40, 41, 42, 43, 44, 45];
    /// How long they run, on the given time.
    const RUN_FOR: u64 = 1_200 * MS;

    /// What a test plays on its given time.
    struct Played {
        /// The instant of the round under way.
        now: AtomicU64,
        /// What left: its timer and the instant of its round.
        left: Mutex<Vec<(u64, u64)>>,
    }

    /// What each test of the module plays: the payload of a timer says its number, then its test.
    static PLAYED: [Played; 2] = [const {
        Played {
            now: AtomicU64::new(0),
            left: Mutex::new(Vec::new()),
        }
    }; 2];
    /// The test of the six timers, in `PLAYED`.
    const SIX: usize = 0;
    /// The test of the two windows, in `PLAYED`.
    const TWO: usize = 1;

    fn note_left(_: &TaskContext<'_>, payload: TaskPayload) {
        let test = if payload.0[1] == 0 { SIX } else { TWO };
        let now = PLAYED[test].now.load(Ordering::Acquire);
        PLAYED[test].left.locked().push((payload.0[0], now));
    }

    static NOTE_LEFT: TaskKind = TaskKind {
        name: "test.note_left",
        run: note_left,
    };

    /// Plays every round of the table of `scheduler` up to `end` for `test`, each at the deadline
    /// the table asked: what left.
    fn play(scheduler: &Scheduler, test: usize, end: u64) -> Result<Vec<(u64, u64)>, TaskError> {
        PLAYED[test].left.locked().clear();
        let played = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |ctx| {
                while let Some(at) = ctx.shared.sleep.deadline()
                    && at.0 <= end
                {
                    PLAYED[test].now.store(at.0, Ordering::Release);
                    fire_round(ctx, at.0);
                }
            }),
        )?;
        assert!(until(|| scheduler.is_finished(played)));
        Ok(PLAYED[test].left.locked().clone())
    }

    /// Runs the six timers with `fraction` of tolerance for `RUN_FOR`: the rounds they cost, and
    /// the distinct dues that passed. Each left in its window — never before its due, never after
    /// its window —, no period skipped, in the order of the dues.
    fn six_timers(fraction: f64) -> Result<(u64, usize), TaskError> {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.timers.tolerance_fraction = fraction;
        let scheduler = Scheduler::start(&config, &CpuTopology::given_one_level(4)?)?;
        let start = scheduler.clock().now().0 + AHEAD;
        for (timer, period) in (0..).zip(PERIODS_MS) {
            scheduler.arm_timer(TimerSpec {
                name: "test.six",
                module: t3dd_base::test_support::TEST_MODULE,
                kind: &NOTE_LEFT,
                payload: TaskPayload([timer, SIX as u64, 0, 0]),
                first_due: Nanos(start + period * MS),
                period: Some(NanoDuration(period * MS)),
                tolerance_ns: None,
            })?;
        }
        let left = play(&scheduler, SIX, start + RUN_FOR)?;
        let status = scheduler.status().timers;
        assert_eq!(status.skipped_periods, 0);
        let mut fired = [0_u64; PERIODS_MS.len()];
        let mut dues = BTreeSet::new();
        // The departures leave in the order of their dues, then of their arming (§12): the
        // couples (due, timer) never go down.
        let mut last = (0, 0);
        for (timer, now) in left {
            let at = usize::try_from(timer).unwrap_or(0);
            let period = PERIODS_MS[at] * MS;
            fired[at] += 1;
            let due = start + period * fired[at];
            let window_end = due + fraction_of(NanoDuration(period), fraction);
            assert!(
                (due..=window_end).contains(&now),
                "timer {timer} left at {now}, out of its window {due} to {window_end}"
            );
            assert!((due, timer) >= last, "timer {timer} left before its turn");
            last = (due, timer);
            dues.insert(due);
        }
        // Every due whose window ended was served, whatever the timer.
        for (period, fired) in PERIODS_MS.iter().zip(fired) {
            let window = fraction_of(NanoDuration(period * MS), fraction);
            assert!(fired >= (RUN_FOR - window) / (period * MS));
        }
        Ok((status.rounds, dues.len()))
    }

    /// Timers whose windows overlap leave together: without a tolerance, one round per distinct
    /// due; with one of 1/8, fewer rounds than without, though every due is served in its window
    /// and in order.
    #[test]
    fn timers_coalesce_within_tolerance() -> Result<(), TaskError> {
        let (alone, dues) = six_timers(0.0)?;
        assert_eq!(usize::try_from(alone), Ok(dues), "one round per due");
        let (together, _) = six_timers(1.0 / 8.0)?;
        assert!(
            together < alone,
            "{together} rounds with a tolerance of 1/8, {alone} without: nothing coalesced"
        );
        Ok(())
    }

    /// A wide window and a narrow one that overlaps it, of two timers of one due: both leave in one
    /// round, at the end of the narrow window, after both dues — never before a due, never after a
    /// window — and free their cases.
    #[test]
    fn timer_never_fires_before_due_nor_after_window() -> Result<(), TaskError> {
        let scheduler = Scheduler::start(
            &SchedulerConfig::for_tests(1, 1),
            &CpuTopology::given_one_level(4)?,
        )?;
        let wide_due = scheduler.clock().now().0 + AHEAD;
        let narrow_due = wide_due + 10 * MS;
        let narrow_end = narrow_due + 5 * MS;
        let arm = |timer, due, tolerance| {
            scheduler.arm_timer(TimerSpec {
                name: "test.window",
                module: t3dd_base::test_support::TEST_MODULE,
                kind: &NOTE_LEFT,
                payload: TaskPayload([timer, TWO as u64, 0, 0]),
                first_due: Nanos(due),
                period: None,
                tolerance_ns: Some(tolerance),
            })
        };
        let wide = arm(0, wide_due, 200 * MS)?;
        arm(1, narrow_due, 5 * MS)?;
        let left = play(&scheduler, TWO, wide_due + 200 * MS)?;
        assert_eq!(left, [(0, narrow_end), (1, narrow_end)]);
        let status = scheduler.status().timers;
        assert_eq!((status.rounds, status.armed), (1, 0));
        assert!(!scheduler.disarm_timer(wide));
        Ok(())
    }
}
